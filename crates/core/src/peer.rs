//! Whose program is at the other end of a connection on this very computer. Linux says so of
//! each one, to everyone.
use std::net::SocketAddrV4;

/// As /proc/net/tcp writes it: the address in the order the processor has it, the port as it is.
fn written(a: SocketAddrV4) -> String {
    format!("{:08X}:{:04X}", u32::from_ne_bytes(a.ip().octets()), a.port())
}

/// The account that has the connection from `peer` to `ours`, by what is in /proc/net/tcp or tcp6.
fn owner(table: &str, peer: SocketAddrV4, ours: SocketAddrV4) -> Option<u32> {
    // In tcp6 the same address comes with more in front.
    let (peer, ours) = (written(peer), written(ours));
    table.lines().skip(1).find_map(|line| {
        let mut parts = line.split_whitespace().skip(1);
        let (from, to) = (parts.next()?, parts.next()?);
        (from.ends_with(&peer) && to.ends_with(&ours)).then(|| parts.nth(4)?.parse().ok())?
    })
}

/// Whether the one who asks is a program of the account this one runs under. Where the system
/// doesn't say, the answer is yes.
pub fn is_ours(peer: SocketAddrV4, ours: SocketAddrV4) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let tables: Vec<_> = ["/proc/net/tcp", "/proc/net/tcp6"].iter().filter_map(|f| std::fs::read_to_string(f).ok()).collect();
        let Ok(me) = std::fs::metadata("/proc/self").map(|m| m.uid()) else { return true };
        tables.is_empty() || tables.iter().find_map(|t| owner(t, peer, ours)) == Some(me)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = owner("", peer, ours);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_connection_it_is() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
             0: 0100007F:1435 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 100 1 0 100 0 0 10 0\n\
             1: 0100007F:1435 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 101 1 0 20 4 30 10 -1\n\
             2: 0100007F:C350 0100007F:1435 01 00000000:00000000 00:00000000 00000000  1001        0 102 1 0 20 4 30 10 -1\n";
        let at = |port| SocketAddrV4::new([127, 0, 0, 1].into(), port);
        assert_eq!(owner(table, at(50000), at(5173)), Some(1001));
        assert_eq!(owner(table, at(50001), at(5173)), None);
        assert_eq!(owner(table, at(50000), at(5174)), None);
        let six = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
             0: 0000000000000000FFFF00000100007F:C350 0000000000000000FFFF00000100007F:1435 01 00000000:00000000 00:00000000 00000000  1002        0 103 1 0 20 4 30 10 -1\n";
        assert_eq!(owner(six, at(50000), at(5173)), Some(1002));
    }

    #[test]
    fn this_program_is_ours() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let from = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let four = |a| match a { std::net::SocketAddr::V4(a) => a, _ => unreachable!() };
        assert!(is_ours(four(from.local_addr().unwrap()), four(listener.local_addr().unwrap())));
    }
}
