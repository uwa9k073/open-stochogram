use app::{Command, ResourceEdit};
use domain::ResourceKind;
use gpui::{ClickEvent, Context, div, prelude::*, px, rgb};

use crate::app::AppView;
use crate::components::widgets::{btn, field_box, primary_btn, section_title};
use crate::formatting::{fmt_minutes, input_text, parse_percent};

impl AppView {
    pub(crate) fn render_resource_inspector(&self, cx: &mut Context<Self>) -> gpui::Div {
        let project = self.document.project();
        let schedule = self.document.schedule();

        let resource_section = if let Some(id) = self.selected_resource
            && project.resource(id).is_some()
        {
            let load = schedule.resource(id);
            let load_line = match load {
                Some(load) => format!(
                    "Peak {}% · avg {:.0}% · unavailable {} min{}",
                    load.peak_units_percent,
                    load.average_units_percent,
                    load.unavailable_minutes,
                    if load.overallocated {
                        " · OVERALLOCATED"
                    } else {
                        ""
                    }
                ),
                None => "No load data".to_owned(),
            };
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pb_3()
                .border_b_1()
                .border_color(rgb(0xE2E8F0))
                .child(section_title("SELECTED RESOURCE"))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(0x475569))
                        .child(format!("#{id} · {}", load_line)),
                )
                .child(field_box("Name", &self.resource_name_input))
                .child(field_box(
                    "Capacity in percent (100 = one full-time person)",
                    &self.resource_capacity_input,
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(0x475569))
                                .child(format!("Kind: {}", self.resource_kind.label())),
                        )
                        .child(btn("cycle-resource-kind", "Change").on_click(cx.listener(
                            |this, _: &ClickEvent, _window, cx| {
                                this.resource_kind = match this.resource_kind {
                                    ResourceKind::Work => ResourceKind::Material,
                                    ResourceKind::Material => ResourceKind::Work,
                                };
                                cx.notify();
                            },
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(primary_btn("apply-resource", "Apply resource").on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                window.focus(&this.focus_handle, cx);
                                this.apply_resource_form(cx)
                            }),
                        ))
                        .child(
                            btn("delete-resource", "Delete resource")
                                .border_color(rgb(0xFCA5A5))
                                .text_color(rgb(0xB91C1C))
                                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.delete_resource(cx)
                                })),
                        ),
                )
        } else {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pb_3()
                .border_b_1()
                .border_color(rgb(0xE2E8F0))
                .child(section_title("RESOURCE"))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(0x64748B))
                        .child("Select a resource in the list or add a new one."),
                )
                .child(
                    primary_btn("add-resource-inspector", "+ Add resource").on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            window.focus(&this.focus_handle, cx);
                            this.add_resource(cx);
                        },
                    )),
                )
        };

        let assignment_section = if let Some(id) = self.selected_assignment
            && let Some(assignment) = project
                .assignments
                .iter()
                .find(|assignment| assignment.id == id)
        {
            let work = schedule
                .assignments
                .get(&id)
                .map(|assignment| fmt_minutes(assignment.work_minutes))
                .unwrap_or_else(|| "—".to_owned());
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(section_title("SELECTED ASSIGNMENT"))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(0x475569))
                        .child(format!(
                            "#{id} · task #{}, resource #{} · work {}",
                            assignment.task_id.0, assignment.resource_id.0, work
                        )),
                )
                .child(field_box(
                    "Units in percent (1-100)",
                    &self.assignment_units_input,
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            primary_btn("update-assignment", "Update assignment").on_click(
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    window.focus(&this.focus_handle, cx);
                                    this.update_assignment_from_form(cx)
                                }),
                            ),
                        )
                        .child(
                            btn("delete-assignment", "Delete assignment")
                                .border_color(rgb(0xFCA5A5))
                                .text_color(rgb(0xB91C1C))
                                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.delete_assignment(cx)
                                })),
                        ),
                )
        } else {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(section_title("ASSIGNMENT"))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(0x64748B))
                        .child("Select an assignment in the list to edit its units or remove it."),
                )
        };

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(resource_section)
            .child(assignment_section)
    }

    pub(crate) fn add_resource(&mut self, cx: &mut Context<Self>) {
        match self.document.add_default_work_resource("New resource") {
            Ok(id) => {
                self.select_resource(id, cx);
                self.set_ok(format!("Added resource #{id}."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn apply_resource_form(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_resource else {
            self.set_error("Select a resource first.", cx);
            return;
        };
        let name = input_text(&self.resource_name_input, cx);
        let max_units_percent = match parse_percent(&input_text(&self.resource_capacity_input, cx))
        {
            Ok(value) => value,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        let calendar_id = self
            .document
            .project()
            .resource(id)
            .and_then(|resource| resource.calendar_id);
        let edit = ResourceEdit {
            name,
            kind: self.resource_kind,
            max_units_percent,
            calendar_id,
        };
        match self.document.apply(Command::UpdateResource { id, edit }) {
            Ok(_) => {
                self.select_resource(id, cx);
                self.set_ok(format!("Resource #{id} updated."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn delete_resource(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_resource else {
            self.set_error("Select a resource to delete.", cx);
            return;
        };
        match self.document.apply(Command::DeleteResource { id }) {
            Ok(_) => {
                self.selected_resource = None;
                self.selected_assignment = None;
                self.resource_name_input
                    .update(cx, |input, cx| input.set_content("", cx));
                self.resource_capacity_input
                    .update(cx, |input, cx| input.set_content("100", cx));
                self.set_ok(format!("Deleted resource #{id} and its assignments."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn update_assignment_from_form(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_assignment else {
            self.set_error("Select an assignment in the list first.", cx);
            return;
        };
        let units_percent = match parse_percent(&input_text(&self.assignment_units_input, cx)) {
            Ok(value) => value,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        match self
            .document
            .apply(Command::UpdateAssignment { id, units_percent })
        {
            Ok(_) => self.set_ok(format!("Assignment #{id} updated."), cx),
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn delete_assignment(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_assignment else {
            self.set_error("Select an assignment to delete.", cx);
            return;
        };
        match self.document.apply(Command::DeleteAssignment { id }) {
            Ok(_) => {
                self.selected_assignment = None;
                self.set_ok(format!("Deleted assignment #{id}."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }
}
