//! Fonte calloop que despacha requests Wayland quando o socket do `Display`
//! fica legível (M1-10).
//!
//! Sem isso, o compositor precisava despachar clientes a cada redraw do winit
//! (ou a cada `VBlank` no DRM), o que impedia o estado ocioso de ~0% CPU/GPU.
//! Com esta fonte, os clientes são atendidos somente quando enviam algo; um
//! commit marca a cena como suja (`needs_redraw`) e o backend solicita um frame.

use std::os::fd::AsFd;

use smithay::reexports::{
    calloop::{generic::Generic, Error, Interest, LoopHandle, Mode, PostAction},
    rustix::io::dup,
    wayland_server::Display,
};

use crate::{CalloopData, FwState};

/// Instala o despacho de clientes no event loop.
pub fn install(
    handle: &LoopHandle<'_, CalloopData>,
    display: &Display<FwState>,
) -> Result<(), Error> {
    // Fd duplicado compartilha a mesma fila de eventos do display original.
    let fd = dup(display.as_fd()).map_err(std::io::Error::from)?;
    handle.insert_source(
        Generic::new(fd, Interest::READ, Mode::Level),
        |_, _, data| {
            if let Err(err) = data.display.dispatch_clients(&mut data.state) {
                tracing::error!("dispatch_clients falhou: {err}");
            }
            if let Err(err) = data.display.flush_clients() {
                tracing::error!("flush_clients falhou: {err}");
            }
            Ok(PostAction::Continue)
        },
    )?;
    Ok(())
}
