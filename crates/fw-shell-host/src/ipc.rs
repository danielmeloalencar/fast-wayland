//! Ponte IPC do shell host (M3-01).
//!
//! Conecta ao socket do compositor, decodifica frames com `fw-ipc` e entrega
//! cada mensagem ao JS via `window.__fwReceive`. As mensagens do JS chegam
//! pelo handler `window.webkit.messageHandlers.fw` e voltam como frames.

use std::{
    cell::RefCell,
    error::Error,
    io::{ErrorKind, Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    rc::{Rc, Weak},
};

use fw_ipc::{Codec, Message, Region};
use gtk4::glib::{source::SourceId, ControlFlow, IOCondition};
use webkit6::{prelude::*, WebView};

/// Script injetado antes da página (bypassa CSP, sem rede).
pub const BOOTSTRAP_JS: &str = r#"
(() => {
  window.__fwPending = new Map();
  window.__fwNextId = 1;
  window.__fwMessages = [];
  window.__fwReceive = (message) => {
    // A página pode ainda não ter registrado o listener; guardamos para replay.
    window.__fwMessages.push(message);
    document.dispatchEvent(new CustomEvent("fw-message", { detail: message }));
    if (message.type === "command_result") {
      const pending = window.__fwPending.get(message.id);
      if (pending) {
        window.__fwPending.delete(message.id);
        if (message.ok) pending.resolve(message.result);
        else pending.reject(new Error(JSON.stringify(message.result)));
      }
    }
  };
  window.__fwReplay = () => {
    for (const message of window.__fwMessages) {
      document.dispatchEvent(new CustomEvent("fw-message", { detail: message }));
    }
  };
  window.fw = {
    post(message) { window.webkit.messageHandlers.fw.postMessage(JSON.stringify(message)); },
    command(name, args = {}) {
      return new Promise((resolve, reject) => {
        const id = window.__fwNextId++;
        window.__fwPending.set(id, { resolve, reject });
        this.post({ type: "command", id, name, args });
      });
    },
    holes(output, regions) { this.post({ type: "holes", output, regions }); },
    ack(serial) { this.post({ type: "ack", serial }); }
  };
})();
"#;

/// Callback que aplica as regiões visíveis ao `input_region` do output.
type HolesHandler = Box<dyn Fn(&[Region])>;

/// Conexão IPC associada a um `WebView` (um por output).
pub struct ShellBridge {
    stream: UnixStream,
    codec: Codec,
    webview: WebView,
    source: Option<SourceId>,
    /// Aplicação da input region no window do output (ADR-004).
    on_holes: Option<HolesHandler>,
    /// Mensagens recebidas antes da página registrar o bridge.
    pending_js: Vec<String>,
    ready: bool,
}

impl ShellBridge {
    pub fn connect(webview: &WebView) -> Result<Rc<RefCell<Self>>, Box<dyn Error>> {
        let path = std::env::var("FW_IPC_SOCKET")
            .map_err(|_| "FW_IPC_SOCKET não definido (compositor não iniciou a ponte?)")?;
        let stream = UnixStream::connect(path)?;
        stream.set_nonblocking(true)?;
        let bridge = Rc::new(RefCell::new(Self {
            stream,
            codec: Codec::new(),
            webview: webview.clone(),
            source: None,
            on_holes: None,
            pending_js: Vec::new(),
            ready: false,
        }));
        let weak = Rc::downgrade(&bridge);
        let fd = bridge.borrow().stream.as_raw_fd();
        let source = gtk4::glib::unix_fd_add_local(fd, IOCondition::IN, move |_, _| {
            let Some(bridge) = weak.upgrade() else {
                return ControlFlow::Break;
            };
            bridge.borrow_mut().pump();
            ControlFlow::Continue
        });
        bridge.borrow_mut().source = Some(source);
        bridge.borrow_mut().send(&Message::Hello {
            version: 1,
            client: "fw-shell-host".to_owned(),
        })?;
        tracing::info!("IPC: shell conectado ao compositor");
        Ok(bridge)
    }

    /// Registra o callback que aplica as regiões visíveis ao `input_region`.
    pub fn set_holes_handler(&mut self, handler: impl Fn(&[Region]) + 'static) {
        self.on_holes = Some(Box::new(handler));
    }

    /// A página avisa que já registrou os listeners; descarrega o buffer.
    pub fn mark_ready(&mut self) {
        self.ready = true;
        let count = self.pending_js.len();
        let pending = std::mem::take(&mut self.pending_js);
        for json in pending {
            self.eval_js(&json);
        }
        tracing::info!("bridge JS pronto: {count} mensagem(ns) repassada(s)");
    }

    /// Envia uma mensagem do JS para o compositor.
    pub fn send(&mut self, message: &Message) -> Result<(), Box<dyn Error>> {
        let frame = Codec::new().encode(message)?;
        match self.stream.write_all(&frame) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                tracing::warn!("IPC: socket cheio, mensagem descartada");
                Ok(())
            }
            Err(err) => Err(err.into()),
        }
    }

    fn pump(&mut self) {
        let mut buffer = [0u8; 16 * 1024];
        loop {
            match self.stream.read(&mut buffer) {
                Ok(0) => {
                    tracing::warn!("IPC: compositor fechou a conexão");
                    break;
                }
                Ok(count) => {
                    if let Err(err) = self.codec.push(&buffer[..count]) {
                        tracing::warn!("IPC: frame inválido do compositor: {err}");
                        break;
                    }
                    loop {
                        match self.codec.decode_next() {
                            Ok(Some(message)) => {
                                tracing::debug!("IPC: mensagem {message:?}");
                                if let Message::Holes { regions, .. } = &message {
                                    if let Some(handler) = &self.on_holes {
                                        handler(regions);
                                    }
                                }
                                self.deliver(&message);
                            }
                            Ok(None) => break,
                            Err(err) => {
                                tracing::warn!("IPC: mensagem inválida: {err}");
                                break;
                            }
                        }
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => {
                    tracing::warn!("IPC: leitura falhou: {err}");
                    break;
                }
            }
        }
    }

    fn deliver(&mut self, message: &Message) {
        let json = serde_json::to_string(message).unwrap_or_else(|_| "null".to_owned());
        if !self.ready {
            self.pending_js.push(json);
            return;
        }
        self.eval_js(&json);
    }

    fn eval_js(&self, json: &str) {
        let script = format!("window.__fwReceive && window.__fwReceive({json});");
        self.webview.evaluate_javascript(
            &script,
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            |result| {
                if let Err(err) = result {
                    tracing::warn!("bridge JS falhou: {err}");
                }
            },
        );
    }
}

impl Drop for ShellBridge {
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
}

/// Handle fraco usado pelo callback do `WebKit` (evita ciclo forte).
pub type BridgeRef = Weak<RefCell<ShellBridge>>;

/// Converte o valor do script message em mensagem validada pelo protocolo.
pub fn parse_from_js(value: &webkit6::javascriptcore::Value) -> Option<Message> {
    let text = value.to_str();
    match serde_json::from_str::<Message>(&text) {
        Ok(message) => Some(message),
        Err(err) => {
            tracing::warn!("JS enviou mensagem inválida ({err}): {text}");
            None
        }
    }
}
