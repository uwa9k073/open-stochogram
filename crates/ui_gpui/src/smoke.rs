//! GUI smoke mode used by CI and local platform checks.
//!
//! The smoke command opens the real main window, renders a few frames, and
//! closes it again. On Linux it requires a windowed display server and can
//! verify which backend GPUI selected through `STOCHOGRAM_SMOKE_COMPOSITOR`.

use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use app::Document;
use gpui::{App, Bounds, QuitMode, Window, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;

use crate::app::AppView;
use crate::components::text_input::bind_text_input_keys;

const SMOKE_FRAMES: usize = 3;
const SMOKE_HOLD: Duration = Duration::from_millis(1200);
const SMOKE_TIMEOUT: Duration = Duration::from_secs(60);
const SMOKE_COMPOSITOR_ENV: &str = "STOCHOGRAM_SMOKE_COMPOSITOR";

/// Runs the GUI smoke test and exits non-zero if the window cannot be painted.
pub(crate) fn run(initial_path: Option<PathBuf>) -> Result<(), String> {
    let project_summary = match &initial_path {
        Some(path) => {
            let document = Document::open(path)
                .map_err(|error| format!("failed to open {}: {error}", path.display()))?;
            let project = document.project();
            format!(
                "{:?} ({} tasks, {} resources, {} links)",
                project.name,
                project.tasks.len(),
                project.resources.len(),
                project.dependencies.len()
            )
        }
        None => "new project".to_owned(),
    };
    let expected_compositor = std::env::var(SMOKE_COMPOSITOR_ENV)
        .ok()
        .filter(|value| !value.is_empty());
    let completed = Arc::new(AtomicBool::new(false));
    let watchdog_completed = completed.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SMOKE_TIMEOUT);
        if !watchdog_completed.load(Ordering::SeqCst) {
            fail(&format!(
                "GUI smoke did not reach its final frame within {} seconds",
                SMOKE_TIMEOUT.as_secs()
            ));
        }
    });
    let runner_completed = completed.clone();

    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let compositor = cx.compositor_name();
            if let Err(error) = check_compositor(compositor, expected_compositor.as_deref()) {
                fail(&error);
            }

            bind_text_input_keys(cx);
            crate::actions::bind_key_bindings(cx);

            let platform = if compositor.is_empty() {
                std::env::consts::OS
            } else {
                compositor
            };
            let message = format!(
                "GUI smoke passed: compositor={platform}, frames={SMOKE_FRAMES}, project={project_summary}"
            );
            let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
            let window_options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1040.), px(640.))),
                focus: true,
                app_id: Some("stochogram".to_owned()),
                ..Default::default()
            };
            let frame_completed = runner_completed.clone();
            let path_for_window = initial_path.clone();
            let opening = cx.open_window(window_options, move |window, cx| {
                window.set_window_title("Open Stochogram (smoke)");
                // On macOS GPUI pauses the display link while the window is
                // occluded, so bring the smoke window to the front explicitly.
                window.activate_window();
                let view = cx.new(AppView::new);
                if let Some(path) = path_for_window {
                    let path = path.to_string_lossy().into_owned();
                    view.update(cx, |view, cx| view.open_initial_path(&path, cx));
                    let view = view.read(cx);
                    if view.status_error {
                        fail(&format!(
                            "failed to display {path}: {}",
                            view.status_message
                        ));
                    }
                }
                schedule_frames(window, SMOKE_FRAMES, frame_completed, message, cx);
                let focus_handle = view.read(cx).focus_handle.clone();
                window.focus(&focus_handle, cx);
                view
            });
            cx.spawn(async move |_cx| {
                if let Err(error) = opening.await {
                    fail(&format!("failed to open window: {error}"));
                }
            })
            .detach();
            cx.activate(true);
        });

    if completed.load(Ordering::SeqCst) {
        Ok(())
    } else {
        Err("GUI exited before the smoke test reached its final frame".to_owned())
    }
}

fn schedule_frames(
    window: &mut Window,
    remaining: usize,
    completed: Arc<AtomicBool>,
    message: String,
    cx: &mut App,
) {
    if remaining == 0 {
        completed.store(true, Ordering::SeqCst);
        println!("{message}");
        let _ = io::stdout().flush();
        // Keep the rendered window on screen briefly so CI recordings capture it.
        let handle = window.window_handle();
        let timer = cx.background_executor().clone();
        cx.spawn(async move |cx| {
            timer.timer(SMOKE_HOLD).await;
            let _ = cx.update_window(handle, |_, window, _| window.remove_window());
        })
        .detach();
        return;
    }
    window.on_next_frame(move |window, cx| {
        schedule_frames(window, remaining - 1, completed, message, cx);
    });
}

/// Prints the error and exits immediately. macOS terminates the process from
/// inside `NSApplication.terminate`, which would otherwise discard the status.
fn fail(error: &str) -> ! {
    let _ = writeln!(io::stderr(), "error: {error}");
    let _ = io::stderr().flush();
    std::process::exit(1);
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn check_compositor(actual: &str, expected: Option<&str>) -> Result<(), String> {
    if actual == "headless" {
        return Err(
            "GUI smoke requires a windowed display server on Linux (set DISPLAY for X11 or \
             WAYLAND_DISPLAY for Wayland)"
                .to_owned(),
        );
    }
    if let Some(expected) = expected
        && !actual.eq_ignore_ascii_case(expected)
    {
        return Err(format!("expected compositor {expected}, got {actual}"));
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn check_compositor(_actual: &str, expected: Option<&str>) -> Result<(), String> {
    if let Some(expected) = expected {
        return Err(format!(
            "{SMOKE_COMPOSITOR_ENV} is only supported on Linux (got {expected})"
        ));
    }
    Ok(())
}
