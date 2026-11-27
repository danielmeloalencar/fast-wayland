// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";
import { IpcClient } from "@fast-wayland/core";
import { MockCompositor } from "@fast-wayland/fw-mock";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
import {
  Shell,
  useApps,
  usePersistedState,
  useService,
  useSession,
  useSharedState,
} from "../index.js";

let root: ReturnType<typeof createRoot> | undefined;

afterEach(() => {
  root?.unmount();
  root = undefined;
});

function mount(): HTMLElement {
  const container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  return container;
}

describe("hooks de serviços no mock", () => {
  it("usePersistedState envia comando e confirma pelo evento", async () => {
    const mock = new MockCompositor();
    const client = new IpcClient({ transport: mock.connect(), client: "services-test" });
    function Probe() {
      const [theme, setTheme] = usePersistedState("theme", "light");
      return (
        <div>
          <span id="value">{theme}</span>
          <button id="set" onClick={() => setTheme("dark")}>
            set
          </button>
        </div>
      );
    }
    const container = mount();
    await act(async () => {
      root!.render(<Shell client={client}><Probe /></Shell>);
    });
    await act(async () => {
      container.querySelector<HTMLButtonElement>("#set")!.click();
    });
    expect(mock.commands.some((command) => command.name === "set_persisted")).toBe(true);
    expect(container.querySelector("#value")?.textContent).toBe("dark");
  });

  it("useSharedState reage ao broadcast de outro output", async () => {
    const mock = new MockCompositor();
    const client = new IpcClient({ transport: mock.connect(), client: "shared-test" });
    function Probe() {
      const [dnd] = useSharedState("dnd", false);
      return <span id="dnd">{String(dnd)}</span>;
    }
    const container = mount();
    await act(async () => {
      root!.render(<Shell client={client}><Probe /></Shell>);
    });
    await act(async () => {
      mock.event("shared", { dnd: true });
    });
    expect(container.querySelector("#dnd")?.textContent).toBe("true");
  });

  it("useApps/useService/useSession tipam eventos de serviço", async () => {
    const mock = new MockCompositor();
    const client = new IpcClient({ transport: mock.connect(), client: "apps-test" });
    function Probe() {
      const apps = useApps({ query: "foot", limit: 5 });
      const tray = useService<{ title: string }[]>("tray", []);
      const session = useSession();
      return (
        <div>
          <span id="apps">{apps.map((app) => app.name).join(",")}</span>
          <span id="tray">{tray[0]?.title ?? ""}</span>
          <span id="session">{String(session.locked)}</span>
        </div>
      );
    }
    const container = mount();
    await act(async () => {
      root!.render(<Shell client={client}><Probe /></Shell>);
    });
    await act(async () => {
      mock.event("apps", [
        { id: "foot", name: "foot", icon: "", categories: [] },
        { id: "nautilus", name: "Files", icon: "", categories: [] },
      ]);
      mock.event("tray", [{ id: "net", title: "Rede", icon: "" }]);
      mock.event("session", { locked: true });
    });
    expect(container.querySelector("#apps")?.textContent).toBe("foot");
    expect(container.querySelector("#tray")?.textContent).toBe("Rede");
    expect(container.querySelector("#session")?.textContent).toBe("true");
  });
});
