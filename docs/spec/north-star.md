# NORTH STAR — como deve ser um desktop feito com fast-wayland
 
> **Este arquivo é normativo.** É o contrato de DX do SDK. Regras para agentes:
> 1. O código abaixo é o **alvo**: o SDK é julgado por quão perto ele roda *sem alterações*.
> 2. Cada bloco `tsx` marcado `// @conformance` é extraído por `scripts/conformance.sh` e compilado (typecheck) contra `packages/react` e executado no `fw-mock` (tarefa M4-10). Se o código do SDK divergir, **corrija o SDK**, não o exemplo — a menos que haja ADR mudando a API.
> 3. Nomes de hooks/componentes/props aqui são a API pública v1. APIs marcadas **(proposta)** podem ser refinadas em M4/M5, sempre registrando o ADR e atualizando este arquivo.
> 4. Nada aqui implementa o compositor: o JS só descreve aparência e política. Mecanismo (mover, redimensionar, compor, input) é Rust.
 
## Modelo mental (3 regras)
1. **Rust/Smithay** = compositor de verdade: superfícies Wayland, input, DRM/KMS, protocolos.
2. **React/HTML/CSS (WebKit do sistema)** = tudo que não é pixel de app: decoração, painel, widgets, launcher, notificações, lock. CSS e DOM completos.
3. `<Window.Surface />` é um "buraco" no layout onde o compositor encaixa a superfície do cliente. Você posiciona e decora; **nunca** renderiza o app.
## Diferenças em relação ao rascunho "fastshell" original
- Pacote: `fast-wayland` (não `fastshell`).
- DOM e CSS **completos** (WebKit). Exceção: `backdrop-filter` não enxerga janelas de apps → use `<Backdrop>`.
- `useState` é **por output** (cada monitor tem sua página). Estado de desktop compartilhado entre monitores: `useSharedState` / `usePersistedState`.
- Arrasto de janela passa pelo JS com sincronização por transação (ARCHITECTURE §5).
## Estrutura de um projeto
```
src/
├─ main.tsx
├─ MyDesktop.tsx
├─ state/DesktopContext.tsx      ← Context API: estado do SEU desktop
├─ windows/AppWindow.tsx         ← decoração (moldura, barra de título, botões)
├─ windows/SnapAssist.tsx        ← política de snap (JS), mecanismo é do Rust
├─ shell/Taskbar.tsx             ← barra, workspaces, tray, relógio
├─ shell/Widgets.tsx             ← wallpaper e widgets
├─ shell/Overlays.tsx            ← launcher, notificações, lock, overview
├─ shell/Shortcuts.tsx
├─ layouts/myGrid.ts             ← layout customizado (função pura)
└─ theme.css
fw.config.ts                     ← permissões e metadados do desktop
```
 
## O que o SDK entrega no contexto (estado vivo, sincronizado do compositor por diff)
```ts
interface WindowState {
  id: string; appId: string; title: string; icon: string; pid: number;
  workspaceId: string; outputId: string;
  geometry: Rect; focused: boolean; minimized: boolean; maximized: boolean;
  fullscreen: boolean; floating: boolean; urgent: boolean;
  decorations: "server" | "client";
  // comandos: assíncronos, com atualização otimista (rollback se o compositor recusar)
  focus(): void; close(): void; minimize(): void; toggleMaximize(): void;
  toggleFullscreen(): void; moveToWorkspace(id: string): void;
  setGeometry(r: Rect): void;                    // (proposta) usado por snap/layouts
  // frame opcional habilita o proxy do compositor (ADR-008); ausência usa ADR-003
  startMove(frame?: Rect): void; startResize(edge: Edge): void;
}
interface Workspace    { id; index; name; outputId; focus(); rename(n); remove(); }
interface Output       { id; name; width; height; scale; primary; workArea: Rect; setScale(s); }
interface Notification { id; appName; summary; body; icon; actions: {id; label}[]; urgency; timeout; invoke(actionId); invokeDefault(); dismiss(); }
interface TrayItem     { id; title; icon; activate(); secondary(); openMenu(); }
interface AppEntry     { id; name; icon; categories; launch(); }
// (proposta) arrasto interativo — eventos do compositor para o JS decidir snap
interface WindowGrab   { active: boolean; window?: WindowState; pointer: {x:number;y:number}; outputId: string; end(rect?: Rect): void }
```
Hooks: `useWindows(sel?)`, `useWindow()`, `useWorkspaces()`, `useActiveWorkspace()`, `useOutput()`, `useOutputs()`, `useApps({query,limit})`, `useTray()`, `useNotifications()`, `useSession()`, `useClock(ms)`, `useKeybind(combo, fn)`, `usePersistedState(key, init)`, `useSharedState(key, init)`, `useShell()`, `useWindowGrab()` (proposta). Serviços (M6): `useBattery/useNetwork/useAudio/useBrightness/useMedia`.
 
---
## 1. `main.tsx`
```tsx
// @conformance
import { Shell } from "fast-wayland";
import { DesktopProvider } from "./state/DesktopContext";
import { MyDesktop } from "./MyDesktop";
import "./theme.css";
 
Shell.mount(
  <DesktopProvider>
    <MyDesktop />
  </DesktopProvider>
);
// fw dev  → compositor aninhado numa janela, com HMR
// fw run  → sessão real no TTY
```
 
## 2. `MyDesktop.tsx` — a árvore é o desktop
```tsx
// @conformance
import { Outputs, Desktop, Layer, WindowLayer } from "fast-wayland";
import { floating, tiling } from "fast-wayland/layouts";
import { useDesktop } from "./state/DesktopContext";
import { AppWindow } from "./windows/AppWindow";
import { SnapAssist } from "./windows/SnapAssist";
import { Taskbar } from "./shell/Taskbar";
import { Wallpaper, ClockWidget, MediaWidget } from "./shell/Widgets";
import { Launcher, Notifications, LockScreen, Overview } from "./shell/Overlays";
import { Shortcuts } from "./shell/Shortcuts";
import { myGrid } from "./layouts/myGrid";
 
export function MyDesktop() {
  const { layout } = useDesktop();
  const layouts = { floating: floating(), tiling: tiling({ gaps: 8 }), grid: myGrid({ cols: 3 }) };
 
  return (
    <>
      <Shortcuts />
 
      {/* contexto do output deste monitor (cada monitor roda a sua página) */}
      <Outputs>
        <Desktop onDropFiles={(f) => console.log("soltou no desktop", f)}>
          <Wallpaper />
          <ClockWidget />
          <MediaWidget />
        </Desktop>
 
        {/* janelas do workspace ativo deste output; decoração é um componente seu */}
        <WindowLayer layout={layouts[layout]} decoration={AppWindow} />
 
        <Layer position="top"><SnapAssist /></Layer>
        <Layer position="bottom" exclusiveZone={48}><Taskbar /></Layer>
 
        <Layer position="overlay">
          <Launcher />
          <Notifications />
          <Overview />
          <LockScreen />
        </Layer>
      </Outputs>
    </>
  );
}
```
 
## 3. `state/DesktopContext.tsx` — Context API: estado do SEU desktop
```tsx
// @conformance
import { createContext, useContext, useMemo, useState, type ReactNode } from "react";
import { usePersistedState, useSharedState, useWindows, useActiveWorkspace } from "fast-wayland";
 
type LayoutName = "floating" | "tiling" | "grid";
interface DesktopCtx {
  theme: string; setTheme(t: string): void;
  layout: LayoutName; setLayout(l: LayoutName): void;
  launcherOpen: boolean; toggleLauncher(): void;      // por output (useState)
  overviewOpen: boolean; toggleOverview(): void;
  quickSettingsOpen: boolean; toggleQuickSettings(): void;
  dnd: boolean; setDnd(v: boolean): void;             // "não perturbe": compartilhado entre monitores
  workspace: ReturnType<typeof useActiveWorkspace>;
  windowsHere: ReturnType<typeof useWindows>;
}
const Ctx = createContext<DesktopCtx>(null!);
 
export function DesktopProvider({ children }: { children: ReactNode }) {
  // persistido em disco pelo compositor; sobrevive a reload do shell; sincroniza entre monitores
  const [theme, setTheme]   = usePersistedState("theme", "dark");
  const [layout, setLayout] = usePersistedState<LayoutName>("layout", "floating");
  const [dnd, setDnd]       = useSharedState("dnd", false);
 
  // efêmero e local a este monitor
  const [launcherOpen, setLauncherOpen] = useState(false);
  const [overviewOpen, setOverviewOpen] = useState(false);
  const [quickSettingsOpen, setQuickSettingsOpen] = useState(false);
 
  const windows = useWindows();            // estado global do compositor
  const workspace = useActiveWorkspace();
 
  const value = useMemo<DesktopCtx>(() => ({
    theme, setTheme, layout, setLayout, dnd, setDnd,
    launcherOpen,      toggleLauncher:      () => setLauncherOpen(v => !v),
    overviewOpen,      toggleOverview:      () => setOverviewOpen(v => !v),
    quickSettingsOpen, toggleQuickSettings: () => setQuickSettingsOpen(v => !v),
    workspace,
    windowsHere: windows.filter(w => w.workspaceId === workspace.id),
  }), [theme, layout, dnd, launcherOpen, overviewOpen, quickSettingsOpen, windows, workspace]);
 
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
export const useDesktop = () => useContext(Ctx);
```
> Mecanismo (M2-06/ADR-006): `usePersistedState` envia `set_persisted` e `useSharedState` envia `set_shared`; o compositor grava em `$XDG_STATE_HOME/fast-wayland/state.json` e broadcasta eventos `persisted`/`shared` a todos os outputs. O valor mostrado pela UI vem do evento confirmado, não apenas do `localStorage`.
 
## 4. `windows/AppWindow.tsx` — decoração é só React
```tsx
// @conformance
import {
  useWindow, Window, TitleBar, WindowIcon, WindowTitle, WindowButton, ResizeHandles, Backdrop,
} from "fast-wayland";
 
export function AppWindow() {
  const win = useWindow(); // vem do WindowContext criado pelo <WindowLayer>
 
  // fullscreen ou app com CSD → zero moldura
  if (win.fullscreen || win.decorations === "client") return <Window.Surface />;
 
  // decoração diferente por app, se quiser
  if (win.appId === "org.gnome.Nautilus") return <FileManFrame />;
 
  return (
    <Window.Frame
      className={`frame ${win.focused ? "frame--focused" : ""}`}
      radius={win.maximized ? 0 : 8}
      shadow={win.focused ? "lg" : "sm"}
      enter={{ scale: 0.96, opacity: 0, duration: 120 }}
      exit={{ scale: 0.96, opacity: 0, duration: 100 }}
    >
      {/* Backdrop = blur feito pelo compositor (efeito "mica/acrylic") */}
      <Backdrop blur={24} tint="rgba(32,32,36,.7)" radius={win.maximized ? 0 : 8} />
 
      {/* TitleBar já inicia o move interativo no arrasto */}
      <TitleBar className="titlebar" onDoubleClick={win.toggleMaximize}>
        <WindowIcon size={16} />
        <WindowTitle className="title" />
        <WindowButton action="minimize" />
        <WindowButton action={win.maximized ? "restore" : "maximize"} />
        <WindowButton action="close" className="btn-close" />
      </TitleBar>
 
      <Window.Surface />          {/* pixels do app entram aqui */}
      <ResizeHandles thickness={6} />
    </Window.Frame>
  );
}
function FileManFrame() { /* exemplo: moldura só embaixo, abas, barra vertical… é só JSX */ return <Window.Surface />; }
```
> Sem "tema". Barra de título vertical, abas agrupando janelas, moldura só embaixo? Troque o JSX.
 
## 5. `windows/SnapAssist.tsx` — política de snap em JS **(proposta)**
```tsx
// @conformance
import { useWindowGrab, useOutput } from "fast-wayland";
import type { Rect } from "fast-wayland";
 
// O Rust fornece o arrasto (eventos de ponteiro); o JS decide a zona e a geometria.
function zoneFor(p: {x:number;y:number}, a: Rect): { id: string; rect: Rect } | null {
  const edge = 16, w = a.width, h = a.height;
  if (p.y <= a.y + edge) return { id: "max", rect: a };
  if (p.x <= a.x + edge)  return { id: "left",  rect: { x: a.x, y: a.y, width: w/2, height: h } };
  if (p.x >= a.x + w - edge) return { id: "right", rect: { x: a.x + w/2, y: a.y, width: w/2, height: h } };
  return null;
}
 
export function SnapAssist() {
  const grab = useWindowGrab();
  const output = useOutput();
  if (!grab.active || grab.outputId !== output.id) return null;
 
  const zone = zoneFor(grab.pointer, output.workArea);
  // ao soltar: aplica a geometria da zona, ou deixa onde está
  grab.onEnd(() => zone && grab.window!.setGeometry(zone.rect));
 
  return zone ? <div className="snap-preview" style={{ ...zone.rect }} /> : null;
}
```
 
## 6. `layouts/myGrid.ts` — layout customizado (função pura)
```ts
// @conformance
import type { Layout } from "fast-wayland/layouts";
export const myGrid = ({ cols }: { cols: number }): Layout => (windows, area) => {
  const rows = Math.ceil(windows.length / cols);
  return windows.map((w, i) => ({
    id: w.id,
    x: area.x + (i % cols) * (area.width / cols),
    y: area.y + Math.floor(i / cols) * (area.height / rows),
    width: area.width / cols, height: area.height / rows,
  }));
};
```
 
## 7. `shell/Taskbar.tsx` — tarefas, workspaces, bandeja, relógio
```tsx
// @conformance
import {
  useWindows, useWorkspaces, useActiveWorkspace, useShell, useTray, useClock, Icon, cx,
} from "fast-wayland";
import { useDesktop } from "../state/DesktopContext";
 
export function Taskbar() {
  const windows = useWindows();
  const { toggleLauncher, toggleQuickSettings } = useDesktop();
  return (
    <div className="taskbar">
      <button className="start" onClick={toggleLauncher}><Icon name="fast-wayland-logo" /></button>
      <div className="tasks">{windows.map(w => <TaskItem key={w.id} win={w} />)}</div>
      <WorkspaceBar />
      <Tray />
      <button className="qs" onClick={toggleQuickSettings}><Icon name="network-wireless" size={16} /></button>
      <Clock />
    </div>
  );
}
 
function TaskItem({ win }: { win: WindowState }) {
  return (
    <button
      className={cx("task", win.focused && "task--active", win.urgent && "task--urgent")}
      title={win.title}
      onClick={() => (win.minimized ? win.focus() : win.focused ? win.minimize() : win.focus())}
      onAuxClick={(e) => e.button === 1 && win.close()}
    >
      <Icon name={win.icon} size={18} />
      <span className="task-label">{win.title}</span>
    </button>
  );
}
 
function WorkspaceBar() {
  const workspaces = useWorkspaces();
  const active = useActiveWorkspace();
  const windows = useWindows();
  const shell = useShell();
  return (
    <div className="wsbar">
      {workspaces.map(ws => (
        <button key={ws.id}
          className={cx("ws", ws.id === active.id && "ws--active")}
          onClick={ws.focus}
          onDropWindow={(win) => win.moveToWorkspace(ws.id)}>   {/* arrastar task → workspace */}
          {ws.name ?? ws.index}
          <i className="ws-count">{windows.filter(w => w.workspaceId === ws.id).length}</i>
        </button>
      ))}
      <button className="ws-add" onClick={() => shell.workspaces.add()}>+</button>
    </div>
  );
}
 
function Tray() {
  const items = useTray(); // StatusNotifierItem via Rust
  return (
    <div className="tray">
      {items.map(i => (
        <button key={i.id} onClick={i.activate} onContextMenu={i.openMenu}>
          <Icon name={i.icon} size={16} />
        </button>
      ))}
    </div>
  );
}
 
function Clock() {
  const now = useClock(1000);
  return <span className="clock">{now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</span>;
}
```
 
## 8. `shell/Widgets.tsx` — wallpaper e widgets arrastáveis e persistentes
```tsx
// @conformance
import { useOutput, usePersistedState, useClock, useMedia, Widget } from "fast-wayland";
 
export function Wallpaper() {
  const output = useOutput();
  const [wall] = usePersistedState(`wallpaper.${output.name}`, "/usr/share/backgrounds/default.jpg");
  return <div className="wallpaper" style={{ backgroundImage: `url(file://${wall})` }} />;
}
 
export function ClockWidget() {
  const [pos, setPos] = usePersistedState("widget.clock", { x: 40, y: 40 });
  const now = useClock(1000);
  return (
    <Widget position={pos} onMove={setPos}>   {/* arrastável e persistido, de graça */}
      <div className="clock-widget">
        <b>{now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</b>
        <span>{now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}</span>
      </div>
    </Widget>
  );
}
 
export function MediaWidget() {              // MPRIS (M6)
  const [pos, setPos] = usePersistedState("widget.media", { x: 40, y: 200 });
  const media = useMedia();
  if (!media.player) return null;
  return (
    <Widget position={pos} onMove={setPos}>
      <div className="media-widget">
        <b>{media.title}</b><span>{media.artist}</span>
        <button onClick={media.previous}>⏮</button>
        <button onClick={media.playPause}>{media.playing ? "⏸" : "▶"}</button>
        <button onClick={media.next}>⏭</button>
      </div>
    </Widget>
  );
}
```
 
## 9. `shell/Overlays.tsx` — launcher, notificações, lock, overview
```tsx
// @conformance
import { useState } from "react";
import { useApps, useNotifications, useSession, useWorkspaces, Overlay, WindowLayer, Icon } from "fast-wayland";
import { useDesktop } from "../state/DesktopContext";
 
export function Launcher() {
  const { launcherOpen, toggleLauncher } = useDesktop();
  const [q, setQ] = useState("");
  const apps = useApps({ query: q, limit: 8 });       // .desktop + fuzzy, feito no Rust
  if (!launcherOpen) return null;
  return (
    <Overlay onDismiss={toggleLauncher} captureKeyboard>   {/* Esc / clique fora; teclado vai pro shell */}
      <div className="launcher">
        <input autoFocus value={q} onChange={e => setQ(e.target.value)}
               onKeyDown={e => e.key === "Enter" && apps[0]?.launch()}
               placeholder="Buscar aplicativos…" />
        {apps.map(app => (
          <button key={app.id} onClick={() => { app.launch(); toggleLauncher(); }}>
            <Icon name={app.icon} size={24} /> {app.name}
          </button>
        ))}
      </div>
    </Overlay>
  );
}
 
// Toasts (novas) + histórico; respeita "não perturbe" e urgência
export function Notifications() {
  const { toasts, history, dismiss, clearAll } = useNotifications();
  const { dnd } = useDesktop();
  const visible = dnd ? toasts.filter(n => n.urgency === "critical") : toasts;
  return (
    <>
      <div className="toasts">
        {visible.map(n => (
          <div key={n.id} className={`notif notif--${n.urgency}`} onClick={n.invokeDefault}>
            <Icon name={n.icon} size={20} />
            <div><b>{n.summary}</b><p>{n.body}</p>
              {n.actions.map(a => (
                <button key={a.id} onClick={(e) => { e.stopPropagation(); n.invoke(a.id); }}>{a.label}</button>
              ))}
            </div>
            <button onClick={(e) => { e.stopPropagation(); dismiss(n.id); }}>×</button>
          </div>
        ))}
      </div>
      <NotificationCenter items={history} onClear={clearAll} />
    </>
  );
}
function NotificationCenter({ items, onClear }: { items: any[]; onClear(): void }) {
  const { quickSettingsOpen, toggleQuickSettings, dnd, setDnd } = useDesktop();
  if (!quickSettingsOpen) return null;
  return (
    <Overlay onDismiss={toggleQuickSettings}>
      <aside className="center">
        <label><input type="checkbox" checked={dnd} onChange={e => setDnd(e.target.checked)} /> Não perturbe</label>
        <button onClick={onClear}>Limpar tudo</button>
        {items.map(n => <div key={n.id} className="notif"><b>{n.summary}</b><p>{n.body}</p></div>)}
      </aside>
    </Overlay>
  );
}
 
export function LockScreen() {
  const { locked, unlock, error } = useSession();   // PAM no Rust; plano dedicado (ext-session-lock)
  const [pw, setPw] = useState("");
  if (!locked) return null;
  return (
    <div className="lock">
      <input type="password" value={pw} autoFocus onChange={e => setPw(e.target.value)}
             onKeyDown={e => e.key === "Enter" && unlock(pw)} />
      {error && <span className="err">Senha incorreta</span>}
    </div>
  );
}
 
// Mission Control: reusa WindowLayer em escala (holes "mirror"), sem código de layout novo
export function Overview() {
  const { overviewOpen, toggleOverview } = useDesktop();
  const workspaces = useWorkspaces();
  if (!overviewOpen) return null;
  return (
    <Overlay onDismiss={toggleOverview}>
      <div className="overview">
        {workspaces.map(ws => (
          <div key={ws.id} className="overview-ws" onClick={ws.focus}
               onDropWindow={(win) => win.moveToWorkspace(ws.id)}>
            <WindowLayer workspace={ws.id} scale={0.18} interactive={false} />
            <span>{ws.name ?? ws.index}</span>
          </div>
        ))}
      </div>
    </Overlay>
  );
}
```
 
## 10. `shell/Shortcuts.tsx` — atalhos globais (interceptados no compositor)
```tsx
// @conformance
import { useShell, useKeybind } from "fast-wayland";
import { useDesktop } from "../state/DesktopContext";
 
export function Shortcuts() {
  const shell = useShell();
  const { toggleLauncher, toggleOverview, layout, setLayout } = useDesktop();
 
  useKeybind("Super+Return",     () => shell.launch("foot"));
  useKeybind("Super+Space",      toggleLauncher);
  useKeybind("Super+Tab",        toggleOverview);
  useKeybind("Super+Q",          () => shell.activeWindow?.close());
  useKeybind("Super+1..9",       (n) => shell.workspaces.nth(n).focus());
  useKeybind("Super+Shift+Left", () => shell.activeWindow?.moveToWorkspace(shell.workspaces.prev().id));
  useKeybind("Super+T",          () => setLayout(layout === "tiling" ? "floating" : "tiling"));
  return null;
}
```

> Contrato do mecanismo (M2-05): o compositor intercepta `Super+1..9` antes do cliente e emite `keybind` com `{ combo, key, n }` (`n` presente só em intervalos `1..9`). O workspace ativo muda no Rust mesmo se o shell não responder; o hook `useKeybind` (M4-05) registrará os demais atalhos via IPC.

## 11. `fw.config.ts` — permissões do desktop
```ts
// @conformance
import { defineConfig } from "fast-wayland/config";
export default defineConfig({
  name: "My Desktop",
  permissions: { launch: ["foot", "firefox", "*.desktop"], power: true, lock: true },
});
```
 
## 12. `theme.css` (CSS completo do WebKit)
```css
.taskbar { display: flex; align-items: center; gap: 6px; height: 48px; padding: 0 8px;
           background: rgba(18,18,22,.82); backdrop-filter: blur(20px); } /* ok: só vê o próprio shell */
.task--active { background: rgba(255,255,255,.12); }
.task--urgent { background: #e5484d; }
.frame { display: flex; flex-direction: column; background: transparent; }
.frame--focused { outline: 1px solid #6e8bff; }
.titlebar { display: flex; align-items: center; gap: 8px; height: 34px; padding: 0 8px; }
.title { flex: 1; font-size: 13px; color: #ddd; }
.btn-close:hover { background: #e5484d; }
.snap-preview { position: absolute; background: rgba(110,139,255,.25); border: 2px solid #6e8bff; border-radius: 8px; }
.clock-widget, .media-widget { display: flex; flex-direction: column; padding: 16px; border-radius: 16px;
           background: rgba(0,0,0,.35); color: #fff; }
.notif { display: flex; gap: 8px; padding: 12px; border-radius: 12px; background: rgba(30,30,36,.92); color: #eee; }
.notif--critical { border-left: 4px solid #e5484d; }
```
 
## Notas de engenharia
- **Re-render:** `useWindows(selector)` assina por fatia; só `focused/title/workspace/geometry` cruzam a ponte.
- **Crash do JS ≠ sessão morta:** o compositor continua compondo; o host reinicia e o React remonta a árvore.
- **Superfície de criação:** decoração, layouts (funções puras), painéis, widgets, overlays e política de snap são código seu. Nada de "chave de tema".
 
