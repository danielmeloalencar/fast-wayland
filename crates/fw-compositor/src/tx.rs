//! Fila de transações de geometria (ADR-003) — lógica pura, sem Smithay.
//!
//! Regras:
//! 1. `push` registra uma posição absoluta (a mais nova vence).
//! 2. O JS confirma com `ack(serial)` depois de pintar (ack cumulativo).
//! 3. Uma entrada só é aplicada quando foi confirmada e o plano do shell fez
//!    ao menos um commit depois do ack, ou o timeout expirou.
//! 4. Várias transações podem estar em voo para não limitar o arrasto a 1/RTT.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// Espera máxima por um commit do shell após o ack (cerca de 1,5 quadro a 60 Hz).
pub const COMMIT_TIMEOUT: Duration = Duration::from_millis(24);
/// Transações em voo por vez. Precisa cobrir uma rajada de eventos de ponteiro
/// durante o RTT de dois rAF + IPC: 128 posições equivalem a 128 ms a 1000 Hz.
/// Com apenas 6, mouses de alta taxa descartavam o serial antes do ack chegar.
pub const MAX_IN_FLIGHT: usize = 128;

#[derive(Debug, Clone, Copy)]
struct Ack {
    /// Quantidade de commits do shell vistos quando o ack chegou.
    commit_floor: u64,
    at: Instant,
}

#[derive(Debug)]
struct Entry<W> {
    window: W,
    location: (i32, i32),
    serial: u32,
    requested_at: Instant,
    ack: Option<Ack>,
}

/// Transação pronta para ser aplicada ao `Space`.
#[derive(Debug, PartialEq, Eq)]
pub struct Applied<W> {
    pub window: W,
    pub location: (i32, i32),
    pub serial: u32,
    pub latency: Duration,
}

#[derive(Debug)]
pub struct TxQueue<W> {
    next_serial: u32,
    entries: VecDeque<Entry<W>>,
    shell_commits: u64,
}

impl<W> Default for TxQueue<W> {
    fn default() -> Self {
        Self {
            next_serial: 0,
            entries: VecDeque::new(),
            shell_commits: 0,
        }
    }
}

impl<W: Clone + PartialEq> TxQueue<W> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Serial da transação mais nova ainda em voo.
    pub fn newest_serial(&self) -> Option<u32> {
        self.entries.back().map(|entry| entry.serial)
    }

    /// Registra uma posição com serial gerado pelo compositor.
    pub fn push(&mut self, window: W, location: (i32, i32), now: Instant) -> u32 {
        let serial = self.next_serial;
        self.push_with_serial(window, location, serial, now);
        serial
    }

    /// Registra uma transação cujo serial pertence ao protocolo JS.
    pub fn push_with_serial(&mut self, window: W, location: (i32, i32), serial: u32, now: Instant) {
        if self.entries.len() >= MAX_IN_FLIGHT {
            self.entries.pop_front();
        }
        self.next_serial = serial.wrapping_add(1);
        self.entries.push_back(Entry {
            window,
            location,
            serial,
            requested_at: now,
            ack: None,
        });
    }

    /// Ack cumulativo: confirma `serial` e todas as anteriores ainda sem ack.
    pub fn ack(&mut self, serial: u32, now: Instant) -> bool {
        let found = self.entries.iter().any(|entry| entry.serial == serial);
        if !found {
            return false;
        }
        let floor = self.shell_commits;
        for entry in &mut self.entries {
            let older_or_equal = serial.wrapping_sub(entry.serial) < u32::MAX / 2;
            if older_or_equal && entry.ack.is_none() {
                entry.ack = Some(Ack {
                    commit_floor: floor,
                    at: now,
                });
            }
        }
        true
    }

    /// Chamado a cada `wl_surface.commit` do plano do shell.
    pub fn note_shell_commit(&mut self) {
        self.shell_commits = self.shell_commits.wrapping_add(1);
    }

    /// Confirma tudo e o torna elegível imediatamente (fim de arrasto).
    pub fn force_ready(&mut self, now: Instant) {
        let at = now.checked_sub(COMMIT_TIMEOUT).unwrap_or(now);
        for entry in &mut self.entries {
            entry.ack = Some(Ack {
                commit_floor: u64::MAX,
                at,
            });
        }
    }

    /// Remove as transações prontas; por janela, só a mais nova pronta é aplicada.
    pub fn take_ready(&mut self, now: Instant) -> Vec<Applied<W>> {
        let commits = self.shell_commits;
        let entries = std::mem::take(&mut self.entries);
        let mut resolved: Vec<W> = Vec::new();
        let mut keep_rev: Vec<Entry<W>> = Vec::new();
        let mut applied_rev: Vec<Applied<W>> = Vec::new();
        for entry in entries.into_iter().rev() {
            if resolved.contains(&entry.window) {
                continue;
            }
            let ready = entry.ack.is_some_and(|ack| {
                commits > ack.commit_floor
                    || now.saturating_duration_since(ack.at) >= COMMIT_TIMEOUT
            });
            if ready {
                resolved.push(entry.window.clone());
                applied_rev.push(Applied {
                    window: entry.window,
                    location: entry.location,
                    serial: entry.serial,
                    latency: now.saturating_duration_since(entry.requested_at),
                });
            } else {
                keep_rev.push(entry);
            }
        }
        keep_rev.reverse();
        applied_rev.reverse();
        self.entries = keep_rev.into();
        applied_rev
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> Instant {
        Instant::now()
    }

    #[test]
    fn not_applied_before_ack() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        q.push(1, (10, 10), now);
        q.note_shell_commit();
        assert!(q.take_ready(now).is_empty());
    }

    #[test]
    fn needs_a_commit_after_the_ack() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        let serial = q.push(1, (10, 10), now);
        q.note_shell_commit(); // Commit anterior ao ack não autoriza a aplicação.
        assert!(q.ack(serial, now));
        assert!(q.take_ready(now).is_empty(), "sem commit novo nem timeout");
        q.note_shell_commit();
        let applied = q.take_ready(now);
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].location, (10, 10));
    }

    #[test]
    fn idle_shell_falls_back_to_timeout() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        let serial = q.push(1, (5, 5), now);
        q.ack(serial, now);
        let later = now + COMMIT_TIMEOUT;
        assert_eq!(q.take_ready(later).len(), 1);
    }

    #[test]
    fn newest_ready_wins_and_older_are_superseded() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        q.push(1, (1, 1), now);
        q.push(1, (2, 2), now);
        let last = q.push(1, (3, 3), now);
        assert!(q.ack(last, now));
        q.note_shell_commit();
        let applied = q.take_ready(now);
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].location, (3, 3));
        assert!(q.is_empty());
    }

    #[test]
    fn newer_unacked_entries_stay_in_flight() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        let a = q.push(1, (1, 1), now);
        q.push(1, (2, 2), now);
        q.ack(a, now);
        q.note_shell_commit();
        let applied = q.take_ready(now);
        assert_eq!(applied[0].location, (1, 1));
        assert!(!q.is_empty());
    }

    #[test]
    fn delayed_ack_survives_pointer_event_burst() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        let mut serials = Vec::new();
        for i in 0..20 {
            serials.push(q.push(1, (i, i), now));
        }
        // O WebKit pintou a posição 12, mas o compositor já recebeu mais
        // movimentos. Com 6 entradas esse ack chegava como serial desconhecido.
        assert!(q.ack(serials[12], now));
        q.note_shell_commit();
        let applied = q.take_ready(now);
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].location, (12, 12));
        assert_eq!(q.len(), 7);
    }

    #[test]
    fn external_serial_is_preserved() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        q.push_with_serial(1, (8, 9), 42, now);
        assert_eq!(q.newest_serial(), Some(42));
        assert!(q.ack(42, now));
        q.note_shell_commit();
        assert_eq!(q.take_ready(now)[0].serial, 42);
    }

    #[test]
    fn unknown_serial_is_rejected() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        assert!(!q.ack(7, now));
    }

    #[test]
    fn queue_is_bounded() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        let total = u32::try_from(MAX_IN_FLIGHT + 20).unwrap();
        for _ in 0..total {
            q.push(1, (0, 0), now);
        }
        assert_eq!(q.len(), MAX_IN_FLIGHT);
        assert_eq!(q.newest_serial(), Some(total - 1));
    }

    #[test]
    fn force_ready_flushes_everything() {
        let now = t0();
        let mut q = TxQueue::<u8>::new();
        q.push(1, (9, 9), now);
        q.force_ready(now);
        assert_eq!(q.take_ready(now)[0].location, (9, 9));
    }
}
