//! `fw-compositor` binário — Spike S1 (winit + xdg-shell, sem shell `WebKit`).
//! Uso: `cargo run -p fw-compositor -- [cliente1] [cliente2]`
//! Por padrão abre `gnome-terminal` e `gnome-calculator`. Tecla F2 move a primeira janela.

mod config;
mod cursor;
mod drm;
mod handlers;
mod input;
mod outputs;
mod state;
mod watchdog;
mod winit;

use std::sync::Arc;

use smithay::reexports::{
    calloop::{timer::TimeoutAction, timer::Timer, EventLoop},
    wayland_server::{Display, DisplayHandle},
};

pub use state::FwState;

use config::Backend;
use state::SHELL_REGIONS_ARG;
use watchdog::Watchdog;

pub struct CalloopData {
    state: FwState,
    display_handle: DisplayHandle,
    display: Display<FwState>,
}

fn usage() {
    println!(
        "fw-compositor {} — compositor fast-wayland",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("Uso: fw-compositor [opções] [cliente1 ...]");
    println!();
    println!("Opções:");
    println!("  --help, -h        mostra esta ajuda");
    println!("  --version         mostra a versão");
    println!("  --drm             usa o backend DRM/KMS (TTY; exige seatd/watchdog)");
    println!("  --winit           usa o backend winit (padrão, sessão aninhada)");
    println!("  --watchdog-seconds=N  limite do watchdog (padrão: FW_WATCHDOG_SECONDS ou 300)");
    println!(
        "  --output-scale=V escala: 1.5 ou DP-1=1.25,HDMI-A-1=2 (padrão: FW_OUTPUT_SCALE ou 1)"
    );
    println!("  --output-test    simula hotplug/escala sem GPU, registra e sai");
    println!("  --selftest       move/foca a primeira janela após 2 s");
    println!("  --holes-test      executa hit-test programático após 2 s");
    println!("  --geometry-test   10 ciclos setGeometry/ack com medição de latência");
    println!("  --xdg-test        max/min/fullscreen + resize xdg com ack (cliente real)");
    println!("  --relative-test   envia movimento relativo sintético ao ponteiro");
    println!("  --selection-test  publica clipboard/primary do compositor para leitura");
    println!();
    println!("Ambiente: FW_BACKEND=winit|drm, FW_WATCHDOG_SECONDS, FW_OUTPUT_SCALE");
    println!("          FW_XKB_LAYOUT=br(abnt2), FW_XKB_OPTIONS, FW_KEYBOARD_REPEAT_DELAY/RATE");
    println!("          FW_CURSOR_THEME=Adwaita, FW_CURSOR_SIZE=24");
}

fn spawn_client(command: &str, extra: Option<&str>) {
    let mut process = std::process::Command::new(command);
    if let Some(extra) = extra {
        process.arg(extra);
    }
    match process.spawn() {
        Ok(_) => tracing::info!("cliente iniciado: {command} {extra:?}"),
        Err(err) => tracing::warn!("falha ao iniciar {command}: {err}"),
    }
}

// Orquestração do spike (flags de teste, watchdog e spawn) mantida junta para
// facilitar a comparação com o procedimento de TTY documentado na M0-08.
#[allow(clippy::too_many_lines)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Ok(filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }

    // Ajuda/versão antes de abrir socket, backend ou watchdog.
    let config = config::from_env();
    let mut clients: Vec<String> = std::env::args().skip(1).collect();
    if clients.iter().any(|arg| arg == "--help" || arg == "-h") {
        usage();
        return Ok(());
    }
    if clients.iter().any(|arg| arg == "--version") {
        println!("fw-compositor {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let mut output_scale = config.output_scale.clone();
    if let Some(index) = clients
        .iter()
        .position(|arg| arg.starts_with("--output-scale="))
    {
        let arg = clients.remove(index);
        arg["--output-scale=".len()..].clone_into(&mut output_scale);
    }
    // Teste sintético: não abre socket, backend nem watchdog.
    if let Some(index) = clients.iter().position(|arg| arg == "--output-test") {
        clients.remove(index);
        outputs::log_self_test();
        return Ok(());
    }
    let scales = match outputs::ScaleConfig::parse(&output_scale) {
        Ok(scales) => scales,
        Err(err) => {
            tracing::warn!("{err}; usando escala 1");
            outputs::ScaleConfig::default()
        }
    };

    let mut event_loop: EventLoop<CalloopData> = EventLoop::try_new()?;
    let display: Display<FwState> = Display::new()?;
    let display_handle = display.handle();
    let state = FwState::new(&mut event_loop, &display_handle)?;

    let mut data = CalloopData {
        state,
        display_handle,
        display,
    };

    let mut watchdog_seconds = config.watchdog_seconds;
    if let Some(index) = clients
        .iter()
        .position(|arg| arg.starts_with("--watchdog-seconds="))
    {
        let arg = clients.remove(index);
        watchdog_seconds = arg["--watchdog-seconds=".len()..]
            .parse()
            .unwrap_or(config.watchdog_seconds);
    }

    let mut use_drm = config.backend == Backend::Drm;
    if let Some(index) = clients.iter().position(|arg| arg == "--drm") {
        clients.remove(index);
        use_drm = true;
    }
    if let Some(index) = clients.iter().position(|arg| arg == "--winit") {
        clients.remove(index);
        use_drm = false;
    }

    let mut selftest = false;
    let mut holes_test = false;
    let mut geometry_test = false;
    let mut xdg_test = false;
    let mut relative_test = false;
    let mut selection_test = false;
    for flag in [
        "--selftest",
        "--holes-test",
        "--geometry-test",
        "--xdg-test",
        "--relative-test",
        "--selection-test",
    ] {
        if let Some(index) = clients.iter().position(|arg| arg == flag) {
            clients.remove(index);
            match flag {
                "--selftest" => selftest = true,
                "--holes-test" => holes_test = true,
                "--geometry-test" => geometry_test = true,
                "--xdg-test" => xdg_test = true,
                "--relative-test" => relative_test = true,
                _ => selection_test = true,
            }
        }
    }

    tracing::info!(
        "backend={} escala padrão={}",
        if use_drm { "drm/udev" } else { "winit" },
        scales.default
    );
    if use_drm {
        drm::init_drm(&mut event_loop, &mut data, &scales)?;
    } else {
        winit::init_winit(&mut event_loop, &mut data, &scales)?;
    }

    if !use_drm && clients.is_empty() {
        spawn_client("gnome-terminal", None);
        spawn_client("gnome-calculator", None);
    } else if !use_drm {
        for client in clients {
            let extra = if client.ends_with("fw-shell-host") {
                Some(SHELL_REGIONS_ARG)
            } else {
                None
            };
            spawn_client(&client, extra);
        }
    }

    if selftest {
        let timer = Timer::from_duration(std::time::Duration::from_secs(2));
        if let Err(err) = event_loop
            .handle()
            .insert_source(timer, |_, (): &mut (), data| {
                data.state.focus_first_window();
                data.state.move_first_window(40, 30);
                data.state.send_test_activation();
                TimeoutAction::Drop
            })
        {
            tracing::error!("falha ao agendar auto-teste: {err}");
        }
    }

    if holes_test {
        let timer = Timer::from_duration(std::time::Duration::from_secs(2));
        if let Err(err) = event_loop
            .handle()
            .insert_source(timer, |_, (): &mut (), data| {
                data.state.log_hit_test();
                TimeoutAction::Drop
            })
        {
            tracing::error!("falha ao agendar teste de hit-test: {err}");
        }
    }

    if geometry_test {
        let timer = Timer::from_duration(std::time::Duration::from_millis(50));
        let mut step = 0u32;
        if let Err(err) = event_loop
            .handle()
            .insert_source(timer, move |_, (): &mut (), data| {
                if step < 20 {
                    if step % 2 == 0 {
                        data.state.request_geometry(8, 4);
                    } else {
                        data.state.ack_pending();
                    }
                    step += 1;
                    TimeoutAction::ToDuration(std::time::Duration::from_millis(50))
                } else {
                    data.state.log_tx_summary();
                    TimeoutAction::Drop
                }
            })
        {
            tracing::error!("falha ao agendar teste de geometria: {err}");
        }
    }

    if xdg_test {
        // Exercita os estados e o ciclo configure→ack com um cliente real.
        let timer = Timer::from_duration(std::time::Duration::from_millis(2000));
        let mut step = 0u32;
        if let Err(err) = event_loop
            .handle()
            .insert_source(timer, move |_, (): &mut (), data| {
                match step {
                    0 => data.state.maximize_first_window(),
                    1 => data.state.unmaximize_first_window(),
                    2 => data.state.fullscreen_first_window(),
                    3 => data.state.unfullscreen_first_window(),
                    4 => data.state.minimize_first_window(),
                    5 => data.state.restore_minimized_windows(),
                    6 => {
                        data.state.request_resize_first_window(640, 480);
                    }
                    7 => data.state.log_xdg_summary(),
                    _ => {}
                }
                step += 1;
                if step <= 7 {
                    TimeoutAction::ToDuration(std::time::Duration::from_millis(700))
                } else {
                    TimeoutAction::Drop
                }
            })
        {
            tracing::error!("falha ao agendar teste xdg: {err}");
        }
    }

    if relative_test {
        let timer = Timer::from_duration(std::time::Duration::from_millis(2000));
        let mut step = 0u32;
        if let Err(err) = event_loop
            .handle()
            .insert_source(timer, move |_, (): &mut (), data| {
                data.state.send_test_relative_motion(12.0, -4.0);
                step += 1;
                if step < 3 {
                    TimeoutAction::ToDuration(std::time::Duration::from_millis(500))
                } else {
                    TimeoutAction::Drop
                }
            })
        {
            tracing::error!("falha ao agendar teste relativo: {err}");
        }
    }

    if selection_test {
        data.state.publish_test_selections();
    }

    // watchdog obrigatório antes de qualquer backend DRM/KMS (AGENTS.md).
    let watchdog = Arc::new(Watchdog::spawn(watchdog_seconds, 15));
    let beat = Arc::clone(&watchdog);
    let beat_timer = Timer::from_duration(std::time::Duration::from_secs(1));
    if let Err(err) = event_loop
        .handle()
        .insert_source(beat_timer, move |_, (): &mut (), _| {
            beat.beat();
            TimeoutAction::ToDuration(std::time::Duration::from_secs(1))
        })
    {
        tracing::error!("falha ao iniciar heartbeat do watchdog: {err}");
    }
    tracing::info!("watchdog ativo (limite {watchdog_seconds}s)");

    event_loop.run(None, &mut data, |_| {})?;
    watchdog.stop();
    Ok(())
}
