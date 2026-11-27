//! Teste de integração dos protocolos de desktop (M1-08).
//!
//! Sobe o compositor em modo `--protocol-test` (headless, sem GPU/display),
//! conecta um cliente sintético e valida que layer-shell, foreign-toplevel,
//! idle-notify e session-lock são anunciados e respondem a requests básicos.

use std::{
    env, fs,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use wayland_client::{
    protocol::{
        wl_compositor::WlCompositor,
        wl_output::WlOutput,
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_surface::WlSurface,
    },
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::{
    ext::{
        foreign_toplevel_list::v1::client::{
            ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1,
            ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
        },
        idle_notify::v1::client::{
            ext_idle_notification_v1::{self, ExtIdleNotificationV1},
            ext_idle_notifier_v1::ExtIdleNotifierV1,
        },
        session_lock::v1::client::{
            ext_session_lock_manager_v1::ExtSessionLockManagerV1,
            ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
            ext_session_lock_v1::{self, ExtSessionLockV1},
        },
    },
    xdg::shell::client::{
        xdg_surface::{self, XdgSurface},
        xdg_toplevel::XdgToplevel,
        xdg_wm_base::XdgWmBase,
    },
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1},
};

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
struct ClientState {
    globals: Vec<String>,
    seat: Option<WlSeat>,
    output: Option<WlOutput>,
    compositor: Option<WlCompositor>,
    layer_shell: Option<ZwlrLayerShellV1>,
    idle_notifier: Option<ExtIdleNotifierV1>,
    lock_manager: Option<ExtSessionLockManagerV1>,
    wm_base: Option<XdgWmBase>,
    layer_configured: bool,
    idle_idled: bool,
    lock_locked: bool,
    lock_configured: bool,
    toplevels: usize,
}

impl Dispatch<WlRegistry, ()> for ClientState {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        state.globals.push(interface.clone());
        let version = version.min(2);
        macro_rules! bind {
            ($ty:ty) => {
                registry.bind::<$ty, (), Self>(name, version, qh, ())
            };
        }
        match interface.as_str() {
            "zwlr_layer_shell_v1" => state.layer_shell = Some(bind!(ZwlrLayerShellV1)),
            "ext_foreign_toplevel_list_v1" => {
                let _: ExtForeignToplevelListV1 = bind!(ExtForeignToplevelListV1);
            }
            "ext_idle_notifier_v1" => state.idle_notifier = Some(bind!(ExtIdleNotifierV1)),
            "ext_session_lock_manager_v1" => {
                state.lock_manager = Some(bind!(ExtSessionLockManagerV1));
            }
            "xdg_wm_base" => state.wm_base = Some(bind!(XdgWmBase)),
            "wl_compositor" => state.compositor = Some(bind!(WlCompositor)),
            "wl_output" => state.output = Some(bind!(WlOutput)),
            "wl_seat" => state.seat = Some(bind!(WlSeat)),
            _ => {}
        }
    }
}

macro_rules! noop_dispatch {
    ($($ty:ty),+ $(,)?) => {
        $(impl Dispatch<$ty, ()> for ClientState {
            fn event(
                _state: &mut Self,
                _proxy: &$ty,
                _event: <$ty as wayland_client::Proxy>::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        })+
    };
}

noop_dispatch!(
    ZwlrLayerShellV1,
    ExtForeignToplevelHandleV1,
    ExtIdleNotifierV1,
    ExtSessionLockManagerV1,
    WlCompositor,
    WlOutput,
    WlSeat,
    WlSurface,
    XdgToplevel,
);

impl Dispatch<ZwlrLayerSurfaceV1, ()> for ClientState {
    fn event(
        state: &mut Self,
        surface: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure { serial, .. } = event {
            state.layer_configured = true;
            surface.ack_configure(serial);
        }
    }
}

impl Dispatch<ExtSessionLockV1, ()> for ClientState {
    fn event(
        state: &mut Self,
        _lock: &ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_v1::Event::Locked = event {
            state.lock_locked = true;
        }
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for ClientState {
    wayland_client::event_created_child!(ClientState, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);

    fn event(
        state: &mut Self,
        _list: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { .. } = event {
            state.toplevels += 1;
        }
    }
}

impl Dispatch<XdgWmBase, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _base: &XdgWmBase,
        _event: wayland_protocols::xdg::shell::client::xdg_wm_base::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgSurface, ()> for ClientState {
    fn event(
        _state: &mut Self,
        surface: &XdgSurface,
        event: xdg_surface::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial, .. } = event {
            surface.ack_configure(serial);
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, ()> for ClientState {
    fn event(
        state: &mut Self,
        surface: &ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_surface_v1::Event::Configure { serial, .. } = event {
            state.lock_configured = true;
            surface.ack_configure(serial);
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for ClientState {
    fn event(
        state: &mut Self,
        _notification: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let ext_idle_notification_v1::Event::Idled = event {
            state.idle_idled = true;
        }
    }
}

struct CompositorGuard(Child);

impl Drop for CompositorGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_compositor(runtime: &PathBuf) -> CompositorGuard {
    // `CARGO_BIN_EXE_*` não é exportado para os testes deste pacote (lib + bin
    // com o mesmo nome), então localizamos o binário ao lado de `deps/`.
    let mut binary = std::env::current_exe().expect("caminho do teste");
    binary.pop();
    binary.pop();
    binary.push("fw-compositor");
    let child = Command::new(binary)
        .arg("--protocol-test")
        .arg("--watchdog-seconds=30")
        .env("XDG_RUNTIME_DIR", runtime)
        .env("RUST_LOG", "warn")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("falha ao iniciar compositor");
    CompositorGuard(child)
}

fn connect(runtime: &PathBuf) -> (Connection, EventQueue<ClientState>, ClientState) {
    // `new_auto` do Smithay começa em wayland-1 (evita colidir com wayland-0).
    env::set_var("WAYLAND_DISPLAY", "wayland-1");
    env::set_var("XDG_RUNTIME_DIR", runtime);
    let deadline = Instant::now() + Duration::from_secs(5);
    let conn = loop {
        if let Ok(conn) = Connection::connect_to_env() {
            break conn;
        }
        assert!(Instant::now() < deadline, "compositor não abriu o socket");
        thread::sleep(Duration::from_millis(50));
    };
    let state = ClientState::default();
    let queue = conn.new_event_queue();
    (conn, queue, state)
}

fn pump(queue: &mut EventQueue<ClientState>, state: &mut ClientState, millis: u64) {
    let deadline = Instant::now() + Duration::from_millis(millis);
    while Instant::now() < deadline {
        let _ = queue.dispatch_pending(state);
        let _ = queue.roundtrip(state);
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn desktop_protocols_are_advertised_and_respond() {
    let runtime = PathBuf::from(format!(
        "/tmp/opencode/fw-protocol-test-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&runtime);
    fs::create_dir_all(&runtime).unwrap();
    let _compositor = spawn_compositor(&runtime);
    let (conn, mut queue, mut state) = connect(&runtime);

    let display = conn.display();
    let _registry = display.get_registry(&queue.handle(), ());
    queue.roundtrip(&mut state).unwrap();

    for interface in [
        "zwlr_layer_shell_v1",
        "ext_foreign_toplevel_list_v1",
        "ext_idle_notifier_v1",
        "ext_session_lock_manager_v1",
    ] {
        assert!(
            state.globals.iter().any(|name| name == interface),
            "global {interface} não anunciado; temos {:?}",
            state.globals
        );
    }
    println!("globals anunciados: {:?}", state.globals);

    // layer-shell: cria uma superfície e espera o configure do compositor.
    let compositor = state.compositor.clone().expect("wl_compositor");
    let layer_shell = state.layer_shell.clone().expect("zwlr_layer_shell_v1");
    let output = state.output.clone().expect("wl_output");
    let surface = compositor.create_surface(&queue.handle(), ());
    let layer = layer_shell.get_layer_surface(
        &surface,
        Some(&output),
        Layer::Top,
        "fw-test".into(),
        &queue.handle(),
        (),
    );
    layer.set_size(1280, 720);
    surface.commit();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !state.layer_configured && Instant::now() < deadline {
        pump(&mut queue, &mut state, 40);
    }
    assert!(state.layer_configured, "layer-shell não enviou configure");

    // idle-notify: notificação com timeout curto deve disparar `idled`.
    let notifier = state.idle_notifier.clone().expect("ext_idle_notifier_v1");
    let seat = state.seat.clone().expect("wl_seat");
    let _notification = notifier.get_idle_notification(200, &seat, &queue.handle(), ());
    let deadline = Instant::now() + Duration::from_secs(2);
    while !state.idle_idled && Instant::now() < deadline {
        pump(&mut queue, &mut state, 40);
    }
    assert!(state.idle_idled, "idle-notify não disparou idled");

    // foreign-toplevel: cria um xdg_toplevel e espera o evento `toplevel`.
    let wm_base = state.wm_base.clone().expect("xdg_wm_base");
    let toplevel_surface = compositor.create_surface(&queue.handle(), ());
    let xdg_surface = wm_base.get_xdg_surface(&toplevel_surface, &queue.handle(), ());
    let _toplevel = xdg_surface.get_toplevel(&queue.handle(), ());
    toplevel_surface.commit();
    let deadline = Instant::now() + Duration::from_secs(2);
    while state.toplevels == 0 && Instant::now() < deadline {
        pump(&mut queue, &mut state, 40);
    }
    assert!(
        state.toplevels > 0,
        "foreign-toplevel não anunciou a janela"
    );

    // session-lock: `lock` do cliente deve ser confirmado com `locked`.
    let manager = state
        .lock_manager
        .clone()
        .expect("ext_session_lock_manager_v1");
    let lock = manager.lock(&queue.handle(), ());
    let deadline = Instant::now() + Duration::from_secs(2);
    while !state.lock_locked && Instant::now() < deadline {
        pump(&mut queue, &mut state, 40);
    }
    assert!(state.lock_locked, "session-lock não confirmou locked");

    let lock_surface = compositor.create_surface(&queue.handle(), ());
    let _lock_surface_handle = lock.get_lock_surface(&lock_surface, &output, &queue.handle(), ());
    let deadline = Instant::now() + Duration::from_secs(2);
    while !state.lock_configured && Instant::now() < deadline {
        pump(&mut queue, &mut state, 40);
    }
    assert!(state.lock_configured, "session-lock não enviou configure");
    lock_surface.commit();
    pump(&mut queue, &mut state, 40);
    lock.unlock_and_destroy();
    pump(&mut queue, &mut state, 100);
}
