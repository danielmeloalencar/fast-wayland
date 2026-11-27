//! Geometria de grabs interativos (M5-02) — função pura, sem Smithay.
//! Quatro bordas + quatro cantos, com tamanho mínimo.

/// Direção de redimensionamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Edge {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "top-left" => Some(Self::TopLeft),
            "top-right" => Some(Self::TopRight),
            "bottom-left" => Some(Self::BottomLeft),
            "bottom-right" => Some(Self::BottomRight),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    fn west(self) -> bool {
        matches!(self, Self::Left | Self::TopLeft | Self::BottomLeft)
    }
    fn east(self) -> bool {
        matches!(self, Self::Right | Self::TopRight | Self::BottomRight)
    }
    fn north(self) -> bool {
        matches!(self, Self::Top | Self::TopLeft | Self::TopRight)
    }
    fn south(self) -> bool {
        matches!(self, Self::Bottom | Self::BottomLeft | Self::BottomRight)
    }
}

/// Retângulo lógico (inteiro) usado nos cálculos de grab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Aplica um delta de ponteiro à borda/canto, respeitando `minimum`.
pub fn resize(start: Rect, edge: Edge, dx: i32, dy: i32, minimum: i32) -> Rect {
    let mut left = start.x;
    let mut top = start.y;
    let mut right = start.x + start.width;
    let mut bottom = start.y + start.height;
    if edge.west() {
        left += dx;
    }
    if edge.east() {
        right += dx;
    }
    if edge.north() {
        top += dy;
    }
    if edge.south() {
        bottom += dy;
    }
    let minimum = minimum.max(1);
    if right - left < minimum {
        if edge.west() {
            left = right - minimum;
        } else {
            right = left + minimum;
        }
    }
    if bottom - top < minimum {
        if edge.north() {
            top = bottom - minimum;
        } else {
            bottom = top + minimum;
        }
    }
    Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        }
    }

    #[test]
    fn parses_all_eight_edges() {
        for name in [
            "top",
            "bottom",
            "left",
            "right",
            "top-left",
            "top-right",
            "bottom-left",
            "bottom-right",
        ] {
            assert_eq!(Edge::parse(name).map(Edge::as_str), Some(name));
        }
        assert_eq!(Edge::parse("middle"), None);
    }

    #[test]
    fn moves_each_edge() {
        assert_eq!(
            resize(rect(), Edge::Left, 10, 0, 1),
            Rect {
                x: 110,
                width: 390,
                ..rect()
            }
        );
        assert_eq!(
            resize(rect(), Edge::Right, 10, 0, 1),
            Rect {
                width: 410,
                ..rect()
            }
        );
        assert_eq!(
            resize(rect(), Edge::Top, 0, -20, 1),
            Rect {
                y: 80,
                height: 320,
                ..rect()
            }
        );
        assert_eq!(
            resize(rect(), Edge::Bottom, 0, 20, 1),
            Rect {
                height: 320,
                ..rect()
            }
        );
    }

    #[test]
    fn moves_all_four_corners() {
        assert_eq!(
            resize(rect(), Edge::TopLeft, 10, 10, 1),
            Rect {
                x: 110,
                y: 110,
                width: 390,
                height: 290
            }
        );
        assert_eq!(
            resize(rect(), Edge::TopRight, 10, 10, 1),
            Rect {
                y: 110,
                width: 410,
                height: 290,
                ..rect()
            }
        );
        assert_eq!(
            resize(rect(), Edge::BottomLeft, 10, 10, 1),
            Rect {
                x: 110,
                width: 390,
                height: 310,
                ..rect()
            }
        );
        assert_eq!(
            resize(rect(), Edge::BottomRight, 10, 10, 1),
            Rect {
                width: 410,
                height: 310,
                ..rect()
            }
        );
    }

    #[test]
    fn enforces_minimum_size() {
        let result = resize(rect(), Edge::Right, -1000, 0, 80);
        assert_eq!(result.width, 80);
        let result = resize(rect(), Edge::TopLeft, 1000, 1000, 80);
        assert_eq!(result.width, 80);
        assert_eq!(result.height, 80);
    }
}
