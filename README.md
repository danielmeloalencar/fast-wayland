# fast-wayland

> SDK for building Wayland compositors and complete desktops using JavaScript/HTML/CSS (React, Vue, vanilla…).

The core is **Rust + [Smithay](https://github.com/smithay/smithay)**. The UI (window decorations, panels, widgets, launcher, lock screen, overview) runs in **system WebKit (Debian trixie)** — **no Electron, no Chromium, no CEF**.

## What it is NOT

- **Not a compositor written in JavaScript.** The compositor is Rust. JS describes *policy and appearance*; Rust implements *mechanism*.
- Not a configurable "theme/skin". The focus is **creative power**: if it exists in React, it exists on your desktop.
- Not a browser, nor a web app wrapper.

## Quick Start

```bash
# Prerequisites: Rust 1.85+, Node 20+, pnpm 9+
npm create fast-wayland my-desktop
cd my-desktop
fw dev
```

## Project Structure

```
crates/           Rust crates
  fw-compositor   Wayland compositor core (Smithay)
  fw-ipc          IPC protocol and type generation
  fw-shell-host   GTK4 + WebKitGTK 6.0 shell host
  fw-services     Desktop services (apps, tray, notifications…)
  fw-cli          CLI binary (fw)
packages/         JavaScript/TypeScript packages
  core            Store, IPC client, layouts, geometry — framework-agnostic
  react           React hooks and components
  vue             Vue composables and components
  vanilla         Custom Elements + imperative API
  fw-mock         Fake compositor for tests/Storybook
examples/         Example desktops
  minimal-wm      ≤60 lines tiling WM
  north-star-demo Full featured desktop
  win11           Windows 11 inspired desktop
docs/             Documentation
scripts/          Dev scripts
tasks/            Task tracking
```

## License

GPL-3.0-or-later
