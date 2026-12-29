# Архитектура Open Stochogram

## 1. Общая схема

Workspace разделён на независимые крейты:

```
domain     — модель проекта, календари, задачи, ресурсы, связи, валидация
scheduler  — расчёт расписания, загрузки ресурсов, критического пути
formats    — .stochogram/.json/.yaml/.xml, миграции, атомарное чтение/сохранение
app        — документ, команды, undo/redo, dirty-состояние
cli        — разбор аргументов и headless-команды check/export
ui_gpui    — десктопный интерфейс на GPUI 0.3.0, smoke-режим и бинарник stochogram
```

Зависимости направлены только вниз: `ui_gpui → cli → app → formats/scheduler → domain`.
Планировщик и формат не знают о UI; `cli` также не зависит от GPUI.

## 2. Домен (`crates/domain`)

- Время: `chrono::NaiveDate` для даты старта проекта и `NaiveDateTime` с
  минутной точностью для расписания. Длительности и лаги — рабочие минуты.
- Календарь: неделя из семи `DaySchedule` (0 — понедельник) и исключения по
  датам (`BTreeMap<NaiveDate, DaySchedule>`). Стандарт — Пн–Пт
  08:00–12:00, 13:00–17:00.
- Задача: имя, заметки, родитель, длительность (`None` у суммарных,
  `Some(0)` у вех), тип и дата ограничения, опциональный календарь.
- Суммарные задачи определяются по наличию детей; флаг нормализуется
  структурными командами в `app`.
- Ресурсы: `Work`/`Material`, ёмкость 1..=1000 %, назначения 1..=100 % только
  work-ресурсам и листовым задачам.
- Связи: FS/SS/FF/SF; ссылки на суммарные задачи запрещены.
- `validation` возвращает структурированные `ValidationErrors`.

## 3. Планировщик (`crates/scheduler`)

- `WorkCalendar` умеет находить рабочее время, сдвигать на N рабочих минут,
  считать рабочее время между датами; используется календарь проекта, задачи
  или ресурса.
- Расчёт детерминирован: топологическая сортировка (Kahn) с tie-break по WBS,
  затем прямой проход по листовым задачам. Циклы возвращают
  `ScheduleError::Cycle`.
- Ограничения: ASAP, SNET, SNLT, MSO, MFO, FNET, FNLT. Нарушение
  `SNLT`/`FNLT` фиксируется в результате, а не молча игнорируется.
- Лаг связи отсчитывается по календарю задачи-последователя.
- Суммарные задачи свёртываются по потомкам (минимум старта, максимум финиша,
  суммарная длительность).
- Нагрузка ресурсов считается sweep-line по рабочим интервалам назначений;
  недоступные минуты по календарю ресурса исключаются. `ResourceLoad` хранит
  пиковую загрузку и перегрузку.
- Обратный проход CPM (общий резерв, критический путь) выполняется только если
  все листовые задачи используют календарь проекта; иначе `cpm_available =
  false`, резерв `None`, `critical_path` пуст. Это осознанное ограничение
  однокалендарного обратного прохода.

## 4. Форматы (`crates/formats`)

Формат определяется по расширению (регистр не важен):

| Расширение | Модуль | Содержимое |
| --- | --- | --- |
| `.stochogram` | `lib.rs` | нативный JSON-конверт, `format: "open-stochogram"` |
| `.json` | `lib.rs` | тот же версионируемый конверт в JSON |
| `.yaml`, `.yml` | `lib.rs` (yaml_serde) | тот же версионируемый конверт в YAML |
| `.xml` | `msproject.rs` | MS Project XML (MSPDI) |
| `.pod` | `msproject.rs` + `lib.rs` | импорт ProjectLibre 1.5.5+ (встроенный MSPDI) |

Конверт JSON/YAML:

```json
{ "format": "open-stochogram", "version": 1, "project": { ... } }
```

- `parse`/`parse_yaml` проверяют тег `format`, целочисленную `version` и
  валидируют проект; `parse_yaml` использует тот же разбор конверта.
- **Политика совместимости и миграции** (`migrations.rs`):
  - читатель принимает версии не выше `FORMAT_VERSION` (`1`);
  - будущая версия отклоняется с `FormatError::UnsupportedVersion` до
    десериализации проекта;
  - каждая старая версия преобразуется по шагам: v0 (сырой объект проекта без
    конверта) → v1 (конверт с `format`/`version`);
  - новые необязательные поля внутри версии используют `#[serde(default)]`,
    поэтому старые v1-файлы без коллекций `resources`/`assignments`/
    `dependencies` продолжают загружаться.
- **MS Project XML** (`msproject.rs`): namespace
  `http://schemas.microsoft.com/project`, root `<Project>`. Маппинг:
  - иерархия — по `OutlineLevel` в порядке документа; задачи с детьми
    становятся суммарными (`duration_minutes = None`);
  - `ConstraintType`: 0/1 → ASAP (ALAP не представлен в домене), 2 → MSO,
    3 → MFO, 4 → SNET, 5 → SNLT, 6 → FNET, 7 → FNLT;
  - `PredecessorLink.Type`: 0 → FF, 1 → FS, 2 → SF, 3 → SS; `LinkLag` в
    десятых минуты, поэтому лаг хранится в минутах (`LinkLag / 10`);
  - `Resource.Type`: 0 → `Material`, 1 → `Work`; `MaxUnits` и
    `Assignment.Units` — доли (1.0 = 100 %), при чтении ограничиваются
    допустимыми доменом пределами;
  - календари: `Calendars/Calendar/WeekDays/WeekDay` (DayType 1 = Sunday …
    7 = Saturday), `Exceptions`/`Exception` и `WorkingTimes`; исключения
    разворачиваются по датам с защитой от чрезмерных диапазонов;
  - UID задач/ресурсов/назначений/календарей равны локальным id; UID 0
    (project summary) пропускается; неизвестные элементы игнорируются;
  - длительности сериализуются в ISO 8601 (`PT{h}H{m}M0S`), заметки
    экранируются.
  - **совместимость с ProjectLibre**: интервалы `00:00–00:00` трактуются как
    полные сутки, `23:00–00:00` — как интервал до полуночи, интервалы
    сортируются; пустые импортированные календари получают стандартную
    рабочую неделю; отсутствующие календари ресурсов трактуются как
    проектные; служебные назначения (`ResourceUID < 0`, суммарные задачи)
    пропускаются; FS-связи на суммарные задачи раскладываются в связи между
    листовыми задачами (минимально, с учётом внутренних цепочек фазы).
- **Импорт `.pod`**: `extract_pod_xml` находит последний разделитель
  `ProjectLibreSeparator_MSXML`, извлекает следующий за ним XML-документ и
  передаёт его в `parse_xml`; файл читается только на чтение. Старые `.pod`
  без XML-части дают `FormatError::PodWithoutXml`.
- **Атомарная запись**: `save_atomic` (и частные `save_native_atomic`,
  `save_json_atomic`, `save_yaml_atomic`, `save_msproject_xml_atomic`) сначала
  сериализует и валидирует документ в памяти, затем создаёт родительские
  каталоги, пишет `<файл>.tmp` в той же директории, вызывает `sync_all` и
  переименовывает поверх цели. При ошибке `.tmp` удаляется, существующий файл
  не изменяется.
- **Ошибки форматов**: неподдерживаемое расширение даёт
  `FormatError::UnsupportedExtension`; `.mpp` и запись в `.pod` — отдельный
  `FormatError::LegacyFormatUnsupported` с подсказкой экспортировать MS
  Project XML; старый `.pod` без XML — `FormatError::PodWithoutXml`; ни
  чтение, ни запись не трогают исходный файл.

## 5. Приложение (`crates/app`)

`Document` хранит:

- `Project`;
- кэш `Schedule`;
- путь к файлу;
- `saved_snapshot` для флага dirty (новый документ считается изменённым);
- стеки undo/redo.

Все изменения идут через `Command` (`SetProjectName`, `AddTask`, `UpdateTask`,
`DeleteTask`, `AddDependency`, ресурсы, назначения и др.). Команда применяется
к копии проекта, проверяется `domain::validate` и `scheduler::schedule`; только
после успеха состояние и история обновляются. Ошибка не меняет документ и не
попадает в undo. `Document::open`/`save_as` используют диспетчер форматов и
обновляют `saved_snapshot` только после успешной записи.

## 6. CLI (`crates/cli`)

Крейт не зависит от GPUI и содержит `parse_command` и `run`:

- `stochogram [PROJECT]` → запуск GUI (обрабатывается в `ui_gpui`);
- `stochogram smoke [PROJECT]` → GUI smoke-проверка (обрабатывается в
  `ui_gpui`);
- `stochogram check <PROJECT>` → `Document::open`, расчёт и печать сводки;
- `stochogram export <INPUT> <OUTPUT>` → открыть, проверить расписание,
  сохранить в формат по расширению выхода (атомарно);
- `--help` / `--version`.

Ошибки аргументов возвращают код 2, ошибки выполнения — код 1. Бинарник
`stochogram` в `ui_gpui` сначала вызывает `cli::parse_command`, а GUI
запускает для `Command::Gui` и `Command::Smoke`; `cli::run` отклоняет
GUI-команды как headless-неприменимые.

## 7. UI (`crates/ui_gpui`)

- Один бинарник `stochogram`; запуск: `cargo run -p ui_gpui [path]`,
  smoke-проверка: `cargo run -p ui_gpui -- smoke [path]`.
- Окно 1440×900 (минимум 1040×640). При старте получает фокус; заголовок
  содержит `*`, когда документ не сохранён.
- Toolbar: поле пути, Open…, Load, Save, Save As…, New, Recent, Undo, Redo;
  вкладки Tasks & Gantt и Resources; статусная строка с ошибками/подсказками и
  сводкой расписания.
- **Диалоги файлов**: `Open…` вызывает `App::prompt_for_paths`
  (`PathPromptOptions { files: true, directories: false, multiple: false }`),
  `Save As…` — `App::prompt_for_new_path`; результаты ожидаются в
  `cx.spawn` без блокировки UI. Если у выбранного имени нет расширения,
  добавляется `.stochogram`.
- **Недавние проекты**: `recent.rs` хранит до 10 путей в
  `<config_dir>/open-stochogram/recent.json`; при загрузке отсутствующие файлы
  отбрасываются; открытие/сохранение перемещают путь в начало; панель
  `Recent` показывает кнопки быстрого открытия и очистки.
- **Несохранённые изменения**: `PendingAction::{New, Open(path), Close}` и
  модальный overlay. `request_new_project`, `request_open_path`,
  `allow_window_close` и `action_quit` (`⌘Q` на macOS, `Ctrl+Q` на других
  платформах) при dirty-документе показывают диалог «Save changes / Discard /
  Cancel». Системное закрытие окна перехватывается
  `Window::on_window_should_close`, который возвращает
  `false`, пока пользователь не решит судьбу изменений; после сохранения или
  отказа pending-действие выполняется, при закрытии выставляется `force_close`
  и вызывается `cx.quit()`. Закрытие окна без изменений завершает процесс
  через `on_window_closed` → `cx.quit()`.
- Tasks & Gantt: таблица через `uniform_list` (виртуализация длинного списка),
  диаграмма Ганта на `canvas` (полосы, вехи, суммарные задачи, выходные,
  зависимости, критический путь), синхронизация вертикальной прокрутки через
  `UniformListScrollHandle`, масштаб 8–96 px/день и сдвиг по дням.
- **Раскладка панелей**: кнопки над рабочей областью переключают Split view,
  режим одной панели и Inspector, инспектор можно скрыть/показать. Ширины
  панелей и разделителей (`SPLITTER_WIDTH = 6`, минимумы и максимумы в
  `constants.rs`) вычисляются `compute_panel_layout` в `workspace.rs` с учётом
  ширины окна; разделители перетаскиваются через GPUI drag-события с
  ограничением по доступному месту и сбросом состояния на mouse-up. Смена
  вкладки и показ инспектора из режима одной панели возвращают Split view.
- Правый инспектор: настройки проекта, выбранной задачи, связей; вкладка
  Resources — список ресурсов с пиковой нагрузкой, назначения и инспектор
  ресурса/назначения.
- Собственный однострочный `TextInput` (`components/text_input.rs`) написан по
  официальному примеру GPUI `examples/input.rs` (Apache-2.0): IME, выделение,
  буфер обмена, UTF-16 для платформы, `unicode-segmentation`.
- Код UI разбит по компонентам, у каждого свой файл:

  ```
  crates/ui_gpui/src/
    main.rs          точка входа, окно, headless-диспетчер, on_window_should_close
    smoke.rs         GUI smoke-режим (3 кадра, проверка композитора и проекта)
    app.rs           AppView: документ, выделение, поля, вкладки, undo/redo
    actions.rs       actions! и привязки горячих клавиш
    formatting.rs    парсеры дат/чисел и форматирование значений
    gantt.rs         данные, геометрия и отрисовка диаграммы Ганта
    constants.rs     размеры строк, лимиты панелей и масштаба
    recent.rs        персистентность списка недавних проектов
    components/
      mod.rs
      workspace.rs        корневая раскладка и Render для AppView
      toolbar.rs          панель файла/истории, Open/Save/Save As/New, диалоги
      tabs.rs             вкладки и управление масштабом/сдвигом Ганта
      task_table.rs       виртуализированная таблица задач
      gantt_view.rs       контейнер и прокрутка диаграммы Ганта
      inspector.rs        общая рамка правого инспектора
      task_inspector.rs   секции проекта, задачи, связей и их формы
      resource_inspector.rs секции ресурса, назначения и их формы
      resource_list.rs    виртуализированный список ресурсов
      assignments_table.rs таблица назначений и форма добавления
      status_bar.rs       строка состояния и ошибок
      recent_bar.rs       панель недавних проектов
      unsaved_dialog.rs   модальный диалог несохранённых изменений
      widgets.rs          общие кнопки, заголовки и `field_box`
      text_input.rs       однострочное поле ввода
    tests.rs           unit-тесты логики UI
  ```

  Обработчики форм и кнопок лежат рядом со своими компонентами;
  `app.rs` хранит общее состояние и выделение, `actions.rs` только связывает
  клавиши с действиями.
- Горячие клавиши: `⌘` на macOS и `Ctrl` на других платформах для Save,
  Save As, Undo/Redo, New, Open, Quit, масштаба и удаления; Up/Down, Delete,
  Esc (снять фокус с поля).

### Особенности GPUI 0.3.0 на macOS

- Версии `gpui` и `gpui_platform` зафиксированы на `=0.3.0`.
- `runtime_shaders` включает компиляцию Metal-шейдеров во время выполнения,
  чтобы не требовать Xcode Metal Toolchain.
- `font-kit` обязателен: без него macOS-бэкенд GPUI предупреждает
  «no text will be rendered» и действительно не загружает системные шрифты.
  С ним используется стандартный `.SystemUIFont`, отдельное семейство шрифтов
  задавать не нужно.

### Особенности GPUI 0.3.0 на Linux

- В `crates/ui_gpui/Cargo.toml` для `gpui_platform` включены фичи `x11` и
  `wayland` (на других ОС они не компилируются). GPUI выбирает Wayland при
  заданном `WAYLAND_DISPLAY`, иначе X11 при заданном `DISPLAY`, иначе
  автоматически переходит в headless-режим.
- Smoke-режим (`smoke.rs`) на Linux считает headless-режим ошибкой и при
  заданной переменной `STOCHOGRAM_SMOKE_COMPOSITOR` (`X11`/`Wayland`,
  регистр не важен) сверяет её с `App::compositor_name()`.
- Smoke открывает настоящее окно `AppView` с `fixtures/smoke.stochogram`,
  активирует его через `Window::activate_window()` (на macOS GPUI приостанавливает
  display link для перекрытого окна), планирует три кадра через
  `Window::on_next_frame`, печатает сводку и закрывает окно. Сторожевой поток
  завершает процесс с кодом 1 через 60 секунд, если финальный кадр не
  наступил; ошибки печатаются с немедленным `exit(1)`, потому что macOS
  завершает процесс изнутри `NSApplication.terminate` без возврата из `run`.

## 8. Тестирование

- `domain`: 9 unit-тестов.
- `scheduler`: 8 unit-тестов календаря + 23 интеграционных сценария
  (`crates/scheduler/tests/scheduling.rs`).
- `formats`: 17 тестов (round-trip `.stochogram`/JSON/YAML/XML, импорт `.pod` и особенности ProjectLibre, миграция v0,
  совместимость v1, версии/форматы, ошибки, legacy-расширения, атомарность и
  сохранность файла при ошибке).
- `app`: 14 тестов (команды, undo/redo, dirty, открытие/сохранение,
  диспетчер форматов, legacy `.mpp`).
- `cli`: 2 теста (разбор аргументов, headless `check`/`export`).
- `ui_gpui`: 9 unit-тестов (парсеры, геометрия Ганта, данные диаграммы,
  цикл ограничений, недавние проекты, раскладка панелей и ограничения ширины,
  переключение инспектора, drag разделителей, синхронизация прокрутки Ганта с
  последней строкой таблицы задач).

Всего 82 теста; `cargo fmt --all --check`,
`cargo test --locked --workspace`,
`cargo clippy --locked --workspace --all-targets -- -D warnings` и
`RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps` проходят
без предупреждений.

## 9. CI и smoke-тесты

Workflow `.github/workflows/ci.yml` (триггеры: push в `develop`/`main`,
`pull_request`, `workflow_dispatch`) содержит задания:

- `fmt`: `cargo fmt --all --check`;
- `clippy`: Linux-зависимости, Clippy по всему workspace с `-D warnings` и
  сборка rustdoc с `-D warnings`;
- `test`: матрица Ubuntu 24.04, macOS (macos-latest), Windows 2022 —
  `cargo test --locked --workspace`;
- `smoke`: матрица Windows, macOS, Linux X11 и Linux Wayland —
  `cargo build --locked -p ui_gpui`, запуск
  `stochogram smoke fixtures/smoke.stochogram` и загрузка видео-артефакта
  `smoke-<backend>`.

Для Linux используется композитное действие `.github/actions/linux-deps`
(системные библиотеки GPUI, Mesa/Vulkan, pkg-config) и
`.github/scripts/smoke-linux.sh`: X11 запускается в Xvfb 1600×1000, Wayland —
в Sway с headless-бэкендом и программным рендерером pixman; скрипт задаёт
`STOCHOGRAM_SMOKE_COMPOSITOR`, ждёт сокет композитора, ограничивает запуск
таймаутом и печатает лог композитора при ошибке. Smoke-скрипты записывают
видео окна (`ffmpeg` x11grab, кадры `grim` на Wayland, `avfoundation`/
`screencapture` на macOS, `gdigrab` на Windows). Smoke удерживает окно около
1,2 секунды после третьего кадра, чтобы запись захватила отрисованный UI.
Версия Rust зафиксирована в `rust-toolchain.toml` (`1.100.1`), в CI
используется `dtolnay/rust-toolchain` с той же версией и `Swatinem/rust-cache`.

Workflow `.github/workflows/release.yml` (теги `v*` и `workflow_dispatch`)
собирает release-бинарники для Windows x86_64/ARM64, macOS arm64/x86_64 и
Linux x86_64/ARM64, упаковывает их в `.zip`/`.tar.gz` вместе с README,
LICENSE и CHANGELOG, генерирует `SHA256SUMS` и создаёт или обновляет черновик
GitHub Release.

Локально smoke-команда запускается как
`cargo run --locked -p ui_gpui -- smoke fixtures/smoke.stochogram`; на Linux
требуется `DISPLAY` (X11) или `WAYLAND_DISPLAY` (Wayland). Подробности для
контрибьюторов — в `CONTRIBUTING.md`.
