# Open Stochogram Architecture

## 1. Overview

The workspace is split into independent crates:

```
domain     — project model, calendars, tasks, resources, dependencies, validation
scheduler  — schedule calculations, resource loads, critical path
formats    — .stochogram/.json/.yaml/.xml, migrations, atomic read/write
app        — document, commands, undo/redo, dirty state
cli        — argument parsing and headless check/export commands
ui_gpui    — GPUI 0.3.0 desktop interface, smoke mode, stochogram binary
```

Dependencies point only downward: `ui_gpui → cli → app → formats/scheduler → domain`.
The scheduler and file formats do not depend on the UI; `cli` also does not
depend on GPUI.

## 2. Domain (`crates/domain`)

- Time: `chrono::NaiveDate` for the project start date and minute-precision
  `NaiveDateTime` for the schedule. Durations and lags are working minutes.
- Calendar: seven `DaySchedule` entries per week (0 is Monday) and date
  exceptions (`BTreeMap<NaiveDate, DaySchedule>`). The default workweek is
  Monday–Friday, 08:00–12:00 and 13:00–17:00.
- Task: name, notes, parent, duration (`None` for summary tasks, `Some(0)` for
  milestones), constraint type and date, and an optional calendar.
- Summary tasks are determined by whether they have children; structural
  commands in `app` normalize the flag.
- Resources: `Work`/`Material`, capacity 1..=1000%; assignments of 1..=100% are
  allowed only for work resources and leaf tasks.
- Dependencies: FS/SS/FF/SF; references to summary tasks are prohibited.
- `validation` returns structured `ValidationErrors`.

## 3. Scheduler (`crates/scheduler`)

- `WorkCalendar` finds working time, shifts by N working minutes, and counts
  working time between dates. The project, task, or resource calendar is used.
- Scheduling is deterministic: Kahn topological sorting with a WBS tie-break,
  followed by a forward pass over leaf tasks. Cycles return
  `ScheduleError::Cycle`.
- Constraints: ASAP, SNET, SNLT, MSO, MFO, FNET, FNLT. SNLT/FNLT violations are
  recorded in the result rather than silently ignored.
- Dependency lag is measured using the successor task's calendar.
- Summary tasks are rolled up from descendants (earliest start, latest finish,
  and total duration).
- Resource loads are calculated with a sweep line over assignment work
  intervals; non-working time from the resource calendar is excluded.
  `ResourceLoad` stores peak load and over-allocation.
- The backward CPM pass (total float and critical path) runs only if all leaf
  tasks use the project calendar. Otherwise, `cpm_available = false`, float is
  `None`, and `critical_path` is empty. This is an intentional limitation of
  the single-calendar backward pass.

## 4. Formats (`crates/formats`)

The format is selected by file extension (case-insensitive):

| Extension | Module | Contents |
| --- | --- | --- |
| `.stochogram` | `lib.rs` | Native JSON envelope, `format: "open-stochogram"` |
| `.json` | `lib.rs` | The same versioned envelope in JSON |
| `.yaml`, `.yml` | `lib.rs` (`yaml_serde`) | The same versioned envelope in YAML |
| `.xml` | `msproject.rs` | MS Project XML (MSPDI) |
| `.pod` | `msproject.rs` + `lib.rs` | ProjectLibre 1.5.5+ import (embedded MSPDI) |

JSON/YAML envelope:

```json
{ "format": "open-stochogram", "version": 1, "project": { ... } }
```

- `parse`/`parse_yaml` check the `format` tag and integer `version`, then
  validate the project; `parse_yaml` uses the same envelope parsing.
- **Compatibility and migration policy** (`migrations.rs`):
  - the reader accepts versions no greater than `FORMAT_VERSION` (`1`);
  - future versions are rejected with `FormatError::UnsupportedVersion` before
    deserializing the project;
  - each older version is converted step by step: v0 (raw project object
    without an envelope) → v1 (envelope with `format`/`version`);
  - new optional fields within a version use `#[serde(default)]`, so older v1
    files without `resources`/`assignments`/`dependencies` collections remain
    loadable.
- **MS Project XML** (`msproject.rs`): namespace
  `http://schemas.microsoft.com/project`, root `<Project>`. Mapping:
  - hierarchy uses `OutlineLevel` in document order; tasks with children become
    summary tasks (`duration_minutes = None`);
  - `ConstraintType`: 0/1 → ASAP (ALAP is not represented in the domain),
    2 → MSO, 3 → MFO, 4 → SNET, 5 → SNLT, 6 → FNET, 7 → FNLT;
  - `PredecessorLink.Type`: 0 → FF, 1 → FS, 2 → SF, 3 → SS; `LinkLag` is in
    tenths of a minute, so lag is stored in minutes (`LinkLag / 10`);
  - `Resource.Type`: 0 → `Material`, 1 → `Work`; `MaxUnits` and
    `Assignment.Units` are fractions (1.0 = 100%) and are clamped to domain
    limits when read;
  - calendars use `Calendars/Calendar/WeekDays/WeekDay` (DayType 1 = Sunday …
    7 = Saturday), `Exceptions`/`Exception`, and `WorkingTimes`; exceptions are
    expanded by date with protection against excessively large ranges;
  - task/resource/assignment/calendar UIDs equal local IDs; UID 0 (project
    summary) is skipped; unknown elements are ignored;
  - durations are serialized as ISO 8601 (`PT{h}H{m}M0S`), and notes are
    escaped;
  - **ProjectLibre compatibility**: `00:00–00:00` intervals are treated as
    full days, `23:00–00:00` as an interval ending at midnight, and intervals
    are sorted; empty imported calendars receive the default workweek; missing
    resource calendars use the project calendar; service assignments
    (`ResourceUID < 0`, summary tasks) are skipped; FS dependencies on summary
    tasks are expanded into dependencies between leaf tasks (minimally, while
    accounting for internal phase chains).
- **`.pod` import**: `extract_pod_xml` finds the last
  `ProjectLibreSeparator_MSXML` delimiter, extracts the XML document following
  it, and passes it to `parse_xml`; the file is read-only. Older `.pod` files
  without an XML section return `FormatError::PodWithoutXml`.
- **Atomic writes**: `save_atomic` (and the specialized
  `save_native_atomic`, `save_json_atomic`, `save_yaml_atomic`, and
  `save_msproject_xml_atomic`) first serializes and validates the document in
  memory, then creates parent directories, writes `<file>.tmp` in the same
  directory, calls `sync_all`, and renames it over the target. On error, the
  temporary file is removed and the existing file is unchanged.
- **Format errors**: unsupported extensions return
  `FormatError::UnsupportedExtension`; `.mpp` and saving to `.pod` return
  `FormatError::LegacyFormatUnsupported` with a suggestion to export to MS
  Project XML; old `.pod` files without XML return
  `FormatError::PodWithoutXml`. Reads and writes do not modify the source file.

## 5. Application (`crates/app`)

`Document` stores:

- `Project`;
- a cached `Schedule`;
- the file path;
- `saved_snapshot` for dirty-state tracking (a new document is considered
  modified);
- undo/redo stacks.

All changes go through `Command` (`SetProjectName`, `AddTask`, `UpdateTask`,
`DeleteTask`, `AddDependency`, resources, assignments, etc.). A command is
applied to a copy of the project, checked with `domain::validate` and
`scheduler::schedule`, and only then are state and history updated. An error
does not modify the document or enter the undo history. `Document::open` and
`save_as` use the format dispatcher and update `saved_snapshot` only after a
successful write.

## 6. CLI (`crates/cli`)

The crate does not depend on GPUI and contains `parse_command` and `run`:

- `stochogram [PROJECT]` → start the GUI (handled by `ui_gpui`);
- `stochogram smoke [PROJECT]` → GUI smoke check (handled by `ui_gpui`);
- `stochogram check <PROJECT>` → `Document::open`, calculate, and print a
  summary;
- `stochogram export <INPUT> <OUTPUT>` → open, validate the schedule, and
  atomically save in the format indicated by the output extension;
- `--help` / `--version`.

Argument errors return code 2; runtime errors return code 1. The `stochogram`
binary in `ui_gpui` first calls `cli::parse_command`, then starts the GUI for
`Command::Gui` and `Command::Smoke`; `cli::run` rejects GUI commands as
inapplicable to headless execution.

## 7. UI (`crates/ui_gpui`)

- One `stochogram` binary; run with `cargo run -p ui_gpui [path]`, smoke test
  with `cargo run -p ui_gpui -- smoke [path]`.
- Window size is 1440×900 (minimum 1040×640). It receives focus on startup; the
  title includes `*` when the document is unsaved.
- Toolbar: path field, Open…, Load, Save, Save As…, New, Recent, Undo, Redo;
  Tasks & Gantt and Resources tabs; status bar with errors/hints and a schedule
  summary.
- **File dialogs**: `Open…` calls `App::prompt_for_paths`
  (`PathPromptOptions { files: true, directories: false, multiple: false }`),
  and `Save As…` calls `App::prompt_for_new_path`; results are awaited through
  `cx.spawn` without blocking the UI. If the selected name has no extension,
  `.stochogram` is appended.
- **Recent projects**: `recent.rs` stores up to 10 paths in
  `<config_dir>/open-stochogram/recent.json`; missing files are discarded on
  load; open/save moves a path to the top; the `Recent` panel provides quick
  open and clear buttons.
- **Unsaved changes**: `PendingAction::{New, Open(path), Close}` and a modal
  overlay. `request_new_project`, `request_open_path`, `allow_window_close`,
  and `action_quit` (`⌘Q` on macOS, `Ctrl+Q` elsewhere) show a “Save changes /
  Discard / Cancel” dialog when the document is dirty. System window closure is
  intercepted by `Window::on_window_should_close`, which returns `false` until
  the user resolves unsaved changes; after saving or discarding, the pending
  action runs. On close, `force_close` is set and `cx.quit()` is called.
  Closing a clean window exits through `on_window_closed` → `cx.quit()`.
- Tasks & Gantt: task table via `uniform_list` (virtualizes long lists), Gantt
  chart via `canvas` (bars, milestones, summary tasks, dependencies, critical
  path), vertical scrolling synchronized through `UniformListScrollHandle`,
  ProjectLibre-style timescale presets (Year / Quarter at 4 px/day, Year /
  Month at 8, Month / Week at 16, Week / Day at 32, Day / Hour at 96), and
  day-based panning. The Gantt header is two-tiered: the top row shows the
  coarser unit (year, month, week, or day) and the bottom row the finer unit
  (quarter, month, week, day, or six-hour ticks), with labels aligned to the
  chart body grid; the Week / Day top row groups days by week and labels each
  cell with its week start date (`Month Day, Year`). Weekend columns are
  shaded in the header at day-level
  scales and in the chart body, including over selected rows. Task dates in
  the table, selected-task inspector, and status bar include the year.
- **Custom scrollbars**: `components/scrollbar.rs` renders interactive overlay
  scrollbars for the Gantt body (one vertical scrollbar shared by the task
  table and Gantt timeline), resource list, assignments table, and inspector,
  plus a horizontal Gantt timeline scrollbar driven by `gantt_offset_days`.
  The inspector scrollbar is a sibling overlay of the scrollable viewport, not
  part of the scrolled content, so its track stays fixed while dragging.
  Thumbs are painted on a `canvas` inside an interactive
  `div` using GPUI drag events and cleared on mouse-up at the workspace root;
  thumb geometry is computed from viewport/content extents and scroll offsets.
- **Panel layout**: buttons above the workspace switch between Split view,
  single-panel mode, and Inspector; the inspector can be hidden/shown. Panel and
  splitter widths (`SPLITTER_WIDTH = 6`, minimums and maximums in
  `constants.rs`) are calculated by `compute_panel_layout` in `workspace.rs`
  based on window width. Splitters can be dragged using GPUI drag events,
  constrained to available space, and reset on mouse-up. Changing tabs or
  showing the inspector from single-panel mode returns to Split view. Vertical
  flex containers use `min_h(0)` so tall inspector content cannot expand the
  workspace below the available height and clip the last table row, Gantt
  body, or horizontal Gantt scrollbar.
- Right inspector: project settings, selected task, and dependencies; the
  Resources tab shows the resource list with peak loads, assignments, and the
  resource/assignment inspector.
- The custom single-line `TextInput` (`components/text_input.rs`) follows the
  official GPUI `examples/input.rs` example (Apache-2.0): IME, selection,
  clipboard, platform UTF-16, and `unicode-segmentation`.
- UI code is split into components, each in its own file:

  ```
  crates/ui_gpui/src/
    main.rs          entry point, window, headless dispatcher, on_window_should_close
    smoke.rs         GUI smoke mode (3 frames, compositor/project checks)
    app.rs           AppView: document, selection, fields, tabs, undo/redo
    actions.rs       actions! and keyboard shortcut bindings
    formatting.rs    date/number parsers and value formatting
    gantt.rs         Gantt chart data, geometry, and rendering
    constants.rs     row sizes and panel limits
    recent.rs        persistence for the recent-project list
    components/
      mod.rs
      workspace.rs           root layout and Render for AppView
      toolbar.rs             file/history bar, Open/Save/Save As/New, dialogs
      tabs.rs                tabs and Gantt zoom/pan controls
      task_table.rs          virtualized task table
      gantt_view.rs          Gantt chart container and scrolling
      inspector.rs           shared right-inspector frame
      task_inspector.rs      project, task, dependency sections and forms
      resource_inspector.rs  resource and assignment sections and forms
      resource_list.rs       virtualized resource list
      assignments_table.rs   assignments table and add form
      scrollbar.rs           custom overlay scrollbars for panels and Gantt
      status_bar.rs          status and error bar
      recent_bar.rs          recent-project panel
      unsaved_dialog.rs      unsaved-changes modal
      widgets.rs             shared buttons, headings, and `field_box`
      text_input.rs          single-line text input
    tests.rs                 UI logic unit tests
  ```

  Form and button handlers live next to their components; `app.rs` stores
  shared state and selection, while `actions.rs` only binds keys to actions.
- Shortcuts: `⌘` on macOS and `Ctrl` elsewhere for Save, Save As, Undo/Redo,
  New, Open, Quit, zoom, and delete; Up/Down, Delete, and Esc (unfocus input).

### GPUI 0.3.0 on macOS

- `gpui` and `gpui_platform` are pinned to `=0.3.0`.
- `runtime_shaders` compiles Metal shaders at runtime, avoiding a requirement
  for the Xcode Metal Toolchain.
- `font-kit` is required: without it, the macOS GPUI backend warns “no text
  will be rendered” and does not load system fonts. With it, the default
  `.SystemUIFont` is used; there is no need to specify a separate font family.

### GPUI 0.3.0 on Linux

- The `x11` and `wayland` features for `gpui_platform` are enabled in
  `crates/ui_gpui/Cargo.toml` (they do not compile on other operating systems).
  GPUI selects Wayland when `WAYLAND_DISPLAY` is set, otherwise X11 when
  `DISPLAY` is set, and otherwise falls back to headless mode.
- On Linux, smoke mode (`smoke.rs`) treats headless mode as an error and, when
  `STOCHOGRAM_SMOKE_COMPOSITOR` is set (`X11`/`Wayland`, case-insensitive),
  compares it with `App::compositor_name()`.
- Smoke opens a real `AppView` window with `fixtures/smoke.stochogram`,
  activates it with `Window::activate_window()` (on macOS, GPUI pauses the
  display link for obscured windows), schedules three frames using
  `Window::on_next_frame`, prints a summary, and closes the window. A watchdog
  thread exits with code 1 after 60 seconds if the final frame has not occurred.
  Errors are printed and immediately call `exit(1)`, because macOS terminates
  the process inside `NSApplication.terminate` without returning from `run`.

## 8. Testing

- `domain`: 9 unit tests.
- `scheduler`: 8 calendar unit tests + 23 integration scenarios
  (`crates/scheduler/tests/scheduling.rs`).
- `formats`: 17 tests (round-trip `.stochogram`/JSON/YAML/XML, `.pod` import
  and ProjectLibre compatibility, v0 migration, v1 compatibility,
  versions/formats, errors, legacy extensions, atomicity, and preserving files
  on error).
- `app`: 14 tests (commands, undo/redo, dirty state, open/save, format
  dispatcher, legacy `.mpp`).
- `cli`: 2 tests (argument parsing and headless `check`/`export`).
- `ui_gpui`: 20 unit tests (parsers, date formatting with year, Gantt
  geometry/data, timescale presets and two-tier calendar header segments,
  scrollbar thumb metrics and dragging for vertical panels, inspector, and
  horizontal Gantt timeline, inspector scrollbar stability and tall-inspector
  layout bounds, constraint cycle, recent projects, panel layout and width
  limits, inspector toggling, splitter dragging, Gantt scrolling synchronized
  with the last task-table row).

There are 93 tests in total. `cargo fmt --all --check`,
`cargo test --locked --workspace`,
`cargo clippy --locked --workspace --all-targets -- -D warnings`, and
`RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps` pass
without warnings.

## 9. CI and Smoke Tests

The `.github/workflows/ci.yml` workflow (triggers: pushes to `develop`/`main`,
`pull_request`, `workflow_dispatch`) includes:

- `fmt`: `cargo fmt --all --check`;
- `clippy`: Linux dependencies, Clippy for the entire workspace with
  `-D warnings`, and rustdoc with `-D warnings`;
- `test`: Ubuntu 24.04, macOS (`macos-latest`), and Windows 2022 matrix running
  `cargo test --locked --workspace`;
- `smoke`: Windows, macOS, Linux X11, and Linux Wayland matrix running
  `cargo build --locked -p ui_gpui`, `stochogram smoke
  fixtures/smoke.stochogram`, and uploading the `smoke-<backend>` video
  artifact.

On Linux, the composite action `.github/actions/linux-deps` installs GPUI
system libraries, Mesa/Vulkan, and pkg-config. The
`.github/scripts/smoke-linux.sh` script runs X11 in Xvfb at 1600×1000 or
Wayland in Sway with the headless backend and pixman software renderer. It sets
`STOCHOGRAM_SMOKE_COMPOSITOR`, waits for the compositor socket, enforces a
timeout, and prints the compositor log on failure. Smoke scripts record window
video (`ffmpeg` x11grab, `grim` frames on Wayland, `avfoundation`/`screencapture`
on macOS, `gdigrab` on Windows). Smoke keeps the window open for about
1.2 seconds after the third frame so the recording captures the rendered UI.
Rust is pinned to `1.100.1` in `rust-toolchain.toml`; CI uses `dtolnay/rust-toolchain`
at the same version and `Swatinem/rust-cache`.

The `.github/workflows/release.yml` workflow (on `v*` tags and
`workflow_dispatch`) builds release binaries for Windows x86_64/ARM64, macOS
arm64/x86_64, and Linux x86_64/ARM64. It packages them as `.zip`/`.tar.gz`
archives with README, LICENSE, and CHANGELOG, generates `SHA256SUMS`, and
creates or updates a draft GitHub Release.

Run the smoke command locally with
`cargo run --locked -p ui_gpui -- smoke fixtures/smoke.stochogram`; Linux
requires `DISPLAY` (X11) or `WAYLAND_DISPLAY` (Wayland). See
`CONTRIBUTING.md` for contributor details.
