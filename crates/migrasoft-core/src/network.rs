use serde::Serialize;
use std::{io, net::Ipv4Addr};
#[derive(Debug, Serialize)]
pub struct Address {
    pub address: String,
    pub mask: String,
    pub interface_index: u32,
}
#[cfg(windows)]
pub fn addresses() -> io::Result<Vec<Address>> {
    Ok(migrasoft_winfs::network::addresses()?
        .into_iter()
        .map(|r| Address {
            address: r.address.to_string(),
            mask: r.mask.to_string(),
            interface_index: r.index,
        })
        .collect())
}
#[cfg(not(windows))]
pub fn addresses() -> io::Result<Vec<Address>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows IPv4 table required",
    ))
}
/// A conservative route observation, not proof of physical USB4 traversal.
#[cfg(windows)]
pub(crate) fn validate_route(source: Ipv4Addr, peer: Ipv4Addr) -> io::Result<()> {
    migrasoft_winfs::network::route_index(source, peer).map(|_| ())
}
#[cfg(not(windows))]
pub(crate) fn validate_route(_: Ipv4Addr, _: Ipv4Addr) -> io::Result<()> {
    Ok(())
}
