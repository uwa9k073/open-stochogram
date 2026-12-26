use gpui::{div, prelude::*, px, rgb};

use crate::app::AppView;
use crate::formatting::fmt_short_dt;

impl AppView {
    pub(crate) fn render_status(&self) -> gpui::Div {
        let project = self.document.project();
        let schedule = self.document.schedule();
        let summary = format!(
            "{} tasks · {} resources · {} links · {}",
            project.tasks.len(),
            project.resources.len(),
            project.dependencies.len(),
            match schedule.project_finish {
                Some(finish) => format!("finish {}", fmt_short_dt(finish)),
                None => "no scheduled tasks".to_owned(),
            }
        );
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .h(px(26.))
            .px_3()
            .border_t_1()
            .border_color(rgb(0xE2E8F0))
            .bg(if self.status_error {
                rgb(0xFEE2E2)
            } else {
                rgb(0xF8FAFC)
            })
            .text_size(px(11.))
            .text_color(if self.status_error {
                rgb(0x991B1B)
            } else {
                rgb(0x475569)
            })
            .child(
                div()
                    .flex_1()
                    .whitespace_nowrap()
                    .truncate()
                    .child(self.status_message.clone()),
            )
            .child(
                div()
                    .whitespace_nowrap()
                    .text_color(rgb(0x64748B))
                    .child(summary),
            )
    }
}
