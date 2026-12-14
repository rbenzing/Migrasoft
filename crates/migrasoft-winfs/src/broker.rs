//! Typed local UAC operations. Each production operation has a fixed payload and explicit scope.
//! Diagnostic and synthetic operations remain separate.
pub use super::broker_journal::JournalScope;
use super::broker_journal::{self, RESULT_BYTES, SCOPE_BYTES};
use std::{
    ffi::{OsStr, c_void},
    io,
    os::windows::ffi::OsStrExt,
    ptr, thread,
    time::{Duration, Instant},
};

#[cfg(feature = "broker-transport-lab")]
use super::broker_review_paths::{PATH_REVIEW_BYTES, ReviewFileId, ReviewPaths};

#[cfg(feature = "vss-production")]
#[path = "broker_snapshot.rs"]
mod snapshot;
#[cfg(feature = "vss-production")]
pub use snapshot::{MAX_ROOTS as MAX_SNAPSHOT_ROOTS, SnapshotRoot};

type Handle = *mut c_void;
const INVALID_HANDLE: Handle = -1isize as Handle;
const REQUEST: [u8; 8] = *b"MSB1\x01\x01\0\0";
const ACK: [u8; 8] = *b"MSB1\x01\x03\0\0";
const PROCESS_QUERY_AND_WAIT: u32 = 0x00101000;
const WAIT: Duration = Duration::from_secs(20);
const CLIENT_ACCESS: u32 = 0x00100183; // synchronize, read/write data and attributes; no create-instance right
#[repr(C)]
struct SecurityAttributes {
    length: u32,
    descriptor: Handle,
    inherit: i32,
}
#[repr(C)]
struct ShellInfo {
    size: u32,
    mask: u32,
    window: Handle,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    instance: Handle,
    idlist: Handle,
    class: *const u16,
    class_key: Handle,
    hotkey: u32,
    icon_or_monitor: Handle,
    process: Handle,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CloseHandle(h: Handle) -> i32;
    fn LocalFree(h: Handle) -> Handle;
    fn GetCurrentThread() -> Handle;
    fn GetProcessId(h: Handle) -> u32;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        path: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn GetExitCodeProcess(h: Handle, code: *mut u32) -> i32;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    fn CreateNamedPipeW(
        name: *const u16,
        open: u32,
        mode: u32,
        instances: u32,
        out: u32,
        input: u32,
        timeout: u32,
        sa: *mut SecurityAttributes,
    ) -> Handle;
    fn ConnectNamedPipe(h: Handle, overlapped: Handle) -> i32;
    fn GetNamedPipeClientProcessId(h: Handle, pid: *mut u32) -> i32;
    fn GetNamedPipeServerProcessId(h: Handle, pid: *mut u32) -> i32;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        sa: Handle,
        disposition: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    fn SetNamedPipeHandleState(h: Handle, mode: *mut u32, max: *mut u32, timeout: *mut u32) -> i32;
    fn ReadFile(h: Handle, buf: *mut u8, len: u32, read: *mut u32, overlapped: Handle) -> i32;
    fn WriteFile(h: Handle, buf: *const u8, len: u32, written: *mut u32, overlapped: Handle)
    -> i32;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn OpenThreadToken(thread: Handle, access: u32, open_as_self: i32, token: *mut Handle) -> i32;
    fn GetTokenInformation(
        token: Handle,
        class: i32,
        buf: Handle,
        len: u32,
        returned: *mut u32,
    ) -> i32;
    fn ConvertSidToStringSidW(sid: Handle, text: *mut *mut u16) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        text: *const u16,
        revision: u32,
        sd: *mut Handle,
        size: *mut u32,
    ) -> i32;
}
#[cfg(feature = "broker-transport-lab")]
#[link(name = "advapi32")]
unsafe extern "system" {
    fn CreateRestrictedToken(
        source: Handle,
        flags: u32,
        disable_count: u32,
        disabled: Handle,
        delete_count: u32,
        deleted: Handle,
        restrict_count: u32,
        restricted: Handle,
        output: *mut Handle,
    ) -> i32;
    fn DuplicateTokenEx(
        source: Handle,
        access: u32,
        attributes: Handle,
        level: i32,
        kind: i32,
        output: *mut Handle,
    ) -> i32;
    fn SetThreadToken(thread: *mut Handle, token: Handle) -> i32;
    fn RevertToSelf() -> i32;
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteExW(info: *mut ShellInfo) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: Handle, mode: u32) -> i32;
    fn CoUninitialize();
}
struct Owned(Handle);
impl Owned {
    fn new(h: Handle) -> io::Result<Self> {
        if h.is_null() || h == INVALID_HANDLE {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(h))
        }
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
struct Local(Handle);
impl Drop for Local {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}
struct Com;
impl Com {
    fn init() -> io::Result<Self> {
        let hr = unsafe { CoInitializeEx(ptr::null_mut(), 2 | 4) };
        if hr < 0 {
            Err(io::Error::other(format!(
                "COM initialization failed: {hr:#x}"
            )))
        } else {
            Ok(Self)
        }
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn process_token(process: Handle) -> io::Result<Owned> {
    let mut token = ptr::null_mut();
    unsafe {
        check(OpenProcessToken(process, 8, &mut token))?;
    }
    Owned::new(token)
}
fn token_sid(token: &Owned) -> io::Result<String> {
    let mut n = 0;
    let ok = unsafe { GetTokenInformation(token.0, 1, ptr::null_mut(), 0, &mut n) };
    if ok != 0
        || io::Error::last_os_error().raw_os_error() != Some(122)
        || !(16..=4096).contains(&n)
    {
        return Err(bad("invalid token user size"));
    }
    let mut b = vec![0usize; (n as usize).div_ceil(std::mem::size_of::<usize>())];
    let mut used = 0;
    unsafe {
        check(GetTokenInformation(
            token.0,
            1,
            b.as_mut_ptr().cast(),
            n,
            &mut used,
        ))?;
    }
    if used < 16 || used > n {
        return Err(bad("invalid token user record"));
    }
    // TOKEN_USER starts with PSID; Windows owns the pointed-to record within b.
    let offset = b[0]
        .checked_sub(b.as_ptr() as usize)
        .ok_or_else(|| bad("SID outside token record"))?;
    let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), used as usize) };
    let record = bytes
        .get(offset..)
        .ok_or_else(|| bad("SID outside token record"))?;
    if record.len() < 8
        || record[0] != 1
        || record[1] > 15
        || record.len() < 8 + usize::from(record[1]) * 4
    {
        return Err(bad("invalid SID bounds"));
    }
    let sid = b[0] as Handle;
    let mut text = ptr::null_mut();
    unsafe {
        check(ConvertSidToStringSidW(sid, &mut text))?;
    }
    let text = Local(text.cast());
    if text.0.is_null() {
        return Err(bad("missing SID text"));
    }
    let p = text.0.cast::<u16>();
    let mut len = 0;
    while len < 184 && unsafe { *p.add(len) } != 0 {
        len += 1;
    }
    if len == 184 {
        return Err(bad("SID text too long"));
    }
    let s = String::from_utf16(unsafe { std::slice::from_raw_parts(p, len) })
        .map_err(|_| bad("invalid SID text"))?;
    if !s.starts_with("S-1-") || !s.bytes().skip(2).all(|c| c.is_ascii_digit() || c == b'-') {
        return Err(bad("invalid SID text"));
    }
    Ok(s)
}
fn token_scalar(token: &Owned, class: i32) -> io::Result<u32> {
    let mut value = 0u32;
    let mut size = 0;
    unsafe {
        check(GetTokenInformation(
            token.0,
            class,
            (&mut value as *mut u32).cast(),
            4,
            &mut size,
        ))?;
    }
    if size != 4 {
        return Err(bad("invalid scalar token record"));
    }
    Ok(value)
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Luid {
    low: u32,
    high: i32,
}

#[repr(C)]
struct TokenStatistics {
    token_id: Luid,
    authentication_id: Luid,
    expiration_time: i64,
    token_type: i32,
    impersonation_level: i32,
    dynamic_charged: u32,
    dynamic_available: u32,
    group_count: u32,
    privilege_count: u32,
    modified_id: Luid,
}

#[derive(Debug, PartialEq, Eq)]
struct TokenStamp {
    instance: Luid,
    logon: Luid,
    modified: Luid,
}

fn token_stamp(token: &Owned) -> io::Result<TokenStamp> {
    token_stamp_of_type(token, 1)
}

fn token_stamp_of_type(token: &Owned, kind: i32) -> io::Result<TokenStamp> {
    let mut statistics = std::mem::MaybeUninit::<TokenStatistics>::uninit();
    let capacity = std::mem::size_of::<TokenStatistics>() as u32;
    let mut used = 0;
    // TokenStatistics is information class 10. Its fields are integer values.
    unsafe {
        check(GetTokenInformation(
            token.0,
            10,
            statistics.as_mut_ptr().cast(),
            capacity,
            &mut used,
        ))?;
    }
    if used != capacity {
        return Err(bad("invalid token statistics size"));
    }
    let statistics = unsafe { statistics.assume_init() };
    if statistics.token_type != kind {
        return Err(bad("unexpected token type"));
    }
    Ok(TokenStamp {
        instance: statistics.token_id,
        logon: statistics.authentication_id,
        modified: statistics.modified_id,
    })
}

#[derive(Debug, PartialEq, Eq)]
struct PeerIdentity {
    sid: String,
    session: u32,
    elevated: bool,
    stamp: TokenStamp,
}

fn observe_peer(process: Handle, pid: u32) -> io::Result<PeerIdentity> {
    if unsafe { GetProcessId(process) } != pid || unsafe { WaitForSingleObject(process, 0) } != 258
    {
        return Err(bad("peer process not live"));
    }
    let token = process_token(process)?;
    let stamp = token_stamp(&token)?;
    let sid = token_sid(&token)?;
    let session = token_scalar(&token, 12)?;
    let elevated = match token_scalar(&token, 20)? {
        0 => false,
        1 => true,
        _ => return Err(bad("invalid elevation state")),
    };
    // Reopen the process token to catch both mutation and token replacement during observation.
    if token_stamp(&process_token(process)?)? != stamp {
        return Err(bad("peer token changed during observation"));
    }
    if unsafe { WaitForSingleObject(process, 0) } != 258 {
        return Err(bad("peer exited during token query"));
    }
    Ok(PeerIdentity {
        sid,
        session,
        elevated,
        stamp,
    })
}

fn pin_image(path: &std::path::Path) -> io::Result<(std::fs::File, super::FileIdentity)> {
    let file = super::open_content(path)?;
    let (identity, _) = super::inspect(&file)?;
    if !file.metadata()?.is_file() || identity.links != 1 {
        return Err(bad("Broker executable must be an ordinary file"));
    }
    Ok((file, identity))
}

fn verify_peer_image(process: Handle, expected: &super::FileIdentity) -> io::Result<()> {
    use std::os::windows::ffi::OsStringExt;
    let mut path = vec![0u16; 32768];
    let mut count = path.len() as u32;
    // SAFETY: a pinned process handle and a writable buffer bounded by its UTF-16 length.
    unsafe {
        check(QueryFullProcessImageNameW(
            process,
            0,
            path.as_mut_ptr(),
            &mut count,
        ))?;
    }
    if count == 0 || count as usize >= path.len() {
        return Err(bad("Invalid broker executable path"));
    }
    let image = std::path::PathBuf::from(std::ffi::OsString::from_wide(&path[..count as usize]));
    let (_file, identity) = pin_image(&image)?;
    if identity != *expected {
        return Err(bad("Broker peer executable differs"));
    }
    Ok(())
}

fn require_primary_thread() -> io::Result<()> {
    let mut token = ptr::null_mut();
    let ok = unsafe { OpenThreadToken(GetCurrentThread(), 8, 1, &mut token) };
    if ok != 0 {
        let _token = Owned::new(token)?;
        return Err(bad("broker thread is impersonating"));
    }
    let error = io::Error::last_os_error();
    // ERROR_NO_TOKEN is the only outcome that establishes absence of a thread token.
    if error.raw_os_error() == Some(1008) {
        Ok(())
    } else {
        Err(error)
    }
}

fn observe_current() -> io::Result<PeerIdentity> {
    require_primary_thread()?;
    let pid = std::process::id();
    let process = Owned::new(unsafe { OpenProcess(PROCESS_QUERY_AND_WAIT, 0, pid) })?;
    let identity = observe_peer(process.0, pid)?;
    require_primary_thread()?;
    Ok(identity)
}

/// Opaque process-local observation for a non-elevated snapshot preflight.
#[derive(Debug, PartialEq, Eq)]
pub struct SnapshotPreflightToken(PeerIdentity);

pub fn snapshot_preflight_token() -> io::Result<SnapshotPreflightToken> {
    let before = observe_current()?;
    let report = super::inspect_current_token()?;
    // Directory opens require FILE_FLAG_BACKUP_SEMANTICS. An enabled backup
    // privilege could bypass the ordinary source access check.
    if before.elevated || report.elevated || report.privileges.iter().any(|p| p.enabled) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Snapshot preflight requires a non-elevated caller with backup and restore privileges disabled",
        ));
    }
    require_unchanged(&before, &observe_current()?)?;
    Ok(SnapshotPreflightToken(before))
}

fn require_peer(peer: &PeerIdentity, local: &PeerIdentity) -> io::Result<()> {
    if local.session == 0
        || peer.sid != local.sid
        || peer.session != local.session
        || peer.elevated == local.elevated
    {
        return Err(bad("broker peer token mismatch"));
    }
    Ok(())
}

fn require_unchanged(expected: &PeerIdentity, observed: &PeerIdentity) -> io::Result<()> {
    if expected != observed {
        return Err(bad("broker endpoint token changed"));
    }
    Ok(())
}

#[cfg(feature = "broker-transport-lab")]
struct LabImpersonation;

#[cfg(feature = "broker-transport-lab")]
impl Drop for LabImpersonation {
    fn drop(&mut self) {
        // Never let subsequent broker work run with an unknown effective token.
        if unsafe { RevertToSelf() } == 0 {
            std::process::abort();
        }
    }
}

#[cfg(feature = "broker-transport-lab")]
fn observe_review_fixture(
    paths: &ReviewPaths,
    token: &Owned,
) -> io::Result<super::volume::VolumeLocation> {
    use super::{inspect, open_content, open_directory_list_guard, open_metadata};
    use std::{fs, path::Path};
    let (source_claim, repository_claim, _) = paths.fields()?;
    let source = Path::new(source_claim);
    let repository = Path::new(repository_claim);
    let has_fixture_prefix = |path: &Path, prefix: &str| {
        path.file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|name| name.starts_with(prefix) && name.len() > prefix.len())
    };
    if !has_fixture_prefix(source, "Migrasoft-Vss-Review-Source-")
        || repository.file_name() != Some(OsStr::new("repo"))
        || !repository
            .parent()
            .is_some_and(|parent| has_fixture_prefix(parent, "Migrasoft-Vss-Review-Destination-"))
    {
        return Err(bad("broker path review requires disposable fixture names"));
    }

    require_primary_thread()?;
    // The token is a broker-owned, privilege-stripped impersonation duplicate.
    unsafe {
        check(SetThreadToken(ptr::null_mut(), token.0))?;
    }
    let _impersonation = LabImpersonation;

    for (claim, root) in [(source_claim, source), (repository_claim, repository)] {
        if !super::local_drive(claim.strip_prefix(r"\\?\").unwrap_or(claim)) {
            return Err(bad("broker review path requires a local drive"));
        }
        // Walk from the root down so a visible reparse ancestor stops traversal.
        let ancestors: Vec<_> = root.ancestors().collect();
        for ancestor in ancestors.into_iter().rev() {
            use std::os::windows::fs::MetadataExt;
            if fs::symlink_metadata(ancestor)?.file_attributes() & 0x400 != 0 {
                return Err(bad("reparse point in broker review path"));
            }
        }
        if fs::canonicalize(root)? != root {
            return Err(bad("broker review path resolved differently"));
        }
    }
    let source_dir = open_directory_list_guard(source)?;
    let dest_dir = open_metadata(repository, false)?;
    if !dest_dir.metadata()?.is_dir() {
        return Err(bad("broker review repository is not a directory"));
    }
    let mut entries = fs::read_dir(source)?;
    let entry = entries
        .next()
        .transpose()?
        .ok_or_else(|| bad("broker review fixture missing"))?;
    if entry.file_name() != OsStr::new("fixture.txt") || entries.next().is_some() {
        return Err(bad("broker review requires the exact synthetic tree"));
    }
    let fixture = open_content(&source.join("fixture.txt"))?;
    if !fixture.metadata()?.is_file() {
        return Err(bad("broker review fixture is not an ordinary file"));
    }
    for ((file, single_link), expected) in
        [(&source_dir, false), (&fixture, true), (&dest_dir, false)]
            .into_iter()
            .zip(paths.identities())
    {
        let (actual, streams) = inspect(file)?;
        let observed = ReviewFileId {
            volume_serial: actual.volume_serial,
            file_index: actual.file_index,
        };
        if observed != expected
            || (single_link && actual.links != 1)
            || super::has_extra_streams(&streams)
        {
            return Err(bad("broker review fixture identity or streams changed"));
        }
    }
    super::volume::directory_volume(&source_dir)
}

#[cfg(feature = "broker-transport-lab")]
fn verify_review_under_caller(
    parent: &Owned,
    pid: u32,
    caller: &PeerIdentity,
    paths: &ReviewPaths,
    operation: Operation,
    deadline: Instant,
) -> io::Result<Option<SyntheticShadowFrame>> {
    require_unchanged(caller, &observe_peer(parent.0, pid)?)?;
    let mut handle = ptr::null_mut();
    // TOKEN_QUERY | TOKEN_DUPLICATE; no changes to the caller's primary token.
    unsafe {
        check(OpenProcessToken(parent.0, 0x000a, &mut handle))?;
    }
    let original = Owned::new(handle)?;
    if caller.elevated || token_stamp(&original)? != caller.stamp {
        return Err(bad("broker review caller token changed"));
    }
    handle = ptr::null_mut();
    // DISABLE_MAX_PRIVILEGE preserves ordinary traversal without enabling backup access.
    unsafe {
        check(CreateRestrictedToken(
            original.0,
            1,
            0,
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            &mut handle,
        ))?;
    }
    let restricted = Owned::new(handle)?;
    handle = ptr::null_mut();
    // TOKEN_QUERY | TOKEN_IMPERSONATE, SecurityImpersonation, TokenImpersonation.
    unsafe {
        check(DuplicateTokenEx(
            restricted.0,
            0x000c,
            ptr::null_mut(),
            2,
            2,
            &mut handle,
        ))?;
    }
    let token = Owned::new(handle)?;
    if token_stamp_of_type(&token, 2)?.logon != caller.stamp.logon
        || token_sid(&token)? != caller.sid
        || token_scalar(&token, 12)? != caller.session
        || token_scalar(&token, 20)? != 0
    {
        return Err(bad("broker review duplicate token identity changed"));
    }
    require_unchanged(caller, &observe_peer(parent.0, pid)?)?;
    let observed = observe_review_fixture(paths, &token);
    require_primary_thread()?;
    require_unchanged(caller, &observe_peer(parent.0, pid)?)?;
    let volume = observed?;
    if !operation.uses_shadow() {
        return Ok(None);
    }
    let frame = run_synthetic_shadow(&token, &volume, deadline, operation.captures_fixture())?;
    require_primary_thread()?;
    require_unchanged(caller, &observe_peer(parent.0, pid)?)?;
    Ok(frame)
}

#[cfg(feature = "broker-transport-lab")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(file: *const u16, reserved: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const std::ffi::c_char) -> *mut c_void;
    fn FreeLibrary(module: Handle) -> i32;
}

#[cfg(feature = "broker-transport-lab")]
fn run_synthetic_shadow(
    token: &Owned,
    volume: &super::volume::VolumeLocation,
    deadline: Instant,
    capture: bool,
) -> io::Result<Option<SyntheticShadowFrame>> {
    struct Module(Handle);
    impl Drop for Module {
        fn drop(&mut self) {
            unsafe {
                FreeLibrary(self.0);
            }
        }
    }

    // The opt-in broker lab must be staged in a trusted administrator-controlled
    // directory with its companion DLL. The DLL is never searched for on PATH.
    let executable = std::env::current_exe()?;
    let library = executable.with_file_name("migrasoft_vss_broker_lab.dll");
    let pinned = super::open_content(&library)?;
    if !pinned.metadata()?.is_file() {
        return Err(bad("expected an ordinary shadow lab DLL"));
    }
    // LOAD_LIBRARY_SEARCH_SYSTEM32 restricts dependencies to the system directory.
    let module =
        unsafe { LoadLibraryExW(wide(library.as_os_str()).as_ptr(), ptr::null_mut(), 0x800) };
    if module.is_null() {
        return Err(io::Error::last_os_error());
    }
    let module = Module(module);
    let symbol = if capture {
        c"MigrasoftCaptureSyntheticShadow"
    } else {
        c"MigrasoftVerifySyntheticShadow"
    };
    let address = unsafe { GetProcAddress(module.0, symbol.as_ptr()) };
    if address.is_null() {
        return Err(io::Error::last_os_error());
    }
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Broker shadow approval expired before VSS",
        ));
    }
    let volume_name = wide(&volume.guid_root);
    let mut frame = [0; SYNTHETIC_FRAME_BYTES];
    // SAFETY: both fixed exports borrow the token and GUID for the synchronous
    // call. The capture export also receives one initialized fixed-size buffer.
    let status = unsafe {
        if capture {
            type Capture = unsafe extern "system" fn(*const u16, Handle, u32, *mut u8, u32) -> i32;
            let run: Capture = std::mem::transmute(address);
            run(
                volume_name.as_ptr(),
                token.0,
                volume.serial,
                frame.as_mut_ptr(),
                SYNTHETIC_FRAME_BYTES as u32,
            )
        } else {
            type Verify = unsafe extern "system" fn(*const u16, Handle, u32) -> i32;
            let run: Verify = std::mem::transmute(address);
            run(volume_name.as_ptr(), token.0, volume.serial)
        }
    };
    drop(module);
    drop(pinned);
    if status != 0 {
        return Err(io::Error::other(format!(
            "Synthetic VSS caller verification failed (status {status})"
        )));
    }
    Ok(capture.then_some(frame))
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(owner: Handle, text: *const u16, title: *const u16, style: u32) -> i32;
}

/// Displays a lab review and returns true only on an explicit Yes.
pub fn confirm_lab_review(title: &str, text: &str) -> io::Result<bool> {
    confirm_review(title, text)
}

fn confirm_review(title: &str, text: &str) -> io::Result<bool> {
    const YES_NO_CANCEL: u32 = 0x3;
    const DEFAULT_NO: u32 = 0x100;
    const INFORMATION: u32 = 0x40;
    if title.contains('\0') || text.contains('\0') {
        return Err(bad("invalid review text"));
    }
    let title = wide(title);
    let text = wide(text);
    // SAFETY: both buffers are NUL-terminated and remain live until the call returns.
    let status = unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            YES_NO_CANCEL | DEFAULT_NO | INFORMATION,
        )
    };
    match status {
        6 => Ok(true),
        2 | 7 => Ok(false),
        0 => Err(io::Error::last_os_error()),
        _ => Err(bad("unexpected Windows review response")),
    }
}

// The internal worker exits on timeout or caller loss, dismissing its own
// dialog thread. A delayed Yes never reaches the privileged operation.
fn review_volume_scope(
    parent: &Owned,
    end: Instant,
    scope: &JournalScope,
    snapshot: bool,
) -> io::Result<bool> {
    let (title, action) = if snapshot {
        (
            "Migrasoft snapshot backup",
            "Create a temporary VSS snapshot of",
        )
    } else {
        (
            "Migrasoft NTFS journal status",
            "Read NTFS change-journal status for",
        )
    };
    let text = format!(
        "{action} drive {}:?\nVolume {}\nSerial {:08X}",
        scope.drive(),
        scope.volume_guid(),
        scope.serial()
    );
    review_text(parent, end, title, text)
}

fn review_text(
    parent: &Owned,
    end: Instant,
    title: &'static str,
    text: String,
) -> io::Result<bool> {
    use std::sync::mpsc::{self, RecvTimeoutError};
    let (send, receive) = mpsc::sync_channel(1);
    thread::Builder::new().spawn(move || {
        let _ = send.send(confirm_review(title, &text));
    })?;
    loop {
        if unsafe { WaitForSingleObject(parent.0, 0) } != 258 {
            return Err(bad("Broker caller exited during volume review"));
        }
        let remaining = end.checked_duration_since(Instant::now()).ok_or_else(|| {
            io::Error::new(io::ErrorKind::TimedOut, "Broker volume review expired")
        })?;
        match receive.recv_timeout(remaining.min(Duration::from_millis(50))) {
            Ok(decision) => return decision,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(bad("Broker volume review ended unexpectedly"));
            }
        }
    }
}

fn pipe_name(id: &str) -> io::Result<Vec<u16>> {
    if id.len() != 32
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(bad("invalid broker instance"));
    }
    Ok(wide(format!(r"\\.\pipe\Migrasoft-Broker-{id}")))
}
fn pause(end: Instant) -> io::Result<()> {
    if Instant::now() >= end {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "broker IPC timed out",
        ));
    }
    thread::sleep(Duration::from_millis(20));
    Ok(())
}
fn read_exact(h: &Owned, mut buf: &mut [u8], end: Instant) -> io::Result<()> {
    while !buf.is_empty() {
        if Instant::now() >= end {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "broker read timed out",
            ));
        }
        let mut n = 0;
        let ok = unsafe {
            ReadFile(
                h.0,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut n,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(232) {
                return Err(e);
            }
            pause(end)?;
            continue;
        }
        if n == 0 {
            pause(end)?;
            continue;
        }
        if n as usize > buf.len() {
            return Err(bad("invalid pipe read count"));
        }
        buf = &mut buf[n as usize..];
    }
    Ok(())
}
fn write_all(h: &Owned, mut buf: &[u8], end: Instant) -> io::Result<()> {
    while !buf.is_empty() {
        if Instant::now() >= end {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "broker write timed out",
            ));
        }
        let mut n = 0;
        let ok = unsafe { WriteFile(h.0, buf.as_ptr(), buf.len() as u32, &mut n, ptr::null_mut()) };
        if ok == 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(232) {
                return Err(e);
            }
            pause(end)?;
            continue;
        }
        if n == 0 {
            pause(end)?;
            continue;
        }
        if n as usize > buf.len() {
            return Err(bad("invalid pipe write count"));
        }
        buf = &buf[n as usize..];
    }
    Ok(())
}
fn session(pid: u32) -> io::Result<u32> {
    let mut s = 0;
    unsafe {
        check(ProcessIdToSessionId(pid, &mut s))?;
    }
    Ok(s)
}
#[derive(Clone, Copy)]
#[repr(u8)]
enum Operation {
    Diagnostic = 1,
    JournalStatus = 8,
    #[cfg(feature = "vss-production")]
    FolderSnapshot = 9,
    #[cfg(any(test, feature = "broker-transport-lab"))]
    ScopeEcho = 2,
    #[cfg(feature = "broker-transport-lab")]
    ScopeReview = 3,
    #[cfg(feature = "broker-transport-lab")]
    PathReview = 5,
    #[cfg(feature = "broker-transport-lab")]
    ShadowReview = 6,
    #[cfg(feature = "broker-transport-lab")]
    ShadowCapture = 7,
}

impl Operation {
    fn launch_flag(self) -> &'static str {
        match self {
            Self::Diagnostic => "--internal-broker-diagnostic",
            Self::JournalStatus => "--internal-broker-journal-status",
            #[cfg(feature = "vss-production")]
            Self::FolderSnapshot => "--internal-broker-folder-snapshot",
            #[cfg(any(test, feature = "broker-transport-lab"))]
            Self::ScopeEcho => "--internal-broker-scope-echo",
            #[cfg(feature = "broker-transport-lab")]
            Self::ScopeReview => "--internal-broker-scope-review",
            #[cfg(feature = "broker-transport-lab")]
            Self::PathReview => "--internal-broker-path-check",
            #[cfg(feature = "broker-transport-lab")]
            Self::ShadowReview => "--internal-broker-shadow-check",
            #[cfg(feature = "broker-transport-lab")]
            Self::ShadowCapture => "--internal-broker-shadow-capture",
        }
    }

    fn review(self) -> bool {
        match self {
            Self::JournalStatus => true,
            #[cfg(feature = "vss-production")]
            Self::FolderSnapshot => true,
            #[cfg(feature = "broker-transport-lab")]
            Self::ScopeReview | Self::PathReview | Self::ShadowReview | Self::ShadowCapture => true,
            _ => false,
        }
    }

    #[cfg(feature = "broker-transport-lab")]
    fn reviews_paths(self) -> bool {
        matches!(self, Self::PathReview) || self.uses_shadow()
    }

    #[cfg(feature = "broker-transport-lab")]
    fn uses_shadow(self) -> bool {
        matches!(self, Self::ShadowReview | Self::ShadowCapture)
    }

    #[cfg(feature = "broker-transport-lab")]
    fn captures_fixture(self) -> bool {
        matches!(self, Self::ShadowCapture)
    }

    fn production(self) -> bool {
        match self {
            Self::JournalStatus => true,
            #[cfg(feature = "vss-production")]
            Self::FolderSnapshot => true,
            _ => false,
        }
    }

    fn deadline(self) -> Instant {
        #[cfg(feature = "vss-production")]
        if matches!(self, Self::FolderSnapshot) {
            return Instant::now() + Duration::from_secs(1200);
        }
        Instant::now()
            + if self.review() {
                Duration::from_secs(120)
            } else {
                WAIT
            }
    }

    fn header(self, mut header: [u8; 8]) -> [u8; 8] {
        header[4] = self as u8;
        header
    }
}

fn response(session: u32, operation: Operation) -> [u8; 12] {
    let mut frame = [0; 12];
    frame[..8].copy_from_slice(&operation.header(*b"MSB1\x01\x02\x01\0"));
    frame[8..].copy_from_slice(&session.to_le_bytes());
    frame
}

fn validate_response(frame: &[u8; 12], expected: u32, operation: Operation) -> io::Result<()> {
    if *frame != response(expected, operation) {
        return Err(bad("invalid broker response, operation or session"));
    }
    Ok(())
}

fn review_decision(byte: u8) -> io::Result<bool> {
    match byte {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(bad("invalid broker review decision byte")),
    }
}

type Review = fn(&[u8; 64]) -> io::Result<bool>;

#[derive(Debug)]
pub struct BrokerReport {
    pub worker_pid: u32,
    pub session_id: u32,
}
#[cfg(feature = "broker-transport-lab")]
const SYNTHETIC_FRAME_BYTES: usize = 96;
#[cfg(feature = "broker-transport-lab")]
pub type SyntheticShadowFrame = [u8; SYNTHETIC_FRAME_BYTES];

struct DiagnosticReply {
    report: BrokerReport,
    journal: io::Result<Option<super::usn::Journal>>,
    #[cfg(feature = "vss-production")]
    folder_snapshot: io::Result<Option<Vec<u8>>>,
    #[cfg(feature = "broker-transport-lab")]
    approved: bool,
    #[cfg(feature = "broker-transport-lab")]
    frame: Option<SyntheticShadowFrame>,
}

/// Caller must obtain explicit user consent and supply a cryptographically random instance id.
/// Launches only the current executable and performs a fixed read-only elevation diagnostic.
pub fn diagnostic(id: &str) -> io::Result<BrokerReport> {
    diagnostic_impl(id, Operation::Diagnostic, None, &[]).map(|reply| reply.report)
}

/// Disposable lab only. Echoes an opaque challenge and scope digest.
#[cfg(feature = "broker-transport-lab")]
pub fn diagnostic_scope_echo(id: &str, binding: &[u8; 64]) -> io::Result<BrokerReport> {
    diagnostic_impl(id, Operation::ScopeEcho, Some(binding), &[]).map(|reply| reply.report)
}

/// Disposable lab only. Returns the explicit elevated review of a synthetic scope.
#[cfg(feature = "broker-transport-lab")]
pub fn diagnostic_scope_review(id: &str, binding: &[u8; 64]) -> io::Result<(BrokerReport, bool)> {
    diagnostic_impl(id, Operation::ScopeReview, Some(binding), &[])
        .map(|reply| (reply.report, reply.approved))
}

/// Reviews the caller's disposable fixture paths and echoes their exact transcript.
#[cfg(feature = "broker-transport-lab")]
pub fn diagnostic_path_review(
    id: &str,
    binding: &[u8; 64],
    paths: &ReviewPaths,
    shadow: bool,
) -> io::Result<(BrokerReport, bool)> {
    let operation = if shadow {
        Operation::ShadowReview
    } else {
        Operation::PathReview
    };
    diagnostic_impl(id, operation, Some(binding), paths.as_bytes())
        .map(|reply| (reply.report, reply.approved))
}

/// Return the synthetic payload only after the pinned worker successfully cleans up.
#[cfg(feature = "broker-transport-lab")]
pub fn diagnostic_shadow_capture(
    id: &str,
    binding: &[u8; 64],
    paths: &ReviewPaths,
) -> io::Result<Option<SyntheticShadowFrame>> {
    diagnostic_impl(
        id,
        Operation::ShadowCapture,
        Some(binding),
        paths.as_bytes(),
    )
    .map(|reply| reply.frame)
}

/// Execute the production read-only journal status operation with an approved scope.
pub fn journal_status(
    id: &str,
    challenge: &[u8; 20],
    scope: &JournalScope,
) -> io::Result<Option<super::usn::Journal>> {
    let mut binding = [0; 64];
    binding[..20].copy_from_slice(challenge);
    binding[20..].copy_from_slice(scope.bytes());
    diagnostic_impl(id, Operation::JournalStatus, Some(&binding), &[])
        .and_then(|reply| reply.journal)
}

pub fn worker_journal_status(id: &str, parent: u32) -> io::Result<()> {
    worker_impl(id, parent, Operation::JournalStatus, None)
}

#[cfg(feature = "vss-production")]
pub fn folder_snapshot(
    id: &str,
    challenge: &[u8; 20],
    roots: &[SnapshotRoot],
    components: bool,
    capture: &mut dyn FnMut(&[u32]) -> io::Result<()>,
) -> io::Result<Option<Vec<u8>>> {
    let mut binding = [0; 64];
    binding[..20].copy_from_slice(challenge);
    let scope = snapshot::encode(roots, components)?;
    broker_exchange(
        id,
        Operation::FolderSnapshot,
        Some(&binding),
        &scope,
        Some(capture),
    )?
    .folder_snapshot
}

#[cfg(feature = "vss-production")]
pub fn worker_folder_snapshot(id: &str, parent: u32) -> io::Result<()> {
    worker_impl(id, parent, Operation::FolderSnapshot, None)
}

type SnapshotCapture<'a> = Option<&'a mut dyn FnMut(&[u32]) -> io::Result<()>>;

fn diagnostic_impl(
    id: &str,
    operation: Operation,
    binding: Option<&[u8; 64]>,
    review_paths: &[u8],
) -> io::Result<DiagnosticReply> {
    broker_exchange(id, operation, binding, review_paths, None)
}

fn broker_exchange(
    id: &str,
    operation: Operation,
    binding: Option<&[u8; 64]>,
    review_paths: &[u8],
    capture: SnapshotCapture<'_>,
) -> io::Result<DiagnosticReply> {
    #[cfg(not(feature = "vss-production"))]
    let _ = capture;
    let parent = observe_current()?;
    if parent.elevated {
        return Err(bad("reopen Migrasoft without elevation"));
    }
    let name = pipe_name(id)?;
    let sid = &parent.sid;
    let administrators = if operation.production() {
        ""
    } else {
        "(A;;0x00100183;;;BA)"
    };
    let sddl = wide(format!("D:P(A;;GA;;;SY)(A;;GA;;;{sid}){administrators}"));
    let mut sd = ptr::null_mut();
    unsafe {
        check(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut sd,
            ptr::null_mut(),
        ))?;
    }
    let sd = Local(sd);
    if sd.0.is_null() {
        return Err(bad("missing pipe descriptor"));
    }
    let mut sa = SecurityAttributes {
        length: std::mem::size_of::<SecurityAttributes>() as u32,
        descriptor: sd.0,
        inherit: 0,
    };
    // Duplex, first instance, byte mode, nonblocking, local clients only, one instance.
    let pipe = Owned::new(unsafe {
        CreateNamedPipeW(name.as_ptr(), 0x00080003, 0x9, 1, 4096, 4096, 0, &mut sa)
    })?;
    let exe = std::env::current_exe()?;
    let directory = exe
        .parent()
        .ok_or_else(|| bad("missing executable directory"))?;
    let image = operation
        .production()
        .then(|| pin_image(&exe))
        .transpose()?;
    let exe_w = wide(exe.as_os_str());
    let dir_w = wide(directory.as_os_str());
    let verb = wide("runas");
    let args = wide(format!(
        "{} {id} {}",
        operation.launch_flag(),
        std::process::id()
    ));
    let _com = Com::init()?;
    // SAFETY: zero initialization is valid for this C struct; all used pointers live across the call.
    let mut info: ShellInfo = unsafe { std::mem::zeroed() };
    info.size = std::mem::size_of::<ShellInfo>() as u32;
    info.mask = 0x40 | 0x100 | 0x400;
    info.verb = verb.as_ptr();
    info.file = exe_w.as_ptr();
    info.parameters = args.as_ptr();
    info.directory = dir_w.as_ptr();
    info.show = 0;
    unsafe {
        check(ShellExecuteExW(&mut info))?;
    }
    let child = Owned::new(info.process)?;
    let pid = unsafe { GetProcessId(child.0) };
    if pid == 0 || pid == std::process::id() {
        return Err(bad("invalid launched process"));
    }
    let end = operation.deadline();
    loop {
        if unsafe { WaitForSingleObject(child.0, 0) } != 258 {
            return Err(bad("worker exited before handshake"));
        }
        let ok = unsafe { ConnectNamedPipe(pipe.0, ptr::null_mut()) };
        if ok != 0 {
            break;
        }
        let e = io::Error::last_os_error();
        match e.raw_os_error() {
            Some(535) => break,
            Some(536) => pause(end)?,
            _ => return Err(e),
        }
    }
    let mut actual = 0;
    unsafe {
        check(GetNamedPipeClientProcessId(pipe.0, &mut actual))?;
    }
    if actual != pid
        || session(actual)? != parent.session
        || unsafe { WaitForSingleObject(child.0, 0) } != 258
    {
        return Err(bad("unexpected named pipe client"));
    }
    let worker = observe_peer(child.0, pid)?;
    require_peer(&worker, &parent)?;
    if let Some((_, identity)) = &image {
        verify_peer_image(child.0, identity)?;
    }
    require_unchanged(&parent, &observe_current()?)?;
    write_all(&pipe, &operation.header(REQUEST), end)?;
    if let Some(binding) = binding {
        write_all(&pipe, binding, end)?;
    }
    write_all(&pipe, review_paths, end)?;
    let mut reply = [0; 12];
    read_exact(&pipe, &mut reply, end)?;
    validate_response(&reply, parent.session, operation)?;
    if let Some(binding) = binding {
        let mut echoed = [0; 64];
        read_exact(&pipe, &mut echoed, end)?;
        if &echoed != binding {
            return Err(bad("broker binding echo mismatch"));
        }
    }
    #[cfg(feature = "broker-transport-lab")]
    if operation.reviews_paths() {
        let mut echoed = [0; PATH_REVIEW_BYTES];
        read_exact(&pipe, &mut echoed, end)?;
        if echoed != review_paths {
            return Err(bad("broker review paths changed"));
        }
    }
    #[cfg(feature = "vss-production")]
    if matches!(operation, Operation::FolderSnapshot) {
        let mut echoed = vec![0; review_paths.len()];
        read_exact(&pipe, &mut echoed, end)?;
        if echoed != review_paths {
            return Err(bad("Snapshot scope echo mismatch"));
        }
    }
    let _approved = if operation.review() {
        let mut decision = [0];
        read_exact(&pipe, &mut decision, end)?;
        review_decision(decision[0])?
    } else {
        false
    };
    let journal = if _approved && matches!(operation, Operation::JournalStatus) {
        let mut status = [0];
        read_exact(&pipe, &mut status, end)?;
        if review_decision(status[0])? {
            let mut bytes = [0; RESULT_BYTES];
            read_exact(&pipe, &mut bytes, end)?;
            super::usn::parse_query(&bytes).map(Some)
        } else {
            let mut bytes = [0; 4];
            read_exact(&pipe, &mut bytes, end)?;
            let code = i32::from_le_bytes(bytes);
            let message = if code == 0 {
                "Volume identity or journal data could not be verified".into()
            } else {
                io::Error::from_raw_os_error(code).to_string()
            };
            Err(io::Error::other(format!(
                "Could not query the approved NTFS journal: {message}"
            )))
        }
    } else {
        Ok(None)
    };
    #[cfg(feature = "vss-production")]
    let folder_snapshot = if _approved && matches!(operation, Operation::FolderSnapshot) {
        let mut count = [0];
        read_exact(&pipe, &mut count, end)?;
        let copied = if count[0] == 0 {
            Err(bad(
                "VSS snapshot selection, creation or writer coordination failed",
            ))
        } else {
            if count[0] != review_paths[0] {
                return Err(bad("VSS shadow count does not match approved roots"));
            }
            let mut devices = Vec::with_capacity(count[0].into());
            for _ in 0..count[0] {
                let mut number = [0; 4];
                read_exact(&pipe, &mut number, end)?;
                let number = u32::from_le_bytes(number);
                if number == 0 {
                    return Err(bad("Invalid VSS device"));
                }
                devices.push(number);
            }
            require_unchanged(&worker, &observe_peer(child.0, pid)?)?;
            require_unchanged(&parent, &observe_current()?)?;
            let result = capture.ok_or_else(|| bad("Missing snapshot consumer"))?(&devices);
            write_all(&pipe, &[u8::from(result.is_ok())], end)?;
            result
        };
        let mut terminal = [0; 4];
        read_exact(&pipe, &mut terminal, end)?;
        match i32::from_le_bytes(terminal) {
            0 => {
                let mut length = [0; 4];
                read_exact(&pipe, &mut length, end)?;
                let length = u32::from_le_bytes(length) as usize;
                if length > snapshot::MAX_ARTIFACT || ((length != 0) != (review_paths[1] == 1)) {
                    return Err(bad("Invalid VSS writer metadata length"));
                }
                let mut artifact = vec![0; length];
                read_exact(&pipe, &mut artifact, end)?;
                copied.map(|()| Some(artifact))
            }
            5 => Err(bad("VSS could not confirm deletion of its snapshot set")),
            6 => Ok(None),
            7 => copied.and(Err(bad("VSS snapshot consumer did not complete"))),
            8 => Err(bad(
                "No eligible VSS writer components cover the selected folders. Review complete component data locations.",
            )),
            _ => Err(bad("VSS snapshot or writer verification failed")),
        }
    } else {
        Ok(None)
    };
    #[cfg(feature = "broker-transport-lab")]
    let frame = if _approved && operation.captures_fixture() {
        let mut frame = [0; SYNTHETIC_FRAME_BYTES];
        read_exact(&pipe, &mut frame, end)?;
        Some(frame)
    } else {
        None
    };
    require_unchanged(&worker, &observe_peer(child.0, pid)?)?;
    require_unchanged(&parent, &observe_current()?)?;
    write_all(&pipe, &operation.header(ACK), end)?;
    // Wait for the fixed worker to acknowledge by exiting; do not terminate unrelated processes.
    while unsafe { WaitForSingleObject(child.0, 0) } == 258 {
        pause(end)?;
    }
    let result = unsafe { WaitForSingleObject(child.0, 0) };
    if result != 0 {
        return Err(bad("worker exit not observed"));
    }
    let mut exit_code = 0;
    unsafe {
        check(GetExitCodeProcess(child.0, &mut exit_code))?;
    }
    if exit_code != 0 {
        return Err(bad("worker handshake failed"));
    }
    require_unchanged(&parent, &observe_current()?)?;
    Ok(DiagnosticReply {
        report: BrokerReport {
            worker_pid: pid,
            session_id: parent.session,
        },
        journal,
        #[cfg(feature = "vss-production")]
        folder_snapshot,
        #[cfg(feature = "broker-transport-lab")]
        approved: _approved,
        #[cfg(feature = "broker-transport-lab")]
        frame,
    })
}
/// Invoked before starting WebView. No caller-supplied paths or operations are accepted.
pub fn worker(id: &str, parent_pid: u32) -> io::Result<()> {
    worker_impl(id, parent_pid, Operation::Diagnostic, None)
}

/// Entry point for the isolated scope echo executable.
#[cfg(feature = "broker-transport-lab")]
pub fn worker_scope_echo(id: &str, parent_pid: u32) -> io::Result<()> {
    worker_impl(id, parent_pid, Operation::ScopeEcho, None)
}

/// Entry point for the isolated, read-only synthetic review executable.
#[cfg(feature = "broker-transport-lab")]
pub fn worker_scope_review(
    id: &str,
    parent_pid: u32,
    review: fn(&[u8; 64]) -> io::Result<bool>,
) -> io::Result<()> {
    worker_impl(id, parent_pid, Operation::ScopeReview, Some(review))
}

/// Entry point for disposable live-fixture review under the pinned caller token.
#[cfg(feature = "broker-transport-lab")]
pub fn worker_path_review(id: &str, parent_pid: u32, shadow: bool) -> io::Result<()> {
    let operation = if shadow {
        Operation::ShadowReview
    } else {
        Operation::PathReview
    };
    worker_impl(id, parent_pid, operation, None)
}

#[cfg(feature = "broker-transport-lab")]
pub fn worker_shadow_capture(id: &str, parent_pid: u32) -> io::Result<()> {
    worker_impl(id, parent_pid, Operation::ShadowCapture, None)
}

fn worker_impl(
    id: &str,
    parent_pid: u32,
    operation: Operation,
    review: Option<Review>,
) -> io::Result<()> {
    let name = pipe_name(id)?;
    let local = observe_current()?;
    if !local.elevated
        || parent_pid == 0
        || parent_pid == std::process::id()
        || session(parent_pid)? != local.session
    {
        return Err(bad("worker requires elevation and same-session parent"));
    }
    // Pin the requesting process before connecting; no debug or impersonation rights.
    let parent = Owned::new(unsafe { OpenProcess(PROCESS_QUERY_AND_WAIT, 0, parent_pid) })?;
    let caller = observe_peer(parent.0, parent_pid)?;
    require_peer(&caller, &local)?;
    let _image = if operation.production() {
        let pinned = pin_image(&std::env::current_exe()?)?;
        verify_peer_image(parent.0, &pinned.1)?;
        Some(pinned)
    } else {
        None
    };
    // SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION: prevent server impersonation of elevated client.
    let pipe = Owned::new(unsafe {
        CreateFileW(
            name.as_ptr(),
            CLIENT_ACCESS,
            0,
            ptr::null_mut(),
            3,
            0x00110000,
            ptr::null_mut(),
        )
    })?;
    let mut server = 0;
    unsafe {
        check(GetNamedPipeServerProcessId(pipe.0, &mut server))?;
    }
    if server != parent_pid || session(server)? != local.session {
        return Err(bad("unexpected named pipe server"));
    }
    let mut mode = 1;
    unsafe {
        check(SetNamedPipeHandleState(
            pipe.0,
            &mut mode,
            ptr::null_mut(),
            ptr::null_mut(),
        ))?;
    }
    let end = operation.deadline();
    let mut request = [0; 8];
    read_exact(&pipe, &mut request, end)?;
    if request != operation.header(REQUEST) {
        return Err(bad("unsupported broker operation"));
    }
    let mut binding = [0; 64];
    let has_binding = !matches!(operation, Operation::Diagnostic);
    if has_binding {
        read_exact(&pipe, &mut binding, end)?;
    }
    #[cfg(feature = "vss-production")]
    if matches!(operation, Operation::FolderSnapshot) {
        let snapshot = SnapshotSession {
            pipe: &pipe,
            parent: &parent,
            parent_pid,
            caller: &caller,
            local: &local,
            end,
        };
        return snapshot.run(&binding);
    }
    let journal_scope = if matches!(operation, Operation::JournalStatus) {
        let bytes: [u8; SCOPE_BYTES] = binding[20..]
            .try_into()
            .map_err(|_| bad("Invalid journal authorization frame"))?;
        Some(JournalScope::from_bytes(bytes)?)
    } else {
        None
    };
    #[cfg(feature = "broker-transport-lab")]
    let review_paths = if operation.reviews_paths() {
        let mut bytes = [0; PATH_REVIEW_BYTES];
        read_exact(&pipe, &mut bytes, end)?;
        Some(ReviewPaths::from_bytes(bytes)?)
    } else {
        None
    };
    require_unchanged(&caller, &observe_peer(parent.0, parent_pid)?)?;
    require_unchanged(&local, &observe_current()?)?;
    let answer = review.map(|callback| callback(&binding)).transpose()?;
    let journal = if let Some(scope) = &journal_scope {
        if JournalScope::observe(scope.drive())? != *scope {
            return Err(bad("The selected volume changed"));
        }
        let approved = review_volume_scope(&parent, end, scope, false)?;
        if approved {
            if Instant::now() >= end {
                return Err(bad("Broker review expired"));
            }
            require_unchanged(&caller, &observe_peer(parent.0, parent_pid)?)?;
            require_unchanged(&local, &observe_current()?)?;
            Some(scope.query())
        } else {
            None
        }
    } else {
        None
    };
    let answer = journal_scope.as_ref().map(|_| journal.is_some()).or(answer);
    #[cfg(feature = "broker-transport-lab")]
    let (answer, fixture) = if let Some(paths) = &review_paths {
        let approved = confirm_lab_review(
            "Migrasoft elevated VSS path review lab",
            &paths.dialog_text(operation.uses_shadow(), operation.captures_fixture())?,
        )?;
        let mut fixture = None;
        if approved {
            if Instant::now() >= end {
                return Err(bad("broker review expired"));
            }
            require_unchanged(&local, &observe_current()?)?;
            fixture =
                verify_review_under_caller(&parent, parent_pid, &caller, paths, operation, end)?;
            if operation.captures_fixture() != fixture.is_some() {
                return Err(bad("missing or unexpected synthetic shadow frame"));
            }
        }
        (Some(approved), fixture)
    } else {
        (answer, None)
    };
    let decision = if let Some(answer) = answer {
        require_unchanged(&caller, &observe_peer(parent.0, parent_pid)?)?;
        require_unchanged(&local, &observe_current()?)?;
        Some(u8::from(answer))
    } else {
        None
    };
    write_all(&pipe, &response(local.session, operation), end)?;
    if has_binding {
        write_all(&pipe, &binding, end)?;
    }
    #[cfg(feature = "broker-transport-lab")]
    if let Some(paths) = &review_paths {
        write_all(&pipe, paths.as_bytes(), end)?;
    }
    if let Some(byte) = decision {
        write_all(&pipe, &[byte], end)?;
    }
    if let Some(result) = journal {
        match result {
            Ok(journal) => {
                write_all(&pipe, &[1], end)?;
                write_all(&pipe, &broker_journal::encode(&journal), end)?;
            }
            Err(error) => {
                write_all(&pipe, &[0], end)?;
                write_all(
                    &pipe,
                    &error.raw_os_error().unwrap_or_default().to_le_bytes(),
                    end,
                )?;
            }
        }
    }
    #[cfg(feature = "broker-transport-lab")]
    if let Some(frame) = fixture {
        write_all(&pipe, &frame, end)?;
    }
    let mut ack = [0; 8];
    read_exact(&pipe, &mut ack, end)?;
    if ack != operation.header(ACK) {
        return Err(bad("invalid broker acknowledgement"));
    }
    require_unchanged(&caller, &observe_peer(parent.0, parent_pid)?)?;
    require_unchanged(&local, &observe_current()?)
}
#[cfg(feature = "vss-production")]
struct SnapshotSession<'a> {
    pipe: &'a Owned,
    parent: &'a Owned,
    parent_pid: u32,
    caller: &'a PeerIdentity,
    local: &'a PeerIdentity,
    end: Instant,
}

#[cfg(feature = "vss-production")]
#[repr(C)]
struct NativeSnapshotRoot {
    volume: *const u16,
    path: *const u16,
    serial: u32,
}

#[cfg(feature = "vss-production")]
unsafe extern "C" {
    fn MigrasoftSnapshotFolders(
        roots: *const NativeSnapshotRoot,
        count: u32,
        components: i32,
        callback: extern "C" fn(i32, *const c_void, u32, *mut c_void) -> i32,
        context: *mut c_void,
    ) -> i32;
}

#[cfg(feature = "vss-production")]
struct SnapshotCallback<'a> {
    session: &'a SnapshotSession<'a>,
    roots: usize,
    device_sent: bool,
    artifact: Vec<u8>,
}

#[cfg(feature = "vss-production")]
extern "C" fn snapshot_callback(
    kind: i32,
    data: *const c_void,
    size: u32,
    context: *mut c_void,
) -> i32 {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let result = catch_unwind(AssertUnwindSafe(|| -> io::Result<bool> {
        if data.is_null() || context.is_null() {
            return Err(bad("Missing VSS callback data"));
        }
        // SAFETY: the synchronous requester supplies borrowed buffers of the
        // given element count and the live callback state until this call returns.
        let state = unsafe { &mut *context.cast::<SnapshotCallback<'_>>() };
        let size = size as usize;
        let session = state.session;
        session.verify()?;
        match kind {
            1 if size > 0 && size <= 2048 && !state.device_sent => {
                let words = unsafe { std::slice::from_raw_parts(data.cast::<u16>(), size) };
                let display =
                    String::from_utf16(words).map_err(|_| bad("Invalid VSS component review"))?;
                let deadline = session.end.min(Instant::now() + Duration::from_secs(120));
                review_text(
                    session.parent,
                    deadline,
                    "Migrasoft VSS writer components",
                    display,
                )
            }
            2 if size == state.roots && !state.device_sent => {
                let devices = unsafe { std::slice::from_raw_parts(data.cast::<u32>(), size) };
                let mut bytes = vec![size as u8];
                for device in devices {
                    bytes.extend(device.to_le_bytes());
                }
                write_all(session.pipe, &bytes, session.end)?;
                state.device_sent = true;
                let mut response = [0];
                read_exact(session.pipe, &mut response, session.end)?;
                session.verify()?;
                review_decision(response[0])
            }
            3 if state.device_sent
                && state.artifact.is_empty()
                && (1..=snapshot::MAX_ARTIFACT).contains(&size) =>
            {
                state.artifact.extend_from_slice(unsafe {
                    std::slice::from_raw_parts(data.cast::<u8>(), size)
                });
                Ok(true)
            }
            _ => Err(bad("Unexpected VSS callback")),
        }
    }));
    i32::from(matches!(result, Ok(Ok(true))))
}

#[cfg(feature = "vss-production")]
impl SnapshotSession<'_> {
    fn verify(&self) -> io::Result<()> {
        require_unchanged(self.caller, &observe_peer(self.parent.0, self.parent_pid)?)?;
        require_unchanged(self.local, &observe_current()?)
    }

    fn run(&self, binding: &[u8; 64]) -> io::Result<()> {
        if binding[20..] != [0; 44] {
            return Err(bad("Invalid VSS binding"));
        }
        let (roots, components, encoded) = snapshot::read(self.pipe, self.end)?;
        let verify_scopes = || -> io::Result<()> {
            self.verify()?;
            for root in &roots {
                if JournalScope::observe(root.scope.drive())? != root.scope {
                    return Err(bad("A selected snapshot volume changed"));
                }
            }
            Ok(())
        };
        verify_scopes()?;
        let approval_end = self.end.min(Instant::now() + Duration::from_secs(120));
        let mut text = String::from(
            "Create one temporary VSS snapshot set for these folders?
",
        );
        for root in &roots {
            use std::fmt::Write as _;
            let _ = write!(
                text,
                "
{}
{} ({:08X})
",
                root.full_path(),
                root.scope.volume_guid(),
                root.scope.serial()
            );
        }
        let approved = review_text(
            self.parent,
            approval_end,
            "Migrasoft VSS folder backup",
            text,
        )?;
        self.verify()?;
        let operation = Operation::FolderSnapshot;
        write_all(
            self.pipe,
            &response(self.local.session, operation),
            self.end,
        )?;
        write_all(self.pipe, binding, self.end)?;
        write_all(self.pipe, &encoded, self.end)?;
        write_all(self.pipe, &[u8::from(approved)], self.end)?;
        if approved {
            if Instant::now() >= approval_end {
                return Err(bad("VSS consent expired"));
            }
            verify_scopes()?;
            let mut state = SnapshotCallback {
                session: self,
                roots: roots.len(),
                device_sent: false,
                artifact: Vec::new(),
            };
            let strings: Vec<_> = roots
                .iter()
                .map(|root| (wide(root.scope.volume_guid()), wide(root.full_path())))
                .collect();
            let native: Vec<_> = roots
                .iter()
                .zip(&strings)
                .map(|(root, (volume, path))| NativeSnapshotRoot {
                    volume: volume.as_ptr(),
                    path: path.as_ptr(),
                    serial: root.scope.serial(),
                })
                .collect();
            // SAFETY: the synchronous requester borrows these buffers and state only for the call.
            let status = unsafe {
                MigrasoftSnapshotFolders(
                    native.as_ptr(),
                    native.len() as u32,
                    i32::from(components),
                    snapshot_callback,
                    (&mut state as *mut SnapshotCallback<'_>).cast(),
                )
            };
            if !state.device_sent {
                write_all(self.pipe, &[0], self.end)?;
            }
            write_all(self.pipe, &status.to_le_bytes(), self.end)?;
            if status == 0 {
                write_all(
                    self.pipe,
                    &(state.artifact.len() as u32).to_le_bytes(),
                    self.end,
                )?;
                write_all(self.pipe, &state.artifact, self.end)?;
            }
        }
        let mut ack = [0; 8];
        read_exact(self.pipe, &mut ack, self.end)?;
        if ack != operation.header(ACK) {
            return Err(bad("Invalid VSS broker acknowledgement"));
        }
        self.verify()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "vss-production")]
    #[test]
    fn snapshot_operation_is_separate_from_journal_status() {
        let operation = Operation::FolderSnapshot;
        assert_eq!(operation.header(REQUEST), *b"MSB1\x09\x01\0\0");
        assert!(validate_response(&response(7, Operation::JournalStatus), 7, operation).is_err());
        assert!(snapshot::encode(&[], false).is_err());
    }

    #[test]
    fn pipe_name_is_strict() {
        assert!(pipe_name("0123456789abcdef0123456789abcdef").is_ok());
        for s in [
            "",
            "../../test",
            "0123456789abcdef0123456789abcdeF",
            "0123456789abcdef0123456789abcdeg",
        ] {
            assert!(pipe_name(s).is_err());
        }
    }
    #[test]
    fn fixed_response_is_bound_to_session() {
        let b = response(7, Operation::Diagnostic);
        assert!(validate_response(&b, 7, Operation::Diagnostic).is_ok());
        assert!(validate_response(&b, 8, Operation::Diagnostic).is_err());
        for i in 0..b.len() {
            let mut c = b;
            c[i] ^= 1;
            assert!(validate_response(&c, 7, Operation::Diagnostic).is_err());
        }
    }
    #[test]
    fn scope_echo_response_is_separate_from_existing_diagnostic() {
        assert_eq!(Operation::ScopeEcho.header(REQUEST), *b"MSB1\x02\x01\0\0");
        assert_eq!(Operation::ScopeEcho.header(ACK), *b"MSB1\x02\x03\0\0");
        let echo = response(7, Operation::ScopeEcho);
        assert!(validate_response(&echo, 7, Operation::ScopeEcho).is_ok());
        assert!(validate_response(&echo, 7, Operation::Diagnostic).is_err());
        assert!(
            validate_response(&response(7, Operation::Diagnostic), 7, Operation::ScopeEcho)
                .is_err()
        );
        assert!(validate_response(&echo, 8, Operation::ScopeEcho).is_err());
    }
    #[test]
    fn production_journal_protocol_is_separate_from_the_diagnostic() {
        assert_eq!(
            Operation::JournalStatus.header(REQUEST),
            *b"MSB1\x08\x01\0\0"
        );
        let response = response(7, Operation::JournalStatus);
        assert!(validate_response(&response, 7, Operation::JournalStatus).is_ok());
        assert!(validate_response(&response, 7, Operation::Diagnostic).is_err());
        assert!(validate_response(&response, 8, Operation::JournalStatus).is_err());
        assert!(Operation::JournalStatus.review());
    }

    #[test]
    fn review_decision_only_accepts_binary_values() {
        assert!(!review_decision(0).unwrap());
        assert!(review_decision(1).unwrap());
        for byte in 2..=255 {
            assert!(review_decision(byte).is_err());
        }
    }

    #[cfg(feature = "broker-transport-lab")]
    #[test]
    fn review_response_cannot_be_used_as_scope_echo() {
        let review = response(7, Operation::ScopeReview);
        assert!(validate_response(&review, 7, Operation::ScopeReview).is_ok());
        assert!(validate_response(&review, 7, Operation::ScopeEcho).is_err());
        assert!(validate_response(&review, 7, Operation::Diagnostic).is_err());
    }
    #[cfg(feature = "broker-transport-lab")]
    #[test]
    fn path_review_response_is_bound_to_its_operation() {
        let path_review = response(7, Operation::PathReview);
        for other in [
            Operation::Diagnostic,
            Operation::ScopeEcho,
            Operation::ScopeReview,
            Operation::ShadowReview,
            Operation::ShadowCapture,
        ] {
            assert!(validate_response(&path_review, 7, other).is_err());
            assert!(validate_response(&response(7, other), 7, Operation::PathReview).is_err());
        }
        assert!(validate_response(&path_review, 7, Operation::PathReview).is_ok());
    }
    #[test]
    fn client_access_does_not_grant_create_instance() {
        assert_eq!(CLIENT_ACCESS & 4, 0);
        assert_eq!(CLIENT_ACCESS & 3, 3);
    }
    fn sample_peer(elevated: bool) -> PeerIdentity {
        let id = Luid { low: 5, high: 0 };
        PeerIdentity {
            sid: "S-1-5-21-1".into(),
            session: 7,
            elevated,
            stamp: TokenStamp {
                instance: id,
                logon: id,
                modified: id,
            },
        }
    }

    #[test]
    fn peer_policy_rejects_mismatches() {
        let local = sample_peer(false);
        let mut peer = sample_peer(true);
        assert!(require_peer(&peer, &local).is_ok());
        peer.session += 1;
        assert!(require_peer(&peer, &local).is_err());
        peer.session = local.session;
        peer.sid.push_str("-2");
        assert!(require_peer(&peer, &local).is_err());
        assert!(require_peer(&local, &local).is_err());
    }

    #[test]
    fn changed_token_stamp_is_rejected_even_if_sid_session_and_elevation_match() {
        let expected = sample_peer(true);
        assert!(require_unchanged(&expected, &sample_peer(true)).is_ok());
        let changed = Luid { low: 6, high: 0 };
        let mut replaced = sample_peer(true);
        replaced.stamp.instance = changed;
        let mut relogged = sample_peer(true);
        relogged.stamp.logon = changed;
        let mut modified = sample_peer(true);
        modified.stamp.modified = changed;
        for observed in [replaced, relogged, modified] {
            assert!(require_unchanged(&expected, &observed).is_err());
        }
    }

    #[test]
    fn current_primary_token_is_stable_and_canonical() {
        let identity = observe_current().unwrap();
        assert!(identity.sid.starts_with("S-1-"));
        assert_eq!(identity, observe_current().unwrap());
    }
    #[test]
    fn current_thread_impersonation_is_rejected() {
        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn ImpersonateSelf(level: i32) -> i32;
            fn RevertToSelf() -> i32;
        }

        thread::spawn(|| {
            require_primary_thread().unwrap();
            // SecurityImpersonation gives this test thread an impersonation token.
            check(unsafe { ImpersonateSelf(2) }).unwrap();
            let identity = observe_current();
            check(unsafe { RevertToSelf() }).unwrap();
            let error = identity.unwrap_err();
            assert_eq!(error.to_string(), "broker thread is impersonating");
            require_primary_thread().unwrap();
        })
        .join()
        .unwrap();
    }
}
