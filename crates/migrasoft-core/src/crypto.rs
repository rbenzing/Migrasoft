//! Random bytes and the key made from a backup password.
use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::Zeroizing;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Length,
    Random,
    Derive,
}
pub fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|_| Error::Random)?;
    Ok(b)
}
/// Argon2id with 64 MiB of memory and three passes.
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn password_lengths() {
        assert_eq!(derive_password(b"", &[0; 16]), Err(Error::Length));
        assert_eq!(derive_password(&[b'a'; 4097], &[0; 16]), Err(Error::Length));
        assert!(derive_password(&[b'a'; 4096], &[0; 16]).is_ok());
    }
    /// The key for a known password and salt. If this changes, existing
    /// password-protected backups can no longer be opened.
    #[test]
    fn password_vector() {
        let k = derive_password(b"test password", &[5; 16]).unwrap();
        let hex: String = k.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(
            hex,
            "64607b6efc488ed7dea7a965e905ef32a6da9953fff8179d9aaee900590d80ad"
        );
        assert_ne!(derive_password(b"test password", &[6; 16]).unwrap(), k);
    }
}
