/** Contextos do SDK React — o cliente IPC é a única fonte de estado. */
import { createContext, useContext, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import type { IpcClient } from "@fast-wayland/core";
import type { FwWindow } from "./state.js";

export const ShellContext = createContext<IpcClient | null>(null);
export const OutputContext = createContext<string>("");
export const WindowContext = createContext<FwWindow | undefined>(undefined);

export function useShellClient(): IpcClient {
  const client = useContext(ShellContext);
  if (!client) throw new Error("useShellClient precisa de <Shell client={...}>");
  return client;
}

export function useOutputId(): string {
  return useContext(OutputContext);
}

export interface ShellProps {
  client: IpcClient;
  children?: ReactNode;
}

/** Provider raiz. `Shell.mount` é o atalho usado em `main.tsx` do north-star. */
export function Shell({ client, children }: ShellProps) {
  return <ShellContext.Provider value={client}>{children}</ShellContext.Provider>;
}

export namespace Shell {
  export function mount(client: IpcClient, element: ReactNode): void {
    const container = document.getElementById("root");
    if (!container) throw new Error("Shell.mount: elemento #root não encontrado");
    createRoot(container).render(<Shell client={client}>{element}</Shell>);
  }
}
