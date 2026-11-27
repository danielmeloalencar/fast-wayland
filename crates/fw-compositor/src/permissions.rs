//! Allowlist do manifesto `fw.config.ts` (M2-07).
//! Qualquer comando privilegiado é negado com erro tipado quando a permissão
//! correspondente não foi concedida pelo shell.

use serde_json::Value;

/// Permissões configuradas pelo desktop (default: nada permitido).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermissionSet {
    pub launch: Vec<String>,
    pub power: bool,
    pub lock: bool,
}

impl PermissionSet {
    /// Lê `{ launch: string[], power: bool, lock: bool }` de forma tolerante.
    pub fn from_args(args: &Value) -> Self {
        let launch = args
            .get("launch")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            launch,
            power: args.get("power").and_then(Value::as_bool).unwrap_or(false),
            lock: args.get("lock").and_then(Value::as_bool).unwrap_or(false),
        }
    }

    /// Aceita nome exato ou padrão `*.desktop` / `prefix*`.
    pub fn allows_launch(&self, app: &str) -> bool {
        self.launch.iter().any(|pattern| {
            if let Some(suffix) = pattern.strip_prefix('*') {
                app.ends_with(suffix)
            } else if let Some(prefix) = pattern.strip_suffix('*') {
                app.starts_with(prefix)
            } else {
                pattern == app
            }
        })
    }

    /// Devolve o motivo da negação, se houver.
    pub fn check(&self, command: &str, args: &Value) -> Option<String> {
        match command {
            "launch" | "launch_app" | "launchApp" => {
                let app = args.get("app").and_then(Value::as_str).unwrap_or("");
                if self.allows_launch(app) {
                    None
                } else {
                    Some(format!("launch não permitido: {app:?}"))
                }
            }
            "lock" => {
                if self.lock {
                    None
                } else {
                    Some("lock não permitido".to_owned())
                }
            }
            "logout" | "suspend" | "reboot" | "power_off" => {
                if self.power {
                    None
                } else {
                    Some(format!("{command} não permitido"))
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_manifest_permissions() {
        let set = PermissionSet::from_args(&json!({
            "launch": ["foot", "*.desktop"],
            "power": true,
            "lock": false
        }));
        assert!(set.allows_launch("foot"));
        assert!(set.allows_launch("org.gnome.Calculator.desktop"));
        assert!(!set.allows_launch("firefox"));
        assert!(set.power);
        assert!(!set.lock);
    }

    #[test]
    fn denies_unlisted_commands() {
        let set = PermissionSet::from_args(&json!({"launch": ["foot"]}));
        assert_eq!(
            set.check("launch", &json!({"app": "firefox"})),
            Some("launch não permitido: \"firefox\"".to_owned())
        );
        assert!(set.check("launch", &json!({"app": "foot"})).is_none());
        assert_eq!(
            set.check("lock", &json!({})),
            Some("lock não permitido".to_owned())
        );
        assert!(set.check("focus", &json!({"id": "w1"})).is_none());
    }
}
