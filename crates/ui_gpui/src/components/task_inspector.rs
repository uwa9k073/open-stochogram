use app::{Command, TaskEdit};
use domain::ConstraintType;
use gpui::{ClickEvent, Context, div, prelude::*, px, rgb};

use crate::app::{AppView, Tab};
use crate::components::widgets::{btn, field_box, primary_btn, section_title};
use crate::formatting::{
    fmt_float, fmt_minutes, fmt_short_dt, input_text, parse_date, parse_datetime, parse_i64,
    parse_optional_task_id, parse_task_id,
};

impl AppView {
    pub(crate) fn render_task_inspector(&self, cx: &mut Context<Self>) -> gpui::Div {
        let project = self.document.project();
        let schedule = self.document.schedule();

        let project_section = div()
            .flex()
            .flex_col()
            .gap_2()
            .pb_3()
            .border_b_1()
            .border_color(rgb(0xE2E8F0))
            .child(section_title("PROJECT"))
            .child(field_box("Project name", &self.project_name_input))
            .child(field_box(
                "Start date (YYYY-MM-DD)",
                &self.project_start_input,
            ))
            .child(btn("apply-project", "Apply project").on_click(
                cx.listener(|this, _: &ClickEvent, _window, cx| this.apply_project_form(cx)),
            ));

        let task_section = if let Some(id) = self.selected_task
            && let Some(task) = project.task(id)
            && let Some(task_schedule) = schedule.task(id)
        {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pb_3()
                .border_b_1()
                .border_color(rgb(0xE2E8F0))
                .child(section_title(if task_schedule.is_summary {
                    "SELECTED SUMMARY TASK"
                } else if task_schedule.is_milestone {
                    "SELECTED MILESTONE"
                } else {
                    "SELECTED TASK"
                }))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(0x475569))
                        .child(format!(
                            "#{id} · {} → {} · {} · {}",
                            fmt_short_dt(task_schedule.start),
                            fmt_short_dt(task_schedule.finish),
                            fmt_minutes(task_schedule.duration_minutes),
                            fmt_float(task_schedule)
                        )),
                )
                .child(field_box("Name", &self.task_name_input))
                .child(field_box(
                    if task_schedule.is_summary {
                        "Duration in minutes (summary: leave empty; calculated from children)"
                    } else {
                        "Duration in working minutes (0 = milestone)"
                    },
                    &self.task_duration_input,
                ))
                .child(field_box(
                    "Parent task id (empty = top level)",
                    &self.task_parent_input,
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
                                .child(format!("Constraint: {}", self.constraint_type.label())),
                        )
                        .child(btn("cycle-constraint", "Change").on_click(cx.listener(
                            |this, _: &ClickEvent, _window, cx| {
                                this.constraint_type = next_constraint(this.constraint_type);
                                if this.constraint_type == ConstraintType::AsSoonAsPossible {
                                    this.task_constraint_date_input
                                        .update(cx, |input, cx| input.set_content("", cx));
                                }
                                cx.notify();
                            },
                        ))),
                )
                .child(field_box(
                    "Constraint date (YYYY-MM-DD HH:MM)",
                    &self.task_constraint_date_input,
                ))
                .child(field_box("Notes", &self.task_notes_input))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(primary_btn("add-root-task-selected", "+ Task").on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                window.focus(&this.focus_handle, cx);
                                this.add_root_task(cx);
                            }),
                        ))
                        .child(
                            primary_btn("apply-task", "Apply task").on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    window.focus(&this.focus_handle, cx);
                                    this.apply_task_form(cx);
                                },
                            )),
                        )
                        .child(btn("add-subtask", "Add subtask").on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                window.focus(&this.focus_handle, cx);
                                this.add_subtask(cx);
                            },
                        )))
                        .child(
                            btn("delete-task", "Delete task")
                                .border_color(rgb(0xFCA5A5))
                                .text_color(rgb(0xB91C1C))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    window.focus(&this.focus_handle, cx);
                                    this.delete_selected_task(cx)
                                })),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(rgb(0x64748B))
                        .child(format!("Notes: {}", task.notes)),
                )
        } else {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pb_3()
                .border_b_1()
                .border_color(rgb(0xE2E8F0))
                .child(section_title("TASK"))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(0x64748B))
                        .child("Select a row in the table, or add a new task."),
                )
                .child(primary_btn("add-root-task", "+ Task").on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| {
                        window.focus(&this.focus_handle, cx);
                        this.add_root_task(cx);
                    },
                )))
        };

        let mut deps_section = div()
            .flex()
            .flex_col()
            .gap_2()
            .pb_2()
            .child(section_title("DEPENDENCIES"))
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(rgb(0x64748B))
                    .child("Click a link to edit it. Summary tasks cannot be linked."),
            );
        if project.dependencies.is_empty() {
            deps_section = deps_section.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(0x64748B))
                    .child("No links yet."),
            );
        } else {
            for dependency in &project.dependencies {
                let dep_id = dependency.id;
                let selected = self.selected_dependency == Some(dep_id);
                let label = format!(
                    "#{}: {} → {} {} · {}",
                    dep_id.0,
                    dependency.predecessor.0,
                    dependency.successor.0,
                    dependency.kind.short_code(),
                    fmt_minutes(dependency.lag_minutes)
                );
                let click = cx.listener(move |this, _: &ClickEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.select_dependency(dep_id, cx);
                });
                deps_section = deps_section.child(
                    div()
                        .id(("dep-row", dep_id.0 as usize))
                        .flex()
                        .items_center()
                        .h(px(24.))
                        .px(px(6.))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .bg(if selected {
                            rgb(0xDBEAFE)
                        } else {
                            rgb(0xF8FAFC)
                        })
                        .text_size(px(11.))
                        .hover(|style| style.bg(rgb(0xEFF6FF)))
                        .on_click(click)
                        .child(label),
                );
            }
        }
        deps_section = deps_section
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(field_box("Predecessor id", &self.dep_pred_input)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(field_box("Successor id", &self.dep_succ_input)),
                    ),
            )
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
                            .child(format!("Link type: {}", self.dep_kind.label())),
                    )
                    .child(btn("cycle-dep-kind", "Change").on_click(cx.listener(
                        |this, _: &ClickEvent, _window, cx| {
                            this.dep_kind = this.dep_kind.next();
                            cx.notify();
                        },
                    ))),
            )
            .child(field_box(
                "Lag in working minutes (negative = lead)",
                &self.dep_lag_input,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(primary_btn("add-link", "Add link").on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            window.focus(&this.focus_handle, cx);
                            this.add_dependency_from_form(cx);
                        },
                    )))
                    .child(btn("update-link", "Update link").on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            window.focus(&this.focus_handle, cx);
                            this.update_dependency_from_form(cx);
                        },
                    )))
                    .child(
                        btn("delete-link", "Delete link")
                            .border_color(rgb(0xFCA5A5))
                            .text_color(rgb(0xB91C1C))
                            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.delete_dependency(cx)
                            })),
                    ),
            );

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(project_section)
            .child(task_section)
            .child(deps_section)
    }

    pub(crate) fn add_root_task(&mut self, cx: &mut Context<Self>) {
        match self.document.add_task("New task", 480, None) {
            Ok(id) => {
                self.tab = Tab::Gantt;
                self.select_task(id, cx);
                self.set_ok(format!("Added task #{id}."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn add_subtask(&mut self, cx: &mut Context<Self>) {
        let Some(parent) = self.selected_task else {
            self.set_error("Select a task first to add a subtask.", cx);
            return;
        };
        match self.document.add_task("New subtask", 480, Some(parent)) {
            Ok(id) => {
                self.select_task(id, cx);
                self.set_ok(format!("Added task #{id} under #{parent}."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn delete_selected_task(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_task else {
            self.set_error("Select a task to delete.", cx);
            return;
        };
        match self.document.apply(Command::DeleteTask { id }) {
            Ok(_) => {
                self.selected_task = None;
                self.selected_dependency = None;
                self.selected_assignment = None;
                self.task_name_input
                    .update(cx, |input, cx| input.set_content("", cx));
                self.task_notes_input
                    .update(cx, |input, cx| input.set_content("", cx));
                self.task_duration_input
                    .update(cx, |input, cx| input.set_content("", cx));
                self.task_parent_input
                    .update(cx, |input, cx| input.set_content("", cx));
                self.task_constraint_date_input
                    .update(cx, |input, cx| input.set_content("", cx));
                self.set_ok(format!("Deleted task #{id} and its subtasks."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn apply_project_form(&mut self, cx: &mut Context<Self>) {
        let name = input_text(&self.project_name_input, cx);
        let start_text = input_text(&self.project_start_input, cx);
        let start_date = match parse_date(&start_text) {
            Ok(date) => date,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        if name != self.document.project().name
            && let Err(error) = self.document.apply(Command::SetProjectName(name))
        {
            self.set_error(error.to_string(), cx);
            return;
        }
        if start_date != self.document.project().start_date
            && let Err(error) = self
                .document
                .apply(Command::SetProjectStartDate(start_date))
        {
            self.set_error(error.to_string(), cx);
            return;
        }
        self.load_document_path_preserving(cx);
        self.set_ok("Project settings applied.", cx);
    }

    /// Refreshes project-level inputs without resetting selection/scroll.
    fn load_document_path_preserving(&mut self, cx: &mut Context<Self>) {
        let name = self.document.project().name.clone();
        let start = self.document.project().start_date.to_string();
        self.project_name_input
            .update(cx, |input, cx| input.set_content(name, cx));
        self.project_start_input
            .update(cx, |input, cx| input.set_content(start, cx));
        cx.notify();
    }

    pub(crate) fn apply_task_form(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_task else {
            self.set_error("Select a task first.", cx);
            return;
        };
        let name = input_text(&self.task_name_input, cx);
        let notes = input_text(&self.task_notes_input, cx);
        let duration_text = input_text(&self.task_duration_input, cx);
        let duration_minutes = if duration_text.is_empty() {
            None
        } else {
            match parse_i64(&duration_text, "minutes") {
                Ok(value) => Some(value),
                Err(error) => {
                    self.set_error(error, cx);
                    return;
                }
            }
        };
        let parent = match parse_optional_task_id(&input_text(&self.task_parent_input, cx)) {
            Ok(parent) => parent,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        let date_text = input_text(&self.task_constraint_date_input, cx);
        let constraint_date =
            if self.constraint_type == ConstraintType::AsSoonAsPossible || date_text.is_empty() {
                None
            } else {
                match parse_datetime(&date_text) {
                    Ok(date) => Some(date),
                    Err(error) => {
                        self.set_error(error, cx);
                        return;
                    }
                }
            };
        let calendar_id = self
            .document
            .project()
            .task(id)
            .and_then(|task| task.calendar_id);
        let edit = TaskEdit {
            name,
            notes,
            parent,
            duration_minutes,
            constraint_type: self.constraint_type,
            constraint_date,
            calendar_id,
        };
        match self.document.apply(Command::UpdateTask { id, edit }) {
            Ok(_) => {
                self.select_task(id, cx);
                self.set_ok(format!("Task #{id} updated."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn add_dependency_from_form(&mut self, cx: &mut Context<Self>) {
        let predecessor = match parse_task_id(&input_text(&self.dep_pred_input, cx)) {
            Ok(id) => id,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        let successor = match parse_task_id(&input_text(&self.dep_succ_input, cx)) {
            Ok(id) => id,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        let lag_minutes = match parse_i64(&input_text(&self.dep_lag_input, cx), "minutes") {
            Ok(value) => value,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        match self.document.apply(Command::AddDependency {
            predecessor,
            successor,
            kind: self.dep_kind,
            lag_minutes,
        }) {
            Ok(app::CommandResult::DependencyCreated(id)) => {
                self.select_dependency(id, cx);
                self.set_ok(format!("Added link #{id}."), cx);
            }
            Ok(_) => unreachable!("AddDependency returns an id"),
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn update_dependency_from_form(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_dependency else {
            self.set_error("Select a link in the list first.", cx);
            return;
        };
        let lag_minutes = match parse_i64(&input_text(&self.dep_lag_input, cx), "minutes") {
            Ok(value) => value,
            Err(error) => {
                self.set_error(error, cx);
                return;
            }
        };
        match self.document.apply(Command::UpdateDependency {
            id,
            kind: self.dep_kind,
            lag_minutes,
        }) {
            Ok(_) => self.set_ok(format!("Link #{id} updated."), cx),
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn delete_dependency(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_dependency else {
            self.set_error("Select a link to delete.", cx);
            return;
        };
        match self.document.apply(Command::DeleteDependency { id }) {
            Ok(_) => {
                self.selected_dependency = None;
                self.set_ok(format!("Deleted link #{id}."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }
}

pub(crate) fn next_constraint(constraint: ConstraintType) -> ConstraintType {
    match constraint {
        ConstraintType::AsSoonAsPossible => ConstraintType::StartNoEarlierThan,
        ConstraintType::StartNoEarlierThan => ConstraintType::StartNoLaterThan,
        ConstraintType::StartNoLaterThan => ConstraintType::MustStartOn,
        ConstraintType::MustStartOn => ConstraintType::MustFinishOn,
        ConstraintType::MustFinishOn => ConstraintType::FinishNoEarlierThan,
        ConstraintType::FinishNoEarlierThan => ConstraintType::FinishNoLaterThan,
        ConstraintType::FinishNoLaterThan => ConstraintType::AsSoonAsPossible,
    }
}
