//! Registro de atalhos globais no compositor (M2-05).
//!
//! A política vem do JS (`useKeybind` no north-star), mas o **mecanismo** é
//! deste módulo: combinações são registradas, validadas e interceptadas antes
//! do cliente (ARCHITECTURE §4). `Super+1..9` é registrado por padrão e seu
//! parâmetro `n` viaja no evento `keybind` para o shell; a mudança do workspace
//! ativo acontece no Rust, sem depender de o shell estar respondendo.

use std::collections::HashSet;

use serde_json::{json, Value};

/// Keycodes do Smithay = evdev + 8 (ver `input.rs`).
pub const KEY_SUPER: [u32; 2] = [133, 134]; // KEY_LEFTMETA/KEY_RIGHTMETA
pub const KEY_CTRL: [u32; 2] = [37, 105];
pub const KEY_ALT: [u32; 2] = [64, 108];
pub const KEY_SHIFT: [u32; 2] = [50, 62];

/// Keycode Smithay da tecla `KEY_1 + (n-1)` (evdev `2..10` + 8).
pub fn digit_key(n: u8) -> u32 {
    u32::from(n) + 9
}

/// Keycodes nomeados usados pelo desktop-exemplo (`north-star.md` §10).
pub fn named_key_code(name: &str) -> Option<u32> {
    match name.to_ascii_lowercase().as_str() {
        "return" | "enter" => Some(36), // evdev 28
        "space" => Some(65),            // evdev 57
        "tab" => Some(23),              // evdev 15
        "q" => Some(24),                // evdev 16
        "left" => Some(113),            // evdev 105
        "right" => Some(114),           // evdev 106
        "up" => Some(111),              // evdev 103
        "down" => Some(116),            // evdev 108
        "esc" | "escape" => Some(9),    // evdev 1
        _ => None,
    }
}

/// Modificadores relevantes para os atalhos globais. São quatro bits
/// independentes por definição (um por modifiers do XKB), não um estado
/// mutuamente exclusivo — por isso o `allow` é deliberado.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub super_key: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Modifiers {
    /// Lê os modificadores das teclas atualmente pressionadas no seat.
    pub fn from_pressed(keys: &HashSet<u32>) -> Self {
        Self {
            super_key: KEY_SUPER.iter().any(|key| keys.contains(key)),
            ctrl: KEY_CTRL.iter().any(|key| keys.contains(key)),
            alt: KEY_ALT.iter().any(|key| keys.contains(key)),
            shift: KEY_SHIFT.iter().any(|key| keys.contains(key)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternKind {
    Key { code: u32, label: String },
    DigitRange { from: u8, to: u8 },
}

/// Padrão de uma combinação: modificadores exatos + tecla ou intervalo `1..9`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub modifiers: Modifiers,
    pub kind: PatternKind,
}

/// Resultado de um match: `n` é o parâmetro de `Super+1..9`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub label: String,
    pub n: Option<u8>,
}

impl Pattern {
    /// Verifica a tecla e os modificadores, devolvendo o parâmetro quando
    /// a combinação é do tipo `Super+1..9`.
    pub fn matches(&self, key_code: u32, modifiers: Modifiers) -> Option<Match> {
        if self.modifiers != modifiers {
            return None;
        }
        match &self.kind {
            PatternKind::Key { code, label } if *code == key_code => Some(Match {
                label: label.clone(),
                n: None,
            }),
            PatternKind::DigitRange { from, to } => {
                let digit = key_code.checked_sub(9).and_then(|d| u8::try_from(d).ok())?;
                if digit >= *from && digit <= *to {
                    Some(Match {
                        label: digit.to_string(),
                        n: Some(digit),
                    })
                } else {
                    None
                }
            }
            PatternKind::Key { .. } => None,
        }
    }

    /// Keycode a injetar em testes (`--keybind-test`).
    pub fn key_code_for(&self, n: u8) -> Option<u32> {
        match &self.kind {
            PatternKind::Key { code, .. } => Some(*code),
            PatternKind::DigitRange { from, to } if (*from..=*to).contains(&n) => {
                Some(digit_key(n))
            }
            PatternKind::DigitRange { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeybindError {
    InvalidCombo(String),
    UnknownKey(String),
    InvalidRange(String),
    Duplicate(String),
}

impl std::fmt::Display for KeybindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCombo(spec) => write!(f, "combinação inválida: {spec}"),
            Self::UnknownKey(key) => write!(f, "tecla desconhecida: {key}"),
            Self::InvalidRange(key) => write!(f, "intervalo inválido: {key}"),
            Self::Duplicate(spec) => write!(f, "keybind duplicado: {spec}"),
        }
    }
}

impl std::error::Error for KeybindError {}

/// Um atalho registrado. `event` é o nome do evento IPC; `focus_workspace`
/// marca o atalho nativo que o compositor executa sem depender do shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBinding {
    pub spec: String,
    pub pattern: Pattern,
    pub event: String,
    pub focus_workspace: bool,
}

/// Parseia `"Super+1..9"`, `"Super+Shift+Left"`, `"Ctrl+Alt+Q"`, etc.
pub fn parse_pattern(spec: &str) -> Result<Pattern, KeybindError> {
    let parts: Vec<&str> = spec
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() || parts.len() > 5 {
        return Err(KeybindError::InvalidCombo(spec.to_owned()));
    }

    let mut modifiers = Modifiers::default();
    let mut key = None;
    for part in parts {
        match part.to_ascii_lowercase().as_str() {
            "super" | "mod4" => modifiers.super_key = true,
            "ctrl" | "control" => modifiers.ctrl = true,
            "alt" | "mod1" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            other => {
                if key.is_some() {
                    return Err(KeybindError::InvalidCombo(spec.to_owned()));
                }
                key = Some(other.to_owned());
            }
        }
    }
    let key = key.ok_or_else(|| KeybindError::InvalidCombo(spec.to_owned()))?;

    let kind = if let Some((from, to)) = key.split_once("..") {
        let from = from
            .parse::<u8>()
            .map_err(|_| KeybindError::InvalidRange(key.clone()))?;
        let to = to
            .parse::<u8>()
            .map_err(|_| KeybindError::InvalidRange(key.clone()))?;
        if !(1..=9).contains(&from) || !(1..=9).contains(&to) || from > to {
            return Err(KeybindError::InvalidRange(key));
        }
        PatternKind::DigitRange { from, to }
    } else if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() {
        let digit = key
            .parse::<u8>()
            .map_err(|_| KeybindError::InvalidRange(key.clone()))?;
        if !(1..=9).contains(&digit) {
            return Err(KeybindError::InvalidRange(key));
        }
        PatternKind::Key {
            code: digit_key(digit),
            label: key,
        }
    } else {
        let code = named_key_code(&key).ok_or_else(|| KeybindError::UnknownKey(key.clone()))?;
        PatternKind::Key {
            code,
            label: key.to_ascii_lowercase(),
        }
    };

    Ok(Pattern { modifiers, kind })
}

/// Dados do evento enviado ao shell: `combo`, `key` e `n` (quando aplicável).
pub fn event_data(binding: &KeyBinding, matched: &Match) -> (String, Value) {
    let mut data = json!({ "combo": binding.spec, "key": matched.label });
    if let Some(n) = matched.n {
        data["n"] = json!(n);
    }
    (binding.event.clone(), data)
}

/// Registro de atalhos do compositor.
#[derive(Debug, Clone, Default)]
pub struct KeyBindings {
    bindings: Vec<KeyBinding>,
}

impl KeyBindings {
    pub fn register(
        &mut self,
        spec: &str,
        event: &str,
        focus_workspace: bool,
    ) -> Result<(), KeybindError> {
        if self.bindings.iter().any(|binding| binding.spec == spec) {
            return Err(KeybindError::Duplicate(spec.to_owned()));
        }
        let pattern = parse_pattern(spec)?;
        if event.is_empty() || event.len() > 64 {
            return Err(KeybindError::InvalidCombo(event.to_owned()));
        }
        self.bindings.push(KeyBinding {
            spec: spec.to_owned(),
            pattern,
            event: event.to_owned(),
            focus_workspace,
        });
        Ok(())
    }

    /// `Super+1..9` é executado no Rust e anunciado ao shell via evento.
    pub fn install_defaults(&mut self) -> Result<(), KeybindError> {
        self.register("Super+1..9", "keybind", true)
    }

    pub fn bindings(&self) -> &[KeyBinding] {
        &self.bindings
    }

    pub fn find(&self, spec: &str) -> Option<&KeyBinding> {
        self.bindings.iter().find(|binding| binding.spec == spec)
    }

    /// Primeiro atalho que casa com a tecla/modificadores exatos.
    pub fn matches(&self, key_code: u32, modifiers: Modifiers) -> Option<(usize, Match)> {
        self.bindings
            .iter()
            .enumerate()
            .find_map(|(index, binding)| {
                binding
                    .pattern
                    .matches(key_code, modifiers)
                    .map(|matched| (index, matched))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_super_digit_range() {
        let pattern = parse_pattern("Super+1..9").expect("range válido");
        assert_eq!(
            pattern.modifiers,
            Modifiers {
                super_key: true,
                ..Default::default()
            }
        );
        assert_eq!(
            pattern.matches(
                digit_key(3),
                Modifiers {
                    super_key: true,
                    ..Default::default()
                }
            ),
            Some(Match {
                label: "3".to_owned(),
                n: Some(3)
            })
        );
        assert_eq!(pattern.matches(digit_key(3), Modifiers::default()), None);
        assert_eq!(
            pattern.matches(
                digit_key(3),
                Modifiers {
                    super_key: true,
                    shift: true,
                    ..Default::default()
                }
            ),
            None
        );
        assert_eq!(
            pattern.matches(
                36,
                Modifiers {
                    super_key: true,
                    ..Default::default()
                }
            ),
            None
        );
    }

    #[test]
    fn parses_named_combo_and_rejects_bad_specs() {
        let pattern = parse_pattern("Super+Shift+Left").expect("combinação válida");
        assert_eq!(
            pattern.matches(
                113,
                Modifiers {
                    super_key: true,
                    shift: true,
                    ..Default::default()
                }
            ),
            Some(Match {
                label: "left".to_owned(),
                n: None
            })
        );
        assert!(matches!(
            parse_pattern("Super+F13"),
            Err(KeybindError::UnknownKey(_))
        ));
        assert!(matches!(
            parse_pattern("Super+0"),
            Err(KeybindError::InvalidRange(_))
        ));
        assert!(matches!(
            parse_pattern("Super+9..1"),
            Err(KeybindError::InvalidRange(_))
        ));
        assert!(matches!(
            parse_pattern("Super"),
            Err(KeybindError::InvalidCombo(_))
        ));
    }

    #[test]
    fn registry_installs_defaults_and_emits_parameter() {
        let mut bindings = KeyBindings::default();
        bindings.install_defaults().expect("default válido");
        assert!(matches!(
            bindings.register("Super+1..9", "keybind", true),
            Err(KeybindError::Duplicate(_))
        ));
        let (index, matched) = bindings
            .matches(
                digit_key(7),
                Modifiers {
                    super_key: true,
                    ..Default::default()
                },
            )
            .expect("Super+7");
        let binding = bindings.bindings()[index].clone();
        assert!(binding.focus_workspace);
        let (name, data) = event_data(&binding, &matched);
        assert_eq!(name, "keybind");
        assert_eq!(data["combo"], "Super+1..9");
        assert_eq!(data["n"], 7);
        assert_eq!(data["key"], "7");
    }

    #[test]
    fn modifiers_come_from_pressed_keycodes() {
        let keys: HashSet<u32> = [KEY_SUPER[0], KEY_SHIFT[1], digit_key(2)]
            .into_iter()
            .collect();
        assert_eq!(
            Modifiers::from_pressed(&keys),
            Modifiers {
                super_key: true,
                shift: true,
                ..Default::default()
            }
        );
    }
}
