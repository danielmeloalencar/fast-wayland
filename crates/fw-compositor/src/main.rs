//! `fw-compositor` binário — Spike S1 (winit + xdg-shell, sem shell `WebKit`).
//! Uso: `cargo run -p fw-compositor -- [cliente1] [cliente2]`
//! Por padrão abre `gnome-terminal` e `gnome-calculator`. Tecla F2 move a primeira janela.

mod handlers;
mod input;
mod state;
mod winit;

use smithay::reexports::{
    calloop::{timer::TimeoutAction, timer::Timer, EventLoop},
    wayland_server::{Display, DisplayHandle},
};

pub use state::FwState;

use state::SHELL_REGIONS_ARG;

pub struct CalloopData {
    state: FwState,
    display_handle: DisplayHandle,
    display: Display<FwState>,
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Ok(filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }

    let mut event_loop: EventLoop<CalloopData> = EventLoop::try_new()?;
    let display: Display<FwState> = Display::new()?;
    let display_handle = display.handle();
    let state = FwState::new(&mut event_loop, &display_handle)?;

    let mut data = CalloopData {
        state,
        display_handle,
        display,
    };
    winit::init_winit(&mut event_loop, &mut data)?;

    let mut clients: Vec<String> = std::env::args().skip(1).collect();
    let mut selftest = false;
    let mut holes_test = false;
    let mut geometry_test = false;
    for flag in ["--selftest", "--holes-test", "--geometry-test"] {
        if let Some(index) = clients.iter().position(|arg| arg == flag) {
            clients.remove(index);
            match flag {
                "--selftest" => selftest = true,
                "--holes-test" => holes_test = true,
                _ => geometry_test = true,
            }
        }
    }

    if clients.is_empty() {
        spawn_client("gnome-terminal", None);
        spawn_client("gnome-calculator", None);
    } else {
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

    event_loop.run(None, &mut data, |_| {})?;
    Ok(())
}
