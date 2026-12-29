# Open Stochogram

[![CI](https://github.com/uwa9k073/open-stochogram/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/uwa9k073/open-stochogram/actions/workflows/ci.yml)

Кроссплатформенное десктопное приложение для планирования проектов на Rust и
GPUI — открытая альтернатива ProjectLibre, развиваемая поэтапно. Текущее
состояние — `v0.2.0` ([CHANGELOG](CHANGELOG.md), [ROADMAP](ROADMAP.md)): задачи
и вехи, иерархия, связи с лагами, календари, ресурсы и назначения, расчёт
расписания и критического пути, диаграмма Ганта, сохранение в собственный
формат `.stochogram`, JSON/YAML, импорт и экспорт MS Project XML, импорт `.pod` ProjectLibre, диалоги
файлов, недавние проекты, защита несохранённых изменений и headless CLI.

## Быстрый старт

Требуется Rust 1.100.1 (edition 2024; версия зафиксирована в
`rust-toolchain.toml` и устанавливается rustup автоматически).

```sh
cargo run --locked -p ui_gpui
# или сразу открыть файл:
cargo run --locked -p ui_gpui -- path/to/project.stochogram
# поддерживаются также .json, .yaml, .yml, .xml (MS Project XML) и .pod ProjectLibre:
cargo run --locked -p ui_gpui -- path/to/project.xml
cargo run --locked -p ui_gpui -- path/to/project.pod
```

На macOS без Xcode Metal Toolchain сборка работает благодаря фиче
`runtime_shaders`; фича `font-kit` обязательна для загрузки системных шрифтов
и рендеринга текста. GPUI зафиксирован на версии `=0.3.0`.

На Linux включены оба бэкенда GPUI — X11 и Wayland (выбор по `WAYLAND_DISPLAY`
и `DISPLAY`). Для сборки и запуска нужны системные библиотеки:

```sh
sudo apt-get install -y --no-install-recommends \
  build-essential pkg-config libfontconfig-dev libwayland-dev \
  libx11-xcb-dev libxcb-randr0-dev libxcb-xfixes0-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libvulkan1 libgl1-mesa-dri \
  mesa-vulkan-drivers
```

Подробнее о зависимостях и smoke-тестах — в [CONTRIBUTING.md](CONTRIBUTING.md).

## Возможности

- **Задачи**: создание, редактирование, удаление, вложенность (WBS), суммарные
  задачи с автоматической свёрткой дат, вехи (длительность 0).
- **Связи**: FS, SS, FF, SF с рабочими лагами (в том числе отрицательными);
  связи на суммарные задачи и циклы отклоняются с понятной ошибкой.
- **Календари**: календарь проекта (Пн–Пт, 08:00–12:00, 13:00–17:00) и
  переопределения для задач и ресурсов; учитываются выходные и исключения.
- **Ограничения дат**: ASAP, SNET, SNLT, MSO, MFO, FNET, FNLT.
- **Ресурсы**: work/material, ёмкость в процентах, назначения на листовые
  задачи, профиль загрузки, подсветка перегрузки.
- **Расписание**: детерминированный прямой проход, критический путь и общий
  резерв при едином календаре проекта.
- **Форматы файлов**:
  - `.stochogram` — нативный версионируемый JSON-конверт
    (`format: "open-stochogram"`, `version: 1`);
  - `.json` — тот же конверт в JSON;
  - `.yaml` / `.yml` — тот же конверт в YAML;
  - `.xml` — импорт и экспорт MS Project XML (MSPDI, namespace
    `http://schemas.microsoft.com/project`): задачи, вехи, WBS, заметки,
    связи с лагами, ограничения дат, календари и исключения, ресурсы,
    назначения.
  - `.pod` — импорт ProjectLibre 1.5.5+ (извлекается встроенная MSPDI-часть
    после разделителя `ProjectLibreSeparator_MSXML`); исходный файл не
    изменяется. Старые `.pod` без XML-части и `.mpp` дают понятную ошибку с
    подсказкой экспортировать MS Project XML.
  - Все сохранения атомарные (временный файл + `rename`) и не перезаписывают
    существующий файл при ошибке валидации или сериализации.
- **UI**: таблица задач с виртуализацией, диаграмма Ганта с масштабом и
  прокруткой, перетаскиваемые разделители и режимы панелей (Split view /
  отдельная панель / инспектор), инспекторы проекта/задачи/связей, вкладка
  ресурсов, undo/redo, строка состояния с ошибками.
- **Файловые операции**: системные диалоги `Open…`/`Save As…`, список
  недавних проектов (`Recent`, до 10 файлов, хранится в конфигурационном
  каталоге пользователя), предупреждение о несохранённых изменениях при
  создании/открытии проекта, закрытии окна и `⌘Q` на macOS / `Ctrl+Q` на других
  платформах.
- **Совместимость формата**: миграция v0 → v1, отказ от будущих версий с
  понятной ошибкой, `serde(default)` для новых необязательных полей v1.

## Командная строка (headless)

Тот же бинарник `stochogram` умеет работать без запуска GUI:

```sh
cargo run --locked -p ui_gpui -- --help
cargo run --locked -p ui_gpui -- check project.xml
cargo run --locked -p ui_gpui -- export project.xml project.yaml
cargo run --locked -p ui_gpui -- export project.stochogram project.json
```

- `check <PROJECT>` — прочитать, провалидировать и рассчитать расписание,
  вывести сводку; при ошибке вернуть ненулевой код.
- `export <INPUT> <OUTPUT>` — проверить расписание и конвертировать между
  `.stochogram`, `.json`, `.yaml`/`.yml` и `.xml`; на вход также принимаются
  `.pod` ProjectLibre (атомарная запись).
- `stochogram [PROJECT]` — запустить GUI, опционально открыв файл.
- `smoke [PROJECT]` — открыть главное окно, отрисовать три кадра, проверить
  загрузку проекта и закрыться; используется в CI (см. ниже).

## GUI smoke-тест

```sh
cargo run --locked -p ui_gpui -- smoke fixtures/smoke.stochogram
```

Команда `smoke` открывает настоящее окно приложения, загружает переданный
проект (или новый документ), рисует три кадра, ненадолго удерживает окно на
экране и завершается с кодом 0 только после успешной отрисовки. Ошибка
открытия файла или окна, а также зависание дольше 60 секунд дают ненулевой
код.

На Linux smoke-тесту нужен оконный сервер (X11 или Wayland); headless-режим
GPUI отклоняется. Переменная `STOCHOGRAM_SMOKE_COMPOSITOR=X11` или
`STOCHOGRAM_SMOKE_COMPOSITOR=Wayland` дополнительно проверяет выбранный
бэкенд. Локально на Linux можно использовать готовый скрипт CI:

```sh
bash .github/scripts/smoke-linux.sh x11
bash .github/scripts/smoke-linux.sh wayland
```

## CI

Workflow [`.github/workflows/ci.yml`](.github/workflows/ci.yml) запускается
при push в `develop`/`main`, на pull request и вручную:

- **Formatting** — `cargo fmt --all --check`;
- **Clippy and docs** — `cargo clippy --locked --workspace --all-targets -- -D warnings`
  и `cargo doc --locked --workspace --no-deps` с `RUSTDOCFLAGS=-D warnings`;
- **Tests** — `cargo test --locked --workspace` на Ubuntu 24.04, macOS (macos-latest) и
  Windows 2022;
- **GUI smoke** — `cargo build --locked -p ui_gpui` и
  `stochogram smoke fixtures/smoke.stochogram` на Windows, macOS, Linux X11
  (Xvfb) и Linux Wayland (Sway headless с программным рендерингом pixman).
  Каждый smoke-запуск записывает видео окна скриптами
  `.github/scripts/smoke-linux.sh`, `smoke-macos.sh` и `smoke-windows.ps1`
  и загружает его как артефакт `smoke-<backend>` на 7 дней.

Linux-смоук сам поднимает изолированный композитор, проверяет соответствие
`STOCHOGRAM_SMOKE_COMPOSITOR` и печатает его лог при ошибке
(`.github/scripts/smoke-linux.sh`). Локальные проверки, установка зависимостей
и правила участия описаны в [CONTRIBUTING.md](CONTRIBUTING.md).

## Релизы

Workflow [`.github/workflows/release.yml`](.github/workflows/release.yml)
запускается на теги `v*` и вручную (`workflow_dispatch`). Он собирает
release-бинарники под шесть целей:

- Windows x86_64 и ARM64 — `.zip`;
- macOS Apple Silicon и Intel — `.tar.gz`;
- Linux x86_64 и ARM64 — `.tar.gz`.

В каждом архиве лежат `stochogram` (`stochogram.exe`), `README.md`, `LICENSE`
и `CHANGELOG.md`. После сборки workflow создаёт или обновляет черновик
GitHub Release с архивами и файлом контрольных сумм `SHA256SUMS`. При ручном
запуске тег берётся из версии в `Cargo.toml` (`v<version>`).

## Горячие клавиши

| Клавиши | Действие |
| --- | --- |
| `⌘S` / `⌘+Shift+S` на macOS; `Ctrl+S` / `Ctrl+Shift+S` на других платформах | сохранить / сохранить как |
| `⌘O` / `⌘N` / `⌘Q` на macOS; `Ctrl+O` / `Ctrl+N` / `Ctrl+Q` на других платформах | открыть / новый / выход |
| `⌘Z` / `⌘+Shift+Z` на macOS; `Ctrl+Z` / `Ctrl+Shift+Z` на других платформах | undo / redo |
| `↑` / `↓` | выбор строки задачи |
| `Delete` / `⌘+Backspace` на macOS; `Delete` / `Ctrl+Backspace` на других платформах | удалить выбранную задачу |
| `⌘=` / `⌘-` на macOS; `Ctrl+=` / `Ctrl+-` на других платформах | масштаб диаграммы Ганта |
| `Esc` | снять фокус с поля ввода |

Путь к файлу можно ввести в поле в toolbar и нажать `Load`/`Save` либо
воспользоваться кнопками `Open…`/`Save As…` с системными диалогами. При
сохранении без расширения через диалог добавляется `.stochogram`; формат
существующего расширения (`.json`, `.yaml`, `.yml`, `.xml`) сохраняется.

## Структура репозитория

```
crates/domain     модель проекта, календари, валидация
crates/scheduler  расчёт расписания, ресурсов, CPM
crates/formats    .stochogram/.json/.yaml, MS Project XML/.pod, миграции, атомарная запись
crates/app        документ, команды, undo/redo
crates/cli        разбор аргументов и headless-команды
crates/ui_gpui    интерфейс на GPUI, бинарник stochogram
fixtures/         smoke-проект для GUI-проверок
.github/          CI/release workflows, Linux-зависимости и скрипты smoke
docs/audit.md     аудит ProjectLibre, форматов и границы MVP
docs/architecture.md  архитектурные решения
CHANGELOG.md      история изменений
ROADMAP.md        план развития
CONTRIBUTING.md   локальная разработка, проверки, правила PR
SECURITY.md       политика сообщения об уязвимостях
CODE_OF_CONDUCT.md  кодекс поведения
```

Зависимости направлены вниз: `ui_gpui → cli → app → formats/scheduler → domain`.
Ядро планирования и формат не зависят от UI.

## Проверки

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
```

В workspace 82 теста: домен (9), планировщик (8 unit + 23 интеграционных),
форматы (17), документ (14), CLI (2), UI-логика (9). Дополнительно CI
проверяет GUI smoke на Windows, macOS, Linux X11 и Linux Wayland.

## Лицензия и сторонние компоненты

- Open Stochogram распространяется по лицензии [Apache License 2.0](LICENSE).
  Copyright [2026] uwa9k073.
- Код и ассеты ProjectLibre не копировались; см. `docs/audit.md`.
- GPUI (`gpui`, `gpui_platform`, `gpui_platform_macos` и др.) распространяется
  по Apache-2.0.
- Однострочное поле ввода `crates/ui_gpui/src/components/text_input.rs`
  адаптировано по официальному примеру GPUI `examples/input.rs` (Apache-2.0,
  Zed Industries).
- `roxmltree` (MIT/Apache-2.0) используется для чтения MS Project XML,
  `quick-xml` (MIT) — для экранирования при записи XML, `yaml_serde`
  (MIT/Apache-2.0) — для YAML, `serde_json` (MIT/Apache-2.0) — для JSON,
  `dirs` (MIT/Apache-2.0) — для конфигурационного каталога.
- Остальные зависимости перечислены в `Cargo.lock`; перед публикацией
  рекомендуется проверить их лицензии автоматизированным аудитом (например,
  `cargo deny` или `cargo license`).
