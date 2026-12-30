//! The sockets, and what this PC's address looks like from outside.
use std::io::Result;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket as StdSocket};
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

/// A key frame is some hundred packets at once, for each who watches.
const BUFFER: usize = 4 * 1024 * 1024;

pub struct Packet {
    pub from: SocketAddr,
    /// The socket it came in on.
    pub to: SocketAddr,
    pub bytes: Vec<u8>,
}

pub struct Socket {
    pub at: SocketAddr,
    socket: Arc<UdpSocket>,
    reader: tokio::task::JoinHandle<()>,
    /// As the internet sees it, once a STUN server said so.
    pub outside: Option<SocketAddr>,
    asked: [u8; 12],
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

impl Socket {
    pub fn open(ip: IpAddr, packets: mpsc::Sender<Packet>) -> Result<Socket> {
        let raw = socket2::Socket::new(socket2::Domain::for_address((ip, 0).into()), socket2::Type::DGRAM, None)?;
        let _ = raw.set_send_buffer_size(BUFFER);
        let _ = raw.set_recv_buffer_size(BUFFER);
        raw.set_nonblocking(true)?;
        raw.bind(&SocketAddr::from((ip, 0)).into())?;
        let socket = Arc::new(UdpSocket::from_std(raw.into())?);
        let at = socket.local_addr()?;
        let listening = socket.clone();
        let reader = tokio::spawn(async move {
            let mut buffer = vec![0; 2048];
            let mut errors = 0;
            loop {
                match listening.recv_from(&mut buffer).await {
                    Ok((n, from)) => {
                        errors = 0;
                        if packets.send(Packet { from, to: at, bytes: buffer[..n].to_vec() }).await.is_err() {
                            return;
                        }
                    }
                    // Windows says here that an earlier packet found nobody. The next may.
                    Err(_) if errors < 100 => {
                        errors += 1;
                        tokio::task::yield_now().await;
                    }
                    // Nothing but errors: the socket itself may be gone, and that doesn't pass.
                    Err(_) => tokio::time::sleep(std::time::Duration::from_millis(20)).await,
                }
            }
        });
        Ok(Socket { at, socket, reader, outside: None, asked: [0; 12] })
    }

    /// Lost is lost, as on the way there: who misses it asks again.
    pub async fn send(&self, bytes: &[u8], to: SocketAddr) {
        let _ = self.socket.send_to(bytes, to).await;
    }

    /// Asks where this socket is seen at from outside. Asked now and then, it also keeps the
    /// way in open.
    pub async fn ask(&mut self, servers: &[SocketAddr]) {
        self.asked = rand::random();
        for server in servers.iter().filter(|s| s.is_ipv4() == self.at.is_ipv4()) {
            self.send(&question(&self.asked), *server).await;
        }
    }

    /// Whether the packet was the answer to that.
    pub fn told(&mut self, bytes: &[u8]) -> bool {
        match answer(bytes, &self.asked) {
            Some(outside) => {
                self.outside = Some(outside);
                true
            }
            None => false,
        }
    }
}

/// This PC's own addresses, as the ones it would reach the internet from. No packet is sent.
pub fn own() -> Vec<IpAddr> {
    let from = |any: IpAddr, to: IpAddr| {
        let socket = StdSocket::bind((any, 0)).ok()?;
        socket.connect((to, 9)).ok()?;
        socket.local_addr().ok().map(|a| a.ip())
    };
    let four = from(Ipv4Addr::UNSPECIFIED.into(), Ipv4Addr::new(192, 0, 2, 1).into()).filter(|ip| !ip.is_unspecified() && !ip.is_loopback());
    let six = from(Ipv6Addr::UNSPECIFIED.into(), Ipv6Addr::new(0x2001, 0x4860, 0x4860, 0, 0, 0, 0, 0x8888).into())
        // Only one the internet can reach. The rest of them the other end has no way to.
        .filter(|ip| matches!(ip, IpAddr::V6(ip) if ip.segments()[0] & 0xe000 == 0x2000));
    four.into_iter().chain(six).collect()
}

const COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];

/// A STUN binding request (RFC 8489) with nothing in it.
fn question(id: &[u8; 12]) -> [u8; 20] {
    let mut q = [0; 20];
    q[1] = 1;
    q[4..8].copy_from_slice(&COOKIE);
    q[8..].copy_from_slice(id);
    q
}

fn answer(bytes: &[u8], id: &[u8; 12]) -> Option<SocketAddr> {
    if bytes.len() < 20 || bytes[..2] != [1, 1] || bytes[4..8] != COOKIE || bytes[8..20] != id[..] || id == &[0; 12] {
        return None;
    }
    let mut rest = &bytes[20..];
    while rest.len() >= 4 {
        let (kind, long) = (u16::from_be_bytes([rest[0], rest[1]]), usize::from(u16::from_be_bytes([rest[2], rest[3]])));
        let value = rest.get(4..4 + long)?;
        // XOR-MAPPED-ADDRESS: hidden from routers that change addresses wherever they see them.
        if kind == 0x20 && long >= 8 {
            let port = u16::from_be_bytes([value[2] ^ COOKIE[0], value[3] ^ COOKIE[1]]);
            let hidden: Vec<u8> = value[4..].iter().zip(COOKIE.iter().chain(id)).map(|(a, b)| a ^ b).collect();
            return match (value[1], hidden.len()) {
                (1, 4) => Some((<[u8; 4]>::try_from(hidden).ok()?, port).into()),
                (2, 16) => Some((<[u8; 16]>::try_from(hidden).ok()?, port).into()),
                _ => None,
            };
        }
        rest = rest.get(4 + long.next_multiple_of(4)..)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_one_is_seen_from_outside() {
        // RFC 5769, 2.2: the sample answer, with its software and integrity attributes.
        let id = [0xb7, 0xe7, 0xa7, 0x01, 0xbc, 0x34, 0xd6, 0x86, 0xfa, 0x87, 0xdf, 0xae];
        let mut said = vec![1, 1, 0, 0x3c, 0x21, 0x12, 0xa4, 0x42];
        said.extend(id);
        said.extend([0x80, 0x22, 0, 0x0b]);
        said.extend(*b"test vector ");
        said.extend([0, 0x20, 0, 8, 0, 1, 0xa1, 0x47, 0xe1, 0x12, 0xa6, 0x43]);
        assert_eq!(answer(&said, &id), Some("192.0.2.1:32853".parse().unwrap()));
        // Someone else's answer, one cut short, and one to a question never asked.
        assert_eq!(answer(&said, &[1; 12]), None);
        for n in 0..said.len() {
            assert_eq!(answer(&said[..n], &id), None, "{n}");
        }
        assert_eq!(answer(&question(&id), &id), None);
        assert_eq!(answer(&[&[1, 1, 0, 0, 0x21, 0x12, 0xa4, 0x42][..], &[0; 12]].concat(), &[0; 12]), None);
    }
}
