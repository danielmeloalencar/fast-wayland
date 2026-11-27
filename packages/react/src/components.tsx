/** Componentes base do desktop (north-star §2/§7). */
import { useEffect, type CSSProperties, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { OutputContext, Shell, useShellClient } from "./context.js";
import { useOutputs } from "./hooks.js";

export interface OutputsProps {
  children: ReactNode;
}

/** Repete os filhos uma vez por output, com o id no contexto. */
export function Outputs({ children }: OutputsProps) {
  const outputs = useOutputs();
  if (outputs.length === 0) return <>{children}</>;
  return (
    <>
      {outputs.map((output) => (
        <OutputContext.Provider key={output.id} value={output.id}>
          {children}
        </OutputContext.Provider>
      ))}
    </>
  );
}

export interface DesktopProps {
  children?: ReactNode;
  onDropFiles?: (files: FileList) => void;
}

/** Área de trabalho do output; recebe arquivos soltos do compositor. */
export function Desktop({ children, onDropFiles }: DesktopProps) {
  return (
    <div
      data-fw-desktop=""
      onDragOver={onDropFiles ? (event) => event.preventDefault() : undefined}
      onDrop={
        onDropFiles
          ? (event) => {
              event.preventDefault();
              onDropFiles(event.dataTransfer.files);
            }
          : undefined
      }
    >
      {children}
    </div>
  );
}

export type LayerPosition = "background" | "bottom" | "top" | "overlay";

export interface LayerProps {
  position?: LayerPosition;
  exclusiveZone?: number;
  className?: string;
  style?: CSSProperties;
  "data-fw-capture"?: string;
  onPointerDown?: (event: ReactPointerEvent<HTMLDivElement>) => void;
  children?: ReactNode;
}

const Z_INDEX: Record<LayerPosition, number> = {
  background: 10,
  bottom: 20,
  top: 30,
  overlay: 40,
};

/** Camada do shell: posicionada pelo compositor, não pelo fluxo do DOM. */
export function Layer({
  position = "top",
  exclusiveZone = 0,
  className,
  style,
  children,
  ...rest
}: LayerProps) {
  const computed: CSSProperties = {
    position: "fixed",
    left: 0,
    right: 0,
    top: position === "top" || position === "overlay" ? 0 : undefined,
    bottom: position === "bottom" ? 0 : undefined,
    zIndex: Z_INDEX[position],
    pointerEvents: "none",
    ...style,
  };
  return (
    <div
      data-fw-layer={position}
      data-fw-exclusive-zone={exclusiveZone}
      className={className}
      style={computed}
      {...rest}
    >
      {children}
    </div>
  );
}

export interface OverlayProps {
  className?: string;
  onDismiss?: () => void;
  captureKeyboard?: boolean;
  children?: ReactNode;
}

/** Overlay captura teclado/ponteiro quando aberto (M3-07). */
export function Overlay({ className, onDismiss, captureKeyboard, children }: OverlayProps) {
  const client = useShellClient();
  useEffect(() => {
    void client
      .command("set_keyboard_capture", { enabled: Boolean(captureKeyboard) })
      .catch(() => {});
    return () => {
      void client.command("set_keyboard_capture", { enabled: false }).catch(() => {});
    };
  }, [client, captureKeyboard]);
  return (
    <Layer
      position="overlay"
      className={className}
      data-fw-capture={captureKeyboard ? "keyboard" : undefined}
      style={{ pointerEvents: "auto" }}
      onPointerDown={onDismiss ? (event) => {
        if (event.target === event.currentTarget) onDismiss();
      } : undefined}
    >
      {children}
    </Layer>
  );
}

export interface WidgetProps {
  id?: string;
  className?: string;
  style?: CSSProperties;
  position?: { x: number; y: number };
  onMove?: (position: { x: number; y: number }) => void;
  children?: ReactNode;
}

/** Widget arrastável/persistente (persistência real em M2-06). */
export function Widget({ id, className, style, position, onMove, children }: WidgetProps) {
  return (
    <div
      data-fw-widget={id ?? ""}
      className={className}
      style={{ position: "absolute", left: position?.x, top: position?.y, ...style }}
      onPointerDown={(event) => {
        if (!onMove || !position) return;
        const pointer = { x: event.clientX, y: event.clientY };
        const origin = position;
        const move = (next: PointerEvent) =>
          onMove({
            x: origin.x + next.clientX - pointer.x,
            y: origin.y + next.clientY - pointer.y,
          });
        const end = () => {
          window.removeEventListener("pointermove", move);
          window.removeEventListener("pointerup", end);
        };
        window.addEventListener("pointermove", move);
        window.addEventListener("pointerup", end);
      }}
    >
      {children}
    </div>
  );
}

/** Ícone de tema (M6); por ora um slip com o nome acessível. */
export function Icon({ name, size = 16 }: { name: string; size?: number }) {
  return (
    <span data-fw-icon={name} aria-hidden="true" style={{ fontSize: size }}>
      •
    </span>
  );
}

/** Junta classes condicionais (utilitário da spec). */
export function cx(...parts: Array<string | false | null | undefined>): string {
  return parts.filter(Boolean).join(" ");
}

/** Acesso direto ao cliente IPC dentro de componentes de baixo nível. */
export function useClient() {
  return useShellClient();
}

export { Shell };
