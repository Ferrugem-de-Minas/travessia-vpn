//! O espaço isolado de um perfil, visto de fora: quais programas do usuário estão nele.
//! Quem cria e desfaz o espaço é o helper; aqui só se lê /proc e /run/netns, sem root.

use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

fn user_id() -> Option<u32> {
    std::fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// Mesmo nome que o helper monta: trv-<uid>-<id>.
fn name(space_id: &str) -> Option<String> {
    Some(format!("trv-{}-{space_id}", user_id()?))
}

/// Processos do usuário que estão dentro do espaço (vazio se ele não existe).
pub fn pids(space_id: &str) -> BTreeSet<u32> {
    let Some(inode) = name(space_id).and_then(|n| std::fs::metadata(Path::new("/run/netns").join(n)).ok()).map(|m| m.ino()) else {
        return BTreeSet::new();
    };
    pids_with_net(inode)
}

fn pids_with_net(inode: u64) -> BTreeSet<u32> {
    let wanted = format!("net:[{inode}]");
    let Ok(dir) = std::fs::read_dir("/proc") else { return BTreeSet::new() };
    dir.flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| std::fs::read_link(format!("/proc/{pid}/ns/net")).is_ok_and(|l| l.to_string_lossy() == wanted))
        .collect()
}

/// Nomes dos programas abertos no espaço, sem os auxiliares.
pub fn programs(space_id: &str) -> Vec<String> {
    const HELPERS: &[&str] = &["dbus-daemon", "dbus-run-sessio", "dconf-service", "cat", "chrome_crashpad", "gvfsd", "gvfsd-fuse", "at-spi2-registr", "at-spi-bus-laun", "xdg-desktop-por", "xdg-document-po", "xdg-permission-"];
    let names: BTreeSet<String> = pids(space_id)
        .into_iter()
        .filter_map(|pid| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok())
        .map(|s| s.trim().to_string())
        // O kernel corta em 15 letras: "gnome-terminal-" é o servidor do mesmo terminal.
        .map(|s| if s.starts_with("gnome-terminal") { "gnome-terminal".into() } else { s })
        .filter(|s| !s.is_empty() && !HELPERS.contains(&s.as_str()))
        .collect();
    names.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_processes_by_network_namespace() {
        let mine = std::fs::metadata("/proc/self/ns/net").unwrap().ino();
        assert!(pids_with_net(mine).contains(&std::process::id()));
        assert!(pids_with_net(1).is_empty());
        assert!(pids("naoexiste").is_empty());
    }
}
