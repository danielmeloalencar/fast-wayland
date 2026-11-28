//! `fw-shell-host` produtivo (M3-01) — `WebKitGTK` 6.0, uma página por output.
//! Conteúdo apenas `fw://` com CSP restritiva; ponte IPC com o compositor via
//! `fw-ipc`; nenhuma rede. Ver `docs/adr/ADR-001-processo-webkit.md`.

mod ipc;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk4::cairo::{RectangleInt, Region};
use gtk4::gio::prelude::ApplicationExt;
use gtk4::glib;
use gtk4::prelude::*;
use ipc::ShellBridge;
use webkit6::prelude::*;
use webkit6::{UserContentInjectedFrames, UserScript, UserScriptInjectionTime, WebView};

thread_local! {
    /// Mantém as conexões IPC vivas enquanto a aplicação GTK existir.
    static BRIDGES: RefCell<Vec<Rc<RefCell<ShellBridge>>>> = const { RefCell::new(Vec::new()) };
}

const HTML: &str = r#"<!doctype html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src fw: data:; connect-src 'none'">
<title>fast-wayland · hello · decorated window</title>
<style>
  html, body { margin: 0; width: 100%; height: 100%; background: rgba(0,0,0,0);
               color: #f4f6fb; font: 13px/1.5 system-ui, sans-serif; }
  [hidden] { display: none !important; }
  .panel { position: absolute; top: 24px; left: 24px; padding: 14px 18px; border-radius: 12px;
           background: rgba(18, 22, 30, 0.62); border: 1px solid rgba(255,255,255,0.18); }
  h1 { margin: 0 0 6px; font-size: 17px; }
  .row { opacity: 0.82; }
  button { padding: 4px 10px; border-radius: 6px; border: 1px solid #7aa2f7;
           background: rgba(122,162,247,0.18); color: inherit; cursor: pointer; }
  .frame { position: absolute; border: 1px solid rgba(160,190,255,0.55); border-radius: 9px;
           box-shadow: 0 10px 32px rgba(0,0,0,0.35); overflow: hidden; }
  #bar { height: 34px; display: flex; align-items: center; gap: 8px; padding: 0 8px;
         background: rgba(28, 34, 46, 0.92); cursor: grab; user-select: none; }
  #bar:active { cursor: grabbing; }
  #bar-title { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  #bar button { padding: 2px 9px; }
  .surface-hole { position: absolute; inset: 35px 1px 1px 1px; pointer-events: none; }
</style>
</head>
<body>
  <div class="panel" id="panel">
    <h1 id="title">fast-wayland · hello</h1>
    <div class="row" id="windows">janelas: …</div>
    <div class="row" id="workspace">workspace: …</div>
    <div class="row" id="event">atalho: …</div>
    <button id="probe">testar comando focus</button>
  </div>
  <div class="frame" id="frame" hidden>
    <div id="bar">
      <span id="bar-title">…</span>
      <button id="btn-min" title="minimizar">–</button>
      <button id="btn-max" title="maximizar/restaurar">□</button>
      <button id="btn-close" title="fechar">×</button>
    </div>
    <div class="surface-hole" id="client-area" data-fw-hole="primary"></div>
  </div>
<script>
  const SHELL_APP_ID = 'dev.fastwayland.shell';
  let state = { windows: {}, workspaces: {}, outputs: {}, urgency: {} };
  let frameId = null;
  let tested = false;
  // Durante o grab, somente window:grab move a moldura; patches confirmam o
  // cliente depois e não podem reposicionar o DOM com uma geometria antiga.
  let grabbingId = null;
  let pendingGrab = null;
  let grabFramePending = false;
  // O proxy escondeu a moldura; patches recebidos durante o arrasto não podem
  // torná-la visível na posição antiga.
  let proxyHiding = false;
  const $ = (id) => document.getElementById(id);
  // Apps CSD (ex.: GNOME Calculator) já desenham sua própria barra: não
  // dobrar a moldura. O compositor publica `decorations` no modelo (M5-03+).
  const clientWindow = () => Object.values(state.windows || {})
    .find((window) => window.app_id !== SHELL_APP_ID && !window.minimized
                      && window.decorations !== 'client');

  function maybeTestCommand() {
    if (tested) return;
    const client = clientWindow();
    if (!client) { window.__fwLastResult = 'sem cliente: ' + Object.keys(state.windows).length; return; }
    tested = true;
    window.__fwLastResult = 'iniciado';
    const id = client.id;
    window.fw.command('focus', { id })
      .then((result) => {
        window.__fwLastResult = 'ok ' + JSON.stringify(result);
        return window.fw.command('maximize', { id, enabled: true });
      })
      .then(() => { moveFrameBy(12, 8); return new Promise((resolve) => setTimeout(resolve, 250)); })
      .then(() => window.fw.command('maximize', { id, enabled: false }))
      .then(() => { window.__fwLastResult += ' | demo: max/move/restore ok'; })
      .catch((error) => { window.__fwLastResult = 'erro ' + error.message; });
  }

  function moveFrameBy(dx, dy) {
    if (!frameId || !state.windows[frameId] || window.__fwGeoPending) return;
    const g = state.windows[frameId].geometry;
    const serial = (window.__fwGeoSerial || 0) + 1;
    window.__fwGeoSerial = serial;
    window.__fwGeoPending = true;
    const frame = $('frame');
    // Moldura DOM primeiro; ack só no próximo frame (ADR-003).
    frame.style.left = (g.x + dx) + 'px';
    frame.style.top = (g.y + dy) + 'px';
    sendHoles();
    window.fw.command('set_geometry', {
      id: frameId, x: Math.round(g.x + dx), y: Math.round(g.y + dy),
      width: Math.round(g.width), height: Math.round(g.height), serial: serial
    }).then(() => new Promise((resolve) => {
      let done = false;
      const finish = () => {
        if (done) return;
        done = true;
        window.fw.ack(serial);
        resolve();
      };
      requestAnimationFrame(finish);
      // Um fallback curto confirmaria antes de o WebKit pintar.
      setTimeout(finish, 50);
    })).then(() => {
      window.__fwGeoPending = false;
      window.__fwLastTx = serial;
    }).catch((error) => {
      window.__fwGeoPending = false;
      window.__fwLastResult = 'geo erro: ' + error.message;
    });
  }

  function applyGrabFrame() {
    grabFramePending = false;
    const grab = pendingGrab;
    pendingGrab = null;
    if (!grab || grabbingId === null) return;
    positionFrame(grab.geometry);
    sendHoles();
    // O ack autoriza o commit DESTA pintura. Esperar um segundo rAF deixava
    // a superfície um quadro inteiro atrás da moldura durante movimentos rápidos.
    // O Rust ainda só aplica após um wl_surface.commit posterior ao ack.
    if (grab.serial !== undefined && grab.serial !== null) window.fw.ack(grab.serial);
  }

  let lastHoles = '';
  function sendHoles() {
    const rects = ['panel', 'bar'].map((id) => {
      const element = $(id);
      if (!element || element.hidden) return null;
      const r = element.getBoundingClientRect();
      return { x: Math.round(r.left), y: Math.round(r.top),
               width: Math.round(r.width), height: Math.round(r.height) };
    }).filter((rect) => rect && rect.width > 0 && rect.height > 0);
    const encoded = JSON.stringify(rects);
    if (encoded === lastHoles) return;
    lastHoles = encoded;
    if (rects.length) window.fw.holes('main', rects);
  }

  const BAR_HEIGHT = 34;
  let lastMaximized = false;
  function positionFrame(g, maximized = lastMaximized) {
    const frame = $('frame');
    frame.style.left = g.x + 'px';
    if (maximized) {
      // Maximizado: a janela ocupa o output; a barra fica dentro do topo.
      frame.style.top = g.y + 'px';
      frame.style.height = g.height + 'px';
    } else {
      // Normal: barra ACIMA do cliente, sem cobrir conteúdo.
      frame.style.top = (g.y - BAR_HEIGHT) + 'px';
      frame.style.height = (g.height + BAR_HEIGHT) + 'px';
    }
    frame.style.width = g.width + 'px';
  }

  function renderFrame() {
    const window = clientWindow();
    const frame = $('frame');
    if (!window) { proxyHiding = false; frame.hidden = true; sendHoles(); return; }
    if (!proxyHiding) frame.hidden = false;
    lastMaximized = Boolean(window.maximized);
    if (grabbingId !== window.id) {
      positionFrame(window.geometry || { x: 0, y: 0, width: 1, height: 1 });
      sendHoles();
    }
    $('bar-title').textContent = window.title || window.app_id;
    $('btn-max').textContent = window.maximized ? '❐' : '□';
    frameId = window.id;
  }

  function render() {
    $('windows').textContent = 'janelas: ' + Object.keys(state.windows).length;
    const active = Object.values(state.workspaces || {}).find((workspace) => workspace.active);
    $('workspace').textContent = 'workspace: ' + (active ? active.name : '—');
    renderFrame();
  }

  document.addEventListener('fw-message', (event) => {
    const message = event.detail;
    if (message.type === 'snapshot') { state = message.state || state; render(); maybeTestCommand(); }
    if (message.type === 'patch') {
      for (const patch of message.patches) {
        const slice = state[patch.slice] || (state[patch.slice] = {});
        if (patch.op === 'remove') delete slice[patch.key];
        else slice[patch.key] = patch.value;
      }
      render();
      maybeTestCommand();
    }
    if (message.type === 'event' && message.name === 'keybind') {
      $('event').textContent = 'atalho: n=' + (message.data && message.data.n !== undefined ? message.data.n : '?');
    }
    if (message.type === 'event' && message.name === 'window:grab'
        && message.data && message.data.id === frameId) {
      grabbingId = frameId;
      if (message.data.proxy) {
        // O compositor já capturou a moldura. Escondê-la antes do ack garante
        // que o proxy nunca desenhe em cima de uma cópia ainda visível.
        proxyHiding = true;
        $('frame').hidden = true;
        sendHoles();
        const serial = message.data.proxy_serial;
        if (serial !== undefined && serial !== null) {
          requestAnimationFrame(() => window.fw.ack(serial));
        }
        return;
      }
      if (message.data.geometry) {
        // Coalesce motion events: só a posição mais nova importa neste quadro.
        pendingGrab = message.data;
        if (!grabFramePending) {
          grabFramePending = true;
          requestAnimationFrame(applyGrabFrame);
        }
      }
    }
    if (message.type === 'event' && message.name === 'window:grab-end'
        && message.data && message.data.id === frameId) {
      grabbingId = null;
      pendingGrab = null;
      if (message.data.geometry) positionFrame(message.data.geometry);
      if (message.data.proxy_finish_serial !== undefined
          && message.data.proxy_finish_serial !== null) {
        proxyHiding = false;
        $('frame').hidden = false;
        sendHoles();
        const serial = message.data.proxy_finish_serial;
        requestAnimationFrame(() => window.fw.ack(serial));
      }
    }
  });

  $('probe').addEventListener('click', () => maybeTestCommand());
  $('btn-close').addEventListener('click', () => frameId && window.fw.command('close', { id: frameId }));
  $('btn-min').addEventListener('click', () => frameId && window.fw.command('minimize', { id: frameId, enabled: true }));
  $('btn-max').addEventListener('click', () => {
    if (!frameId || !state.windows[frameId]) return;
    window.fw.command('maximize', { id: frameId, enabled: !state.windows[frameId].maximized });
  });
  // Arrasto feito pelo compositor (grab): evita ida-e-volta por comando a
  // cada pointermove e mantém moldura/superfície alinhadas.
  $('bar').addEventListener('pointerdown', (event) => {
    if (event.target.closest('button') || !frameId) return;
    const rect = $('frame').getBoundingClientRect();
    window.fw.command('start_move', {
      id: frameId,
      frame: {
        x: Math.round(rect.left), y: Math.round(rect.top),
        width: Math.round(rect.width), height: Math.round(rect.height)
      }
    });
  });
  window.addEventListener('load', () => setTimeout(sendHoles, 300));
  window.addEventListener('resize', sendHoles);
  render();
  window.__fwReplay();
  window.webkit.messageHandlers.fw.postMessage('ready');
</script>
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
fn parse_regions() -> Vec<RectangleInt> {
    let fallback = vec![
        RectangleInt::new(24, 24, 420, 140),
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
    tracing::info!("set_input_region: {} retângulo(s) aplicado(s)", rects.len());
}

fn log_measurements(window: &gtk4::ApplicationWindow) {
    let Some(clock) = window.frame_clock() else {
        tracing::warn!("sem frame clock: FPS indisponível");
        return;
    };
    let frames = Rc::new(std::cell::Cell::new(0u64));
    let counter = Rc::clone(&frames);
    clock.connect_paint(move |_| counter.set(counter.get() + 1));
    let meter = Rc::clone(&frames);
    glib::timeout_add_local(Duration::from_secs(1), move || {
        let total = meter.replace(0);
        tracing::info!("FPS (frame clock): {total} frames/s");
        glib::ControlFlow::Continue
    });
    glib::timeout_add_local(Duration::from_secs(1), || {
        if let Some(kb) = rss_kb() {
            tracing::info!("RSS: {kb} kB");
        }
        glib::ControlFlow::Continue
    });
}

// Configuração da página e do bridge de um output, mantida junta para clareza.
#[allow(clippy::too_many_lines)]
fn build_window(
    app: &gtk4::Application,
    output_index: usize,
    monitor: Option<&gtk4::gdk::Monitor>,
) {
    let window = gtk4::ApplicationWindow::builder()
        .application(app)
        .title(format!("fw-shell-host · output {output_index}"))
        .decorated(false)
        .build();

    let provider = gtk4::CssProvider::new();
    provider.load_from_data("window, webview { background: transparent; }");
    let display = gtk4::prelude::WidgetExt::display(&window);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let webview = WebView::new();
    // WebKit pinta branco por padrão; sem isto o shell cobre os clientes.
    webview.set_background_color(&gtk4::gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));
    let content = webview
        .user_content_manager()
        .expect("user content manager");
    content.add_script(&UserScript::new(
        ipc::BOOTSTRAP_JS,
        UserContentInjectedFrames::AllFrames,
        UserScriptInjectionTime::Start,
        &[],
        &[],
    ));
    content.register_script_message_handler("fw", None);

    match ShellBridge::connect(&webview) {
        Ok(bridge) => {
            let weak_window = window.downgrade();
            bridge.borrow_mut().set_holes_handler(move |regions| {
                let rects: Vec<RectangleInt> = regions
                    .iter()
                    .map(|region| {
                        RectangleInt::new(region.x, region.y, region.width, region.height)
                    })
                    .collect();
                if let Some(window) = weak_window.upgrade() {
                    install_input_region(&window, &rects);
                }
            });
            let weak = ipc::BridgeRef::clone(&Rc::downgrade(&bridge));
            content.connect_script_message_received(None, move |_, value| {
                let text = value.to_str();
                if text.as_str() == "ready" {
                    if let Some(bridge) = weak.upgrade() {
                        bridge.borrow_mut().mark_ready();
                    }
                    return;
                }
                let Some(message) = ipc::parse_from_js(value) else {
                    return;
                };
                if let Some(bridge) = weak.upgrade() {
                    if let Err(err) = bridge.borrow_mut().send(&message) {
                        tracing::warn!("IPC: falha ao enviar mensagem do JS: {err}");
                    }
                }
            });
            BRIDGES.with(|bridges| bridges.borrow_mut().push(bridge));
        }
        Err(err) => tracing::warn!("IPC indisponível (modo somente UI): {err}"),
    }

    // Evidência do bridge: lê o resultado do comando `focus` feito pelo JS.
    let probe = webview.clone();
    glib::timeout_add_local_once(Duration::from_secs(4), move || {
        probe.evaluate_javascript(
            "window.__fwLastResult || 'sem janela/resultado'",
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            |result| match result {
                Ok(value) => tracing::info!("bridge JS → IPC: {}", value.to_str()),
                Err(err) => tracing::warn!("falha ao ler resultado do bridge: {err}"),
            },
        );
    });

    // Durante o `--grab-test`, o proxy deve manter a moldura escondida mesmo
    // com patches chegando (regressão do fantasma na posição antiga).
    let probe_hidden = webview.clone();
    glib::timeout_add_local_once(Duration::from_millis(2200), move || {
        probe_hidden.evaluate_javascript(
            "\"hidden=\" + document.getElementById('frame').hidden + \"|left=\" + document.getElementById('frame').style.left",
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            |result| match result {
                Ok(value) => tracing::info!("moldura durante grab sintético: {}", value.to_str()),
                Err(err) => tracing::warn!("falha ao ler moldura durante grab: {err}"),
            },
        );
    });

    // Evidência da fatia vertical: moldura DOM sobre a janela do cliente.
    let probe_frame = webview.clone();
    glib::timeout_add_local_once(Duration::from_secs(4), move || {
        probe_frame.evaluate_javascript(
            "document.getElementById('frame').hidden + '|' + document.getElementById('bar-title').textContent + '|dom=' + document.getElementById('frame').style.left + '|geo=' + (state.windows[frameId] ? state.windows[frameId].geometry.x : '-') + '|tx=' + (window.__fwLastTx || '-')",
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            |result| match result {
                Ok(value) => tracing::info!("fatia vertical (moldura DOM): {}", value.to_str()),
                Err(err) => tracing::warn!("falha ao ler moldura DOM: {err}"),
            },
        );
    });

    // Evidência de eventos do compositor (keybind) chegando à página.
    let probe_events = webview.clone();
    glib::timeout_add_local_once(Duration::from_secs(5), move || {
        probe_events.evaluate_javascript(
            "document.getElementById('event').textContent",
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            |result| match result {
                Ok(value) => tracing::info!("bridge IPC → JS: {}", value.to_str()),
                Err(err) => tracing::warn!("falha ao ler evento no bridge: {err}"),
            },
        );
    });

    match std::env::var("FW_DEV_URL") {
        Ok(url) if !url.is_empty() => {
            tracing::info!("modo dev: carregando {url} (HMR sem reiniciar a sessão)");
            webview.load_uri(&url);
        }
        _ => webview.load_html(HTML, Some("fw://hello/index.html")),
    }
    window.set_child(Some(&webview));
    if let Some(monitor) = monitor {
        window.fullscreen_on_monitor(monitor);
    } else {
        window.fullscreen();
    }
    window.present();

    let weak = window.downgrade();
    glib::idle_add_local_once(move || {
        if let Some(window) = weak.upgrade() {
            install_input_region(&window, &parse_regions());
        }
    });
    log_measurements(&window);
    tracing::info!("shell host pronto: fw://hello/index.html (output {output_index})");
}

fn build_windows(app: &gtk4::Application) {
    let Some(display) = gtk4::gdk::Display::default() else {
        build_window(app, 0, None);
        return;
    };
    let monitors = display.monitors();
    let count = monitors.n_items();
    if count == 0 {
        build_window(app, 0, None);
        return;
    }
    for index in 0..count {
        let monitor = monitors
            .item(index)
            .and_then(|item| item.downcast::<gtk4::gdk::Monitor>().ok());
        build_window(app, index as usize, monitor.as_ref());
    }
}

fn main() -> glib::ExitCode {
    if let Ok(filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }

    let app = gtk4::Application::builder()
        .application_id("dev.fastwayland.shell")
        .build();
    app.connect_activate(build_windows);
    let args: Vec<String> = std::env::args()
        .filter(|arg| !arg.starts_with("--regions="))
        .collect();
    app.run_with_args(&args)
}
