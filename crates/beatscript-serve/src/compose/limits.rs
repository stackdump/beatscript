//! The address key the MCP's per-address rate windows use (`api.IPKey`).

/// `api.IPKey` of what `crate::client_ip` returns: IPv4 as it is, IPv6 as its /64 in canonical form.
pub fn ip_key(ip: &str) -> String {
    if let Some(p) = ip.strip_suffix("/64") {
        if let Ok(a) = p.parse::<std::net::Ipv6Addr>() {
            return format!("{a}/64");
        }
    }
    if let Ok(a) = ip.parse::<std::net::IpAddr>() {
        return match a {
            std::net::IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => v4.to_string(),
                None => {
                    let s = v6.segments();
                    format!("{}/64", std::net::Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
                }
            },
            v4 => v4.to_string(),
        };
    }
    ip.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip_keys() {
        assert_eq!(ip_key("2001:db8:0:0::/64"), "2001:db8::/64");
        assert_eq!(ip_key("127.0.0.1"), "127.0.0.1");
        assert_eq!(ip_key("::ffff:10.0.0.1"), "10.0.0.1");
        assert_eq!(ip_key("2001:db8:1:2:3:4:5:6"), "2001:db8:1:2::/64");
    }
}
