//! `fw-compositor` binário — Spike S1 (winit + xdg-shell, sem shell `WebKit`).
//! Uso: `cargo run -p fw-compositor -- [cliente1] [cliente2]`
//! Por padrão abre `gnome-terminal` e `gnome-calculator`. Tecla F2 move a primeira janela.

mod apps;
mod commands;
mod config;
mod crash;
mod cursor;
mod damage;
mod drm;
mod grab;
mod handlers;
mod holes;
mod input;
mod ipc;
mod keybinds;
mod model;
mod outputs;
mod permissions;
mod persist;
mod shell_supervisor;
mod state;
mod watchdog;
mod wayland_source;
mod winit;

use std::{
    sync::{mpsc::Sender, Arc},
    time::Duration,
};

use fw_ipc::Message;
use serde_json::json;
use smithay::{
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{channel, timer::TimeoutAction, timer::Timer, EventLoop},
        wayland_server::{Display, DisplayHandle},
    },
};

pub use state::FwState;

use config::Backend;
use state::SHELL_REGIONS_ARG;
use watchdog::Watchdog;

pub struct CalloopData {
    state: FwState,
    display_handle: DisplayHandle,
    display: Display<FwState>,
    /// Frames para os shells conectados (thread IPC).
    ipc_out: Sender<Vec<u8>>,
    ipc_clients: usize,
}

fn send_ipc(out: &Sender<Vec<u8>>, message: &Message) {
    match ipc::frame(message) {
        Ok(frame) => {
            if out.send(frame).is_err() {
                tracing::warn!("IPC: thread de saída encerrada");
            }
        }
        Err(err) => tracing::warn!("IPC: falha ao codificar mensagem: {err}"),
    }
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
    println!("  --protocol-test   modo headless: despacha clientes em timer (sem GPU/display)");
    println!("  --crash-test      agenda um panic para validar o crash handler (código 72)");
    println!("  --damage-test     registra contadores de frames e candidato a scanout");
    println!("  --command-test    despacha os comandos M2-04 contra um cliente real");
    println!("  --shell-host=PATH lança e reinicia automaticamente o fw-shell-host (M3-02)");
    println!("  --keybind-test    injeta Super+3/7/9 e mostra eventos/workspace (M2-05)");
    println!("  --grab-test       sintetiza start_move/update/end e eventos grab (M5-02)");
    println!("  --csd-test        sintetiza arrasto do headerbar de janela CSD (M5-02)");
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

/// Modo headless para testes de protocolo: cria um output sintético e despacha
/// clientes num timer, sem abrir winit/DRM (útil em CI sem GPU/display).
fn init_headless(event_loop: &mut EventLoop<'static, CalloopData>, data: &mut CalloopData) {
    let mode = Mode {
        size: (1280, 720).into(),
        refresh: 60_000,
    };
    let output = Output::new(
        "headless-0".to_owned(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "fast-wayland".into(),
            model: "Headless".into(),
        },
    );
    let _global = output.create_global::<FwState>(&data.display_handle);
    output.change_current_state(Some(mode), None, None, Some((0, 0).into()));
    output.set_preferred(mode);
    data.state.space.map_output(&output, (0, 0));
    tracing::info!("modo protocol-test: output headless 1280x720 criado");

    let timer = Timer::from_duration(std::time::Duration::from_millis(16));
    if let Err(err) =
        event_loop
            .handle()
            .insert_source(timer, move |_, (): &mut (), data: &mut CalloopData| {
                let CalloopData {
                    state,
                    display_handle,
                    display,
                    ..
                } = data;
                if let Err(err) = display.dispatch_clients(state) {
                    tracing::error!("dispatch_clients falhou: {err}");
                }
                state.space.refresh();
                state.popups.cleanup();
                if let Err(err) = display_handle.flush_clients() {
                    tracing::error!("flush_clients falhou: {err}");
                }
                TimeoutAction::ToDuration(std::time::Duration::from_millis(16))
            })
    {
        tracing::error!("falha ao agendar dispatch headless: {err}");
    }
    std::env::set_var("WAYLAND_DISPLAY", &data.state.socket_name);
    tracing::info!("socket Wayland: {:?}", data.state.socket_name);
}

// Orquestração do spike (flags de teste, watchdog e spawn) mantida junta para
// facilitar a comparação com o procedimento de TTY documentado na M0-08.
#[allow(clippy::too_many_lines)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    crash::install();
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
    let mut shell_host = std::env::var("FW_SHELL_HOST").ok();
    if let Some(index) = clients
        .iter()
        .position(|arg| arg.starts_with("--shell-host="))
    {
        let arg = clients.remove(index);
        shell_host = Some(arg["--shell-host=".len()..].to_owned());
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
    let mut state = FwState::new(&mut event_loop, &display_handle)?;

    let (ipc_sender, ipc_channel) = channel::channel::<ipc::IpcIn>();
    let (ipc_socket, ipc_out) = ipc::spawn(ipc_sender)?;
    state.ipc_out = Some(ipc_out.clone());
    tracing::info!("IPC: socket do shell em {}", ipc_socket.display());
    std::env::set_var("FW_IPC_SOCKET", &ipc_socket);

    let mut data = CalloopData {
        state,
        display_handle,
        display,
        ipc_out,
        ipc_clients: 0,
    };

    // Mensagens do shell → estado do compositor.
    event_loop.handle().insert_source(
        ipc_channel,
        |event: channel::Event<ipc::IpcIn>, (), data: &mut CalloopData| match event {
            channel::Event::Msg(ipc::IpcIn::Connected(id)) => {
                data.ipc_clients += 1;
                tracing::info!("IPC: cliente {id} conectado");
                // O modelo pode ter mudado antes de o shell conectar.
                data.state.sync_model();
                let snapshot = data.state.model.snapshot();
                tracing::info!(
                    "IPC: snapshot com {} janela(s)",
                    snapshot["windows"]
                        .as_object()
                        .map_or(0, serde_json::Map::len)
                );
                send_ipc(&data.ipc_out, &Message::Snapshot { state: snapshot });
                // M2-06: cada output recebe o estado persistido/compartilhado atual.
                send_ipc(
                    &data.ipc_out,
                    &Message::Event {
                        name: "persisted".to_owned(),
                        data: serde_json::Value::Object(
                            data.state.persisted.clone().into_iter().collect(),
                        ),
                    },
                );
                send_ipc(
                    &data.ipc_out,
                    &Message::Event {
                        name: "shared".to_owned(),
                        data: serde_json::Value::Object(
                            data.state.shared.clone().into_iter().collect(),
                        ),
                    },
                );
                match serde_json::to_value(&data.state.app_index) {
                    Ok(apps) => send_ipc(
                        &data.ipc_out,
                        &Message::Event {
                            name: "apps".to_owned(),
                            data: apps,
                        },
                    ),
                    Err(err) => tracing::warn!("falha ao serializar índice de apps: {err}"),
                }
                tracing::info!(
                    "IPC: snapshot enviado ao shell ({} conectado(s))",
                    data.ipc_clients
                );
            }
            channel::Event::Msg(ipc::IpcIn::Disconnected(id)) => {
                data.ipc_clients = data.ipc_clients.saturating_sub(1);
                tracing::info!("IPC: cliente {id} desconectado");
            }
            channel::Event::Msg(ipc::IpcIn::Message(id, message)) => {
                data.state.last_ipc_activity = Some(std::time::Instant::now());
                match message {
                    Message::Hello { version, .. } => {
                        send_ipc(
                            &data.ipc_out,
                            &Message::HelloOk {
                                version: version.min(1),
                            },
                        );
                    }
                    Message::Command { id, name, args } => {
                        let (ok, result) = match data.state.dispatch_command(&name, &args) {
                            Ok(value) => (true, value),
                            Err(err) => {
                                tracing::info!("IPC: comando {name} recusado: {err}");
                                (false, json!({"error": err.to_string()}))
                            }
                        };
                        tracing::info!(
                            "IPC: comando {name} {}",
                            if ok { "aceito" } else { "recusado" }
                        );
                        send_ipc(&data.ipc_out, &Message::CommandResult { id, ok, result });
                    }
                    Message::Holes { output, regions } => {
                        data.state.set_holes(regions.clone());
                        // Eco para o shell aplicar a mesma input region (ADR-004).
                        send_ipc(&data.ipc_out, &Message::Holes { output, regions });
                    }
                    Message::Ack { serial } => {
                        if let Ok(serial) = u32::try_from(serial) {
                            data.state.ack_pending_serial(serial);
                        } else {
                            tracing::warn!("IPC: ack com serial fora do intervalo: {serial}");
                        }
                    }
                    other => {
                        tracing::debug!("IPC: cliente {id} enviou mensagem ignorada: {other:?}");
                    }
                }
            }
            channel::Event::Closed => tracing::warn!("IPC: canal de entrada encerrado"),
        },
    )?;

    // Patches/events gerados pelo estado (input, keybinds) vão para o shell.
    let flush = Timer::from_duration(Duration::from_millis(16));
    event_loop
        .handle()
        .insert_source(flush, |_, (), data: &mut CalloopData| {
            let patches = std::mem::take(&mut data.state.pending_patches);
            if !patches.is_empty() {
                tracing::info!("IPC: enviando {} patch(es) ao shell", patches.len());
                send_ipc(&data.ipc_out, &Message::Patch { patches });
            }
            for event in data.state.drain_events() {
                tracing::info!("IPC: evento {event:?}");
                send_ipc(&data.ipc_out, &event);
            }
            // Oportunidade de commit do shell: aplica somente se o ack chegou.
            data.state.apply_pending_geometry();
            TimeoutAction::ToDuration(Duration::from_millis(16))
        })?;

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
    let mut protocol_test = false;
    let mut crash_test = false;
    let mut damage_test = false;
    let mut command_test = false;
    let mut keybind_test = false;
    let mut grab_test = false;
    let mut csd_test = false;
    for flag in [
        "--selftest",
        "--holes-test",
        "--geometry-test",
        "--xdg-test",
        "--relative-test",
        "--selection-test",
        "--protocol-test",
        "--crash-test",
        "--damage-test",
        "--command-test",
        "--keybind-test",
        "--grab-test",
        "--csd-test",
    ] {
        if let Some(index) = clients.iter().position(|arg| arg == flag) {
            clients.remove(index);
            match flag {
                "--selftest" => selftest = true,
                "--holes-test" => holes_test = true,
                "--geometry-test" => geometry_test = true,
                "--xdg-test" => xdg_test = true,
                "--relative-test" => relative_test = true,
                "--selection-test" => selection_test = true,
                "--protocol-test" => protocol_test = true,
                "--crash-test" => crash_test = true,
                "--damage-test" => damage_test = true,
                "--keybind-test" => keybind_test = true,
                "--grab-test" => grab_test = true,
                "--csd-test" => csd_test = true,
                _ => command_test = true,
            }
        }
    }

    tracing::info!(
        "backend={} escala padrão={}",
        if use_drm { "drm/udev" } else { "winit" },
        scales.default
    );
    if protocol_test {
        init_headless(&mut event_loop, &mut data);
    } else if use_drm {
        drm::init_drm(&mut event_loop, &mut data, &scales)?;
    } else {
        winit::init_winit(&mut event_loop, &mut data, &scales)?;
    }

    if let Some(program) = shell_host {
        let mut supervisor =
            shell_supervisor::ShellSupervisor::new(program, Duration::from_secs(10));
        supervisor.launch();
        shell_supervisor::install(&event_loop.handle(), supervisor)?;
    }

    if !protocol_test && !use_drm && clients.is_empty() {
        spawn_client("gnome-terminal", None);
        spawn_client("gnome-calculator", None);
    } else if !protocol_test && !use_drm {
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

    if command_test {
        let timer = Timer::from_duration(std::time::Duration::from_secs(2));
        if let Err(err) = event_loop
            .handle()
            .insert_source(timer, |_, (): &mut (), data: &mut CalloopData| {
                let Some(id) = data.state.first_window_id() else {
                    tracing::warn!("command-test: nenhuma janela cliente");
                    return TimeoutAction::Drop;
                };
                let commands = vec![
                    ("focus", serde_json::json!({"id": id})),
                    ("maximize", serde_json::json!({"id": id, "enabled": true})),
                    ("maximize", serde_json::json!({"id": id, "enabled": false})),
                    ("fullscreen", serde_json::json!({"id": id, "enabled": true})),
                    ("fullscreen", serde_json::json!({"id": id, "enabled": false})),
                    ("minimize", serde_json::json!({"id": id, "enabled": true})),
                    ("minimize", serde_json::json!({"id": id, "enabled": false})),
                    ("move", serde_json::json!({"id": id, "dx": 8, "dy": 4})),
                    ("resize", serde_json::json!({"id": id, "width": 640, "height": 480})),
                    ("move_to_workspace", serde_json::json!({"id": id, "workspace": "1"})),
                    ("set_geometry", serde_json::json!({"id": id, "x": 10, "y": 10, "width": 640, "height": 480, "serial": 5})),
                    ("set_urgent", serde_json::json!({"id": id, "enabled": true})),
                    ("set_urgent", serde_json::json!({"id": id, "enabled": false})),
                    ("set_always_on_top", serde_json::json!({"id": id, "enabled": true})),
                    ("set_always_on_top", serde_json::json!({"id": id, "enabled": false})),
                    ("cycle_focus", serde_json::json!({"direction": "next"})),
                    ("cycle_focus", serde_json::json!({"direction": "prev"})),
                    ("explode", serde_json::json!({})),
                    ("resize", serde_json::json!({"id": id, "width": 0, "height": 0})),
                ];
                let mut accepted = 0;
                let mut rejected = 0;
                for (name, args) in commands {
                    match data.state.dispatch_command(name, &args) {
                        Ok(_) => accepted += 1,
                        Err(err) => {
                            rejected += 1;
                            tracing::info!("command-test: {name} recusado: {err}");
                        }
                    }
                }
                tracing::info!("command-test: {accepted} aceito(s), {rejected} recusado(s)");
                TimeoutAction::Drop
            })
        {
            tracing::error!("falha ao agendar command-test: {err}");
        }
    }

    if csd_test {
        let timer = Timer::from_duration(Duration::from_millis(2000));
        let mut step = 0usize;
        let mut start = (0.0, 0.0);
        if let Err(err) =
            event_loop
                .handle()
                .insert_source(timer, move |_, (), data: &mut CalloopData| {
                    match step {
                        0 => {
                            if let Some(window) = data.state.first_csd_window() {
                                let geometry = data
                                    .state
                                    .space
                                    .element_geometry(&window)
                                    .unwrap_or_default();
                                start = (
                                    f64::from(geometry.loc.x + 20),
                                    f64::from(geometry.loc.y + 12),
                                );
                                data.state.arm_csd_drag(&window, start.into());
                                tracing::info!("csd-test: arrasto armado em {:?}", start);
                            } else {
                                tracing::warn!("csd-test: nenhuma janela CSD encontrada");
                            }
                        }
                        1 => {
                            let moved = (start.0 + 24.0, start.1 + 8.0);
                            data.state.update_csd_drag(moved.into());
                            if data.state.grab.is_some() {
                                data.state.update_grab(moved.into());
                            }
                        }
                        2 => {
                            data.state.cancel_csd_drag();
                            data.state.end_grab();
                            tracing::info!("csd-test: ciclo concluído");
                        }
                        _ => {}
                    }
                    step += 1;
                    if step <= 2 {
                        TimeoutAction::ToDuration(Duration::from_millis(300))
                    } else {
                        TimeoutAction::Drop
                    }
                })
        {
            tracing::error!("falha ao agendar csd-test: {err}");
        }
    }

    if grab_test {
        let timer = Timer::from_duration(Duration::from_millis(2000));
        let mut step = 0usize;
        if let Err(err) =
            event_loop
                .handle()
                .insert_source(timer, move |_, (), data: &mut CalloopData| {
                    match step {
                        0 => {
                            data.state.focus_first_window();
                            if let Some(id) = data.state.first_window_id() {
                                match data
                                    .state
                                    .dispatch_command("start_move", &json!({"id": id}))
                                {
                                    Ok(_) => tracing::info!("grab-test: start_move aceito"),
                                    Err(err) => {
                                        tracing::warn!("grab-test: start_move recusado: {err}");
                                    }
                                }
                            }
                        }
                        1 => data.state.update_grab((120.0, 120.0).into()),
                        2 => data.state.update_grab((160.0, 140.0).into()),
                        3 => data.state.end_grab(),
                        4 => tracing::info!("grab-test: ciclo move/grab/end concluído"),
                        5..=12 => {
                            let edges = [
                                "top",
                                "bottom",
                                "left",
                                "right",
                                "top-left",
                                "top-right",
                                "bottom-left",
                                "bottom-right",
                            ];
                            let edge = edges[step - 5];
                            if let Some(id) = data.state.first_window_id() {
                                match data.state.dispatch_command(
                                    "start_resize",
                                    &json!({"id": id, "edge": edge}),
                                ) {
                                    Ok(_) => {
                                        data.state.end_grab();
                                        tracing::info!("grab-test: resize {edge} aceito");
                                    }
                                    Err(err) => {
                                        tracing::warn!("grab-test: resize {edge} recusado: {err}");
                                    }
                                }
                            }
                        }
                        13 => tracing::info!("grab-test: 4 bordas + 4 cantos validados"),
                        _ => {}
                    }
                    step += 1;
                    if step <= 13 {
                        TimeoutAction::ToDuration(Duration::from_millis(120))
                    } else {
                        TimeoutAction::Drop
                    }
                })
        {
            tracing::error!("falha ao agendar grab-test: {err}");
        }
    }

    if keybind_test {
        // Sem shell conectado: o atalho é interceptado e aplicado no compositor.
        let timer = Timer::from_duration(std::time::Duration::from_secs(2));
        let mut step = 0usize;
        if let Err(err) =
            event_loop
                .handle()
                .insert_source(timer, move |_, (), data: &mut CalloopData| {
                    let digits = [3u8, 7, 9];
                    if step < digits.len() {
                        let n = digits[step];
                        if step == 0 {
                            data.state.focus_first_window();
                        }
                        if data.state.simulate_keybind("Super+1..9", n) {
                            tracing::info!(
                                "keybind-test: Super+{n} interceptado com app focado e sem shell"
                            );
                        } else {
                            tracing::warn!("keybind-test: Super+{n} não registrado");
                        }
                        step += 1;
                        TimeoutAction::ToDuration(std::time::Duration::from_millis(700))
                    } else {
                        data.state.log_keybind_summary();
                        TimeoutAction::Drop
                    }
                })
        {
            tracing::error!("falha ao agendar keybind-test: {err}");
        }
    }

    if damage_test {
        let timer = Timer::from_duration(std::time::Duration::from_secs(3));
        if let Err(err) =
            event_loop
                .handle()
                .insert_source(timer, |_, (): &mut (), data: &mut CalloopData| {
                    data.state.log_damage_summary();
                    data.state.log_scanout_candidate();
                    TimeoutAction::Drop
                })
        {
            tracing::error!("falha ao agendar damage-test: {err}");
        }
    }

    if crash_test {
        let timer = Timer::from_duration(std::time::Duration::from_millis(500));
        if let Err(err) = event_loop
            .handle()
            .insert_source(timer, |_, (): &mut (), _| {
                panic!("crash-test: panic intencional (M1-09)")
            })
        {
            tracing::error!("falha ao agendar crash-test: {err}");
        }
    }

    // watchdog obrigatório antes de qualquer backend DRM/KMS (AGENTS.md).
    // Com `LoopSignal` o encerramento é gracioso e o código é preservado (M1-09).
    let watchdog = Arc::new(Watchdog::spawn_with_signal(
        watchdog_seconds,
        15,
        data.state.loop_signal.clone(),
    ));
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
    tracing::info!(
        "watchdog ativo (limite {watchdog_seconds}s, atalho Ctrl+Alt+Shift+Esc → código 0)"
    );

    let result = crash::run(|| event_loop.run(None, &mut data, |_| {}));
    data.state.log_damage_summary();
    data.state.log_model_summary();
    watchdog.stop();
    let code = watchdog.exit_code().max(crash::exit_code());
    if code != 0 {
        tracing::error!("encerrando com código {code}");
        std::process::exit(i32::from(code));
    }
    match result {
        Some(Ok(())) => Ok(()),
        Some(Err(err)) => Err(err.into()),
        None => Err("panic no event loop (ver log de crash)".into()),
    }
}
