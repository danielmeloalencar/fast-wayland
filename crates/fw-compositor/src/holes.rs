//! Geometria dos buracos do shell (ADR-004).
//!
//! O shell envia os retângulos **visíveis/opacos** por IPC; os buracos são o
//! complemento. Funções puras para facilitar testes de fronteira.

use fw_ipc::Region;

/// Um ponto está dentro de um retângulo `[x, x+width) × [y, y+height)`.
pub fn contains(region: &Region, x: f64, y: f64) -> bool {
    let left = f64::from(region.x);
    let top = f64::from(region.y);
    x >= left
        && x < left + f64::from(region.width)
        && y >= top
        && y < top + f64::from(region.height)
}

/// O ponto está coberto por alguma região visível do shell (não é buraco).
pub fn covered(regions: &[Region], x: f64, y: f64) -> bool {
    regions.iter().any(|region| contains(region, x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(x: i32, y: i32, width: i32, height: i32) -> Region {
        Region {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn boundaries_are_half_open() {
        let rect = region(24, 24, 420, 90);
        assert!(contains(&rect, 24.0, 24.0));
        assert!(contains(&rect, 443.9, 113.9));
        assert!(!contains(&rect, 444.0, 24.0)); // borda direita
        assert!(!contains(&rect, 24.0, 114.0)); // borda inferior
        assert!(!contains(&rect, 23.9, 24.0));
    }

    #[test]
    fn empty_regions_means_all_holes() {
        assert!(!covered(&[], 100.0, 100.0));
        let regions = [region(0, 0, 100, 20), region(800, 600, 160, 48)];
        assert!(covered(&regions, 10.0, 10.0)); // painel
        assert!(covered(&regions, 850.0, 620.0)); // botão opaco
        assert!(!covered(&regions, 250.0, 240.0)); // buraco
    }
}
