// Isolated Windows SDK proof of concept. Never ship this lab binary with Migrasoft.
// It creates a transient writer-aware snapshot, checks status, optionally runs
// an encrypted synthetic-tree repository round trip, then ABORTS the backup.
// It never claims that a VSS writer component was backed up successfully.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <vss.h>
// vswriter.h defines VSS_COMPONENT_TYPE, VSS_USAGE_TYPE and VSS_SOURCE_TYPE, which vsbackup.h needs.
#include <vswriter.h>
#include <vsbackup.h>
#include <vsserror.h>
#include <oleauto.h>
#include <sddl.h>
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
#include <initializer_list>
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
struct InjectedCaptureFailure {};
constexpr char FIXTURE_MAIN[]="migrasoft snapshot original";
constexpr char FIXTURE_NESTED[]="migrasoft nested snapshot fixture";
struct FileGuard { HANDLE h=INVALID_HANDLE_VALUE; ~FileGuard(){if(h!=INVALID_HANDLE_VALUE&&h!=nullptr)CloseHandle(h);} };
struct Fixture {
    std::wstring path;
    bool root=false,nested=false,main_file=false,second_file=false,after_file=false;
    bool cleanup(){
        bool good=true;
        auto remove_file=[&](bool& owned,const std::wstring& name){if(owned){if(DeleteFileW(name.c_str()))owned=false;else good=false;}};
        auto remove_dir=[&](bool& owned,const std::wstring& name){if(owned){if(RemoveDirectoryW(name.c_str()))owned=false;else good=false;}};
        remove_file(after_file,path+L"\\after.txt");
        remove_file(second_file,path+L"\\nested\\second.txt");
        remove_file(main_file,path+L"\\fixture.txt");
        remove_dir(nested,path+L"\\nested");remove_dir(root,path);
        if(!good)fwprintf(stderr,L"Synthetic fixture cleanup incomplete: %ls\n",path.c_str());
        return good;
    }
    ~Fixture(){cleanup();}
};
void wincheck(BOOL ok,const wchar_t* stage){if(!ok)throw Failure{stage,HRESULT_FROM_WIN32(GetLastError())};}
void write_fixture(HANDLE file,const char* data,DWORD length){
    LARGE_INTEGER zero{};wincheck(SetFilePointerEx(file,zero,nullptr,FILE_BEGIN),L"seek synthetic fixture");
    DWORD written=0;wincheck(WriteFile(file,data,length,&written,nullptr),L"write synthetic fixture");if(written!=length)throw Failure{L"short fixture write",E_FAIL};
    wincheck(SetEndOfFile(file),L"truncate synthetic fixture");wincheck(FlushFileBuffers(file),L"flush synthetic fixture");
}
void create_fixture_file(const std::wstring& path,bool& owned,const char* data,DWORD length,
                         SECURITY_ATTRIBUTES* security=nullptr){
    FileGuard f{CreateFileW(path.c_str(),GENERIC_WRITE,FILE_SHARE_READ,security,CREATE_NEW,FILE_ATTRIBUTE_NORMAL|FILE_FLAG_OPEN_REPARSE_POINT,nullptr)};
    wincheck(f.h!=INVALID_HANDLE_VALUE,L"create synthetic fixture file");owned=true;
    write_fixture(f.h,data,length);
}
struct ChildAttributes {
    LPPROC_THREAD_ATTRIBUTE_LIST list=nullptr;
    bool initialized=false;
    ~ChildAttributes(){
        if(initialized)DeleteProcThreadAttributeList(list);
        if(list)HeapFree(GetProcessHeap(),0,list);
    }
};

struct FixtureFile {
    std::string bytes;
    std::uint64_t created;
    std::uint64_t modified;
};

void append_filetime(std::string& frame,std::uint64_t value){
    unsigned char encoded[8]{};
    for(size_t i=0;i<sizeof encoded;i++){
        encoded[sizeof encoded-1-i]=static_cast<unsigned char>(value&0xff);
        value>>=8;
    }
    frame.append(reinterpret_cast<const char*>(encoded),sizeof encoded);
}

std::string fixture_frame(const FixtureFile& main,const FixtureFile& nested){
    constexpr size_t maximum=128;
    constexpr size_t header=4+4*8;
    if(main.bytes.size()>maximum-header||nested.bytes.size()>maximum-header-main.bytes.size())
        throw Failure{L"synthetic handoff exceeded its size limit",E_FAIL};
    std::string frame="MVF2";
    append_filetime(frame,main.created);
    append_filetime(frame,main.modified);
    append_filetime(frame,nested.created);
    append_filetime(frame,nested.modified);
    frame+=main.bytes;
    frame+=nested.bytes;
    return frame;
}

void duplicate_child_output(DWORD which,FileGuard& child_handle){
    const HANDLE standard=GetStdHandle(which);
    if(!standard||standard==INVALID_HANDLE_VALUE)
        throw Failure{L"missing requester output handle",E_FAIL};
    const HANDLE self=GetCurrentProcess();
    wincheck(DuplicateHandle(self,standard,self,&child_handle.h,0,TRUE,DUPLICATE_SAME_ACCESS),
        L"duplicate repository child output handle");
}

// Fixed child next to the trusted requester. Never search PATH or run a supplied
// command. This is an elevated disposable-VM lab, not a production broker.
void run_repository_fixture(const FixtureFile& main,const FixtureFile& nested){
    wchar_t module[32768]{};
    DWORD len=GetModuleFileNameW(nullptr,module,static_cast<DWORD>(_countof(module)));
    if(len==0||len>=static_cast<DWORD>(_countof(module)))throw Failure{L"requester module path",E_FAIL};
    std::wstring dir(module,len);const auto slash=dir.find_last_of(L'\\');
    if(slash==std::wstring::npos)throw Failure{L"requester directory",E_FAIL};
    dir.resize(slash);
    const std::wstring exe=dir+L"\\vss_repository_lab.exe";
    if(exe.find(L'"')!=std::wstring::npos)throw Failure{L"invalid fixture executable path",E_FAIL};
    std::wstring command=L"\""+exe+L"\" --snapshot-fixture-pipe";
    const auto frame=fixture_frame(main,nested);
    FileGuard reader,writer,child_stdout,child_stderr;
    // The small frame fits in the pipe before a child exists. Close the writer
    // before launch so the reader sees EOF and the child cannot keep it open.
    wincheck(CreatePipe(&reader.h,&writer.h,nullptr,4096),L"create synthetic fixture pipe");
    DWORD written=0;
    wincheck(WriteFile(writer.h,frame.data(),static_cast<DWORD>(frame.size()),&written,nullptr),
        L"write synthetic fixture pipe frame");
    if(written!=frame.size())throw Failure{L"short synthetic fixture pipe write",E_FAIL};
    wincheck(CloseHandle(writer.h),L"close fixture pipe writer");
    writer.h=INVALID_HANDLE_VALUE;
    wincheck(SetHandleInformation(reader.h,HANDLE_FLAG_INHERIT,HANDLE_FLAG_INHERIT),
        L"enable child pipe reader inheritance");
    // The child writes to the same redirected output before the requester resumes.
    if(fflush(stdout)!=0)throw Failure{L"flush requester output before repository child",E_FAIL};
    duplicate_child_output(STD_OUTPUT_HANDLE,child_stdout);
    duplicate_child_output(STD_ERROR_HANDLE,child_stderr);

    HANDLE child_handles[]={reader.h,child_stdout.h,child_stderr.h};
    SIZE_T attribute_bytes=0;
    if(InitializeProcThreadAttributeList(nullptr,1,0,&attribute_bytes)||
       GetLastError()!=ERROR_INSUFFICIENT_BUFFER||attribute_bytes==0)
        throw Failure{L"measure child handle attribute list",E_FAIL};
    ChildAttributes attributes;
    attributes.list=static_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(HeapAlloc(GetProcessHeap(),0,attribute_bytes));
    if(!attributes.list)throw Failure{L"allocate child handle attribute list",E_OUTOFMEMORY};
    wincheck(InitializeProcThreadAttributeList(attributes.list,1,0,&attribute_bytes),L"initialize child handle list");
    attributes.initialized=true;
    wincheck(UpdateProcThreadAttribute(attributes.list,0,PROC_THREAD_ATTRIBUTE_HANDLE_LIST,child_handles,
        sizeof child_handles,nullptr,nullptr),L"allowlist inherited child handles");

    STARTUPINFOEXW si{};
    si.StartupInfo.cb=static_cast<DWORD>(sizeof si);
    si.StartupInfo.dwFlags=STARTF_USESTDHANDLES;
    si.StartupInfo.hStdInput=reader.h;
    si.StartupInfo.hStdOutput=child_stdout.h;
    si.StartupInfo.hStdError=child_stderr.h;
    si.lpAttributeList=attributes.list;
    PROCESS_INFORMATION pi{};
    FileGuard job{CreateJobObjectW(nullptr,nullptr)};
    wincheck(job.h!=nullptr,L"create fixture job");
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits{};
    limits.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE|JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
    limits.BasicLimitInformation.ActiveProcessLimit=1;
    wincheck(SetInformationJobObject(job.h,JobObjectExtendedLimitInformation,&limits,sizeof limits),L"configure fixture job");
    wincheck(CreateProcessW(exe.c_str(),command.data(),nullptr,nullptr,TRUE,
        CREATE_SUSPENDED|EXTENDED_STARTUPINFO_PRESENT,nullptr,dir.c_str(),&si.StartupInfo,&pi),
        L"launch suspended repository fixture");
    FileGuard process{pi.hProcess},thread{pi.hThread};
    if(!AssignProcessToJobObject(job.h,process.h)){
        const DWORD error=GetLastError();
        TerminateProcess(process.h,7);WaitForSingleObject(process.h,5000);
        throw Failure{L"assign suspended fixture job",HRESULT_FROM_WIN32(error)};
    }
    wincheck(ResumeThread(thread.h)!=static_cast<DWORD>(-1),L"resume fixture child");
    const DWORD wait=WaitForSingleObject(process.h,120000);
    if(wait!=WAIT_OBJECT_0){
        // This is our own explicitly launched synthetic child, never an unrelated process.
        if(TerminateJobObject(job.h,7))WaitForSingleObject(process.h,5000);
        throw Failure{L"repository fixture child timeout/wait failure",E_ABORT};
    }
    DWORD exit_code=1;wincheck(GetExitCodeProcess(process.h,&exit_code),L"repository fixture child exit");
    if(exit_code!=0)throw Failure{L"repository fixture child failed",E_FAIL};
}
HANDLE open_fixture_entry(const std::wstring& path,bool directory,DWORD access){
    const DWORD flags=FILE_FLAG_OPEN_REPARSE_POINT|(directory ? FILE_FLAG_BACKUP_SEMANTICS : 0);
    HANDLE handle=CreateFileW(path.c_str(),access,FILE_SHARE_READ,nullptr,OPEN_EXISTING,flags,nullptr);
    wincheck(handle!=INVALID_HANDLE_VALUE,L"open synthetic fixture entry");
    return handle;
}

FixtureFile read_fixture_contents(HANDLE file,const char* expected,DWORD length){
    char buffer[64]{};
    DWORD got=0;
    wincheck(ReadFile(file,buffer,static_cast<DWORD>(sizeof buffer),&got,nullptr),L"read fixture");
    if(got!=length||memcmp(buffer,expected,length)!=0)
        throw Failure{L"point-in-time fixture content mismatch",E_FAIL};
    FILETIME created{},modified{};
    wincheck(GetFileTime(file,&created,nullptr,&modified),L"read synthetic fixture timestamps");
    const auto ticks=[](const FILETIME& time){
        return (static_cast<std::uint64_t>(time.dwHighDateTime)<<32)|time.dwLowDateTime;
    };
    return {std::string(buffer,got),ticks(created),ticks(modified)};
}

void expect_fixture_children(const std::wstring& path,std::initializer_list<const wchar_t*> names){
    WIN32_FIND_DATAW data{};
    struct Search {
        HANDLE handle;
        ~Search(){if(handle!=INVALID_HANDLE_VALUE)FindClose(handle);}
    } search{FindFirstFileW((path+L"\\*").c_str(),&data)};
    wincheck(search.handle!=INVALID_HANDLE_VALUE,L"enumerate shadow fixture");
    std::vector<std::wstring> remaining(names.begin(),names.end());
    do {
        if(wcscmp(data.cFileName,L".")==0||wcscmp(data.cFileName,L"..")==0)continue;
        const auto item=std::find(remaining.begin(),remaining.end(),data.cFileName);
        if(item==remaining.end())throw Failure{L"unexpected shadow fixture child",E_FAIL};
        remaining.erase(item);
    }while(FindNextFileW(search.handle,&data));
    if(GetLastError()!=ERROR_NO_MORE_FILES||!remaining.empty())
        throw Failure{L"incomplete shadow fixture inventory",E_FAIL};
}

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
            wprintf(L"Deleted snapshots reported: %ld\n",deleted);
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

FILE_ID_INFO fixture_id(HANDLE handle,bool directory){
    FILE_ATTRIBUTE_TAG_INFO tag{};
    wincheck(GetFileInformationByHandleEx(handle,FileAttributeTagInfo,&tag,sizeof tag),L"query fixture attributes");
    const bool is_directory=(tag.FileAttributes&FILE_ATTRIBUTE_DIRECTORY)!=0;
    if(is_directory!=directory||(tag.FileAttributes&FILE_ATTRIBUTE_REPARSE_POINT))
        throw Failure{L"unexpected fixture type or reparse point",E_FAIL};
    FILE_ID_INFO id{};
    wincheck(GetFileInformationByHandleEx(handle,FileIdInfo,&id,sizeof id),L"query fixture file ID");
    return id;
}

FILE_ID_INFO observe_fixture_id(const std::wstring& path,bool directory){
    FileGuard handle{open_fixture_entry(path,directory,FILE_READ_ATTRIBUTES)};
    return fixture_id(handle.h,directory);
}

void verify_shadow_entry(HANDLE handle, const FILE_ID_INFO& live_id, const std::wstring& path,bool directory){
    // GLOBALROOT exposes the NT namespace. Compare the resolved name in that same namespace.
    constexpr size_t globalroot_length=_countof(LR"(\\?\GLOBALROOT)")-1;
    wchar_t nt_name[MAX_PATH]{};
    const DWORD length=GetFinalPathNameByHandleW(handle,nt_name,_countof(nt_name),VOLUME_NAME_NT|FILE_NAME_NORMALIZED);
    if(length==0||length>=_countof(nt_name)||_wcsicmp(nt_name,path.c_str()+globalroot_length)!=0)
        throw Failure{L"opened fixture is outside the expected shadow device path",E_FAIL};
    const auto shadow_id=fixture_id(handle,directory);
    // The snapshot preserves the NTFS file ID. Device provenance is checked separately.
    if(memcmp(&shadow_id.FileId,&live_id.FileId,sizeof live_id.FileId)!=0)
        throw Failure{L"shadow fixture file ID differs from live fixture",E_FAIL};
}

// Lab-only token and ACL setup. The requester never borrows a token from a
// caller-supplied process and never adjusts the elevated process token.
struct LocalMemory {
    HLOCAL value=nullptr;
    ~LocalMemory(){if(value)LocalFree(value);}
};

template<class T>
T token_value(HANDLE token,TOKEN_INFORMATION_CLASS field){
    T value{};
    DWORD bytes=0;
    wincheck(GetTokenInformation(token,field,&value,sizeof value,&bytes),L"query access-lab token");
    if(bytes!=sizeof value)throw Failure{L"unexpected access-lab token record size",E_FAIL};
    return value;
}

std::wstring token_user_sid(HANDLE token){
    alignas(TOKEN_USER) BYTE buffer[sizeof(TOKEN_USER)+SECURITY_MAX_SID_SIZE]{};
    DWORD bytes=0;
    wincheck(GetTokenInformation(token,TokenUser,buffer,sizeof buffer,&bytes),L"query access-lab user");
    const auto user=reinterpret_cast<const TOKEN_USER*>(buffer);
    if(bytes<sizeof(TOKEN_USER)||!IsValidSid(user->User.Sid))
        throw Failure{L"invalid access-lab user SID",E_FAIL};
    wchar_t* sid=nullptr;
    wincheck(ConvertSidToStringSidW(user->User.Sid,&sid),L"format access-lab SID");
    LocalMemory owner{sid};
    return sid;
}

std::wstring make_access_lab_token(FileGuard& impersonation){
    FileGuard elevated;
    wincheck(OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&elevated.h),L"open requester token");
    if(token_value<TOKEN_ELEVATION_TYPE>(elevated.h,TokenElevationType)!=TokenElevationTypeFull)
        throw Failure{L"access lab requires an elevated same-account UAC split token",E_ACCESSDENIED};
    FileGuard linked{token_value<TOKEN_LINKED_TOKEN>(elevated.h,TokenLinkedToken).LinkedToken};
    const auto sid=token_user_sid(linked.h);
    const auto session=token_value<DWORD>(linked.h,TokenSessionId);
    if(token_value<TOKEN_ELEVATION_TYPE>(linked.h,TokenElevationType)!=TokenElevationTypeLimited||
       token_value<TOKEN_ELEVATION>(linked.h,TokenElevation).TokenIsElevated||
       session==0||session!=token_value<DWORD>(elevated.h,TokenSessionId)||sid!=token_user_sid(elevated.h))
        throw Failure{L"linked token is not the same user's limited interactive token",E_ACCESSDENIED};
    FileGuard restricted;
    // DISABLE_MAX_PRIVILEGE retains the normal traverse privilege and removes
    // the privileges that can bypass file DACLs with backup semantics.
    wincheck(CreateRestrictedToken(linked.h,DISABLE_MAX_PRIVILEGE,0,nullptr,0,nullptr,0,nullptr,&restricted.h),
        L"restrict linked access-lab token");
    wincheck(DuplicateTokenEx(restricted.h,TOKEN_QUERY|TOKEN_IMPERSONATE,nullptr,
        SecurityImpersonation,TokenImpersonation,&impersonation.h),L"duplicate access-lab impersonation token");
    return sid;
}

void require_no_thread_token(){
    FileGuard thread_token;
    if(OpenThreadToken(GetCurrentThread(),TOKEN_QUERY,TRUE,&thread_token.h)||GetLastError()!=ERROR_NO_TOKEN)
        throw Failure{L"access lab requires a thread without an existing token",E_ACCESSDENIED};
}

struct ScopedImpersonation {
    explicit ScopedImpersonation(HANDLE token){
        require_no_thread_token();
        wincheck(SetThreadToken(nullptr,token),L"apply limited access-lab token");
    }
    ScopedImpersonation(const ScopedImpersonation&)=delete;
    ScopedImpersonation& operator=(const ScopedImpersonation&)=delete;
    ~ScopedImpersonation(){
        // Stop the process if reverting fails. Never run cleanup under an unknown token.
        if(!RevertToSelf())std::abort();
    }
};

struct FixtureSecurity {
    LocalMemory descriptor;
    SECURITY_ATTRIBUTES attributes{sizeof(SECURITY_ATTRIBUTES),nullptr,FALSE};
    void initialize(const std::wstring& sddl){
        PSECURITY_DESCRIPTOR value=nullptr;
        wincheck(ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.c_str(),SDDL_REVISION_1,&value,nullptr),
            L"build synthetic access-lab DACL");
        descriptor.value=value;
        attributes.lpSecurityDescriptor=value;
    }
};

struct FixtureIdentities {
    FILE_ID_INFO root;
    FILE_ID_INFO nested;
    FILE_ID_INFO main_file;
    FILE_ID_INFO second_file;
};

void check_limited_shadow_access(HANDLE token,const std::wstring& root,const FixtureIdentities& live,bool expect_denial,std::string* captured){
    const auto nested_path=root+L"\\nested";
    const auto main_path=root+L"\\fixture.txt";
    const auto second_path=nested_path+L"\\second.txt";
    {
        const ScopedImpersonation impersonation(token);
        constexpr DWORD directory_access=FILE_LIST_DIRECTORY|FILE_READ_ATTRIBUTES;
        FileGuard directory{open_fixture_entry(root,true,directory_access)};
        FileGuard nested{open_fixture_entry(nested_path,true,directory_access)};
        FileGuard main{open_fixture_entry(main_path,false,GENERIC_READ)};
        verify_shadow_entry(directory.h,live.root,root,true);
        verify_shadow_entry(nested.h,live.nested,nested_path,true);
        verify_shadow_entry(main.h,live.main_file,main_path,false);
        expect_fixture_children(root,{L"fixture.txt",L"nested"});
        expect_fixture_children(nested_path,{L"second.txt"});

        FileGuard second{CreateFileW(second_path.c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,
            OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT,nullptr)};
        if(second.h==INVALID_HANDLE_VALUE){
            const auto error=GetLastError();
            if(!expect_denial||error!=ERROR_ACCESS_DENIED)
                throw Failure{L"open protected synthetic shadow entry under limited token",HRESULT_FROM_WIN32(error)};
        }else{
            if(expect_denial)throw Failure{L"restricted shadow entry unexpectedly opened",E_ACCESSDENIED};
            verify_shadow_entry(second.h,live.second_file,second_path,false);
            const auto first=read_fixture_contents(main.h,FIXTURE_MAIN,static_cast<DWORD>(sizeof FIXTURE_MAIN-1));
            const auto last=read_fixture_contents(second.h,FIXTURE_NESTED,static_cast<DWORD>(sizeof FIXTURE_NESTED-1));
            if(captured)*captured=fixture_frame(first,last);
        }
    }
    require_no_thread_token();
    if(expect_denial)wprintf(L"Limited token denied at the protected shadow fixture before any content read.\n");
    else wprintf(L"Limited token listed and read the verified synthetic shadow fixture.\n");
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

enum class WriterCheckpoint { Prepared, SnapshotCreated, CaptureVerified, AccessVerified, Completed };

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
    const wchar_t* stage=L"prepared";
    if(checkpoint==WriterCheckpoint::SnapshotCreated)stage=L"snapshot-created";
    if(checkpoint==WriterCheckpoint::CaptureVerified)stage=L"capture-verified";
    if(checkpoint==WriterCheckpoint::AccessVerified)stage=L"access-verified";
    if(checkpoint==WriterCheckpoint::Completed)stage=L"completed";
    wprintf(L"Writer status checks passed (%ls): %u\n",stage,count);
}
}
static int run_snapshot_lab(const wchar_t* volume,bool repository_lab,bool inject_capture_failure,
                            bool access_lab,bool expect_denial,HANDLE verified_token=nullptr,std::string* captured=nullptr){
    HRESULT h=CoInitializeEx(nullptr,COINIT_MULTITHREADED);if(FAILED(h))return 3;ComGuard com;
    try{
        check(CoInitializeSecurity(nullptr,-1,nullptr,nullptr,RPC_C_AUTHN_LEVEL_PKT_PRIVACY,RPC_C_IMP_LEVEL_IMPERSONATE,nullptr,EOAC_NONE,nullptr),L"CoInitializeSecurity");
        // Only a uniquely named synthetic tree on the selected lab volume. No user data.
        GUID fixture_guid{};check(CoCreateGuid(&fixture_guid),L"fixture GUID");wchar_t guid[40]{};
        if(!StringFromGUID2(fixture_guid,guid,40))throw Failure{L"fixture GUID formatting",E_FAIL};
        const std::wstring leaf=std::wstring(L"Migrasoft-VSS-Lab-")+guid;
        wchar_t filesystem[MAX_PATH]{};
        wincheck(GetVolumeInformationW(volume,nullptr,0,nullptr,nullptr,nullptr,filesystem,_countof(filesystem)),L"query lab filesystem");
        if(_wcsicmp(filesystem,L"NTFS")!=0)throw Failure{L"local NTFS fixture volume required",E_FAIL};
        Fixture fixture{std::wstring(volume)+leaf};
        FileGuard access_token;
        FixtureSecurity root_security,denied_file_security;
        if(access_lab){
            const auto sid=verified_token?token_user_sid(verified_token):make_access_lab_token(access_token);
            root_security.initialize(L"D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;GRGX;;;"+sid+L")");
            if(expect_denial)denied_file_security.initialize(L"D:P(A;;FA;;;SY)(A;;FA;;;BA)");
        }
        wincheck(CreateDirectoryW(fixture.path.c_str(),access_lab?&root_security.attributes:nullptr),L"create synthetic fixture root");fixture.root=true;
        FileGuard live_directory{CreateFileW(fixture.path.c_str(),FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE,
            nullptr,OPEN_EXISTING,FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT,nullptr)};
        wincheck(live_directory.h!=INVALID_HANDLE_VALUE,L"pin live fixture directory");
        const auto live_id=fixture_id(live_directory.h,true);
        const std::wstring live_nested_path=fixture.path+L"\\nested";
        wincheck(CreateDirectoryW(live_nested_path.c_str(),nullptr),L"create synthetic nested directory");fixture.nested=true;
        const auto live_nested_id=observe_fixture_id(live_nested_path,true);
        const char after[]="migrasoft live changed";
        const char post[]="post-snapshot file";
        const std::wstring live_second_path=live_nested_path+L"\\second.txt";
        create_fixture_file(live_second_path,fixture.second_file,FIXTURE_NESTED,static_cast<DWORD>(sizeof FIXTURE_NESTED-1),
            expect_denial?&denied_file_security.attributes:nullptr);
        const auto live_second_id=observe_fixture_id(live_second_path,false);
        const std::wstring live_path=fixture.path+L"\\fixture.txt";
        FileGuard live{CreateFileW(live_path.c_str(),GENERIC_WRITE|FILE_READ_ATTRIBUTES,FILE_SHARE_READ,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL|FILE_FLAG_OPEN_REPARSE_POINT,nullptr)};
        wincheck(live.h!=INVALID_HANDLE_VALUE,L"create synthetic fixture");fixture.main_file=true;
        write_fixture(live.h,FIXTURE_MAIN,static_cast<DWORD>(sizeof FIXTURE_MAIN-1));
        const auto live_main_id=fixture_id(live.h,false);
        Backup b;IVssBackupComponents* raw=nullptr;h=CreateVssBackupComponents(&raw);b.p.reset(raw);check(h,L"CreateVssBackupComponents");if(!b.p)throw Failure{L"requester pointer",E_POINTER};
        check(b.p->InitializeForBackup(),L"InitializeForBackup");
        check(b.p->SetContext(VSS_CTX_BACKUP),L"SetContext");
        check(b.p->SetBackupState(false,false,VSS_BT_COPY,false),L"SetBackupState");
        IVssAsync* a=nullptr;h=b.p->GatherWriterMetadata(&a);wait_for(h,a,L"GatherWriterMetadata");b.metadata=true;
        const auto expected_writers=writer_census(b);
        check(b.p->StartSnapshotSet(&b.set),L"StartSnapshotSet");b.started=true;
        std::wstring volume_name(volume);
        check(b.p->AddToSnapshotSet(volume_name.data(),GUID_NULL,&b.snapshot),L"AddToSnapshotSet");b.added=true;
        a=nullptr;h=b.p->PrepareForBackup(&a);wait_for(h,a,L"PrepareForBackup");
        check_writers(b,expected_writers,WriterCheckpoint::Prepared);
        a=nullptr;h=b.p->DoSnapshotSet(&a);wait_for(h,a,L"DoSnapshotSet");
        check_writers(b,expected_writers,WriterCheckpoint::SnapshotCreated);
        const auto device=snapshot_device(b,volume);
        const std::wstring snapshot_path=device+L"\\"+leaf;
        bool injected_failure_observed=false;
        std::string broker_frame;
        if(access_lab){
            check_limited_shadow_access(verified_token?verified_token:access_token.h,snapshot_path,{live_id,live_nested_id,live_main_id,live_second_id},expect_denial,captured?&broker_frame:nullptr);
            if(snapshot_device(b,volume)!=device)throw Failure{L"shadow device changed after access lab",E_FAIL};
            check_writers(b,expected_writers,WriterCheckpoint::AccessVerified);
            wincheck(CloseHandle(live.h),L"close synthetic fixture");
            live.h=INVALID_HANDLE_VALUE;
        }else try {
            const std::wstring shadow_nested_path=snapshot_path+L"\\nested";
            const std::wstring shadow_main_path=snapshot_path+L"\\fixture.txt";
            const std::wstring shadow_second_path=shadow_nested_path+L"\\second.txt";
            FileGuard shadow_directory{open_fixture_entry(snapshot_path,true,FILE_READ_ATTRIBUTES)};
            FileGuard shadow_nested{open_fixture_entry(shadow_nested_path,true,FILE_READ_ATTRIBUTES)};
            FileGuard shadow_main{open_fixture_entry(shadow_main_path,false,GENERIC_READ)};
            FileGuard shadow_second{open_fixture_entry(shadow_second_path,false,GENERIC_READ)};
            const auto verify_tree_identity=[&] {
                verify_shadow_entry(shadow_directory.h,live_id,snapshot_path,true);
                verify_shadow_entry(shadow_nested.h,live_nested_id,shadow_nested_path,true);
                verify_shadow_entry(shadow_main.h,live_main_id,shadow_main_path,false);
                verify_shadow_entry(shadow_second.h,live_second_id,shadow_second_path,false);
            };
            verify_tree_identity();
            expect_fixture_children(snapshot_path,{L"fixture.txt",L"nested"});
            expect_fixture_children(shadow_nested_path,{L"second.txt"});
            // Only read the synthetic fixture in the transient snapshot; verify live mutation separately.
            write_fixture(live.h,after,static_cast<DWORD>(sizeof after-1));
            wincheck(CloseHandle(live.h),L"close synthetic fixture");live.h=INVALID_HANDLE_VALUE;
            {
                FileGuard live_read{open_fixture_entry(live_path,false,GENERIC_READ)};
                read_fixture_contents(live_read.h,after,static_cast<DWORD>(sizeof after-1));
            }
            create_fixture_file(fixture.path+L"\\after.txt",fixture.after_file,post,static_cast<DWORD>(sizeof post-1));
            const auto main_fixture=read_fixture_contents(shadow_main.h,FIXTURE_MAIN,static_cast<DWORD>(sizeof FIXTURE_MAIN-1));
            const auto nested_fixture=read_fixture_contents(shadow_second.h,FIXTURE_NESTED,static_cast<DWORD>(sizeof FIXTURE_NESTED-1));
            const DWORD absent=GetFileAttributesW((snapshot_path+L"\\after.txt").c_str());
            if(absent!=INVALID_FILE_ATTRIBUTES||GetLastError()!=ERROR_FILE_NOT_FOUND)throw Failure{L"post-snapshot file absence not confirmed",E_FAIL};
            if(inject_capture_failure)throw InjectedCaptureFailure{};
            if(repository_lab)run_repository_fixture(main_fixture,nested_fixture);
            if(snapshot_device(b,volume)!=device)throw Failure{L"shadow device changed after capture",E_FAIL};
            verify_tree_identity();
            check_writers(b,expected_writers,WriterCheckpoint::CaptureVerified);
        }catch(const InjectedCaptureFailure&){
            injected_failure_observed=true;
            wprintf(L"Injected synthetic capture refusal reached.\n");
        }
        if(!access_lab&&!injected_failure_observed)
            wprintf(L"Point-in-time synthetic fixture checks passed; aborting without claiming writer backup success.\n");
        if(!b.cleanup())return 5;
        wincheck(CloseHandle(live_directory.h),L"close live fixture directory");
        live_directory.h=INVALID_HANDLE_VALUE;
        if(!fixture.cleanup())return 6;
        if(captured)captured->swap(broker_frame);
        wprintf(L"Lab requester cleanup returned success. Verify snapshot inventory separately.\n");
        return injected_failure_observed ? 10 : 0;
    }catch(const Failure& f){fwprintf(stderr,L"%ls failed: 0x%08lX\n",f.stage,(unsigned long)f.hr);return 4;}
}


#if defined(MIGRASOFT_PRODUCTION_VSS)
#include "production_requester.inc"
#elif defined(MIGRASOFT_BROKER_SHADOW_DLL)

static int broker_shadow(
    const wchar_t* volume,HANDLE verified_token,DWORD expected_serial,std::string* frame) noexcept {
    try {
        require_no_thread_token();
        if(!volume||!verified_token||verified_token==INVALID_HANDLE_VALUE||
           token_value<TOKEN_TYPE>(verified_token,TokenType)!=TokenImpersonation||
           token_value<SECURITY_IMPERSONATION_LEVEL>(verified_token,TokenImpersonationLevel)!=SecurityImpersonation||
           token_value<TOKEN_ELEVATION>(verified_token,TokenElevation).TokenIsElevated)
            return 2;
        FileGuard worker;
        wincheck(OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&worker.h),L"open shadow broker worker token");
        if(!token_value<TOKEN_ELEVATION>(worker.h,TokenElevation).TokenIsElevated||
           token_user_sid(worker.h)!=token_user_sid(verified_token)||
           token_value<DWORD>(worker.h,TokenSessionId)!=token_value<DWORD>(verified_token,TokenSessionId))
            return 2;
        // The broker supplies a handle-derived volume GUID, never a source file path.
        const std::wstring name(volume);
        if(name.size()!=49||name.compare(0,11,LR"(\\?\Volume{)")!=0||
           name.compare(47,2,L"}\\")!=0||GetDriveTypeW(volume)!=DRIVE_FIXED)
            return 2;
        DWORD serial=0;
        wincheck(GetVolumeInformationW(volume,nullptr,0,&serial,nullptr,nullptr,nullptr,0),
            L"query shadow broker source volume");
        if(serial!=expected_serial)return 2;
        return run_snapshot_lab(volume,false,false,true,false,verified_token,frame);
    } catch(...) {
        return 4;
    }
}

extern "C" __declspec(dllexport) int WINAPI MigrasoftVerifySyntheticShadow(
    const wchar_t* volume,HANDLE token,DWORD serial) noexcept {
    return broker_shadow(volume,token,serial,nullptr);
}

extern "C" __declspec(dllexport) int WINAPI MigrasoftCaptureSyntheticShadow(
    const wchar_t* volume,HANDLE token,DWORD serial,BYTE* output,DWORD capacity) noexcept {
    constexpr size_t frame_size=4+4*8+(sizeof FIXTURE_MAIN-1)+(sizeof FIXTURE_NESTED-1);
    if(!output||capacity!=frame_size)return 2;
    std::string frame;
    const int status=broker_shadow(volume,token,serial,&frame);
    if(status)return status;
    if(frame.size()!=frame_size)return 4;
    memcpy(output,frame.data(),frame_size);
    return 0;
}
#else
int wmain(int argc,wchar_t** argv){
    if(argc==2&&wcscmp(argv[1],L"--repository-pipe-smoke")==0){
        // Exercise the real child and repository on Windows without initializing VSS.
        // Sub-second values make timestamp truncation visible in the restore check.
        try {
            const FixtureFile main{FIXTURE_MAIN,133900000000000001ULL,133900000000000009ULL};
            const FixtureFile nested{FIXTURE_NESTED,133900000000000019ULL,133900000000000027ULL};
            run_repository_fixture(main,nested);
            wprintf(L"Repository pipe smoke passed. No snapshot requested.\n");
            return 0;
        }catch(const Failure& f){
            fwprintf(stderr,L"%ls failed: 0x%08lX\n",f.stage,(unsigned long)f.hr);
            return 4;
        }
    }
    if(argc!=3||(wcscmp(argv[1],L"--disposable-lab")!=0&&wcscmp(argv[1],L"--repository-lab")!=0&&wcscmp(argv[1],L"--cleanup-failure-lab")!=0&&wcscmp(argv[1],L"--caller-access-lab")!=0&&wcscmp(argv[1],L"--caller-denial-lab")!=0)||wcslen(argv[2])!=3||argv[2][1]!=L':'||argv[2][2]!=L'\\'||!((argv[2][0]>=L'A'&&argv[2][0]<=L'Z')||(argv[2][0]>=L'a'&&argv[2][0]<=L'z'))){
        fwprintf(stderr,L"Usage: vss-lab.exe --disposable-lab|--repository-lab|--cleanup-failure-lab C:\\ (elevated isolated VM only)\n"
                         L"       vss-lab.exe --caller-access-lab|--caller-denial-lab C:\\ (elevated isolated VM only)\n"
                         L"       vss-lab.exe --repository-pipe-smoke (no VSS)\n");return 2;
    }
    const bool repository_lab=wcscmp(argv[1],L"--repository-lab")==0;
    const bool inject_capture_failure=wcscmp(argv[1],L"--cleanup-failure-lab")==0;
    const bool expect_denial=wcscmp(argv[1],L"--caller-denial-lab")==0;
    const bool access_lab=expect_denial||wcscmp(argv[1],L"--caller-access-lab")==0;
    if(GetDriveTypeW(argv[2])!=DRIVE_FIXED){fwprintf(stderr,L"Local fixed volume required\n");return 2;}
    wchar_t volume[MAX_PATH]{};
    if(!GetVolumeNameForVolumeMountPointW(argv[2],volume,MAX_PATH)){fwprintf(stderr,L"Volume lookup failed\n");return 2;}
    return run_snapshot_lab(volume,repository_lab,inject_capture_failure,access_lab,expect_denial);
}
#endif
