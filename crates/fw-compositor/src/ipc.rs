//! Ponte IPC compositor ↔ shell host (M3-01).
//!
//! Thread própria: aceita conexões no socket Unix, decodifica frames com o
//! mesmo codec do `fw-ipc` e entrega mensagens ao event loop por um channel.
//! Um `mpsc` na direção contrária leva frames de volta aos shells conectados.
//! O compositor nunca é bloqueado por um shell travado: a thread usa
//! nonblocking I/O e um timeout curto.

use std::{
    io::{ErrorKind, Read, Write},
    os::unix::net::UnixListener,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

use fw_ipc::{Codec, Message};
use smithay::reexports::calloop::{channel, Error};

/// Eventos da thread IPC para o event loop do compositor.
#[derive(Debug)]
pub enum IpcIn {
    Connected(u64),
    Disconnected(u64),
    Message(u64, Message),
}

/// Caminho do socket: `FW_IPC_SOCKET` ou `$XDG_RUNTIME_DIR/fast-wayland-ipc.sock`.
pub fn socket_path() -> PathBuf {
    if let Ok(path) = std::env::var("FW_IPC_SOCKET") {
        return PathBuf::from(path);
    }
    let dir = std::env::var("XDG_RUNTIME_DIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    dir.join("fast-wayland-ipc.sock")
}

/// Codifica uma mensagem com o framing do protocolo v1.
pub fn frame(message: &Message) -> Result<Vec<u8>, fw_ipc::IpcError> {
    Codec::new().encode(message)
}

/// Inicia a thread do servidor IPC. Devolve o caminho e o canal de saída.
pub fn spawn(incoming: channel::Sender<IpcIn>) -> Result<(PathBuf, Sender<Vec<u8>>), Error> {
    spawn_at(socket_path(), incoming)
}

fn spawn_at(
    socket: PathBuf,
    incoming: channel::Sender<IpcIn>,
) -> Result<(PathBuf, Sender<Vec<u8>>), Error> {
    // Socket deixado por uma sessão anterior não pode impedir o reinício.
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    let (outgoing, receiver) = mpsc::channel::<Vec<u8>>();
    thread::Builder::new()
        .name("fw-ipc".to_owned())
        .spawn(move || run(listener, incoming, receiver))?;
    Ok((socket, outgoing))
}

// Os handles são movidos para a thread da qual `run` é o corpo; mantê-los por
// valor deixa a lifetime da thread explícita e evita referências entre threads.
#[allow(clippy::needless_pass_by_value)]
fn run(listener: UnixListener, incoming: channel::Sender<IpcIn>, outgoing: Receiver<Vec<u8>>) {
    let mut clients: Vec<(u64, std::os::unix::net::UnixStream, Codec)> = Vec::new();
    let mut next_id = 1u64;
    let mut buffer = [0u8; 16 * 1024];

    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Err(err) = stream.set_nonblocking(true) {
                    tracing::warn!("IPC: falha ao configurar cliente: {err}");
                    continue;
                }
                let id = next_id;
                next_id += 1;
                clients.push((id, stream, Codec::new()));
                tracing::info!("IPC: shell conectado (id {id})");
                if incoming.send(IpcIn::Connected(id)).is_err() {
                    return; // event loop encerrado
                }
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {}
            Err(err) => tracing::warn!("IPC: accept falhou: {err}"),
        }

        // Saída: broadcast para todos os shells (por enquanto um por output).
        while let Ok(bytes) = outgoing.try_recv() {
            for (_, stream, _) in &mut clients {
                if let Err(err) = stream.write_all(&bytes) {
                    if err.kind() != ErrorKind::WouldBlock {
                        tracing::warn!("IPC: falha ao escrever para shell: {err}");
                    }
                }
            }
        }

        let mut dead = Vec::new();
        for (id, stream, codec) in &mut clients {
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) => {
                        dead.push(*id);
                        break;
                    }
                    Ok(n) => {
                        if let Err(err) = codec.push(&buffer[..n]) {
                            tracing::warn!("IPC: frame muito grande do cliente {id}: {err}");
                            dead.push(*id);
                            break;
                        }
                        loop {
                            match codec.decode_next() {
                                Ok(Some(message)) => {
                                    if incoming.send(IpcIn::Message(*id, message)).is_err() {
                                        return;
                                    }
                                }
                                Ok(None) => break,
                                Err(err) => {
                                    tracing::warn!("IPC: mensagem inválida do cliente {id}: {err}");
                                    dead.push(*id);
                                    break;
                                }
                            }
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                    Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                    Err(err) => {
                        tracing::warn!("IPC: leitura falhou (cliente {id}): {err}");
                        dead.push(*id);
                        break;
                    }
                }
            }
        }
        if !dead.is_empty() {
            clients.retain(|(id, _, _)| !dead.contains(id));
            for id in dead {
                tracing::info!("IPC: shell desconectado (id {id})");
                let _ = incoming.send(IpcIn::Disconnected(id));
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Read,
        os::unix::net::UnixStream,
        sync::{Arc, Mutex},
    };

    use smithay::reexports::calloop::{channel, EventLoop};

    use super::*;

    #[test]
    fn frames_match_the_protocol() {
        let message = Message::Event {
            name: "keybind".to_owned(),
            data: serde_json::json!({"n": 3}),
        };
        let bytes = frame(&message).expect("encode");
        let length = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        assert_eq!(length, bytes.len() - 4);
        let mut codec = Codec::new();
        codec.push(&bytes).expect("push");
        assert_eq!(codec.decode_next().expect("decode"), Some(message));
    }

    fn read_message(stream: &mut UnixStream, codec: &mut Codec) -> Message {
        let mut buffer = [0u8; 4096];
        loop {
            // Podem chegar vários frames numa única leitura.
            if let Some(message) = codec.decode_next().expect("decode") {
                return message;
            }
            match stream.read(&mut buffer) {
                Ok(0) => panic!("socket IPC fechado pelo compositor"),
                Ok(count) => {
                    codec.push(&buffer[..count]).expect("push");
                    if let Some(message) = codec.decode_next().expect("decode") {
                        return message;
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(err) => panic!("leitura IPC falhou: {err}"),
            }
        }
    }

    // Teste de integração da ponte: setup do channel + event loop é longo.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn handshake_snapshot_and_command_over_the_socket() {
        let socket = std::env::temp_dir().join(format!(
            "fw-ipc-test-{}-{}.sock",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let (sender, receiver) = channel::channel::<IpcIn>();
        let (path, outgoing) = spawn_at(socket, sender).expect("spawn");
        thread::spawn(move || {
            let mut event_loop = EventLoop::<()>::try_new().expect("loop");
            let out = Arc::new(Mutex::new(outgoing));
            let bridge_out = Arc::clone(&out);
            event_loop
                .handle()
                .insert_source(receiver, move |event, (), ()| {
                    if let channel::Event::Msg(message) = event {
                        match message {
                            IpcIn::Connected(_) => {
                                let frame = frame(&Message::Snapshot {
                                    state: serde_json::json!({"windows": {}}),
                                })
                                .expect("frame");
                                let _ = bridge_out.lock().map(|lock| lock.send(frame));
                            }
                            IpcIn::Message(_, Message::Hello { version, .. }) => {
                                let frame = frame(&Message::HelloOk { version }).expect("frame");
                                let _ = bridge_out.lock().map(|lock| lock.send(frame));
                            }
                            IpcIn::Message(_, Message::Command { id, .. }) => {
                                let frame = frame(&Message::CommandResult {
                                    id,
                                    ok: true,
                                    result: serde_json::json!({"ok": true}),
                                })
                                .expect("frame");
                                let _ = bridge_out.lock().map(|lock| lock.send(frame));
                            }
                            _ => {}
                        }
                    }
                })
                .expect("insert");
            loop {
                let _ = event_loop.run(Some(Duration::from_millis(10)), &mut (), |()| {});
            }
        });

        let mut stream = UnixStream::connect(&path).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_millis(1000)))
            .expect("timeout");
        let mut codec = Codec::new();
        stream
            .write_all(
                &frame(&Message::Hello {
                    version: 2,
                    client: "unit-test".to_owned(),
                })
                .expect("frame"),
            )
            .expect("write hello");
        // O snapshot é enviado ao conectar e pode chegar antes do hello_ok.
        let mut snapshot = false;
        let mut hello_ok = None;
        for _ in 0..4 {
            match read_message(&mut stream, &mut codec) {
                Message::HelloOk { version } => {
                    hello_ok = Some(version);
                    break;
                }
                Message::Snapshot { .. } => snapshot = true,
                other => panic!("mensagem inesperada no handshake: {other:?}"),
            }
        }
        assert_eq!(hello_ok, Some(2));
        assert!(snapshot, "snapshot deve ser enviado ao conectar");
        stream
            .write_all(
                &frame(&Message::Command {
                    id: 7,
                    name: "focus".to_owned(),
                    args: serde_json::json!({"id": "w1"}),
                })
                .expect("frame"),
            )
            .expect("write command");
        let mut result = None;
        for _ in 0..4 {
            if let Message::CommandResult {
                id,
                ok,
                result: value,
            } = read_message(&mut stream, &mut codec)
            {
                result = Some((id, ok, value));
                break;
            }
        }
        assert_eq!(result, Some((7, true, serde_json::json!({"ok": true}))));
        let _ = std::fs::remove_file(&path);
    }
}
