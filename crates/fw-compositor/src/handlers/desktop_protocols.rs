//! Protocolos de desktop do compositor (M1-08): `zwlr_layer_shell_v1`,
//! `ext_foreign_toplevel_list_v1`, `ext_idle_notifier_v1`/`zwp_idle_inhibit`
//! e `ext_session_lock_v1`.
//!
//! O `ext-idle-notify` é implementado diretamente (em vez de usar o helper do
//! Smithay) porque o `IdleNotifierState<D>` do Smithay exige um `LoopHandle` com
//! o mesmo tipo de dados do event loop (`FwState`), e este compositor usa
//! `CalloopData` como dado do loop para manter o `Display` fora do estado.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};

use smithay::{
    delegate_foreign_toplevel_list, delegate_idle_inhibit, delegate_layer_shell,
    delegate_session_lock,
    desktop::{layer_map_for_output, LayerSurface as DesktopLayerSurface},
    output::Output,
    reexports::{
        calloop::{timer::TimeoutAction, timer::Timer, LoopHandle},
        wayland_protocols::ext::idle_notify::v1::server::{
            ext_idle_notification_v1::{self, ExtIdleNotificationV1},
            ext_idle_notifier_v1::{self, ExtIdleNotifierV1},
        },
        wayland_server::{
            backend::{ClientId, GlobalId},
            protocol::{wl_output::WlOutput, wl_seat::WlSeat, wl_surface::WlSurface},
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
        },
    },
    utils::SERIAL_COUNTER,
    wayland::{
        compositor::with_states,
        foreign_toplevel_list::{ForeignToplevelListHandler, ForeignToplevelListState},
        idle_inhibit::IdleInhibitHandler,
        session_lock::{LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker},
        shell::wlr_layer::{LayerSurface, WlrLayerShellHandler, WlrLayerShellState},
    },
};

use crate::{cursor::CursorRenderElement, CalloopData, FwState};

// ---------------------------------------------------------------------------
// layer-shell
// ---------------------------------------------------------------------------

impl WlrLayerShellHandler for FwState {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: LayerSurface,
        output: Option<WlOutput>,
        _layer: smithay::wayland::shell::wlr_layer::Layer,
        namespace: String,
    ) {
        self.needs_redraw = true;
        let output = output
            .as_ref()
            .and_then(Output::from_resource)
            .or_else(|| self.space.outputs().next().cloned());
        let Some(output) = output else {
            tracing::warn!("layer-shell: sem output para mapear '{namespace}'");
            return;
        };
        let size = self
            .space
            .output_geometry(&output)
            .map(|geometry| geometry.size)
            .unwrap_or_default();
        surface.with_pending_state(|state| state.size = Some(size));
        surface.send_configure();

        let layer = DesktopLayerSurface::new(surface, namespace);
        let mut map = layer_map_for_output(&output);
        if let Err(err) = map.map_layer(&layer) {
            tracing::warn!("layer-shell: falha ao mapear: {err}");
            return;
        }
        drop(map);
        tracing::info!(
            "layer-shell: '{}' mapeado em {:?} ({}x{})",
            layer.namespace(),
            output.name(),
            size.w,
            size.h
        );
    }

    fn new_popup(
        &mut self,
        _parent: LayerSurface,
        popup: smithay::wayland::shell::xdg::PopupSurface,
    ) {
        if let Err(err) = self
            .popups
            .track_popup(smithay::desktop::PopupKind::Xdg(popup))
        {
            tracing::warn!("layer-shell: falha ao rastrear popup: {err}");
        }
    }

    fn layer_destroyed(&mut self, surface: LayerSurface) {
        self.needs_redraw = true;
        for output in self.space.outputs() {
            let mut map = layer_map_for_output(output);
            let found = map
                .layers()
                .find(|layer| layer.wl_surface() == surface.wl_surface())
                .cloned();
            if let Some(layer) = found {
                map.unmap_layer(&layer);
                tracing::info!("layer-shell: '{}' removido", layer.namespace());
                break;
            }
        }
    }
}

delegate_layer_shell!(FwState);

// ---------------------------------------------------------------------------
// foreign-toplevel-list
// ---------------------------------------------------------------------------

impl ForeignToplevelListHandler for FwState {
    fn foreign_toplevel_list_state(&mut self) -> &mut ForeignToplevelListState {
        &mut self.foreign_toplevel_list
    }
}

delegate_foreign_toplevel_list!(FwState);

/// Cria o handle de uma janela no `ext_foreign_toplevel_list_v1`.
pub fn announce_toplevel(state: &mut FwState, surface: &WlSurface, title: &str, app_id: &str) {
    let handle = state
        .foreign_toplevel_list
        .new_toplevel::<FwState>(title, app_id);
    state.toplevel_handles.insert(surface.clone(), handle);
    tracing::info!("foreign-toplevel: publicado {app_id:?} — {title:?}");
}

/// Atualiza `título`/`app_id` do handle associado a uma superfície.
pub fn update_toplevel(state: &FwState, surface: &WlSurface, title: &str, app_id: &str) {
    if let Some(handle) = state.toplevel_handles.get(surface) {
        handle.send_title(title);
        handle.send_app_id(app_id);
        handle.send_done();
    }
}

/// Fecha e remove o handle quando a janela é destruída.
pub fn close_toplevel(state: &mut FwState, surface: &WlSurface) {
    if let Some(handle) = state.toplevel_handles.remove(surface) {
        state.foreign_toplevel_list.remove_toplevel(&handle);
        handle.send_closed();
        tracing::info!("foreign-toplevel: handle fechado");
    }
}

// ---------------------------------------------------------------------------
// idle-notify (implementação própria, ver nota no topo do arquivo)
// ---------------------------------------------------------------------------

/// Dados anexados a cada `ext_idle_notification_v1`.
#[derive(Debug)]
pub struct IdleNotificationUserData {
    seat: WlSeat,
    is_idle: AtomicBool,
    timeout: Duration,
    ignore_inhibitor: bool,
    timer_token: Mutex<Option<smithay::reexports::calloop::RegistrationToken>>,
}

/// Estado do protocolo `ext_idle_notifier_v1`.
#[derive(Debug)]
pub struct IdleNotifierState {
    global: GlobalId,
    notifications: HashMap<WlSeat, Vec<ExtIdleNotificationV1>>,
    inhibited: bool,
    loop_handle: LoopHandle<'static, CalloopData>,
}

impl IdleNotifierState {
    pub fn new(dh: &DisplayHandle, loop_handle: LoopHandle<'static, CalloopData>) -> Self {
        let global = dh.create_global::<FwState, ExtIdleNotifierV1, _>(2, ());
        Self {
            global,
            notifications: HashMap::new(),
            inhibited: false,
            loop_handle,
        }
    }

    pub fn global(&self) -> GlobalId {
        self.global.clone()
    }

    pub fn set_inhibited(&mut self, inhibited: bool) {
        self.inhibited = inhibited;
        if !inhibited {
            for notifications in self.notifications.values() {
                for notification in notifications {
                    self.reinsert_timer(notification);
                }
            }
        }
    }

    /// Qualquer atividade reinicia os timers e envia `resumed` a quem estava idle.
    pub fn notify_activity(&mut self) {
        for notifications in self.notifications.values() {
            for notification in notifications {
                let Some(data) = notification.data::<IdleNotificationUserData>() else {
                    continue;
                };
                if data.is_idle.load(Ordering::Acquire) {
                    notification.resumed();
                    data.is_idle.store(false, Ordering::Release);
                }
                self.reinsert_timer(notification);
            }
        }
    }

    fn reinsert_timer(&self, notification: &ExtIdleNotificationV1) {
        let Some(data) = notification.data::<IdleNotificationUserData>() else {
            return;
        };
        if let Some(token) = take_timer_token(data) {
            self.loop_handle.remove(token);
        }
        if !data.ignore_inhibitor && self.inhibited {
            return;
        }
        let token = self
            .loop_handle
            .insert_source(Timer::from_duration(data.timeout), {
                let notification = notification.clone();
                move |_, (): &mut (), data: &mut CalloopData| {
                    let Some(ud) = notification.data::<IdleNotificationUserData>() else {
                        return TimeoutAction::Drop;
                    };
                    let inhibited = !ud.ignore_inhibitor && data.state.idle_notifier.inhibited;
                    if !inhibited && !ud.is_idle.load(Ordering::Acquire) {
                        notification.idled();
                        ud.is_idle.store(true, Ordering::Release);
                        tracing::debug!("ext-idle-notify: idled");
                    }
                    set_timer_token(ud, None);
                    TimeoutAction::Drop
                }
            });
        if let Ok(token) = token {
            set_timer_token(data, Some(token));
        }
    }
}

fn take_timer_token(
    data: &IdleNotificationUserData,
) -> Option<smithay::reexports::calloop::RegistrationToken> {
    data.timer_token
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

fn set_timer_token(
    data: &IdleNotificationUserData,
    token: Option<smithay::reexports::calloop::RegistrationToken>,
) {
    if let Ok(mut guard) = data.timer_token.lock() {
        *guard = token;
    }
}

impl GlobalDispatch<ExtIdleNotifierV1, (), FwState> for IdleNotifierState {
    fn bind(
        _state: &mut FwState,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<ExtIdleNotifierV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, FwState>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ExtIdleNotifierV1, (), FwState> for IdleNotifierState {
    fn request(
        state: &mut FwState,
        _client: &Client,
        _resource: &ExtIdleNotifierV1,
        request: ext_idle_notifier_v1::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, FwState>,
    ) {
        let (id, timeout, seat, ignore_inhibitor) = match request {
            ext_idle_notifier_v1::Request::GetIdleNotification { id, timeout, seat } => {
                (id, timeout, seat, false)
            }
            ext_idle_notifier_v1::Request::GetInputIdleNotification { id, timeout, seat } => {
                (id, timeout, seat, true)
            }
            _ => return,
        };
        let notification = data_init.init(
            id,
            IdleNotificationUserData {
                seat: seat.clone(),
                is_idle: AtomicBool::new(false),
                timeout: Duration::from_millis(u64::from(timeout)),
                ignore_inhibitor,
                timer_token: Mutex::new(None),
            },
        );
        state.idle_notifier.reinsert_timer(&notification);
        state
            .idle_notifier
            .notifications
            .entry(seat)
            .or_default()
            .push(notification);
        tracing::info!("ext-idle-notify: notification registrada ({timeout} ms)");
    }
}

impl Dispatch<ExtIdleNotificationV1, IdleNotificationUserData, FwState> for IdleNotifierState {
    fn request(
        _state: &mut FwState,
        _client: &Client,
        _resource: &ExtIdleNotificationV1,
        request: ext_idle_notification_v1::Request,
        _data: &IdleNotificationUserData,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, FwState>,
    ) {
        if let ext_idle_notification_v1::Request::Destroy = request {
            tracing::debug!("ext-idle-notify: notification destruída");
        }
    }

    fn destroyed(
        state: &mut FwState,
        _client: ClientId,
        notification: &ExtIdleNotificationV1,
        data: &IdleNotificationUserData,
    ) {
        let notifications = &mut state.idle_notifier.notifications;
        if let Some(list) = notifications.get_mut(&data.seat) {
            list.retain(|item| item != notification);
        }
        notifications.retain(|seat, list| !list.is_empty() && seat.is_alive());
    }
}

// Registra os três tipos do protocolo no `FwState`, usando `IdleNotifierState`
// como estado delegado (o mesmo padrão dos `delegate_*!` do Smithay).
type __ExtIdleNotifierV1 = ExtIdleNotifierV1;
type __ExtIdleNotificationV1 = ExtIdleNotificationV1;
smithay::reexports::wayland_server::delegate_global_dispatch!(FwState: [
    __ExtIdleNotifierV1: ()
] => IdleNotifierState);
smithay::reexports::wayland_server::delegate_dispatch!(FwState: [
    __ExtIdleNotifierV1: ()
] => IdleNotifierState);
smithay::reexports::wayland_server::delegate_dispatch!(FwState: [
    __ExtIdleNotificationV1: IdleNotificationUserData
] => IdleNotifierState);

// ---------------------------------------------------------------------------
// idle-inhibit
// ---------------------------------------------------------------------------

impl IdleInhibitHandler for FwState {
    fn inhibit(&mut self, surface: WlSurface) {
        self.idle_inhibited_surfaces.insert(surface);
        self.idle_notifier.set_inhibited(true);
        tracing::info!("idle-inhibit: inibido por uma superfície");
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.idle_inhibited_surfaces.remove(&surface);
        self.idle_notifier
            .set_inhibited(!self.idle_inhibited_surfaces.is_empty());
        tracing::info!("idle-inhibit: inibidor removido");
    }
}

delegate_idle_inhibit!(FwState);

// ---------------------------------------------------------------------------
// ext-session-lock
// ---------------------------------------------------------------------------

impl SessionLockHandler for FwState {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_state
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        self.needs_redraw = true;
        self.is_locked = true;
        self.clear_focus(SERIAL_COUNTER.next_serial());
        tracing::info!("ext-session-lock: sessão bloqueada");
        confirmation.lock();
    }

    fn unlock(&mut self) {
        self.needs_redraw = true;
        self.is_locked = false;
        self.lock_surfaces.clear();
        tracing::info!("ext-session-lock: sessão desbloqueada");
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        self.needs_redraw = true;
        let output =
            Output::from_resource(&output).or_else(|| self.space.outputs().next().cloned());
        let Some(output) = output else {
            tracing::warn!("ext-session-lock: sem output para a lock surface");
            return;
        };
        let size = self
            .space
            .output_geometry(&output)
            .map(|geometry| geometry.size)
            .unwrap_or_default();
        let size = (
            u32::try_from(size.w).unwrap_or(0),
            u32::try_from(size.h).unwrap_or(0),
        )
            .into();
        surface.with_pending_state(|state| state.size = Some(size));
        surface.send_configure();
        self.lock_surfaces.push((surface, output.clone()));
        tracing::info!("ext-session-lock: lock surface em {:?}", output.name());
    }
}

delegate_session_lock!(FwState);

// ---------------------------------------------------------------------------
// Helpers de renderização usados pelos dois backends
// ---------------------------------------------------------------------------

/// Elementos das lock surfaces de um output, desenhados acima das janelas.
pub fn lock_surface_elements<
    R: smithay::backend::renderer::Renderer + smithay::backend::renderer::ImportAll,
>(
    renderer: &mut R,
    state: &FwState,
    output: &Output,
    scale: f64,
) -> Vec<CursorRenderElement<R>>
where
    R::TextureId: Send + Clone + 'static,
{
    use smithay::backend::renderer::element::{surface::render_elements_from_surface_tree, Kind};
    if !state.is_locked {
        return Vec::new();
    }
    let mut elements = Vec::new();
    for (surface, target) in &state.lock_surfaces {
        if target != output || !surface.alive() {
            continue;
        }
        elements.extend(
            render_elements_from_surface_tree::<R, CursorRenderElement<R>>(
                renderer,
                surface.wl_surface(),
                (0, 0),
                scale,
                1.0,
                Kind::Unspecified,
            ),
        );
    }
    elements
}

/// Envia `wl_surface.frame` para as layers de um output.
pub fn send_layer_frames(output: &Output, time: Duration) {
    let map = layer_map_for_output(output);
    for layer in map.layers() {
        layer.send_frame(output, time, Some(Duration::ZERO), |_, _| {
            Some(output.clone())
        });
    }
}

/// Envia `wl_surface.frame` para as lock surfaces de um output.
pub fn send_lock_frames(state: &FwState, output: &Output, time: Duration) {
    if !state.is_locked {
        return;
    }
    for (surface, target) in &state.lock_surfaces {
        if target == output && surface.alive() {
            smithay::desktop::utils::send_frames_surface_tree(
                surface.wl_surface(),
                output,
                time,
                Some(Duration::ZERO),
                |_, _| Some(output.clone()),
            );
        }
    }
}

/// Reorganiza as layers de um output após resize/commit que alterou geometria.
pub fn arrange_layers(output: &Output) {
    layer_map_for_output(output).arrange();
}

/// Superfícies de layer de um output (para presentation-time).
pub fn layer_surfaces(output: &Output) -> Vec<WlSurface> {
    let map = layer_map_for_output(output);
    map.layers()
        .map(|layer| layer.wl_surface().clone())
        .collect()
}

/// Superfícies de lock de um output (para presentation-time).
pub fn lock_surfaces(state: &FwState, output: &Output) -> Vec<WlSurface> {
    state
        .lock_surfaces
        .iter()
        .filter(|(surface, target)| target == output && surface.alive())
        .map(|(surface, _)| surface.wl_surface().clone())
        .collect()
}

/// Remove lock surfaces mortas.
pub fn cleanup_lock_surfaces(state: &mut FwState) {
    state.lock_surfaces.retain(|(surface, _)| surface.alive());
}

/// Título de um toplevel (usado na publicação via foreign-toplevel-list).
pub fn toplevel_title(surface: &smithay::wayland::shell::xdg::ToplevelSurface) -> String {
    with_states(surface.wl_surface(), |states| {
        states
            .data_map
            .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
            .and_then(|data| data.lock().ok().and_then(|guard| guard.title.clone()))
    })
    .unwrap_or_default()
}

/// `app_id` de um toplevel.
pub fn toplevel_app_id(surface: &smithay::wayland::shell::xdg::ToplevelSurface) -> String {
    with_states(surface.wl_surface(), |states| {
        states
            .data_map
            .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
            .and_then(|data| data.lock().ok().and_then(|guard| guard.app_id.clone()))
    })
    .unwrap_or_default()
}
