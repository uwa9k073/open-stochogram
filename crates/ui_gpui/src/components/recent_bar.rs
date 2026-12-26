use gpui::{ClickEvent, Context, div, prelude::*, px, rgb};

use crate::app::AppView;
use crate::components::widgets::btn;

impl AppView {
    pub(crate) fn render_recent_bar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let mut bar = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_wrap()
            .gap_2()
            .px_3()
            .py_2()
            .bg(rgb(0xF8FAFC))
            .border_b_1()
            .border_color(rgb(0xE2E8F0))
            .child(
                div()
                    .text_size(px(10.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(0x475569))
                    .child("RECENT PROJECTS"),
            );
        if self.recent_projects.is_empty() {
            bar = bar.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(0x64748B))
                    .child("No recent projects yet."),
            );
        } else {
            for (index, path) in self.recent_projects.iter().enumerate() {
                let label = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                let target = path.clone();
                bar = bar.child(
                    div()
                        .id(("recent-item", index))
                        .flex()
                        .items_center()
                        .h(px(24.))
                        .max_w(px(280.))
                        .px_2()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(rgb(0xCBD5E1))
                        .bg(rgb(0xFFFFFF))
                        .text_size(px(11.))
                        .text_color(rgb(0x1F2937))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(0xEFF6FF)))
                        .child(
                            div()
                                .truncate()
                                .child(format!("{label} — {}", path.display())),
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            this.request_open_path(target.clone(), cx);
                        })),
                );
            }
            bar = bar.child(btn("recent-clear", "Clear").on_click(cx.listener(
                |this, _: &ClickEvent, _window, cx| {
                    this.recent_projects.clear();
                    crate::recent::save(&this.recent_projects);
                    this.show_recent = false;
                    this.set_ok("Cleared recent projects.", cx);
                },
            )));
        }
        bar.child(div().flex_1())
            .child(btn("recent-close", "Hide").on_click(cx.listener(
                |this, _: &ClickEvent, _window, cx| {
                    this.show_recent = false;
                    cx.notify();
                },
            )))
    }
}
