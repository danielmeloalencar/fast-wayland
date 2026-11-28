//! Proxy de decoração para arrasto sem espera de ack (M5-07).
//!
//! O DOM do shell é pintado pelo `WebKit` em outro processo. Se o cliente só
//! andar depois do ack dessa pintura, o deslocamento visível cresce com a
//! velocidade do ponteiro. Durante `move`, o compositor captura a moldura uma
//! vez e passa a desenhar cliente e proxy a partir da mesma geometria, sem
//! ida-e-volta por IPC.

use std::time::{Duration, Instant};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
                texture::{TextureRenderBuffer, TextureRenderElement},
                Element, Kind, RenderElement,
            },
            gles::{GlesError, GlesRenderer, GlesTexture},
            Bind, Frame, Offscreen, Renderer, Texture,
        },
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Physical, Point, Rectangle, Scale, Size, Transform},
};

use crate::cursor::CursorRenderElement;

/// Tempo máximo mantendo o proxy após o fim do arrasto se o JS não confirmar.
pub const FINISH_TIMEOUT: Duration = Duration::from_millis(250);

/// Renderiza a árvore de superfícies do shell (incluindo subsurfaces do `WebKit`)
/// em uma textura que contém somente a moldura.
///
/// Capturar apenas a textura da superfície raiz não funciona: o conteúdo do
/// `WebKitGTK` pode viver em subsurfaces filhas (M5-07).
pub fn render_frame_texture(
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    frame_rect: Rectangle<i32, Logical>,
    shell_origin: Point<i32, Logical>,
) -> Result<GlesTexture, GlesError> {
    let buffer_size: Size<i32, smithay::utils::Buffer> =
        (frame_rect.size.w, frame_rect.size.h).into();
    let output_size: Size<i32, Physical> = (buffer_size.w, buffer_size.h).into();
    let mut texture =
        Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buffer_size)?;
    // A raiz do shell está em `shell_origin`; queremos que a moldura caia em (0,0).
    let location: Point<i32, Physical> = (shell_origin - frame_rect.loc)
        .to_f64()
        .to_physical(1.0)
        .to_i32_round();

    let elements: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
        render_elements_from_surface_tree(
            renderer,
            surface,
            location,
            Scale::from(1.0),
            1.0,
            Kind::Unspecified,
        );
    tracing::info!(
        "proxy de arrasto: {} elemento(s) da árvore do shell, textura {}x{}",
        elements.len(),
        texture.width(),
        texture.height()
    );
    let mut framebuffer = renderer.bind(&mut texture)?;
    {
        let mut frame = renderer.render(&mut framebuffer, output_size, Transform::Normal)?;
        frame.clear(
            [0.0, 0.0, 0.0, 0.0].into(),
            &[Rectangle::from_size(output_size)],
        )?;
        // A lista vem em ordem front-to-back; desenhar de trás para frente
        // preserva a composição das subsurfaces.
        for element in elements.iter().rev() {
            let geometry = element.geometry(Scale::from(1.0));
            let src = element.src();
            let opaque = element.opaque_regions(Scale::from(1.0));
            element.draw(&mut frame, src, geometry, &[geometry], &opaque)?;
        }
    }
    drop(framebuffer);
    Ok(texture)
}

// Flags independentes de captura/ack/fim, não uma máquina de estados mutuamente
// exclusiva: a captura pode terminar antes do ack e o fim pode chegar sem ele.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct DragProxy {
    /// Retângulo da moldura no plano do shell, no instante do pointerdown.
    pub frame_rect: Rectangle<i32, Logical>,
    /// Diferença entre a origem da moldura e a origem do cliente.
    pub frame_offset: Point<i32, Logical>,
    /// Posição atual do cliente; a moldura usa `frame_offset`.
    pub target: Point<i32, Logical>,
    /// Serial cujo ack autoriza esconder a moldura DOM e armar o proxy.
    pub serial: u32,
    /// Serial cujo ack autoriza remover o proxy depois de restaurar o DOM.
    pub finish_serial: Option<u32>,
    /// Textura da moldura capturada do plano do shell.
    texture: Option<TextureRenderBuffer<GlesTexture>>,
    /// Recorte da textura do shell que corresponde à moldura.
    src: Rectangle<f64, Logical>,
    /// Tamanho lógico da moldura.
    size: Size<i32, Logical>,
    /// Captura pendente na próxima oportunidade de renderização.
    pub pending_capture: bool,
    /// O DOM escondido foi confirmado por um ack no mesmo rAF da pintura.
    pub acknowledged: bool,
    /// Aguardando um commit com buffer novo posterior ao ack de armado.
    pub pending_arm_paint: bool,
    /// Movimento imediato habilitado (textura + ack + pintura do DOM escondido).
    pub armed: bool,
    /// Fim de arrasto recebido; aguardando ack e pintura da moldura restaurada.
    pub end_pending: bool,
    /// Ack da restauração recebido; ainda falta o commit que pinta o DOM.
    pub finish_acknowledged: bool,
    /// A moldura restaurada já foi pintada depois do ack final.
    pub finish_painted: bool,
    /// Instante em que o fim foi recebido (para timeout).
    pub ended_at: Option<Instant>,
}

impl DragProxy {
    pub fn new(
        frame_rect: Rectangle<i32, Logical>,
        client_origin: Point<i32, Logical>,
        serial: u32,
    ) -> Self {
        Self {
            frame_offset: frame_rect.loc - client_origin,
            frame_rect,
            target: client_origin,
            serial,
            finish_serial: None,
            texture: None,
            src: Rectangle::from_size(Size::default()),
            size: frame_rect.size,
            pending_capture: true,
            acknowledged: false,
            pending_arm_paint: false,
            armed: false,
            end_pending: false,
            finish_acknowledged: false,
            finish_painted: false,
            ended_at: None,
        }
    }

    /// Atualiza a posição alvo; o chamador decide se o cliente já pode ser movido.
    pub fn set_target(&mut self, client_origin: Point<i32, Logical>) {
        self.target = client_origin;
    }

    /// Posição da moldura correspondente à posição atual do cliente.
    pub fn frame_location(&self) -> Point<i32, Logical> {
        self.target + self.frame_offset
    }

    /// Adota a textura já recortada pelo compositor (1:1, sem transformação).
    pub fn capture(&mut self, renderer: &GlesRenderer, texture: GlesTexture) {
        self.texture = Some(TextureRenderBuffer::from_texture(
            renderer,
            texture,
            1,
            Transform::Normal,
            None,
        ));
        self.src = Rectangle::from_size(self.frame_rect.size.to_f64());
        self.size = self.frame_rect.size;
        self.pending_capture = false;
    }

    pub fn has_texture(&self) -> bool {
        self.texture.is_some()
    }

    /// Registra o ack enviado no mesmo rAF em que o DOM foi escondido.
    ///
    /// O armamento espera o próximo commit com buffer novo: até lá a textura do
    /// shell ainda pode conter a moldura antiga e um proxy imediato deixaria uma
    /// cópia fantasma no lugar inicial.
    pub fn note_arm_ack(&mut self) {
        self.acknowledged = true;
        self.pending_arm_paint = true;
    }

    /// Chamado quando o plano do shell commitou um buffer novo.
    pub fn note_shell_paint(&mut self) {
        if self.pending_arm_paint {
            self.pending_arm_paint = false;
            self.try_arm();
        }
        if self.finish_acknowledged {
            self.finish_painted = true;
        }
    }

    fn try_arm(&mut self) {
        if self.acknowledged && self.has_texture() {
            self.armed = true;
        }
    }

    /// Elemento desenhado acima do shell enquanto o proxy está ativo.
    pub fn render_element(
        &self,
        output_origin: Point<i32, Logical>,
        scale: f64,
    ) -> Option<CursorRenderElement<GlesRenderer>> {
        if !self.armed {
            return None;
        }
        let texture = self.texture.as_ref()?;
        let location = (self.frame_location() - output_origin)
            .to_f64()
            .to_physical(scale);
        let element = TextureRenderElement::from_texture_render_buffer(
            location,
            texture,
            None,
            Some(self.src),
            Some(self.size),
            Kind::Unspecified,
        );
        Some(CursorRenderElement::DragProxy(element))
    }

    /// Marca o fim e passa esperando o ack da moldura restaurada.
    pub fn request_finish(&mut self, serial: u32) {
        self.finish_serial = Some(serial);
        self.end_pending = true;
        self.ended_at = Some(Instant::now());
    }

    /// Registra o ack da moldura restaurada; a remoção espera a pintura.
    pub fn note_finish_ack(&mut self) {
        self.finish_acknowledged = true;
    }

    /// `true` quando o proxy pode ser descartado (pintura final ou timeout).
    pub fn should_finish(&self, now: Instant) -> bool {
        (self.finish_acknowledged && self.finish_painted)
            || (self.end_pending
                && self
                    .ended_at
                    .is_some_and(|at| now.saturating_duration_since(at) >= FINISH_TIMEOUT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn frame_follows_client_with_constant_offset() {
        let mut proxy = DragProxy::new(rect(100, 66, 400, 34), (100, 100).into(), 1);
        assert_eq!(proxy.frame_location(), (100, 66).into());
        proxy.set_target((260, 310).into());
        assert_eq!(proxy.frame_location(), (260, 276).into());
    }

    #[test]
    fn offset_is_invariant_under_rapid_direction_changes() {
        let frame = rect(100, 66, 400, 34);
        let client = (100, 100).into();
        let mut proxy = DragProxy::new(frame, client, 1);
        let offset = proxy.frame_offset;
        // Rajadas em velocidades e direções opostas: a moldura nunca pode
        // acumular atraso em relação ao cliente (M5-07).
        for target in [
            (140, 100),
            (1_500, 900),
            (-800, 1_400),
            (3_000, -600),
            (20, 20),
            (-2_000, -2_000),
        ] {
            let target: Point<i32, Logical> = target.into();
            proxy.set_target(target);
            assert_eq!(proxy.frame_location(), target + offset);
        }
    }

    #[test]
    fn arm_requires_texture_ack_and_paint() {
        let mut proxy = DragProxy::new(rect(0, 0, 10, 10), (0, 0).into(), 7);
        proxy.note_arm_ack();
        assert!(proxy.pending_arm_paint);
        proxy.note_shell_paint();
        assert!(!proxy.armed, "sem textura não há proxy");
    }

    #[test]
    fn finish_waits_for_ack_and_paint_with_timeout_fallback() {
        let mut proxy = DragProxy::new(rect(0, 0, 10, 10), (0, 0).into(), 1);
        proxy.request_finish(2);
        let start = proxy.ended_at.unwrap_or_else(Instant::now);
        let deadline = start + FINISH_TIMEOUT;
        assert!(!proxy.should_finish(start));
        assert!(proxy.should_finish(deadline));
        proxy.note_finish_ack();
        assert!(!proxy.should_finish(start), "ack sem pintura não basta");
        proxy.note_shell_paint();
        assert!(
            proxy.should_finish(start),
            "pintura após ack libera o proxy"
        );
    }
}
