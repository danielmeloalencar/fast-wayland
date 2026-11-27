//! `fw-ipc` — protocolo v1 entre o compositor Rust e o shell host.
//!
//! O canal físico é um socket Unix `SOCK_SEQPACKET` privado (ADR-001/§6 do
//! ARCHITECTURE). Esta crate define somente o **formato**: mensagens JSON
//! versionadas com framing de 4 bytes de comprimento (big-endian) e uma
//! negociação de versão simples. A integração com o `WebKit` fica em M3/M4.
//!
//! Nenhuma dependência de runtime, `unsafe` ou I/O assíncrona: tudo é
//! sincrono e testável com `Cursor`.

mod codec;
#[cfg(test)]
mod export;
mod message;

pub use codec::{read_frame, write_frame, Codec};
pub use message::{
    negotiate, Message, PatchOp, Region, SlicePatch, MAX_FRAME_BYTES, MIN_VERSION, PROTOCOL_VERSION,
};

use std::fmt;

/// Erros do protocolo IPC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcError {
    /// Frame maior que `MAX_FRAME_BYTES`.
    FrameTooLarge(usize),
    /// JSON inválido ou mensagem desconhecida.
    InvalidJson(String),
    /// A versão oferecida pelo cliente é mais antiga que a mínima suportada.
    UnsupportedVersion(u32),
    /// Fim de stream no meio de um frame.
    UnexpectedEof,
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FrameTooLarge(size) => write!(f, "frame de {size} bytes excede o limite"),
            Self::InvalidJson(message) => write!(f, "JSON inválido: {message}"),
            Self::UnsupportedVersion(version) => write!(f, "versão {version} não suportada"),
            Self::UnexpectedEof => f.write_str("fim de stream no meio de um frame"),
        }
    }
}

impl std::error::Error for IpcError {}
