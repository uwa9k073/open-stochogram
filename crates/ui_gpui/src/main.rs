mod actions;
mod app;
mod components;
mod constants;
mod formatting;
mod gantt;
mod recent;
mod smoke;
#[cfg(test)]
mod tests;

use app::AppView;
use gpui::{App, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;

use crate::components::text_input::bind_text_input_keys;

fn run_app(initial_path: Option<String>) {
    application().run(move |cx: &mut App| {
        bind_text_input_keys(cx);
        actions::bind_key_bindings(cx);

        // The app has a single main window: closing it should end the process
        // instead of leaving a headless app running in the Dock.
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1040.), px(640.))),
            focus: true,
            ..Default::default()
        };
        cx.open_window(window_options, move |window, cx| {
            window.set_window_title("Open Stochogram");
            let view = cx.new(AppView::new);
            if let Some(path) = initial_path {
                view.update(cx, |view, cx| view.open_initial_path(&path, cx));
            }
            let close_view = view.clone();
            window.on_window_should_close(cx, move |_window, cx| {
                close_view.update(cx, |view, cx| view.allow_window_close(cx))
            });
            let focus_handle = view.read(cx).focus_handle.clone();
            window.focus(&focus_handle, cx);
            view
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

fn main() {
    let command = match cli::parse_command(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(2);
        }
    };
    match command {
        cli::Command::Gui { path } => run_app(path),
        cli::Command::Smoke { path } => {
            if let Err(error) = smoke::run(path) {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        }
        command => match cli::run(&command) {
            Ok(output) => println!("{output}"),
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        },
    }
}
