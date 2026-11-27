//! Inicialização FFI isolada do backend DRM (único lugar com `unsafe`).
//!
//! # SAFETY
//! Smithay marca `EGLDisplay::new` e `GlesRenderer::new` como `unsafe` porque
//! não pode garantir que o chamador possui um dispositivo GBM/contexto EGL
//! válido e que a inicialização ocorre na thread correta. Aqui essas condições
//! são garantidas pelo chamador `fw-compositor::drm`, que cria o `GbmDevice` a
//! partir de um `DrmDeviceFd` com DRM master adquirido via libseat e mantém
//! ambos vivos enquanto o renderer é usado.

#![allow(unsafe_code)]

use std::error::Error;

use smithay::backend::{
    allocator::gbm::GbmDevice,
    drm::DrmDeviceFd,
    egl::{context::EGLContext, EGLDisplay},
    renderer::gles::GlesRenderer,
};

/// Cria o display EGL e o renderer GLES sobre um `GbmDevice` válido.
pub fn init_renderer(
    gbm: GbmDevice<DrmDeviceFd>,
) -> Result<(EGLDisplay, GlesRenderer), Box<dyn Error>> {
    // SAFETY: `gbm` é movido para cá e o displayresultante é devolvido ao
    // chamador, que o mantém vivo antes do renderer (ordem de drop correta).
    let display = unsafe { EGLDisplay::new(gbm)? };
    let context = EGLContext::new(&display)?;
    // SAFETY: `context` foi criado acima a partir de `display`, que segue vivo.
    let renderer = unsafe { GlesRenderer::new(context)? };
    Ok((display, renderer))
}
