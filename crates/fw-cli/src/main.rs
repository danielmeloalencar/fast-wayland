//! Binário `fw` — CLI do fast-wayland (fase M0: apenas `doctor`).

use fw_cli::doctor;
use std::process::ExitCode;

fn usage() {
    println!("fw 0.1.0 — CLI do fast-wayland\n");
    println!("Uso: fw <comando>\n");
    println!("  doctor   mostra toolchain, versões de WebKit/Mesa/libinput e GPU");
    println!("  --help   mostra esta ajuda");
}

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("doctor") => {
            println!("{}", doctor::render(&doctor::collect()));
            ExitCode::SUCCESS
        }
        Some("--version") => {
            println!("fw 0.1.0");
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") | None => {
            usage();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("fw: comando desconhecido: {other}");
            eprintln!("Use `fw --help` para ver os comandos disponíveis.");
            ExitCode::from(2)
        }
    }
}
