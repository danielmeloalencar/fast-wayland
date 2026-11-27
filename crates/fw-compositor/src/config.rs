//! Configuração mínima do compositor (M1-01).
//! Flags da CLI sobrepõem os valores lidos do ambiente.

/// Backend de saída selecionado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Winit,
    Drm,
}

/// Configuração efetiva.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub backend: Backend,
    pub watchdog_seconds: u64,
    /// Layouts XKB separados por vírgula (`us`, `br,us`).
    pub xkb_layout: String,
    /// Variantes na mesma ordem dos layouts (`abnt2,` para `br,us`).
    pub xkb_variant: String,
    /// Opções XKB (ex.: `terminate:ctrl_alt_bksp`).
    pub xkb_options: String,
    /// Atraso antes do repeat, em ms.
    pub repeat_delay: u32,
    /// Taxa de repeat, em caracteres/segundo.
    pub repeat_rate: u32,
    /// Tema de cursor (Xcursor) e tamanho em pixels.
    pub cursor_theme: String,
    pub cursor_size: u32,
    /// Configuração bruta de escala (`1.5` ou `DP-1=1.25,...`), interpretada por `outputs`.
    pub output_scale: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            backend: Backend::Winit,
            watchdog_seconds: 300,
            xkb_layout: String::new(),
            xkb_variant: String::new(),
            xkb_options: String::new(),
            repeat_delay: 200,
            repeat_rate: 25,
            cursor_theme: "Adwaita".to_owned(),
            cursor_size: 24,
            output_scale: "1".to_owned(),
        }
    }
}

/// Interpreta `FW_BACKEND` (`winit`/`drm`); valores inválidos caem no padrão.
pub fn parse_backend(value: &str) -> Backend {
    match value.trim().to_ascii_lowercase().as_str() {
        "drm" => Backend::Drm,
        _ => Backend::Winit,
    }
}

/// Interpreta `br(abnt2),us` como layouts `br,us` e variantes `abnt2,`.
pub fn parse_layout(value: &str) -> (String, String) {
    let mut layouts = Vec::new();
    let mut variants = Vec::new();
    for part in value.split(',') {
        let part = part.trim();
        if let Some((layout, rest)) = part.split_once('(') {
            let variant = rest.strip_suffix(')').unwrap_or(rest);
            layouts.push(layout.trim().to_owned());
            variants.push(variant.trim().to_owned());
        } else {
            layouts.push(part.to_owned());
            variants.push(String::new());
        }
    }
    (layouts.join(","), variants.join(","))
}

/// Converte com segurança um número de `FW_*`, caindo no padrão se inválido.
pub fn parse_u32_in_range(value: &str, default: u32, min: u32, max: u32) -> u32 {
    match value.parse() {
        Ok(number) if (min..=max).contains(&number) => number,
        Ok(number) => {
            tracing::warn!("valor {number} fora de {min}..{max}; usando {default}");
            default
        }
        Err(_) => default,
    }
}

/// Lê a configuração das variáveis `FW_*`.
pub fn from_env() -> Config {
    let mut config = Config::default();
    if let Ok(value) = std::env::var("FW_BACKEND") {
        config.backend = parse_backend(&value);
    }
    if let Ok(value) = std::env::var("FW_WATCHDOG_SECONDS") {
        if let Ok(seconds) = value.parse() {
            config.watchdog_seconds = seconds;
        }
    }
    if let Ok(value) = std::env::var("FW_XKB_LAYOUT") {
        let (layout, variant) = parse_layout(&value);
        config.xkb_layout = layout;
        config.xkb_variant = variant;
    }
    if let Ok(value) = std::env::var("FW_XKB_OPTIONS") {
        config.xkb_options = value;
    }
    if let Ok(value) = std::env::var("FW_KEYBOARD_REPEAT_DELAY") {
        config.repeat_delay = parse_u32_in_range(&value, config.repeat_delay, 1, 5000);
    }
    if let Ok(value) = std::env::var("FW_KEYBOARD_REPEAT_RATE") {
        config.repeat_rate = parse_u32_in_range(&value, config.repeat_rate, 1, 100);
    }
    if let Ok(value) = std::env::var("FW_CURSOR_THEME") {
        config.cursor_theme = value;
    }
    if let Ok(value) = std::env::var("FW_CURSOR_SIZE") {
        config.cursor_size = parse_u32_in_range(&value, config.cursor_size, 8, 128);
    }
    if let Ok(value) = std::env::var("FW_OUTPUT_SCALE") {
        config.output_scale = value;
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_parsing() {
        assert_eq!(parse_backend("drm"), Backend::Drm);
        assert_eq!(parse_backend(" DRMn "), Backend::Winit); // typo não vira DRM
        assert_eq!(parse_backend(" DRM "), Backend::Drm);
        assert_eq!(parse_backend("winit"), Backend::Winit);
        assert_eq!(parse_backend("qualquer"), Backend::Winit);
    }

    #[test]
    fn defaults_are_safe() {
        let config = Config::default();
        assert_eq!(config.backend, Backend::Winit);
        assert_eq!(config.watchdog_seconds, 300);
        assert!(config.xkb_layout.is_empty());
        assert_eq!(config.repeat_delay, 200);
        assert_eq!(config.repeat_rate, 25);
        assert_eq!(config.cursor_theme, "Adwaita");
        assert_eq!(config.cursor_size, 24);
        assert_eq!(config.output_scale, "1");
    }

    #[test]
    fn layout_with_variants() {
        assert_eq!(parse_layout("us"), ("us".to_owned(), String::new()));
        assert_eq!(
            parse_layout("br(abnt2)"),
            ("br".to_owned(), "abnt2".to_owned())
        );
        assert_eq!(
            parse_layout("br(abnt2),us"),
            ("br,us".to_owned(), "abnt2,".to_owned())
        );
        assert_eq!(parse_layout(""), (String::new(), String::new()));
    }

    #[test]
    fn numeric_config_is_bounded() {
        assert_eq!(parse_u32_in_range("300", 200, 1, 5000), 300);
        assert_eq!(parse_u32_in_range("0", 200, 1, 5000), 200);
        assert_eq!(parse_u32_in_range("abc", 25, 1, 100), 25);
        assert_eq!(parse_u32_in_range("1000", 24, 8, 128), 24);
    }
}
