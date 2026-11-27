/** Componentes base do desktop (north-star §2/§7). */
import type { CSSProperties, ReactNode } from "react";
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
    >
      {children}
    </div>
  );
}

export interface OverlayProps {
  className?: string;
  children?: ReactNode;
}

/** Overlay captura teclado/ponteiro quando aberto (M3-07). */
export function Overlay({ className, children }: OverlayProps) {
  return (
    <Layer position="overlay" className={className} style={{ pointerEvents: "auto" }}>
      {children}
    </Layer>
  );
}

export interface WidgetProps {
  id?: string;
  className?: string;
  style?: CSSProperties;
  children?: ReactNode;
}

/** Widget arrastável/persistente (persistência real em M2-06). */
export function Widget({ id, className, style, children }: WidgetProps) {
  return (
    <div data-fw-widget={id ?? ""} className={className} style={style}>
      {children}
    </div>
  );
}

/** Acesso direto ao cliente IPC dentro de componentes de baixo nível. */
export function useClient() {
  return useShellClient();
}

export { Shell };
