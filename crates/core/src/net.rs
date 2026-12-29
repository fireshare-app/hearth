//! Connecting: which addresses a name may lead to, and the HTTP clients.
use crate::address::{Address, is_private, is_private_ip};
use crate::{Error, Result};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::net::SocketAddr;
use std::time::Duration;
use url::Url;

pub const AGENT: &str = concat!("Fireshare/", env!("CARGO_PKG_VERSION"));

/// What a name is allowed to turn out to be. Names are looked up and judged in one place, so
/// there is no moment between the check and the connection in which one could change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Leads {
    Anywhere,
    /// A server on the internet sent the app here. It may not point it at someone's router.
    PublicOnly,
    /// Without HTTPS, which is for a network of one's own.
    PrivateOnly,
}

impl Leads {
    fn allows(self, ip: std::net::IpAddr) -> bool {
        match self {
            Leads::Anywhere => true,
            Leads::PublicOnly => !is_private_ip(ip) && !ip.is_unspecified() && !ip.is_multicast(),
            Leads::PrivateOnly => is_private_ip(ip),
        }
    }

    pub fn to(address: &Address) -> Leads {
        if address.is_encrypted() { Leads::Anywhere } else { Leads::PrivateOnly }
    }
}

pub async fn resolve(host: &str, port: u16, leads: Leads) -> std::io::Result<Vec<SocketAddr>> {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let found: Vec<_> = tokio::net::lookup_host((host, port)).await?.filter(|a| leads.allows(a.ip())).collect();
    if found.is_empty() {
        return Err(std::io::Error::other("the address leads somewhere it may not"));
    }
    Ok(found)
}

struct Resolver(Leads);

impl Resolve for Resolver {
    fn resolve(&self, name: Name) -> Resolving {
        let leads = self.0;
        Box::pin(async move {
            let found = resolve(name.as_str(), 0, leads).await?;
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

/// No client follows redirects by itself: a token must never go along to another server.
/// Cookies are only kept for a server's own client, and hold what a password unlocked.
pub fn client(leads: Leads, cookies: bool) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .referer(false)
        .cookie_store(cookies)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(60))
        .dns_resolver(std::sync::Arc::new(Resolver(leads)))
        .build()
        .map_err(|_| Error::new("start", "The app could not set up its connections."))
}

/// Which addresses a place a server's media was moved to (an S3 bucket) may lead to: a server
/// on the internet can't have the app look inside the network it runs in.
/// `stranger` for one that nobody signed in to, which gets no say in where home is.
pub async fn elsewhere(from: &Address, to: &Url, stranger: bool) -> Result<Leads> {
    let refused = || Error::new("redirect", "The server sent the app somewhere it won't go.");
    let host = to.host().ok_or_else(refused)?;
    let leads = if !stranger && leads_home(from).await { Leads::Anywhere } else { Leads::PublicOnly };
    let literal = match host {
        url::Host::Ipv4(ip) => Some(std::net::IpAddr::V4(ip)),
        url::Host::Ipv6(ip) => Some(std::net::IpAddr::V6(ip)),
        url::Host::Domain(_) => None,
    };
    // Looking a name up is where the client judges it; an address in numbers is not looked up.
    let ok = literal.is_none_or(|ip| leads.allows(ip)) && (leads == Leads::Anywhere || !is_private(&host));
    let encrypted = to.scheme() == "https" || (to.scheme() == "http" && leads == Leads::Anywhere && !from.is_encrypted());
    if !ok || !encrypted || !to.username().is_empty() {
        return Err(refused());
    }
    Ok(leads)
}

/// Whether the server itself is on a private network, also behind a public name.
async fn leads_home(server: &Address) -> bool {
    if server.is_private() {
        return true;
    }
    let Ok(url) = server.join("/") else { return false };
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else { return false };
    resolve(host, port, Leads::PrivateOnly).await.is_ok()
}

/// A failed request in words, without the address in it (which may hold a signed link).
pub fn failed(e: reqwest::Error) -> Error {
    let mut text = String::new();
    let mut at: Option<&dyn std::error::Error> = Some(&e);
    while let Some(inner) = at {
        text.push_str(&inner.to_string().to_lowercase());
        at = inner.source();
    }
    if e.is_timeout() {
        Error::new("offline", "The server took too long to answer.")
    } else if text.contains("certificate") || text.contains("trust") || text.contains("ssl") || text.contains("tls") {
        Error::new("certificate", "This server's certificate isn't valid, so the connection isn't safe. Its owner needs to fix it.")
    } else {
        Error::new("offline", "The server can't be reached. Check the address, and that it's running.")
    }
}
