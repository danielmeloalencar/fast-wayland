//! Protocolos de renderização (M1-07): dmabuf, viewporter, presentation-time,
//! escala fracionária e single-pixel-buffer.

use std::time::Duration;

use smithay::{
    backend::allocator::{dmabuf::Dmabuf, Buffer, Format, Fourcc, Modifier},
    delegate_dmabuf, delegate_fractional_scale, delegate_presentation,
    delegate_single_pixel_buffer, delegate_viewporter,
    output::Output,
    reexports::{
        rustix::time::{clock_gettime, ClockId},
        wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind,
        wayland_server::protocol::wl_surface::WlSurface,
    },
    wayland::{
        compositor::with_states,
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        fractional_scale::{with_fractional_scale, FractionalScaleHandler},
        presentation::{PresentationFeedbackCachedState, Refresh},
    },
};

use crate::FwState;

impl DmabufHandler for FwState {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: Dmabuf,
        notifier: ImportNotifier,
    ) {
        // A textura é importada sob demanda pelo renderer do backend
        // (`ImportAll` nos elementos de superfície). Aqui apenas validamos o
        // protocolo e avisamos o cliente de que o buffer foi aceito.
        tracing::debug!("dmabuf aceito: {}x{}", dmabuf.width(), dmabuf.height());
        if let Err(err) = notifier.successful::<FwState>() {
            tracing::warn!("falha ao notificar dmabuf: {err}");
        }
    }
}

delegate_dmabuf!(FwState);

impl FractionalScaleHandler for FwState {}
delegate_fractional_scale!(FwState);
delegate_viewporter!(FwState);
delegate_presentation!(FwState);
delegate_single_pixel_buffer!(FwState);

/// Formatos oferecidos aos clientes (linear, os dois mais comuns).
pub fn dmabuf_formats() -> Vec<Format> {
    [Fourcc::Argb8888, Fourcc::Xrgb8888]
        .into_iter()
        .map(|code| Format {
            code,
            modifier: Modifier::Linear,
        })
        .collect()
}

/// Aplica a escala preferida do output a uma superfície (`wp_fractional_scale`).
pub fn set_preferred_scale(states: &smithay::wayland::compositor::SurfaceData, scale: f64) {
    with_fractional_scale(states, |state| state.set_preferred_scale(scale));
}

/// Notifica os callbacks de `wp_presentation` após a apresentação do frame.
pub fn present_frames(output: &Output, surfaces: impl IntoIterator<Item = WlSurface>, seq: u64) {
    let refresh = output.current_mode().map_or(Refresh::Unknown, |mode| {
        // `Mode::refresh` está em mHz: período em segundos = 1000 / mHz.
        Refresh::fixed(Duration::from_secs_f64(1000.0 / f64::from(mode.refresh)))
    });
    let now = clock_gettime(ClockId::Monotonic);
    let time = Duration::new(
        u64::try_from(now.tv_sec).unwrap_or(0),
        u32::try_from(now.tv_nsec).unwrap_or(0),
    );

    for surface in surfaces {
        let callbacks = with_states(&surface, |states| {
            std::mem::take(
                &mut states
                    .cached_state
                    .get::<PresentationFeedbackCachedState>()
                    .current()
                    .callbacks,
            )
        });
        for feedback in callbacks {
            feedback.presented(output, time, refresh, seq, Kind::Vsync);
        }
    }
}
