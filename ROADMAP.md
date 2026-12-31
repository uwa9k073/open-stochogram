# Open Stochogram Roadmap

The goal is to provide an open desktop alternative to ProjectLibre with a
reliable Rust scheduling core and a modern interface. Development proceeds
incrementally, with small changes, tests, and backward compatibility for the
native format. The Java version of ProjectLibre is not modified, and its code
and assets are not copied.

## 0.1.0 — MVP (complete)

- [x] Workspace crates: `domain` / `scheduler` / `formats` / `app` / `ui_gpui`.
- [x] Tasks, milestones, hierarchy, and summary tasks.
- [x] FS/SS/FF/SF dependencies, lags, date constraints, calendars, and
      exceptions.
- [x] Resources, assignments, load profiles, and critical path.
- [x] Native `.stochogram` format with round-trip tests and atomic writes.
- [x] UI: task table, Gantt chart, inspectors, resources, undo/redo, keyboard
      shortcuts, and list virtualization.
- [x] Documentation, ProjectLibre audit, and Apache-2.0 license.

## 0.2.0 — Files and Import/Export (complete)

- [x] MS Project XML import and export (namespace
      `http://schemas.microsoft.com/project`) with round-trip tests.
- [x] Direct JSON and YAML support (`.json`, `.yaml`, `.yml`): the same
      versioned envelope as `.stochogram`, with atomic writes.
- [x] File open/save dialogs and a recent-projects list.
- [x] Unsaved-changes warning when closing, using `Cmd+Q`, creating a project,
      or opening another project.
- [x] ProjectLibre 1.5.5+ `.pod` import: extract the embedded MSPDI section and
      support real ProjectLibre files; older `.pod` files without XML are
      rejected with a clear error without overwriting the source.
- [x] `.mpp` and license research: MS Project XML was selected for data
      exchange; `.mpp` files are rejected with a clear error without
      overwriting the source.
- [x] Command line: check schedules (`check`) and convert files (`export`)
      without starting the GUI.
- [x] Native-format version migrations and compatibility policy
      (v0 → v1, reject future versions, `serde(default)` for new fields).

## 0.2.1 — CI, Smoke Tests, and Project Tooling (complete)

- [x] GitHub Actions CI: formatting, Clippy, rustdoc (`-D warnings`), and
      workspace tests on Ubuntu, macOS, and Windows.
- [x] GUI smoke mode (`stochogram smoke [PROJECT]`) with
      `fixtures/smoke.stochogram`, Linux X11/Wayland smoke tests, and smoke
      video artifacts.
- [x] Release workflow for Windows, macOS, and Linux archives with `SHA256SUMS`.
- [x] GPUI Linux `x11` and `wayland` backends in one binary.
- [x] Project documentation and tooling: `CONTRIBUTING.md`, `SECURITY.md`,
      `CODE_OF_CONDUCT.md`, `rust-toolchain.toml` (Rust 1.100.1),
      `.editorconfig`, and updated README and architecture docs.

## 0.2.2 — Cross-Platform Input (complete)

- [x] Platform-aware shortcuts: `⌘` on macOS and `Ctrl` on Windows/Linux for
      application commands, text editing, delete, zoom, and quit; character
      palette only on macOS.
- [x] Toolbar shortcut hints match the platform.
- [x] Gantt scrolling handles normalized pixel events, including line-based
      scrolling.

## 0.2.3 — Interactive Panels and Table Layout (complete)

- [x] Interactive workspace layout: draggable splitters with width limits,
      Split view / single-panel / Inspector modes, inspector visibility
      controls, and active button states.
- [x] Responsive task, resource, and assignment tables with consistent
      flexible columns and updated borders.
- [x] GPUI unit tests for panel layout, splitter dragging, inspector toggling,
      and synchronized Gantt/task-table scrolling.

## 0.2.4 — Scrollbars and Gantt Calendar (complete)

- [x] Custom GPUI scrollbars for the Gantt body (a single vertical scrollbar
      shared with the task table), resource list, assignments table, and
      inspector, including a draggable horizontal scrollbar for the Gantt
      timeline.
- [x] Show the year in task start and finish dates (table, selected-task
      inspector, and project summary where relevant).
- [x] ProjectLibre-style Gantt timescale zoom with a two-tier calendar header:
      Year / Quarter, Year / Month, Month / Week, Week / Day, and Day / Hour
      presets, with the coarser unit on the top row and the finer unit on the
      bottom row; Week / Day groups the top row by weeks labelled with the
      week start date (`Month Day, Year`).
- [x] Clearly mark weekends in the Gantt header and chart body, including on
      selected rows.
- [x] Add unit/GPUI tests for the new UI behavior and synchronize
      `CHANGELOG.md`, `README.md`, and `docs/architecture.md`.

## 0.3.0 — Scheduling and Resources

- [ ] Multiple calendars in the backward CPM pass (total float and critical
      path without the `cpm_available` restriction).
- [ ] Calendar and exception editor (holidays, shortened workdays).
- [ ] Task and resource costs, and budgets.
- [ ] Baselines and variance comparison.
- [ ] Resource leveling and daily load profiles.
- [ ] Material resources with consumption and inventory replenishment.
- [ ] Calendar seams and calculation settings (hours per day, days per week).

## 0.4.0 — UX and Performance

- [ ] Inline table-cell editing and drag-and-drop hierarchy management.
- [ ] Drag and resize Gantt bars, and create dependencies with the mouse.
- [ ] Collapse/expand summary tasks, search, and filtering.
- [ ] Keyboard navigation in the table and inspector, and task copy/paste.
- [ ] Themes, UI scaling, and localization (Russian/English).
- [ ] Benchmarks for 10,000+ tasks, and profiling of scheduling and rendering.
- [ ] Contextual help and explanations of schedule constraints/conflicts.

## 1.0.0 — Stability and Distribution

- [ ] Stable `.stochogram` v1 format API and round-trip guarantees.
- [ ] Builds and installers for macOS, Linux, and Windows.
- [ ] Coverage of key ProjectLibre workflows for migration.
- [ ] Dependency license checks (`cargo deny`), SBOM, and release process.
- [ ] User documentation and migration guide.

## Principles

- The scheduling core and file format do not depend on the UI.
- A failed operation must never damage the document or an existing file.
- Scheduling must be deterministic and tests reproducible.
- Do not copy ProjectLibre code/assets without a license review.
- Preserve file backward compatibility as the format evolves.
