//! Bounded wire framing only. Does NOT implement TLS, peer authentication or networking.
use std::io::{self, Read, Write};
pub const VERSION: u16 = 1;
pub const HEADER: usize = 16;
pub const CONTROL_MAX: usize = 1024 * 1024;
pub const DATA_MAX: usize = 4 * 1024 * 1024 + 128;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum Kind {
    Hello = 1,
    PairConfirm = 2,
    Offer = 3,
    Accept = 4,
    Manifest = 5,
    NeedObjects = 6,
    ObjectData = 7,
    ObjectAck = 8,
    Checkpoint = 9,
    Finish = 10,
    Cancel = 11,
    Error = 12,
}
impl TryFrom<u16> for Kind {
    type Error = io::Error;
    fn try_from(v: u16) -> io::Result<Self> {
        use Kind::*;
        Ok(match v {
            1 => Hello,
            2 => PairConfirm,
            3 => Offer,
            4 => Accept,
            5 => Manifest,
            6 => NeedObjects,
            7 => ObjectData,
            8 => ObjectAck,
            9 => Checkpoint,
            10 => Finish,
            11 => Cancel,
            12 => Error,
            _ => return Err(invalid("unknown message")),
        })
    }
}
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn limit(k: Kind) -> usize {
    if k == Kind::ObjectData {
        DATA_MAX
    } else {
        CONTROL_MAX
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: Kind,
    pub sequence: u64,
    pub payload: Vec<u8>,
}
impl Frame {
    pub fn write_to(&self, mut w: impl Write) -> io::Result<()> {
        if self.payload.len() > limit(self.kind) {
            return Err(invalid("frame too large"));
        }
        w.write_all(&VERSION.to_be_bytes())?;
        w.write_all(&(self.kind as u16).to_be_bytes())?;
        w.write_all(&(self.payload.len() as u32).to_be_bytes())?;
        w.write_all(&self.sequence.to_be_bytes())?;
        w.write_all(&self.payload)
    }
    pub fn read_from(mut r: impl Read) -> io::Result<Self> {
        let mut h = [0u8; HEADER];
        r.read_exact(&mut h)?;
        if u16::from_be_bytes([h[0], h[1]]) != VERSION {
            return Err(invalid("protocol version"));
        }
        let kind = Kind::try_from(u16::from_be_bytes([h[2], h[3]]))?;
        let len = u32::from_be_bytes(h[4..8].try_into().unwrap()) as usize;
        if len > limit(kind) {
            return Err(invalid("frame too large"));
        }
        let sequence = u64::from_be_bytes(h[8..16].try_into().unwrap());
        let mut payload = vec![0; len];
        r.read_exact(&mut payload)?;
        Ok(Self {
            kind,
            sequence,
            payload,
        })
    }
}
#[derive(Debug, Default)]
pub struct Sequence {
    next: u64,
}
impl Sequence {
    pub fn accept(&mut self, f: &Frame) -> io::Result<()> {
        if f.sequence != self.next {
            return Err(invalid("unexpected sequence"));
        }
        self.next = self
            .next
            .checked_add(1)
            .ok_or_else(|| invalid("sequence exhausted"))?;
        Ok(())
    }
}
/// Receiver-side conceptual state machine. Local approvals are NOT wire messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    New,
    AwaitPairApproval,
    Paired,
    AwaitOfferApproval,
    Accepted,
    Receiving,
    Finished,
    Aborted,
}
#[derive(Debug)]
pub struct Receiver {
    stage: Stage,
    sequence: Sequence,
}
impl Default for Receiver {
    fn default() -> Self {
        Self {
            stage: Stage::New,
            sequence: Sequence::default(),
        }
    }
}
impl Receiver {
    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn local_pair_approved(&mut self) -> io::Result<()> {
        if self.stage != Stage::AwaitPairApproval {
            return Err(invalid("pair approval out of state"));
        }
        self.stage = Stage::Paired;
        Ok(())
    }
    pub fn local_offer_approved(&mut self) -> io::Result<()> {
        if self.stage != Stage::AwaitOfferApproval {
            return Err(invalid("offer approval out of state"));
        }
        self.stage = Stage::Accepted;
        Ok(())
    }
    pub fn receive(&mut self, f: &Frame) -> io::Result<()> {
        use Kind::*;
        use Stage::*;
        if matches!(self.stage, Finished | Aborted) {
            return Err(invalid("terminal session"));
        }
        let next = match (self.stage, f.kind) {
            (New, Hello) => AwaitPairApproval,
            (Paired, Offer) => AwaitOfferApproval,
            (Accepted, Manifest) => Receiving,
            (Receiving, ObjectData | Checkpoint) => Receiving,
            (Receiving, Finish) => Finished,
            (_, Cancel | Error) => Aborted,
            _ => return Err(invalid("message out of state")),
        };
        self.sequence.accept(f)?;
        self.stage = next;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn f(kind: Kind, sequence: u64) -> Frame {
        Frame {
            kind,
            sequence,
            payload: vec![],
        }
    }
    #[test]
    fn golden_header() {
        let mut b = vec![];
        Frame {
            kind: Kind::Hello,
            sequence: 7,
            payload: b"abc".to_vec(),
        }
        .write_to(&mut b)
        .unwrap();
        assert_eq!(hex::encode(&b), "00010001000000030000000000000007616263");
        assert_eq!(Frame::read_from(&b[..]).unwrap().payload, b"abc");
    }
    #[test]
    fn oversized_before_allocation() {
        let mut b = [0; HEADER];
        b[1] = 1;
        b[3] = 1;
        b[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(
            Frame::read_from(&b[..]).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
    #[test]
    fn invalid_header_and_short_payload() {
        for b in [
            vec![0; 15],
            vec![0; 16],
            hex::decode("000100ff000000000000000000000000").unwrap(),
            hex::decode("00010001000000010000000000000000").unwrap(),
        ] {
            assert!(Frame::read_from(&b[..]).is_err());
        }
    }
    #[test]
    fn local_consent_and_replay() {
        let mut r = Receiver::default();
        assert!(r.receive(&f(Kind::Offer, 0)).is_err());
        r.receive(&f(Kind::Hello, 0)).unwrap();
        assert!(r.receive(&f(Kind::PairConfirm, 1)).is_err());
        r.local_pair_approved().unwrap();
        r.receive(&f(Kind::Offer, 1)).unwrap();
        assert!(r.receive(&f(Kind::Manifest, 2)).is_err());
        r.local_offer_approved().unwrap();
        r.receive(&f(Kind::Manifest, 2)).unwrap();
        assert!(r.receive(&f(Kind::ObjectData, 2)).is_err());
        r.receive(&f(Kind::ObjectData, 3)).unwrap();
        r.receive(&f(Kind::Finish, 4)).unwrap();
        assert!(r.receive(&f(Kind::Cancel, 5)).is_err());
    }
    #[test]
    fn sequence_gap() {
        let mut r = Receiver::default();
        assert!(r.receive(&f(Kind::Hello, 1)).is_err());
        assert_eq!(r.stage(), Stage::New);
    }
}
