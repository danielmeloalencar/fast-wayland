//! Gestão de outputs: escala fracionária, layout e reconciliação de hotplug.
//!
//! A lógica aqui é pura (sem GPU/TTY) para poder ser testada no ambiente
//! aninhado. Os backends (winit/DRM) apenas aplicam as mudanças calculadas.

use std::collections::HashMap;

use smithay::{
    output::{Output, Scale},
    utils::{Logical, Point},
};

/// Identidade estável de um conector DRM (ex.: `DP-1`).
pub type Key = String;

/// Informação mínima de hardware necessária para criar um output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorInfo {
    pub key: Key,
    /// Largura em pixels físicos.
    pub width: i32,
    /// Altura em pixels físicos.
    pub height: i32,
    /// Taxa de refresh em mHz.
    pub refresh: i32,
    /// Tamanho físico em mm (usado nas `PhysicalProperties` do Output).
    pub size_mm: (i32, i32),
}

#[allow(clippy::cast_possible_truncation)] // conversão explícita e limitada abaixo
fn logical_px(physical: i32, scale: f64) -> i32 {
    let value = (f64::from(physical) / scale).round();
    if value < 1.0 {
        1
    } else if value > f64::from(i32::MAX) {
        i32::MAX
    } else {
        value as i32
    }
}

impl ConnectorInfo {
    /// Tamanho lógico deste conector sob a escala informada.
    pub fn logical_size(&self, scale: f64) -> (i32, i32) {
        (
            logical_px(self.width, scale),
            logical_px(self.height, scale),
        )
    }
}

/// Escalas configuradas: valor global + exceções por conector.
///
/// Formato: `1.5` ou `DP-1=1.25,HDMI-A-1=2` (misturável: `1.5,DP-1=2`).
#[derive(Debug, Clone, PartialEq)]
pub struct ScaleConfig {
    pub default: f64,
    pub overrides: HashMap<Key, f64>,
}

impl Default for ScaleConfig {
    fn default() -> Self {
        Self {
            default: 1.0,
            overrides: HashMap::new(),
        }
    }
}

fn valid_scale(value: f64) -> bool {
    value.is_finite() && (0.5..=4.0).contains(&value)
}

impl ScaleConfig {
    /// Interpreta `FW_OUTPUT_SCALE`/`--output-scale`; configuração inválida é erro.
    pub fn parse(value: &str) -> Result<Self, String> {
        let mut config = Self::default();
        for part in value.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if let Some((key, raw)) = part.split_once('=') {
                let key = key.trim();
                let raw = raw.trim();
                let scale: f64 = raw
                    .parse()
                    .map_err(|_| format!("escala inválida para {key:?}: {raw:?}"))?;
                if !valid_scale(scale) {
                    return Err(format!("escala fora de 0.5..4.0 para {key:?}: {scale}"));
                }
                config.overrides.insert(key.to_owned(), scale);
            } else {
                let scale: f64 = part
                    .parse()
                    .map_err(|_| format!("escala global inválida: {part:?}"))?;
                if !valid_scale(scale) {
                    return Err(format!("escala global fora de 0.5..4.0: {scale}"));
                }
                config.default = scale;
            }
        }
        Ok(config)
    }

    /// Escala efetiva de um conector.
    pub fn scale_for(&self, key: &str) -> f64 {
        self.overrides.get(key).copied().unwrap_or(self.default)
    }
}

/// Estado lógico de um output (sem recursos Wayland/DRM).
#[derive(Debug, Clone, PartialEq)]
pub struct LogicalOutput {
    pub key: Key,
    pub width: i32,
    pub height: i32,
    pub refresh: i32,
    pub position: Point<i32, Logical>,
    pub scale: f64,
}

/// Mudança de hotplug calculada por `reconcile`.
#[derive(Debug, Clone, PartialEq)]
pub enum OutputChange {
    Added {
        key: Key,
        position: Point<i32, Logical>,
    },
    Removed {
        key: Key,
    },
    Moved {
        key: Key,
        position: Point<i32, Logical>,
    },
    Resized {
        key: Key,
        width: i32,
        height: i32,
        refresh: i32,
    },
    Rescaled {
        key: Key,
        scale: f64,
    },
}

impl OutputChange {
    pub fn key(&self) -> &str {
        match self {
            Self::Added { key, .. }
            | Self::Removed { key }
            | Self::Moved { key, .. }
            | Self::Resized { key, .. }
            | Self::Rescaled { key, .. } => key,
        }
    }
}

/// Estado desejado: conectores ordenados por chave, dispostos lado a lado.
/// Posições são lógicas (já divididas pela escala de cada output).
pub fn desired_state(connectors: &[ConnectorInfo], scales: &ScaleConfig) -> Vec<LogicalOutput> {
    let mut sorted: Vec<&ConnectorInfo> = connectors.iter().collect();
    sorted.sort_by(|a, b| a.key.cmp(&b.key));

    let mut x = 0;
    let mut result = Vec::with_capacity(sorted.len());
    for connector in sorted {
        let scale = scales.scale_for(&connector.key);
        let (width, height) = connector.logical_size(scale);
        result.push(LogicalOutput {
            key: connector.key.clone(),
            width,
            height,
            refresh: connector.refresh,
            position: (x, 0).into(),
            scale,
        });
        x += width;
    }
    result
}

/// Diff puro entre estado atual e desejado (adições, remoções e mudanças).
pub fn reconcile(current: &[LogicalOutput], desired: &[LogicalOutput]) -> Vec<OutputChange> {
    let current_by_key: HashMap<&str, &LogicalOutput> = current
        .iter()
        .map(|output| (output.key.as_str(), output))
        .collect();
    let desired_by_key: HashMap<&str, &LogicalOutput> = desired
        .iter()
        .map(|output| (output.key.as_str(), output))
        .collect();
    let mut changes = Vec::new();

    for output in current {
        if !desired_by_key.contains_key(output.key.as_str()) {
            changes.push(OutputChange::Removed {
                key: output.key.clone(),
            });
        }
    }
    for output in desired {
        match current_by_key.get(output.key.as_str()) {
            None => changes.push(OutputChange::Added {
                key: output.key.clone(),
                position: output.position,
            }),
            Some(old) => {
                if old.position != output.position {
                    changes.push(OutputChange::Moved {
                        key: output.key.clone(),
                        position: output.position,
                    });
                }
                if old.width != output.width
                    || old.height != output.height
                    || old.refresh != output.refresh
                {
                    changes.push(OutputChange::Resized {
                        key: output.key.clone(),
                        width: output.width,
                        height: output.height,
                        refresh: output.refresh,
                    });
                }
                if (old.scale - output.scale).abs() > f64::EPSILON {
                    changes.push(OutputChange::Rescaled {
                        key: output.key.clone(),
                        scale: output.scale,
                    });
                }
            }
        }
    }
    changes
}

/// Aplica a escala de um output Smithay (`wl_output` + protocolos que a suportam).
pub fn apply_scale(output: &Output, scale: f64) {
    output.change_current_state(None, None, Some(Scale::Fractional(scale)), None);
}

fn connector(key: &str, width: i32, height: i32) -> ConnectorInfo {
    ConnectorInfo {
        key: key.to_owned(),
        width,
        height,
        refresh: 60_000,
        size_mm: (0, 0),
    }
}

/// Auto-teste sintético de hotplug (sem GPU/TTY): liga, adiciona, remove e
/// rescala outputs, verificando as invariantes e registrando as mudanças.
/// Usado por `--output-test`; nunca derruba o compositor se uma invariante falhar.
pub fn log_self_test() {
    let mut ok = true;
    let mut check = |condition: bool, label: &str| {
        if !condition {
            tracing::error!("output-test: falhou invariante {label}");
            ok = false;
        }
    };

    let scales = match ScaleConfig::parse("1.5,DP-1=2") {
        Ok(scales) => scales,
        Err(err) => {
            tracing::error!("output-test: config de escala inválida: {err}");
            return;
        }
    };
    let first = desired_state(
        &[
            connector("DP-1", 1920, 1080),
            connector("HDMI-A-1", 1280, 720),
        ],
        &scales,
    );
    let changes = reconcile(&[], &first);
    check(
        changes
            .iter()
            .filter(|change| matches!(change, OutputChange::Added { .. }))
            .count()
            == 2,
        "dois outputs ao ligar",
    );
    tracing::info!(
        "output-test ligar: {} mudanças, DP-1 lógico={}x{}, HDMI-A-1 em x={}",
        changes.len(),
        first[0].width,
        first[0].height,
        first[1].position.x
    );

    let mut with_third = first.clone();
    with_third.push(LogicalOutput {
        key: "DP-2".to_owned(),
        width: 800,
        height: 600,
        refresh: 60_000,
        position: (1813, 0).into(),
        scale: 1.5,
    });
    let hotplug = reconcile(&first, &with_third);
    check(
        hotplug
            == vec![OutputChange::Added {
                key: "DP-2".to_owned(),
                position: (1813, 0).into(),
            }],
        "hotplug adiciona apenas DP-2",
    );
    tracing::info!("output-test hotplug (+DP-2): {} mudança(s)", hotplug.len());

    let unplug = reconcile(&with_third, &first);
    check(
        unplug
            == vec![OutputChange::Removed {
                key: "DP-2".to_owned(),
            }],
        "unplug remove apenas DP-2",
    );
    tracing::info!("output-test unplug (-DP-2): {} mudança(s)", unplug.len());

    let rescaled = desired_state(
        &[
            connector("DP-1", 1920, 1080),
            connector("HDMI-A-1", 1280, 720),
        ],
        &ScaleConfig::default(),
    );
    let scale_changes = reconcile(&first, &rescaled);
    check(
        scale_changes
            .iter()
            .any(|change| matches!(change, OutputChange::Rescaled { .. })),
        "mudança de escala gera Rescaled",
    );
    // Regiões lógicas não podem se sobrepor após o layout.
    for pair in rescaled.windows(2) {
        check(
            pair[0].position.x + pair[0].width <= pair[1].position.x,
            "outputs lado a lado sem sobreposição",
        );
    }
    tracing::info!(
        "output-test rescala: {} mudança(s); layouts sem sobreposição",
        scale_changes.len()
    );

    if ok {
        tracing::info!("output-test: OK (reconciliação de hotplug e escala fracionária)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_scale(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < f64::EPSILON,
            "esperado {expected}, obtido {actual}"
        );
    }

    #[test]
    fn scale_config_parsing() {
        let config = ScaleConfig::parse("1.5,DP-1=1.25").unwrap();
        assert_scale(config.default, 1.5);
        assert_scale(config.scale_for("DP-1"), 1.25);
        assert_scale(config.scale_for("HDMI-A-1"), 1.5);
        assert_scale(ScaleConfig::default().scale_for("DP-1"), 1.0);
    }

    #[test]
    fn invalid_scales_are_rejected() {
        assert!(ScaleConfig::parse("0.25").is_err());
        assert!(ScaleConfig::parse("5").is_err());
        assert!(ScaleConfig::parse("nan").is_err());
        assert!(ScaleConfig::parse("DP-1=abc").is_err());
        assert!(ScaleConfig::parse("").is_ok()); // vazio = padrão
    }

    #[test]
    fn logical_size_uses_fractional_scale() {
        let info = connector("DP-1", 1920, 1080);
        assert_eq!(info.logical_size(1.0), (1920, 1080));
        assert_eq!(info.logical_size(2.0), (960, 540));
        assert_eq!(info.logical_size(1.5), (1280, 720));
    }

    #[test]
    fn desired_state_layouts_outputs_side_by_side() {
        let connectors = [
            connector("HDMI-A-1", 1280, 720),
            connector("DP-1", 1920, 1080),
        ];
        let scales = ScaleConfig::parse("DP-1=2").unwrap();
        let desired = desired_state(&connectors, &scales);
        assert_eq!(desired[0].key, "DP-1"); // ordem determinística
        assert_eq!(desired[0].position, (0, 0).into());
        assert_eq!(desired[0].width, 960);
        assert_eq!(desired[1].key, "HDMI-A-1");
        assert_eq!(desired[1].position, (960, 0).into());
    }

    #[test]
    fn reconcile_adds_removes_and_updates() {
        let scales = ScaleConfig::default();
        let one = desired_state(&[connector("DP-1", 1920, 1080)], &scales);
        let two = desired_state(
            &[connector("DP-1", 1920, 1080), connector("DP-2", 1280, 720)],
            &scales,
        );
        assert_eq!(
            reconcile(&[], &one),
            vec![OutputChange::Added {
                key: "DP-1".to_owned(),
                position: (0, 0).into()
            }]
        );
        assert_eq!(
            reconcile(&one, &two),
            vec![OutputChange::Added {
                key: "DP-2".to_owned(),
                position: (1920, 0).into()
            }]
        );
        assert_eq!(
            reconcile(&two, &one),
            vec![OutputChange::Removed {
                key: "DP-2".to_owned()
            }]
        );
    }

    #[test]
    fn reconcile_detects_resize_and_rescale() {
        let old = desired_state(&[connector("DP-1", 1920, 1080)], &ScaleConfig::default());
        let new = desired_state(
            &[connector("DP-1", 2560, 1440)],
            &ScaleConfig::parse("1.5").unwrap(),
        );
        let changes = reconcile(&old, &new);
        let expected_width = logical_px(2560, 1.5);
        assert!(changes.iter().any(|change| matches!(
            change,
            OutputChange::Resized { width, .. } if *width == expected_width
        )));
        assert!(changes
            .iter()
            .any(|change| matches!(change, OutputChange::Rescaled { scale: 1.5, .. })));
    }
}
