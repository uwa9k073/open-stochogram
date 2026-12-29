use std::ops::Range;

use gpui::{ClickEvent, Context, FontWeight, div, prelude::*, px, rgb, uniform_list};

use crate::app::AppView;
use crate::constants::{HEADER_HEIGHT, ROW_HEIGHT};
use crate::formatting::{fmt_minutes, fmt_short_dt};

impl AppView {
    pub(crate) fn render_task_table(&self, cx: &mut Context<Self>) -> gpui::Div {
        let rows = self.document.project().wbs_rows();
        let rows_for_list = rows.clone();
        let last_row_index = rows.len().saturating_sub(1);

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .bg(rgb(0xEEF2F7))
            .border_b_1()
            .border_color(rgb(0x94A3B8))
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0x475569))
            .child(
                div()
                    .w(px(42.))
                    .px(px(6.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("ID"),
            )
            .child(
                div()
                    .w(px(238.))
                    .px(px(6.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("TASK"),
            )
            .child(
                div()
                    .w(px(68.))
                    .px(px(4.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("DURATION"),
            )
            .child(
                div()
                    .w(px(112.))
                    .px(px(6.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("START"),
            )
            .child(div().w(px(112.)).px(px(6.)).child("FINISH"));

        let body: gpui::AnyElement = if rows.is_empty() {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .text_color(rgb(0x64748B))
                .p_4()
                .child("No tasks yet. Use + Task in the inspector or the button below.")
                .into_any_element()
        } else {
            div()
                .id("task-table-body")
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
                .debug_selector(|| "task-table-body".to_owned())
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.clear_task_selection(cx);
                }))
                .child(
                    uniform_list(
                        "task-rows",
                        rows.len(),
                        cx.processor(move |this, range: Range<usize>, _window, cx| {
                            let mut items = Vec::with_capacity(range.end - range.start);
                            for index in range {
                                let Some(row) = rows_for_list.get(index).copied() else {
                                    continue;
                                };
                                let id = row.id;
                                let selected = this.selected_task == Some(id);
                                let Some(task) = this.document.project().task(id) else {
                                    continue;
                                };
                                let Some(schedule) = this.document.schedule().task(id) else {
                                    continue;
                                };
                                let name = task.name.clone();
                                let is_summary = schedule.is_summary;
                                let is_milestone = schedule.is_milestone;
                                let critical = schedule.critical;
                                let duration = format!(
                                    "{}{}",
                                    if is_milestone && !is_summary {
                                        "◆ "
                                    } else {
                                        ""
                                    },
                                    fmt_minutes(schedule.duration_minutes)
                                );
                                let start = fmt_short_dt(schedule.start);
                                let finish = fmt_short_dt(schedule.finish);
                                let level_indent = row.level as f32 * 14.0;
                                let bg = if selected {
                                    rgb(0xDBEAFE)
                                } else if is_summary {
                                    rgb(0xF1F5F9)
                                } else if index % 2 == 0 {
                                    rgb(0xFFFFFF)
                                } else {
                                    rgb(0xFAFBFC)
                                };
                                let click = cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    window.focus(&this.focus_handle, cx);
                                    this.select_task(id, cx);
                                    cx.stop_propagation();
                                });
                                items.push(
                                    div()
                                        .id(("task-row", index))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .h(px(ROW_HEIGHT))
                                        .w(px(572.))
                                        .flex_shrink_0()
                                        .bg(bg)
                                        .border_b_1()
                                        .border_color(rgb(0xCBD5E1))
                                        .hover(|style| style.bg(rgb(0xEFF6FF)))
                                        .text_color(rgb(0x0F172A))
                                        .text_size(px(12.))
                                        .cursor_pointer()
                                        .when(index == last_row_index, |el| {
                                            el.debug_selector(|| "last-task-row".to_owned())
                                        })
                                        .on_click(click)
                                        .child(
                                            div()
                                                .w(px(42.))
                                                .px(px(6.))
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .child(format!("{}", id.0))
                                                .when(critical, |el| {
                                                    el.child(
                                                        div()
                                                            .w(px(6.))
                                                            .h(px(6.))
                                                            .rounded_full()
                                                            .bg(rgb(0xDC2626)),
                                                    )
                                                }),
                                        )
                                        .child(
                                            div()
                                                .w(px(238.))
                                                .px(px(6.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .font_weight(if is_summary {
                                                    FontWeight::BOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .child(div().pl(px(level_indent)).child(name)),
                                        )
                                        .child(
                                            div()
                                                .w(px(68.))
                                                .px(px(4.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .child(duration),
                                        )
                                        .child(
                                            div()
                                                .w(px(112.))
                                                .px(px(6.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .text_color(rgb(0x334155))
                                                .child(start),
                                        )
                                        .child(
                                            div()
                                                .w(px(112.))
                                                .px(px(6.))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .text_color(rgb(0x334155))
                                                .child(finish),
                                        ),
                                );
                            }
                            items
                        }),
                    )
                    // .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                    .flex_1()
                    .w_full()
                    .pb(px(ROW_HEIGHT))
                    .track_scroll(&self.table_scroll),
                )
                .into_any_element()
        };

        div()
            .w_full()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .flex()
            .flex_col()
            .bg(rgb(0xFFFFFF))
            .border_r_1()
            .border_color(rgb(0x94A3B8))
            .child(header)
            .child(body)
    }
}
