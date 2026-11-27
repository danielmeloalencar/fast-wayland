#!/usr/bin/env bash
# scripts/conformance.sh — extrai os blocos @conformance de north-star.md,
# checa tipos e executa o exemplo no fw-mock (M4-10 / gate G2).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
SPEC="$ROOT/docs/spec/north-star.md"
PKG="$ROOT/packages/fast-wayland"
OUT="$PKG/conformance"

[ -f "$SPEC" ] || { echo "conformance: $SPEC não encontrado" >&2; exit 1; }
rm -rf "$OUT"
mkdir -p "$OUT/src"

python3 - "$SPEC" "$OUT" <<'PY'
import pathlib
import re
import sys

spec = pathlib.Path(sys.argv[1]).read_text()
out = pathlib.Path(sys.argv[2])
count = 0
for section in re.split(r"^## ", spec, flags=re.M)[1:]:
    heading = section.split("\n", 1)[0]
    match = re.search(r"`([^`]+)`", heading)
    if not match:
        continue
    path = match.group(1)
    block = re.search(r"```(?:tsx|ts)\n(// @conformance\n.*?)```", section, re.S)
    if not block:
        continue
    target = out / "fw.config.ts" if path.startswith("fw.config") else out / "src" / path
    target.parent.mkdir(parents=True, exist_ok=True)
    code = block.group(1)
    # A spec usa `WindowState` em Taskbar sem importar o tipo; complete o trecho.
    if "WindowState" in code and "WindowState" not in "".join(
        re.findall(r"import[^;]*;", code)
    ):
        code = 'import type { WindowState } from "fast-wayland";\n' + code
    target.write_text(code)
    count += 1

# Stubs para módulos relativos citados mas não definidos na spec (ex.: FileManFrame).
stubs: dict[pathlib.Path, set[str]] = {}
pattern = re.compile(r'import\s+(?:type\s+)?\{([^}]*)\}\s+from\s+"(\.[^"]+)"', re.S)
for source in list(out.rglob("*.ts")) + list(out.rglob("*.tsx")):
    code = source.read_text()
    for match in pattern.finditer(code):
        names = {
            item.strip().split(" as ")[0]
            for item in match.group(1).split(",")
            if item.strip()
        }
        base = (source.parent / match.group(2)).resolve()
        candidates = [
            base,
            base.with_suffix(".ts"),
            base.with_suffix(".tsx"),
            base / "index.ts",
            base / "index.tsx",
        ]
        if any(candidate.exists() for candidate in candidates):
            continue
        stub = base.with_suffix(".tsx")
        stubs.setdefault(stub, set()).update(names)
for stub, names in stubs.items():
    stub.parent.mkdir(parents=True, exist_ok=True)
    stub.write_text("\n".join(f"export const {name}: any = undefined as any;" for name in sorted(names)) + "\n")

(out / "src" / "theme.d.ts").write_text('declare module "*.css";\n')
(out / "src" / "react-ext.d.ts").write_text('''import "react";
declare module "react" {
  interface HTMLAttributes<T> {
    onDropWindow?: (window: any) => void;
  }
}
''')

(out / "conformance.test.tsx").write_text("""// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { IpcClient, type DesktopState } from "@fast-wayland/core";
import { MockCompositor } from "@fast-wayland/fw-mock";
import { Shell } from "fast-wayland";
import { DesktopProvider } from "./src/state/DesktopContext";
import { MyDesktop } from "./src/MyDesktop";

const state: DesktopState = {
  windows: {},
  workspaces: { "1": { id: "1", name: "Desktop 1", output: "DP-1", active: true } },
  outputs: {
    "DP-1": {
      name: "DP-1",
      geometry: { x: 0, y: 0, width: 1280, height: 720 },
      scale_percent: 100,
    },
  },
  urgency: {},
};

describe("north-star @conformance", () => {
  it("compila e renderiza o desktop-exemplo no fw-mock", () => {
    const mock = new MockCompositor();
    const client = new IpcClient({ transport: mock.connect(), client: "conformance" });
    mock.snapshot(state);
    const html = renderToStaticMarkup(
      <Shell client={client}>
        <DesktopProvider>
          <MyDesktop />
        </DesktopProvider>
      </Shell>,
    );
    expect(html).toContain("data-fw-window-layer");
  });
});
""")
print(f"conformance: {count} blocos extraídos")
PY

cat > "$OUT/tsconfig.json" <<'JSON'
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "jsx": "react-jsx",
    "lib": ["ES2022", "DOM"],
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true,
    "esModuleInterop": true
  },
  "include": ["src/**/*", "fw.config.ts", "conformance.test.tsx"]
}
JSON

echo "conformance: checando tipos..."
pnpm --dir "$PKG" exec tsc --noEmit -p conformance/tsconfig.json
echo "conformance: executando no fw-mock..."
pnpm --dir "$PKG" exec vitest run conformance/conformance.test.tsx
echo "conformance: OK"
