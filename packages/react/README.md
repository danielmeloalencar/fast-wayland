# @fast-wayland/react

Hooks e componentes React do desktop-exemplo (`docs/spec/north-star.md`). O estado vem do compositor por IPC; a UI descreve apenas política e aparência.

```tsx
import { Shell, Outputs, Desktop, WindowLayer, useWindows } from "@fast-wayland/react";
import { floating } from "@fast-wayland/core";

// o cliente é injetado em window.__fwClient pelo shell host;
// em testes/Storybook: Shell.mount(element, client)
Shell.mount((
  <Outputs>
    <Desktop>
      <WindowLayer layout={floating()} decoration={AppWindow} />
    </Desktop>
  </Outputs>
));
```

## Componentes
- `Shell` / `Shell.mount(client, element)` — provider do cliente IPC.
- `Outputs` — repete os filhos por output.
- `Desktop`, `Layer`, `Overlay`, `Widget` — primitivas de layout do shell.
- `WindowLayer` — aplica um layout puro e fornece `useWindow()` à decoração.
- `Window.Frame`, `Window.Surface`, `TitleBar`, `WindowIcon`, `WindowTitle`, `WindowButton`, `ResizeHandles`, `Backdrop` — decoração; `useHoleReport` publica as regiões visíveis ao compositor (ADR-004).

## Hooks de estado
- `useDesktopState`, `useWindows(sel?)`, `useWindow()`, `useWorkspaces()`, `useActiveWorkspace()`, `useOutputs()`, `useOutput()`, `useShell()` — estado do compositor adaptado para a API camelCase com métodos de comando.
- `useKeybind(combo, fn)` — interceptação no compositor (`Super+1..9`) ou teclado local.
- `useClock(ms)` — relógio reativo.

## Hooks de serviços (M4-05)
- `usePersistedState(key, initial)` / `useSharedState(key, initial)` — comandos `set_persisted`/`set_shared` e eventos confirmados `persisted`/`shared` (ADR-006); o cache local é apenas otimista.
- `useService(name, initial)` — assinatura genérica de eventos de serviço.
- `useApps({ query, limit })`, `useTray()`, `useNotifications()`, `useSession()` — tipados conforme a spec; os serviços reais (`.desktop`, StatusNotifier, notificações, logind) entram em M6.

Todos os hooks são testados com `@fast-wayland/fw-mock` (sem Wayland/GPU).
