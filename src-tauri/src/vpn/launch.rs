//! Monta o comando que abre um programa dentro do espaço isolado de uma VPN.
//!
//! O cuidado principal: muitos programas só passam o pedido para a janela que já está aberta, fora
//! da VPN. Os navegadores e editores ganham uma pasta de dados própria, e os terminais do GNOME, um
//! D-Bus próprio. Para os outros, quem chama confere depois se algo abriu mesmo no espaço.

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Target {
    Terminal,
    Browser {
        #[serde(default)]
        url: Option<String>,
    },
    /// Um programa instalado, pelo id do arquivo .desktop.
    App { id: String },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DesktopApp {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    exec: Vec<String>,
    #[serde(skip)]
    terminal: bool,
}

/// Pastas do sistema com programas, da que tem prioridade para a que não tem.
fn application_dirs() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let mut dirs = vec![std::env::var("XDG_DATA_HOME").map(PathBuf::from).unwrap_or(home.join(".local/share"))];
    dirs.extend(clean_paths("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into()).split(':').map(PathBuf::from));
    dirs.extend(["/usr/share", "/var/lib/flatpak/exports/share", "/var/lib/snapd/desktop"].map(PathBuf::from));
    dirs.push(home.join(".local/share/flatpak/exports/share"));
    dirs.into_iter().map(|d| d.join("applications")).collect()
}

/// Dentro do AppImage, PATH e XDG_DATA_DIRS apontam também para dentro dele: tira essas partes.
fn clean_paths(var: &str) -> Option<String> {
    let value = std::env::var(var).ok()?;
    let appdir = std::env::var("APPDIR").unwrap_or_default();
    let kept: Vec<&str> = value.split(':').filter(|p| !p.is_empty() && (appdir.is_empty() || !p.starts_with(&appdir))).collect();
    (!kept.is_empty()).then(|| kept.join(":"))
}

pub fn list_apps() -> Vec<DesktopApp> {
    let mut found: BTreeMap<String, Option<DesktopApp>> = BTreeMap::new();
    for dir in application_dirs() {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for path in entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "desktop")) {
            let id = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if let (false, Ok(text)) = (found.contains_key(&id), std::fs::read_to_string(&path)) {
                found.insert(id.clone(), parse_desktop(&id, &text, crate::i18n::portuguese()));
            }
        }
    }
    let mut apps: Vec<DesktopApp> = found.into_values().flatten().collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

fn parse_desktop(id: &str, text: &str, portuguese: bool) -> Option<DesktopApp> {
    let mut f: BTreeMap<&str, &str> = BTreeMap::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
        } else if let (true, Some((k, v))) = (inside, line.split_once('=')) {
            f.insert(k.trim(), v.trim());
        }
    }
    let is = |k: &str| f.get(k).is_some_and(|v| *v == "true");
    if is("NoDisplay") || is("Hidden") || f.get("Type").is_some_and(|t| *t != "Application") {
        return None;
    }
    let translated = if portuguese { f.get("Name[pt_BR]").or_else(|| f.get("Name[pt]")) } else { None };
    let exec = split_exec(f.get("Exec")?);
    if exec.is_empty() {
        return None;
    }
    Some(DesktopApp { id: id.into(), name: translated.or_else(|| f.get("Name"))?.to_string(), exec, terminal: is("Terminal") })
}

/// Separa a linha Exec em argumentos e tira os códigos como %U.
fn split_exec(exec: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            '\\' => cur.extend(chars.next()),
            '%' if !quoted => {
                if chars.next() == Some('%') {
                    cur.push('%');
                }
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    // O Flatpak marca com @@ onde entrariam os arquivos.
    out.retain(|a| a != "@@" && a != "@@u");
    out
}

fn in_path(name: &str) -> Option<PathBuf> {
    clean_paths("PATH")?.split(':').map(|d| Path::new(d).join(name)).find(|p| p.is_file())
}

fn base_name(cmd: &str) -> &str {
    cmd.rsplit('/').next().unwrap_or(cmd)
}

const CHROMIUM: &[&str] = &["google-chrome", "chromium", "brave", "microsoft-edge", "vivaldi", "opera"];
const EDITORS: &[&str] = &["code", "code-insiders", "codium", "cursor", "windsurf"];
const TERMINALS: &[&str] = &["gnome-terminal", "ptyxis", "kgx", "konsole", "xfce4-terminal", "tilix", "kitty", "alacritty", "foot", "wezterm", "xterm"];

fn is_chromium(name: &str) -> bool {
    CHROMIUM.iter().any(|b| name.starts_with(b))
}

/// Pasta de dados só deste programa nesta VPN. Os snaps só escrevem na pasta deles.
fn data_dir(cmd: &str, space_id: &str) -> PathBuf {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let name = base_name(cmd);
    if cmd.starts_with("/snap/") || in_path(name).is_some_and(|p| p.starts_with("/snap/")) {
        return home.join("snap").join(name).join("common/travessia").join(space_id);
    }
    let base = std::env::var("XDG_DATA_HOME").map(PathBuf::from).unwrap_or(home.join(".local/share"));
    base.join("app.travessia.vpn/isolated").join(space_id).join(name)
}

/// Faz o programa abrir uma instância nova em vez de avisar a que já está aberta fora da VPN.
fn separate_instance(mut argv: Vec<String>, space_id: &str) -> (Vec<String>, Option<PathBuf>) {
    let own_bus = |rest: Vec<String>| [vec!["dbus-run-session".to_string(), "--".into()], rest].concat();
    let name = base_name(&argv[0]).to_string();
    let dir = data_dir(&argv[0], space_id);
    match name.as_str() {
        n if is_chromium(n) => {
            argv.splice(1..1, [format!("--user-data-dir={}", dir.display()), "--no-first-run".into(), "--no-default-browser-check".into()]);
            (argv, Some(dir))
        }
        n if EDITORS.contains(&n) => {
            argv.splice(1..1, [format!("--user-data-dir={}", dir.display())]);
            (argv, Some(dir))
        }
        n if n.starts_with("firefox") || n.starts_with("librewolf") => {
            argv.splice(1..1, ["--no-remote".into(), "--profile".into(), dir.display().to_string()]);
            (argv, Some(dir))
        }
        // Sem o --wait ele sairia logo e levaria junto o D-Bus do qual a janela depende.
        "gnome-terminal" => {
            argv.insert(1, "--wait".into());
            (own_bus(argv), None)
        }
        "ptyxis" | "kgx" | "tilix" => (own_bus(argv), None),
        "xfce4-terminal" => {
            argv.insert(1, "--disable-server".into());
            (argv, None)
        }
        _ => (argv, None),
    }
}

fn default_browser(apps: &[DesktopApp]) -> Option<DesktopApp> {
    let out = std::process::Command::new("xdg-settings").args(["get", "default-web-browser"]).output().ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let known = |a: &&DesktopApp| {
        let n = base_name(&a.exec[0]);
        is_chromium(n) || n.starts_with("firefox")
    };
    // O padrão pode ser um Flatpak, que não aceita uma pasta separada: prefere um que aceite.
    let default = apps.iter().find(|a| a.id == id);
    default.filter(known).or_else(|| apps.iter().find(known)).or(default).cloned()
}

fn terminal() -> Result<String, String> {
    TERMINALS
        .iter()
        .find(|t| in_path(t).is_some())
        .map(|t| t.to_string())
        .ok_or_else(|| crate::i18n::tr("Nenhum terminal conhecido está instalado.", "No known terminal is installed.").into())
}

/// Só http(s): um argumento como `--flag` ou `file:` mudaria o que o navegador faz.
fn valid_url(url: &str) -> Result<String, String> {
    let full = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    url::Url::parse(&full)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
        .map(|u| u.to_string())
        .ok_or_else(|| crate::i18n::tr("Endereço inválido. Use algo como https://intranet.empresa.com", "Invalid address. Use something like https://intranet.company.com").into())
}

/// Comando completo para o alvo, já com o que o faz abrir separado.
pub fn command(target: &Target, space_id: &str) -> Result<Vec<String>, String> {
    let argv = match target {
        Target::Terminal => vec![terminal()?],
        Target::Browser { url } => {
            let browser = default_browser(&list_apps()).ok_or(crate::i18n::tr("Nenhum navegador encontrado.", "No browser found."))?;
            let mut argv = browser.exec;
            if let Some(u) = url.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
                argv.push(valid_url(u)?);
            }
            argv
        }
        Target::App { id } => {
            let app = list_apps().into_iter().find(|a| &a.id == id).ok_or(crate::i18n::tr("Programa não encontrado.", "App not found."))?;
            if app.terminal {
                let t = terminal()?;
                let sep = if matches!(t.as_str(), "gnome-terminal" | "ptyxis" | "kgx") { "--" } else { "-e" };
                [vec![t, sep.into()], app.exec].concat()
            } else {
                app.exec
            }
        }
    };
    let (argv, dir) = separate_instance(argv, space_id);
    if let Some(dir) = dir {
        std::fs::create_dir_all(&dir).map_err(|e| crate::trf!("não consegui criar {}: {e}", "couldn't create {}: {e}", dir.display()))?;
    }
    Ok(argv)
}

/// Variáveis que um programa gráfico precisa. Uma lista fechada: outras podem ter segredos, e elas
/// passam por um instante na linha de comando.
fn environment(vpn_name: &str) -> Vec<String> {
    const KEEP: &[&str] = &[
        "HOME", "USER", "LOGNAME", "SHELL", "LANG", "LANGUAGE", "TZ", "DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS",
        "DESKTOP_SESSION", "GNOME_DESKTOP_SESSION_ID", "GTK_THEME", "GTK_IM_MODULE", "QT_IM_MODULE", "XMODIFIERS", "QT_QPA_PLATFORMTHEME",
        "SSH_AUTH_SOCK", "XCURSOR_THEME", "XCURSOR_SIZE",
    ];
    let mut out: Vec<String> = std::env::vars()
        .filter(|(k, _)| KEEP.contains(&k.as_str()) || k.starts_with("LC_") || (k.starts_with("XDG_") && k != "XDG_DATA_DIRS"))
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    for var in ["PATH", "XDG_DATA_DIRS"] {
        out.extend(clean_paths(var).map(|v| format!("{var}={v}")));
    }
    out.push(format!("TRAVESSIA_VPN={vpn_name}"));
    out
}

/// A linha `run` do protocolo do helper.
pub fn control_line(argv: &[String], vpn_name: &str, extra_env: &[String]) -> String {
    let word = |tag: &str, v: &String| format!(" {tag}:{}", STANDARD.encode(v));
    let mut line = String::from("run");
    line.extend(argv.iter().map(|a| word("a", a)));
    line.extend(environment(vpn_name).iter().chain(extra_env).map(|e| word("e", e)));
    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_desktop_files() {
        let text = "[Desktop Entry]\nType=Application\nName=Files\nName[pt_BR]=Arquivos\nExec=\"/opt/My App/run\" --new %U\n[Desktop Action x]\nExec=other\n";
        let a = parse_desktop("f.desktop", text, true).unwrap();
        assert_eq!(a.name, "Arquivos");
        assert_eq!(a.exec, ["/opt/My App/run", "--new"]);
        assert_eq!(parse_desktop("f.desktop", text, false).unwrap().name, "Files");
        assert!(parse_desktop("f.desktop", "[Desktop Entry]\nName=x\nExec=x\nNoDisplay=true", true).is_none());
    }

    #[test]
    fn opens_a_separate_instance() {
        let (a, d) = separate_instance(vec!["/usr/bin/google-chrome-stable".into(), "https://x/".into()], "abc");
        assert!(a[1].starts_with("--user-data-dir=") && a[1].contains("abc"));
        assert_eq!(a.last().unwrap(), "https://x/");
        assert!(d.is_some());
        let (a, _) = separate_instance(vec!["gnome-terminal".into()], "abc");
        assert_eq!(a, ["dbus-run-session", "--", "gnome-terminal", "--wait"]);
    }

    #[test]
    fn browser_only_takes_web_addresses() {
        assert_eq!(valid_url("intranet.corp/x").unwrap(), "https://intranet.corp/x");
        assert!(valid_url("file:///etc/passwd").is_err());
        assert!(valid_url("javascript://x").is_err());
        assert!(!valid_url("--load-extension=x").is_ok_and(|u| u.starts_with('-')));
    }

    /// Para o laboratório: imprime a linha `run` do alvo em TRAVESSIA_TARGET (JSON).
    #[test]
    #[ignore]
    fn print_control_line() {
        let target: Target = serde_json::from_str(&std::env::var("TRAVESSIA_TARGET").unwrap()).unwrap();
        println!("\n{}", control_line(&command(&target, "aaa").unwrap(), "Lab", &[]));
    }

    #[test]
    fn control_line_is_one_line() {
        let l = control_line(&["bash".into(), "a\nb".into()], "Minha VPN", &[]);
        assert_eq!(l.matches('\n').count(), 1);
        assert!(l.starts_with(&format!("run a:{} a:{}", STANDARD.encode("bash"), STANDARD.encode("a\nb"))));
    }
}
