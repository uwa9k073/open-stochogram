use std::path::{Path, PathBuf};

use app::Document;
use chrono::Local;
use formats::NATIVE_EXTENSION;
use gpui::{ClickEvent, Context, FontWeight, PathPromptOptions, div, prelude::*, px, rgb};

use crate::app::{AppView, PendingAction};
use crate::components::widgets::{btn, primary_btn, tool_btn};
use crate::formatting::input_text;
use crate::recent;

impl AppView {
    pub(crate) fn render_toolbar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let dirty = self.document.is_dirty();
        let shortcut_hint = if cx.platform_info().is_mac() {
            "⌘S save · ⌘O open"
        } else {
            "Ctrl+S save · Ctrl+O open"
        };
        let title = match self.document.path() {
            Some(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "Untitled".to_owned()),
            None => "Untitled".to_owned(),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .h(px(46.))
            .px_3()
            .bg(rgb(0xFFFFFF))
            .border_b_1()
            .border_color(rgb(0xE2E8F0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .mr_1()
                    .w(px(128.))
                    .flex_shrink_0()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(14.))
                            .child("Open Stochogram"),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(0x64748B))
                            .truncate()
                            .child(format!(
                                "{}{}",
                                title,
                                if dirty { " · unsaved" } else { " · saved" }
                            )),
                    ),
            )
            .child(
                div()
                    .w(px(220.))
                    .flex_shrink_0()
                    .child(self.path_input.clone()),
            )
            .child(primary_btn("open-btn", "Open…").on_click(
                cx.listener(|this, _: &ClickEvent, _window, cx| this.open_project_dialog(cx)),
            ))
            .child(
                btn("open-path-btn", "Load").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.open_project(cx)),
                ),
            )
            .child(
                primary_btn("save-btn", "Save").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.save_project(cx)),
                ),
            )
            .child(btn("save-as-btn", "Save As…").on_click(
                cx.listener(|this, _: &ClickEvent, _window, cx| this.save_project_dialog(cx)),
            ))
            .child(btn("new-btn", "New").on_click(
                cx.listener(|this, _: &ClickEvent, _window, cx| this.request_new_project(cx)),
            ))
            .child(
                tool_btn("recent-btn", "Recent", !self.recent_projects.is_empty()).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.show_recent = !this.show_recent;
                        if this.recent_projects.is_empty() {
                            this.set_ok("No recent projects yet.", cx);
                        } else {
                            cx.notify();
                        }
                    }),
                ),
            )
            .child(div().w(px(1.)).h(px(22.)).bg(rgb(0xE2E8F0)).mx_1())
            .child(
                tool_btn("undo-btn", "Undo", self.document.can_undo()).on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        if this.document.can_undo() {
                            this.undo(cx)
                        }
                    },
                )),
            )
            .child(
                tool_btn("redo-btn", "Redo", self.document.can_redo()).on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        if this.document.can_redo() {
                            this.redo(cx)
                        }
                    },
                )),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(10.))
                    .text_color(rgb(0x64748B))
                    .child(shortcut_hint),
            )
    }

    pub(crate) fn create_new_project(&mut self, cx: &mut Context<Self>) {
        match Document::new("New Project", Local::now().date_naive()) {
            Ok(document) => {
                self.load_document(document, cx);
                self.path_input
                    .update(cx, |input, cx| input.set_content("", cx));
                self.show_recent = false;
                self.set_ok("Created a new project.", cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn request_new_project(&mut self, cx: &mut Context<Self>) {
        if self.document.is_dirty() {
            self.pending_action = Some(PendingAction::New);
            cx.notify();
        } else {
            self.create_new_project(cx);
        }
    }

    pub(crate) fn open_project_dialog(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open project".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            this.update(cx, |view, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        view.request_open_path(path, cx);
                    }
                }
                Ok(Ok(None)) => view.set_ok("Open cancelled.", cx),
                Ok(Err(error)) => {
                    view.set_error(format!("Open dialog failed: {error}"), cx);
                }
                Err(_) => view.set_error("Open dialog closed unexpectedly.", cx),
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn open_project(&mut self, cx: &mut Context<Self>) {
        let path = input_text(&self.path_input, cx);
        if path.is_empty() {
            self.open_project_dialog(cx);
            return;
        }
        self.request_open_path(PathBuf::from(path), cx);
    }

    pub(crate) fn request_open_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.document.is_dirty() {
            self.pending_action = Some(PendingAction::Open(path));
            cx.notify();
        } else {
            self.do_open_path(path, cx);
        }
    }

    pub(crate) fn do_open_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match Document::open(&path) {
            Ok(document) => {
                self.load_document(document, cx);
                let display = path.display().to_string();
                self.path_input
                    .update(cx, |input, cx| input.set_content(display.clone(), cx));
                recent::remember(&mut self.recent_projects, &path);
                self.show_recent = false;
                self.set_ok(format!("Opened {display}"), cx);
            }
            Err(error) => self.set_error(format!("Open failed: {error}"), cx),
        }
    }

    pub(crate) fn save_project(&mut self, cx: &mut Context<Self>) {
        let mut path = input_text(&self.path_input, cx);
        if path.is_empty()
            && let Some(current) = self.document.path()
        {
            path = current.display().to_string();
            self.path_input
                .update(cx, |input, cx| input.set_content(path.clone(), cx));
        }
        if path.is_empty() {
            self.save_project_dialog(cx);
            return;
        }
        self.save_path(PathBuf::from(path), cx);
    }

    pub(crate) fn save_project_dialog(&mut self, cx: &mut Context<Self>) {
        let directory = self
            .document
            .path()
            .and_then(|path| path.parent())
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = self
            .document
            .path()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| {
                format!(
                    "{}.{NATIVE_EXTENSION}",
                    sanitize_file_stem(&self.document.project().name)
                )
            });
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            this.update(cx, |view, cx| match result {
                Ok(Ok(Some(mut path))) => {
                    if path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_none_or(str::is_empty)
                    {
                        path.set_extension(NATIVE_EXTENSION);
                    }
                    view.save_path(path, cx);
                }
                Ok(Ok(None)) => {
                    view.pending_action = None;
                    view.set_ok("Save cancelled.", cx);
                }
                Ok(Err(error)) => {
                    view.set_error(format!("Save dialog failed: {error}"), cx);
                }
                Err(_) => view.set_error("Save dialog closed unexpectedly.", cx),
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn save_path(&mut self, path: PathBuf, cx: &mut Context<Self>) -> bool {
        match self.document.save_as(&path) {
            Ok(()) => {
                let display = path.display().to_string();
                self.path_input
                    .update(cx, |input, cx| input.set_content(display.clone(), cx));
                recent::remember(&mut self.recent_projects, &path);
                self.set_ok(format!("Saved {display}"), cx);
                self.perform_pending_after_save(cx);
                true
            }
            Err(error) => {
                self.set_error(format!("Save failed: {error}"), cx);
                false
            }
        }
    }

    pub(crate) fn open_initial_path(&mut self, path: &str, cx: &mut Context<Self>) {
        self.do_open_path(PathBuf::from(path), cx);
    }
}

fn sanitize_file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let stem = stem.trim_matches('_');
    if stem.is_empty() {
        "project".to_owned()
    } else {
        stem.to_owned()
    }
}
