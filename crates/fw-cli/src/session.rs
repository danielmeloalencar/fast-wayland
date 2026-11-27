//! Instalação da sessão Wayland e da unidade systemd --user (M1-09).

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// Arquivo `.desktop` registrado em `/usr/share/wayland-sessions`.
pub const SESSION_DESKTOP: &str = include_str!("../assets/fast-wayland.desktop");
const SERVICE_TEMPLATE: &str = include_str!("../assets/fast-wayland.service.in");

/// Destinos relativos ao diretório base (`$XDG_DATA_HOME`, prefixo do sistema…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPaths {
    pub desktop: PathBuf,
    pub service: PathBuf,
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn xdg_dir(variable: &str, fallback: &str) -> Option<PathBuf> {
    env::var_os(variable)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(fallback)))
}

/// Caminhos padrão por usuário (XDG), usados sem `sudo`.
pub fn user_paths() -> Option<InstallPaths> {
    let data = xdg_dir("XDG_DATA_HOME", ".local/share")?;
    let config = xdg_dir("XDG_CONFIG_HOME", ".config")?;
    Some(InstallPaths {
        desktop: data.join("wayland-sessions/fast-wayland.desktop"),
        service: config.join("systemd/user/fast-wayland.service"),
    })
}

/// Caminhos de sistema, relativos a um prefixo (por exemplo `/usr`).
pub fn system_paths(prefix: &Path) -> InstallPaths {
    InstallPaths {
        desktop: prefix.join("share/wayland-sessions/fast-wayland.desktop"),
        service: prefix.join("etc/systemd/user/fast-wayland.service"),
    }
}

/// Conteúdo da unidade systemd com o caminho real do binário `fw`.
pub fn service_content(binary: &Path) -> String {
    let binary = binary.to_string_lossy();
    SERVICE_TEMPLATE.replace("@FW_BIN@", binary.as_ref())
}

/// Escreve os dois arquivos, criando os diretórios se necessário.
pub fn install(paths: &InstallPaths, binary: &Path) -> io::Result<()> {
    if let Some(parent) = paths.desktop.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Some(parent) = paths.service.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&paths.desktop, SESSION_DESKTOP)?;
    fs::write(&paths.service, service_content(binary))
}

/// Remove os arquivos instalados (ignora arquivos ausentes).
pub fn uninstall(paths: &InstallPaths) -> io::Result<()> {
    for path in [&paths.desktop, &paths.service] {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

/// Validação mínima do `.desktop` exigida por GDM/SDDM/greetd.
pub fn desktop_is_valid(content: &str) -> bool {
    let mut type_ok = false;
    let mut name_ok = false;
    let mut exec_ok = false;
    for line in content.lines() {
        if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "Type" => type_ok = value.trim() == "Application",
                "Name" => name_ok = !value.trim().is_empty(),
                "Exec" => exec_ok = !value.trim().is_empty(),
                _ => {}
            }
        }
    }
    type_ok && name_ok && exec_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_desktop_is_valid() {
        assert!(desktop_is_valid(SESSION_DESKTOP));
        assert!(SESSION_DESKTOP.contains("Exec=fw run"));
    }

    #[test]
    fn service_template_receives_binary_path() {
        let content = service_content(Path::new("/usr/bin/fw"));
        assert!(content.contains("ExecStart=/usr/bin/fw run"));
        assert!(!content.contains("@FW_BIN@"));
        assert!(content.contains("WantedBy=graphical-session.target"));
    }

    #[test]
    fn system_paths_respect_prefix() {
        let paths = system_paths(Path::new("/usr"));
        assert_eq!(
            paths.desktop,
            Path::new("/usr/share/wayland-sessions/fast-wayland.desktop")
        );
        assert_eq!(
            paths.service,
            Path::new("/usr/etc/systemd/user/fast-wayland.service")
        );
    }

    #[test]
    fn invalid_desktop_is_rejected() {
        assert!(!desktop_is_valid("Name=sem tipo nem exec\n"));
        assert!(!desktop_is_valid(
            "[Desktop Entry]\nType=Application\nName=x\n"
        ));
    }

    #[test]
    fn install_and_uninstall_roundtrip() {
        let root = std::env::temp_dir().join(format!("fw-session-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = InstallPaths {
            desktop: root.join("share/wayland-sessions/fast-wayland.desktop"),
            service: root.join("etc/systemd/user/fast-wayland.service"),
        };
        install(&paths, Path::new("/usr/bin/fw")).expect("install");
        assert!(desktop_is_valid(
            &fs::read_to_string(&paths.desktop).expect("desktop")
        ));
        assert!(fs::read_to_string(&paths.service)
            .expect("service")
            .contains("/usr/bin/fw run"));
        uninstall(&paths).expect("uninstall");
        assert!(!paths.desktop.exists());
        assert!(!paths.service.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
