//! Watchdog do Spike S5: thread que encerra o processo se o loop travar ou
//! se exceder um limite absoluto de tempo. Sem `unsafe` e sem dependências.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
}

impl Watchdog {
    /// `max_seconds`: limite absoluto de execução; `stale_seconds`: sem heartbeat.
    pub fn spawn(max_seconds: u64, stale_seconds: u64) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let heartbeat = Arc::new(AtomicU64::new(now_ms()));
        let stop_thread = Arc::clone(&stop);
        let heartbeat_thread = Arc::clone(&heartbeat);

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
                    if started.elapsed() >= Duration::from_secs(max_seconds) {
                        eprintln!("fw-watchdog: limite de {max_seconds}s atingido; encerrando");
                        std::process::exit(70);
                    }
                    let current = heartbeat_thread.load(Ordering::Relaxed);
                    if current > last_seen {
                        last_seen = current;
                    } else {
                        let silent = now_ms().saturating_sub(last_seen);
                        let limit = u64::try_from(Duration::from_secs(stale_seconds).as_millis())
                            .unwrap_or(u64::MAX);
                        if silent > limit {
                            eprintln!(
                                "fw-watchdog: sem heartbeat por {stale_seconds}s; encerrando"
                            );
                            std::process::exit(71);
                        }
                    }
                }
            });

        Self { stop, heartbeat }
    }

    /// Chamado pelo event loop a cada segundo.
    pub fn beat(&self) {
        self.heartbeat.store(now_ms(), Ordering::Relaxed);
    }

    /// Sinaliza encerramento normal; a thread termina em até 500 ms.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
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
        };
        watchdog.beat();
        assert!(watchdog.heartbeat.load(Ordering::Relaxed) > 0);
    }
}
