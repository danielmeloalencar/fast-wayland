//! `fw-cli` — utilitários do comando `fw`.
//!
//! Nesta fase inicial só existe `fw doctor`: um diagnóstico read-only do
//! ambiente (toolchain, WebKit/Mesa/libinput, GPU). Nenhum comando aqui
//! altera o sistema.

pub mod doctor {
    use std::process::Command;

    /// Pacotes cuja versão é relevante para o shell `WebKit` (ver `ADR-000`).
    pub const WEBKIT_PACKAGES: &[&str] = &[
        "libwebkitgtk-6.0-4",
        "libjavascriptcoregtk-6.0-1",
        "libwpewebkit-2.0-1",
        "libwpebackend-fdo-1.0-1",
        "libgtk-4-1",
        "libdrm2",
        "libgbm1",
        "libinput10",
    ];

    /// Diagnóstico coletado. `None` significa "comando indisponível" — nunca é erro fatal.
    #[derive(Debug, Default, PartialEq, Eq)]
    pub struct DoctorReport {
        pub os_pretty: Option<String>,
        pub kernel: Option<String>,
        pub rustc: Option<String>,
        pub cargo: Option<String>,
        pub node: Option<String>,
        pub pnpm: Option<String>,
        pub packages: Vec<(&'static str, Option<String>)>,
        pub gpu: Option<String>,
        pub opengl_renderer: Option<String>,
    }

    /// Extrai `PRETTY_NAME` de um conteúdo de `/etc/os-release`.
    pub fn os_pretty_from(content: &str) -> Option<String> {
        content
            .lines()
            .find_map(|line| line.strip_prefix("PRETTY_NAME="))
            .map(|value| value.trim_matches('"').trim().to_owned())
            .filter(|value| !value.is_empty())
    }

    fn first_line(text: &str) -> Option<String> {
        text.lines()
            .next()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
    }

    pub fn command_line(program: &str, args: &[&str]) -> Option<String> {
        let output = Command::new(program).args(args).output().ok()?;
        if !output.status.success() {
            return None;
        }
        first_line(&String::from_utf8(output.stdout).ok()?)
    }

    pub fn package_version(package: &str) -> Option<String> {
        command_line("dpkg-query", &["-W", "-f=${Version}", package])
    }

    fn gpu_lines() -> Option<String> {
        let output = Command::new("lspci").output().ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8(output.stdout).ok()?;
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| {
                line.contains("VGA compatible controller")
                    || line.contains("3D controller")
                    || line.contains("Display controller")
            })
            .map(str::trim)
            .collect();
        if lines.is_empty() {
            None
        } else {
            Some(lines.join("\n"))
        }
    }

    fn opengl_renderer() -> Option<String> {
        let output = Command::new("glxinfo").arg("-B").output().ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8(output.stdout).ok()?;
        text.lines()
            .find_map(|line| line.strip_prefix("OpenGL renderer string:"))
            .map(str::trim)
            .map(str::to_owned)
    }

    /// Coleta o diagnóstico. Comandos faltando viram `None`.
    pub fn collect() -> DoctorReport {
        let os_pretty = std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|content| os_pretty_from(&content));
        let packages = WEBKIT_PACKAGES
            .iter()
            .map(|name| (*name, package_version(name)))
            .collect();
        DoctorReport {
            os_pretty,
            kernel: command_line("uname", &["-r"]),
            rustc: command_line("rustc", &["--version"]),
            cargo: command_line("cargo", &["--version"]),
            node: command_line("node", &["--version"]),
            pnpm: command_line("pnpm", &["--version"]),
            packages,
            gpu: gpu_lines(),
            opengl_renderer: opengl_renderer(),
        }
    }

    fn line(label: &str, value: Option<&str>) -> String {
        match value {
            Some(value) => format!("{label}: {value}\n"),
            None => format!("{label}: não disponível\n"),
        }
    }

    /// Formata o relatório para saída humana (não é um log `tracing`).
    pub fn render(report: &DoctorReport) -> String {
        let mut out = String::from("fw doctor — diagnóstico do ambiente\n\n");
        out.push_str(&line("OS", report.os_pretty.as_deref()));
        out.push_str(&line("Kernel", report.kernel.as_deref()));
        out.push_str(&line("rustc", report.rustc.as_deref()));
        out.push_str(&line("cargo", report.cargo.as_deref()));
        out.push_str(&line("node", report.node.as_deref()));
        out.push_str(&line("pnpm", report.pnpm.as_deref()));
        out.push('\n');
        out.push_str("Pacotes (versão instalada):\n");
        for (name, version) in &report.packages {
            out.push_str(&line(&format!("  {name}"), version.as_deref()));
        }
        out.push('\n');
        out.push_str(&line("GPU", report.gpu.as_deref()));
        out.push_str(&line("OpenGL renderer", report.opengl_renderer.as_deref()));
        out
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_os_release() {
            let content =
                "NAME=\"Debian GNU/Linux\"\nPRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\n";
            assert_eq!(
                os_pretty_from(content),
                Some("Debian GNU/Linux 13 (trixie)".to_owned())
            );
            assert_eq!(os_pretty_from("NAME=x\n"), None);
        }

        #[test]
        fn renders_missing_values_without_panicking() {
            let report = DoctorReport {
                packages: vec![("libwebkitgtk-6.0-4", None)],
                ..DoctorReport::default()
            };
            let rendered = render(&report);
            assert!(rendered.contains("fw doctor"));
            assert!(rendered.contains("OS: não disponível"));
            assert!(rendered.contains("  libwebkitgtk-6.0-4: não disponível"));
        }

        #[test]
        fn renders_collected_values() {
            let report = DoctorReport {
                os_pretty: Some("Debian GNU/Linux 13 (trixie)".to_owned()),
                rustc: Some("rustc 1.85.1".to_owned()),
                ..DoctorReport::default()
            };
            let rendered = render(&report);
            assert!(rendered.contains("OS: Debian GNU/Linux 13 (trixie)"));
            assert!(rendered.contains("rustc: rustc 1.85.1"));
            assert!(rendered.contains("cargo: não disponível"));
        }
    }
}
