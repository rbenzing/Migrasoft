//! Bounded Windows IPv4 address and route observations. No firewall changes.
use std::{io, net::Ipv4Addr, ptr};
#[link(name = "iphlpapi")]
unsafe extern "system" {
    fn GetIpAddrTable(table: *mut u32, size: *mut u32, order: i32) -> u32;
    fn GetBestInterface(dest: u32, index: *mut u32) -> u32;
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub address: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub index: u32,
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid IPv4 interface table")
}
fn parse(words: &[u32]) -> io::Result<Vec<Address>> {
    let count = *words.first().ok_or_else(invalid)? as usize;
    if count > 16384
        || count
            .checked_mul(6)
            .and_then(|n| n.checked_add(1))
            .is_none_or(|n| n > words.len())
    {
        return Err(invalid());
    }
    let mut rows = Vec::with_capacity(count);
    for row in words[1..1 + count * 6].as_chunks::<6>().0 {
        let address = Ipv4Addr::from(row[0].to_ne_bytes());
        let mask = Ipv4Addr::from(row[2].to_ne_bytes());
        if row[1] == 0 || address.is_unspecified() {
            continue;
        }
        rows.push(Address {
            address,
            mask,
            index: row[1],
        });
    }
    rows.sort_by_key(|r| (r.index, r.address, r.mask));
    rows.dedup();
    Ok(rows)
}
pub fn addresses() -> io::Result<Vec<Address>> {
    let mut size = 0u32;
    let rc = unsafe { GetIpAddrTable(ptr::null_mut(), &mut size, 0) };
    if rc != 122 {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    for _ in 0..4 {
        if !(4..=1024 * 1024).contains(&size) {
            return Err(invalid());
        }
        let mut buf = vec![0u32; (size as usize).div_ceil(4)];
        let capacity = (buf.len() * 4) as u32;
        size = capacity;
        let rc = unsafe { GetIpAddrTable(buf.as_mut_ptr(), &mut size, 0) };
        if rc == 122 {
            continue;
        }
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        if size > capacity || size < 4 {
            return Err(invalid());
        }
        return parse(&buf[..(size as usize) / 4]);
    }
    Err(io::Error::other("IPv4 table repeatedly changed"))
}
fn select(rows: &[Address], source: Ipv4Addr, best: u32) -> io::Result<u32> {
    let mut matching = rows.iter().filter(|r| r.address == source);
    let r = matching
        .next()
        .ok_or_else(|| io::Error::other("Selected IPv4 is not assigned locally"))?;
    if matching.next().is_some() || r.index != best {
        return Err(io::Error::other(
            "Best IPv4 route does not match the selected local interface, or address is ambiguous",
        ));
    }
    Ok(r.index)
}
pub fn route_index(source: Ipv4Addr, peer: Ipv4Addr) -> io::Result<u32> {
    let mut best = 0u32;
    let rc = unsafe { GetBestInterface(u32::from_ne_bytes(peer.octets()), &mut best) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    select(&addresses()?, source, best)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ipv4_row_and_route() {
        let row = [
            1,
            u32::from_ne_bytes([169, 254, 1, 2]),
            7,
            u32::from_ne_bytes([255, 255, 0, 0]),
            0,
            0,
            0,
        ];
        let r = parse(&row).unwrap();
        assert_eq!(r[0].address, Ipv4Addr::new(169, 254, 1, 2));
        assert_eq!(select(&r, r[0].address, 7).unwrap(), 7);
        assert!(select(&r, r[0].address, 8).is_err());
        for n in 0..row.len() {
            assert!(parse(&row[..n]).is_err());
        }
    }
    #[test]
    fn arbitrary_and_mutated_ipv4_tables_never_panic() {
        let mut rng = crate::fuzz::Rng::new(0x1b4);
        let valid: Vec<u8> = [
            1u32,
            u32::from_ne_bytes([169, 254, 1, 2]),
            7,
            u32::from_ne_bytes([255, 255, 0, 0]),
            0,
            0,
            0,
        ]
        .iter()
        .flat_map(|w| w.to_ne_bytes())
        .collect();
        let mut accepted = 0;
        for i in 0..40_000 {
            let bytes = if i % 5 == 0 {
                let n = rng.below(100);
                rng.bytes(n)
            } else {
                rng.mutate(&valid)
            };
            let words: Vec<u32> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|w| u32::from_ne_bytes(*w))
                .collect();
            if let Ok(rows) = parse(&words) {
                accepted += 1;
                assert!(
                    rows.iter()
                        .all(|r| r.index != 0 && !r.address.is_unspecified())
                );
                assert!(
                    rows.windows(2)
                        .all(|w| (w[0].index, w[0].address, w[0].mask)
                            < (w[1].index, w[1].address, w[1].mask))
                );
            }
        }
        assert!(accepted > 100, "accepted {accepted} tables");
    }
    #[test]
    fn duplicate_address_rejected() {
        let a = Address {
            address: Ipv4Addr::LOCALHOST,
            mask: Ipv4Addr::new(255, 0, 0, 0),
            index: 1,
        };
        let mut b = a.clone();
        b.index = 2;
        assert!(select(&[a, b], Ipv4Addr::LOCALHOST, 1).is_err());
    }
    #[test]
    fn actual_loopback_lookup() {
        let rows = addresses().unwrap();
        assert!(rows.iter().any(|r| r.address == Ipv4Addr::LOCALHOST));
        assert!(route_index(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST).is_ok());
    }
}
