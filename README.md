# Open Stochogram

[![CI](https://github.com/uwa9k073/open-stochogram/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/uwa9k073/open-stochogram/actions/workflows/ci.yml)

A cross-platform desktop project planner built with Rust and GPUI — an open
alternative to ProjectLibre developed incrementally. The current version is
`v0.2.4` ([CHANGELOG](CHANGELOG.md), [ROADMAP](ROADMAP.md)). It supports tasks
and milestones, hierarchies, lagged dependencies, calendars, resources and
assignments, schedule and critical-path calculations, Gantt charts, the native
`.stochogram` format, JSON/YAML, MS Project XML import/export, ProjectLibre
`.pod` import, file dialogs, recent projects, unsaved-change protection, and a
headless CLI.

## Quick Start

Rust 1.100.1 is required (edition 2024; the version is pinned in
`rust-toolchain.toml` and installed automatically by rustup).

```sh
cargo run --locked -p ui_gpui
# or open a file directly:
cargo run --locked -p ui_gpui -- path/to/project.stochogram
# .json, .yaml, .yml, .xml (MS Project XML), and ProjectLibre .pod are also supported:
cargo run --locked -p ui_gpui -- path/to/project.xml
cargo run --locked -p ui_gpui -- path/to/project.pod
```

On macOS, the `runtime_shaders` feature allows builds without the Xcode Metal
Toolchain; the `font-kit` feature is required to load system fonts and render
text. GPUI is pinned to `=0.3.0`.

Both GPUI backends, X11 and Wayland, are enabled on Linux (selected based on
`WAYLAND_DISPLAY` and `DISPLAY`). The following system libraries are required
to build and run:

```sh
sudo apt-get install -y --no-install-recommends \
  build-essential pkg-config libfontconfig-dev libwayland-dev \
  libx11-xcb-dev libxcb-randr0-dev libxcb-xfixes0-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libvulkan1 libgl1-mesa-dri \
  mesa-vulkan-drivers
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for dependencies and smoke-test details.

## Features

- **Tasks**: create, edit, and delete tasks; nested WBS hierarchy; summary tasks
  with automatically rolled-up dates; milestones (zero duration).
- **Dependencies**: FS, SS, FF, SF with working-time lags (including negative
  lags); dependencies on summary tasks and cycles are rejected with a clear
  error.
- **Calendars**: project calendar (Mon–Fri, 08:00–12:00, 13:00–17:00) and
  task/resource overrides; weekends and exceptions are accounted for.
- **Date constraints**: ASAP, SNET, SNLT, MSO, MFO, FNET, FNLT.
- **Resources**: work/material, capacity in percent, assignments to leaf tasks,
  load profiles, and over-allocation highlighting.
- **Scheduling**: deterministic forward pass, critical path, and total float
  when using a single project calendar.
- **File formats**:
  - `.stochogram` — native versioned JSON envelope
    (`format: "open-stochogram"`, `version: 1`);
  - `.json` — the same envelope in JSON;
  - `.yaml` / `.yml` — the same envelope in YAML;
  - `.xml` — MS Project XML (MSPDI, namespace
    `http://schemas.microsoft.com/project`) import and export: tasks,
    milestones, WBS, notes, lagged dependencies, date constraints, calendars
    and exceptions, resources, and assignments;
  - `.pod` — ProjectLibre 1.5.5+ import (the embedded MSPDI section after the
    `ProjectLibreSeparator_MSXML` delimiter is extracted); the source file is
    not modified. Older `.pod` files without an XML section and `.mpp` files
    produce a clear error suggesting export to MS Project XML;
  - all saves are atomic (temporary file + `rename`) and do not overwrite an
    existing file if validation or serialization fails.
- **UI**: virtualized task table, zoomable and scrollable Gantt chart with a
  ProjectLibre-style two-tier calendar header (Year / Quarter, Year / Month,
  Month / Week, Week / Day, and Day / Hour presets, coarser unit on top and
  finer unit below; Week / Day groups the top row by weeks labelled with the
  week start date) and clear weekend shading, custom draggable scrollbars
  including a horizontal Gantt timeline scrollbar, a single shared vertical
  scrollbar for the task table and Gantt timeline, a fixed overlay scrollbar
  for the inspector, dates with the year,
  draggable splitters and panel
  modes (Split view / single panel / Inspector), project, task, and dependency
  inspectors, Resources tab, undo/redo, and an error status bar.
- **File operations**: system `Open…`/`Save As…` dialogs, a `Recent` list of up
  to 10 projects stored in the user's configuration directory, and warnings
  about unsaved changes when creating/opening a project, closing the window,
  or using `⌘Q` on macOS / `Ctrl+Q` on other platforms.
- **Format compatibility**: v0 → v1 migration, clear rejection of future
  versions, and `serde(default)` for new optional v1 fields.

## Command Line (Headless)

The same `stochogram` binary can run without starting the GUI:

```sh
cargo run --locked -p ui_gpui -- --help
cargo run --locked -p ui_gpui -- check project.xml
cargo run --locked -p ui_gpui -- export project.xml project.yaml
cargo run --locked -p ui_gpui -- export project.stochogram project.json
```

- `check <PROJECT>` — read, validate, and schedule a project, then print a
  summary; returns a non-zero exit code on error.
- `export <INPUT> <OUTPUT>` — validate the schedule and convert between
  `.stochogram`, `.json`, `.yaml`/`.yml`, and `.xml`; ProjectLibre `.pod` files
  are also accepted as input. Output writes are atomic.
- `stochogram [PROJECT]` — start the GUI, optionally opening a file.
- `smoke [PROJECT]` — open the main window, render three frames, verify project
  loading, and close; used in CI (see below).

## GUI Smoke Test

```sh
cargo run --locked -p ui_gpui -- smoke fixtures/smoke.stochogram
```

The `smoke` command opens a real application window, loads the supplied project
(or a new document), renders three frames, briefly keeps the window visible, and
returns exit code 0 only if rendering succeeds. A file/window opening error or
a hang lasting more than 60 seconds results in a non-zero exit code.

On Linux, smoke tests require a window server (X11 or Wayland); GPUI headless
mode is rejected. Set `STOCHOGRAM_SMOKE_COMPOSITOR=X11` or
`STOCHOGRAM_SMOKE_COMPOSITOR=Wayland` to additionally verify the selected
backend. On Linux, you can use the CI scripts locally:

```sh
bash .github/scripts/smoke-linux.sh x11
bash .github/scripts/smoke-linux.sh wayland
```

## CI

The [`.github/workflows/ci.yml`](.github/workflows/ci.yml) workflow runs on
pushes to `develop`/`main`, pull requests, and manual dispatch:

- **Formatting** — `cargo fmt --all --check`;
- **Clippy and docs** — `cargo clippy --locked --workspace --all-targets -- -D warnings`
  and `cargo doc --locked --workspace --no-deps` with
  `RUSTDOCFLAGS=-D warnings`;
- **Tests** — `cargo test --locked --workspace` on Ubuntu 24.04, macOS
  (`macos-latest`), and Windows 2022;
- **GUI smoke** — `cargo build --locked -p ui_gpui` and
  `stochogram smoke fixtures/smoke.stochogram` on Windows, macOS, Linux X11
  (Xvfb), and Linux Wayland (Sway headless with pixman software rendering).
  Each smoke run records window video using `.github/scripts/smoke-linux.sh`,
  `smoke-macos.sh`, or `smoke-windows.ps1` and uploads it as a `smoke-<backend>`
  artifact for 7 days.

The Linux smoke script starts an isolated compositor, verifies
`STOCHOGRAM_SMOKE_COMPOSITOR`, and prints the compositor log on failure
(`.github/scripts/smoke-linux.sh`). Local checks, dependency setup, and
contribution guidelines are in [CONTRIBUTING.md](CONTRIBUTING.md).

## Releases

The [`.github/workflows/release.yml`](.github/workflows/release.yml) workflow
runs on `v*` tags and manual dispatch (`workflow_dispatch`). It builds release
binaries for six targets:

- Windows x86_64 and ARM64 — `.zip`;
- macOS Apple Silicon and Intel — `.tar.gz`;
- Linux x86_64 and ARM64 — `.tar.gz`.

Each archive contains `stochogram` (`stochogram.exe`), `README.md`, `LICENSE`,
and `CHANGELOG.md`. After building, the workflow creates or updates a draft
GitHub Release with the archives and `SHA256SUMS`. For manual runs, the tag is
derived from the version in `Cargo.toml` (`v<version>`).

## Keyboard Shortcuts

| Keys | Action |
| --- | --- |
| `⌘S` / `⌘+Shift+S` on macOS; `Ctrl+S` / `Ctrl+Shift+S` elsewhere | Save / Save As |
| `⌘O` / `⌘N` / `⌘Q` on macOS; `Ctrl+O` / `Ctrl+N` / `Ctrl+Q` elsewhere | Open / New / Quit |
| `⌘Z` / `⌘+Shift+Z` on macOS; `Ctrl+Z` / `Ctrl+Shift+Z` elsewhere | Undo / Redo |
| `↑` / `↓` | Select a task row |
| `Delete` / `⌘+Backspace` on macOS; `Delete` / `Ctrl+Backspace` elsewhere | Delete selected task |
| `⌘=` / `⌘-` on macOS; `Ctrl+=` / `Ctrl+-` elsewhere | Zoom the Gantt chart |
| `Esc` | Unfocus the input field |

Enter a file path in the toolbar and click `Load`/`Save`, or use the system
`Open…`/`Save As…` dialogs. Saving a name without an extension through the
dialog appends `.stochogram`; an existing extension (`.json`, `.yaml`, `.yml`,
`.xml`) is preserved.

## Repository Structure

```
crates/domain        project model, calendars, validation
crates/scheduler     schedule, resource loads, CPM
crates/formats       .stochogram/.json/.yaml, MS Project XML/.pod, migrations, atomic writes
crates/app           document, commands, undo/redo
crates/cli           argument parsing and headless commands
crates/ui_gpui       GPUI interface and stochogram binary
fixtures/            GUI smoke-test project
.github/             CI/release workflows, Linux dependencies, smoke scripts
docs/audit.md        ProjectLibre, format, and MVP-scope audit
docs/architecture.md architecture decisions
CHANGELOG.md         change history
ROADMAP.md           development roadmap
CONTRIBUTING.md      local development, checks, and PR guidelines
SECURITY.md          vulnerability reporting policy
CODE_OF_CONDUCT.md   code of conduct
AGENTS.md            instructions for AI agents
```

Dependencies point downward: `ui_gpui → cli → app → formats/scheduler → domain`.
The scheduling and file-format core does not depend on the UI.

## Checks

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
```

The workspace has 93 tests: domain (9), scheduler (8 unit + 23 integration),
formats (17), document (14), CLI (2), and UI logic (20). CI additionally runs
GUI smoke tests on Windows, macOS, Linux X11, and Linux Wayland.

## License and Third-Party Components

- Open Stochogram is distributed under the [Apache License 2.0](LICENSE).
  Copyright [2026] uwa9k073.
- ProjectLibre code and assets were not copied; see `docs/audit.md`.
- GPUI (`gpui`, `gpui_platform`, `gpui_platform_macos`, etc.) is distributed
  under Apache-2.0.
- The single-line input field at `crates/ui_gpui/src/components/text_input.rs`
  is adapted from the official GPUI `examples/input.rs` example (Apache-2.0,
  Zed Industries).
- `roxmltree` (MIT/Apache-2.0) is used to read MS Project XML, `quick-xml` (MIT)
  to escape XML on write, `yaml_serde` (MIT/Apache-2.0) for YAML, `serde_json`
  (MIT/Apache-2.0) for JSON, and `dirs` (MIT/Apache-2.0) for the configuration
  directory.
- Other dependencies are listed in `Cargo.lock`; before distribution, their
  licenses should be checked with an automated audit (for example, `cargo deny`
  or `cargo license`).
