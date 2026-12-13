//! Narrow, read-only Docker save archive inspection and canonical untagged staging.
//! Outer TAR only; layer contents are opaque and must come from a trusted image.
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},io::{self,Read,Seek,SeekFrom,Write}};
const BLOCK:u64=512;
const MAX_JSON:u64=4*1024*1024;
const MAX_ENTRIES:usize=8192;
const MAX_LAYERS:usize=256;
fn bad(message:&str)->io::Error {io::Error::new(io::ErrorKind::InvalidData,message)}
#[derive(Debug,Clone)]struct Entry{offset:u64,size:u64}
#[derive(Debug,Deserialize)]#[serde(rename_all="PascalCase")]
struct Manifest{config:String,layers:Vec<String>}
#[derive(Debug,Deserialize)]struct ImageConfig{rootfs:RootFs}
#[derive(Debug,Deserialize)]struct RootFs{#[serde(rename="type")]kind:String,diff_ids:Vec<String>}
#[derive(Debug,Clone,Serialize,PartialEq,Eq)]pub struct Review{pub image_id:String,pub source_sha256:String,pub source_bytes:u64,pub layers:usize,pub layer_bytes:u64}
struct Plan{review:Review,config:Vec<u8>,layers:Vec<(Entry,String)>}
fn text_field(bytes:&[u8])->io::Result<&str>{let end=bytes.iter().position(|&b|b==0).unwrap_or(bytes.len());if bytes[end..].iter().any(|&b|b!=0){return Err(bad("Invalid TAR text padding"));}std::str::from_utf8(&bytes[..end]).map_err(|_|bad("Non-UTF8 TAR field"))}
fn octal(bytes:&[u8])->io::Result<u64>{let s=std::str::from_utf8(bytes).map_err(|_|bad("Invalid TAR number"))?.trim_matches(|c|c==' '||c=='\0');if s.is_empty()||!s.bytes().all(|b|matches!(b,b'0'..=b'7')){return Err(bad("Unsupported TAR number"));}u64::from_str_radix(s,8).map_err(|_|bad("Invalid TAR number"))}
fn name_ok(name:&str)->bool{!name.is_empty()&&name.len()<=255&&name.split('/').all(|x|!x.is_empty()&&x!="."&&x!=".."&&x.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'|b'.')))}
fn padded(n:u64)->io::Result<u64>{n.checked_add(511).map(|x|x/512*512).ok_or_else(||bad("TAR size overflow"))}
fn index<R:Read+Seek>(r:&mut R,len:u64)->io::Result<BTreeMap<String,Entry>>{
    if len<1024||!len.is_multiple_of(512)||len>crate::developer::MAX_TOTAL{return Err(bad("Unsupported TAR length"));}
    let mut map=BTreeMap::new();let mut names=BTreeSet::new();let mut pos=0;
    while pos<len {r.seek(SeekFrom::Start(pos))?;let mut h=[0u8;512];r.read_exact(&mut h)?;pos+=BLOCK;
        if h.iter().all(|&x|x==0){ // require two zero blocks and zero-only trailing padding
            if len-pos<BLOCK{return Err(bad("Missing TAR end marker"));}let mut buf=[0u8;65536];let mut left=len-pos;
            while left>0{let n=left.min(buf.len() as u64) as usize;r.read_exact(&mut buf[..n])?;if buf[..n].iter().any(|&x|x!=0){return Err(bad("Unexpected data after TAR end"));}left-=n as u64;}return Ok(map);
        }
        if &h[257..263]!=b"ustar\0"||&h[263..265]!=b"00"{return Err(bad("Only POSIX USTAR outer headers supported"));}
        let sum:u64=h.iter().enumerate().map(|(i,&x)|if (148..156).contains(&i){32}else{x as u64}).sum();if octal(&h[148..156])?!=sum{return Err(bad("TAR checksum differs"));}
        if h[157..257].iter().any(|&x|x!=0){return Err(bad("TAR links refused"));}
        let short=text_field(&h[..100])?;let prefix=text_field(&h[345..500])?;let mut name=if prefix.is_empty(){short.to_owned()}else{format!("{prefix}/{short}")};
        let directory=h[156]==b'5';if directory&&name.ends_with('/'){name.pop();}
        if !name_ok(&name)||!names.insert(name.clone())||names.len()>MAX_ENTRIES{return Err(bad("Unsafe, duplicate or excessive TAR paths"));}
        let size=octal(&h[124..136])?;let end=pos.checked_add(padded(size)?).filter(|n|*n<=len).ok_or_else(||bad("Truncated TAR member"))?;
        if directory {if size!=0{return Err(bad("Nonempty TAR directory"));}}
        else if matches!(h[156],0|b'0'){map.insert(name,Entry{offset:pos,size});}
        else{return Err(bad("Unsupported TAR member type"));}pos=end;
    }Err(bad("Missing TAR end marker"))
}
fn read_json<R:Read+Seek>(r:&mut R,e:&Entry)->io::Result<Vec<u8>>{if e.size==0||e.size>MAX_JSON{return Err(bad("Image metadata exceeds limits"));}r.seek(SeekFrom::Start(e.offset))?;let mut b=vec![0;e.size as usize];r.read_exact(&mut b)?;Ok(b)}
fn json<T:serde::de::DeserializeOwned>(b:&[u8])->io::Result<T>{serde_json::from_slice(b).map_err(|_|bad("Unsupported Docker JSON metadata"))}
fn copy_hash(r:&mut impl Read,w:&mut impl Write,n:u64)->io::Result<String>{let mut h=Sha256::new();let mut left=n;let mut b=[0u8;65536];while left>0{let k=left.min(b.len() as u64) as usize;r.read_exact(&mut b[..k])?;h.update(&b[..k]);w.write_all(&b[..k])?;left-=k as u64;}Ok(hex::encode(h.finalize()))}
fn plan<R:Read+Seek>(r:&mut R,expected_sha:&str,expected_id:&str)->io::Result<Plan>{
    if !crate::install_plan::valid_sha(expected_sha)||!expected_id.strip_prefix("sha256:").is_some_and(crate::install_plan::valid_sha){return Err(bad("Expected archive SHA-256 and full image ID required"));}
    let len=r.seek(SeekFrom::End(0))?;if len>crate::developer::MAX_TOTAL{return Err(bad("Archive exceeds 16 GiB"));}
    r.seek(SeekFrom::Start(0))?;if copy_hash(r,&mut io::sink(),len)?!=expected_sha{return Err(bad("Archive SHA-256 differs"));}
    let entries=index(r,len)?;let get=|name:&str|entries.get(name).ok_or_else(||bad("Missing Docker archive member"));
    let manifest:Vec<Manifest>=json(&read_json(r,get("manifest.json")?)?)?;if manifest.len()!=1{return Err(bad("Exactly one Docker image required"));}let m=&manifest[0];
    if m.layers.len()>MAX_LAYERS||!name_ok(&m.config)||m.config=="manifest.json"{return Err(bad("Unsupported Docker image layout"));}
    let config=read_json(r,get(&m.config)?)?;if format!("sha256:{}",hex::encode(Sha256::digest(&config)))!=expected_id{return Err(bad("Image config digest differs"));}
    let root=json::<ImageConfig>(&config)?.rootfs;if root.kind!="layers"||root.diff_ids.len()!=m.layers.len(){return Err(bad("Image rootfs and manifest layers disagree"));}
    let mut layers=Vec::new();let mut total=0u64;for (name,diff) in m.layers.iter().zip(root.diff_ids){
        if !name_ok(name)||name==&m.config||name=="manifest.json"||!diff.strip_prefix("sha256:").is_some_and(crate::install_plan::valid_sha){return Err(bad("Invalid image layer reference"));}
        let e=get(name)?.clone();if e.size<1024||e.size%512!=0{return Err(bad("Only uncompressed layer TARs supported"));}
        total=total.checked_add(e.size).filter(|n|*n<=crate::developer::MAX_TOTAL).ok_or_else(||bad("Image layers exceed limit"))?;
        r.seek(SeekFrom::Start(e.offset))?;let actual=copy_hash(r,&mut io::sink(),e.size)?;if diff.strip_prefix("sha256:")!=Some(actual.as_str()){return Err(bad("Uncompressed layer digest differs"));}layers.push((e,actual));
    }
    Ok(Plan{review:Review{image_id:expected_id.into(),source_sha256:expected_sha.into(),source_bytes:len,layers:layers.len(),layer_bytes:total},config,layers})
}
fn header(w:&mut impl Write,name:&str,size:u64)->io::Result<()> {if name.len()>100||!name_ok(name){return Err(bad("Invalid canonical TAR name"));}let mut h=[0u8;512];h[..name.len()].copy_from_slice(name.as_bytes());h[100..108].copy_from_slice(b"0000600\0");h[108..116].copy_from_slice(b"0000000\0");h[116..124].copy_from_slice(b"0000000\0");let s=format!("{size:011o}\0");if s.len()!=12{return Err(bad("Canonical TAR member exceeds USTAR size"));}h[124..136].copy_from_slice(s.as_bytes());h[136..148].copy_from_slice(b"00000000000\0");h[148..156].fill(b' ');h[156]=b'0';h[257..263].copy_from_slice(b"ustar\0");h[263..265].copy_from_slice(b"00");let sum:u32=h.iter().map(|&x|x as u32).sum();h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());w.write_all(&h)}
fn pad(w:&mut impl Write,size:u64)->io::Result<()>{w.write_all(&[0;512][..(padded(size)?-size) as usize])}
fn member(w:&mut impl Write,name:&str,b:&[u8])->io::Result<()>{header(w,name,b.len() as u64)?;w.write_all(b)?;pad(w,b.len() as u64)}
/// Validate the entire approved source and every uncompressed layer, then write a
/// new single-image legacy archive with no tags, OCI index, repositories or legacy metadata.
/// The caller must hold a stable read handle and use a new private staging file.
pub fn normalize<R:Read+Seek,W:Write>(r:&mut R,w:&mut W,expected_sha:&str,expected_id:&str)->io::Result<Review>{
    let p=plan(r,expected_sha,expected_id)?;let config_name=format!("{}.json",&expected_id[7..]);let layer_names:Vec<_>=(0..p.layers.len()).map(|i|format!("layer-{i:04}.tar")).collect();
    let m=serde_json::to_vec(&serde_json::json!([{"Config":config_name,"RepoTags":[],"Layers":layer_names}])).map_err(io::Error::other)?;
    let total=p.layers.iter().try_fold(1024+512+padded(p.config.len() as u64)?+512+padded(m.len() as u64)?,|sum,(e,_)|sum.checked_add(512+padded(e.size)?).ok_or_else(||bad("Canonical TAR size overflow")))?;
    if total>crate::developer::MAX_TOTAL||p.layers.iter().any(|(e,_)|e.size>0o77777777777){return Err(bad("Canonical archive exceeds size limit"));}
    member(w,&config_name,&p.config)?;for ((e,digest),name) in p.layers.iter().zip(&layer_names){header(w,name,e.size)?;r.seek(SeekFrom::Start(e.offset))?;if &copy_hash(r,w,e.size)?!=digest{return Err(bad("Layer changed during staging"));}pad(w,e.size)?;}
    member(w,"manifest.json",&m)?;w.write_all(&[0;1024])?;Ok(p.review)
}
#[cfg(test)]mod tests{
    use super::*;use std::io::Cursor;
    fn fixture(tags:serde_json::Value)->(Vec<u8>,String,String){let layer=vec![0u8;1024];let config=serde_json::to_vec(&serde_json::json!({"rootfs":{"type":"layers","diff_ids":[format!("sha256:{}",hex::encode(Sha256::digest(&layer)))]},"architecture":"amd64","os":"linux"})).unwrap();let id=format!("sha256:{}",hex::encode(Sha256::digest(&config)));let mut a=Vec::new();member(&mut a,"config.json",&config).unwrap();member(&mut a,"original/layer.tar",&layer).unwrap();member(&mut a,"manifest.json",&serde_json::to_vec(&serde_json::json!([{"Config":"config.json","RepoTags":tags,"Layers":["original/layer.tar"]}])).unwrap()).unwrap();member(&mut a,"index.json",b"ignored").unwrap();a.extend([0;1024]);let sha=hex::encode(Sha256::digest(&a));(a,sha,id)}
    #[test]fn normalization_removes_all_tag_metadata(){let (a,sha,id)=fixture(serde_json::json!(["existing:latest"]));let mut out=Vec::new();let report=normalize(&mut Cursor::new(a),&mut out,&sha,&id).unwrap();assert_eq!(report.layers,1);let mut r=Cursor::new(out);let len=r.get_ref().len() as u64;let map=index(&mut r,len).unwrap();assert_eq!(map.len(),3);assert!(!map.contains_key("index.json"));let m:serde_json::Value=json(&read_json(&mut r,&map["manifest.json"]).unwrap()).unwrap();assert_eq!(m[0]["RepoTags"],serde_json::json!([]));}
    #[test]fn arbitrary_and_mutated_archives_never_panic_and_normalize_to_valid_archives(){
        let (valid,_,id)=fixture(serde_json::Value::Null);let mut rng=migrasoft_winfs::fuzz::Rng::new(0xd0c4);let mut accepted=0;
        for i in 0..20_000{
            let input=if i%5==0{let n=rng.below(2048);rng.bytes(n)}else{rng.mutate(&valid)};
            // Present the true digest of the mutated bytes, so that parsing is reached and not only the digest check.
            let sha=hex::encode(Sha256::digest(&input));let mut out=Vec::new();
            if let Ok(review)=normalize(&mut Cursor::new(&input),&mut out,&sha,&id){
                accepted+=1;assert_eq!(review.source_bytes,input.len() as u64);
                // Whatever is accepted must normalize to an archive that validates again under its own digest.
                let again=hex::encode(Sha256::digest(&out));assert!(plan(&mut Cursor::new(&out),&again,&id).is_ok());
            }
        }
        assert!(accepted>20,"accepted {accepted} archives");
    }
    #[test]fn wrong_digest_and_id_rejected(){let (a,sha,id)=fixture(serde_json::Value::Null);assert!(normalize(&mut Cursor::new(&a),&mut Vec::new(),&"a".repeat(64),&id).is_err());assert!(normalize(&mut Cursor::new(&a),&mut Vec::new(),&sha,&format!("sha256:{}","a".repeat(64))).is_err());}
    #[test]fn trailing_data_and_bad_layer_rejected(){let (mut a,_,id)=fixture(serde_json::Value::Null);let map=index(&mut Cursor::new(&a),a.len() as u64).unwrap();a[map["original/layer.tar"].offset as usize]=1;let sha=hex::encode(Sha256::digest(&a));assert!(normalize(&mut Cursor::new(&a),&mut Vec::new(),&sha,&id).is_err());let (mut a,_,id)=fixture(serde_json::Value::Null);*a.last_mut().unwrap()=1;let sha=hex::encode(Sha256::digest(&a));assert!(normalize(&mut Cursor::new(&a),&mut Vec::new(),&sha,&id).is_err());}
    #[test]fn unsafe_names_rejected(){for n in ["../bad","a//b","/a","a\\b","C:bad","a/./b"]{assert!(!name_ok(n));}assert!(name_ok("blobs/sha256/abc"));}
}
