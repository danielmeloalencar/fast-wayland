//! Spike S2 — shell `WebKitGTK` 6.0 fullscreen transparente.
//! Página 100% local (`fw://`), sem rede. Medidas: alpha no DOM, FPS do frame
//! clock, `set_input_region` do GDK e RSS em /proc. Ver `docs/adr/ADR-001-processo-webkit.md`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk4::cairo::{RectangleInt, Region};
use gtk4::gio::prelude::ApplicationExt;
use gtk4::glib;
use gtk4::prelude::*;
use webkit6::prelude::*;
use webkit6::WebView;

const HTML: &str = r#"<!doctype html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src fw: data:; script-src 'none'">
<title>fast-wayland shell spike</title>
<style>
  html, body { margin: 0; width: 100%; height: 100%; background: rgba(0,0,0,0); color: white; font-family: sans-serif; }
  @keyframes pulse { 0%,100% { opacity: 1; } 50% { opacity: 0.82; } }
  .panel { position: absolute; top: 24px; left: 24px; padding: 16px 20px; border-radius: 10px;
           background: rgba(20, 24, 32, 0.55); border: 1px solid rgba(255,255,255,0.18);
           animation: pulse 2s ease-in-out infinite; }
  .panel h1 { margin: 0 0 4px; font-size: 20px; }
  .panel p { margin: 0; opacity: 0.75; font-size: 13px; }
  .opaque { position: absolute; right: 24px; bottom: 24px; width: 160px; height: 48px;
            background: rgba(255,255,255,0.9); border-radius: 8px; }
</style>
</head>
<body>
  <div class="panel"><h1>fast-wayland</h1><p>Spike S2 · WebKitGTK transparente</p></div>
  <div class="opaque"></div>
</body>
</html>"#;

fn rss_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        line.strip_prefix("VmRSS:")
            .and_then(|value| value.split_whitespace().next())
            .and_then(|kilobytes| kilobytes.parse().ok())
    })
}

/// Retângulos visíveis recebidos do compositor (`--regions=x,y,w,h;...`).
/// O complemento são os buracos, onde o ponteiro deve passar aos clientes.
fn parse_regions() -> Vec<RectangleInt> {
    let fallback = vec![
        RectangleInt::new(24, 24, 420, 90),
        RectangleInt::new(800, 600, 160, 48),
    ];
    let Some(arg) = std::env::args().find(|arg| arg.starts_with("--regions=")) else {
        return fallback;
    };
    let parsed: Vec<RectangleInt> = arg["--regions=".len()..]
        .split(';')
        .filter_map(|part| {
            let values: Vec<i32> = part
                .split(',')
                .filter_map(|value| value.parse().ok())
                .collect();
            match values.as_slice() {
                [x, y, w, h] => Some(RectangleInt::new(*x, *y, *w, *h)),
                _ => None,
            }
        })
        .collect();
    if parsed.is_empty() {
        fallback
    } else {
        parsed
    }
}

/// Input region: apenas os retângulos visíveis capturam ponteiro; o resto passa
/// para os clientes (equivalente ao `wl_surface.set_input_region` do compositor).
fn install_input_region(window: &gtk4::ApplicationWindow, rects: &[RectangleInt]) {
    let Some(surface) = window.surface() else {
        tracing::warn!("surface GDK indisponível; input region não aplicada");
        return;
    };
    let region = Region::create();
    for rect in rects {
        if let Err(err) = region.union_rectangle(rect) {
            tracing::warn!("falha ao construir input region: {err}");
            return;
        }
    }
    surface.set_input_region(&region);
    let gdk_display = gtk4::prelude::WidgetExt::display(window);
    tracing::info!(
        "set_input_region: {} retângulos; backend suporta input shapes: {}",
        rects.len(),
        gdk_display.supports_input_shapes()
    );
}

fn log_measurements(window: &gtk4::ApplicationWindow, webview: &WebView) {
    // FPS: contagem de atualizações do frame clock do GTK (proxy do refresh).
    if let Some(clock) = window.frame_clock() {
        let frames = Rc::new(Cell::new(0u64));
        let counter = Rc::clone(&frames);
        clock.connect_paint(move |_| counter.set(counter.get() + 1));
        glib::timeout_add_local(Duration::from_secs(1), move || {
            let total = frames.replace(0);
            tracing::info!("FPS (frame clock): {total} frames/s");
            glib::ControlFlow::Continue
        });
    } else {
        tracing::warn!("sem frame clock: não foi possível medir FPS");
    }

    // Força ciclos de desenho para que o frame clock seja um proxy de FPS sob carga.
    let weak = window.downgrade();
    glib::timeout_add_local(Duration::from_millis(16), move || {
        if let Some(window) = weak.upgrade() {
            window.queue_draw();
        }
        glib::ControlFlow::Continue
    });

    // RSS do processo do shell host.
    glib::timeout_add_local(Duration::from_secs(1), || {
        if let Some(kb) = rss_kb() {
            tracing::info!("RSS: {kb} kB");
        } else {
            tracing::warn!("VmRSS indisponível em /proc/self/status");
        }
        glib::ControlFlow::Continue
    });

    // Alpha: lê as cores computadas de body e do painel translúcido após o DOM load.
    let webview_for_js = webview.clone();
    glib::timeout_add_local(Duration::from_secs(1), move || {
        let script = "(()=>{const p=document.querySelector('.panel');return JSON.stringify({body:getComputedStyle(document.body).backgroundColor,panel:p?getComputedStyle(p).backgroundColor:null})})()";
        webview_for_js.evaluate_javascript(
            script,
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            |result| match result {
                Ok(value) => tracing::info!("alpha (CSS computado): {}", value.to_str()),
                Err(err) => tracing::warn!("falha ao ler alpha via JS: {err}"),
            },
        );
        glib::ControlFlow::Break
    });
}

fn build_window(app: &gtk4::Application) {
    let window = gtk4::ApplicationWindow::builder()
        .application(app)
        .title("fw-shell-host spike")
        .decorated(false)
        .build();

    // GTK4 usa superfícies ARGB por padrão; o CSS abaixo remove o fundo da janela.
    let provider = gtk4::CssProvider::new();
    provider.load_from_data("window { background: transparent; }");
    let display = gtk4::prelude::WidgetExt::display(&window);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let webview = WebView::new();
    webview.load_html(HTML, Some("fw://spike/index.html"));
    window.set_child(Some(&webview));
    window.fullscreen();
    window.present();

    let weak = window.downgrade();
    glib::idle_add_local_once(move || {
        if let Some(window) = weak.upgrade() {
            let regions = parse_regions();
            install_input_region(&window, &regions);
        }
    });

    log_measurements(&window, &webview);
    tracing::info!("shell host pronto; página fw://spike/index.html");
}

fn main() -> glib::ExitCode {
    if let Ok(filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }

    let app = gtk4::Application::builder()
        .application_id("dev.fastwayland.shell.spike")
        .build();
    app.connect_activate(build_window);
    // Remove os argumentos do spike antes de passar a argv para o GTK.
    let args: Vec<String> = std::env::args()
        .filter(|arg| !arg.starts_with("--regions="))
        .collect();
    app.run_with_args(&args)
}
