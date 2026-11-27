//! Crash handler do compositor (M1-09): registra panic via `tracing` e
//! transforma o unwind do loop num código de saída determinístico (72), em vez
//! de deixar o processo morrer sem diagnóstico.
//!
//! A estabilidade do shell-host é tratada em M3-02; aqui protegemos apenas o
//! compositor, que é a autoridade do estado.

use std::{
    panic::{self, AssertUnwindSafe},
    sync::atomic::{AtomicBool, Ordering},
};

/// Código de saída quando o compositor sofreu panic.
pub const EXIT_PANIC: u8 = 72;

static PANICKED: AtomicBool = AtomicBool::new(false);

/// Instala o hook uma vez no início do `main`.
pub fn install() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        PANICKED.store(true, Ordering::SeqCst);
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("panic sem mensagem");
        let location = info
            .location()
            .map_or("<sem local>".to_owned(), ToString::to_string);
        tracing::error!("panic no compositor em {location}: {message}");
        previous(info);
    }));
}

/// Executa uma closure capturando panic. Devolve `None` se houve unwind.
pub fn run<T>(operation: impl FnOnce() -> T) -> Option<T> {
    panic::catch_unwind(AssertUnwindSafe(operation)).ok()
}

/// `EXIT_PANIC` se houve panic, senão 0.
pub fn exit_code() -> u8 {
    if PANICKED.load(Ordering::SeqCst) {
        EXIT_PANIC
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_code_is_zero_without_panic() {
        assert_eq!(exit_code(), 0);
    }

    #[test]
    fn run_returns_value_on_success() {
        assert_eq!(run(|| 21 + 21), Some(42));
    }

    #[test]
    fn catching_a_panic_does_not_install_the_global_hook() {
        // Não Instalamos o hook global neste teste para não interferir nos outros.
        assert_eq!(run(|| -> u8 { panic!("teste") }), None);
    }
}
