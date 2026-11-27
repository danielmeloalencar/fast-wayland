//! Mensagens do protocolo v1 e negociação de versão.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Versão atual do protocolo.
pub const PROTOCOL_VERSION: u32 = 1;
/// Versão mínima aceita pelo compositor.
pub const MIN_VERSION: u32 = 1;
/// Limite de um frame (evita alocação descontrolada vinda do shell).
pub const MAX_FRAME_BYTES: usize = 1 << 20; // 1 MiB

/// Região de input/opacidade em coordenadas lógicas do output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export_to = "packages/core/src/generated/Region.ts")]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Operação de um patch por slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "packages/core/src/generated/PatchOp.ts")]
pub enum PatchOp {
    Set,
    Remove,
}

/// Um diff de um slice do estado (`windows`, `outputs`, `session`, …).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export_to = "packages/core/src/generated/SlicePatch.ts")]
pub struct SlicePatch {
    pub slice: String,
    pub op: PatchOp,
    /// Chave do item dentro do slice (vazia para substituir o slice inteiro).
    pub key: String,
    #[ts(type = "unknown")]
    pub value: serde_json::Value,
}

/// Mensagem trocada entre compositor e shell host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export_to = "packages/core/src/generated/Message.ts")]
pub enum Message {
    /// Primeira mensagem do cliente: versão desejada e identificação.
    Hello { version: u32, client: String },
    /// Resposta do compositor com a versão escolhida.
    HelloOk { version: u32 },
    /// Estado completo de um slice (ou do desktop inteiro).
    Snapshot {
        #[ts(type = "unknown")]
        state: serde_json::Value,
    },
    /// Patches incrementais por slice.
    Patch { patches: Vec<SlicePatch> },
    /// Comando JS → Rust, com id para correlação.
    Command {
        id: u64,
        name: String,
        #[ts(type = "unknown")]
        args: serde_json::Value,
    },
    /// Resultado de um comando, Rust → JS.
    CommandResult {
        id: u64,
        ok: bool,
        #[ts(type = "unknown")]
        result: serde_json::Value,
    },
    /// Evento do compositor (grab, keybind, hotplug, …).
    Event {
        name: String,
        #[ts(type = "unknown")]
        data: serde_json::Value,
    },
    /// Regiões de input/opacidade do shell por output (ADR-004).
    Holes {
        output: String,
        regions: Vec<Region>,
    },
    /// Confirmação de uma transação de geometria (ADR-003).
    Ack { serial: u64 },
}

/// Escolhe a versão da sessão: a menor entre a oferecida e a atual.
///
/// Clientes mais antigos que `MIN_VERSION` são recusados; clientes mais novos
/// usam a versão atual (o comportamento "mais antigo" é backward compatible).
pub fn negotiate(client_version: u32) -> Result<u32, crate::IpcError> {
    if client_version < MIN_VERSION {
        return Err(crate::IpcError::UnsupportedVersion(client_version));
    }
    Ok(client_version.min(PROTOCOL_VERSION))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiates_current_and_older_versions() {
        assert_eq!(negotiate(PROTOCOL_VERSION), Ok(1));
        assert_eq!(negotiate(2), Ok(1)); // cliente "do futuro" cai para v1
        assert_eq!(
            negotiate(PROTOCOL_VERSION - 1),
            Err(crate::IpcError::UnsupportedVersion(0))
        );
    }

    #[test]
    fn message_tag_is_snake_case() {
        let json = serde_json::to_value(Message::Ack { serial: 7 }).unwrap();
        assert_eq!(json["type"], "ack");
        assert_eq!(json["serial"], 7);
    }
}
