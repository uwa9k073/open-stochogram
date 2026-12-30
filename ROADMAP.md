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

## 0.2.x — UI Stabilization, CI, and Cross-Platform Support (complete)

- [x] GitHub Actions CI: formatting, Clippy, rustdoc, workspace tests on
      Ubuntu/macOS/Windows, and GUI smoke tests on Windows, macOS, Linux X11,
      and Wayland with video artifacts; release workflow for Windows, macOS,
      and Linux.
- [x] Cross-platform controls: `Ctrl`/`⌘`, toolbar shortcut hints, and
      normalized pixel events for Gantt scrolling.
- [x] Interactive workspace layout: draggable splitters with width limits,
      Split view / single-panel / Inspector modes, inspector visibility
      controls, and active button states.
- [x] Responsive task, resource, and assignment tables with consistent,
      flexible header and row columns and updated borders.
- [x] GPUI unit tests for panel layout, splitter dragging, inspector toggling,
      and synchronized Gantt/task-table scrolling.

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
