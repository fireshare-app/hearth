//! Where a server is, from what someone typed or pasted, and invite links.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

/// A server's address: scheme, host and port, and nothing after.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Address(Url);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub server: Address,
    pub code: String,
}

fn bad(text: &str) -> Error {
    Error::new("address", text)
}

impl Address {
    /// `clips.example.com`, `192.168.1.20:8080` or a whole address. Without a scheme it is
    /// https://. Plain http:// is only for a private address, and only when it is typed:
    /// whoever asks for the page has to agree to it as well (see `Servers::add`).
    pub fn parse(typed: &str) -> Result<Address> {
        let typed = typed.trim();
        if typed.is_empty() || typed.len() > 300 || typed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(bad("Enter the server's address, such as clips.example.com."));
        }
        let whole = if typed.contains("://") { typed.to_string() } else { format!("https://{typed}") };
        let url = Url::parse(&whole).map_err(|_| bad("That isn't an address. It looks like clips.example.com."))?;
        Address::from_url(&url)
    }

    fn from_url(url: &Url) -> Result<Address> {
        if !url.username().is_empty() || url.password().is_some() {
            // https://clips.example.com@evil.example opens evil.example.
            return Err(bad("Take the part before the @ out of the address."));
        }
        let Some(host) = url.host() else { return Err(bad("That address has no server in it.")) };
        match url.scheme() {
            "https" => {}
            "http" if is_private(&host) => {}
            "http" => return Err(Error::new("needs_https", "This server is on the internet without HTTPS, so your password could be read on the way. Ask its owner to turn HTTPS on.")),
            _ => return Err(bad("The address must start with https://.")),
        }
        let mut clean = url.clone();
        clean.set_path("/");
        clean.set_query(None);
        clean.set_fragment(None);
        Ok(Address(clean))
    }

    pub fn is_encrypted(&self) -> bool {
        self.0.scheme() == "https"
    }

    pub fn is_private(&self) -> bool {
        self.0.host().is_some_and(|h| is_private(&h))
    }

    /// An address in numbers, which is not looked up and so not judged by what it leads to.
    pub fn is_number(&self) -> bool {
        !matches!(self.0.host(), Some(Host::Domain(_)))
    }

    /// As shown to people: the real name in ASCII, so a lookalike letter shows as xn--….
    pub fn shown(&self) -> String {
        let host = self.0.host_str().unwrap_or_default();
        self.0.port().map_or(host.to_string(), |p| format!("{host}:{p}"))
    }

    /// Without the slash at the end.
    pub fn origin(&self) -> String {
        self.0.as_str().trim_end_matches('/').to_string()
    }

    pub fn is_same_place(&self, url: &Url) -> bool {
        url.origin() == self.0.origin()
    }

    /// An address on this server. `path` must be a plain path: what would lead elsewhere, up,
    /// or into a query is refused rather than cleaned.
    pub fn join(&self, path: &str) -> Result<Url> {
        let odd = |c: char| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '?' | '#');
        if !path.starts_with('/') || path.starts_with("//") || path.contains(odd) {
            return Err(Error::new("path", "That isn't a path on the server."));
        }
        // Dots written as %2e count as dots to a browser and to some servers.
        let plain = path.to_ascii_lowercase().replace("%2e", ".").replace("%2f", "/").replace("%5c", "/");
        if plain.split('/').any(|part| part == ".." || part == ".") {
            return Err(Error::new("path", "That isn't a path on the server."));
        }
        let mut url = self.0.clone();
        url.set_path(path);
        Ok(url)
    }

    /// The same, for a WebSocket.
    pub fn join_socket(&self, path: &str) -> Result<Url> {
        let mut url = self.join(path)?;
        let scheme = if self.is_encrypted() { "wss" } else { "ws" };
        url.set_scheme(scheme).map_err(|_| Error::new("path", "That isn't a path on the server."))?;
        Ok(url)
    }
}

impl TryFrom<String> for Address {
    type Error = Error;
    fn try_from(text: String) -> Result<Address> {
        Address::parse(&text)
    }
}

impl From<Address> for String {
    fn from(a: Address) -> String {
        a.origin()
    }
}

/// On this machine or a network of someone's own, where getting a certificate is hard.
pub fn is_private(host: &Host<&str>) -> bool {
    match host {
        Host::Ipv4(ip) => is_private_ip(IpAddr::V4(*ip)),
        Host::Ipv6(ip) => is_private_ip(IpAddr::V6(*ip)),
        Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost" || name.ends_with(".localhost") || name.ends_with(".local") || name.ends_with(".home.arpa")
        }
    }
}

pub fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => private_v4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => private_v4(v4),
            None => ip == Ipv6Addr::LOCALHOST || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80,
        },
    }
}

fn private_v4(ip: Ipv4Addr) -> bool {
    // 100.64/10 is what Tailscale and similar give their machines.
    ip.is_loopback() || ip.is_private() || ip.is_link_local() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64)
}

/// Out on the internet. Not simply what isn't private: some addresses are neither, and some
/// IPv6 ones are another way to an IPv4 one.
pub fn is_public_ip(ip: IpAddr) -> bool {
    let ip = match ip {
        IpAddr::V4(ip) => return public_v4(ip),
        IpAddr::V6(ip) => ip,
    };
    let s = ip.segments();
    let four = |high: u16, low: u16| public_v4(Ipv4Addr::from((high as u32) << 16 | low as u32));
    match s {
        // Mapped, and by NAT64 or 6to4: wherever that IPv4 address is.
        [0, 0, 0, 0, 0, 0xffff, high, low] | [0x64, 0xff9b, 0, 0, 0, 0, high, low] | [0x2002, high, low, ..] => four(high, low),
        // This machine, no address, and a network's own NAT64.
        [0, 0, 0, 0, 0, 0, ..] | [0x64, 0xff9b, 1, ..] => false,
        // Addresses of one's own network, old and new, and those for many at once.
        _ => !is_private_ip(ip.into()) && s[0] & 0xffc0 != 0xfec0 && !ip.is_multicast(),
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    // "This network", and from 224 on: for many at once, never given out, and for everyone near.
    !private_v4(ip) && (1..224).contains(&ip.octets()[0])
}

/// Random ones have 22 characters. The code of a permanent invite is what its maker chose.
fn is_code(code: &str) -> bool {
    (3..=32).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// An invite, from its page's address (https://clips.example.com/join#code) or from the link
/// that page opens the app with (fireshare://join?server=…#code). It only ever says where an
/// invite is from: nothing is joined until someone chooses to on the screen that shows it.
pub fn invite(link: &str) -> Result<Invite> {
    let not = || Error::new("invite", "That isn't an invite link. It looks like https://clips.example.com/join#…");
    let link = link.trim();
    if link.len() > 500 {
        return Err(not());
    }
    let url = Url::parse(link).map_err(|_| not())?;
    let code = url.fragment().unwrap_or_default().to_string();
    if !is_code(&code) {
        return Err(Error::new("invite", "Part of that invite is missing. Ask for it again, and copy the whole link."));
    }
    let server = if url.scheme() == "fireshare" {
        if url.host_str() != Some("join") {
            return Err(not());
        }
        let mut servers = url.query_pairs().filter(|(k, _)| k == "server");
        match (servers.next(), servers.next()) {
            (Some((_, server)), None) => Address::parse(&server)?,
            _ => return Err(not()),
        }
    } else {
        if url.path().trim_end_matches('/') != "/join" {
            return Err(not());
        }
        Address::from_url(&url)?
    };
    Ok(Invite { server, code })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "abcdefghijklmnopqrstuv";

    #[test]
    fn what_people_type() {
        for (typed, origin) in [
            ("clips.example.com", "https://clips.example.com"),
            ("  https://Clips.Example.com/w/abc?x=1#y ", "https://clips.example.com"),
            ("clips.example.com:8443", "https://clips.example.com:8443"),
            ("http://192.168.1.20:8080", "http://192.168.1.20:8080"),
            ("http://localhost:8080/", "http://localhost:8080"),
            ("http://100.101.102.103", "http://100.101.102.103"),
            ("http://nas.local", "http://nas.local"),
            ("http://[::1]:80", "http://[::1]"),
        ] {
            assert_eq!(Address::parse(typed).unwrap().origin(), origin, "{typed}");
        }
        for typed in ["", "  ", "two words", "ftp://x.com", "file:///etc/passwd", "javascript:alert(1)", "https://good.com@evil.com", "https://"] {
            assert!(Address::parse(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn plain_http_is_for_private_addresses_only() {
        for typed in ["http://clips.example.com", "http://8.8.8.8", "http://172.32.0.1", "http://100.128.0.1", "http://localhost.evil.com",
                      "http://192.168.1.1.evil.com", "http://nas", "http://[2001:db8::1]"] {
            assert_eq!(Address::parse(typed).unwrap_err().code, "needs_https", "{typed}");
        }
        // Other ways of writing an address come to the same.
        assert_eq!(Address::parse("http://0x08080808").unwrap_err().code, "needs_https");
        assert_eq!(Address::parse("http://2130706433").unwrap().origin(), "http://127.0.0.1");
    }

    #[test]
    fn what_is_on_the_internet() {
        for ip in ["8.8.8.8", "2606:4700::1111", "::ffff:8.8.8.8", "64:ff9b::808:808", "2002:808:808::1"] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["0.0.0.0", "0.1.2.3", "10.0.0.1", "127.0.0.1", "169.254.169.254", "192.168.1.1", "100.64.0.1", "224.0.0.1", "255.255.255.255",
                   "::", "::1", "::7f00:1", "::ffff:192.168.1.1", "64:ff9b::7f00:1", "64:ff9b::a00:1", "64:ff9b:1::1", "2002:c0a8:101::1", "fd00::1", "fe80::1", "fec0::1", "ff02::1"] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn lookalikes_are_spelled_out() {
        assert_eq!(Address::parse("fireshаre.net").unwrap().shown(), "xn--fireshre-66g.net"); // a Cyrillic а
    }

    #[test]
    fn paths_stay_on_the_server() {
        let a = Address::parse("clips.example.com").unwrap();
        assert_eq!(a.join("/api/videos").unwrap().as_str(), "https://clips.example.com/api/videos");
        assert_eq!(a.join_socket("/_hearth/").unwrap().as_str(), "wss://clips.example.com/_hearth/");
        for path in ["", "api", "//evil.com/x", "/\\evil.com", "/api/../x", "/api/%2e%2E/x", "/api/..%2fx", "/a?b", "/a#b", "/a b", "https://evil.com", "/a\n"] {
            assert!(a.join(path).is_err(), "{path}");
        }
    }

    #[test]
    fn invites() {
        let i = invite(&format!("https://clips.example.com/join#{CODE}")).unwrap();
        assert_eq!((i.server.origin().as_str(), i.code.as_str()), ("https://clips.example.com", CODE));
        let i = invite(&format!("fireshare://join?server=https%3A%2F%2Fclips.example.com#{CODE}")).unwrap();
        assert_eq!(i.server.origin(), "https://clips.example.com");
        // As a browser or Windows hands it on.
        let i = invite(&format!("fireshare://join/?server=https%3A%2F%2Fclips.example.com#{CODE}")).unwrap();
        assert_eq!((i.server.origin().as_str(), i.code.as_str()), ("https://clips.example.com", CODE));
        assert_eq!(invite("https://clips.example.com/join#our-crew").unwrap().code, "our-crew");
        for link in [
            format!("https://clips.example.com/other#{CODE}"), "https://clips.example.com/join#our/crew".into(), "https://clips.example.com/join".into(), "https://clips.example.com/join#ab".into(),
            format!("fireshare://settings?server=https://x.com#{CODE}"), format!("fireshare://join#{CODE}"),
            format!("fireshare://join?server=https://a.com&server=https://b.com#{CODE}"),
            format!("fireshare://join?server=http://clips.example.com#{CODE}"), format!("fireshare://join?server=file:///c:/#{CODE}"),
            format!("javascript://x/join#{CODE}"), "nonsense".into(),
        ] {
            assert!(invite(&link).is_err(), "{link}");
        }
    }
}
