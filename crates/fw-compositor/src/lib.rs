//! `fw-compositor` — Wayland compositor core for fast-wayland.
//!
//! This crate implements the Wayland compositor using Smithay.
//! Currently a skeleton; real implementation begins at M1.

/// Placeholder: initializes tracing and returns a greeting.
///
/// # Examples
/// ```
/// assert_eq!(fw_compositor::hello(), "fast-wayland compositor v0.1.0");
/// ```
pub fn hello() -> &'static str {
    "fast-wayland compositor v0.1.0"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_returns_version() {
        assert_eq!(hello(), "fast-wayland compositor v0.1.0");
    }
}
