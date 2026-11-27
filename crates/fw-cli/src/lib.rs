//! `fw-cli` — utilitários do comando `fw`.
//!
//! `fw doctor` é um diagnóstico read-only do ambiente; `fw session` cuida da
//! instalação da sessão Wayland e da unidade systemd --user (M1-09).

pub mod session;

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
        /// Versão do módulo do kernel lida de `/sys/module/nvidia/version`
        /// (fallback: `/proc/driver/nvidia/version`) — INF-04.
        pub nvidia_kernel: Option<String>,
        /// Versão do userspace reportada por `nvidia-smi`.
        pub nvidia_userspace: Option<String>,
        pub nvidia_drm_modeset: Option<String>,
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

    pub fn command_output(program: &str, args: &[&str]) -> Option<String> {
        let output = Command::new(program).args(args).output().ok()?;
        if !output.status.success() {
            return None;
        }
        String::from_utf8(output.stdout).ok()
    }

    pub fn command_line(program: &str, args: &[&str]) -> Option<String> {
        command_output(program, args).and_then(|text| first_line(&text))
    }

    /// Primeiro token `X.Y.Z` de um texto (ex.: `620.70.10` em
    /// `NVRM version: ... 620.70.10 Release Build ...`).
    pub fn dotted_version(text: &str) -> Option<String> {
        text.split_whitespace()
            .find(|token| {
                let parts: Vec<&str> = token.split('.').collect();
                parts.len() == 3
                    && parts.iter().all(|part| {
                        !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
                    })
            })
            .map(str::to_owned)
    }

    pub fn nvidia_userspace_version_from(smi_output: &str) -> Option<String> {
        smi_output
            .lines()
            .find(|line| line.contains("NVIDIA-SMI"))
            .and_then(dotted_version)
    }

    pub fn nvidia_kernel_version_from(proc_version: &str) -> Option<String> {
        dotted_version(proc_version)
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

    fn nvidia_kernel_version() -> Option<String> {
        // O módulo carregado é a autoridade: o pacote instalado pode divergir.
        std::fs::read_to_string("/sys/module/nvidia/version")
            .ok()
            .and_then(|text| dotted_version(&text))
            .or_else(|| {
                std::fs::read_to_string("/proc/driver/nvidia/version")
                    .ok()
                    .and_then(|text| nvidia_kernel_version_from(&text))
            })
    }

    fn nvidia_drm_modeset() -> Option<String> {
        std::fs::read_to_string("/sys/module/nvidia_drm/parameters/modeset")
            .ok()
            .and_then(|text| first_line(&text))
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
            nvidia_kernel: nvidia_kernel_version(),
            nvidia_userspace: command_output("nvidia-smi", &[])
                .and_then(|text| nvidia_userspace_version_from(&text)),
            nvidia_drm_modeset: nvidia_drm_modeset(),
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
        out.push_str(&line(
            "NVIDIA kernel module",
            report.nvidia_kernel.as_deref(),
        ));
        out.push_str(&line(
            "NVIDIA userspace (nvidia-smi)",
            report.nvidia_userspace.as_deref(),
        ));
        out.push_str(&line(
            "nvidia-drm modeset",
            report.nvidia_drm_modeset.as_deref(),
        ));
        if let (Some(kernel), Some(userspace)) = (
            report.nvidia_kernel.as_deref(),
            report.nvidia_userspace.as_deref(),
        ) {
            if kernel != userspace {
                out.push_str(&format!(
                    "⚠ NVIDIA userspace/kernel divergentes: {userspace} ≠ {kernel}\n"
                ));
            }
        }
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

        #[test]
        fn parses_nvidia_versions() {
            let proc_version = "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  620.70.10  Release Build  (root@daniel-pc)  sex 27 nov 2026 10:08:45 -03\nGCC version:  gcc version 14.2.0 (Debian 14.2.0-19)\n";
            assert_eq!(
                nvidia_kernel_version_from(proc_version),
                Some("620.70.10".to_owned())
            );
            let smi = "Fri Nov 27 15:23:01 2026\n| NVIDIA-SMI 620.70.10    KMD Version: 620.70.10    CUDA UMD Version: 13.5 |\n";
            assert_eq!(
                nvidia_userspace_version_from(smi),
                Some("620.70.10".to_owned())
            );
            assert_eq!(nvidia_userspace_version_from("sem GPU"), None);
        }

        #[test]
        fn renders_nvidia_kernel_and_divergence() {
            let divergente = DoctorReport {
                nvidia_kernel: Some("620.70.10".to_owned()),
                nvidia_userspace: Some("550.163.01".to_owned()),
                nvidia_drm_modeset: Some("Y".to_owned()),
                ..DoctorReport::default()
            };
            let rendered = render(&divergente);
            assert!(rendered.contains("NVIDIA kernel module: 620.70.10"));
            assert!(rendered.contains("NVIDIA userspace (nvidia-smi): 550.163.01"));
            assert!(rendered.contains("nvidia-drm modeset: Y"));
            assert!(rendered.contains("divergentes"));

            let coerente = DoctorReport {
                nvidia_userspace: Some("620.70.10".to_owned()),
                ..divergente
            };
            assert!(!render(&coerente).contains("divergentes"));
        }
    }
}
