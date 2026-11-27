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
    pub xkb_layout: String,
    /// Configuração bruta de escala (`1.5` ou `DP-1=1.25,...`), interpretada por `outputs`.
    pub output_scale: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            backend: Backend::Winit,
            watchdog_seconds: 300,
            xkb_layout: String::new(),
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
        config.xkb_layout = value;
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
        assert_eq!(config.output_scale, "1");
    }
}
