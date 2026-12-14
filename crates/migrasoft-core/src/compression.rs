//! Authenticated adaptive chunk storage. Manifests, key slots and journals remain MPO1.
//! MPC1 uses the existing authenticated envelope with a distinct magic; its plaintext
//! is a big-endian u32 decoded length followed by exactly one Zstandard frame.
use crate::crypto;
use std::io;
use zeroize::Zeroizing;
const MIN_INPUT: usize = 1024;
const MIN_SAVING: usize = 64;
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn auth<T>(r: Result<T, crypto::Error>) -> io::Result<T> {
    r.map_err(|_| invalid("chunk authentication failed"))
}

pub(crate) fn encode(key: &[u8; 32], repo: &[u8; 16], raw: &[u8]) -> io::Result<Vec<u8>> {
    if raw.len() > crypto::MAX_OBJECT {
        return Err(invalid("chunk size limit"));
    }
    if raw.len() >= MIN_INPUT {
        let mut compressor = zstd::bulk::Compressor::new(3)?;
        compressor.window_log(22)?;
        let compressed = Zeroizing::new(compressor.compress(raw)?);
        if compressed.len() + 4 + MIN_SAVING <= raw.len() {
            let mut envelope = Zeroizing::new(Vec::with_capacity(4 + compressed.len()));
            envelope.extend_from_slice(&(raw.len() as u32).to_be_bytes());
            envelope.extend_from_slice(&compressed);
            return auth(crypto::seal_compressed(key, repo, &envelope));
        }
    }
    auth(crypto::seal(key, repo, raw))
}

pub(crate) fn decode(
    key: &[u8; 32],
    repo: &[u8; 16],
    blob: &[u8],
) -> io::Result<Zeroizing<Vec<u8>>> {
    if blob.starts_with(b"MPO1") {
        return auth(crypto::open(key, repo, blob));
    }
    // Authenticate before inspecting or passing any bytes to the decoder.
    let envelope = auth(crypto::open_compressed(key, repo, blob))?;
    let length = envelope
        .get(..4)
        .ok_or_else(|| invalid("missing decoded length"))?;
    let expected =
        u32::from_be_bytes(length.try_into().map_err(|_| invalid("decoded length"))?) as usize;
    if !(MIN_INPUT..=crypto::MAX_OBJECT).contains(&expected) {
        return Err(invalid("decoded size limit"));
    }
    let frame = &envelope[4..];
    if !frame.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) || envelope.len() + MIN_SAVING > expected {
        return Err(invalid("invalid compressed chunk"));
    }
    // Reject oversized advertised windows independently of the native decoder's
    // single-pass window-limit behavior (RFC 8878 frame header).
    let descriptor = *frame
        .get(4)
        .ok_or_else(|| invalid("missing frame descriptor"))?;
    if descriptor & 0x20 == 0 {
        let wd = *frame
            .get(5)
            .ok_or_else(|| invalid("missing window descriptor"))?;
        let base = 1u64 << (10 + (wd >> 3));
        let window = base + (base / 8) * u64::from(wd & 7);
        if window > crypto::MAX_OBJECT as u64 {
            return Err(invalid("frame window limit"));
        }
    }
    let size = zstd::zstd_safe::get_frame_content_size(frame)
        .map_err(|_| invalid("invalid frame size"))?;
    if size != Some(expected as u64) {
        return Err(invalid("frame content size mismatch"));
    }
    let frame_size = zstd::zstd_safe::find_frame_compressed_size(frame)
        .map_err(|_| invalid("invalid frame boundary"))?;
    if frame_size != frame.len() {
        return Err(invalid("trailing or concatenated frames"));
    }
    let mut decoder = zstd::bulk::Decompressor::new()?;
    decoder.window_log_max(22)?;
    let mut decoded = Zeroizing::new(vec![0; expected]);
    let actual = decoder.decompress_to_buffer(frame, &mut decoded[..])?;
    if actual != expected {
        return Err(invalid("decoded length mismatch"));
    }
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: [u8; 32] = [3; 32];
    const REPO: [u8; 16] = [4; 16];
    #[test]
    fn compressed_roundtrip_maximum() {
        let raw = vec![42; crypto::MAX_OBJECT];
        let blob = encode(&KEY, &REPO, &raw).unwrap();
        assert!(blob.starts_with(b"MPC1"));
        assert!(blob.len() < raw.len() / 10);
        assert_eq!(&decode(&KEY, &REPO, &blob).unwrap()[..], &raw[..]);
    }
    #[test]
    fn small_and_legacy_raw() {
        let raw = b"MPC1 arbitrary raw content";
        let blob = encode(&KEY, &REPO, raw).unwrap();
        assert!(blob.starts_with(b"MPO1"));
        assert_eq!(&decode(&KEY, &REPO, &blob).unwrap()[..], raw);
        let legacy = crypto::seal(&KEY, &REPO, &vec![1; 4096]).unwrap();
        assert_eq!(
            &decode(&KEY, &REPO, &legacy).unwrap()[..],
            &vec![1; 4096][..]
        );
    }
    #[test]
    fn authentication_and_type_confusion() {
        let blob = encode(&KEY, &REPO, &vec![0; 4096]).unwrap();
        for i in 0..blob.len() {
            let mut damaged = blob.clone();
            damaged[i] ^= 1;
            assert!(decode(&KEY, &REPO, &damaged).is_err());
        }
        assert!(decode(&[7; 32], &REPO, &blob).is_err());
        assert!(crypto::open(&KEY, &REPO, &blob).is_err());
    }
    #[test]
    fn authenticated_malformed_frames_refused() {
        let frame = zstd::bulk::compress(&vec![1; 4096], 3).unwrap();
        for expected in [0u32, 1023, 4095, 4097, crypto::MAX_OBJECT as u32 + 1] {
            let mut payload = expected.to_be_bytes().to_vec();
            payload.extend_from_slice(&frame);
            assert!(
                decode(
                    &KEY,
                    &REPO,
                    &crypto::seal_compressed(&KEY, &REPO, &payload).unwrap()
                )
                .is_err()
            );
        }
        let mut payload = 4096u32.to_be_bytes().to_vec();
        payload.extend_from_slice(&frame);
        payload.extend_from_slice(&frame);
        assert!(
            decode(
                &KEY,
                &REPO,
                &crypto::seal_compressed(&KEY, &REPO, &payload).unwrap()
            )
            .is_err()
        );
    }
    #[test]
    fn incompressible_data_remains_raw() {
        let mut raw = vec![0; 8192];
        let mut h = blake3::Hasher::new();
        h.update(b"deterministic incompressible fixture");
        h.finalize_xof().fill(&mut raw);
        let blob = encode(&KEY, &REPO, &raw).unwrap();
        assert!(blob.starts_with(b"MPO1"));
        assert_eq!(&decode(&KEY, &REPO, &blob).unwrap()[..], &raw[..]);
    }
}
