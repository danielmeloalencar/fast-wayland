//! Supervisor do `fw-shell-host` (M3-02).
//!
//! O host é um cliente privilegiado separado (ADR-001). Se ele sair ou travar,
//! o compositor relança apenas esse processo — as janelas dos outros clientes
//! continuam vivas. A monitoria usa `try_wait` num timer calloop (sem SIGCHLD).

use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use smithay::reexports::calloop::{
    timer::{TimeoutAction, Timer},
    LoopHandle,
};

use crate::CalloopData;

/// Atraso antes de relançar: 200 ms, 400 ms, ... até 1 s.
pub fn restart_delay(restarts: u32) -> Duration {
    let millis = 200u64.saturating_mul(1u64 << restarts.min(3));
    Duration::from_millis(millis.min(1000))
}

pub struct ShellSupervisor {
    program: String,
    child: Option<Child>,
    restart_at: Option<Instant>,
    launched_at: Option<Instant>,
    restarts: u32,
    last_activity: Option<Instant>,
    hang_after: Duration,
}

impl ShellSupervisor {
    pub fn new(program: String, hang_after: Duration) -> Self {
        Self {
            program,
            child: None,
            restart_at: None,
            launched_at: None,
            restarts: 0,
            last_activity: None,
            hang_after,
        }
    }

    /// Lança o host uma vez (no início ou após falha).
    pub fn launch(&mut self) {
        match Command::new(&self.program).stdin(Stdio::null()).spawn() {
            Ok(child) => {
                self.child = Some(child);
                self.restart_at = None;
                self.launched_at = Some(Instant::now());
                tracing::info!(
                    "shell host iniciado: {} (pid {:?})",
                    self.program,
                    self.child.as_ref().map(std::process::Child::id)
                );
            }
            Err(err) => {
                tracing::error!("falha ao iniciar shell host {}: {err}", self.program);
                self.restart_at = Some(Instant::now() + restart_delay(self.restarts));
            }
        }
    }

    /// Chamado pelo timer. `activity` é o último IPC recebido do shell.
    pub fn tick(&mut self, activity: Option<Instant>) {
        self.last_activity = activity;

        let exited = self
            .child
            .as_mut()
            .and_then(|child| match child.try_wait() {
                Ok(Some(status)) => Some(Some(status)),
                Ok(None) => None,
                Err(err) => {
                    tracing::warn!("try_wait do shell host falhou: {err}");
                    Some(None)
                }
            });
        if let Some(status) = exited {
            self.child = None;
            self.restarts += 1;
            if let Some(status) = status {
                tracing::warn!(
                    "shell host encerrou ({status}); reiniciando em {:?}",
                    restart_delay(self.restarts)
                );
            } else {
                tracing::warn!(
                    "shell host encerrou; reiniciando em {:?}",
                    restart_delay(self.restarts)
                );
            }
            self.restart_at = Some(Instant::now() + restart_delay(self.restarts));
            return;
        }

        // Hang: processo vivo, mas sem mensagens IPC por muito tempo.
        if let (Some(child), Some(activity)) = (self.child.as_mut(), self.last_activity) {
            if activity.elapsed() > self.hang_after {
                tracing::warn!(
                    "shell host sem heartbeat há {:?}; reiniciando",
                    activity.elapsed()
                );
                let _ = child.kill();
                self.child = None;
                self.restarts += 1;
                self.restart_at = Some(Instant::now() + restart_delay(self.restarts));
                return;
            }
        }

        if self.restart_at.is_some_and(|at| Instant::now() >= at) {
            // Se o processo ficou vivo por >5 s, zera o backoff.
            if self
                .launched_at
                .is_some_and(|at| at.elapsed() > Duration::from_secs(5))
            {
                self.restarts = 0;
            }
            self.launch();
        }
    }
}

/// Instala o timer de monitoria no event loop.
pub fn install(
    handle: &LoopHandle<'_, CalloopData>,
    mut supervisor: ShellSupervisor,
) -> Result<(), smithay::reexports::calloop::Error> {
    let timer = Timer::from_duration(Duration::from_millis(200));
    handle.insert_source(timer, move |_, (), data: &mut CalloopData| {
        supervisor.tick(data.state.last_ipc_activity);
        TimeoutAction::ToDuration(Duration::from_millis(200))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_cresce_e_tem_teto() {
        assert_eq!(restart_delay(0), Duration::from_millis(200));
        assert_eq!(restart_delay(1), Duration::from_millis(400));
        assert_eq!(restart_delay(2), Duration::from_millis(800));
        assert_eq!(restart_delay(3), Duration::from_millis(1000));
        assert_eq!(restart_delay(99), Duration::from_millis(1000));
    }
}
