//! Experimental single-object envelope; not a repository format or production crypto review.
use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, Nonce, Payload},
};
use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;
pub const MAX_OBJECT: usize = 4 * 1024 * 1024;
const PREFIX: usize = 4 + 16 + 32 + 4;
const TAG: usize = 16;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Length,
    Format,
    Random,
    Derive,
    Authentication,
}
pub fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|_| Error::Random)?;
    Ok(b)
}
pub fn derive_password(password: &[u8], salt: &[u8; 16]) -> Result<Zeroizing<[u8; 32]>, Error> {
    if password.is_empty() || password.len() > 4096 {
        return Err(Error::Length);
    }
    let p = Params::new(65536, 3, 1, Some(32)).map_err(|_| Error::Derive)?;
    let mut key = Zeroizing::new([0; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(password, salt, &mut key[..])
        .map_err(|_| Error::Derive)?;
    Ok(key)
}
/// Every object is encrypted once, under its own key, so a constant all-zero nonce is never reused with a key.
fn zero_nonce() -> Nonce<Aes256Gcm> {
    Nonce::<Aes256Gcm>::default()
}
fn object_key(
    root: &[u8; 32],
    repo: &[u8; 16],
    instance: &[u8; 32],
    magic: &[u8; 4],
) -> Result<Zeroizing<[u8; 32]>, Error> {
    let hk = Hkdf::<Sha256>::new(Some(repo), root);
    let mut info = if magic == b"MPC1" {
        b"migrasoft/poc/compressed/v1/".to_vec()
    } else {
        b"migrasoft/poc/object/v1/".to_vec()
    };
    info.extend_from_slice(instance);
    let mut key = Zeroizing::new([0; 32]);
    hk.expand(&info, &mut key[..]).map_err(|_| Error::Derive)?;
    Ok(key)
}
fn seal_with_instance(
    root: &[u8; 32],
    repo: &[u8; 16],
    instance: [u8; 32],
    plain: &[u8],
) -> Result<Vec<u8>, Error> {
    seal_typed(root, repo, instance, b"MPO1", plain)
}
fn seal_typed(
    root: &[u8; 32],
    repo: &[u8; 16],
    instance: [u8; 32],
    magic: &[u8; 4],
    plain: &[u8],
) -> Result<Vec<u8>, Error> {
    if plain.len() > MAX_OBJECT {
        return Err(Error::Length);
    }
    let mut out = Vec::with_capacity(PREFIX + plain.len() + TAG);
    out.extend_from_slice(magic);
    out.extend_from_slice(repo);
    out.extend_from_slice(&instance);
    out.extend_from_slice(&(plain.len() as u32).to_be_bytes());
    let key = object_key(root, repo, &instance, magic)?;
    let cipher = Aes256Gcm::new_from_slice(&key[..]).map_err(|_| Error::Derive)?;
    // One encryption per randomly derived key; instance is never caller-controlled in public API.
    let ciphertext = cipher
        .encrypt(
            &zero_nonce(),
            Payload {
                msg: plain,
                aad: &out,
            },
        )
        .map_err(|_| Error::Authentication)?;
    out.extend_from_slice(&ciphertext);
    Ok(out)
}
pub fn seal(root: &[u8; 32], repo: &[u8; 16], plain: &[u8]) -> Result<Vec<u8>, Error> {
    seal_with_instance(root, repo, random()?, plain)
}
pub fn open(root: &[u8; 32], repo: &[u8; 16], object: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
    open_typed(root, repo, b"MPO1", object)
}
pub(crate) fn seal_compressed(
    root: &[u8; 32],
    repo: &[u8; 16],
    plain: &[u8],
) -> Result<Vec<u8>, Error> {
    seal_typed(root, repo, random()?, b"MPC1", plain)
}
pub(crate) fn open_compressed(
    root: &[u8; 32],
    repo: &[u8; 16],
    object: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    open_typed(root, repo, b"MPC1", object)
}
fn open_typed(
    root: &[u8; 32],
    repo: &[u8; 16],
    magic: &[u8; 4],
    object: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    if object.len() < PREFIX + TAG || object.len() > PREFIX + MAX_OBJECT + TAG {
        return Err(Error::Length);
    }
    if &object[..4] != magic || &object[4..20] != repo {
        return Err(Error::Format);
    }
    let instance: [u8; 32] = object[20..52].try_into().map_err(|_| Error::Format)?;
    let len = u32::from_be_bytes(object[52..56].try_into().map_err(|_| Error::Format)?) as usize;
    if len > MAX_OBJECT || object.len() != PREFIX + len + TAG {
        return Err(Error::Length);
    }
    let key = object_key(root, repo, &instance, magic)?;
    let cipher = Aes256Gcm::new_from_slice(&key[..]).map_err(|_| Error::Derive)?;
    cipher
        .decrypt(
            &zero_nonce(),
            Payload {
                msg: &object[PREFIX..],
                aad: &object[..PREFIX],
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| Error::Authentication)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_unique() {
        let a = seal(&[3; 32], &[4; 16], b"data").unwrap();
        let b = seal(&[3; 32], &[4; 16], b"data").unwrap();
        assert_ne!(a, b);
        assert_eq!(&open(&[3; 32], &[4; 16], &a).unwrap()[..], b"data");
    }
    #[test]
    fn tampering_every_byte() {
        let a = seal(&[3; 32], &[4; 16], b"data").unwrap();
        for i in 0..a.len() {
            let mut b = a.clone();
            b[i] ^= 1;
            assert!(open(&[3; 32], &[4; 16], &b).is_err(), "offset {i}");
        }
        assert!(open(&[2; 32], &[4; 16], &a).is_err());
    }
    #[test]
    fn bounds() {
        assert!(seal(&[0; 32], &[0; 16], &vec![0; MAX_OBJECT + 1]).is_err());
        assert!(open(&[0; 32], &[0; 16], b"").is_err());
        assert!(derive_password(b"", &[0; 16]).is_err());
    }
    #[test]
    fn vector() {
        let a = seal_with_instance(&[1; 32], &[2; 16], [3; 32], b"Migrasoft POC").unwrap();
        assert_eq!(
            hex::encode(a),
            include_str!("../../../fixtures/object-vector.hex").trim()
        );
    }
    #[test]
    fn password_vector() {
        let k = derive_password(b"test password", &[5; 16]).unwrap();
        assert_eq!(
            hex::encode(&k[..]),
            include_str!("../../../fixtures/password-vector.hex").trim()
        );
    }
}
