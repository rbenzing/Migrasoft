//! The IPv4 addresses of this PC.
use std::{io, net::Ipv4Addr};

#[cfg(windows)]
pub fn addresses() -> io::Result<Vec<Ipv4Addr>> {
    Ok(migrasoft_winfs::network::addresses()?
        .into_iter()
        .map(|row| row.address)
        .collect())
}

#[cfg(not(windows))]
pub fn addresses() -> io::Result<Vec<Ipv4Addr>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the address list is read from Windows",
    ))
}
