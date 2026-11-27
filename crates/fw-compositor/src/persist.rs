//! Estado `persisted`/`shared` do compositor (M2-06).
//!
//! O compositor é a autoridade: grava em `$XDG_STATE_HOME/fast-wayland/state.json`
//! de forma atômica (tmp + rename) e transmite mudanças a todos os shells.
//! Chaves e valores são limitados para evitar arquivos descontrolados vindos do JS.

use std::{collections::BTreeMap, fs, io::ErrorKind, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Tamanho máximo de uma chave e do JSON serializado de um valor.
pub const MAX_KEY: usize = 128;
pub const MAX_VALUE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersistError {
    InvalidKey(String),
    InvalidValue(String),
    Io(String),
}

impl std::fmt::Display for PersistError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidKey(key) => write!(f, "chave inválida: {key}"),
            Self::InvalidValue(message) => write!(f, "valor inválido: {message}"),
            Self::Io(message) => write!(f, "falha de I/O: {message}"),
        }
    }
}

impl std::error::Error for PersistError {}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PersistedState {
    pub persisted: BTreeMap<String, Value>,
    pub shared: BTreeMap<String, Value>,
}

pub fn validate_key(key: &str) -> Result<(), PersistError> {
    if key.is_empty() || key.len() > MAX_KEY {
        return Err(PersistError::InvalidKey(key.to_owned()));
    }
    Ok(())
}

pub fn validate_value(value: &Value) -> Result<(), PersistError> {
    let encoded =
        serde_json::to_string(value).map_err(|err| PersistError::InvalidValue(err.to_string()))?;
    if encoded.len() > MAX_VALUE_BYTES {
        return Err(PersistError::InvalidValue(format!(
            "{} bytes excedem {MAX_VALUE_BYTES}",
            encoded.len()
        )));
    }
    Ok(())
}

/// Caminho padrão do arquivo de estado (respeita `XDG_STATE_HOME`).
pub fn state_path() -> PathBuf {
    let base = std::env::var("XDG_STATE_HOME").map_or_else(
        |_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned());
            PathBuf::from(home).join(".local/state")
        },
        PathBuf::from,
    );
    base.join("fast-wayland/state.json")
}

/// Carrega um arquivo; ausência/corrompimento vira estado vazio (nunca erro fatal).
pub fn load_from(path: &std::path::Path) -> PersistedState {
    let Ok(bytes) = fs::read(path) else {
        return PersistedState::default();
    };
    match serde_json::from_slice::<PersistedState>(&bytes) {
        Ok(mut state) => {
            state
                .persisted
                .retain(|key, value| validate_key(key).is_ok() && validate_value(value).is_ok());
            state
                .shared
                .retain(|key, value| validate_key(key).is_ok() && validate_value(value).is_ok());
            state
        }
        Err(err) => {
            tracing::warn!("estado persistido inválido em {}: {err}", path.display());
            PersistedState::default()
        }
    }
}

/// Escrita atômica: grava num arquivo temporário e renomeia.
pub fn save_to(path: &std::path::Path, state: &PersistedState) -> Result<(), PersistError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| PersistError::Io(err.to_string()))?;
    }
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|err| PersistError::InvalidValue(err.to_string()))?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, &bytes).map_err(|err| PersistError::Io(err.to_string()))?;
    match fs::rename(&temporary, path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::WouldBlock => Err(PersistError::Io(err.to_string())),
        Err(err) => {
            let _ = fs::remove_file(&temporary);
            Err(PersistError::Io(err.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_keys_and_values() {
        assert!(validate_key("theme").is_ok());
        assert!(validate_key("").is_err());
        assert!(validate_key(&"x".repeat(MAX_KEY + 1)).is_err());
        assert!(validate_value(&json!({"a": 1})).is_ok());
        assert!(validate_value(&json!("x".repeat(MAX_VALUE_BYTES + 1))).is_err());
    }

    #[test]
    fn roundtrip_survives_a_new_load() {
        let path = std::env::temp_dir().join(format!(
            "fw-persist-test-{}-{}.json",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let state = PersistedState {
            persisted: BTreeMap::from([("theme".to_owned(), json!("dark"))]),
            shared: BTreeMap::from([("dnd".to_owned(), json!(true))]),
        };
        save_to(&path, &state).expect("save");
        assert_eq!(load_from(&path), state);
        // Sobrevive a "crash": um novo load lê o arquivo gravado.
        assert_eq!(load_from(&path).persisted["theme"], json!("dark"));
        let _ = fs::remove_file(&path);
    }
}
