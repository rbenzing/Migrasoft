//! The IPv4 addresses of this PC.
use std::{io, net::Ipv4Addr};

/// This PC's addresses, each with the mask of its network.
#[cfg(windows)]
fn networks() -> io::Result<Vec<(Ipv4Addr, Ipv4Addr)>> {
    Ok(migrasoft_winfs::network::addresses()?
        .into_iter()
        .map(|row| (row.address, row.mask))
        .collect())
}

#[cfg(not(windows))]
fn networks() -> io::Result<Vec<(Ipv4Addr, Ipv4Addr)>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the address list is read from Windows",
    ))
}

pub fn addresses() -> io::Result<Vec<Ipv4Addr>> {
    Ok(networks()?
        .into_iter()
        .map(|(address, _)| address)
        .collect())
}

/// True if `ip` is on one of the networks this PC is on, whatever range the
/// network uses: some offices give their Wi-Fi addresses that are not private.
pub fn on_a_network_of_this_pc(ip: Ipv4Addr) -> bool {
    networks().is_ok_and(|networks| on_one_of(ip, &networks))
}

fn on_one_of(ip: Ipv4Addr, networks: &[(Ipv4Addr, Ipv4Addr)]) -> bool {
    networks.iter().any(|&(address, mask)| {
        let mask = u32::from(mask);
        // A network of one address, or of every address, says nothing about `ip`.
        mask != 0 && mask != u32::MAX && u32::from(address) & mask == u32::from(ip) & mask
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_on_a_network_of_this_pc_only_by_that_network_mask() {
        let office = [(
            Ipv4Addr::new(100, 70, 4, 20),
            Ipv4Addr::new(255, 255, 252, 0),
        )];
        assert!(on_one_of(Ipv4Addr::new(100, 70, 7, 9), &office));
        assert!(!on_one_of(Ipv4Addr::new(100, 70, 8, 9), &office));
        assert!(!on_one_of(Ipv4Addr::new(8, 8, 8, 8), &office));
        // Masks that would let in one address or the whole internet are ignored.
        let single = [(Ipv4Addr::new(100, 70, 4, 20), Ipv4Addr::BROADCAST)];
        assert!(!on_one_of(Ipv4Addr::new(100, 70, 4, 20), &single));
        let everything = [(Ipv4Addr::new(100, 70, 4, 20), Ipv4Addr::UNSPECIFIED)];
        assert!(!on_one_of(Ipv4Addr::new(8, 8, 8, 8), &everything));
        assert!(!on_one_of(Ipv4Addr::new(8, 8, 8, 8), &[]));
    }
}
