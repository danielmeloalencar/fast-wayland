//! Binário `fw` — CLI do fast-wayland.

use std::{
    env,
    ffi::OsString,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command, ExitCode},
};

use fw_cli::{doctor, session};

fn usage() {
    println!("fw 0.1.0 — CLI do fast-wayland\n");
    println!("Uso: fw <comando> [opções]\n");
    println!("  doctor                 mostra toolchain, versões de WebKit/Mesa/libinput e GPU");
    println!("  run [args...]          inicia o compositor em sessão real (DRM por padrão)");
    println!("  dev [args...]          inicia o compositor aninhado (winit) para desenvolvimento");
    println!("  install-session        instala .desktop e unidade systemd --user (XDG)");
    println!("    --system             instala em /usr (requer permissão)");
    println!("    --prefix=PATH        prefixo alternativo para --system");
    println!("    --uninstall          remove os arquivos em vez de instalá-los");
    println!("  --help, -h             mostra esta ajuda");
    println!("  --version              mostra a versão");
}

/// Caminho do compositor ao lado do binário `fw`, ou `FW_COMPOSITOR`.
fn compositor_binary() -> PathBuf {
    if let Some(path) = env::var_os("FW_COMPOSITOR") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    let mut path = env::current_exe().unwrap_or_else(|_| PathBuf::from("fw"));
    path.set_file_name("fw-compositor");
    path
}

fn launch(backend: &str, args: &[OsString]) -> ExitCode {
    let mut command = Command::new(compositor_binary());
    command.arg(format!("--{backend}"));
    command.args(args);
    if backend == "winit" {
        command.env("FW_BACKEND", "winit");
    }
    let error = command.exec();
    eprintln!("fw: não foi possível iniciar o compositor: {error}");
    ExitCode::FAILURE
}

fn install_session(options: &[String]) -> ExitCode {
    let mut uninstall = false;
    let mut prefix: Option<PathBuf> = None;
    for option in options {
        match option.as_str() {
            "--uninstall" => uninstall = true,
            "--system" => prefix = Some(PathBuf::from("/usr")),
            _ => {
                if let Some(value) = option.strip_prefix("--prefix=") {
                    prefix = Some(PathBuf::from(value));
                } else {
                    eprintln!("fw install-session: opção desconhecida: {option}");
                    return ExitCode::from(2);
                }
            }
        }
    }
    let paths = if let Some(prefix) = prefix {
        session::system_paths(&prefix)
    } else {
        let Some(paths) = session::user_paths() else {
            eprintln!("fw install-session: HOME/XDG_* não definidos");
            return ExitCode::FAILURE;
        };
        paths
    };
    let result = if uninstall {
        session::uninstall(&paths)
    } else {
        session::install(
            &paths,
            &env::current_exe().unwrap_or_else(|_| PathBuf::from("fw")),
        )
    };
    match result {
        Ok(()) => {
            if uninstall {
                println!("fw: sessão e unidade systemd removidas");
            } else {
                println!("fw: sessão instalada em {}", paths.desktop.display());
                println!("fw: unidade systemd em {}", paths.service.display());
                println!("fw: recarregue o systemd --user com `systemctl --user daemon-reload`");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("fw install-session: {err}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let mut args = env::args_os();
    let _program = args.next();
    let Some(command) = args.next() else {
        usage();
        return ExitCode::SUCCESS;
    };
    let command = command.to_string_lossy();
    match command.as_ref() {
        "doctor" => {
            println!("{}", doctor::render(&doctor::collect()));
            ExitCode::SUCCESS
        }
        "run" => launch("drm", &args.collect::<Vec<_>>()),
        "dev" => launch("winit", &args.collect::<Vec<_>>()),
        "install-session" => install_session(
            &args
                .map(|value| value.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
        ),
        "--version" => {
            println!("fw 0.1.0");
            ExitCode::SUCCESS
        }
        "--help" | "-h" => {
            usage();
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("fw: comando desconhecido: {other}");
            eprintln!("Use `fw --help` para ver os comandos disponíveis.");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn compositor_name_is_derived_from_fw() {
        let mut path = PathBuf::from("/usr/bin/fw");
        path.set_file_name("fw-compositor");
        assert_eq!(path, Path::new("/usr/bin/fw-compositor"));
    }
}
