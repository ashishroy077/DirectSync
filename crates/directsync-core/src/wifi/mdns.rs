use crate::error::{CoreError, CoreResult};
use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::net::{IpAddr, Ipv4Addr};

pub const DIRECTSYNC_MDNS_SERVICE_TYPE: &str = "_directsync._tcp.local.";

/// Detects the primary non-loopback IPv4 LAN address on this machine, falling back to `127.0.0.1`.
pub fn detect_lan_ipv4() -> Ipv4Addr {
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if iface.is_loopback() {
                continue;
            }
            if let IpAddr::V4(v4) = iface.addr.ip() {
                if !v4.is_link_local() {
                    return v4;
                }
            }
        }
    }
    Ipv4Addr::LOCALHOST
}

/// Active mDNS/Bonjour service registration handle for `_directsync._tcp.local.`.
pub struct MdnsAdvertiser {
    daemon: ServiceDaemon,
    fullname: String,
}

impl MdnsAdvertiser {
    /// Registers DirectSync's Wi-Fi sync endpoint over mDNS/Bonjour on the local LAN.
    pub fn register(instance_name: &str, lan_ip: Ipv4Addr, port: u16) -> CoreResult<Self> {
        let daemon = ServiceDaemon::new()
            .map_err(|e| CoreError::Config(format!("failed to start mDNS daemon: {e}")))?;

        let clean_instance: String = instance_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(15)
            .collect();
        let instance = if clean_instance.is_empty() {
            "directsync".to_string()
        } else {
            clean_instance
        };
        let host_name = format!("{instance}.local.");
        let ip_str = lan_ip.to_string();
        let properties = [("version", "0.1.0"), ("api", "v1"), ("auth", "token")];

        let service = ServiceInfo::new(
            DIRECTSYNC_MDNS_SERVICE_TYPE,
            &instance,
            &host_name,
            &ip_str,
            port,
            &properties[..],
        )
        .map_err(|e| CoreError::Config(format!("invalid mDNS service info: {e}")))?;

        let fullname = service.get_fullname().to_string();
        daemon
            .register(service)
            .map_err(|e| CoreError::Config(format!("failed to register mDNS service: {e}")))?;

        Ok(Self { daemon, fullname })
    }

    pub fn fullname(&self) -> &str {
        &self.fullname
    }

    pub fn stop(self) {
        let _ = self.daemon.unregister(&self.fullname);
        let _ = self.daemon.shutdown();
    }
}

impl Drop for MdnsAdvertiser {
    fn drop(&mut self) {
        let _ = self.daemon.unregister(&self.fullname);
        let _ = self.daemon.shutdown();
    }
}
