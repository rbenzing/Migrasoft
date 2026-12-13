//! Explicit offline Git bundle migration. No checkout or worktree execution.
//! The selected Git installation, source repository and staging parent must be trusted.
use crate::{adapter::valid_component, developer::{Kind, MAX_TOTAL}, repository::{check_ancestors, checked_meta, existing_dir}};
use serde::Serialize;
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap, fs::{self,File}, io::{self,Read,Seek,SeekFrom}, path::{Path,PathBuf}, process::{Command,Stdio}, time::{Duration,Instant}};
const MAX_OUTPUT:usize=2*1024*1024;
const MAX_REFS:usize=10_000;
const TIMEOUT:Duration=Duration::from_secs(30*60);
fn bad(s:&str)->io::Error{io::Error::other(s)}
#[derive(Debug,Serialize)]pub struct ExportReport{pub path:String,pub sha256:String,pub bytes:u64,pub refs:usize}
#[derive(Debug,Serialize)]pub struct RestoreReport{pub repository:String,pub sha256:String,pub refs:usize,pub verified:bool}
fn ordinary(p:&Path)->io::Result<()> {
    if !p.is_absolute()||p.components().any(|c|matches!(c,std::path::Component::ParentDir|std::path::Component::CurDir))||p.components().any(|c|matches!(c,std::path::Component::Normal(n) if !n.to_str().is_some_and(valid_component))){return Err(bad("Ordinary absolute local path required"));}
    #[cfg(windows)] if !p.to_str().is_some_and(migrasoft_winfs::local_drive){return Err(bad("Local drive required"));}
    Ok(())
}
fn normal_user()->io::Result<()>{
    #[cfg(windows)] if migrasoft_winfs::inspect_current_token()?.elevated{return Err(bad("Reopen without elevation for Git operations"));}
    Ok(())
}
fn pin_git(exe:&Path)->io::Result<File>{ordinary(exe)?;check_ancestors(exe)?;if !checked_meta(exe)?.is_file(){return Err(bad("Explicit trusted Git executable required"));}
    #[cfg(windows)]{if !exe.file_name().and_then(|x|x.to_str()).is_some_and(|x|x.eq_ignore_ascii_case("git.exe")){return Err(bad("Select the trusted installed git.exe"));}migrasoft_winfs::open_content(exe)}
    #[cfg(not(windows))]{File::open(exe)}
}
fn fresh_dir(p:&Path,source:&Path)->io::Result<PathBuf>{ordinary(p)?;let parent=p.parent().ok_or_else(||bad("Destination parent required"))?;let canon=existing_dir(parent)?;let src=fs::canonicalize(source)?;
    // On Windows compare case-insensitively; a trusted, quiescent parent is required.
    #[cfg(windows)]let overlaps=canon.to_string_lossy().to_uppercase().starts_with(&src.to_string_lossy().to_uppercase());
    #[cfg(not(windows))]let overlaps=canon.starts_with(&src);
    if overlaps{return Err(bad("Destination parent must be outside the source"));}
    fs::create_dir(p)?;check_ancestors(p)?;Ok(p.to_path_buf())}
fn git(exe:&Path,cwd:&Path,hooks:&Path,args:&[&std::ffi::OsStr],local:bool,capture:bool)->io::Result<Vec<u8>>{
    let mut cmd=Command::new(exe);cmd.current_dir(cwd).stdin(Stdio::null()).stderr(Stdio::null()).stdout(if capture{Stdio::piped()}else{Stdio::null()});
    // Never inherit Git-specific configuration/credential/transport environment overrides.
    for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    cmd.env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_TERMINAL_PROMPT","0").env("GIT_NO_REPLACE_OBJECTS","1").env("GIT_NO_LAZY_FETCH","1").env("GIT_OPTIONAL_LOCKS","0").env("GIT_ALLOW_PROTOCOL",if local{"file"}else{""});
    let mut hook=std::ffi::OsString::from("core.hooksPath=");hook.push(hooks);
    cmd.args(["-c","protocol.allow=never","-c","credential.helper=","-c","fetch.recurseSubmodules=false","-c","gc.auto=0","-c"]).arg(hook).args(args);
    #[cfg(windows)] {use std::os::windows::process::CommandExt;cmd.creation_flags(0x08000000);}
    let mut child=cmd.spawn()?;
    // Bounded output reader; no untrusted output is returned to the UI on failure.
    let reader=child.stdout.take().map(|stdout|{let(tx,rx)=std::sync::mpsc::sync_channel(1);std::thread::spawn(move||{let mut b=Vec::new();let r=stdout.take((MAX_OUTPUT+1)as u64).read_to_end(&mut b).map(|_|b);let _=tx.send(r);});rx});
    let start=Instant::now();loop{match child.try_wait(){Ok(Some(s)) if s.success()=>break,Ok(Some(_))=>return Err(bad("Git operation failed; inspect retained staging data manually")),Ok(None)=>{},Err(e)=>{let _=child.kill();let _=child.wait();return Err(e);}}
        if start.elapsed()>=TIMEOUT{let _=child.kill();let _=child.wait();return Err(bad("Git command timed out; inspect staging before retry"));}std::thread::sleep(Duration::from_millis(25));}
    let b=match reader{Some(rx)=>rx.recv_timeout(Duration::from_secs(5)).map_err(|_|bad("Git output did not close"))??,None=>Vec::new()};if b.len()>MAX_OUTPUT{return Err(bad("Git reference output exceeds limit"));}Ok(b)
}
type Refs=BTreeMap<String,String>;
fn refs(bytes:&[u8])->io::Result<Refs>{let text=std::str::from_utf8(bytes).map_err(|_|bad("Unsupported Git reference encoding"))?;let mut out=Refs::new();let mut width=None;for line in text.lines(){let (oid,name)=line.split_once(' ').ok_or_else(||bad("Malformed Git reference output"))?;
    if !matches!(oid.len(),40|64)||width.is_some_and(|w|w!=oid.len())||!oid.bytes().all(|x|x.is_ascii_digit()||(b'a'..=b'f').contains(&x))||oid.bytes().all(|x|x==b'0')||name.is_empty()||name.len()>1024||name.chars().any(|c|c.is_whitespace()||c.is_control())||!(name=="HEAD"||name.starts_with("refs/"))||name.starts_with("refs/replace/")||out.len()>=MAX_REFS||out.insert(name.to_owned(),oid.to_owned()).is_some(){return Err(bad("Unsupported or ambiguous Git reference"));}width=Some(oid.len());}
    if !out.contains_key("HEAD")||out.len()<2{return Err(bad("Nonempty Git repository with HEAD and refs required"));}Ok(out)}
fn hash(file:&mut File)->io::Result<(u64,String)>{file.seek(SeekFrom::Start(0))?;let before=file.metadata()?;if before.len()==0||before.len()>MAX_TOTAL{return Err(bad("Git bundle exceeds supported size"));}let mut h=Sha256::new();let mut left=before.len();let mut buf=[0u8;65536];while left>0{let n=left.min(buf.len()as u64)as usize;file.read_exact(&mut buf[..n])?;h.update(&buf[..n]);left-=n as u64;}let after=file.metadata()?;if file.read(&mut[0])?!=0||after.len()!=before.len()||after.modified()?!=before.modified()?{return Err(bad("Git bundle changed during read"));}Ok((before.len(),hex::encode(h.finalize())))}
fn open_bundle(p:&Path)->io::Result<File>{ordinary(p)?;check_ancestors(p)?;if !checked_meta(p)?.is_file()||!p.file_name().and_then(|x|x.to_str()).is_some_and(|x|Kind::GitBundle.accepts(x)){return Err(bad("Ordinary .bundle file required"));}
    #[cfg(windows)]let mut f={let f=migrasoft_winfs::open_content(p)?;let(id,streams)=migrasoft_winfs::inspect(&f)?;if id.links!=1||migrasoft_winfs::has_extra_streams(&streams){return Err(bad("Unsupported bundle links or streams"));}f};
    #[cfg(not(windows))]let mut f=File::open(p)?;
    let mut prefix=[0;18];f.read_exact(&mut prefix)?;if !Kind::GitBundle.prefix_ok(&prefix){return Err(bad("Invalid Git bundle header"));}Ok(f)}
fn plain(p:&Path)->io::Result<String>{p.to_str().map(str::to_owned).ok_or_else(||bad("Unsupported path encoding"))}
fn equal(a:&Refs,b:&Refs)->io::Result<()>{if a!=b{return Err(bad("Git references differ; no verified migration result"));}Ok(())}
/// Explicitly trusted ordinary SHA-1 or SHA-256 repository, with a quiescent local source.
pub fn export(exe:&Path,source:&Path,directory:&Path,approved:bool)->io::Result<ExportReport>{
    if !approved{return Err(bad("Explicit Git export approval required"));}normal_user()?;let _exe=pin_git(exe)?;ordinary(source)?;existing_dir(source)?;
    // Require a normal .git directory or a bare repository. No worktree pointer files.
    let git_dir=if source.join(".git").exists(){source.join(".git")}else{source.to_path_buf()};existing_dir(&git_dir)?;
    for name in ["HEAD","config"]{if !checked_meta(&git_dir.join(name))?.is_file(){return Err(bad("Ordinary Git repository required"));}}
    for name in ["shallow","objects/info/alternates","objects/info/http-alternates","commondir"]{match fs::symlink_metadata(git_dir.join(name)){Ok(_)=>return Err(bad("Shallow, alternate-object or linked Git repository unsupported")),Err(e)if e.kind()==io::ErrorKind::NotFound=>{},Err(e)=>return Err(e)}}
    let dest=fresh_dir(directory,source)?;let hooks=dest.join("no-hooks");fs::create_dir(&hooks)?;
    let run=|args:&[&std::ffi::OsStr],capture|{let mut a=vec![std::ffi::OsStr::new("--git-dir"),git_dir.as_os_str()];a.extend_from_slice(args);git(exe,&dest,&hooks,&a,false,capture)};
    let before=refs(&run(&["show-ref".as_ref(),"--head".as_ref()],true)?)?;
    let bundle=dest.join("repository.bundle");run(&["bundle".as_ref(),"create".as_ref(),bundle.as_os_str(),"--all".as_ref()],false)?;
    let mut f=open_bundle(&bundle)?;let (bytes,sha256)=hash(&mut f)?;
    run(&["bundle".as_ref(),"verify".as_ref(),bundle.as_os_str()],false)?;
    let bundled=refs(&run(&["bundle".as_ref(),"list-heads".as_ref(),bundle.as_os_str()],true)?)?;
    equal(&before,&bundled)?;equal(&before,&refs(&run(&["show-ref".as_ref(),"--head".as_ref()],true)?)?)?;
    if hash(&mut f)?!=(bytes,sha256.clone()){return Err(bad("Bundle changed during validation"));}
    Ok(ExportReport{path:plain(&bundle)?,sha256,bytes,refs:bundled.len()-1})
}
/// Recover only a new bare mirror, never a checked-out working tree. Git performs
/// actual pack/object validation; a successful result is not application execution.
pub fn restore(exe:&Path,bundle:&Path,directory:&Path,expected:&str,approved:bool)->io::Result<RestoreReport>{
    if !approved||!crate::install_plan::valid_sha(expected){return Err(bad("Explicit restore approval and reviewed SHA-256 required"));}normal_user()?;let _exe=pin_git(exe)?;let mut f=open_bundle(bundle)?;let (size,digest)=hash(&mut f)?;if digest!=expected{return Err(bad("Git bundle SHA-256 mismatch"));}
    let dest=fresh_dir(directory,bundle)?;let hooks=dest.join("no-hooks");fs::create_dir(&hooks)?;let target=dest.join("repository.git");
    let bundled=refs(&git(exe,&dest,&hooks,&["bundle".as_ref(),"list-heads".as_ref(),bundle.as_os_str()],false,true)?)?;
    // No template or worktree, local bundle only, no submodule recursion or hard links.
    git(exe,&dest,&hooks,&["clone".as_ref(),"--mirror".as_ref(),"--no-local".as_ref(),"--no-hardlinks".as_ref(),"--template=".as_ref(),"--no-recurse-submodules".as_ref(),"--".as_ref(),bundle.as_os_str(),target.as_os_str()],true,false)?;
    existing_dir(&target)?;
    let run=|args:&[&std::ffi::OsStr],capture|{let mut a=vec![std::ffi::OsStr::new("--git-dir"),target.as_os_str()];a.extend_from_slice(args);git(exe,&dest,&hooks,&a,false,capture)};
    if run(&["rev-parse".as_ref(),"--is-bare-repository".as_ref()],true)?.strip_suffix(b"\n").map(|x|x.strip_suffix(b"\r").unwrap_or(x))!=Some(b"true".as_slice()){return Err(bad("Expected bare Git mirror"));}
    equal(&bundled,&refs(&run(&["show-ref".as_ref(),"--head".as_ref()],true)?)?)?;
    run(&["fsck".as_ref(),"--full".as_ref(),"--strict".as_ref(),"--no-reflogs".as_ref()],false)?;
    // Remove the clone's source-path remote configuration; never fetch or push.
    run(&["config".as_ref(),"--local".as_ref(),"--remove-section".as_ref(),"remote.origin".as_ref()],false)?;
    if hash(&mut f)?!=(size,digest.clone()){return Err(bad("Bundle changed during recovery"));}
    Ok(RestoreReport{repository:plain(&target)?,sha256:digest,refs:bundled.len()-1,verified:true})
}
#[cfg(test)]mod tests{use super::*;
    fn good()->String{format!("{} HEAD\n{} refs/heads/main\n","a".repeat(40),"b".repeat(40))}
    #[test]fn arbitrary_and_mutated_ref_lists_never_panic(){
        let mut rng=migrasoft_winfs::fuzz::Rng::new(0x61f5);let valid=good().into_bytes();let mut accepted=0;
        for i in 0..40_000{
            let input=if i%5==0{let n=rng.below(200);rng.bytes(n)}else{rng.mutate(&valid)};
            if let Ok(map)=refs(&input){
                accepted+=1;assert!(map.contains_key("HEAD")&&map.len()>=2);let width=map.values().next().unwrap().len();assert!(matches!(width,40|64));
                for (name,oid) in &map{assert_eq!(oid.len(),width);assert!(oid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)));assert!(name=="HEAD"||name.starts_with("refs/"));assert!(!name.chars().any(|c|c.is_whitespace()||c.is_control()));}
            }
        }
        assert!(accepted>100,"accepted {accepted} reference lists");
    }
    #[test]fn strict_ref_parsing(){assert_eq!(refs(good().as_bytes()).unwrap().len(),2);assert!(refs(format!("{}{} HEAD\n",good(),"a".repeat(40)).as_bytes()).is_err());assert!(refs(format!("{}{} refs/replace/x\n",good(),"a".repeat(40)).as_bytes()).is_err());assert!(refs(b"bad HEAD\n").is_err());}
    #[test]fn sha256_and_mixed_ref_widths(){let wide=format!("{} HEAD\n{} refs/heads/main\n","a".repeat(64),"b".repeat(64));assert_eq!(refs(wide.as_bytes()).unwrap().len(),2);let mixed=format!("{} HEAD\n{} refs/heads/main\n","a".repeat(40),"b".repeat(64));assert!(refs(mixed.as_bytes()).is_err());}
    #[test]fn mismatch_rejected(){let a=refs(good().as_bytes()).unwrap();let mut b=a.clone();b.remove("HEAD");assert!(equal(&a,&b).is_err());}
    #[test]fn all_zero_object_ids_are_refused(){for line in [format!("{} HEAD\n{} refs/heads/main\n","0".repeat(40),"b".repeat(40)),format!("{} HEAD\n{} refs/heads/main\n","a".repeat(40),"0".repeat(40))]{assert!(refs(line.as_bytes()).is_err(),"{line}");}}
    #[test]fn reference_name_length_limit_is_inclusive(){let with=|len:usize|format!("{} HEAD\n{} refs/{}\n","a".repeat(40),"b".repeat(40),"x".repeat(len-5));assert_eq!(refs(with(1024).as_bytes()).unwrap().len(),2);assert!(refs(with(1025).as_bytes()).is_err());}
    #[test]fn approval_before_io(){let p=Path::new("missing");assert!(export(p,p,p,false).is_err());assert!(restore(p,p,p,&"a".repeat(64),false).is_err());}
}

#[cfg(test)]mod vendor_acceptance{use super::*;
    /// Run explicitly with MIGRASOFT_TEST_GIT set to a trusted installed Git path.
    #[test]#[ignore="requires trusted Git executable and disposable local staging"]
    fn native_bundle_roundtrip(){roundtrip("sha1");}
    #[test]#[ignore="requires modern trusted Git with SHA-256 support"]
    fn native_sha256_bundle_roundtrip(){roundtrip("sha256");}
    fn roundtrip(format:&str){
        let exe=PathBuf::from(std::env::var_os("MIGRASOFT_TEST_GIT").expect("set MIGRASOFT_TEST_GIT"));
        let t=tempfile::tempdir().unwrap();let root=t.path();let source=root.join("source");let hooks=root.join("hooks");fs::create_dir(&hooks).unwrap();
        git(&exe,root,&hooks,&["init".as_ref(),std::ffi::OsStr::new(&format!("--object-format={format}")),source.as_os_str()],false,false).unwrap();fs::write(source.join("demo.txt"),b"fixture").unwrap();
        git(&exe,&source,&hooks,&["add".as_ref(),"demo.txt".as_ref()],false,false).unwrap();
        git(&exe,&source,&hooks,&["-c".as_ref(),"user.name=Fixture".as_ref(),"-c".as_ref(),"user.email=fixture@example.invalid".as_ref(),"-c".as_ref(),"commit.gpgsign=false".as_ref(),"commit".as_ref(),"-m".as_ref(),"initial".as_ref()],false,false).unwrap();
        git(&exe,&source,&hooks,&["branch".as_ref(),"second".as_ref()],false,false).unwrap();
        let exported=export(&exe,&source,&root.join("export"),true).unwrap();let input=Path::new(&exported.path);
        let bad=root.join("bad");assert!(restore(&exe,input,&bad,&"0".repeat(64),true).is_err());assert!(!bad.exists());
        let dest=root.join("restored");let result=restore(&exe,input,&dest,&exported.sha256,true).unwrap();assert!(result.verified);assert_eq!(result.refs,exported.refs);assert!(!Path::new(&result.repository).join("demo.txt").exists());assert!(restore(&exe,input,&dest,&exported.sha256,true).is_err());
    }
}
