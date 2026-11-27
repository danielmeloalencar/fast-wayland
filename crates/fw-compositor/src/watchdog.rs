//! Watchdog do compositor: thread que encerra o processo se o loop travar ou
//! se exceder um limite absoluto de tempo. Sem `unsafe` e sem dependências
//! além do `calloop` reexportado pelo Smithay.
//!
//! O watchdog **pede** o encerramento do loop via `LoopSignal` em vez de chamar
//! `std::process::exit` na thread: isso permite que o compositor solte DRM/VT e
//! o seat antes de sair, preservando o código de erro (M1-09).

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use smithay::reexports::calloop::LoopSignal;

/// Código usado quando o limite absoluto de execução é atingido.
pub const EXIT_TIMEOUT: u8 = 70;
/// Código usado quando o heartbeat para (loop travado).
pub const EXIT_STALE: u8 = 71;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Vigia o heartbeat do event loop. Deve ser usado antes de assumir DRM/KMS.
pub struct Watchdog {
    stop: Arc<AtomicBool>,
    heartbeat: Arc<AtomicU64>,
    exit_code: Arc<AtomicU8>,
}

impl Watchdog {
    /// `max_seconds`: limite absoluto de execução; `stale_seconds`: sem heartbeat.
    /// Sinaliza o loop e deixa o `main` decidir o código de saída após a limpeza
    /// dos recursos (M1-09).
    pub fn spawn_with_signal(max_seconds: u64, stale_seconds: u64, signal: LoopSignal) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let heartbeat = Arc::new(AtomicU64::new(now_ms()));
        let exit_code = Arc::new(AtomicU8::new(0));
        let stop_thread = Arc::clone(&stop);
        let heartbeat_thread = Arc::clone(&heartbeat);
        let exit_thread = Arc::clone(&exit_code);

        let _ = thread::Builder::new()
            .name("fw-watchdog".to_owned())
            .spawn(move || {
                let started = Instant::now();
                let mut last_seen = heartbeat_thread.load(Ordering::Relaxed);
                loop {
                    if stop_thread.load(Ordering::Relaxed) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(500));
                    let (code, reason) = if started.elapsed() >= Duration::from_secs(max_seconds) {
                        (EXIT_TIMEOUT, format!("limite de {max_seconds}s atingido"))
                    } else {
                        let current = heartbeat_thread.load(Ordering::Relaxed);
                        if current > last_seen {
                            last_seen = current;
                            continue;
                        }
                        let silent = now_ms().saturating_sub(last_seen);
                        let limit = u64::try_from(Duration::from_secs(stale_seconds).as_millis())
                            .unwrap_or(u64::MAX);
                        if silent > limit {
                            (EXIT_STALE, format!("sem heartbeat por {stale_seconds}s"))
                        } else {
                            continue;
                        }
                    };
                    tracing::error!("fw-watchdog: {reason}; encerrando (código {code})");
                    exit_thread.store(code, Ordering::SeqCst);
                    signal.stop();
                    break;
                }
            });

        Self {
            stop,
            heartbeat,
            exit_code,
        }
    }

    /// Chamado pelo event loop a cada segundo.
    pub fn beat(&self) {
        self.heartbeat.store(now_ms(), Ordering::Relaxed);
    }

    /// Sinaliza encerramento normal; a thread termina em até 500 ms.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Código de erro definido pelo watchdog, ou 0 para encerramento normal.
    pub fn exit_code(&self) -> u8 {
        self.exit_code.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_is_nonzero() {
        assert!(now_ms() > 0);
    }

    #[test]
    fn stop_without_spawn_is_harmless() {
        let watchdog = Watchdog {
            stop: Arc::new(AtomicBool::new(false)),
            heartbeat: Arc::new(AtomicU64::new(0)),
            exit_code: Arc::new(AtomicU8::new(0)),
        };
        watchdog.beat();
        assert!(watchdog.heartbeat.load(Ordering::Relaxed) > 0);
        assert_eq!(watchdog.exit_code(), 0);
        watchdog.stop();
    }

    #[test]
    fn exit_codes_are_stable() {
        assert_eq!(EXIT_TIMEOUT, 70);
        assert_eq!(EXIT_STALE, 71);
    }
}
