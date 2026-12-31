use axum::extract::{ConnectInfo, Request};
use axum::http::{
    HeaderMap, Uri,
    header::{HOST, ORIGIN},
};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;

#[derive(Clone, Copy)]
pub(super) struct Client {
    pub ip: IpAddr,
    pub secure: bool,
}

impl Client {
    // The host's nginx reaches the container through its bridge gateway.
    // Look it up once at startup. Never trust a standalone server's LAN router.
    pub fn docker_gateway() -> Option<IpAddr> {
        if !cfg!(target_os = "linux") || !Path::new("/.dockerenv").is_file() {
            return None;
        }
        Self::bridge_gateway(&fs::read_to_string("/proc/net/route").ok()?)
    }

    fn bridge_gateway(routes: &str) -> Option<IpAddr> {
        routes.lines().find_map(|line| {
            let mut fields = line.split_ascii_whitespace();
            let (_interface, destination, gateway) =
                (fields.next()?, fields.next()?, fields.next()?);
            let flags = u16::from_str_radix(fields.next()?, 16).ok()?;
            let mask = fields.nth(3)?;
            // A default route must be up, via a gateway, and have a zero netmask.
            if destination != "00000000" || mask != "00000000" || flags & 3 != 3 {
                return None;
            }
            let address = u32::from_str_radix(gateway, 16).ok()?;
            let ip = Ipv4Addr::from(address.to_ne_bytes());
            ip.is_private().then_some(IpAddr::V4(ip))
        })
    }

    pub fn resolve(request: &Request, docker_gateway: Option<IpAddr>) -> Self {
        let peer = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|addr| addr.0.ip().to_canonical());
        let trusted = peer.is_some_and(|ip| ip.is_loopback() || Some(ip) == docker_gateway);
        let peer = peer.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let headers = request.headers();
        let ip = if trusted {
            Self::forwarded_ip(headers).unwrap_or(peer)
        } else {
            peer
        };
        let secure = request.uri().scheme_str() == Some("https")
            || (trusted
                && headers
                    .get("x-forwarded-proto")
                    .is_some_and(|v| v == "https"));
        Self { ip, secure }
    }

    fn forwarded_ip(headers: &HeaderMap) -> Option<IpAddr> {
        // With one trusted hop, nginx appends the peer on the right of XFF.
        let raw = if let Some(ip) = headers.get("x-real-ip") {
            ip.to_str().ok()?
        } else {
            headers
                .get_all("x-forwarded-for")
                .iter()
                .next_back()?
                .to_str()
                .ok()?
                .rsplit(',')
                .next()?
        };
        raw.trim()
            .parse::<IpAddr>()
            .ok()
            .map(|ip| ip.to_canonical())
    }

    pub fn same_origin(&self, headers: &HeaderMap) -> bool {
        if headers
            .get("sec-fetch-site")
            .is_some_and(|v| v != "same-origin" && v != "none")
        {
            return false;
        }
        let Some(origin) = headers.get(ORIGIN) else {
            return true;
        };
        let Ok(uri) = origin.to_str().unwrap_or_default().parse::<Uri>() else {
            return false;
        };
        let scheme = if self.secure { "https" } else { "http" };
        uri.scheme_str() == Some(scheme)
            && uri
                .authority()
                .is_some_and(|host| headers.get(HOST).is_some_and(|v| v == host.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_private_default_gateway_is_selected() {
        let private = Ipv4Addr::new(10, 42, 0, 1);
        let gateway = u32::from_ne_bytes(private.octets());
        let other = u32::from_ne_bytes([203, 0, 113, 1]);
        let mut routes = format!(
            "Iface Destination Gateway Flags RefCnt Use Metric Mask\n\
             eth0 00000000 {gateway:08X} 0001 0 0 0 00000000\n\
             eth0 00000000 {gateway:08X} 0003 0 0 0 0000FFFF\n\
             eth0 00000000 {other:08X} 0003 0 0 0 00000000\n"
        );
        assert_eq!(Client::bridge_gateway(&routes), None);
        routes.push_str(&format!(
            "eth0 00000000 {gateway:08X} 0003 0 0 0 00000000\n"
        ));
        assert_eq!(Client::bridge_gateway(&routes), Some(private.into()));
    }
}
