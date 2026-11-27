//! Lógica pura de damage tracking / scanout (M1-10).
//!
//! Mantida sem dependências de backend para ser testável: decide quando um
//! frame precisa ser desenhado e quando uma janela fullscreen opaca pode ser
//! apresentada sem composição (o `OutputDamageTracker` do Smithay já recorta
//! regiões opacas e ocultas, evitando desenhar o que está coberto).

use smithay::utils::{Logical, Rectangle};

/// Uma janela cobre o output por completo?
pub fn covers_output(window: Rectangle<i32, Logical>, output: Rectangle<i32, Logical>) -> bool {
    window.loc.x <= output.loc.x
        && window.loc.y <= output.loc.y
        && window.loc.x + window.size.w >= output.loc.x + output.size.w
        && window.loc.y + window.size.h >= output.loc.y + output.size.h
}

/// Janela elegível para apresentação direta: fullscreen, opaca e cobre o output.
pub fn scanout_candidate(fullscreen: bool, opaque: bool, covers: bool) -> bool {
    fullscreen && opaque && covers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn detects_full_coverage() {
        let output = rect(0, 0, 1280, 720);
        assert!(covers_output(rect(0, 0, 1280, 720), output));
        assert!(covers_output(rect(-10, -10, 1300, 740), output));
        assert!(!covers_output(rect(0, 0, 1000, 720), output));
        assert!(!covers_output(rect(100, 0, 1280, 720), output));
    }

    #[test]
    fn scanout_requires_all_conditions() {
        assert!(scanout_candidate(true, true, true));
        assert!(!scanout_candidate(false, true, true));
        assert!(!scanout_candidate(true, false, true));
        assert!(!scanout_candidate(true, true, false));
    }
}
