// Takes a Windows snapshot (a volume shadow copy) of the volumes that hold the
// folders being backed up, so files that are in use can still be read.
// Compiled into migrasoft-winfs by its build script when the vss-production
// feature is on, and called from src/snapshot.rs.
//
// Nothing here writes to standard output: in the snapshot worker that is the
// pipe the app reads its answer from.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <vss.h>
// vswriter.h defines VSS_COMPONENT_TYPE, VSS_USAGE_TYPE and VSS_SOURCE_TYPE, which vsbackup.h needs.
#include <vswriter.h>
#include <vsbackup.h>
#include <vsserror.h>
#include <oleauto.h>
#include <cstdlib>
#include <cstdio>
#include <cwchar>
#include <memory>
#include <string>
#include <cstring>
#include <cstdint>
#include <vector>
#include <algorithm>
#include <limits>
#pragma comment(lib,"VssApi.lib")
#pragma comment(lib,"Ole32.lib")
#pragma comment(lib,"OleAut32.lib")
#pragma comment(lib,"Uuid.lib")
#pragma comment(lib,"Advapi32.lib")
namespace {
struct ComGuard { ~ComGuard(){CoUninitialize();} };
template<class T> struct Release {void operator()(T* p) const {if(p)p->Release();}};
template<class T> using ComPtr=std::unique_ptr<T,Release<T>>;
struct Props {VSS_SNAPSHOT_PROP p{};~Props(){VssFreeSnapshotProperties(&p);}};
struct Failure {const wchar_t* stage; HRESULT hr;};
void wincheck(BOOL ok,const wchar_t* stage){if(!ok)throw Failure{stage,HRESULT_FROM_WIN32(GetLastError())};}
void check(HRESULT hr,const wchar_t* stage){if(FAILED(hr))throw Failure{stage,hr};}
void wait_for(HRESULT start, IVssAsync* raw, const wchar_t* stage){
    ComPtr<IVssAsync> a(raw);check(start,stage);if(!a)throw Failure{stage,E_POINTER};
    // Bounded wait request; provider/RPC calls themselves can still block.
    HRESULT wait=a->Wait(120000);if(FAILED(wait)){a->Cancel();throw Failure{stage,wait};} HRESULT result=VSS_S_ASYNC_PENDING;
    HRESULT query=a->QueryStatus(&result,nullptr);if(FAILED(query)){a->Cancel();throw Failure{stage,query};}
    if(result!=VSS_S_ASYNC_FINISHED){if(result==VSS_S_ASYNC_PENDING)a->Cancel();throw Failure{stage,FAILED(result)?result:E_ABORT};}
}
struct Backup {
    ComPtr<IVssBackupComponents> p;
    bool started=false; bool added=false; bool metadata=false; bool status=false; bool completed=false;
    std::vector<VSS_ID> set_members;
    VSS_ID set=GUID_NULL; VSS_ID snapshot=GUID_NULL; VSS_ID provider=GUID_NULL;
    bool cleanup(){
        bool good=true;
        if(status){HRESULT h=p->FreeWriterStatus();good=SUCCEEDED(h)&&good;status=false;}
        if(started){
            HRESULT h=completed?S_OK:p->AbortBackup();
            if(FAILED(h)){fwprintf(stderr,L"AbortBackup failed: 0x%08lX\n",(unsigned long)h);good=false;}
            LONG deleted=0;VSS_ID not_deleted=GUID_NULL;
            h=p->DeleteSnapshots(set,VSS_OBJECT_SNAPSHOT_SET,FALSE,&deleted,&not_deleted);
            if(FAILED(h)&&h!=VSS_E_OBJECT_NOT_FOUND){fwprintf(stderr,L"DeleteSnapshots failed: 0x%08lX\n",(unsigned long)h);good=false;}
            auto verify_removed=[&](const VSS_ID& member){
                Props remaining;
                const HRESULT result=p->GetSnapshotProperties(member,&remaining.p);
                if(result!=VSS_E_OBJECT_NOT_FOUND){fwprintf(stderr,L"Snapshot removal not confirmed: 0x%08lX\n",(unsigned long)result);good=false;}
            };
            if(added)verify_removed(snapshot);
            for(const auto& member:set_members)verify_removed(member);
            started=false;
        }
        if(metadata){HRESULT h=p->FreeWriterMetadata();good=SUCCEEDED(h)&&good;metadata=false;}
        p.reset(); // VSS_CTX_BACKUP is auto-release as a second cleanup boundary.
        return good;
    }
    ~Backup(){if(p)cleanup();}
};
std::wstring snapshot_device(Backup& b, const wchar_t* volume, LONG expected_count=1){
    Props props;
    check(b.p->GetSnapshotProperties(b.snapshot,&props.p),L"GetSnapshotProperties");
    const auto& p=props.p;
    if(!p.m_pwszSnapshotDeviceObject||!p.m_pwszOriginalVolumeName||
       _wcsicmp(p.m_pwszOriginalVolumeName,volume)!=0||
       !IsEqualGUID(p.m_SnapshotId,b.snapshot)||!IsEqualGUID(p.m_SnapshotSetId,b.set)||
       IsEqualGUID(p.m_ProviderId,GUID_NULL)||p.m_lSnapshotsCount!=expected_count||p.m_eStatus!=VSS_SS_CREATED)
        throw Failure{L"snapshot identity, provider, volume, or state mismatch",E_FAIL};

    if(!IsEqualGUID(b.provider,GUID_NULL)&&!IsEqualGUID(p.m_ProviderId,b.provider))
        throw Failure{L"snapshot provider changed after capture",E_FAIL};

    const std::wstring prefix=LR"(\\?\GLOBALROOT\Device\HarddiskVolumeShadowCopy)";
    std::wstring device=p.m_pwszSnapshotDeviceObject;
    if(!device.empty()&&device.back()==L'\\')device.pop_back();
    if(device.compare(0,prefix.size(),prefix)!=0||device.size()<=prefix.size()||
       device.size()-prefix.size()>10||device[prefix.size()]==L'0')
        throw Failure{L"invalid shadow device path",E_FAIL};
    unsigned long long number=0;
    for(size_t i=prefix.size();i<device.size();++i){
        const auto digit=device[i];
        if(digit<L'0'||digit>L'9')throw Failure{L"invalid shadow device suffix",E_FAIL};
        number=number*10+static_cast<unsigned>(digit-L'0');
    }
    if(number>(std::numeric_limits<DWORD>::max)())throw Failure{L"shadow device number overflow",E_FAIL};
    b.provider=p.m_ProviderId;
    return device;
}
struct WriterIdentity {
    VSS_ID instance{};
    VSS_ID writer_class{};
};

auto find_writer(const std::vector<WriterIdentity>& census,const VSS_ID& instance){
    return std::find_if(census.begin(),census.end(),[&](const WriterIdentity& writer){
        return IsEqualGUID(writer.instance,instance)!=FALSE;
    });
}

std::vector<WriterIdentity> writer_census(Backup& b){
    UINT count=0;
    check(b.p->GetWriterMetadataCount(&count),L"GetWriterMetadataCount");
    if(count==0||count>4096)throw Failure{L"writer metadata count",E_FAIL};
    std::vector<WriterIdentity> result;
    result.reserve(count);
    for(UINT i=0;i<count;i++){
        VSS_ID enumerated_instance{};
        IVssExamineWriterMetadata* raw=nullptr;
        const HRESULT metadata_result=b.p->GetWriterMetadata(i,&enumerated_instance,&raw);
        ComPtr<IVssExamineWriterMetadata> metadata(raw);
        check(metadata_result,L"GetWriterMetadata");
        if(!metadata)throw Failure{L"missing writer metadata",E_POINTER};

        WriterIdentity identity;
        BSTR name=nullptr;
        VSS_USAGE_TYPE usage{};
        VSS_SOURCE_TYPE source{};
        const HRESULT identity_result=metadata->GetIdentity(&identity.instance,&identity.writer_class,&name,&usage,&source);
        SysFreeString(name);
        check(identity_result,L"GetIdentity");
        if(IsEqualGUID(identity.instance,GUID_NULL)||IsEqualGUID(identity.writer_class,GUID_NULL)||
           !IsEqualGUID(identity.instance,enumerated_instance)||find_writer(result,identity.instance)!=result.end())
            throw Failure{L"invalid, inconsistent or duplicate writer metadata identity",E_FAIL};
        result.push_back(identity);
    }
    return result;
}

enum class WriterCheckpoint { Prepared, SnapshotCreated, CaptureVerified, Completed };

void check_writers(Backup& b,const std::vector<WriterIdentity>& expected,WriterCheckpoint checkpoint,bool selected_only=false){
    IVssAsync* a=nullptr;
    HRESULT h=b.p->GatherWriterStatus(&a);
    wait_for(h,a,L"GatherWriterStatus");
    b.status=true;
    UINT count=0;
    check(b.p->GetWriterStatusCount(&count),L"GetWriterStatusCount");
    if(count>4096||count<expected.size()||(!selected_only&&count!=expected.size()))
        throw Failure{L"writer status census mismatch",E_FAIL};
    std::vector<bool> seen(expected.size(),false);
    for(UINT i=0;i<count;i++){
        VSS_ID instance{},writer{};
        BSTR name=nullptr;
        VSS_WRITER_STATE state=VSS_WS_UNKNOWN;
        HRESULT failure=E_FAIL;
        h=b.p->GetWriterStatus(i,&instance,&writer,&name,&state,&failure);
        SysFreeString(name);
        check(h,L"GetWriterStatus");
        const auto match=find_writer(expected,instance);
        if(selected_only&&match==expected.end())continue;
        if(failure!=S_OK)throw Failure{L"writer did not report success",failure};
        if(match==expected.end()||!IsEqualGUID(match->writer_class,writer))
            throw Failure{L"writer status identity differs from metadata",E_FAIL};
        const auto index=static_cast<size_t>(match-expected.begin());
        if(seen[index])throw Failure{L"duplicate writer status",E_FAIL};
        seen[index]=true;
        const bool awaiting_freeze=checkpoint==WriterCheckpoint::Prepared&&state==VSS_WS_WAITING_FOR_FREEZE;
        const bool awaiting_completion=checkpoint!=WriterCheckpoint::Prepared&&checkpoint!=WriterCheckpoint::Completed&&
            state==VSS_WS_WAITING_FOR_BACKUP_COMPLETE;
        if(state!=VSS_WS_STABLE&&!awaiting_freeze&&!awaiting_completion)
            throw Failure{L"unexpected writer state",E_FAIL};
    }
    if(std::find(seen.begin(),seen.end(),false)!=seen.end())throw Failure{L"missing writer status",E_FAIL};
    check(b.p->FreeWriterStatus(),L"FreeWriterStatus");
    b.status=false;
}
}

namespace {
struct SnapshotRoot {
    const wchar_t* volume;
    const wchar_t* path;
    DWORD serial;
};

struct SnapshotVolume {
    std::wstring root;
    VSS_ID snapshot = GUID_NULL;
    VSS_ID provider = GUID_NULL;
    std::wstring device;
    DWORD number = 0;
};

struct Bstr {
    BSTR value = nullptr;
    ~Bstr() { SysFreeString(value); }
    std::wstring text() const { return value ? std::wstring(value, SysStringLen(value)) : std::wstring(); }
};

struct ComponentInfo {
    IVssWMComponent* component;
    PVSSCOMPONENTINFO value = nullptr;
    ~ComponentInfo() { if(value) component->FreeComponentInfo(value); }
};

struct ComponentDirectory {
    size_t root_index;
    std::wstring relative_to_volume;
};

struct SelectedComponent {
    WriterIdentity identity;
    VSS_COMPONENT_TYPE type;
    std::wstring writer;
    std::wstring logical;
    std::wstring name;
    ComPtr<IVssExamineWriterMetadata> metadata;
    std::vector<ComponentDirectory> directories;

    LPCWSTR logical_path() const { return logical.empty() ? nullptr : logical.c_str(); }
};

// Match exact normalized spelling below the selected folder. The snapshot
// walker rejects reparse points and captures every file in each accepted tree.
bool covered_directory(const std::wstring& path, const wchar_t* root) {
    const std::wstring prefix(root);
    return path.compare(0,prefix.size(),prefix)==0 &&
        (path.size()==prefix.size() || path[prefix.size()]==L'\\');
}

bool descriptor_directory(IVssWMFiledesc* descriptor, const SnapshotRoot* roots, size_t count,
                          std::vector<ComponentDirectory>& output) {
    Bstr original, alternate, pattern;
    if(!descriptor) return false;
    check(descriptor->GetPath(&original.value),L"read VSS component directory");
    check(descriptor->GetAlternateLocation(&alternate.value),L"read VSS component alternate path");
    check(descriptor->GetFilespec(&pattern.value),L"read VSS component file pattern");
    auto spec=pattern.text();
    if(!alternate.text().empty() || spec.empty() || spec.find_first_of(L"\\/:")!=std::wstring::npos ||
       spec.find(L'\0')!=std::wstring::npos || original.text().find(L'\0')!=std::wstring::npos) return false;
    DWORD mask=0;
    check(descriptor->GetBackupTypeMask(&mask),L"read VSS component backup flags");
    if(mask & VSS_FSBT_CREATED_DURING_BACKUP) return false;
    wchar_t expanded[1025]{};
    DWORD length=ExpandEnvironmentStringsW(original.text().c_str(),expanded,1025);
    if(length<4 || length>1025 || expanded[1]!=L':' || expanded[2]!=L'\\') return false;
    if(expanded[0]>=L'a'&&expanded[0]<=L'z')expanded[0]-=L'a'-L'A';
    std::wstring path(expanded);
    if(path.back()==L'\\')path.pop_back();
    if(path.find_first_of(L"/%*?",3)!=std::wstring::npos)return false;
    wchar_t normalized[1025]{};
    length=GetFullPathNameW(path.c_str(),1025,normalized,nullptr);
    if(!length || length>=1025 || path!=normalized)return false;
    for(size_t i=0;i<count;++i) {
        if(covered_directory(path,roots[i].path)) {
            output.push_back({i,path.substr(2)});
            return true;
        }
    }
    return false;
}

std::vector<SelectedComponent> select_components(Backup& backup,const SnapshotRoot* roots,size_t count) {
    UINT writers=0;
    check(backup.p->GetWriterMetadataCount(&writers),L"enumerate VSS writers");
    std::vector<SelectedComponent> result;
    for(UINT i=0;i<writers;++i) {
        VSS_ID instance{};
        IVssExamineWriterMetadata* metadata_raw=nullptr;
        const HRESULT gathered=backup.p->GetWriterMetadata(i,&instance,&metadata_raw);
        ComPtr<IVssExamineWriterMetadata> metadata(metadata_raw);
        check(gathered,L"read VSS writer metadata");
        if(!metadata)throw Failure{L"missing VSS writer metadata",E_POINTER};
        DWORD schema=0;
        check(metadata->GetBackupSchema(&schema),L"check writer copy backup support");
        if(!(schema & VSS_BS_COPY))continue;
        UINT includes=0,excludes=0,components=0;
        check(metadata->GetFileCounts(&includes,&excludes,&components),L"get VSS writer component count");
        // Writer-wide inclusion/exclusion lists require separate reconciliation.
        if(includes || excludes || components==0 || components>256)continue;
        struct WriterComponent {
            ComPtr<IVssWMComponent> handle;
            std::wstring logical;
            std::wstring name;
            std::wstring full_path;
        };
        std::vector<WriterComponent> inventory;
        for(UINT index=0;index<components;++index) {
            IVssWMComponent* raw=nullptr;
            const HRESULT found=metadata->GetComponent(index,&raw);
            WriterComponent component{ComPtr<IVssWMComponent>(raw)};
            check(found,L"read VSS writer component");
            if(!component.handle)throw Failure{L"missing VSS writer component",E_POINTER};
            ComponentInfo info{component.handle.get()};
            check(component.handle->GetComponentInfo(&info.value),L"read VSS component information");
            if(!info.value)throw Failure{L"missing VSS component information",E_POINTER};
            if(info.value->bstrLogicalPath)component.logical.assign(info.value->bstrLogicalPath,SysStringLen(info.value->bstrLogicalPath));
            if(info.value->bstrComponentName)component.name.assign(info.value->bstrComponentName,SysStringLen(info.value->bstrComponentName));
            component.full_path=component.logical.empty()?component.name:component.logical+L"\\"+component.name;
            inventory.push_back(std::move(component));
        }
        for(const auto& candidate:inventory) {
            const bool has_implicit_children=std::any_of(inventory.begin(),inventory.end(),[&](const WriterComponent& other){
                if(&other==&candidate)return false;
                const auto n=candidate.full_path.size();
                return other.full_path.size()>=n&&_wcsnicmp(other.full_path.c_str(),candidate.full_path.c_str(),n)==0&&
                    (other.full_path.size()==n||other.full_path[n]==L'\\');
            });
            if(has_implicit_children)continue;
            auto* component=candidate.handle.get();
            ComponentInfo info{component};
            check(component->GetComponentInfo(&info.value),L"read VSS component information");
            if(!info.value)throw Failure{L"missing VSS component information",E_POINTER};
            const auto& value=*info.value;
            if(!value.bSelectable || value.cDependencies ||
               (value.dwComponentFlags & (VSS_CF_BACKUP_RECOVERY|VSS_CF_APP_ROLLBACK_RECOVERY)))continue;
            size_t files=value.cFileCount,databases=value.cDatabases,logs=value.cLogFiles;
            if(files+databases+logs==0 || files+databases+logs>256)continue;
            SelectedComponent selected{};
            bool all_covered=true;
            auto load_descriptors=[&](auto getter,size_t length) {
                for(UINT entry=0;entry<length;++entry) {
                    IVssWMFiledesc* raw=nullptr;
                    const HRESULT hr=(component->*getter)(entry,&raw);
                    ComPtr<IVssWMFiledesc> descriptor(raw);
                    check(hr,L"read writer file descriptor");
                    if(!descriptor_directory(descriptor.get(),roots,count,selected.directories))return false;
                }
                return true;
            };
            all_covered=load_descriptors(&IVssWMComponent::GetFile,files) &&
                load_descriptors(&IVssWMComponent::GetDatabaseFile,databases) &&
                load_descriptors(&IVssWMComponent::GetDatabaseLogFile,logs);
            if(!all_covered)continue;
            Bstr writer;
            VSS_USAGE_TYPE usage{};
            VSS_SOURCE_TYPE source{};
            check(metadata->GetIdentity(&selected.identity.instance,&selected.identity.writer_class,&writer.value,&usage,&source),L"identify selected VSS writer");
            if(!IsEqualGUID(instance,selected.identity.instance))throw Failure{L"VSS writer instance changed",E_FAIL};
            selected.type=value.type;
            selected.writer=writer.text();
            if(value.bstrLogicalPath)selected.logical.assign(value.bstrLogicalPath,SysStringLen(value.bstrLogicalPath));
            if(value.bstrComponentName)selected.name.assign(value.bstrComponentName,SysStringLen(value.bstrComponentName));
            auto safe_display=[](const std::wstring& label) {
                return label.size()<=150&&std::all_of(label.begin(),label.end(),[](wchar_t c){return c>=32&&c!=127&&!(c>=0x202a&&c<=0x202e)&&!(c>=0x2066&&c<=0x2069);});
            };
            if(selected.name.empty() || selected.writer.empty() || !safe_display(selected.writer) ||
               !safe_display(selected.name) || !safe_display(selected.logical))continue;
            metadata->AddRef();
            selected.metadata.reset(metadata.get());
            result.push_back(std::move(selected));
            if(result.size()>16)throw Failure{L"too many selected VSS components",E_FAIL};
        }
    }
    return result;
}

void append_xml(std::vector<unsigned char>& artifact,const Bstr& xml) {
    static_assert(sizeof(wchar_t)==2);
    const auto size=SysStringLen(xml.value);
    if(!size || size>(1024*1024-6)/2 || artifact.size()+size*2+6>1024*1024)
        throw Failure{L"VSS writer metadata exceeds capture limit",E_FAIL};
    const auto bytes=static_cast<DWORD>(size*2+2);
    for(unsigned shift=0;shift<32;shift+=8)artifact.push_back(static_cast<unsigned char>(bytes>>shift));
    artifact.push_back(0xff);
    artifact.push_back(0xfe);
    const auto* data=reinterpret_cast<const unsigned char*>(xml.value);
    artifact.insert(artifact.end(),data,data+size*2);
}

std::wstring read_device(Backup& backup,SnapshotVolume& volume,LONG count) {
    backup.snapshot=volume.snapshot;
    backup.provider=volume.provider;
    auto device=snapshot_device(backup,volume.root.c_str(),count);
    volume.provider=backup.provider;
    return device;
}
}

extern "C" int MigrasoftSnapshotFolders(const SnapshotRoot* roots,DWORD count,int components,
    int (*callback)(int,const void*,DWORD,void*),void* context) noexcept {
    if(!roots || count==0 || count>8 || !callback || (components!=0&&components!=1))return 2;
    HRESULT h=CoInitializeEx(nullptr,COINIT_MULTITHREADED);
    if(FAILED(h))return 3;
    ComGuard com;
    Backup backup;
    try {
        std::vector<SnapshotVolume> volumes;
        std::vector<size_t> indexes;
        for(DWORD i=0;i<count;++i) {
            const auto& root=roots[i];
            if(!root.volume || !root.path || GetDriveTypeW(root.volume)!=DRIVE_FIXED)return 2;
            wchar_t filesystem[16]{};
            DWORD serial=0;
            wincheck(GetVolumeInformationW(root.volume,nullptr,0,&serial,nullptr,nullptr,filesystem,16),L"verify NTFS source volume");
            if(serial!=root.serial || _wcsicmp(filesystem,L"NTFS")!=0)return 2;
            const auto found=std::find_if(volumes.begin(),volumes.end(),[&](const SnapshotVolume& volume){return volume.root==root.volume;});
            indexes.push_back(static_cast<size_t>(found-volumes.begin()));
            if(found==volumes.end())volumes.push_back(SnapshotVolume{root.volume});
        }
        check(CoInitializeSecurity(nullptr,-1,nullptr,nullptr,RPC_C_AUTHN_LEVEL_PKT_PRIVACY,
            RPC_C_IMP_LEVEL_IMPERSONATE,nullptr,EOAC_NONE,nullptr),L"initialize VSS security");
        IVssBackupComponents* raw=nullptr;
        h=CreateVssBackupComponents(&raw);
        backup.p.reset(raw);
        check(h,L"CreateVssBackupComponents");
        if(!backup.p)return 4;
        check(backup.p->InitializeForBackup(),L"InitializeForBackup");
        check(backup.p->SetContext(VSS_CTX_BACKUP),L"SetContext");
        check(backup.p->SetBackupState(components!=0,false,VSS_BT_COPY,false),L"SetBackupState");
        IVssAsync* async=nullptr;
        h=backup.p->GatherWriterMetadata(&async);
        wait_for(h,async,L"GatherWriterMetadata");
        backup.metadata=true;
        auto writers=writer_census(backup);
        std::vector<SelectedComponent> selected;
        if(components) {
            selected=select_components(backup,roots,count);
            if(selected.empty())return 8;
            std::wstring review=L"Include these fully covered VSS writer components in this copy backup?\n";
            for(const auto& item:selected)review+=L"\n"+item.writer+L" / "+item.logical+L" / "+item.name;
            if(review.size()>2048)return 8;
            if(callback(1,review.data(),static_cast<DWORD>(review.size()),context)!=1)return 6;
            writers.clear();
            for(const auto& item:selected) {
                check(backup.p->AddComponent(item.identity.instance,item.identity.writer_class,item.type,
                    item.logical_path(),item.name.c_str()),L"select approved VSS component");
                if(find_writer(writers,item.identity.instance)==writers.end())writers.push_back(item.identity);
            }
        }

        const auto volume_count=static_cast<LONG>(volumes.size());
        backup.set_members.reserve(volumes.size());
        check(backup.p->StartSnapshotSet(&backup.set),L"StartSnapshotSet");
        backup.started=true;
        for(auto& volume:volumes) {
            check(backup.p->AddToSnapshotSet(volume.root.data(),GUID_NULL,&volume.snapshot),L"AddToSnapshotSet");
            backup.set_members.push_back(volume.snapshot);
        }
        async=nullptr;h=backup.p->PrepareForBackup(&async);wait_for(h,async,L"PrepareForBackup");
        check_writers(backup,writers,WriterCheckpoint::Prepared,components!=0);
        async=nullptr;h=backup.p->DoSnapshotSet(&async);wait_for(h,async,L"DoSnapshotSet");
        check_writers(backup,writers,WriterCheckpoint::SnapshotCreated,components!=0);
        constexpr size_t prefix=sizeof(L"\\\\?\\GLOBALROOT\\Device\\HarddiskVolumeShadowCopy")/sizeof(wchar_t)-1;
        for(auto& volume:volumes) {
            volume.device=read_device(backup,volume,volume_count);
            volume.number=static_cast<DWORD>(wcstoul(volume.device.c_str()+prefix,nullptr,10));
        }
        for(const auto& item:selected)for(const auto& directory:item.directories) {
            const auto path=volumes[indexes[directory.root_index]].device+directory.relative_to_volume;
            const DWORD flags=GetFileAttributesW(path.c_str());
            if(flags==INVALID_FILE_ATTRIBUTES || !(flags&FILE_ATTRIBUTE_DIRECTORY) || (flags&FILE_ATTRIBUTE_REPARSE_POINT))
                throw Failure{L"writer directory absent from snapshot",E_FAIL};
        }
        std::vector<DWORD> devices;
        for(const auto index:indexes)devices.push_back(volumes[index].number);
        if(callback(2,devices.data(),count,context)!=1)return backup.cleanup()?7:5;
        for(auto& volume:volumes)if(read_device(backup,volume,volume_count)!=volume.device)
            throw Failure{L"snapshot device changed",E_FAIL};
        check_writers(backup,writers,WriterCheckpoint::CaptureVerified,components!=0);

        std::vector<unsigned char> artifact;
        if(components) {
            for(const auto& item:selected)check(backup.p->SetBackupSucceeded(item.identity.instance,item.identity.writer_class,
                item.type,item.logical_path(),item.name.c_str(),true),L"mark captured VSS component successful");
            async=nullptr;h=backup.p->BackupComplete(&async);wait_for(h,async,L"BackupComplete");
            backup.completed=true;
            check_writers(backup,writers,WriterCheckpoint::Completed,true);
            Bstr document;
            check(backup.p->SaveAsXML(&document.value),L"save VSS backup components document");
            append_xml(artifact,document);
            std::vector<VSS_ID> saved_writers;
            for(const auto& item:selected) {
                if(std::any_of(saved_writers.begin(),saved_writers.end(),[&](const VSS_ID& id){return IsEqualGUID(id,item.identity.instance);}))continue;
                saved_writers.push_back(item.identity.instance);
                Bstr writer_metadata;
                check(item.metadata->SaveAsXML(&writer_metadata.value),L"save captured VSS writer metadata");
                append_xml(artifact,writer_metadata);
            }
        }
        if(!backup.cleanup())return 5;
        if(components&&callback(3,artifact.data(),static_cast<DWORD>(artifact.size()),context)!=1)return 4;
        return 0;
    } catch(...) {
        return backup.p&&!backup.cleanup()?5:4;
    }
}
