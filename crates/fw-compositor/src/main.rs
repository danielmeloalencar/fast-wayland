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

pub struct CalloopData {
    state: FwState,
    display_handle: DisplayHandle,
    display: Display<FwState>,
}

fn spawn_client(command: &str) {
    match std::process::Command::new(command).spawn() {
        Ok(_) => tracing::info!("cliente iniciado: {command}"),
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
    let selftest = match clients.iter().position(|arg| arg == "--selftest") {
        Some(index) => {
            clients.remove(index);
            true
        }
        None => false,
    };

    if clients.is_empty() {
        spawn_client("gnome-terminal");
        spawn_client("gnome-calculator");
    } else {
        for client in clients {
            spawn_client(&client);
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

    event_loop.run(None, &mut data, |_| {})?;
    Ok(())
}
