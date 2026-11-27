# fast-wayland — North Star Example

> Este é o **exemplo-alvo de DX**. O SDK é julgado por quão perto o dev fica de escrever
> código como este para ter um desktop funcional.

```tsx
// my-desktop/src/App.tsx
import {
  Shell,
  Outputs,
  Desktop,
  WindowLayer,
  Window,
  TitleBar,
  WindowIcon,
  WindowTitle,
  WindowButton,
  ResizeHandles,
  Layer,
  Overlay,
  Widget,
  Backdrop,
  useWindows,
  useWorkspaces,
  useActiveWorkspace,
  useOutput,
  useApps,
  useTray,
  useNotifications,
  useSession,
  useKeybind,
  usePersistedState,
  useSharedState,
  useClock,
  useShell,
} from "fast-wayland";

export default function MyDesktop() {
  return (
    <Shell>
      <Outputs>
        <Desktop wallpaper="/usr/share/wallpapers/default.jpg">
          <WindowLayer layout="floating">
            {(win) => (
              <Window.Frame window={win}>
                <TitleBar>
                  <WindowIcon />
                  <WindowTitle />
                  <WindowButton action="minimize" />
                  <WindowButton action="maximize" />
                  <WindowButton action="close" />
                </TitleBar>
                <Window.Surface />
                <ResizeHandles />
              </Window.Frame>
            )}
          </WindowLayer>

          <Layer position="bottom" height={48}>
            <Taskbar />
          </Layer>

          <Overlay name="launcher" trigger="Super">
            <Launcher />
          </Overlay>
        </Desktop>
      </Outputs>
    </Shell>
  );
}

function Taskbar() {
  const windows = useWindows();
  const clock = useClock("HH:mm");
  const tray = useTray();

  return (
    <Backdrop blur={20} tint="rgba(0,0,0,0.4)">
      <div className="taskbar">
        <div className="taskbar-windows">
          {windows.map((win) => (
            <button key={win.id} onClick={() => win.focus()}>
              <img src={win.icon} alt="" />
            </button>
          ))}
        </div>
        <div className="taskbar-tray">
          {tray.map((item) => (
            <img key={item.id} src={item.icon} alt={item.title} />
          ))}
        </div>
        <div className="taskbar-clock">{clock}</div>
      </div>
    </Backdrop>
  );
}

function Launcher() {
  const apps = useApps();
  const shell = useShell();
  const [query, setQuery] = usePersistedState("launcher-query", "");

  const filtered = apps.search(query, { limit: 8 });

  return (
    <div className="launcher">
      <input
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Search apps..."
        autoFocus
      />
      <ul>
        {filtered.map((app) => (
          <li key={app.id} onClick={() => { app.launch(); shell.closeOverlay("launcher"); }}>
            <img src={app.icon} alt="" />
            <span>{app.name}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
```

## Diferenças em relação à ARCHITECTURE

Conforme ARCHITECTURE.md §12:
- Pacote: `fastshell` → `fast-wayland`
- CSS é completo (WebKit), não subset — exceto `backdrop-filter` sobre janelas de clientes (usar `<Backdrop>`)
- `useState` é por output; compartilhado = `useSharedState`
- Geometria em arrasto passa pelo JS (com atraso compensado pela transação §5)
- Todo o resto (hooks, `<Window.Surface/>`, `WindowLayer`, `Layer`, `Overlay`, `useKeybind`, etc.) permanece como especificado
