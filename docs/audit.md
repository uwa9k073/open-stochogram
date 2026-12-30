# ProjectLibre, File Formats, and MVP Scope Audit

## 1. Research Scope

The open-source ProjectLibre project (upstream repository
`smartqubit/projectlibre`) was used as a functional reference. The Java source
code is not present in the Open Stochogram working tree and has not been
modified.

Recorded observations:

- the latest upstream commit is dated 2015-11-23; the project is effectively
  inactive;
- its license is CPAL 1.0 with an alternative ProjectLibre License; the terms
  require separate legal review before any code or asset reuse;
- no ProjectLibre code, resources, or sample files have been copied into Open
  Stochogram;
- the original supports MS Project XML (namespace
  `http://schemas.microsoft.com/project`), `.mpp`, and its own `.pod` format
  for import;
- key product entities include hierarchical tasks and milestones, lagged
  dependencies, work calendars, resources and assignments, date constraints,
  summary tasks, Gantt charts, task tables, and critical-path calculations.

## 2. MVP Scope (v0.1.0)

The goal is to replace the scheduling core and provide a basic UI, not to
reproduce all ProjectLibre features in the first release.

The MVP includes:

- a custom Rust core independent of the UI;
- tasks, milestones, hierarchy (WBS), and summary tasks;
- four dependency types (FS, SS, FF, SF) and working-time lags;
- a project calendar and calendar overrides for tasks and resources;
- deterministic schedule calculation: forward pass, date constraints (ASAP,
  SNET, SNLT, MSO, MFO, FNET, FNLT), summary-task rollup, and cycle detection;
- work/material resources, percentage-based assignments, load profiles, and
  over-allocation warnings;
- critical path and total float for projects using a single calendar;
- native, versioned `.stochogram` format with atomic writes and round-trip
  tests;
- GPUI desktop UI: task table, Gantt chart, inspectors, Resources tab, undo/redo,
  and keyboard shortcuts;
- `app` crate with a document model, commands, and protection against invalid
  or unschedulable changes.

## 3. Additions in v0.2.0

- **MS Project XML (MSPDI)**: read and write `.xml` files with the namespace
  `http://schemas.microsoft.com/project`; supports tasks, milestones, WBS,
  notes, FS/SS/FF/SF dependencies with lags, date constraints, calendars with
  exceptions, resources, and assignments. Covered by round-trip tests. On
  import, `ALAP` (`ConstraintType` 1) maps to `ASAP` because the domain does not
  yet support backward scheduling from a late date. Unknown elements are
  ignored to support different MS Project versions.
- **JSON/YAML**: `.json`, `.yaml`, and `.yml` use the same versioned envelope as
  `.stochogram`, with atomic writes and the same validations.
- **Migrations and compatibility**: v0 (raw project) → v1, reject future
  versions, and use `serde(default)` for new optional v1 fields.
- **Dialogs and recent projects**: system `Open…`/`Save As…` dialogs through
  GPUI, a recent-files list in the user's configuration directory, and
  unsaved-change warnings for New/Open/close and the platform quit shortcut
  (`⌘Q` on macOS, `Ctrl+Q` elsewhere).
- **CLI/headless**: `check` and `export` without starting the GUI.
- **Legacy `.mpp`/`.pod` formats**: clear errors without modifying the file;
  see the research below.

## 4. `.pod`, `.mpp`, and License Research

The goal is to document technical and licensing constraints without copying
ProjectLibre code or making premature decisions.

### `.pod` (ProjectLibre / OpenProj)

- ProjectLibre's proprietary format. According to public descriptions, starting
  with ProjectLibre 1.5.5, `.pod` stores two copies of a plan: serialized Java
  data and, after a delimiter, a complete MS Project XML (MSPDI) representation
  of the same model. Older ProjectLibre versions and OpenProj do not include
  the XML section.
- The implemented import path does not reuse external code:
  `extract_pod_xml` searches for the last
  `@@@@@@@@@@ProjectLibreSeparator_MSXML@@@@@@@@@@` delimiter, extracts the XML
  document that follows, and passes it to the custom MSPDI parser. It has been
  tested with real user-provided ProjectLibre files (`.pod` with embedded
  MSPDI, as well as separately exported `.xml` files).
- ProjectLibre export cases accounted for include calendar intervals
  `00:00–00:00` (full day) and `23:00–00:00` (until midnight), empty imported
  calendars, resource references to missing calendars, service assignments
  (`ResourceUID = -65535`), assignments to summary tasks, and FS dependencies
  between summary phases (expanded into a minimal set of dependencies between
  leaf tasks; the resulting finish date matched ProjectLibre on a real
  project). Unsupported dependency types on summary tasks are skipped.
- The ProjectLibre license (CPAL 1.0 / alternative ProjectLibre License) does
  not permit copying code or assets without review. None are copied: the
  implementation uses only the publicly observable file structure and a custom
  MSPDI parser.
- Source `.pod` files are opened read-only and never overwritten; saving to
  `.pod` is rejected with `LegacyFormatUnsupported`. Older `.pod` files without
  embedded XML (ProjectLibre < 1.5.5, OpenProj) return `PodWithoutXml` with a
  suggestion to export to MS Project XML.

### `.mpp` (Microsoft Project)

- Microsoft's proprietary binary format; there is no official public
  specification, and the format has changed across versions.
- Open implementations exist, such as MPXJ (Java, GNU LGPL), but porting or
  copying its code into an Apache-2.0 Rust project is undesirable and would
  require legal review. Using MPXJ as an external runtime would add a JVM
  dependency and distribution complexity.
- Alternatives include a clean-room parser based on public observations
  (high risk of errors and maintenance burden) or using MS Project XML as an
  interchange format. For v0.2.0, XML interchange was selected.
- `.mpp` files are currently rejected with a clear error before any write.

### v0.2.0 Dependency License Summary

- `roxmltree` — MIT/Apache-2.0 (XML reading);
- `quick-xml` — MIT (escaping when writing XML);
- `yaml_serde` — MIT/Apache-2.0 (YAML);
- `serde_json` — MIT/Apache-2.0 (JSON);
- `dirs` — MIT/Apache-2.0 (configuration directory).
- No ProjectLibre code, assets, or samples, and no MPXJ code, have been copied
  or used.

## 5. Deliberately Deferred

- `.mpp` import, pending separate license review and tests with real files;
  migration can use MS Project XML export.
- Older `.pod` files without embedded MSPDI (ProjectLibre < 1.5.5, OpenProj);
  these also require export to MS Project XML.
- Costs, baselines, resource leveling, multiple calendars in the backward CPM
  pass, printing, and chart export.
- ALAP/backward scheduling from a finish date and material inventory
  consumption.
- Inline table editing, drag-and-drop, themes, and localization.

An open or save error must not overwrite an existing file: unsupported
extensions are rejected before writing, and saves use a temporary file followed
by an atomic `rename`.

## 6. Acceptance Criteria

- The workspace builds and runs on macOS (verified locally); the core does not
  depend on GPUI and can be tested independently.
- `cargo test --workspace` passes (78 tests: domain, calendar, 23 scheduler
  integration scenarios, formats including MS Project XML, JSON/YAML,
  migrations, document, CLI, and UI logic).
- The “open → edit → save → open” workflow preserves data (covered by format
  round-trip tests and `Document` tests, including `.xml`, `.json`, `.yaml`, and
  `.yml`).
- `.mpp`/`.pod` and invalid-data errors do not modify an existing file.
- Long task lists render using `uniform_list` virtualization; the table and
  Gantt chart have synchronized vertical scrolling.
- Headless `check` and `export` commands work without opening a window.

## 7. Risks and Mitigations

| Risk | Mitigation |
| --- | --- |
| GPUI < 1.0 and unstable API | Pin `gpui` and `gpui_platform` to `=0.3.0` |
| Shaders do not build on macOS without the Xcode Metal Toolchain | Enable the `runtime_shaders` feature on `gpui_platform` |
| The macOS GPUI backend does not load fonts or render text without `font-kit` | Explicitly enable the `font-kit` feature |
| Crash/inconsistent state after a failed command | Apply commands to a copy, validate and schedule before committing |
| File corruption during save | Serialize and validate in memory, then write to `.tmp`, `sync_all`, and `rename` |
| Cyclic dependencies | Return an explicit scheduler error listing the cycle tasks |
| Dependencies on summary tasks | Reject in validation and scheduling |
| Future file version breaks reading | Check version before deserialization; reject with `UnsupportedVersion` |
| Unsaved changes lost on close | `on_window_should_close` + Save/Discard/Cancel modal |
| `.mpp`/`.pod` corrupt source file | Reject `.mpp` and `.pod` writes before I/O; read `.pod` only and never modify it |
