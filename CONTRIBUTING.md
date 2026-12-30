# Contributing to Open Stochogram

Thank you for your interest in the project. Open Stochogram is a
cross-platform project planner built with Rust and GPUI; the scheduling and
file-format core is independent of the UI. Changes should preserve this
separation, deterministic calculations, and atomic file writes.

## Requirements

- Rust **1.100.1** (edition 2024). The version is pinned in
  `rust-toolchain.toml` and installed automatically when using
  [rustup](https://rustup.rs/).
- On Linux, system libraries are required to build and run GPUI (X11 and
  Wayland), fonts, and software Vulkan/GL:

  ```sh
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends \
    build-essential \
    libfontconfig-dev \
    libgl1-mesa-dri \
    libwayland-dev \
    libx11-xcb-dev \
    libxcb-randr0-dev \
    libxcb-xfixes0-dev \
    libxkbcommon-dev \
    libxkbcommon-x11-dev \
    libvulkan1 \
    mesa-vulkan-drivers \
    pkg-config
  ```

- Local Linux smoke tests additionally require `xvfb`, `xauth`,
  `x11-xkb-utils`, and `ffmpeg` (X11) and/or `sway`, `grim`, and `ffmpeg`
  (Wayland).
- On macOS, the `runtime_shaders` and `font-kit` features allow builds without
  the Xcode Metal Toolchain; see `crates/ui_gpui/Cargo.toml`.

## Build and Run

```sh
git clone https://github.com/uwa9k073/open-stochogram.git
cd open-stochogram
cargo run --locked -p ui_gpui
# open a project:
cargo run --locked -p ui_gpui -- fixtures/smoke.stochogram
# headless commands:
cargo run --locked -p ui_gpui -- check fixtures/smoke.stochogram
cargo run --locked -p ui_gpui -- export fixtures/smoke.stochogram /tmp/smoke.xml
```

## Checks Before a Pull Request

All commands should pass without warnings:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
```

CI (`.github/workflows/ci.yml`) runs the same checks. If dependencies change,
update `Cargo.lock` (`cargo check --workspace` or `cargo update`) and verify
that the build succeeds with `--locked`.

## GUI Smoke Test

Smoke mode opens the actual `stochogram` main window, loads
`fixtures/smoke.stochogram` (if a path is supplied), renders three frames,
briefly keeps the window visible, and closes it cleanly:

```sh
cargo run --locked -p ui_gpui -- smoke fixtures/smoke.stochogram
```

On Linux, smoke tests require a real window server; GPUI's automatic headless
mode is treated as an error. The `STOCHOGRAM_SMOKE_COMPOSITOR` variable accepts
`X11` or `Wayland` (case-insensitive) and additionally checks the selected
backend. The CI script starts an isolated Xvfb (X11) or Sway (Wayland) and
checks the backend:

```sh
bash .github/scripts/smoke-linux.sh x11
bash .github/scripts/smoke-linux.sh wayland
```

In an existing Wayland session, run:

```sh
STOCHOGRAM_SMOKE_COMPOSITOR=Wayland \
  cargo run --locked -p ui_gpui -- smoke fixtures/smoke.stochogram
```

On macOS and Windows, smoke tests run without additional environment variables.
If the window does not render three frames within 60 seconds, the smoke test
fails.

CI scripts also record smoke-window video in `artifacts/`:
`.github/scripts/smoke-linux.sh` (X11 via `ffmpeg`, Wayland via `grim` frames),
`.github/scripts/smoke-macos.sh` (`avfoundation` with `screencapture` fallback),
and `.github/scripts/smoke-windows.ps1` (`gdigrab`). Videos are uploaded as
workflow artifacts. If `ffmpeg`/`grim` is unavailable, the Linux script warns
but still runs the smoke test.

## Continuous Integration

The `.github/workflows/ci.yml` workflow runs on pushes to `develop` and `main`,
on every pull request, and manually (`workflow_dispatch`):

- **Formatting** — `cargo fmt --all --check`;
- **Clippy and docs** — Clippy on all targets and rustdoc with `-D warnings`
  on Ubuntu;
- **Tests** — `cargo test --locked --workspace` on Ubuntu 24.04, macOS
  (`macos-latest`), and Windows 2022;
- **GUI smoke** — build `ui_gpui`, run `stochogram smoke`, and record video on
  Windows, macOS, Linux X11 (Xvfb), and Linux Wayland (Sway headless + pixman),
  uploading `smoke-*` artifacts.

The Linux smoke steps can be reproduced locally using the commands above and
`.github/scripts/smoke-linux.sh`.

The `.github/workflows/release.yml` workflow runs on `v*` tags and manually. It
builds `stochogram-<version>-<target>` archives for Windows, macOS, and Linux
(x86_64 and ARM64), and creates a draft GitHub Release with `SHA256SUMS`.

## Change Guidelines

- The core (`domain`, `scheduler`, `formats`) and `cli` must not depend on GPUI
  or the UI. Dependencies point downward:
  `ui_gpui → cli → app → formats/scheduler → domain`.
- `gpui` and `gpui_platform` are pinned to `=0.3.0`; discuss changes requiring
  another version separately.
- Do not copy code or assets from, or modify, the Java version of ProjectLibre;
  see `docs/audit.md`.
- A failed command must not modify the document or an existing file: validate
  before writing and use atomic writes through a temporary file.
- Add tests for new behavior. Update `README.md`, `CHANGELOG.md`, and
  `docs/architecture.md` when changing the CLI, file formats, UI, or
  architecture.
- Follow `cargo fmt` (four spaces, default `rustfmt` settings) and
  `.editorconfig`. Add `///` documentation to public items where appropriate.
- Write clear user-facing error messages (English, matching the existing
  module style); format and CLI errors should suggest a next step.

## Commits and Pull Requests

- Make small, meaningful commits. Conventional Commits are encouraged
  (`feat:`, `fix:`, `docs:`, `ci:`, `test:`, `refactor:`, `chore:`).
- In the PR description, summarize the change, affected crates, and checks run
  (`cargo test`, smoke tests on relevant platforms).
- For UI changes, include reproduction steps and, if possible, the platform and
  compositor (X11, Wayland, macOS, Windows).
- By participating, you agree to the [Code of Conduct](CODE_OF_CONDUCT.md).
- Report vulnerabilities privately according to [SECURITY.md](SECURITY.md),
  not through a public issue.
