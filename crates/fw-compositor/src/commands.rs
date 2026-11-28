//! Comandos do compositor (M2-04): parser validado e despacho para o estado.
//!
//! O JS descreve a política; o Rust valida e aplica (AGENTS.md). Nenhum
//! comando confia em campos ausentes, tipos errados ou valores fora dos
//! limites — falsos comandos devem virar `CommandError`, nunca panic.

use serde_json::{json, Value};
use smithay::{reexports::wayland_server::Resource, utils::SERIAL_COUNTER};

use crate::FwState;

const MAX_COORD: i32 = 100_000;
const MAX_SIZE: u32 = 16_384;
const MAX_ID: usize = 128;

/// Comandos aceitos pelo compositor (nomes do protocolo em `snake_case`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Focus {
        id: String,
    },
    Close {
        id: String,
    },
    Minimize {
        id: String,
        enabled: bool,
    },
    Maximize {
        id: String,
        enabled: bool,
    },
    Fullscreen {
        id: String,
        enabled: bool,
    },
    Move {
        id: String,
        dx: i32,
        dy: i32,
    },
    Resize {
        id: String,
        width: u32,
        height: u32,
    },
    MoveToWorkspace {
        id: String,
        workspace: String,
    },
    SetGeometry {
        id: String,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        serial: u32,
    },
    SetPersisted {
        key: String,
        value: Value,
    },
    SetShared {
        key: String,
        value: Value,
    },
    StartMove {
        id: String,
        frame: Option<crate::grab::Rect>,
    },
    StartResize {
        id: String,
        edge: String,
    },
    SetUrgent {
        id: String,
        enabled: bool,
    },
    SetAlwaysOnTop {
        id: String,
        enabled: bool,
    },
    CycleFocus {
        direction: String,
    },
    SetPermissions {
        launch: Vec<String>,
        power: bool,
        lock: bool,
    },
    SetKeyboardCapture {
        enabled: bool,
    },
    SearchApps {
        query: String,
        limit: usize,
    },
}

impl Command {
    /// Nome canônico do comando (`snake_case`, igual ao protocolo IPC).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Focus { .. } => "focus",
            Self::Close { .. } => "close",
            Self::Minimize { .. } => "minimize",
            Self::Maximize { .. } => "maximize",
            Self::Fullscreen { .. } => "fullscreen",
            Self::Move { .. } => "move",
            Self::Resize { .. } => "resize",
            Self::MoveToWorkspace { .. } => "move_to_workspace",
            Self::SetGeometry { .. } => "set_geometry",
            Self::SetPersisted { .. } => "set_persisted",
            Self::SetShared { .. } => "set_shared",
            Self::StartMove { .. } => "start_move",
            Self::StartResize { .. } => "start_resize",
            Self::SetUrgent { .. } => "set_urgent",
            Self::SetAlwaysOnTop { .. } => "set_always_on_top",
            Self::CycleFocus { .. } => "cycle_focus",
            Self::SetPermissions { .. } => "set_permissions",
            Self::SetKeyboardCapture { .. } => "set_keyboard_capture",
            Self::SearchApps { .. } => "search_apps",
        }
    }
}

/// Erros de validação/despacho de comandos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    UnknownCommand(String),
    MissingField(&'static str),
    InvalidType(&'static str),
    InvalidRange(&'static str),
    WindowNotFound(String),
    WorkspaceNotFound(String),
    PermissionDenied(String),
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownCommand(name) => write!(f, "comando desconhecido: {name}"),
            Self::MissingField(field) => write!(f, "campo obrigatório ausente: {field}"),
            Self::InvalidType(field) => write!(f, "tipo inválido no campo: {field}"),
            Self::InvalidRange(field) => write!(f, "valor fora do intervalo: {field}"),
            Self::WindowNotFound(id) => write!(f, "janela não encontrada: {id}"),
            Self::WorkspaceNotFound(id) => write!(f, "workspace não encontrado: {id}"),
            Self::PermissionDenied(reason) => write!(f, "permissão negada: {reason}"),
        }
    }
}

impl std::error::Error for CommandError {}

fn field<'a>(args: &'a Value, key: &'static str) -> Result<&'a Value, CommandError> {
    args.get(key).ok_or(CommandError::MissingField(key))
}

fn json_value(args: &Value, key: &'static str) -> Result<Value, CommandError> {
    Ok(field(args, key)?.clone())
}

fn string(args: &Value, key: &'static str, max: usize) -> Result<String, CommandError> {
    let value = field(args, key)?
        .as_str()
        .ok_or(CommandError::InvalidType(key))?;
    if value.is_empty() || value.len() > max {
        return Err(CommandError::InvalidRange(key));
    }
    Ok(value.to_owned())
}

fn boolean(args: &Value, key: &'static str) -> Result<bool, CommandError> {
    field(args, key)?
        .as_bool()
        .ok_or(CommandError::InvalidType(key))
}

fn integer(args: &Value, key: &'static str, min: i64, max: i64) -> Result<i64, CommandError> {
    let value = field(args, key)?
        .as_i64()
        .ok_or(CommandError::InvalidType(key))?;
    if !(min..=max).contains(&value) {
        return Err(CommandError::InvalidRange(key));
    }
    Ok(value)
}

fn unsigned(args: &Value, key: &'static str, max: u64) -> Result<u32, CommandError> {
    let value = field(args, key)?
        .as_u64()
        .ok_or(CommandError::InvalidType(key))?;
    if value == 0 || value > max {
        return Err(CommandError::InvalidRange(key));
    }
    u32::try_from(value).map_err(|_| CommandError::InvalidRange(key))
}

/// Retângulo opcional da decoração DOM, usado pelo proxy de arrasto (M5-07).
fn optional_rect(
    args: &Value,
    key: &'static str,
) -> Result<Option<crate::grab::Rect>, CommandError> {
    let Some(value) = args.get(key) else {
        return Ok(None);
    };
    let object = value.as_object().ok_or(CommandError::InvalidType(key))?;
    let coordinate = |name: &'static str| -> Result<i32, CommandError> {
        let value = object.get(name).ok_or(CommandError::MissingField(name))?;
        let number = value.as_i64().ok_or(CommandError::InvalidType(name))?;
        if !(-i64::from(MAX_COORD)..=i64::from(MAX_COORD)).contains(&number) {
            return Err(CommandError::InvalidRange(name));
        }
        i32::try_from(number).map_err(|_| CommandError::InvalidRange(name))
    };
    let dimension = |name: &'static str| -> Result<i32, CommandError> {
        let value = object.get(name).ok_or(CommandError::MissingField(name))?;
        let number = value.as_u64().ok_or(CommandError::InvalidType(name))?;
        if number == 0 || number > u64::from(MAX_SIZE) {
            return Err(CommandError::InvalidRange(name));
        }
        i32::try_from(number).map_err(|_| CommandError::InvalidRange(name))
    };
    Ok(Some(crate::grab::Rect {
        x: coordinate("x")?,
        y: coordinate("y")?,
        width: dimension("width")?,
        height: dimension("height")?,
    }))
}

/// Converte `name` + `args` num comando tipado e validado.
// Tabela de comandos do protocolo: manter todos os nomes juntos facilita a
// auditoria da superfície IPC.
#[allow(clippy::too_many_lines)]
pub fn parse_command(name: &str, args: &Value) -> Result<Command, CommandError> {
    let id = || string(args, "id", MAX_ID);
    match name {
        "focus" => Ok(Command::Focus { id: id()? }),
        "close" => Ok(Command::Close { id: id()? }),
        "minimize" => Ok(Command::Minimize {
            id: id()?,
            enabled: boolean(args, "enabled")?,
        }),
        "maximize" => Ok(Command::Maximize {
            id: id()?,
            enabled: boolean(args, "enabled")?,
        }),
        "fullscreen" => Ok(Command::Fullscreen {
            id: id()?,
            enabled: boolean(args, "enabled")?,
        }),
        "move" => Ok(Command::Move {
            id: id()?,
            dx: i32::try_from(integer(
                args,
                "dx",
                -i64::from(MAX_COORD),
                i64::from(MAX_COORD),
            )?)
            .map_err(|_| CommandError::InvalidRange("dx"))?,
            dy: i32::try_from(integer(
                args,
                "dy",
                -i64::from(MAX_COORD),
                i64::from(MAX_COORD),
            )?)
            .map_err(|_| CommandError::InvalidRange("dy"))?,
        }),
        "resize" => Ok(Command::Resize {
            id: id()?,
            width: unsigned(args, "width", u64::from(MAX_SIZE))?,
            height: unsigned(args, "height", u64::from(MAX_SIZE))?,
        }),
        "move_to_workspace" | "moveToWorkspace" => Ok(Command::MoveToWorkspace {
            id: id()?,
            workspace: string(args, "workspace", 64)?,
        }),
        "set_geometry" | "setGeometry" => Ok(Command::SetGeometry {
            id: id()?,
            x: i32::try_from(integer(
                args,
                "x",
                -i64::from(MAX_COORD),
                i64::from(MAX_COORD),
            )?)
            .map_err(|_| CommandError::InvalidRange("x"))?,
            y: i32::try_from(integer(
                args,
                "y",
                -i64::from(MAX_COORD),
                i64::from(MAX_COORD),
            )?)
            .map_err(|_| CommandError::InvalidRange("y"))?,
            width: unsigned(args, "width", u64::from(MAX_SIZE))?,
            height: unsigned(args, "height", u64::from(MAX_SIZE))?,
            serial: u32::try_from(integer(args, "serial", 0, i64::from(u32::MAX))?)
                .map_err(|_| CommandError::InvalidRange("serial"))?,
        }),
        "set_persisted" | "setPersisted" => Ok(Command::SetPersisted {
            key: string(args, "key", MAX_ID)?,
            value: json_value(args, "value")?,
        }),
        "set_shared" | "setShared" => Ok(Command::SetShared {
            key: string(args, "key", MAX_ID)?,
            value: json_value(args, "value")?,
        }),
        "start_move" | "startMove" => Ok(Command::StartMove {
            id: id()?,
            frame: optional_rect(args, "frame")?,
        }),
        "start_resize" | "startResize" => {
            let edge = string(args, "edge", 16)?;
            if crate::grab::Edge::parse(&edge).is_none() {
                return Err(CommandError::InvalidRange("edge"));
            }
            Ok(Command::StartResize { id: id()?, edge })
        }
        "set_urgent" | "setUrgent" => Ok(Command::SetUrgent {
            id: id()?,
            enabled: boolean(args, "enabled")?,
        }),
        "set_always_on_top" | "setAlwaysOnTop" => Ok(Command::SetAlwaysOnTop {
            id: id()?,
            enabled: boolean(args, "enabled")?,
        }),
        "cycle_focus" | "cycleFocus" | "alt_tab" | "altTab" => {
            let direction = args
                .get("direction")
                .and_then(Value::as_str)
                .unwrap_or("next")
                .to_owned();
            if direction != "next" && direction != "prev" {
                return Err(CommandError::InvalidRange("direction"));
            }
            Ok(Command::CycleFocus { direction })
        }
        "set_permissions" | "setPermissions" => {
            let set = crate::permissions::PermissionSet::from_args(args);
            Ok(Command::SetPermissions {
                launch: set.launch,
                power: set.power,
                lock: set.lock,
            })
        }
        "set_keyboard_capture" | "setKeyboardCapture" | "capture_keyboard" => {
            Ok(Command::SetKeyboardCapture {
                enabled: boolean(args, "enabled")?,
            })
        }
        "search_apps" | "searchApps" => {
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(8)
                .clamp(1, 64) as usize;
            Ok(Command::SearchApps { query, limit })
        }
        other => Err(CommandError::UnknownCommand(other.to_owned())),
    }
}

impl FwState {
    /// Identificador estável de uma janela (o mesmo usado no modelo).
    pub fn surface_id(
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) -> String {
        format!("{:?}", surface.id())
    }

    /// Localiza uma janela mapeada ou minimizada pelo id do modelo.
    pub fn window_by_id(&self, id: &str) -> Option<smithay::desktop::Window> {
        let matches = |window: &smithay::desktop::Window| {
            window
                .toplevel()
                .is_some_and(|toplevel| Self::surface_id(toplevel.wl_surface()) == id)
        };
        self.space
            .elements()
            .find(|window| matches(window))
            .cloned()
            .or_else(|| {
                self.minimized_windows
                    .iter()
                    .find(|(window, _)| matches(window))
                    .map(|(window, _)| window.clone())
            })
    }

    /// Valida e aplica um comando, devolvendo o resultado serializado.
    #[allow(clippy::too_many_lines)]
    pub fn dispatch_command(&mut self, name: &str, args: &Value) -> Result<Value, CommandError> {
        // Checa o nome bruto ANTES do parser: comandos ainda não implementados
        // (ex.: `launch`) também devem ser recusados por permissão.
        if let Some(reason) = self.permissions.check(name, args) {
            return Err(CommandError::PermissionDenied(reason));
        }
        let command = parse_command(name, args)?;
        tracing::debug!("comando {} recebido", command.name());
        if let Command::SetPermissions {
            launch,
            power,
            lock,
        } = &command
        {
            self.permissions = crate::permissions::PermissionSet {
                launch: launch.clone(),
                power: *power,
                lock: *lock,
            };
            return Ok(json!({"permissions": true}));
        }
        if let Command::SetKeyboardCapture { enabled } = &command {
            self.set_keyboard_capture(*enabled);
            return Ok(json!({"keyboard_capture": enabled}));
        }
        if let Command::SearchApps { query, limit } = &command {
            let found = crate::apps::search(&self.app_index, query, *limit);
            return Ok(serde_json::to_value(found).unwrap_or_else(|_| json!([])));
        }
        // Estado persistido não depende de janela: tratado antes da lookup.
        if let Command::SetPersisted { key, value } = &command {
            self.set_persisted(key, value)
                .map_err(|_| CommandError::InvalidRange("persisted"))?;
            return Ok(json!({"persisted": key}));
        }
        if let Command::SetShared { key, value } = &command {
            self.set_shared(key, value)
                .map_err(|_| CommandError::InvalidRange("shared"))?;
            return Ok(json!({"shared": key}));
        }
        if let Command::CycleFocus { direction } = &command {
            let focused = self
                .cycle_focus(direction)
                .ok_or_else(|| CommandError::WindowNotFound("nenhuma janela".to_owned()))?;
            return Ok(json!({"focused": focused}));
        }
        let id = match &command {
            Command::Focus { id }
            | Command::Close { id }
            | Command::Minimize { id, .. }
            | Command::Maximize { id, .. }
            | Command::Fullscreen { id, .. }
            | Command::Move { id, .. }
            | Command::Resize { id, .. }
            | Command::MoveToWorkspace { id, .. }
            | Command::SetGeometry { id, .. }
            | Command::StartMove { id, .. }
            | Command::StartResize { id, .. }
            | Command::SetUrgent { id, .. }
            | Command::SetAlwaysOnTop { id, .. } => id.clone(),
            Command::SetPersisted { key, .. } | Command::SetShared { key, .. } => key.clone(),
            Command::CycleFocus { .. }
            | Command::SetPermissions { .. }
            | Command::SetKeyboardCapture { .. }
            | Command::SearchApps { .. } => String::new(),
        };
        let window = self
            .window_by_id(&id)
            .ok_or_else(|| CommandError::WindowNotFound(id.clone()))?;

        match command {
            Command::Focus { .. } => {
                self.focus_window(&window, SERIAL_COUNTER.next_serial());
                Ok(json!({"focused": id}))
            }
            Command::Close { .. } => {
                let Some(toplevel) = window.toplevel() else {
                    return Err(CommandError::WindowNotFound(id));
                };
                toplevel.send_close();
                Ok(json!({"closed": id}))
            }
            Command::Minimize { enabled, .. } => {
                if enabled {
                    self.minimize_window(&window);
                } else {
                    self.restore_window(&window);
                }
                Ok(json!({"minimized": enabled}))
            }
            Command::Maximize { enabled, .. } => {
                let Some(toplevel) = window.toplevel().cloned() else {
                    return Err(CommandError::WindowNotFound(id));
                };
                self.apply_maximized(&toplevel, enabled);
                Ok(json!({"maximized": enabled}))
            }
            Command::Fullscreen { enabled, .. } => {
                let Some(toplevel) = window.toplevel().cloned() else {
                    return Err(CommandError::WindowNotFound(id));
                };
                self.apply_fullscreen(&toplevel, enabled, false);
                Ok(json!({"fullscreen": enabled}))
            }
            Command::Move { dx, dy, .. } => {
                let location = self
                    .space
                    .element_location(&window)
                    .ok_or(CommandError::WindowNotFound(id))?;
                self.invalidate();
                self.space
                    .map_element(window, (location.x + dx, location.y + dy), true);
                Ok(json!({"moved": [dx, dy]}))
            }
            Command::Resize { width, height, .. } => {
                let toplevel = window
                    .toplevel()
                    .cloned()
                    .ok_or(CommandError::WindowNotFound(id))?;
                let size = (
                    i32::try_from(width).unwrap_or(0),
                    i32::try_from(height).unwrap_or(0),
                )
                    .into();
                toplevel.with_pending_state(|state| {
                    state.size = Some(size);
                    state.bounds = Some(size);
                });
                let serial = toplevel.send_configure();
                self.pending_xdg_resize = Some((toplevel.wl_surface().clone(), serial));
                self.invalidate();
                Ok(json!({"resized": [width, height], "serial": u32::from(serial)}))
            }
            Command::MoveToWorkspace { workspace, .. } => {
                if !self.model.workspaces.contains_key(&workspace) {
                    return Err(CommandError::WorkspaceNotFound(workspace));
                }
                // Workspaces múltiplos são M5-01; aqui apenas validamos e confirmamos.
                Ok(json!({"workspace": workspace}))
            }
            Command::SetGeometry {
                x,
                y,
                width,
                height,
                serial,
                ..
            } => {
                if !self.tx.is_empty() {
                    return Err(CommandError::InvalidRange("pending_geometry"));
                }
                self.tx
                    .push_with_serial(window, (x, y), serial, std::time::Instant::now());
                self.invalidate();
                let _ = width;
                let _ = height;
                Ok(json!({"geometry_pending": serial, "x": x, "y": y}))
            }
            Command::StartMove { frame, .. } => {
                let pointer = self
                    .seat
                    .get_pointer()
                    .map(|pointer| pointer.current_location())
                    .unwrap_or_default();
                self.begin_grab(window.clone(), None, pointer, frame);
                Ok(json!({"grab": "move", "id": id}))
            }
            Command::StartResize { edge, .. } => {
                let parsed =
                    crate::grab::Edge::parse(&edge).ok_or(CommandError::InvalidRange("edge"))?;
                let pointer = self
                    .seat
                    .get_pointer()
                    .map(|pointer| pointer.current_location())
                    .unwrap_or_default();
                self.begin_grab(window.clone(), Some(parsed), pointer, None);
                Ok(json!({"grab": edge, "id": id}))
            }
            Command::SetUrgent { enabled, .. } => {
                if !self.set_urgent(&id, enabled) {
                    return Err(CommandError::WindowNotFound(id));
                }
                Ok(json!({"urgent": enabled}))
            }
            Command::SetAlwaysOnTop { enabled, .. } => {
                if !self.set_always_on_top(&id, enabled) {
                    return Err(CommandError::WindowNotFound(id));
                }
                Ok(json!({"always_on_top": enabled}))
            }
            // Já tratados no início de `dispatch_command` (não dependem de janela).
            Command::SetPersisted { .. }
            | Command::SetShared { .. }
            | Command::CycleFocus { .. }
            | Command::SetPermissions { .. }
            | Command::SetKeyboardCapture { .. }
            | Command::SearchApps { .. } => Ok(json!({})),
        }
    }

    fn minimize_window(&mut self, window: &smithay::desktop::Window) {
        self.invalidate();
        if let Some(location) = self.space.element_location(window) {
            self.space.unmap_elem(window);
            self.minimized_windows.push((window.clone(), location));
        }
    }

    fn restore_window(&mut self, window: &smithay::desktop::Window) {
        self.invalidate();
        if let Some(index) = self
            .minimized_windows
            .iter()
            .position(|(candidate, _)| candidate == window)
        {
            let (_, location) = self.minimized_windows.remove(index);
            self.space.map_element(window.clone(), location, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_focus_and_close() {
        assert_eq!(
            parse_command("focus", &json!({"id": "w1"})),
            Ok(Command::Focus { id: "w1".into() })
        );
        assert_eq!(
            parse_command("close", &json!({"id": "w1"})),
            Ok(Command::Close { id: "w1".into() })
        );
        assert_eq!(
            parse_command("focus", &json!({})),
            Err(CommandError::MissingField("id"))
        );
        assert_eq!(
            parse_command("focus", &json!({"id": ""})),
            Err(CommandError::InvalidRange("id"))
        );
    }

    #[test]
    fn parses_toggle_commands() {
        let args = json!({"id": "w1", "enabled": true});
        assert_eq!(
            parse_command("minimize", &args),
            Ok(Command::Minimize {
                id: "w1".into(),
                enabled: true
            })
        );
        assert_eq!(
            parse_command("maximize", &args),
            Ok(Command::Maximize {
                id: "w1".into(),
                enabled: true
            })
        );
        assert_eq!(
            parse_command("fullscreen", &args),
            Ok(Command::Fullscreen {
                id: "w1".into(),
                enabled: true
            })
        );
        assert_eq!(
            parse_command("minimize", &json!({"id": "w1", "enabled": "yes"})),
            Err(CommandError::InvalidType("enabled"))
        );
    }

    #[test]
    fn parses_move_and_validates_bounds() {
        assert_eq!(
            parse_command("move", &json!({"id": "w1", "dx": 10, "dy": -5})),
            Ok(Command::Move {
                id: "w1".into(),
                dx: 10,
                dy: -5
            })
        );
        assert_eq!(
            parse_command("move", &json!({"id": "w1", "dx": 100_001, "dy": 0})),
            Err(CommandError::InvalidRange("dx"))
        );
    }

    #[test]
    fn parses_resize_and_rejects_zero_or_huge() {
        assert_eq!(
            parse_command("resize", &json!({"id": "w1", "width": 640, "height": 480})),
            Ok(Command::Resize {
                id: "w1".into(),
                width: 640,
                height: 480
            })
        );
        assert_eq!(
            parse_command("resize", &json!({"id": "w1", "width": 0, "height": 10})),
            Err(CommandError::InvalidRange("width"))
        );
        assert_eq!(
            parse_command(
                "resize",
                &json!({"id": "w1", "width": 20_000, "height": 10})
            ),
            Err(CommandError::InvalidRange("width"))
        );
    }

    #[test]
    fn parses_workspace_aliases() {
        let args = json!({"id": "w1", "workspace": "2"});
        let expected = Command::MoveToWorkspace {
            id: "w1".into(),
            workspace: "2".into(),
        };
        assert_eq!(
            parse_command("move_to_workspace", &args),
            Ok(expected.clone())
        );
        assert_eq!(parse_command("moveToWorkspace", &args), Ok(expected));
        assert_eq!(
            parse_command("move_to_workspace", &json!({"id": "w1", "workspace": ""})),
            Err(CommandError::InvalidRange("workspace"))
        );
    }

    #[test]
    fn parses_set_geometry_with_serial() {
        let args = json!({"id": "w1", "x": 10, "y": 20, "width": 800, "height": 600, "serial": 7});
        assert_eq!(
            parse_command("setGeometry", &args),
            Ok(Command::SetGeometry {
                id: "w1".into(),
                x: 10,
                y: 20,
                width: 800,
                height: 600,
                serial: 7,
            })
        );
        assert_eq!(
            parse_command(
                "set_geometry",
                &json!({"id": "w1", "x": 0, "y": 0, "width": 0, "height": 10, "serial": 1})
            ),
            Err(CommandError::InvalidRange("width"))
        );
    }

    #[test]
    fn parses_start_move_with_optional_frame() {
        assert_eq!(
            parse_command("start_move", &json!({"id": "w1"})),
            Ok(Command::StartMove {
                id: "w1".into(),
                frame: None,
            })
        );
        assert_eq!(
            parse_command(
                "startMove",
                &json!({"id": "w1", "frame": {"x": 10, "y": 66, "width": 400, "height": 534}})
            ),
            Ok(Command::StartMove {
                id: "w1".into(),
                frame: Some(crate::grab::Rect {
                    x: 10,
                    y: 66,
                    width: 400,
                    height: 534,
                }),
            })
        );
        assert_eq!(
            parse_command(
                "start_move",
                &json!({"id": "w1", "frame": {"x": 0, "y": 0, "width": 0, "height": 10}})
            ),
            Err(CommandError::InvalidRange("width"))
        );
    }

    #[test]
    fn rejects_unknown_command() {
        assert_eq!(
            parse_command("explode", &json!({})),
            Err(CommandError::UnknownCommand("explode".into()))
        );
    }

    #[test]
    fn command_names_are_canonical() {
        assert_eq!(Command::Focus { id: "w".into() }.name(), "focus");
        assert_eq!(
            Command::MoveToWorkspace {
                id: "w".into(),
                workspace: "1".into()
            }
            .name(),
            "move_to_workspace"
        );
        assert_eq!(
            Command::SetGeometry {
                id: "w".into(),
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                serial: 0
            }
            .name(),
            "set_geometry"
        );
    }

    // Fuzz: conversões de u64 para índices/i64 são intencionais e limitadas.
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    #[test]
    fn fuzz_command_parser_never_panics() {
        let alphabet = b"abcdefghijklmnopqrstuvwxyz_0123456789";
        let mut state = 0x4655_5a5a_u64;
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            state >> 33
        };
        for _ in 0..20_000 {
            let length = (next() % 24) as usize;
            let name: String = (0..length)
                .map(|_| alphabet[(next() % alphabet.len() as u64) as usize] as char)
                .collect();
            let args = json!({
                "id": name.clone(),
                "name": name.clone(),
                "key": name.clone(),
                "edge": name.clone(),
                "direction": name.clone(),
                "enabled": next() % 2 == 0,
                "value": next() % 1000,
                "x": next() as i64 - 1000,
                "dx": next() as i64 - 1000,
                "width": next() % 100_000,
                "serial": next() % 1_000_000,
                "query": name,
            });
            let _ = parse_command(&format!("{name}_x"), &args);
            let _ = parse_command(&name, &args);
        }
    }

    #[test]
    fn parses_permissions() {
        assert_eq!(
            parse_command(
                "set_permissions",
                &json!({"launch": ["foot", "*.desktop"], "power": true, "lock": false})
            ),
            Ok(Command::SetPermissions {
                launch: vec!["foot".into(), "*.desktop".into()],
                power: true,
                lock: false,
            })
        );
    }

    #[test]
    fn parses_focus_policies() {
        assert_eq!(
            parse_command("set_urgent", &json!({"id": "w1", "enabled": true})),
            Ok(Command::SetUrgent {
                id: "w1".into(),
                enabled: true
            })
        );
        assert_eq!(
            parse_command("setAlwaysOnTop", &json!({"id": "w1", "enabled": false})),
            Ok(Command::SetAlwaysOnTop {
                id: "w1".into(),
                enabled: false
            })
        );
        assert_eq!(
            parse_command("alt_tab", &json!({"direction": "prev"})),
            Ok(Command::CycleFocus {
                direction: "prev".into()
            })
        );
        assert_eq!(
            parse_command("cycle_focus", &json!({"direction": "sideways"})),
            Err(CommandError::InvalidRange("direction"))
        );
    }

    #[test]
    fn parses_persisted_and_shared_commands() {
        assert_eq!(
            parse_command("set_persisted", &json!({"key": "theme", "value": "dark"})),
            Ok(Command::SetPersisted {
                key: "theme".into(),
                value: json!("dark")
            })
        );
        assert_eq!(
            parse_command("setShared", &json!({"key": "dnd", "value": true})),
            Ok(Command::SetShared {
                key: "dnd".into(),
                value: json!(true)
            })
        );
        assert_eq!(
            parse_command("set_persisted", &json!({"value": 1})),
            Err(CommandError::MissingField("key"))
        );
    }
}
