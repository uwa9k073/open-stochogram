# Guide for AI Agents

## Before You Start

- Read this file and the relevant sections of `CONTRIBUTING.md`, `README.md`,
  and `docs/architecture.md`.
- Check `git status`. Do not overwrite or remove user changes, and keep your
  work within the scope of the requested task.
- Look for existing implementations and tests before adding abstractions or
  changing behavior.

## Architecture

The workspace consists of these crates:

- `domain` — project model, calendars, and validation;
- `scheduler` — schedule calculations, resource loads, and critical path;
- `formats` — file formats, migrations, and atomic saves;
- `app` — document, commands, and undo/redo;
- `cli` — headless commands;
- `ui_gpui` — GPUI interface and executable.

Preserve the dependency direction: `ui_gpui → cli → app → formats/scheduler → domain`.
The scheduling and file-format core must not depend on the UI or GPUI.

## Change Guidelines

- Follow the existing Rust style (edition 2024) and use the Rust 1.100.1
  toolchain pinned in `rust-toolchain.toml`.
- Preserve deterministic calculations. A failed command must not modify the
  document or enter the undo/redo history.
- For file operations, validate and serialize data before writing atomically.
  An error must not corrupt or overwrite an existing file.
- Add focused tests for new behavior and bug fixes.
- For changes to formats, the CLI, UI, or architecture, update the directly
  relevant documentation (`README.md`, `CHANGELOG.md`, `docs/architecture.md`).
- Do not copy code or assets from the Java version of ProjectLibre. See
  `SECURITY.md` for the private vulnerability reporting policy.
- Avoid adding dependencies without a clear need; GPUI versions are pinned to
  `=0.3.0`.

## Checks

Run the smallest checks appropriate for the change. For Rust code, use:

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
```

For UI changes or application startup changes, also run the smoke check when a
window server is available:

```sh
cargo run --locked -p ui_gpui -- smoke fixtures/smoke.stochogram
```

In your final message, briefly state what changed and which checks passed.
Explicitly mention any check that was not run or failed.
