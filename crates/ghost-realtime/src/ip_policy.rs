//! The user's IP block list and inbound allow list for the native p2p node.
//! Rules are single addresses or CIDR ranges, IPv4 or IPv6. p2p-net itself
//! has no address filter, so the app enforces these: it refuses to dial a
//! blocked address and disconnects a peer whose address the policy refuses.

use std::net::IpAddr;

use crate::P2pInfrastructure;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IpRule {
    network: IpAddr,
    prefix: u8,
}

impl IpRule {
    fn parse(text: &str) -> Result<Self, String> {
        let invalid = || format!("{text:?} is not an IP address or CIDR range");
        let (address, prefix) = match text.split_once('/') {
            Some((address, prefix)) => (address, Some(prefix.trim())),
            None => (text, None),
        };
        let network: IpAddr = address.trim().parse().map_err(|_| invalid())?;
        let prefix = parse_prefix(prefix, &network).ok_or_else(invalid)?;
        Ok(Self { network, prefix })
    }

    fn contains(&self, ip: IpAddr) -> bool {
        match (self.network, ip) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                same_prefix(u32::from(net).into(), u32::from(ip).into(), self.prefix, 32)
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => {
                same_prefix(u128::from(net), u128::from(ip), self.prefix, 128)
            }
            _ => false,
        }
    }
}

/// A CIDR prefix length; none means the whole address.
fn parse_prefix(text: Option<&str>, network: &IpAddr) -> Option<u8> {
    let width = if network.is_ipv4() { 32 } else { 128 };
    match text {
        None => Some(width),
        Some(text) => text.parse::<u8>().ok().filter(|prefix| *prefix <= width),
    }
}

fn same_prefix(network: u128, ip: u128, prefix: u8, width: u32) -> bool {
    let host_bits = width - u32::from(prefix);
    network.checked_shr(host_bits).unwrap_or(0) == ip.checked_shr(host_bits).unwrap_or(0)
}

fn parse_rules(rules: &[String]) -> Result<Vec<IpRule>, String> {
    rules.iter().map(|rule| IpRule::parse(rule)).collect()
}

/// Checks a settings list of IP rules, naming the first invalid entry.
pub fn validate_ip_rules(rules: &[String]) -> Result<(), String> {
    parse_rules(rules).map(|_| ())
}

/// The IP of a multiaddr's `/ip4/` or `/ip6/` component, if it has one.
pub fn multiaddr_ip(address: &str) -> Option<IpAddr> {
    let mut parts = address.split('/');
    while let Some(part) = parts.next() {
        if part == "ip4" || part == "ip6" {
            return parts.next()?.parse().ok();
        }
    }
    None
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IpPolicy {
    blocked: Vec<IpRule>,
    allowed_inbound: Vec<IpRule>,
}

impl IpPolicy {
    pub fn new(infrastructure: &P2pInfrastructure) -> Result<Self, String> {
        Ok(Self {
            blocked: parse_rules(&infrastructure.blocked_ips)?,
            allowed_inbound: parse_rules(&infrastructure.allowed_inbound_ips)?,
        })
    }

    pub fn is_active(&self) -> bool {
        !self.blocked.is_empty() || !self.allowed_inbound.is_empty()
    }

    fn is_blocked(&self, ip: IpAddr) -> bool {
        self.blocked.iter().any(|rule| rule.contains(ip))
    }

    /// Whether this node may dial `address`.
    pub fn admits_dial(&self, address: &str) -> bool {
        multiaddr_ip(address).is_none_or(|ip| !self.is_blocked(ip))
    }

    /// Whether a connected peer known at `addresses` may stay connected. Any
    /// blocked address refuses it; a non-empty allow list also requires an
    /// allowed address, so a peer seen only through a relay is refused.
    pub fn admits_peer(&self, addresses: &[String]) -> bool {
        let ips: Vec<IpAddr> = addresses.iter().filter_map(|a| multiaddr_ip(a)).collect();
        if ips.iter().any(|ip| self.is_blocked(*ip)) {
            return false;
        }
        self.allowed_inbound.is_empty()
            || ips
                .iter()
                .any(|ip| self.allowed_inbound.iter().any(|rule| rule.contains(*ip)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(blocked: &[&str], allowed: &[&str]) -> IpPolicy {
        IpPolicy::new(&P2pInfrastructure {
            blocked_ips: blocked.iter().map(|s| s.to_string()).collect(),
            allowed_inbound_ips: allowed.iter().map(|s| s.to_string()).collect(),
            ..P2pInfrastructure::default()
        })
        .expect("valid rules")
    }

    #[test]
    fn rules_parse_addresses_and_ranges() {
        assert!(
            validate_ip_rules(&["10.0.0.1".into(), "10.0.0.0/8".into(), "fd00::/8".into()]).is_ok()
        );
        for bad in ["10.0.0.1/", "10.0.0.0/33", "::/129", "host", "10.0.0.1/x"] {
            assert!(validate_ip_rules(&[bad.into()]).is_err(), "{bad}");
        }
    }

    #[test]
    fn block_list_refuses_dials_and_peers() {
        let policy = policy(&["203.0.113.0/24"], &[]);
        assert!(!policy.admits_dial("/ip4/203.0.113.9/tcp/1/p2p/x"));
        assert!(policy.admits_dial("/ip4/198.51.100.1/tcp/1"));
        assert!(policy.admits_dial("/dns4/relay.example/tcp/443/wss"));
        assert!(!policy.admits_peer(&["/ip4/203.0.113.9/tcp/1".into()]));
        assert!(policy.admits_peer(&[]));
    }

    #[test]
    fn allow_list_requires_an_allowed_address() {
        let policy = policy(&[], &["192.168.1.0/24", "fd00::1"]);
        assert!(policy.admits_peer(&["/ip4/192.168.1.20/udp/1/quic-v1".into()]));
        assert!(policy.admits_peer(&["/ip6/fd00::1/tcp/1".into()]));
        assert!(!policy.admits_peer(&["/ip4/10.0.0.2/tcp/1".into()]));
        assert!(!policy.admits_peer(&[]));
        assert!(policy.is_active());
        assert!(!IpPolicy::default().is_active());
    }
}
