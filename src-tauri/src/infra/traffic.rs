//! Bytes enviados e recebidos pelo túnel, lidos de /sys (não precisa de root).

use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Traffic {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

pub fn read(iface: &str) -> Option<Traffic> {
    read_in(Path::new("/sys/class/net"), iface)
}

fn read_in(base: &Path, iface: &str) -> Option<Traffic> {
    // O nome vem da saída do openfortivpn; só aceita algo como ppp0.
    if iface.is_empty() || iface.len() > 15 || !iface.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let stat = |name: &str| -> Option<u64> {
        std::fs::read_to_string(base.join(iface).join("statistics").join(name)).ok()?.trim().parse().ok()
    };
    Some(Traffic { rx_bytes: stat("rx_bytes")?, tx_bytes: stat("tx_bytes")? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_counters() {
        let dir = tempfile::tempdir().unwrap();
        let st = dir.path().join("ppp0/statistics");
        std::fs::create_dir_all(&st).unwrap();
        std::fs::write(st.join("rx_bytes"), "1234\n").unwrap();
        std::fs::write(st.join("tx_bytes"), "99\n").unwrap();
        assert_eq!(read_in(dir.path(), "ppp0"), Some(Traffic { rx_bytes: 1234, tx_bytes: 99 }));
        assert_eq!(read_in(dir.path(), "../etc"), None);
        assert_eq!(read_in(dir.path(), "ppp1"), None);
    }
}
