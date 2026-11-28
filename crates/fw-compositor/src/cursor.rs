//! Cursor do seat: tema Xcursor, elementos de renderização e hotspots.
//!
//! `CursorImageStatus::Surface` vem de `wl_pointer.set_cursor` (Smithay resolve);
//! `CursorImageStatus::Named` vem de `wp_cursor_shape_v1` e precisa ser resolvido
//! aqui: o Smithay 0.7 não carrega temas, apenas fornece o nome Xcursor.

use std::{collections::HashMap, fs, time::Duration};

use smithay::desktop::utils::send_frames_surface_tree;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                render_elements,
                surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
                texture::TextureRenderElement,
                Kind,
            },
            ImportAll, ImportMem, Renderer,
        },
    },
    input::pointer::{CursorIcon, CursorImageStatus, CursorImageSurfaceData},
    output::Output,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Physical, Point, Rectangle, Transform},
    wayland::compositor::with_states,
};

render_elements! {
    /// Elementos desenhados acima das janelas (cursor do ponteiro).
    pub CursorRenderElement<R> where R: ImportAll + ImportMem;
    Surface = WaylandSurfaceRenderElement<R>,
    Named = MemoryRenderBufferRenderElement<R>,
    DragProxy = TextureRenderElement<R::TextureId>,
}

/// Imagem de cursor carregada do tema e pronta para importar como textura.
struct LoadedCursor {
    buffer: MemoryRenderBuffer,
    hotspot: Point<i32, Logical>,
}

/// Tema Xcursor com cache por nome (um buffer por `CursorIcon` usado).
pub struct CursorTheme {
    theme: xcursor::CursorTheme,
    size: u32,
    cache: HashMap<String, Option<LoadedCursor>>,
}

impl CursorTheme {
    pub fn new(name: &str, size: u32) -> Self {
        Self {
            theme: xcursor::CursorTheme::load(name),
            size,
            cache: HashMap::new(),
        }
    }

    /// Índice da imagem com tamanho mais próximo do pretendido.
    fn nearest(images: &[xcursor::parser::Image], size: u32) -> Option<usize> {
        images
            .iter()
            .enumerate()
            .min_by_key(|(_, image)| image.size.abs_diff(size))
            .map(|(index, _)| index)
    }

    fn load(&self, icon_name: &str) -> Option<LoadedCursor> {
        let path = self.theme.load_icon(icon_name)?;
        let bytes = fs::read(path).ok()?;
        let images = xcursor::parser::parse_xcursor(&bytes)?;
        let image = &images[Self::nearest(&images, self.size)?];
        let (width, height) = (
            i32::try_from(image.width).ok()?,
            i32::try_from(image.height).ok()?,
        );
        if width <= 0 || height <= 0 {
            return None;
        }
        // xcursor `pixels_rgba` = R,G,B,A; Smithay Abgr8888 = GL_RGBA (ver gles/format.rs).
        let buffer = MemoryRenderBuffer::from_slice(
            &image.pixels_rgba,
            Fourcc::Abgr8888,
            (width, height),
            1,
            Transform::Normal,
            None,
        );
        Some(LoadedCursor {
            buffer,
            hotspot: (
                i32::try_from(image.xhot).unwrap_or(0),
                i32::try_from(image.yhot).unwrap_or(0),
            )
                .into(),
        })
    }

    fn buffer(&mut self, icon: CursorIcon) -> Option<&LoadedCursor> {
        let name = icon.name();
        if !self.cache.contains_key(name) {
            let loaded = self.load(name);
            if loaded.is_some() {
                tracing::info!("cursor {:?} carregado do tema ({}px)", icon, self.size);
            } else {
                tracing::debug!("cursor {:?} não encontrado no tema", icon);
            }
            self.cache.insert(name.to_owned(), loaded);
        }
        self.cache.get(name).and_then(Option::as_ref)
    }
}

/// Elementos do cursor para um output, em coordenadas físicas relativas ao output.
#[allow(clippy::cast_possible_truncation)] // arredondamento explícito de posição de ponteiro
pub fn cursor_elements<R: Renderer + ImportAll + ImportMem>(
    renderer: &mut R,
    theme: &mut CursorTheme,
    image: &CursorImageStatus,
    pointer: Point<f64, Logical>,
    output_geometry: Rectangle<i32, Logical>,
    scale: f64,
) -> Vec<CursorRenderElement<R>>
where
    R::TextureId: Send + Clone + 'static,
{
    let position = pointer - output_geometry.loc.to_f64();
    match image {
        CursorImageStatus::Hidden => Vec::new(),
        CursorImageStatus::Surface(surface) => {
            let hotspot = with_states(surface, |states| {
                states
                    .data_map
                    .get::<CursorImageSurfaceData>()
                    .and_then(|data| data.lock().ok().map(|guard| guard.hotspot))
            })
            .unwrap_or_default();
            let position = position - hotspot.to_f64();
            let location: Point<i32, Physical> =
                (position.x.round() as i32, position.y.round() as i32).into();
            render_elements_from_surface_tree::<R, CursorRenderElement<R>>(
                renderer,
                surface,
                location,
                scale,
                1.0,
                Kind::Cursor,
            )
        }
        CursorImageStatus::Named(icon) => {
            let Some(cursor) = theme.buffer(*icon) else {
                return Vec::new();
            };
            let location: Point<f64, Physical> =
                (position - cursor.hotspot.to_f64()).to_physical(scale);
            match MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                location,
                &cursor.buffer,
                Some(1.0),
                None,
                None,
                Kind::Cursor,
            ) {
                Ok(element) => vec![CursorRenderElement::Named(element)],
                Err(err) => {
                    tracing::error!("falha ao importar cursor {:?}: {err}", icon);
                    Vec::new()
                }
            }
        }
    }
}

/// Envia `wl_surface.frame` para cursores client-side (não estão no `Space`).
pub fn send_frames(image: &CursorImageStatus, output: &Output, time: Duration) {
    let surface: Option<&WlSurface> = match image {
        CursorImageStatus::Surface(surface) => Some(surface),
        _ => None,
    };
    if let Some(surface) = surface {
        send_frames_surface_tree(surface, output, time, Some(Duration::ZERO), |_, _| {
            Some(output.clone())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(size: u32) -> xcursor::parser::Image {
        xcursor::parser::Image {
            size,
            width: 1,
            height: 1,
            xhot: 0,
            yhot: 0,
            delay: 0,
            pixels_rgba: vec![255, 0, 0, 255],
            pixels_argb: vec![255, 255, 0, 0],
        }
    }

    #[test]
    fn nearest_cursor_image() {
        let images = [image(16), image(24), image(48)];
        assert_eq!(CursorTheme::nearest(&images, 23), Some(1));
        assert_eq!(CursorTheme::nearest(&images, 64), Some(2));
        assert_eq!(CursorTheme::nearest(&[], 24), None);
    }

    #[test]
    fn missing_theme_icon_does_not_panic() {
        let mut theme = CursorTheme::new("tema-que-nao-existe-fast-wayland", 24);
        assert!(theme.buffer(CursorIcon::Default).is_none());
    }
}
