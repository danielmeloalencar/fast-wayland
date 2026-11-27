//! Modelo de estado do desktop no compositor (M2-03).
//!
//! O compositor é a autoridade do estado. Este módulo descreve o estado
//! observável pelo shell (windows, workspaces, outputs e urgência) e calcula
//! patches por slice usando os tipos compartilhados de `fw-ipc`. A transmissão
//! pelo socket fica em M2-04/M3-01.

use std::collections::BTreeMap;

use fw_ipc::{PatchOp, SlicePatch};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

pub const SLICE_WINDOWS: &str = "windows";
pub const SLICE_WORKSPACES: &str = "workspaces";
pub const SLICE_OUTPUTS: &str = "outputs";
pub const SLICE_URGENCY: &str = "urgency";

/// Geometria lógica de uma janela/output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Estado observável de uma janela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct WindowState {
    pub id: String,
    pub app_id: String,
    pub title: String,
    pub geometry: Geometry,
    pub workspace_id: String,
    pub focused: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    /// `server` = o shell desenha a moldura; `client` = app com CSD.
    pub decorations: String,
}

/// Estado de um workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceState {
    pub id: String,
    pub name: String,
    pub output: String,
    pub active: bool,
}

/// Estado de um output (escala em porcentagem para evitar `f64` no diff).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputState {
    pub name: String,
    pub geometry: Geometry,
    pub scale_percent: u32,
}

/// Estado completo do desktop, indexado por chave estável em cada slice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DesktopState {
    pub windows: BTreeMap<String, WindowState>,
    pub workspaces: BTreeMap<String, WorkspaceState>,
    pub outputs: BTreeMap<String, OutputState>,
    pub urgency: BTreeMap<String, bool>,
}

/// Erro ao aplicar um patch com chave/slice desconhecidos ou payload inválido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    UnknownSlice(String),
    InvalidPayload(String),
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownSlice(slice) => write!(f, "slice desconhecido: {slice}"),
            Self::InvalidPayload(message) => write!(f, "payload inválido: {message}"),
        }
    }
}

impl std::error::Error for ModelError {}

fn diff_map<T: Serialize + PartialEq>(
    old: &BTreeMap<String, T>,
    new: &BTreeMap<String, T>,
    slice: &str,
    out: &mut Vec<SlicePatch>,
) {
    for (key, value) in old {
        match new.get(key) {
            None => out.push(SlicePatch {
                slice: slice.to_owned(),
                op: PatchOp::Remove,
                key: key.clone(),
                value: serde_json::Value::Null,
            }),
            Some(new_value) if new_value != value => out.push(SlicePatch {
                slice: slice.to_owned(),
                op: PatchOp::Set,
                key: key.clone(),
                value: serde_json::to_value(new_value).unwrap_or(serde_json::Value::Null),
            }),
            _ => {}
        }
    }
    for (key, value) in new {
        if !old.contains_key(key) {
            out.push(SlicePatch {
                slice: slice.to_owned(),
                op: PatchOp::Set,
                key: key.clone(),
                value: serde_json::to_value(value).unwrap_or(serde_json::Value::Null),
            });
        }
    }
}

fn apply_map<T: DeserializeOwned>(
    map: &mut BTreeMap<String, T>,
    patch: &SlicePatch,
) -> Result<(), ModelError> {
    match patch.op {
        PatchOp::Remove => {
            map.remove(&patch.key);
            Ok(())
        }
        PatchOp::Set => {
            let value = serde_json::from_value(patch.value.clone())
                .map_err(|err| ModelError::InvalidPayload(err.to_string()))?;
            map.insert(patch.key.clone(), value);
            Ok(())
        }
    }
}

impl DesktopState {
    /// Calcula patches que transformam `self` em `other`.
    pub fn diff(&self, other: &Self) -> Vec<SlicePatch> {
        let mut patches = Vec::new();
        diff_map(&self.windows, &other.windows, SLICE_WINDOWS, &mut patches);
        diff_map(
            &self.workspaces,
            &other.workspaces,
            SLICE_WORKSPACES,
            &mut patches,
        );
        diff_map(&self.outputs, &other.outputs, SLICE_OUTPUTS, &mut patches);
        diff_map(&self.urgency, &other.urgency, SLICE_URGENCY, &mut patches);
        patches
    }

    /// Aplica um patch por slice (simétrico de `diff`).
    pub fn apply_patch(&mut self, patch: &SlicePatch) -> Result<(), ModelError> {
        match patch.slice.as_str() {
            SLICE_WINDOWS => apply_map(&mut self.windows, patch),
            SLICE_WORKSPACES => apply_map(&mut self.workspaces, patch),
            SLICE_OUTPUTS => apply_map(&mut self.outputs, patch),
            SLICE_URGENCY => apply_map(&mut self.urgency, patch),
            other => Err(ModelError::UnknownSlice(other.to_owned())),
        }
    }

    /// Serializa o estado inteiro para um `snapshot`.
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn window(id: &str, title: &str, x: i32) -> WindowState {
        WindowState {
            id: id.to_owned(),
            app_id: "org.example.Test".to_owned(),
            title: title.to_owned(),
            geometry: Geometry {
                x,
                y: 10,
                width: 800,
                height: 600,
            },
            workspace_id: "1".to_owned(),
            focused: false,
            minimized: false,
            maximized: false,
            fullscreen: false,
            decorations: "server".to_owned(),
        }
    }

    fn output() -> OutputState {
        OutputState {
            name: "DP-1".to_owned(),
            geometry: Geometry {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            scale_percent: 150,
        }
    }

    fn workspace() -> WorkspaceState {
        WorkspaceState {
            id: "1".to_owned(),
            name: "Um".to_owned(),
            output: "DP-1".to_owned(),
            active: true,
        }
    }

    fn roundtrip(old: &DesktopState, new: &DesktopState) {
        let patches = old.diff(new);
        let mut applied = old.clone();
        for patch in &patches {
            applied.apply_patch(patch).expect("apply_patch");
        }
        assert_eq!(&applied, new);
    }

    #[test]
    fn identical_states_produce_no_patches() {
        let state = DesktopState::default();
        assert!(state.diff(&state.clone()).is_empty());
        let mut state = state;
        state.windows.insert("a".into(), window("a", "A", 0));
        assert!(state.diff(&state.clone()).is_empty());
    }

    #[test]
    fn detects_added_removed_and_modified_windows() {
        let mut old = DesktopState::default();
        old.windows.insert("a".into(), window("a", "A", 0));
        old.windows.insert("b".into(), window("b", "B", 100));

        let mut new = old.clone();
        new.windows.remove("a");
        new.windows.get_mut("b").expect("b").geometry.x = 250;
        new.windows.insert("c".into(), window("c", "C", 300));

        let patches = old.diff(&new);
        assert_eq!(patches.len(), 3);
        assert!(patches.iter().any(|patch| {
            patch.slice == SLICE_WINDOWS && patch.key == "a" && patch.op == PatchOp::Remove
        }));
        assert!(patches
            .iter()
            .any(|patch| patch.key == "b" && patch.op == PatchOp::Set));
        assert!(patches
            .iter()
            .any(|patch| patch.key == "c" && patch.op == PatchOp::Set));
        roundtrip(&old, &new);
    }

    #[test]
    fn detects_workspace_output_and_urgency_changes() {
        let mut old = DesktopState::default();
        old.workspaces.insert("1".into(), workspace());
        old.outputs.insert("DP-1".into(), output());
        old.urgency.insert("w1".into(), false);

        let mut new = old.clone();
        new.workspaces.get_mut("1").expect("workspace").name = "Dois".into();
        new.outputs.get_mut("DP-1").expect("output").scale_percent = 200;
        new.urgency.insert("w1".into(), true);

        let patches = old.diff(&new);
        assert_eq!(patches.len(), 3);
        assert!(patches.iter().any(|p| p.slice == SLICE_WORKSPACES));
        assert!(patches.iter().any(|p| p.slice == SLICE_OUTPUTS));
        assert!(patches.iter().any(|p| p.slice == SLICE_URGENCY));
        roundtrip(&old, &new);
    }

    #[test]
    fn rejects_unknown_slice_and_bad_payload() {
        let mut state = DesktopState::default();
        let unknown = SlicePatch {
            slice: "future_slice".into(),
            op: PatchOp::Set,
            key: "x".into(),
            value: json!({}),
        };
        assert!(matches!(
            state.apply_patch(&unknown),
            Err(ModelError::UnknownSlice(_))
        ));

        let bad = SlicePatch {
            slice: SLICE_WINDOWS.into(),
            op: PatchOp::Set,
            key: "x".into(),
            value: json!({"not": "a window"}),
        };
        assert!(matches!(
            state.apply_patch(&bad),
            Err(ModelError::InvalidPayload(_))
        ));
    }

    #[test]
    fn snapshot_contains_all_slices() {
        let mut state = DesktopState::default();
        state.windows.insert("a".into(), window("a", "A", 0));
        state.workspaces.insert("1".into(), workspace());
        state.outputs.insert("DP-1".into(), output());
        state.urgency.insert("a".into(), true);
        let snapshot = state.snapshot();
        for slice in [
            SLICE_WINDOWS,
            SLICE_WORKSPACES,
            SLICE_OUTPUTS,
            SLICE_URGENCY,
        ] {
            assert!(snapshot.get(slice).is_some(), "falta slice {slice}");
        }
    }
}
