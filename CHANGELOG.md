# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- **Documentation**: all documentation and guides translated to English.

## [0.2.4] — 2026-12-31

### Added

- **Custom GPUI scrollbars**: the Gantt body (one shared vertical scrollbar
  for the task table and Gantt timeline), resource list, assignments table,
  and inspector now use custom draggable scrollbars, including a horizontal
  Gantt timeline scrollbar. The inspector scrollbar overlays its scrolling
  viewport, so the thumb stays put while content scrolls; with the inspector
  visible, workspace height stays constrained so the last table row, Gantt
  body, and horizontal Gantt scrollbar remain reachable.
- **Gantt calendar header**: ProjectLibre-style timescale zoom with five
  presets (Year / Quarter, Year / Month, Month / Week, Week / Day, Day /
  Hour). The two-tier header shows the coarser unit on top (year, month,
  week, or day) and the finer unit below (quarter, month, week, day, or
  six-hour ticks); in Week / Day mode the top row is split by weeks and
  labelled with the week start date (`Month Day, Year`). The Zoom buttons
  switch between presets, and the toolbar shows the active scale.
- **UI tests**: date formatting with the year, scrollbar geometry and
  dragging, inspector scrollbar stability and workspace height with a tall
  inspector, horizontal Gantt timeline scrolling, timescale preset stepping,
  and two-tier calendar header segments at every scale.

### Changed

- **Dates**: task start/finish dates in the task table, selected-task
  inspector, and project summary/status bar now include the year.
- **Weekends**: weekends are shaded in the Gantt header and chart body,
  including on selected rows.

## [0.2.3] — 2026-12-30

### Added

- **GPUI UI tests**: added `gpui` with `test-support` as a dev dependency;
  added tests for panel layout and width constraints, inspector visibility and
  focus consistency, splitter dragging, and visibility of the last task-table
  row while scrolling the Gantt chart.

### Changed

- **Resizable panels**: vertical splitters can be dragged to change the widths
  of the task table, Gantt chart, resource list, assignments, and inspector.
  Widths account for the available window width and panel minimums/maximums.
  Buttons above the workspace can expand a panel to fill the available space,
  return to Split view, hide/show the inspector, and indicate the active mode;
  showing the inspector from single-panel mode returns to Split view.
- **Task, resource, and assignment tables**: headers and rows use consistent,
  flexible columns and expand to the panel width; updated border colors and
  removed unnecessary bottom grid lines from the task table.

## [0.2.2] — 2026-12-28

### Changed

- **Cross-platform controls**: application and text-editing shortcuts use
  `Ctrl` on Windows/Linux and `⌘` on macOS; the character palette is available
  only on macOS. Toolbar shortcut hints match the platform, and Gantt scrolling
  handles normalized pixel events, including line-based scrolling.

## [0.2.1] — 2026-12-27

### Added

- **CI (GitHub Actions)**: `.github/workflows/ci.yml` workflow with formatting,
  Clippy and rustdoc (`-D warnings`) checks, workspace tests on Ubuntu 24.04,
  macOS (`macos-latest`), and Windows 2022, and GUI smoke tests on Windows,
  macOS, Linux X11 (Xvfb), and Linux Wayland (Sway headless + pixman).
- **GUI smoke mode**: `stochogram smoke [PROJECT]` opens the main window, loads
  a project, renders three frames, and closes. On Linux it requires a window
  server and verifies the backend via `STOCHOGRAM_SMOKE_COMPOSITOR`
  (`X11`/`Wayland`). Added the `fixtures/smoke.stochogram` fixture, a composite
  action for installing Linux dependencies, and
  `.github/scripts/smoke-linux.sh` for CI.
- **Smoke video artifacts**: CI records the window during GUI smoke tests on
  Windows, macOS, Linux X11, and Linux Wayland, and uploads MP4 files as
  `smoke-<backend>` artifacts. Added `.github/scripts/smoke-macos.sh`,
  `.github/scripts/smoke-windows.ps1`, recording support in `smoke-linux.sh`,
  and a short delay after the third frame to keep the window visible.
- **Release workflow**: `.github/workflows/release.yml` builds
  `stochogram-<version>-<target>` archives for Windows, macOS, and Linux
  (x86_64 and ARM64) on `v*` tags and manual runs, generates `SHA256SUMS`, and
  creates or updates a draft GitHub Release.
- **GPUI Linux backends**: enabled the `x11` and `wayland` `gpui_platform`
  features in `ui_gpui` so one binary works with both compositors.
- **Project documentation**: `CONTRIBUTING.md`, `SECURITY.md`,
  `CODE_OF_CONDUCT.md`, `rust-toolchain.toml` (Rust 1.100.1), and
  `.editorconfig`; README now includes a CI badge, Linux dependencies, smoke
  tests, and workflow details; updated `docs/architecture.md`.

## [0.2.0] — 2026-12-26

### Added

- **MS Project XML (MSPDI)**: import and export `.xml` files using the
  `http://schemas.microsoft.com/project` namespace. Supports tasks and
  milestones, WBS and summary tasks, notes, FS/SS/FF/SF dependencies with lags,
  date constraints, calendars with workdays and exceptions, `Work`/`Material`
  resources, assignments, and load percentages. Import tolerates unknown
  elements; `ConstraintType` ALAP (1) is imported as ASAP. Export and subsequent
  import are covered by round-trip tests.
- **JSON and YAML**: direct support for `.json`, `.yaml`, and `.yml` using the
  same versioned envelope as `.stochogram` (`format: "open-stochogram"`,
  `version: 1`); format is selected by extension and writes are atomic.
- **Format migrations and compatibility**: version migration chain, v0 (raw
  project object) → v1 migration, clear rejection of future versions, and
  support for v1 files that lack new optional collections.
- **File dialogs**: `Open…` and `Save As…` use GPUI system dialogs
  (`prompt_for_paths` / `prompt_for_new_path`); the toolbar path field still
  allows direct file opening and saving.
- **Recent projects**: list of up to 10 recent files stored in `recent.json` in
  the user's configuration directory (`dirs`), with a `Recent` panel for
  one-click opening and clearing; missing files are discarded on load.
- **Unsaved-change protection**: modal save/cancel/discard dialog when creating
  a project, opening another file, closing the window, using `Cmd+Q`, or closing
  the window through the system (`Window::on_window_should_close`).
- **CLI/headless** (`cli` crate, `stochogram` binary): `check <PROJECT>`
  validates a project and prints a schedule summary; `export <INPUT> <OUTPUT>`
  converts between `.stochogram`, `.json`, `.yaml`/`.yml`, and `.xml`; also
  `--help` and `--version`.
- **ProjectLibre `.pod` import**: for ProjectLibre 1.5.5+ files, extracts the
  embedded MSPDI section after the `ProjectLibreSeparator_MSXML` delimiter and
  passes it to the custom MS Project XML parser. Handles ProjectLibre export
  specifics: calendars with midnight-spanning and “24-hour” intervals, empty
  imported calendars, missing resource calendars, service assignments
  (`-65535`, summary tasks), and dependencies on summary phases (FS links are
  expanded into links between leaf tasks). The source `.pod` is not modified;
  saving to `.pod` is rejected.
- **Legacy format errors**: `.mpp` and older `.pod` files without embedded XML
  return a clear error suggesting export to MS Project XML and never modify the
  source file; format and license research is documented in `docs/audit.md`.
- Documentation: `README.md`, `docs/audit.md`, `docs/architecture.md`,
  `ROADMAP.md`, and `CHANGELOG.md`.
- Apache-2.0 license (`LICENSE`, Copyright [2026] uwa9k073) and `license`
  fields in all crate manifests.
- Split `ui_gpui` into modules and components, each with its own file
  (`toolbar`, `tabs`, `task_table`, `gantt_view`, `inspector`,
  `task_inspector`, `resource_inspector`, `resource_list`, `assignments_table`,
  `status_bar`, `recent_bar`, `unsaved_dialog`, `workspace`, `text_input`, and
  `widgets`). Form handlers live beside their components; `app.rs` stores state
  and selection; `recent.rs` manages recent-project persistence.

### Fixed

- The `+ Task` button is now available while a task is selected, allowing new
  root tasks to be created without clearing the selection.
- Clicking a task-table row, task, resource, assignment, or dependency removes
  focus from text fields, restoring keyboard navigation and shortcuts.
- Clicking the empty area below task, resource, or assignment rows clears the
  selection (`Selected`) without affecting selection when clicking on a row.
- Closing the main window with the close button now exits the application
  instead of leaving it running without a window; unsaved changes are
  intercepted by the dialog.

## [0.1.0] — 2026-12-25

First working MVP.

### Added

- **Five-crate workspace**: `domain`, `scheduler`, `formats`, `app`, and
  `ui_gpui`; the core is independent of the UI.
- **Domain**: tasks, milestones, hierarchy and summary tasks; work calendars
  with date exceptions; `Work`/`Material` resources; percentage assignments;
  FS/SS/FF/SF dependencies with working-time lags; date constraints
  ASP/SNET/SNLT/MSO/MFO/FNET/FNLT; structured project validation.
- **Scheduler**: deterministic topological forward pass with WBS tie-break,
  cycle detection, summary-task rollup, sweep-line resource-load calculation
  using resource calendars, critical path, and total float for a single project
  calendar.
- **Native `.stochogram` format**: versioned JSON envelope
  (`format: "open-stochogram"`, `version: 1`), atomic saves via a temporary
  file, and rejection of unsupported extensions without writing a file.
- **Document and commands**: `Document` with schedule cache, undo/redo, and
  dirty state; commands are applied to a copy, validated, and scheduled before
  commit.
- **GPUI 0.3.0 UI**: task table with `uniform_list` virtualization, Gantt chart
  rendered on `canvas` with milestones, dependencies, weekends, zoom at 8–96
  px/day, and synchronized scrolling; project, task, dependency, and resource
  inspectors; Resources tab with peak load and over-allocation warnings; error
  status bar; open a file from a command-line argument.
- **Keyboard shortcuts**: `Cmd+S/O/N/Q`, `Cmd+Z/Shift+Z`, `↑/↓`,
  `Delete/Cmd+Backspace`, `Cmd+=/-`, `Esc`.
- **Tests**: 64 tests (domain, calendar, 23 scheduler integration scenarios,
  format round-trips and errors, document commands, UI logic).
- **macOS builds**: `runtime_shaders` (no Xcode Metal Toolchain required) and
  `font-kit` (system font loading) features.

### Notes

- No ProjectLibre code or assets were copied; the Java version was not modified.
- `.pod`, `.xml` (MS Project XML), and `.mpp` import were not yet implemented.
- The custom `TextInput` is adapted from the official GPUI
  `examples/input.rs` example (Apache-2.0, Zed Industries).
