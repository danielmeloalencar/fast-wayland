//! Estado do compositor do Spike S1.
//! Adaptado de `smallvil` v0.7.0 (MIT) — ver `THIRD_PARTY_NOTICES.md`.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsString,
    sync::Arc,
    time::Instant,
};

use smithay::{
    backend::renderer::gles::GlesRenderer,
    desktop::{PopupManager, Space, Window, WindowSurfaceType},
    input::{
        keyboard::XkbConfig,
        pointer::{CursorImageStatus, RelativeMotionEvent},
        Seat, SeatState,
    },
    output::Output,
    reexports::wayland_protocols::xdg::{
        decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode,
        shell::server::xdg_toplevel::State as ToplevelState,
    },
    reexports::{
        calloop::{EventLoop, LoopSignal},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
            DisplayHandle, Resource,
        },
    },
    utils::{Logical, Point, Rectangle, Serial, Size, SERIAL_COUNTER},
    wayland::{
        compositor::{with_states, CompositorClientState, CompositorState, SurfaceAttributes},
        cursor_shape::CursorShapeManagerState,
        dmabuf::DmabufState,
        foreign_toplevel_list::{ForeignToplevelHandle, ForeignToplevelListState},
        fractional_scale::FractionalScaleManagerState,
        idle_inhibit::IdleInhibitManagerState,
        output::OutputManagerState,
        pointer_constraints::PointerConstraintsState,
        presentation::PresentationState,
        relative_pointer::RelativePointerManagerState,
        selection::{data_device::DataDeviceState, primary_selection::PrimarySelectionState},
        session_lock::{LockSurface, SessionLockManagerState},
        shell::{
            wlr_layer::WlrLayerShellState,
            xdg::{decoration::XdgDecorationState, XdgShellState, XdgToplevelSurfaceData},
        },
        shm::ShmState,
        single_pixel_buffer::SinglePixelBufferState,
        socket::ListeningSocketSource,
        viewporter::ViewporterState,
        xdg_activation::{XdgActivationHandler, XdgActivationState},
    },
};

use crate::{
    config, cursor, handlers,
    keybinds::{self, KeyBindings},
    model::{DesktopState, Geometry, OutputState, WindowState, WorkspaceState},
    CalloopData,
};

// Flags de estado independentes (lock, dano, ack, captura etc.), não uma máquina
// de estados mutuamente exclusiva; o allow é deliberado.
#[allow(clippy::struct_excessive_bools)]
pub struct FwState {
    /// Configuração efetiva (keymap, repeat, cursor, escalas).
    pub config: config::Config,
    /// Estado do protocolo `wp_cursor_shape_v1` e imagem atual do cursor.
    pub cursor_shape_state: CursorShapeManagerState,
    pub cursor_image: CursorImageStatus,
    pub cursor_theme: cursor::CursorTheme,
    pub start_time: std::time::Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,
    pub space: Space<Window>,
    pub loop_signal: LoopSignal,
    pub compositor_state: CompositorState,
    pub dmabuf_state: DmabufState,
    pub viewporter_state: ViewporterState,
    pub presentation_state: PresentationState,
    pub fractional_scale_state: FractionalScaleManagerState,
    pub single_pixel_buffer_state: SinglePixelBufferState,
    pub layer_shell_state: WlrLayerShellState,
    pub foreign_toplevel_list: ForeignToplevelListState,
    pub idle_notifier: handlers::desktop_protocols::IdleNotifierState,
    pub idle_inhibit_state: IdleInhibitManagerState,
    pub idle_inhibited_surfaces: HashSet<WlSurface>,
    pub session_lock_state: SessionLockManagerState,
    pub lock_surfaces: Vec<(LockSurface, Output)>,
    pub is_locked: bool,
    pub toplevel_handles: HashMap<WlSurface, ForeignToplevelHandle>,
    pub xdg_shell_state: XdgShellState,
    pub decoration_state: XdgDecorationState,
    pub activation_state: XdgActivationState,
    pub pointer_constraints_state: PointerConstraintsState,
    pub relative_pointer_state: RelativePointerManagerState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Self>,
    pub data_device_state: DataDeviceState,
    pub primary_selection_state: PrimarySelectionState,
    pub popups: PopupManager,
    pub seat: Seat<Self>,
    /// Janela do shell host (plano acima dos clientes) quando detectada.
    pub shell_window: Option<Window>,
    /// Contador para dispor clientes em cascata (spike de oclusão).
    pub client_count: usize,
    /// Transações de geometria em voo (ADR-003): aplicadas após ack e commit do shell.
    pub tx: crate::tx::TxQueue<Window>,
    /// Proxy da moldura durante um `move` (M5-07): cliente e decoração andam juntos.
    pub drag_proxy: Option<crate::drag_proxy::DragProxy>,
    /// Configure xdg pendente de ack do cliente (resize programático).
    pub pending_xdg_resize: Option<(WlSurface, Serial)>,
    /// Superfície cujo ack acabou de chegar; usada para medir a nova geometria no commit.
    pub resize_acked_surface: Option<WlSurface>,
    pub xdg_resize_acks: u32,
    /// Janelas minimizadas com sua última posição (restauração em M5-03).
    pub minimized_windows: Vec<(Window, Point<i32, Logical>)>,
    /// Último serial de input, usado para validar tokens de xdg-activation.
    pub last_input_serial: Option<Serial>,
    /// Conteúdo oferecido pelo compositor em um server-side drag.
    pub dnd_payload: String,
    pub tx_applied: u32,
    pub tx_latencies_us: Vec<u128>,
    /// Teclas atualmente pressionadas (para o atalho de emergência).
    pub pressed_keys: HashSet<u32>,
    /// A cena mudou desde o último frame (M1-10): sem dano, o loop não redesenha.
    pub needs_redraw: bool,
    /// Frames realmente desenhados/apresentados (evidência de ociosidade).
    pub frames_rendered: u64,
    /// Frames ignorados por ausência de dano.
    pub frames_skipped: u64,
    /// Estado observável do desktop (M2-03) e patches pendentes de IPC.
    pub model: DesktopState,
    pub pending_patches: Vec<fw_ipc::SlicePatch>,
    /// Atalhos globais registrados no compositor (M2-05).
    pub keybindings: KeyBindings,
    /// Workspace ativo; `Super+n` muda este valor no Rust (M2-05).
    pub active_workspace: String,
    /// Eventos para o shell (`fw_ipc::Message::Event`), enviados pela ponte IPC (M3-01).
    pub pending_events: Vec<fw_ipc::Message>,
    /// Regiões visíveis do shell por output (ADR-004), recebidas via IPC.
    pub shell_regions: Vec<fw_ipc::Region>,
    /// Última mensagem IPC do shell (heartbeat para o supervisor M3-02).
    pub last_ipc_activity: Option<Instant>,
    /// Estado persistido/compartilhado, carregado do disco (M2-06).
    pub persisted: BTreeMap<String, serde_json::Value>,
    pub shared: BTreeMap<String, serde_json::Value>,
    /// Arrasto interativo em curso (M5-02).
    pub grab: Option<ActiveGrab>,
    /// Geometria salva antes de maximize/fullscreen (M5-03).
    pub saved_geometry: HashMap<String, SavedGeometry>,
    /// Janelas marcadas como urgentes (slice `urgency` do modelo).
    pub urgent_windows: HashSet<String>,
    /// Janelas que devem ficar acima das demais (M5-04).
    pub always_on_top: HashSet<String>,
    /// Allowlist do manifesto `fw.config.ts` (M2-07).
    pub permissions: crate::permissions::PermissionSet,
    /// Overlay do shell capturou o teclado (M3-07).
    pub keyboard_capture: bool,
    /// Janela focada antes da captura, restaurada ao liberar.
    pub focus_before_capture: Option<Window>,
    /// Índice de aplicativos `.desktop` (M6-01).
    pub app_index: Vec<crate::apps::AppEntry>,
}

/// Geometria pré-estado, usada para restaurar a janela (M5-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedGeometry {
    pub location: Point<i32, Logical>,
    pub size: Size<i32, Logical>,
}

/// Estado de um grab iniciado por `startMove`/`startResize`.
#[derive(Clone)]
pub struct ActiveGrab {
    pub window: Window,
    pub edge: Option<crate::grab::Edge>,
    pub pointer: Point<f64, Logical>,
    pub geometry: crate::grab::Rect,
}

/// `app_id` usado pelo `fw-shell-host` para ser reconhecido como cliente privilegiado.
pub const SHELL_APP_ID: &str = "dev.fastwayland.shell";

/// Retângulos opacos/visíveis do shell (o complemento são os buracos).
/// Formato: `--regions=x,y,w,h;...` — mesmo contrato do `fw-shell-host`.
pub const SHELL_REGIONS_ARG: &str = "--regions=24,24,420,90;800,600,160,48";

impl FwState {
    #[allow(clippy::too_many_lines)]
    pub fn new(
        event_loop: &mut EventLoop<'static, CalloopData>,
        dh: &DisplayHandle,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let start_time = std::time::Instant::now();
        let config = config::from_env();
        let cursor_shape_state = CursorShapeManagerState::new::<Self>(dh);
        tracing::info!("protocolo wp_cursor_shape_v1 registrado no display");
        let cursor_theme = cursor::CursorTheme::new(&config.cursor_theme, config.cursor_size);

        let compositor_state = CompositorState::new::<Self>(dh);
        let mut dmabuf_state = DmabufState::new();
        let formats = handlers::render_protocols::dmabuf_formats();
        dmabuf_state.create_global::<Self>(dh, formats);
        let viewporter_state = ViewporterState::new::<Self>(dh);
        let presentation_state = PresentationState::new::<Self>(dh, 1); // CLOCK_MONOTONIC
        let fractional_scale_state = FractionalScaleManagerState::new::<Self>(dh);
        let single_pixel_buffer_state = SinglePixelBufferState::new::<Self>(dh);
        tracing::info!(
            "protocolos dmabuf/viewporter/presentation/fractional-scale/single-pixel registrados"
        );
        let layer_shell_state = WlrLayerShellState::new::<Self>(dh);
        let foreign_toplevel_list = ForeignToplevelListState::new::<Self>(dh);
        let idle_notifier =
            handlers::desktop_protocols::IdleNotifierState::new(dh, event_loop.handle());
        let idle_inhibit_state = IdleInhibitManagerState::new::<Self>(dh);
        let session_lock_state = SessionLockManagerState::new::<Self, _>(dh, |_| true);
        tracing::info!(
            "protocolos layer-shell/foreign-toplevel/idle-notify/idle-inhibit/session-lock registrados"
        );
        let xdg_shell_state = XdgShellState::new::<Self>(dh);
        let decoration_state = XdgDecorationState::new::<Self>(dh);
        let activation_state = XdgActivationState::new::<Self>(dh);
        let pointer_constraints_state = PointerConstraintsState::new::<Self>(dh);
        let relative_pointer_state = RelativePointerManagerState::new::<Self>(dh);
        tracing::info!(
            "protocolos xdg-decoration/xdg-activation/pointer-constraints/relative-pointer registrados"
        );
        let shm_state = ShmState::new::<Self>(dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(dh);
        let primary_selection_state = PrimarySelectionState::new::<Self>(dh);
        let popups = PopupManager::default();

        let mut seat: Seat<Self> = seat_state.new_wl_seat(dh, "fw-seat");
        let xkb = XkbConfig {
            layout: &config.xkb_layout,
            variant: &config.xkb_variant,
            options: (!config.xkb_options.is_empty()).then(|| config.xkb_options.clone()),
            ..XkbConfig::default()
        };
        let delay = i32::try_from(config.repeat_delay).unwrap_or(200);
        let rate = i32::try_from(config.repeat_rate).unwrap_or(25);
        if let Err(err) = seat.add_keyboard(xkb, delay, rate) {
            tracing::error!("failed to add keyboard to seat: {err}");
        }
        tracing::info!(
            "seat fw-seat: layout={:?} variant={:?} repeat={delay}/{rate}",
            config.xkb_layout,
            config.xkb_variant
        );
        seat.add_pointer();

        let space = Space::default();
        let socket_name = Self::init_wayland_listener(event_loop)?;
        let loop_signal = event_loop.get_signal();
        let mut keybindings = KeyBindings::default();
        if let Err(err) = keybindings.install_defaults() {
            tracing::error!("falha ao instalar keybinds padrão: {err}");
        }
        let persisted = crate::persist::load_from(&crate::persist::state_path());
        tracing::info!(
            "estado persistido carregado: {} chave(s) persisted, {} shared",
            persisted.persisted.len(),
            persisted.shared.len()
        );

        Ok(Self {
            config,
            cursor_shape_state,
            cursor_image: CursorImageStatus::default_named(),
            cursor_theme,
            start_time,
            socket_name,
            display_handle: dh.clone(),
            space,
            loop_signal,
            compositor_state,
            dmabuf_state,
            viewporter_state,
            presentation_state,
            fractional_scale_state,
            single_pixel_buffer_state,
            layer_shell_state,
            foreign_toplevel_list,
            idle_notifier,
            idle_inhibit_state,
            idle_inhibited_surfaces: HashSet::new(),
            session_lock_state,
            lock_surfaces: Vec::new(),
            is_locked: false,
            toplevel_handles: HashMap::new(),
            xdg_shell_state,
            decoration_state,
            activation_state,
            pointer_constraints_state,
            relative_pointer_state,
            shm_state,
            output_manager_state,
            seat_state,
            data_device_state,
            primary_selection_state,
            popups,
            seat,
            shell_window: None,
            client_count: 0,
            tx: crate::tx::TxQueue::new(),
            pending_xdg_resize: None,
            resize_acked_surface: None,
            xdg_resize_acks: 0,
            minimized_windows: Vec::new(),
            last_input_serial: None,
            dnd_payload: "fast-wayland drag".to_owned(),
            tx_applied: 0,
            tx_latencies_us: Vec::new(),
            pressed_keys: HashSet::new(),
            needs_redraw: true,
            frames_rendered: 0,
            frames_skipped: 0,
            model: DesktopState::default(),
            pending_patches: Vec::new(),
            keybindings,
            active_workspace: "1".to_owned(),
            pending_events: Vec::new(),
            shell_regions: Vec::new(),
            last_ipc_activity: None,
            persisted: persisted.persisted,
            shared: persisted.shared,
            grab: None,
            drag_proxy: None,
            saved_geometry: HashMap::new(),
            urgent_windows: HashSet::new(),
            always_on_top: HashSet::new(),
            permissions: crate::permissions::PermissionSet::default(),
            keyboard_capture: false,
            focus_before_capture: None,
            app_index: crate::apps::load_index(),
        })
    }

    fn init_wayland_listener(
        event_loop: &mut EventLoop<CalloopData>,
    ) -> Result<OsString, Box<dyn std::error::Error>> {
        let listening_socket = ListeningSocketSource::new_auto()?;
        let socket_name = listening_socket.socket_name().to_os_string();
        let handle = event_loop.handle();

        handle.insert_source(listening_socket, move |client_stream, (): &mut (), data| {
            if let Err(err) = data
                .display_handle
                .insert_client(client_stream, Arc::new(ClientState::default()))
            {
                tracing::error!("failed to insert Wayland client: {err}");
            }
        })?;

        // O `Display` fica em `CalloopData` e é despachado no callback do winit
        // (sem `unsafe`, ver `winit.rs`). Isto é suficiente para o spike: o winit
        // pede redraw continuamente, então clientes são atendidos a cada frame.
        Ok(socket_name)
    }

    pub fn surface_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        self.space
            .element_under(pos)
            .and_then(|(window, location)| {
                window
                    .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                    .map(|(surface, local)| (surface, (local + location).to_f64()))
            })
    }

    /// Janela de cliente sob o ponteiro, ignorando o shell dentro dos buracos.
    // Coordenadas lógicas do ponteiro são convertidas para inteiros apenas no
    // teste de contenção da geometria (a precisão subpixel não afeta o alvo).
    #[allow(clippy::cast_possible_truncation)]
    pub fn window_under_with_holes(&self, pos: Point<f64, Logical>) -> Option<Window> {
        let px = pos.x as i32;
        let py = pos.y as i32;
        for window in self.space.elements().rev() {
            if self.shell_window.as_ref() == Some(window)
                && !crate::holes::covered(&self.shell_regions, pos.x, pos.y)
            {
                continue;
            }
            let geometry = self.space.element_geometry(window)?;
            if px >= geometry.loc.x
                && px < geometry.loc.x + geometry.size.w
                && py >= geometry.loc.y
                && py < geometry.loc.y + geometry.size.h
            {
                return Some(window.clone());
            }
        }
        None
    }

    /// Substitui as regiões visíveis do shell recebidas por IPC (ADR-004).
    /// Os buracos são o complemento; o shell usa as mesmas regiões para o
    /// `input_region` do GDK.
    pub fn set_holes(&mut self, regions: Vec<fw_ipc::Region>) {
        tracing::info!(
            "holes: {} região(ões) visível(is) recebida(s)",
            regions.len()
        );
        self.shell_regions = regions;
        self.invalidate();
    }

    /// Hit-test respeitando os buracos: num buraco, o shell é ignorado e o
    /// cliente abaixo dele recebe o ponteiro (ADR-004).
    pub fn surface_under_with_holes(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        for window in self.space.elements().rev() {
            if self.shell_window.as_ref() == Some(window)
                && !crate::holes::covered(&self.shell_regions, pos.x, pos.y)
            {
                continue;
            }
            let location = self.space.element_location(window).unwrap_or_default();
            if let Some((surface, local)) =
                window.surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
            {
                return Some((surface, (local + location).to_f64()));
            }
        }
        None
    }

    /// Primeira janela que não é o shell host.
    pub fn first_client(&self) -> Option<Window> {
        let shell_surface = self
            .shell_window
            .as_ref()
            .and_then(Window::toplevel)
            .map(|toplevel| toplevel.wl_surface().clone());
        self.space
            .elements()
            .find(|window| match shell_surface.as_ref() {
                Some(shell) => window
                    .toplevel()
                    .is_some_and(|toplevel| toplevel.wl_surface() != shell),
                None => true,
            })
            .cloned()
    }

    /// Hit-test programático: ponto no buraco deve cair num cliente; ponto no
    /// painel, no shell. Usa as regiões recebidas por IPC quando disponíveis.
    pub fn log_hit_test(&self) {
        let shell_surface = self
            .shell_window
            .as_ref()
            .and_then(Window::toplevel)
            .map(|toplevel| toplevel.wl_surface().clone());
        let regions = if self.shell_regions.is_empty() {
            vec![fw_ipc::Region {
                x: 24,
                y: 24,
                width: 420,
                height: 90,
            }]
        } else {
            self.shell_regions.clone()
        };
        let panel = regions.first().map_or((30.0, 30.0), |region| {
            (
                f64::from(region.x + region.width / 2),
                f64::from(region.y + region.height / 2),
            )
        });
        let mut hole = (250.0, 240.0);
        if crate::holes::covered(&regions, hole.0, hole.1) {
            'search: for y in (10..1000).step_by(40) {
                for x in (10..1000).step_by(40) {
                    if !crate::holes::covered(&regions, f64::from(x), f64::from(y)) {
                        hole = (f64::from(x), f64::from(y));
                        break 'search;
                    }
                }
            }
        }
        for (label, x, y) in [("buraco", hole.0, hole.1), ("painel", panel.0, panel.1)] {
            if let Some((surface, _)) = self.surface_under_with_holes((x, y).into()) {
                let target = if shell_surface.as_ref() == Some(&surface) {
                    "shell"
                } else {
                    "cliente"
                };
                tracing::info!("hit-test {label} ({x},{y}): {target}");
            } else {
                tracing::info!("hit-test {label} ({x},{y}): nenhuma superfície");
            }
        }
    }

    /// Política de foco/z-order: eleva a janela, marca como ativa e transfere o
    /// foco de teclado. Usada por clique, por janela nova e por xdg-activation.
    pub fn focus_window(&mut self, window: &Window, serial: Serial) {
        self.needs_redraw = true;
        self.space.raise_element(window, true);
        for mapped in self.space.elements() {
            mapped.set_activated(mapped == window);
        }
        if let (Some(keyboard), Some(toplevel)) = (self.seat.get_keyboard(), window.toplevel()) {
            keyboard.set_focus(self, Some(toplevel.wl_surface().clone()), serial);
            tracing::info!(
                "foco aplicado em {:?} (serial {serial:?})",
                toplevel.wl_surface()
            );
        }
        for mapped in self.space.elements() {
            if let Some(toplevel) = mapped.toplevel() {
                toplevel.send_pending_configure();
            }
        }
        // ADR-001: o shell é sempre o último plano desenhado, mesmo depois de
        // focar um cliente (senão a decoração DOM some atrás do cliente).
        if let Some(shell) = self.shell_window.clone() {
            self.space.raise_element(&shell, false);
        }
    }

    /// Janela cliente atualmente focada (antes da captura do shell).
    fn focused_client(&self) -> Option<Window> {
        let focused = self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus())
            .map(|surface| format!("{:?}", surface.id()))?;
        self.space
            .elements()
            .find(|window| {
                window
                    .toplevel()
                    .is_some_and(|toplevel| Self::surface_id(toplevel.wl_surface()) == focused)
            })
            .cloned()
    }

    /// Overlay/launcher captura o teclado; ao liberar, o foco volta ao cliente (M3-07).
    pub fn set_keyboard_capture(&mut self, enabled: bool) {
        if enabled == self.keyboard_capture {
            return;
        }
        if enabled {
            self.focus_before_capture = self.focused_client();
            if let Some(shell) = self.shell_window.clone() {
                self.focus_window(&shell, SERIAL_COUNTER.next_serial());
            } else {
                tracing::warn!("captura de teclado pedida sem shell window mapeado");
            }
            self.keyboard_capture = true;
        } else {
            self.keyboard_capture = false;
            if let Some(window) = self.focus_before_capture.take() {
                self.focus_window(&window, SERIAL_COUNTER.next_serial());
            }
        }
        tracing::info!("captura de teclado do shell = {enabled}");
        self.queue_event(
            "shell:keyboard-capture",
            serde_json::json!({"enabled": enabled}),
        );
    }

    /// Marca/desmarca urgência e publica no slice `urgency` (M5-04).
    pub fn set_urgent(&mut self, id: &str, enabled: bool) -> bool {
        if self.window_by_id(id).is_none() {
            return false;
        }
        if enabled {
            self.urgent_windows.insert(id.to_owned());
        } else {
            self.urgent_windows.remove(id);
        }
        self.queue_event(
            "window:urgent",
            serde_json::json!({"id": id, "urgent": enabled}),
        );
        self.sync_model();
        true
    }

    /// Mantém uma janela acima das demais na z-order (M5-04).
    pub fn set_always_on_top(&mut self, id: &str, enabled: bool) -> bool {
        if self.window_by_id(id).is_none() {
            return false;
        }
        if enabled {
            self.always_on_top.insert(id.to_owned());
        } else {
            self.always_on_top.remove(id);
        }
        let pinned: Vec<Window> = self
            .space
            .elements()
            .filter(|window| {
                window.toplevel().is_some_and(|toplevel| {
                    self.always_on_top
                        .contains(&Self::surface_id(toplevel.wl_surface()))
                })
            })
            .cloned()
            .collect();
        for window in pinned {
            self.space.raise_element(&window, true);
        }
        self.invalidate();
        self.queue_event(
            "window:always-on-top",
            serde_json::json!({"id": id, "enabled": enabled}),
        );
        true
    }

    /// Alt-tab: foca a próxima/anterior janela cliente em z-order (M5-04).
    pub fn cycle_focus(&mut self, direction: &str) -> Option<String> {
        let shell_surface = self
            .shell_window
            .as_ref()
            .and_then(Window::toplevel)
            .map(|toplevel| toplevel.wl_surface().clone());
        let ids: Vec<String> = self
            .space
            .elements()
            .filter_map(|window| {
                let toplevel = window.toplevel()?;
                let surface = toplevel.wl_surface();
                if shell_surface.as_ref() == Some(surface) {
                    return None;
                }
                Some(Self::surface_id(surface))
            })
            .collect();
        if ids.is_empty() {
            return None;
        }
        let focused = self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus())
            .map(|surface| format!("{:?}", surface.id()));
        let current = focused
            .as_ref()
            .and_then(|focused| ids.iter().position(|id| id == focused))
            .unwrap_or(0);
        let step = if direction == "prev" {
            ids.len() - 1
        } else {
            1
        };
        let next = (current + step) % ids.len();
        let id = ids[next].clone();
        if let Some(window) = self.window_by_id(&id) {
            self.focus_window(&window, SERIAL_COUNTER.next_serial());
            Some(id)
        } else {
            None
        }
    }

    /// Id da primeira janela cliente (usado pelo `--command-test`).
    pub fn first_window_id(&self) -> Option<String> {
        self.first_client()?
            .toplevel()
            .map(|toplevel| format!("{:?}", toplevel.wl_surface().id()))
    }

    /// Geometria da primeira janela cliente (usada pelo `--grab-test`).
    pub fn first_window_geometry(&self) -> Option<Rectangle<i32, Logical>> {
        let window = self.first_client()?;
        self.space.element_geometry(&window)
    }

    /// Notifica atividade ao protocolo `ext-idle-notify` (M1-08).
    pub fn notify_activity(&mut self) {
        self.idle_notifier.notify_activity();
    }

    /// Marca a cena como suja: o próximo ciclo deve redesenhar o output (M1-10).
    pub fn invalidate(&mut self) {
        self.needs_redraw = true;
    }

    /// Registra um frame desenhado e limpa a flag de dano.
    pub fn frame_rendered(&mut self) {
        self.frames_rendered += 1;
        self.needs_redraw = false;
        self.sync_model();
    }

    /// Reconstroi o modelo a partir do Space/outputs e acumula patches por
    /// slice para o shell (M2-03). A transmissão real fica em M2-04/M3.
    // escala em porcentagem é positiva e pequena; o clamp evita truncamento.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::too_many_lines
    )]
    pub fn sync_model(&mut self) {
        let mut next = DesktopState::default();
        let output_name = self
            .space
            .outputs()
            .next()
            .map_or_else(String::new, |output| output.name().clone());

        // Workspaces 1..9 são o destino dos atalhos `Super+1..9` (M2-05).
        // A gestão real (criar/remover/mover janelas) vem em M5-01.
        for n in 1..=9u8 {
            let id = n.to_string();
            next.workspaces.insert(
                id.clone(),
                WorkspaceState {
                    id: id.clone(),
                    name: format!("Desktop {n}"),
                    output: output_name.clone(),
                    active: id == self.active_workspace,
                },
            );
        }

        for output in self.space.outputs() {
            let geometry = self
                .space
                .output_geometry(output)
                .map(|rect| Geometry {
                    x: rect.loc.x,
                    y: rect.loc.y,
                    width: rect.size.w,
                    height: rect.size.h,
                })
                .unwrap_or_default();
            let scale_percent = (output.current_scale().fractional_scale() * 100.0).round();
            next.outputs.insert(
                output.name().clone(),
                OutputState {
                    name: output.name().clone(),
                    geometry,
                    scale_percent: scale_percent as u32,
                },
            );
        }

        let focused = self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus())
            .map(|surface| format!("{:?}", surface.id()));
        let minimized: Vec<_> = self
            .minimized_windows
            .iter()
            .map(|(window, _)| window.clone())
            .collect();

        for window in self.space.elements().chain(minimized.iter()) {
            let Some(toplevel) = window.toplevel() else {
                continue;
            };
            let surface = toplevel.wl_surface();
            let id = format!("{:?}", surface.id());
            let geometry = self.space.element_geometry(window).unwrap_or_default();
            let states = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .and_then(|data| data.lock().ok().map(|guard| guard.current.states.clone()))
            });
            let maximized = states.as_ref().is_some_and(|states| {
                states.contains(
                    smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Maximized,
                )
            });
            let fullscreen = states.as_ref().is_some_and(|states| {
                states.contains(
                    smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Fullscreen,
                )
            });
            let decorations = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .and_then(|data| data.lock().ok().map(|guard| guard.current.decoration_mode))
            })
            .flatten();
            // Clientes que nunca negociaram xdg-decoration desenham a própria
            // barra (CSD); só quem pediu ServerSide recebe moldura do shell.
            let decorations = match decorations {
                Some(Mode::ServerSide) => "server",
                _ => "client",
            }
            .to_owned();
            next.windows.insert(
                id.clone(),
                WindowState {
                    id: id.clone(),
                    app_id: handlers::desktop_protocols::toplevel_app_id(toplevel),
                    title: handlers::desktop_protocols::toplevel_title(toplevel),
                    geometry: Geometry {
                        x: geometry.loc.x,
                        y: geometry.loc.y,
                        width: geometry.size.w,
                        height: geometry.size.h,
                    },
                    workspace_id: "1".to_owned(),
                    focused: focused.as_ref() == Some(&id),
                    minimized: minimized.contains(window),
                    maximized,
                    fullscreen,
                    decorations,
                },
            );
            next.urgency
                .insert(id.clone(), self.urgent_windows.contains(&id));
        }

        self.pending_patches.extend(self.model.diff(&next));
        self.model = next;
    }

    /// Registra um frame ignorado por ausência de mudanças.
    pub fn frame_skipped(&mut self) {
        self.frames_skipped += 1;
    }

    /// Verifica se existe fullscreen opaco cobrindo o output (candidato a scanout).
    pub fn log_scanout_candidate(&self) {
        let Some(output) = self.space.outputs().next() else {
            return;
        };
        let Some(output_geometry) = self.space.output_geometry(output) else {
            return;
        };
        let candidate = self.space.elements().any(|window| {
            let Some(toplevel) = window.toplevel() else {
                return false;
            };
            let fullscreen = with_states(toplevel.wl_surface(), |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .and_then(|data| {
                        data.lock()
                            .ok()
                            .map(|guard| guard.current.states.contains(ToplevelState::Fullscreen))
                    })
                    .unwrap_or(false)
            });
            let opaque = with_states(toplevel.wl_surface(), |states| {
                states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .current()
                    .opaque_region
                    .is_some()
            });
            let geometry = self.space.element_geometry(window).unwrap_or_default();
            crate::damage::scanout_candidate(
                fullscreen,
                opaque,
                crate::damage::covers_output(geometry, output_geometry),
            )
        });
        tracing::info!("scanout direto: candidato fullscreen opaco = {candidate}");
    }

    /// Resume o modelo e os patches pendentes para diagnóstico (`--model-test`).
    pub fn log_model_summary(&self) {
        tracing::info!(
            "modelo: {} janela(s), {} workspace(s), {} output(s), {} patch(es) pendente(s)",
            self.model.windows.len(),
            self.model.workspaces.len(),
            self.model.outputs.len(),
            self.pending_patches.len()
        );
    }

    /// Resume contadores de renderização para diagnóstico (`--damage-test`).
    pub fn log_damage_summary(&self) {
        tracing::info!(
            "damage tracking: {} frame(s) desenhado(s), {} ignorado(s) sem dano",
            self.frames_rendered,
            self.frames_skipped
        );
    }

    /// Remove o foco de teclado e desativa todas as janelas.
    pub fn clear_focus(&mut self, serial: Serial) {
        self.needs_redraw = true;
        for window in self.space.elements() {
            window.set_activated(false);
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_pending_configure();
            }
        }
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, Option::<WlSurface>::None, serial);
        }
    }

    /// Intercepta um atalho global antes do cliente. Devolve `true` quando a
    /// tecla foi consumida — nesse caso o chamador não a encaminha ao seat.
    /// O atalho é aplicado aqui, sem depender de o shell estar respondendo.
    pub fn handle_keybind(&mut self, key_code: u32, modifiers: keybinds::Modifiers) -> bool {
        let Some((index, matched)) = self.keybindings.matches(key_code, modifiers) else {
            return false;
        };
        let binding = self.keybindings.bindings()[index].clone();
        if binding.focus_workspace {
            if let Some(n) = matched.n {
                self.active_workspace = n.to_string();
                self.invalidate();
                tracing::info!("keybind {}: workspace ativo {}", binding.spec, n);
            }
        }
        let (name, data) = keybinds::event_data(&binding, &matched);
        // Shell travado não pode acumular eventos sem limite (estabilidade).
        if self.pending_events.len() >= 64 {
            self.pending_events.remove(0);
        }
        self.pending_events.push(fw_ipc::Message::Event {
            name: name.clone(),
            data,
        });
        tracing::info!(
            "keybind {}: evento {} enfileirado ({} pendente(s))",
            binding.spec,
            name,
            self.pending_events.len()
        );
        self.sync_model();
        true
    }

    /// Injeta um atalho como se a tecla tivesse sido pressionada (testes).
    pub fn simulate_keybind(&mut self, spec: &str, n: u8) -> bool {
        let Some(binding) = self.keybindings.find(spec).cloned() else {
            tracing::warn!("simulate_keybind: {spec} não registrado");
            return false;
        };
        let Some(code) = binding.pattern.key_code_for(n) else {
            tracing::warn!("simulate_keybind: {spec} não aceita n={n}");
            return false;
        };
        self.handle_keybind(code, binding.pattern.modifiers)
    }

    /// Eventos prontos para a ponte IPC (M3-01).
    pub fn drain_events(&mut self) -> Vec<fw_ipc::Message> {
        std::mem::take(&mut self.pending_events)
    }

    pub fn log_keybind_summary(&self) {
        tracing::info!(
            "keybinds: {} registrado(s), workspace ativo {}, {} evento(s) pendente(s)",
            self.keybindings.bindings().len(),
            self.active_workspace,
            self.pending_events.len()
        );
        for event in &self.pending_events {
            if let fw_ipc::Message::Event { name, data } = event {
                tracing::info!("evento {name}: {data}");
            }
        }
    }

    /// Foco programático (usado pelo auto-teste; produção usa clique/ativação).
    pub fn focus_first_window(&mut self) {
        let Some(window) = self.first_client() else {
            tracing::warn!("focus_first_window: nenhuma janela mapeada");
            return;
        };
        self.focus_window(&window, SERIAL_COUNTER.next_serial());
    }

    /// Movimento programático (autoridade Rust): a UI pede um delta, o compositor aplica.
    pub fn move_first_window(&mut self, dx: i32, dy: i32) {
        self.needs_redraw = true;
        let Some(window) = self.first_client() else {
            tracing::warn!("move_first_window: nenhuma janela mapeada");
            return;
        };
        let Some(location) = self.space.element_location(&window) else {
            tracing::warn!("move_first_window: janela sem localização no space");
            return;
        };
        self.space
            .map_element(window, (location.x + dx, location.y + dy), true);
        tracing::info!("move_first_window: delta=({dx},{dy})");
    }

    /// Resize xdg: envia configure com novo tamanho e espera o ack do cliente.
    pub fn request_resize_first_window(&mut self, width: i32, height: i32) -> Option<Serial> {
        self.needs_redraw = true;
        let window = self.first_client()?;
        let toplevel = window.toplevel()?.clone();
        let size = (width, height).into();
        toplevel.with_pending_state(|state| {
            state.size = Some(size);
            state.bounds = Some(size);
        });
        let serial = toplevel.send_configure();
        self.pending_xdg_resize = Some((toplevel.wl_surface().clone(), serial));
        tracing::info!(
            "xdg resize: {}x{} solicitado (serial {serial:?})",
            width,
            height
        );
        Some(serial)
    }

    /// Maximize/fullscreen programáticos (mesmos helpers dos requests do cliente).
    pub fn maximize_first_window(&mut self) {
        if let Some(toplevel) = self
            .first_client()
            .and_then(|window| window.toplevel().cloned())
        {
            self.apply_maximized(&toplevel, true);
        }
    }

    pub fn unmaximize_first_window(&mut self) {
        if let Some(toplevel) = self
            .first_client()
            .and_then(|window| window.toplevel().cloned())
        {
            self.apply_maximized(&toplevel, false);
        }
    }

    pub fn fullscreen_first_window(&mut self) {
        if let Some(toplevel) = self
            .first_client()
            .and_then(|window| window.toplevel().cloned())
        {
            self.apply_fullscreen(&toplevel, true, false);
        }
    }

    pub fn unfullscreen_first_window(&mut self) {
        if let Some(toplevel) = self
            .first_client()
            .and_then(|window| window.toplevel().cloned())
        {
            self.apply_fullscreen(&toplevel, false, false);
        }
    }

    /// Minimiza escondendo a janela do Space (a política de restauração é M5-03).
    pub fn minimize_first_window(&mut self) {
        self.needs_redraw = true;
        let Some(window) = self.first_client() else {
            return;
        };
        let Some(location) = self.space.element_location(&window) else {
            return;
        };
        self.space.unmap_elem(&window);
        self.minimized_windows.push((window, location));
        tracing::info!("xdg minimize: janela escondida do Space");
    }

    pub fn restore_minimized_windows(&mut self) {
        self.needs_redraw = true;
        let count = self.minimized_windows.len();
        for (window, location) in self.minimized_windows.drain(..) {
            self.space.map_element(window, location, false);
        }
        tracing::info!("xdg restore: {count} janela(s) restaurada(s)");
    }

    /// Ativação sintética via token externo (valida o caminho do protocolo sem cliente estranho).
    pub fn send_test_activation(&mut self) {
        let Some(window) = self.first_client() else {
            return;
        };
        let Some(surface) = window
            .toplevel()
            .map(|toplevel| toplevel.wl_surface().clone())
        else {
            return;
        };
        let (token, data) = self.activation_state.create_external_token(None);
        let (token, data) = (token.clone(), data.clone());
        self.request_activation(token, data, surface);
    }

    /// Movimento relativo sintético (sem libinput) para validar o caminho do
    /// protocolo em `fw dev`, onde o winit só produz movimento absoluto.
    pub fn send_test_relative_motion(&mut self, dx: f64, dy: f64) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let under = self.surface_under(pointer.current_location());
        let utime = u64::try_from(self.start_time.elapsed().as_micros()).unwrap_or(0);
        pointer.relative_motion(
            self,
            under,
            &RelativeMotionEvent {
                delta: (dx, dy).into(),
                delta_unaccel: (dx, dy).into(),
                utime,
            },
        );
        pointer.frame(self);
        tracing::info!("relative motion sintético: ({dx}, {dy})");
    }

    /// Resumo do teste de resize xdg (acks recebidos).
    pub fn log_xdg_summary(&self) {
        tracing::info!(
            "xdg resize: {} ack(s) do cliente recebido(s)",
            self.xdg_resize_acks
        );
    }

    /// `setGeometry(id, rect, serial)` do lado JS: registra a geometria como pendente.
    pub fn request_geometry(&mut self, dx: i32, dy: i32) -> Option<u32> {
        let window = self.first_client()?;
        let location = self.space.element_location(&window)?;
        let target = (location.x + dx, location.y + dy);
        let serial = self.tx.push(window, target, Instant::now());
        tracing::info!(
            "set_geometry serial={serial} alvo=({},{}): pendente",
            target.0,
            target.1
        );
        Some(serial)
    }

    /// `ack` sem serial (teste sintético): confirma a transação mais nova.
    pub fn ack_pending(&mut self) {
        if let Some(serial) = self.tx.newest_serial() {
            self.ack_pending_serial(serial);
        }
    }

    /// Registra um ack cumulativo; a aplicação espera um commit posterior do shell.
    ///
    /// Seriais do proxy de arrasto são consumidos aqui para não competirem com
    /// a fila transacional: o ack do DOM escondido autoriza o movimento imediato.
    pub fn ack_pending_serial(&mut self, serial: u32) -> bool {
        if let Some(proxy) = self.drag_proxy.as_mut() {
            if proxy.serial == serial {
                proxy.note_arm_ack();
                self.invalidate();
                tracing::debug!("ack IPC serial={serial} registrado; aguardando pintura do shell");
                return true;
            }
            if proxy.finish_serial == Some(serial) {
                proxy.note_finish_ack();
                self.invalidate();
                tracing::debug!("ack IPC serial={serial} registrado; aguardando pintura final");
                return true;
            }
        }
        let matches = self.tx.ack(serial, Instant::now());
        if matches {
            // Garante uma oportunidade de aplicar mesmo com o shell ocioso.
            self.invalidate();
            tracing::debug!("ack IPC serial={serial} registrado");
        } else {
            // Normal com a fila limitada: seriais antigos já foram aplicados/descartados.
            tracing::debug!("ack IPC serial={serial} fora da fila (já aplicado ou descartado)");
        }
        matches
    }

    /// Remove o proxy se o JS não confirmou a restauração do DOM a tempo.
    pub fn tick_proxy(&mut self) {
        let expired = self
            .drag_proxy
            .as_ref()
            .is_some_and(|proxy| proxy.should_finish(Instant::now()));
        if expired {
            self.drag_proxy = None;
            self.invalidate();
            tracing::info!("proxy de arrasto removido após pintura final");
        }
    }

    /// Descarta o proxy e volta ao caminho transacional se a captura falhar.
    fn abort_drag_proxy(&mut self) {
        self.drag_proxy = None;
        let Some(grab) = self.grab.as_ref() else {
            return;
        };
        let id = grab
            .window
            .toplevel()
            .map(|toplevel| Self::surface_id(toplevel.wl_surface()))
            .unwrap_or_default();
        let output = self
            .space
            .outputs()
            .next()
            .map(|output| output.name().clone())
            .unwrap_or_default();
        let pointer = grab.pointer;
        let mode = grab.edge.map_or("move", crate::grab::Edge::as_str);
        self.queue_event(
            "window:grab",
            serde_json::json!({
                "id": id,
                "mode": mode,
                "pointer": {"x": pointer.x, "y": pointer.y},
                "output": output,
            }),
        );
        tracing::warn!("proxy de arrasto falhou; usando geometria transacional");
        self.invalidate();
    }

    /// Aplica a geometria junto com o buffer novo do shell, no próximo redraw.
    ///
    /// Commits que só mudam região de input/dimensionamento não pintam pixels e
    /// não podem liberar a transação: isso causava aplicação prematura (M5-07).
    pub fn note_shell_commit(&mut self, has_new_buffer: bool) {
        if !has_new_buffer {
            return;
        }
        self.tx.note_shell_commit();
        self.apply_pending_geometry();
        let armed_now = {
            let Some(proxy) = self.drag_proxy.as_mut() else {
                return;
            };
            let was_armed = proxy.armed;
            proxy.note_shell_paint();
            !was_armed && proxy.armed
        };
        if armed_now {
            self.apply_proxy_target();
            tracing::info!("proxy de arrasto armado após ack + pintura do shell");
        }
    }

    /// Move o cliente para a posição mais recente do proxy, se ele estiver armado.
    fn apply_proxy_target(&mut self) {
        let Some(proxy) = self.drag_proxy.as_ref() else {
            return;
        };
        if !proxy.armed {
            return;
        }
        let Some(grab) = self.grab.as_ref() else {
            return;
        };
        self.space
            .map_element(grab.window.clone(), proxy.target, true);
        self.sync_model();
    }

    /// `true` se `surface` é a superfície raiz do shell host privilegiado.
    pub fn is_shell_surface(&self, surface: &WlSurface) -> bool {
        self.shell_window
            .as_ref()
            .and_then(Window::toplevel)
            .is_some_and(|toplevel| toplevel.wl_surface() == surface)
    }

    /// Captura a moldura do plano do shell antes de escondê-la no DOM.
    ///
    /// Chamado no redraw com o renderizador já vinculado. A textura capturada
    /// é recortada pelo retângulo informado pelo JS e passa a ser desenhada
    /// pelo compositor, junto com o cliente, até o DOM voltar a pintar (M5-07).
    pub fn capture_drag_proxy(&mut self, renderer: &mut GlesRenderer) {
        if !self
            .drag_proxy
            .as_ref()
            .is_some_and(|proxy| proxy.pending_capture)
        {
            return;
        }
        let Some(shell) = self.shell_window.clone() else {
            self.abort_drag_proxy();
            return;
        };
        let Some(surface) = shell.toplevel().map(|t| t.wl_surface().clone()) else {
            self.abort_drag_proxy();
            return;
        };
        let Some(shell_geometry) = self.space.element_geometry(&shell) else {
            self.abort_drag_proxy();
            return;
        };
        let frame_rect = self
            .drag_proxy
            .as_ref()
            .map(|proxy| proxy.frame_rect)
            .unwrap_or_default();
        let texture = match crate::drag_proxy::render_frame_texture(
            renderer,
            &surface,
            frame_rect,
            shell_geometry.loc,
        ) {
            Ok(texture) => texture,
            Err(err) => {
                tracing::warn!("proxy de arrasto: falha ao renderizar moldura: {err:?}");
                self.abort_drag_proxy();
                return;
            }
        };

        let serial = match self.drag_proxy.as_mut() {
            Some(proxy) => {
                proxy.capture(renderer, texture);
                proxy.serial
            }
            None => return,
        };
        let info = self.grab.as_ref().map(|grab| {
            let id = grab
                .window
                .toplevel()
                .map(|toplevel| Self::surface_id(toplevel.wl_surface()))
                .unwrap_or_default();
            let output = self
                .space
                .outputs()
                .next()
                .map(|output| output.name().clone())
                .unwrap_or_default();
            (id, output, grab.pointer)
        });
        let Some((id, output, pointer)) = info else {
            self.abort_drag_proxy();
            return;
        };
        self.queue_event(
            "window:grab",
            serde_json::json!({
                "id": id,
                "mode": "move",
                "pointer": {"x": pointer.x, "y": pointer.y},
                "output": output.clone(),
                "outputId": output,
                "proxy": true,
                "proxy_serial": serial,
            }),
        );
        tracing::info!("proxy de arrasto capturado; serial de armado={serial}");
        self.invalidate();
    }

    /// Aplica as transações prontas (ack + commit posterior, ou timeout).
    pub fn apply_pending_geometry(&mut self) {
        let ready = self.tx.take_ready(Instant::now());
        if ready.is_empty() {
            return;
        }
        for applied in ready {
            self.space
                .map_element(applied.window, applied.location, true);
            let micros = applied.latency.as_micros();
            self.tx_latencies_us.push(micros);
            self.tx_applied += 1;
            tracing::debug!(
                "geometria aplicada serial={} em {micros}µs (após ack+commit)",
                applied.serial
            );
        }
        self.needs_redraw = true;
        // Durante o grab, a moldura segue `window:grab`, não este patch de confirmação.
        self.sync_model();
    }

    /// Guarda a geometria atual antes de maximizar/fullscreen (M5-03).
    pub fn save_geometry(&mut self, window: &Window) {
        let Some(toplevel) = window.toplevel() else {
            return;
        };
        let id = Self::surface_id(toplevel.wl_surface());
        if self.saved_geometry.contains_key(&id) {
            return;
        }
        if let Some(geometry) = self.space.element_geometry(window) {
            self.saved_geometry.insert(
                id,
                SavedGeometry {
                    location: geometry.loc,
                    size: geometry.size,
                },
            );
            tracing::info!("geometria salva para restauração: {geometry:?}");
        }
    }

    /// Restaura posição e tamanho ao sair de maximize/fullscreen (M5-03).
    pub fn restore_geometry(&mut self, window: &Window) {
        let Some(toplevel) = window.toplevel() else {
            return;
        };
        let id = Self::surface_id(toplevel.wl_surface());
        let Some(saved) = self.saved_geometry.remove(&id) else {
            return;
        };
        self.space.map_element(window.clone(), saved.location, true);
        toplevel.with_pending_state(|state| {
            state.size = Some(saved.size);
            state.bounds = Some(saved.size);
        });
        toplevel.send_configure();
        tracing::info!("geometria restaurada: {:?}", saved.size);
        self.invalidate();
    }

    /// Inicia um grab de mover/redimensionar (M5-02).
    ///
    /// `frame` é o retângulo da decoração DOM informado pelo shell. Quando é
    /// válido num `move`, o compositor prepara o proxy e só avisa o JS depois
    /// de capturar a textura (M5-07).
    pub fn begin_grab(
        &mut self,
        window: Window,
        edge: Option<crate::grab::Edge>,
        pointer: Point<f64, Logical>,
        frame: Option<crate::grab::Rect>,
    ) {
        let geometry = self.space.element_geometry(&window).unwrap_or_default();
        let id = window
            .toplevel()
            .map(|toplevel| Self::surface_id(toplevel.wl_surface()))
            .unwrap_or_default();
        self.grab = Some(ActiveGrab {
            window,
            edge,
            pointer,
            geometry: crate::grab::Rect {
                x: geometry.loc.x,
                y: geometry.loc.y,
                width: geometry.size.w,
                height: geometry.size.h,
            },
        });
        self.invalidate();

        let proxy_frame = if edge.is_none() {
            frame.filter(|rect| {
                let client_right = i64::from(geometry.loc.x) + i64::from(geometry.size.w);
                let client_bottom = i64::from(geometry.loc.y) + i64::from(geometry.size.h);
                rect.width > 0
                    && rect.height > 0
                    && i64::from(rect.x) <= i64::from(geometry.loc.x)
                    && i64::from(rect.y) <= i64::from(geometry.loc.y)
                    && i64::from(rect.x) + i64::from(rect.width) >= client_right
                    && i64::from(rect.y) + i64::from(rect.height) >= client_bottom
            })
        } else {
            None
        };
        if let Some(rect) = proxy_frame {
            let frame_rect =
                Rectangle::new((rect.x, rect.y).into(), (rect.width, rect.height).into());
            let serial = u32::from(SERIAL_COUNTER.next_serial());
            self.drag_proxy = Some(crate::drag_proxy::DragProxy::new(
                frame_rect,
                geometry.loc,
                serial,
            ));
            tracing::info!("grab iniciado: {id} move com proxy (serial={serial})");
            return;
        }

        self.drag_proxy = None;
        self.queue_event(
            "window:grab",
            serde_json::json!({
                "id": id,
                "mode": edge.map_or("move", crate::grab::Edge::as_str),
                "pointer": {"x": pointer.x, "y": pointer.y},
                "output": self.space.outputs().next().map(|output| output.name().clone()).unwrap_or_default(),
            }),
        );
        tracing::info!(
            "grab iniciado: {id} modo={}",
            edge.map_or("move", crate::grab::Edge::as_str)
        );
    }

    /// Atualiza a janela sob um grab, recalculando a partir da geometria inicial.
    // Coordenadas de ponteiro são arredondadas para inteiros lógicos no grab.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn update_grab(&mut self, pointer: Point<f64, Logical>) {
        let Some(grab) = self.grab.clone() else {
            return;
        };
        // ADR-003: várias posições podem ficar em voo; a mais nova confirmada vence.
        let dx = (pointer.x - grab.pointer.x).round() as i32;
        let dy = (pointer.y - grab.pointer.y).round() as i32;
        let next = match grab.edge {
            None => crate::grab::Rect {
                x: grab.geometry.x + dx,
                y: grab.geometry.y + dy,
                width: grab.geometry.width,
                height: grab.geometry.height,
            },
            Some(edge) => crate::grab::resize(grab.geometry, edge, dx, dy, 80),
        };
        // M5-07: com proxy ativo, cliente e moldura andam no mesmo caminho do
        // compositor. Nenhum evento IPC ou ack entra no caminho contínuo.
        if let Some(proxy) = self.drag_proxy.as_mut() {
            proxy.set_target((next.x, next.y).into());
            if proxy.armed {
                self.space
                    .map_element(grab.window.clone(), (next.x, next.y), true);
                self.invalidate();
            }
            return;
        }
        let id = grab
            .window
            .toplevel()
            .map(|toplevel| Self::surface_id(toplevel.wl_surface()))
            .unwrap_or_default();
        let mut grab_serial = None;
        if let Some(toplevel) = grab.window.toplevel() {
            if grab.edge.is_none() {
                let serial = self
                    .tx
                    .push(grab.window.clone(), (next.x, next.y), Instant::now());
                grab_serial = Some(serial);
            } else {
                let size = (next.width, next.height).into();
                toplevel.with_pending_state(|state| {
                    state.size = Some(size);
                    state.bounds = Some(size);
                });
                let serial = toplevel.send_configure();
                self.pending_xdg_resize = Some((toplevel.wl_surface().clone(), serial));
            }
        }
        self.invalidate();
        self.queue_event(
            "window:grab",
            serde_json::json!({
                "id": id,
                "mode": grab.edge.map_or("move", crate::grab::Edge::as_str),
                "pointer": {"x": pointer.x, "y": pointer.y},
                "geometry": {"x": next.x, "y": next.y, "width": next.width, "height": next.height},
                "serial": grab_serial,
            }),
        );
    }

    /// Encerra o grab e publica a geometria final para o JS (snap/check).
    pub fn end_grab(&mut self) {
        let Some(grab) = self.grab.take() else {
            return;
        };
        let finish_serial = if let Some(proxy) = self.drag_proxy.as_mut() {
            // Aplica a posição final mesmo se o ack de armado nunca chegou.
            self.space
                .map_element(grab.window.clone(), proxy.target, true);
            let serial = u32::from(SERIAL_COUNTER.next_serial());
            proxy.request_finish(serial);
            Some(serial)
        } else {
            // A posição final vale mesmo que o JS ainda não tenha confirmado.
            if !self.tx.is_empty() {
                self.tx.force_ready(Instant::now());
                self.apply_pending_geometry();
            }
            None
        };
        let geometry = self
            .space
            .element_geometry(&grab.window)
            .unwrap_or_default();
        let id = grab
            .window
            .toplevel()
            .map(|toplevel| Self::surface_id(toplevel.wl_surface()))
            .unwrap_or_default();
        self.queue_event(
            "window:grab-end",
            serde_json::json!({
                "id": id,
                "geometry": {
                    "x": geometry.loc.x, "y": geometry.loc.y,
                    "width": geometry.size.w, "height": geometry.size.h
                },
                "proxy_finish_serial": finish_serial,
            }),
        );
        tracing::info!("grab encerrado: {id}");
        self.sync_model();
    }

    /// Enfileira um evento IPC para todos os shells (fila limitada por estabilidade).
    pub fn queue_event(&mut self, name: &str, data: serde_json::Value) {
        if self.pending_events.len() >= 64 {
            self.pending_events.remove(0);
        }
        self.pending_events.push(fw_ipc::Message::Event {
            name: name.to_owned(),
            data,
        });
    }

    /// `usePersistedState`: grava no disco e avisa todos os outputs.
    pub fn set_persisted(
        &mut self,
        key: &str,
        value: &serde_json::Value,
    ) -> Result<(), crate::persist::PersistError> {
        crate::persist::validate_key(key)?;
        crate::persist::validate_value(value)?;
        self.persisted.insert(key.to_owned(), value.clone());
        self.flush_persisted()?;
        self.queue_event(
            "persisted",
            serde_json::json!({ "key": key, "value": value }),
        );
        Ok(())
    }

    /// `useSharedState`: valor compartilhado entre monitores (também persistido).
    pub fn set_shared(
        &mut self,
        key: &str,
        value: &serde_json::Value,
    ) -> Result<(), crate::persist::PersistError> {
        crate::persist::validate_key(key)?;
        crate::persist::validate_value(value)?;
        self.shared.insert(key.to_owned(), value.clone());
        self.flush_persisted()?;
        self.queue_event("shared", serde_json::json!({ "key": key, "value": value }));
        Ok(())
    }

    fn flush_persisted(&self) -> Result<(), crate::persist::PersistError> {
        crate::persist::save_to(
            &crate::persist::state_path(),
            &crate::persist::PersistedState {
                persisted: self.persisted.clone(),
                shared: self.shared.clone(),
            },
        )
    }

    /// Resumo do spike: latência média/máxima de N ciclos request→apply.
    pub fn log_tx_summary(&self) {
        if self.tx_latencies_us.is_empty() {
            tracing::warn!("sem transações aplicadas");
            return;
        }
        let total: u128 = self.tx_latencies_us.iter().sum();
        let max = self.tx_latencies_us.iter().copied().max().unwrap_or(0);
        let count = u128::try_from(self.tx_latencies_us.len()).unwrap_or(1);
        tracing::info!(
            "transação: {} aplicações, média={}µs, máxima={}µs, sem desalinhamento (apply após ack)",
            self.tx_applied,
            total / count,
            max
        );
    }
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}
