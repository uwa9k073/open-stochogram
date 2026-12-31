use std::ops::Range;

use gpui::{ClickEvent, Context, FontWeight, div, prelude::*, px, rgb, uniform_list};

use app::Command;

use crate::app::AppView;
use crate::components::scrollbar::ScrollbarKind;
use crate::components::widgets::{field_box, primary_btn};
use crate::constants::{HEADER_HEIGHT, ROW_HEIGHT};
use crate::formatting::{fmt_minutes, input_text, parse_percent, parse_task_id};

impl AppView {
    pub(crate) fn render_assignments(&self, cx: &mut Context<Self>) -> gpui::Div {
        let count = self.document.project().assignments.len();
        let form = div()
            .flex()
            .flex_row()
            .items_end()
            .gap_2()
            .p_2()
            .bg(rgb(0xF8FAFC))
            .border_b_1()
            .border_color(rgb(0xE2E8F0))
            .child(
                div()
                    .w(px(90.))
                    .child(field_box("Task id", &self.assignment_task_input)),
            )
            .child(
                div()
                    .w(px(80.))
                    .child(field_box("Units %", &self.assignment_units_input)),
            )
            .child(
                primary_btn("assign-btn", "Assign to selected resource").on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| {
                        window.focus(&this.focus_handle, cx);
                        this.add_assignment_from_form(cx);
                    },
                )),
            );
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
                    .flex_1()
                    .min_w(px(0.))
                    .px(px(6.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("TASK"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .px(px(6.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("RESOURCE"),
            )
            .child(
                div()
                    .w(px(70.))
                    .px(px(6.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("UNITS"),
            )
            .child(div().w(px(110.)).px(px(6.)).child("WORK"));
        let body: gpui::AnyElement = if count == 0 {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .text_color(rgb(0x64748B))
                .p_4()
                .child("No assignments yet. Select a resource, then assign it to a leaf task.")
                .into_any_element()
        } else {
            div()
                .id("assignment-list-body")
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.clear_assignment_selection(cx);
                }))
                .child(
                    uniform_list(
                        "assignment-rows",
                        count,
                        cx.processor(move |this, range: Range<usize>, _window, cx| {
                            let mut items = Vec::with_capacity(range.end - range.start);
                            for index in range {
                                let project = this.document.project();
                                let Some(assignment) = project.assignments.get(index) else {
                                    continue;
                                };
                                let id = assignment.id;
                                let selected = this.selected_assignment == Some(id);
                                let task_id = assignment.task_id;
                                let resource_id = assignment.resource_id;
                                let units = assignment.units_percent;
                                let task_name = project
                                    .task(task_id)
                                    .map(|task| task.name.clone())
                                    .unwrap_or_else(|| format!("missing #{task_id}"));
                                let resource_name = project
                                    .resource(resource_id)
                                    .map(|resource| resource.name.clone())
                                    .unwrap_or_else(|| format!("missing #{resource_id}"));
                                let work = this
                                    .document
                                    .schedule()
                                    .assignments
                                    .get(&id)
                                    .map(|assignment| fmt_minutes(assignment.work_minutes))
                                    .unwrap_or_else(|| "—".to_owned());
                                let click = cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    window.focus(&this.focus_handle, cx);
                                    this.select_assignment(id, cx);
                                    cx.stop_propagation();
                                });
                                items.push(
                                    div()
                                        .id(("assignment-row", index))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .h(px(ROW_HEIGHT))
                                        .w_full()
                                        .bg(if selected {
                                            rgb(0xDBEAFE)
                                        } else if index % 2 == 0 {
                                            rgb(0xFFFFFF)
                                        } else {
                                            rgb(0xFAFBFC)
                                        })
                                        .border_b_1()
                                        .border_color(rgb(0xCBD5E1))
                                        .hover(|style| style.bg(rgb(0xEFF6FF)))
                                        .text_size(px(12.))
                                        .cursor_pointer()
                                        .on_click(click)
                                        .child(
                                            div()
                                                .w(px(42.))
                                                .px(px(6.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .child(format!("{}", id.0)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.))
                                                .px(px(6.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .child(format!("{} · {}", task_id.0, task_name)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.))
                                                .px(px(6.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .child(format!(
                                                    "{} · {}",
                                                    resource_id.0, resource_name
                                                )),
                                        )
                                        .child(
                                            div()
                                                .w(px(70.))
                                                .px(px(6.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .child(format!("{units}%")),
                                        )
                                        .child(div().w(px(110.)).px(px(6.)).child(work)),
                                );
                            }
                            items
                        }),
                    )
                    .flex_1()
                    .w_full()
                    .track_scroll(&self.assignment_scroll),
                )
                .child(self.render_scrollbar(ScrollbarKind::Assignments, cx))
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .bg(rgb(0xFFFFFF))
            .child(form)
            .child(header)
            .child(body)
    }

    pub(crate) fn add_assignment_from_form(&mut self, cx: &mut Context<Self>) {
        let Some(resource_id) = self.selected_resource else {
            self.set_error("Select a resource before assigning it.", cx);
            return;
        };
        let task_id = match parse_task_id(&input_text(&self.assignment_task_input, cx)) {
            Ok(id) => id,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        let units_percent = match parse_percent(&input_text(&self.assignment_units_input, cx)) {
            Ok(value) => value,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        match self.document.apply(Command::AddAssignment {
            task_id,
            resource_id,
            units_percent,
        }) {
            Ok(app::CommandResult::AssignmentCreated(id)) => {
                self.select_assignment(id, cx);
                self.set_ok(format!("Added assignment #{id}."), cx);
            }
            Ok(_) => unreachable!("AddAssignment returns an id"),
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }
}
