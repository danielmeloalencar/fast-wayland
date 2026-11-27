//! Framing ecodec de mensagens: 4 bytes de comprimento + JSON UTF-8.

use std::io::{Read, Write};

use serde::Serialize;

use crate::{IpcError, Message, MAX_FRAME_BYTES};

/// Codifica uma mensagem com prefixo de comprimento big-endian.
pub fn write_frame<W: Write>(writer: &mut W, message: &Message) -> Result<(), IpcError> {
    let payload =
        serde_json::to_vec(message).map_err(|err| IpcError::InvalidJson(err.to_string()))?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge(payload.len()));
    }
    let len = u32::try_from(payload.len()).map_err(|_| IpcError::FrameTooLarge(payload.len()))?;
    writer
        .write_all(&len.to_be_bytes())
        .map_err(|err| IpcError::InvalidJson(err.to_string()))?;
    writer
        .write_all(&payload)
        .map_err(|err| IpcError::InvalidJson(err.to_string()))
}

/// Lê exatamente um frame de um stream (útil em testes e transportes sync).
pub fn read_frame<R: Read>(reader: &mut R) -> Result<Message, IpcError> {
    let mut len = [0_u8; 4];
    reader
        .read_exact(&mut len)
        .map_err(|_| IpcError::UnexpectedEof)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge(len));
    }
    let mut payload = vec![0_u8; len];
    reader
        .read_exact(&mut payload)
        .map_err(|_| IpcError::UnexpectedEof)?;
    parse(&payload)
}

fn parse(payload: &[u8]) -> Result<Message, IpcError> {
    serde_json::from_slice(payload).map_err(|err| IpcError::InvalidJson(err.to_string()))
}

/// Decodificador incremental para streams que chegam em pedaços.
#[derive(Debug, Default)]
pub struct Codec {
    buffer: Vec<u8>,
}

impl Codec {
    pub fn new() -> Self {
        Self::default()
    }

    /// Codifica uma mensagem para envio (mesmo framing de `write_frame`).
    pub fn encode<T: Serialize>(&self, message: &T) -> Result<Vec<u8>, IpcError> {
        let payload =
            serde_json::to_vec(message).map_err(|err| IpcError::InvalidJson(err.to_string()))?;
        if payload.len() > MAX_FRAME_BYTES {
            return Err(IpcError::FrameTooLarge(payload.len()));
        }
        let len =
            u32::try_from(payload.len()).map_err(|_| IpcError::FrameTooLarge(payload.len()))?;
        let mut out = Vec::with_capacity(payload.len() + 4);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&payload);
        Ok(out)
    }

    /// Acumula bytes recebidos, validando o limite do frame anunciado.
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), IpcError> {
        if self.buffer.len() + bytes.len() > MAX_FRAME_BYTES + 4 {
            return Err(IpcError::FrameTooLarge(self.buffer.len() + bytes.len()));
        }
        if self.buffer.len() < 4 {
            let need = 4 - self.buffer.len();
            let take = need.min(bytes.len());
            self.buffer.extend_from_slice(&bytes[..take]);
            if self.buffer.len() == 4 {
                let len = u32::from_be_bytes([
                    self.buffer[0],
                    self.buffer[1],
                    self.buffer[2],
                    self.buffer[3],
                ]) as usize;
                if len > MAX_FRAME_BYTES {
                    return Err(IpcError::FrameTooLarge(len));
                }
            }
            if take < bytes.len() {
                self.buffer.extend_from_slice(&bytes[take..]);
            }
        } else {
            self.buffer.extend_from_slice(bytes);
        }
        Ok(())
    }

    /// Devolve a próxima mensagem completa, ou `None` se o frame está incompleto.
    pub fn decode_next(&mut self) -> Result<Option<Message>, IpcError> {
        if self.buffer.len() < 4 {
            return Ok(None);
        }
        let len = u32::from_be_bytes([
            self.buffer[0],
            self.buffer[1],
            self.buffer[2],
            self.buffer[3],
        ]) as usize;
        if self.buffer.len() < 4 + len {
            return Ok(None);
        }
        let payload = self.buffer[4..4 + len].to_vec();
        self.buffer.drain(..4 + len);
        parse(&payload).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{negotiate, PatchOp, Region, SlicePatch, PROTOCOL_VERSION};
    use serde_json::json;

    fn all_messages() -> Vec<Message> {
        vec![
            Message::Hello {
                version: PROTOCOL_VERSION,
                client: "fw-shell-host".into(),
            },
            Message::HelloOk { version: 1 },
            Message::Snapshot {
                state: json!({"windows": [], "session": {"locked": false}}),
            },
            Message::Patch {
                patches: vec![SlicePatch {
                    slice: "windows".into(),
                    op: PatchOp::Set,
                    key: "42".into(),
                    value: json!({"title": "foot"}),
                }],
            },
            Message::Command {
                id: 7,
                name: "focus".into(),
                args: json!({"id": 42}),
            },
            Message::CommandResult {
                id: 7,
                ok: true,
                result: json!({"applied": true}),
            },
            Message::Event {
                name: "hotplug".into(),
                data: json!({"output": "DP-1"}),
            },
            Message::Holes {
                output: "DP-1".into(),
                regions: vec![Region {
                    x: 0,
                    y: 0,
                    width: 800,
                    height: 30,
                }],
            },
            Message::Ack { serial: 99 },
        ]
    }

    #[test]
    fn roundtrip_every_message() {
        for message in all_messages() {
            let mut cursor = std::io::Cursor::new(Vec::new());
            write_frame(&mut cursor, &message).unwrap();
            cursor.set_position(0);
            assert_eq!(read_frame(&mut cursor).unwrap(), message);
        }
    }

    #[test]
    fn handshake_roundtrip() {
        let version = negotiate(PROTOCOL_VERSION).unwrap();
        let hello = Message::Hello {
            version,
            client: "js".into(),
        };
        let mut codec = Codec::new();
        let bytes = codec.encode(&hello).unwrap();
        codec.push(&bytes).unwrap();
        assert_eq!(codec.decode_next().unwrap(), Some(hello));
    }

    #[test]
    fn handles_partial_and_batched_frames() {
        let mut codec = Codec::new();
        let first = codec.encode(&Message::Ack { serial: 1 }).unwrap();
        let second = codec.encode(&Message::Ack { serial: 2 }).unwrap();
        let mut stream = Vec::new();
        stream.extend_from_slice(&first);
        stream.extend_from_slice(&second);

        codec.push(&stream[..3]).unwrap();
        assert!(codec.decode_next().unwrap().is_none());
        codec.push(&stream[3..first.len() + 2]).unwrap();
        assert_eq!(
            codec.decode_next().unwrap(),
            Some(Message::Ack { serial: 1 })
        );
        assert!(codec.decode_next().unwrap().is_none());
        codec.push(&stream[first.len() + 2..]).unwrap();
        assert_eq!(
            codec.decode_next().unwrap(),
            Some(Message::Ack { serial: 2 })
        );
        assert!(codec.decode_next().unwrap().is_none());
    }

    #[test]
    fn rejects_oversized_frames() {
        let mut codec = Codec::new();
        let announced = u32::try_from(MAX_FRAME_BYTES + 1).unwrap_or(u32::MAX);
        assert_eq!(
            codec.push(&announced.to_be_bytes()),
            Err(IpcError::FrameTooLarge(MAX_FRAME_BYTES + 1))
        );
    }

    #[test]
    fn unknown_fields_are_ignored_but_unknown_type_is_error() {
        let payload = br#"{"type":"ack","serial":3,"future_field":true}"#;
        let mut codec = Codec::new();
        codec
            .push(&u32::try_from(payload.len()).unwrap_or(0).to_be_bytes())
            .unwrap();
        codec.push(payload).unwrap();
        assert_eq!(
            codec.decode_next().unwrap(),
            Some(Message::Ack { serial: 3 })
        );

        let unknown = br#"{"type":"future_v2","serial":3}"#;
        assert!(matches!(parse(unknown), Err(IpcError::InvalidJson(_))));
    }

    #[test]
    fn truncated_stream_reports_eof() {
        let mut cursor = std::io::Cursor::new(vec![0, 0, 0, 8, b'{']);
        assert_eq!(read_frame(&mut cursor), Err(IpcError::UnexpectedEof));
    }
}
