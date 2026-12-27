# Участие в разработке Open Stochogram

Спасибо за интерес к проекту. Open Stochogram — кроссплатформенный планировщик
на Rust и GPUI; ядро планирования и форматов не зависит от UI. Изменения
должны сохранять это разделение, детерминированность расчётов и атомарность
записи файлов.

## Требования

- Rust **1.100.1** (edition 2024). Версия зафиксирована в
  `rust-toolchain.toml` и устанавливается автоматически при использовании
  [rustup](https://rustup.rs/).
- На Linux — системные библиотеки для сборки и запуска GPUI (X11 и Wayland),
  шрифтов и программного Vulkan/GL:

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

- Для локального Linux smoke-теста дополнительно нужны `xvfb`, `xauth`,
  `x11-xkb-utils` и `ffmpeg` (X11) и/или `sway`, `grim`, `ffmpeg` (Wayland).
- На macOS сборка работает без Xcode Metal Toolchain благодаря фичам
  `runtime_shaders` и `font-kit`; см. `crates/ui_gpui/Cargo.toml`.

## Сборка и запуск

```sh
git clone https://github.com/uwa9k073/open-stochogram.git
cd open-stochogram
cargo run --locked -p ui_gpui
# открыть проект:
cargo run --locked -p ui_gpui -- fixtures/smoke.stochogram
# headless-команды:
cargo run --locked -p ui_gpui -- check fixtures/smoke.stochogram
cargo run --locked -p ui_gpui -- export fixtures/smoke.stochogram /tmp/smoke.xml
```

## Проверки перед pull request

Все команды должны проходить без предупреждений:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
```

Те же проверки выполняет CI (`.github/workflows/ci.yml`). Если менялись
зависимости, обновите `Cargo.lock` (`cargo check --workspace` или
`cargo update`) и убедитесь, что сборка проходит с `--locked`.

## GUI smoke-тест

Smoke-режим открывает настоящее главное окно `stochogram`, загружает
`fixtures/smoke.stochogram` (если путь передан), рисует три кадра, ненадолго
удерживает окно на экране и корректно закрывает его:

```sh
cargo run --locked -p ui_gpui -- smoke fixtures/smoke.stochogram
```

На Linux для smoke-теста нужен настоящий оконный сервер; автоматический
headless-режим GPUI считается ошибкой. Переменная
`STOCHOGRAM_SMOKE_COMPOSITOR` принимает `X11` или `Wayland` (регистр не важен)
и дополнительно проверяет выбранный бэкенд. Скрипт CI сам запускает
изолированные Xvfb (X11) или Sway (Wayland) и проверяет бэкенд:

```sh
bash .github/scripts/smoke-linux.sh x11
bash .github/scripts/smoke-linux.sh wayland
```

В уже запущенной сессии Wayland можно выполнить напрямую:

```sh
STOCHOGRAM_SMOKE_COMPOSITOR=Wayland \
  cargo run --locked -p ui_gpui -- smoke fixtures/smoke.stochogram
```

На macOS и Windows smoke-тест запускается без дополнительных переменных.
Если окно не успевает отрисовать три кадра за 60 секунд, smoke завершается с
ошибкой.

Скрипты CI также записывают видео smoke-окна в `artifacts/`:
`.github/scripts/smoke-linux.sh` (X11 через `ffmpeg`, Wayland через кадры
`grim`), `.github/scripts/smoke-macos.sh` (`avfoundation` с запасным вариантом
через `screencapture`) и `.github/scripts/smoke-windows.ps1` (`gdigrab`).
Видео загружаются в артефакты workflow; при отсутствии `ffmpeg`/`grim`
Linux-скрипт предупреждает и всё равно проверяет smoke.

## Непрерывная интеграция

Workflow `.github/workflows/ci.yml` запускается при push в `develop` и `main`,
на каждый pull request и вручную (`workflow_dispatch`):

- **Formatting** — `cargo fmt --all --check`;
- **Clippy and docs** — Clippy со всех целей и сборка rustdoc с
  `-D warnings` на Ubuntu;
- **Tests** — `cargo test --locked --workspace` на Ubuntu 24.04, macOS (macos-latest) и
  Windows 2022;
- **GUI smoke** — сборка `ui_gpui`, запуск `stochogram smoke` и запись видео
  на Windows, macOS, Linux X11 (Xvfb) и Linux Wayland (Sway headless + pixman)
  с загрузкой артефактов `smoke-*`.

Локально шаги Linux-смоука воспроизводятся командами из раздела выше и
скриптом `.github/scripts/smoke-linux.sh`.

Workflow `.github/workflows/release.yml` запускается на теги `v*` и вручную,
собирает архивы `stochogram-<version>-<target>` для Windows, macOS и Linux
(x86_64 и ARM64) и создаёт черновик GitHub Release с `SHA256SUMS`.

## Правила изменений

- Ядро (`domain`, `scheduler`, `formats`) и `cli` не должны зависеть от GPUI
  или UI. Зависимости направлены вниз:
  `ui_gpui → cli → app → formats/scheduler → domain`.
- Версии `gpui` и `gpui_platform` зафиксированы на `=0.3.0`; изменения,
  требующие другой версии, обсуждайте отдельно.
- Не копируйте код и ассеты Java-версии ProjectLibre и не изменяйте её;
  см. `docs/audit.md`.
- Ошибочная команда не должна менять документ или существующий файл:
  сохраняйте валидацию до записи и атомарную запись через временный файл.
- Новое поведение покрывайте тестами; обновляйте `README.md`, `CHANGELOG.md`
  и `docs/architecture.md`, если меняются CLI, формат, UI или архитектура.
- Соблюдайте `cargo fmt` (4 пробела, `rustfmt` по умолчанию) и `.editorconfig`.
  Публичные элементы по возможности снабжайте документацией `///`.
- Пишите понятные сообщения об ошибках для пользователя (русский или
  английский в существующем стиле модуля); ошибки форматов и CLI должны
  подсказывать следующее действие.

## Коммиты и pull request

- Делайте небольшие осмысленные коммиты; приветствуется стиль
  Conventional Commits (`feat:`, `fix:`, `docs:`, `ci:`, `test:`,
  `refactor:`, `chore:`).
- В описании PR укажите суть изменения, затронутые крейты и как проверяли
  (`cargo test`, smoke на нужных платформах).
- Для изменений UI приложите шаги воспроизведения и, если возможно,
  платформу/композитор (X11, Wayland, macOS, Windows).
- Участвуя в проекте, вы соглашаетесь с [Кодексом поведения](CODE_OF_CONDUCT.md).
- Об уязвимостях сообщайте приватно по правилам [SECURITY.md](SECURITY.md),
  а не через публичный issue.
