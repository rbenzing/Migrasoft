// Takes a Windows snapshot (a volume shadow copy) of the drives that hold the
// folders being backed up, so files that are in use can still be read.
// Compiled into migrasoft-winfs by its build script and called from
// src/snapshot.rs.
//
// Nothing here writes to standard output: in the snapshot worker that is the
// pipe the app reads its answer from.
//
// The programs that take part in snapshots (Windows calls them writers) are
// asked to get ready, so that what they have open is in a good state. They are
// not asked afterwards how it went: none of their own data is being backed up,
// only the user's folders, and one of them being in a bad state, which is
// common until the next restart, is no reason to refuse the user a snapshot.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <vss.h>
// vswriter.h defines VSS_COMPONENT_TYPE, VSS_USAGE_TYPE and VSS_SOURCE_TYPE, which vsbackup.h needs.
#include <vswriter.h>
#include <vsbackup.h>
#include <vsserror.h>
#include <cwchar>
#include <limits>
#include <memory>
#include <string>
#include <vector>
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
// What failed, in words the user can search for, and Windows' own code for why.
struct Failure {const wchar_t* stage; HRESULT hr;};
void wincheck(BOOL ok,const wchar_t* stage){if(!ok)throw Failure{stage,HRESULT_FROM_WIN32(GetLastError())};}
void check(HRESULT hr,const wchar_t* stage){if(FAILED(hr))throw Failure{stage,hr};}

// Waits for one step of the snapshot service, for two minutes at most.
void wait_for(HRESULT start, IVssAsync* raw, const wchar_t* stage){
    ComPtr<IVssAsync> a(raw);check(start,stage);if(!a)throw Failure{stage,E_POINTER};
    HRESULT wait=a->Wait(120000);if(FAILED(wait)){a->Cancel();throw Failure{stage,wait};}
    HRESULT result=VSS_S_ASYNC_PENDING;
    HRESULT query=a->QueryStatus(&result,nullptr);if(FAILED(query)){a->Cancel();throw Failure{stage,query};}
    if(result!=VSS_S_ASYNC_FINISHED){
        if(result==VSS_S_ASYNC_PENDING)a->Cancel();
        throw Failure{stage,FAILED(result)?result:E_ABORT};
    }
}

// One conversation with the snapshot service. Whatever was begun is removed
// when it ends, whichever way it ends.
struct Backup {
    ComPtr<IVssBackupComponents> service;
    bool metadata=false;   // the writers' descriptions were gathered and must be freed
    bool started=false;    // a snapshot set was begun
    bool completed=false;  // the writers were told that the backup succeeded
    VSS_ID set=GUID_NULL;
    std::vector<VSS_ID> members;

    // Returns false if a snapshot may have been left behind.
    bool cleanup(){
        bool good=true;
        if(started){
            // Writers are told one of two things: it succeeded, or it was given up.
            if(!completed&&FAILED(service->AbortBackup()))good=false;
            LONG deleted=0;VSS_ID not_deleted=GUID_NULL;
            const HRESULT removed=service->DeleteSnapshots(set,VSS_OBJECT_SNAPSHOT_SET,FALSE,&deleted,&not_deleted);
            if(FAILED(removed)&&removed!=VSS_E_OBJECT_NOT_FOUND)good=false;
            for(const auto& member:members){
                Props remaining;
                if(service->GetSnapshotProperties(member,&remaining.p)!=VSS_E_OBJECT_NOT_FOUND)good=false;
            }
            started=false;
        }
        if(metadata){if(FAILED(service->FreeWriterMetadata()))good=false;metadata=false;}
        // The snapshot is of the kind Windows removes by itself when its maker
        // goes away, which covers whatever the calls above could not.
        service.reset();
        return good;
    }
    ~Backup(){if(service)cleanup();}
};

// The number N in \\?\GLOBALROOT\Device\HarddiskVolumeShadowCopyN, where the
// snapshot of `volume` can be read. Fails if the snapshot is not there, or is
// not the snapshot of that volume in this set.
DWORD device_number(Backup& backup,const VSS_ID& snapshot,const wchar_t* volume){
    Props props;
    check(backup.service->GetSnapshotProperties(snapshot,&props.p),L"reading the snapshot (GetSnapshotProperties)");
    const auto& p=props.p;
    if(!p.m_pwszSnapshotDeviceObject||!p.m_pwszOriginalVolumeName||
       _wcsicmp(p.m_pwszOriginalVolumeName,volume)!=0||
       !IsEqualGUID(p.m_SnapshotId,snapshot)||!IsEqualGUID(p.m_SnapshotSetId,backup.set)||
       p.m_lSnapshotsCount!=static_cast<LONG>(backup.members.size())||p.m_eStatus!=VSS_SS_CREATED)
        throw Failure{L"checking that the snapshot is of the drive asked for",E_FAIL};

    const std::wstring prefix=LR"(\\?\GLOBALROOT\Device\HarddiskVolumeShadowCopy)";
    std::wstring device=p.m_pwszSnapshotDeviceObject;
    if(!device.empty()&&device.back()==L'\\')device.pop_back();
    if(device.compare(0,prefix.size(),prefix)!=0||device.size()<=prefix.size()||
       device.size()-prefix.size()>10||device[prefix.size()]==L'0')
        throw Failure{L"reading where the snapshot is",E_FAIL};
    unsigned long long number=0;
    for(size_t i=prefix.size();i<device.size();++i){
        const auto digit=device[i];
        if(digit<L'0'||digit>L'9')throw Failure{L"reading where the snapshot is",E_FAIL};
        number=number*10+static_cast<unsigned>(digit-L'0');
    }
    if(number>(std::numeric_limits<DWORD>::max)())throw Failure{L"reading where the snapshot is",E_FAIL};
    return static_cast<DWORD>(number);
}

void explain(wchar_t* reason,DWORD capacity,const wchar_t* stage,HRESULT hr){
    if(reason&&capacity)swprintf(reason,capacity,L"%ls failed (0x%08lX)",stage,static_cast<unsigned long>(hr));
}
}

// `SnapshotVolume` in src/snapshot.rs.
struct SnapshotVolume {
    // The volume's unique name, such as \\?\Volume{...}\ .
    const wchar_t* name;
    // Its serial number when the caller looked, to notice a drive that was swapped.
    DWORD serial;
};

// Takes one snapshot of all `count` volumes together, calls `ready` with the
// number of each volume's snapshot device, in the same order, and removes the
// snapshot when `ready` returns. `ready` returns 1 if the snapshot was used
// as intended.
//
// Returns 0 if all went well; 2 if a volume is not a fixed NTFS drive of this
// PC or the arguments make no sense; 4 if the snapshot could not be made or
// did not last, with the step and Windows' code in `reason`; 5 if it could not
// be removed again; 7 if `ready` returned anything but 1.
extern "C" int MigrasoftSnapshotVolumes(const SnapshotVolume* volumes,DWORD count,
    int (*ready)(const DWORD*,DWORD,void*),void* context,wchar_t* reason,DWORD capacity) noexcept {
    if(reason&&capacity)reason[0]=0;
    if(!volumes||count==0||count>8||!ready)return 2;
    HRESULT h=CoInitializeEx(nullptr,COINIT_MULTITHREADED);
    if(FAILED(h)){explain(reason,capacity,L"starting COM (CoInitializeEx)",h);return 4;}
    ComGuard com;
    Backup backup;
    try {
        for(DWORD i=0;i<count;++i) {
            const auto& volume=volumes[i];
            if(!volume.name||GetDriveTypeW(volume.name)!=DRIVE_FIXED)return 2;
            wchar_t filesystem[16]{};
            DWORD serial=0;
            wincheck(GetVolumeInformationW(volume.name,nullptr,0,&serial,nullptr,nullptr,filesystem,16),
                L"reading the drive (GetVolumeInformation)");
            if(serial!=volume.serial||_wcsicmp(filesystem,L"NTFS")!=0)return 2;
        }
        check(CoInitializeSecurity(nullptr,-1,nullptr,nullptr,RPC_C_AUTHN_LEVEL_PKT_PRIVACY,
            RPC_C_IMP_LEVEL_IMPERSONATE,nullptr,EOAC_NONE,nullptr),L"setting up access to the snapshot service (CoInitializeSecurity)");
        IVssBackupComponents* raw=nullptr;
        h=CreateVssBackupComponents(&raw);
        backup.service.reset(raw);
        check(h,L"reaching the snapshot service (CreateVssBackupComponents)");
        if(!backup.service)throw Failure{L"reaching the snapshot service (CreateVssBackupComponents)",E_POINTER};
        check(backup.service->InitializeForBackup(),L"starting the snapshot service (InitializeForBackup)");
        check(backup.service->SetContext(VSS_CTX_BACKUP),L"choosing the kind of snapshot (SetContext)");
        // A copy backup of files: no writer's own components, and no writer's
        // record of when it was last backed up is touched.
        check(backup.service->SetBackupState(false,false,VSS_BT_COPY,false),L"describing the backup (SetBackupState)");
        IVssAsync* async=nullptr;
        h=backup.service->GatherWriterMetadata(&async);
        wait_for(h,async,L"asking which programs take part (GatherWriterMetadata)");
        backup.metadata=true;

        check(backup.service->StartSnapshotSet(&backup.set),L"beginning the snapshot (StartSnapshotSet)");
        backup.started=true;
        backup.members.reserve(count);
        for(DWORD i=0;i<count;++i) {
            VSS_ID member=GUID_NULL;
            // The service wants the name without const, and does not change it.
            check(backup.service->AddToSnapshotSet(const_cast<wchar_t*>(volumes[i].name),GUID_NULL,&member),
                L"adding a drive to the snapshot (AddToSnapshotSet)");
            backup.members.push_back(member);
        }
        async=nullptr;h=backup.service->PrepareForBackup(&async);
        wait_for(h,async,L"asking programs to get ready (PrepareForBackup)");
        async=nullptr;h=backup.service->DoSnapshotSet(&async);
        wait_for(h,async,L"making the snapshot (DoSnapshotSet)");

        std::vector<DWORD> devices;
        devices.reserve(count);
        for(DWORD i=0;i<count;++i)devices.push_back(device_number(backup,backup.members[i],volumes[i].name));

        const bool used=ready(devices.data(),count,context)==1;
        if(used) {
            // Windows removes a snapshot by itself when the drive runs out of room
            // for it. If that happened, what was read from it was cut short.
            for(DWORD i=0;i<count;++i)
                if(device_number(backup,backup.members[i],volumes[i].name)!=devices[i])
                    throw Failure{L"checking that the snapshot lasted",E_FAIL};
            async=nullptr;h=backup.service->BackupComplete(&async);
            wait_for(h,async,L"telling programs the backup is done (BackupComplete)");
            backup.completed=true;
        }
        if(!backup.cleanup())return 5;
        return used?0:7;
    } catch(const Failure& failure) {
        explain(reason,capacity,failure.stage,failure.hr);
        return backup.service&&!backup.cleanup()?5:4;
    } catch(...) {
        return backup.service&&!backup.cleanup()?5:4;
    }
}
