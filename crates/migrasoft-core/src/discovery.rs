//! Consent-based IPv4 discovery. Results are address hints, never invitations.
use socket2::{Domain, Protocol, Socket, Type};
use std::{
    collections::BTreeSet,
    io,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 51, 27);
const PORT: u16 = 49373;
const PACKET: usize = 20;
const SURVEY: Duration = Duration::from_secs(2);
const ADVERTISE: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(100);
const MAX_REPLIES: usize = 64;
const MAX_PEERS: usize = 32;
const QUERY: &[u8; 4] = b"MGD1";
const REPLY: &[u8; 4] = b"MGR1";

#[derive(Clone, Copy)]
struct Interface {
    address: Ipv4Addr,
    mask: u32,
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

fn private(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_link_local()
}

impl Interface {
    fn from_adapter(address: Ipv4Addr) -> io::Result<Self> {
        let mut matches = crate::network::addresses()?
            .into_iter()
            .filter(|row| row.address.parse::<Ipv4Addr>() == Ok(address));
        let row = matches
            .next()
            .ok_or_else(|| invalid("Choose an assigned local IPv4 address"))?;
        if matches.next().is_some() {
            return Err(invalid("Choose an IPv4 address unique to one interface"));
        }
        let mask = row
            .mask
            .parse::<Ipv4Addr>()
            .map_err(|_| invalid("Invalid interface subnet mask"))?;
        let bits = u32::from(mask);
        let prefix = bits.leading_ones();
        if !private(address) || !(1..=31).contains(&prefix) || bits != u32::MAX << (32 - prefix) {
            return Err(invalid(
                "Discovery requires a private or link-local IPv4 subnet",
            ));
        }
        let interface = Self {
            address,
            mask: bits,
        };
        if !interface.host(address) {
            return Err(invalid("Discovery address cannot be a subnet endpoint"));
        }
        Ok(interface)
    }

    fn host(self, address: Ipv4Addr) -> bool {
        let host = u32::from(address) & !self.mask;
        // RFC 3021 permits both addresses on a point-to-point /31.
        self.mask == u32::MAX - 1 || (host != 0 && host != !self.mask)
    }

    fn permits(self, address: Ipv4Addr) -> bool {
        let local =
            private(address) || (cfg!(test) && self.address.is_loopback() && address.is_loopback());
        local
            && address != self.address
            && self.host(address)
            && u32::from(address) & self.mask == u32::from(self.address) & self.mask
    }
}

fn packet(magic: &[u8; 4], nonce: &[u8; 16]) -> [u8; PACKET] {
    let mut bytes = [0; PACKET];
    bytes[..4].copy_from_slice(magic);
    bytes[4..].copy_from_slice(nonce);
    bytes
}

pub fn scan(address: Ipv4Addr) -> io::Result<Vec<Ipv4Addr>> {
    let interface = Interface::from_adapter(address)?;
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.bind(&SocketAddrV4::new(address, 0).into())?;
    socket.set_multicast_if_v4(&address)?;
    socket.set_multicast_ttl_v4(1)?;
    socket.set_multicast_loop_v4(false)?;
    scan_on(
        &socket.into(),
        SocketAddrV4::new(GROUP, PORT),
        interface,
        SURVEY,
    )
}

fn scan_on(
    socket: &UdpSocket,
    target: SocketAddrV4,
    interface: Interface,
    duration: Duration,
) -> io::Result<Vec<Ipv4Addr>> {
    let nonce = crate::crypto::random::<16>()
        .map_err(|_| io::Error::other("Discovery random nonce unavailable"))?;
    let query = packet(QUERY, &nonce);
    let expected = packet(REPLY, &nonce);
    let start = Instant::now();
    let deadline = start + duration;
    let mut next = start;
    let mut remaining = 3;
    let mut peers = BTreeSet::new();
    // An extra byte distinguishes an oversized datagram from an exact frame.
    let mut received = [0; PACKET + 1];
    while Instant::now() < deadline && peers.len() < MAX_PEERS {
        if remaining > 0 && Instant::now() >= next {
            socket.send_to(&query, target)?;
            remaining -= 1;
            next = Instant::now() + Duration::from_millis(250);
        }
        socket.set_read_timeout(Some(POLL))?;
        match socket.recv_from(&mut received) {
            Ok((PACKET, SocketAddr::V4(peer)))
                if interface.permits(*peer.ip()) && received[..PACKET] == expected =>
            {
                peers.insert(*peer.ip());
            }
            Ok(_) => {}
            Err(error) if transient(&error) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(peers.into_iter().collect())
}

fn transient(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted)
        // Winsock reports oversized UDP datagrams as WSAEMSGSIZE.
        || cfg!(windows) && error.raw_os_error() == Some(10040)
}

/// Advertises for one bounded window. Drop or explicitly stop before sending.
pub struct Advertisement {
    stopped: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Advertisement {
    pub fn start(address: Ipv4Addr) -> io::Result<Self> {
        let interface = Interface::from_adapter(address)?;
        let listener = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT))?;
        listener.join_multicast_v4(&GROUP, &address)?;
        listener.set_read_timeout(Some(POLL))?;
        let responder = UdpSocket::bind((address, 0))?;
        responder.set_write_timeout(Some(POLL))?;
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = stopped.clone();
        let worker = thread::Builder::new()
            .name("migrasoft-discovery".into())
            .spawn(move || {
                respond(
                    &listener,
                    &responder,
                    interface,
                    Instant::now() + ADVERTISE,
                    &flag,
                );
            })?;
        Ok(Self {
            stopped,
            worker: Some(worker),
        })
    }
}

impl Drop for Advertisement {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn respond(
    listener: &UdpSocket,
    responder: &UdpSocket,
    interface: Interface,
    deadline: Instant,
    stopped: &AtomicBool,
) {
    let mut bytes = [0; PACKET + 1];
    let mut replies = 0;
    while Instant::now() < deadline && !stopped.load(Ordering::Relaxed) && replies < MAX_REPLIES {
        match listener.recv_from(&mut bytes) {
            Ok((PACKET, SocketAddr::V4(peer)))
                if interface.permits(*peer.ip()) && &bytes[..4] == QUERY =>
            {
                if stopped.load(Ordering::Relaxed) {
                    break;
                }
                bytes[..4].copy_from_slice(REPLY);
                // Replies contain the request nonce and are no larger than requests.
                let _ = responder.send_to(&bytes[..PACKET], peer);
                replies += 1;
            }
            Ok(_) => {}
            Err(error) if transient(&error) => {}
            Err(_) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subnet_limits_reject_public_network_and_broadcast_addresses() {
        let interface = Interface {
            address: Ipv4Addr::new(192, 168, 4, 2),
            mask: 0xffff_ff00,
        };
        assert!(interface.permits(Ipv4Addr::new(192, 168, 4, 31)));
        for address in [
            interface.address,
            Ipv4Addr::new(192, 168, 5, 31),
            Ipv4Addr::new(192, 168, 4, 0),
            Ipv4Addr::new(192, 168, 4, 255),
            Ipv4Addr::new(8, 8, 8, 8),
        ] {
            assert!(!interface.permits(address));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn discovery_checks_nonce_shape_and_deduplicates_addresses() {
        // Exercise real UDP sockets without relying on multicast support in CI.
        // The test worker sends over loopback; test scope maps loopback below.
        let server = UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 2), 0)).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let SocketAddr::V4(target) = server.local_addr().unwrap() else {
            panic!("expected IPv4")
        };
        let worker = thread::spawn(move || {
            let mut query = [0; PACKET];
            let (size, peer) = server.recv_from(&mut query).unwrap();
            assert_eq!(size, PACKET);
            assert_eq!(&query[..4], QUERY);
            query[..4].copy_from_slice(REPLY);
            let mut wrong = query;
            wrong[4] ^= 1;
            let wrong_nonce = UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 3), 0)).unwrap();
            wrong_nonce.send_to(&wrong, peer).unwrap();
            let oversized = UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 4), 0)).unwrap();
            oversized
                .send_to(&[query.as_slice(), &[0]].concat(), peer)
                .unwrap();
            server.send_to(&query, peer).unwrap();
            server.send_to(&query, peer).unwrap();
        });
        let interface = Interface {
            address: Ipv4Addr::LOCALHOST,
            mask: 0xff00_0000,
        };
        let peers = scan_on(&client, target, interface, Duration::from_millis(450)).unwrap();
        worker.join().unwrap();
        assert_eq!(peers, [Ipv4Addr::new(127, 0, 0, 2)]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn advertises_only_matching_queries_and_stops() {
        let scan_address = Ipv4Addr::LOCALHOST;
        let advertise_address = Ipv4Addr::new(127, 0, 0, 2);
        let listener = UdpSocket::bind((advertise_address, 0)).unwrap();
        listener.set_read_timeout(Some(POLL)).unwrap();
        let responder = UdpSocket::bind((advertise_address, 0)).unwrap();
        let target = listener.local_addr().unwrap();
        let interface = Interface {
            address: advertise_address,
            mask: 0xff00_0000,
        };
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = stopped.clone();
        let worker = thread::spawn(move || {
            respond(
                &listener,
                &responder,
                interface,
                Instant::now() + SURVEY,
                &flag,
            )
        });
        let advertisement = Advertisement {
            stopped,
            worker: Some(worker),
        };
        let scanner = UdpSocket::bind((scan_address, 0)).unwrap();
        scanner.set_read_timeout(Some(POLL)).unwrap();
        let nonce = [4; 16];
        let query = packet(QUERY, &nonce);
        scanner.send_to(&packet(REPLY, &nonce), target).unwrap();
        let mut response = [0; PACKET + 1];
        assert!(transient(&scanner.recv_from(&mut response).unwrap_err()));
        scanner.send_to(&query, target).unwrap();
        let (length, address) = scanner.recv_from(&mut response).unwrap();
        assert_eq!(address.ip(), advertise_address);
        assert_eq!(&response[..length], &packet(REPLY, &nonce));
        drop(advertisement);
        assert!(UdpSocket::bind(target).is_ok());
    }
}
