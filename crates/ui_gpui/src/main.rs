mod input;

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use app::{Command, Document, ResourceEdit, TaskEdit};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate, NaiveDateTime, Weekday};
use domain::{
    AssignmentId, ConstraintType, DependencyId, DependencyType, Project, ResourceId, ResourceKind,
    TaskId,
};
use gpui::{
    App, Bounds, ClickEvent, Context, FontWeight, KeyBinding, PathBuilder, Render, ScrollDelta,
    ScrollEvent, SharedString, Stateful, UniformListScrollHandle, Window, WindowBounds,
    WindowOptions, actions, canvas, div, fill, point, prelude::*, px, rgb, size, uniform_list,
};
use gpui_platform::application;
use input::{TextInput, bind_text_input_keys};
use scheduler::{Schedule, TaskSchedule};

const ROW_HEIGHT: f32 = 32.0;
const HEADER_HEIGHT: f32 = 28.0;
const GANTT_LEFT_PAD: f32 = 10.0;
const GANTT_MIN_PPD: f32 = 8.0;
const GANTT_MAX_PPD: f32 = 96.0;

actions!(
    stochogram,
    [
        UndoAction,
        RedoAction,
        SaveAction,
        NewAction,
        OpenAction,
        SelectPrev,
        SelectNext,
        DeleteSelected,
        BlurInput,
        ZoomIn,
        ZoomOut,
        Quit,
    ]
);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Gantt,
    Resources,
}

#[derive(Clone)]
struct GanttBar {
    row: usize,
    start_minute: f64,
    finish_minute: f64,
    is_summary: bool,
    is_milestone: bool,
    critical: bool,
}

#[derive(Clone)]
struct GanttConnector {
    from_row: usize,
    from_minute: f64,
    to_row: usize,
    to_minute: f64,
}

struct GanttData {
    origin_date: NaiveDate,
    pixels_per_day: f32,
    offset_days: f32,
    selected_row: Option<usize>,
    bars: Vec<GanttBar>,
    connectors: Vec<GanttConnector>,
}

struct GanttPrepaint {
    scroll_y: f32,
}

fn field(cx: &mut Context<AppView>, placeholder: &str, initial: &str) -> gpui::Entity<TextInput> {
    let placeholder = placeholder.to_owned();
    let initial = initial.to_owned();
    cx.new(|cx| TextInput::new(placeholder, initial, cx))
}

fn btn_base(id: &'static str, label: impl Into<SharedString>) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(26.))
        .px(px(10.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(0xCBD5E1))
        .bg(rgb(0xFFFFFF))
        .text_color(rgb(0x1F2937))
        .text_size(px(12.))
        .whitespace_nowrap()
        .cursor_pointer()
        .child(label.into())
}

fn btn(id: &'static str, label: impl Into<SharedString>) -> Stateful<gpui::Div> {
    btn_base(id, label).hover(|style| style.bg(rgb(0xF1F5F9)))
}

fn tool_btn(
    id: &'static str,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<gpui::Div> {
    let button = btn_base(id, label).px(px(8.));
    if enabled {
        button.hover(|style| style.bg(rgb(0xF1F5F9)))
    } else {
        button.text_color(rgb(0x94A3B8)).bg(rgb(0xF8FAFC))
    }
}

fn primary_btn(id: &'static str, label: impl Into<SharedString>) -> Stateful<gpui::Div> {
    btn_base(id, label)
        .bg(rgb(0x2563EB))
        .border_color(rgb(0x2563EB))
        .text_color(rgb(0xFFFFFF))
        .hover(|style| style.bg(rgb(0x1D4ED8)))
}

fn field_box(label: &'static str, input: &gpui::Entity<TextInput>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .child(
            div()
                .text_size(px(11.))
                .text_color(rgb(0x475569))
                .child(label),
        )
        .child(input.clone())
}

fn section_title(title: &'static str) -> gpui::Div {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(0x334155))
        .child(title)
}

fn fmt_dt(dt: NaiveDateTime) -> String {
    dt.format("%Y-%m-%d %H:%M").to_string()
}

fn fmt_short_dt(dt: NaiveDateTime) -> String {
    dt.format("%b %d %H:%M").to_string()
}

fn fmt_minutes(minutes: i64) -> String {
    let sign = if minutes < 0 { "-" } else { "" };
    let minutes = minutes.abs();
    let hours = minutes / 60;
    let mins = minutes % 60;
    match (hours, mins) {
        (0, m) => format!("{sign}{m}m"),
        (h, 0) => format!("{sign}{h}h"),
        (h, m) => format!("{sign}{h}h {m}m"),
    }
}

fn fmt_float(task: &TaskSchedule) -> String {
    match task.total_float_minutes {
        Some(minutes) => format!("float {}", fmt_minutes(minutes)),
        None => "float unavailable (mixed calendars)".to_owned(),
    }
}

fn parse_date(text: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map_err(|_| format!("expected date YYYY-MM-DD, got '{}'", text.trim()))
}

fn parse_datetime(text: &str) -> Result<NaiveDateTime, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("enter a date as YYYY-MM-DD HH:MM".to_owned());
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M") {
        return Ok(dt);
    }
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Ok(date.and_hms_opt(0, 0, 0).expect("midnight is valid"));
    }
    Err(format!(
        "expected date/time YYYY-MM-DD HH:MM, got '{}'",
        text
    ))
}

fn parse_optional_task_id(text: &str) -> Result<Option<TaskId>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<u64>()
        .map(|id| Some(TaskId(id)))
        .map_err(|_| format!("expected a numeric task id, got '{}'", text))
}

fn parse_task_id(text: &str) -> Result<TaskId, String> {
    parse_optional_task_id(text)?.ok_or_else(|| "enter a task id".to_owned())
}

fn parse_i64(text: &str, what: &str) -> Result<i64, String> {
    text.trim()
        .parse::<i64>()
        .map_err(|_| format!("expected a whole number of {what}, got '{}'", text.trim()))
}

fn parse_u32(text: &str, what: &str) -> Result<u32, String> {
    text.trim()
        .parse::<u32>()
        .map_err(|_| format!("expected a whole number of {what}, got '{}'", text.trim()))
}

fn parse_percent(text: &str) -> Result<u32, String> {
    let text = text.trim().trim_end_matches('%');
    parse_u32(text, "percent")
}

fn input_text(input: &gpui::Entity<TextInput>, cx: &App) -> String {
    input.read(cx).content().trim().to_owned()
}

pub struct AppView {
    document: Document,
    focus_handle: gpui::FocusHandle,
    tab: Tab,
    selected_task: Option<TaskId>,
    selected_resource: Option<ResourceId>,
    selected_dependency: Option<DependencyId>,
    selected_assignment: Option<AssignmentId>,
    status_message: String,
    status_error: bool,
    constraint_type: ConstraintType,
    dep_kind: DependencyType,
    resource_kind: ResourceKind,
    gantt_pixels_per_day: f32,
    gantt_offset_days: f32,
    table_scroll: UniformListScrollHandle,
    resource_scroll: UniformListScrollHandle,
    assignment_scroll: UniformListScrollHandle,
    path_input: gpui::Entity<TextInput>,
    project_name_input: gpui::Entity<TextInput>,
    project_start_input: gpui::Entity<TextInput>,
    task_name_input: gpui::Entity<TextInput>,
    task_notes_input: gpui::Entity<TextInput>,
    task_duration_input: gpui::Entity<TextInput>,
    task_parent_input: gpui::Entity<TextInput>,
    task_constraint_date_input: gpui::Entity<TextInput>,
    dep_pred_input: gpui::Entity<TextInput>,
    dep_succ_input: gpui::Entity<TextInput>,
    dep_lag_input: gpui::Entity<TextInput>,
    resource_name_input: gpui::Entity<TextInput>,
    resource_capacity_input: gpui::Entity<TextInput>,
    assignment_task_input: gpui::Entity<TextInput>,
    assignment_units_input: gpui::Entity<TextInput>,
}

impl AppView {
    fn new(cx: &mut Context<Self>) -> Self {
        let start_date = Local::now().date_naive();
        let document = Document::new("New Project", start_date)
            .expect("an empty project with the standard calendar is schedulable");
        let project_name_input = field(cx, "Project name", "New Project");
        let project_start_input = field(cx, "YYYY-MM-DD", &start_date.to_string());
        let task_name_input = field(cx, "Task name", "");
        let task_notes_input = field(cx, "Notes", "");
        let task_duration_input = field(cx, "Working minutes", "480");
        let task_parent_input = field(cx, "Empty = top level", "");
        let task_constraint_date_input = field(cx, "YYYY-MM-DD HH:MM", "");
        let dep_pred_input = field(cx, "Predecessor id", "");
        let dep_succ_input = field(cx, "Successor id", "");
        let dep_lag_input = field(cx, "minutes", "0");
        let resource_name_input = field(cx, "Resource name", "");
        let resource_capacity_input = field(cx, "1-1000", "100");
        let assignment_task_input = field(cx, "Task id", "");
        let assignment_units_input = field(cx, "1-100", "100");
        Self {
            document,
            focus_handle: cx.focus_handle(),
            tab: Tab::Gantt,
            selected_task: None,
            selected_resource: None,
            selected_dependency: None,
            selected_assignment: None,
            status_message: "New project — add tasks, or open a .stochogram file.".to_owned(),
            status_error: false,
            constraint_type: ConstraintType::AsSoonAsPossible,
            dep_kind: DependencyType::FinishToStart,
            resource_kind: ResourceKind::Work,
            gantt_pixels_per_day: 32.0,
            gantt_offset_days: 0.0,
            table_scroll: UniformListScrollHandle::new(),
            resource_scroll: UniformListScrollHandle::new(),
            assignment_scroll: UniformListScrollHandle::new(),
            path_input: field(cx, "project.stochogram", ""),
            project_name_input,
            project_start_input,
            task_name_input,
            task_notes_input,
            task_duration_input,
            task_parent_input,
            task_constraint_date_input,
            dep_pred_input,
            dep_succ_input,
            dep_lag_input,
            resource_name_input,
            resource_capacity_input,
            assignment_task_input,
            assignment_units_input,
        }
    }

    fn set_ok(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.status_message = message.into();
        self.status_error = false;
        cx.notify();
    }

    fn set_error(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.status_message = message.into();
        self.status_error = true;
        cx.notify();
    }

    fn load_document(&mut self, document: Document, cx: &mut Context<Self>) {
        self.document = document;
        self.selected_task = None;
        self.selected_resource = None;
        self.selected_dependency = None;
        self.selected_assignment = None;
        self.constraint_type = ConstraintType::AsSoonAsPossible;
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
        self.dep_pred_input
            .update(cx, |input, cx| input.set_content("", cx));
        self.dep_succ_input
            .update(cx, |input, cx| input.set_content("", cx));
        self.dep_lag_input
            .update(cx, |input, cx| input.set_content("0", cx));
        self.resource_name_input
            .update(cx, |input, cx| input.set_content("", cx));
        self.resource_capacity_input
            .update(cx, |input, cx| input.set_content("100", cx));
        self.assignment_task_input
            .update(cx, |input, cx| input.set_content("", cx));
        self.assignment_units_input
            .update(cx, |input, cx| input.set_content("100", cx));
        let name = self.document.project().name.clone();
        let start = self.document.project().start_date.to_string();
        self.project_name_input
            .update(cx, |input, cx| input.set_content(name, cx));
        self.project_start_input
            .update(cx, |input, cx| input.set_content(start, cx));
        self.gantt_offset_days = 0.0;
        self.table_scroll
            .0
            .borrow()
            .base_handle
            .set_offset(point(px(0.), px(0.)));
    }

    fn select_task(&mut self, id: TaskId, cx: &mut Context<Self>) {
        let Some(task) = self.document.project().task(id).cloned() else {
            self.selected_task = None;
            return;
        };
        self.selected_task = Some(id);
        self.constraint_type = task.constraint_type;
        self.task_name_input
            .update(cx, |input, cx| input.set_content(task.name, cx));
        self.task_notes_input
            .update(cx, |input, cx| input.set_content(task.notes, cx));
        let duration = task
            .duration_minutes
            .map(|value| value.to_string())
            .unwrap_or_default();
        self.task_duration_input
            .update(cx, |input, cx| input.set_content(duration, cx));
        let parent = task
            .parent
            .map(|parent| parent.to_string())
            .unwrap_or_default();
        self.task_parent_input
            .update(cx, |input, cx| input.set_content(parent, cx));
        let constraint_date = task.constraint_date.map(fmt_dt).unwrap_or_default();
        self.task_constraint_date_input
            .update(cx, |input, cx| input.set_content(constraint_date, cx));
        self.dep_pred_input
            .update(cx, |input, cx| input.set_content(id.to_string(), cx));
        self.assignment_task_input
            .update(cx, |input, cx| input.set_content(id.to_string(), cx));
        cx.notify();
    }

    fn fill_resource_fields(&mut self, id: ResourceId, cx: &mut Context<Self>) {
        let Some(resource) = self.document.project().resource(id).cloned() else {
            return;
        };
        self.selected_resource = Some(id);
        self.resource_kind = resource.kind;
        self.resource_name_input
            .update(cx, |input, cx| input.set_content(resource.name, cx));
        self.resource_capacity_input.update(cx, |input, cx| {
            input.set_content(resource.max_units_percent.to_string(), cx)
        });
    }

    fn select_resource(&mut self, id: ResourceId, cx: &mut Context<Self>) {
        if self.document.project().resource(id).is_none() {
            self.selected_resource = None;
            return;
        }
        self.fill_resource_fields(id, cx);
        self.selected_assignment = None;
        if let Some(task_id) = self.selected_task {
            self.assignment_task_input
                .update(cx, |input, cx| input.set_content(task_id.to_string(), cx));
        }
        cx.notify();
    }

    fn select_dependency(&mut self, id: DependencyId, cx: &mut Context<Self>) {
        let Some(dependency) = self
            .document
            .project()
            .dependencies
            .iter()
            .find(|dependency| dependency.id == id)
            .cloned()
        else {
            self.selected_dependency = None;
            return;
        };
        self.selected_dependency = Some(id);
        self.dep_kind = dependency.kind;
        self.dep_pred_input.update(cx, |input, cx| {
            input.set_content(dependency.predecessor.to_string(), cx)
        });
        self.dep_succ_input.update(cx, |input, cx| {
            input.set_content(dependency.successor.to_string(), cx)
        });
        self.dep_lag_input.update(cx, |input, cx| {
            input.set_content(dependency.lag_minutes.to_string(), cx)
        });
        cx.notify();
    }

    fn select_assignment(&mut self, id: AssignmentId, cx: &mut Context<Self>) {
        let Some(assignment) = self
            .document
            .project()
            .assignments
            .iter()
            .find(|assignment| assignment.id == id)
            .cloned()
        else {
            self.selected_assignment = None;
            return;
        };
        self.selected_assignment = Some(id);
        self.fill_resource_fields(assignment.resource_id, cx);
        self.assignment_task_input.update(cx, |input, cx| {
            input.set_content(assignment.task_id.to_string(), cx)
        });
        self.assignment_units_input.update(cx, |input, cx| {
            input.set_content(assignment.units_percent.to_string(), cx)
        });
        cx.notify();
    }

    fn sync_selection_after_history(&mut self, cx: &mut Context<Self>) {
        let task_id = self.selected_task;
        self.selected_task = None;
        if let Some(id) = task_id {
            self.select_task(id, cx);
        }
        let resource_id = self.selected_resource;
        self.selected_resource = None;
        if let Some(id) = resource_id {
            self.fill_resource_fields(id, cx);
        }
        let dependency_id = self.selected_dependency;
        self.selected_dependency = None;
        if let Some(id) = dependency_id {
            self.select_dependency(id, cx);
        }
        let assignment_id = self.selected_assignment;
        self.selected_assignment = None;
        if let Some(id) = assignment_id {
            self.select_assignment(id, cx);
        }
        let name = self.document.project().name.clone();
        let start = self.document.project().start_date.to_string();
        self.project_name_input
            .update(cx, |input, cx| input.set_content(name, cx));
        self.project_start_input
            .update(cx, |input, cx| input.set_content(start, cx));
        cx.notify();
    }

    fn new_project(&mut self, cx: &mut Context<Self>) {
        match Document::new("New Project", Local::now().date_naive()) {
            Ok(document) => {
                self.load_document(document, cx);
                self.path_input
                    .update(cx, |input, cx| input.set_content("", cx));
                self.set_ok("Created a new project.", cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    fn open_project(&mut self, cx: &mut Context<Self>) {
        let path = input_text(&self.path_input, cx);
        if path.is_empty() {
            self.set_error("Enter a path to a .stochogram file in the path field.", cx);
            return;
        }
        match Document::open(&path) {
            Ok(document) => {
                self.load_document(document, cx);
                self.path_input
                    .update(cx, |input, cx| input.set_content(path.clone(), cx));
                self.set_ok(format!("Opened {path}"), cx);
            }
            Err(error) => self.set_error(format!("Open failed: {error}"), cx),
        }
    }

    fn save_project(&mut self, cx: &mut Context<Self>) {
        let mut path = input_text(&self.path_input, cx);
        if path.is_empty()
            && let Some(current) = self.document.path()
        {
            path = current.display().to_string();
            self.path_input
                .update(cx, |input, cx| input.set_content(path.clone(), cx));
        }
        if path.is_empty() {
            self.set_error(
                "Enter a .stochogram path in the path field before saving.",
                cx,
            );
            return;
        }
        match self.document.save_as(&path) {
            Ok(()) => self.set_ok(format!("Saved {path}"), cx),
            Err(error) => self.set_error(format!("Save failed: {error}"), cx),
        }
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        match self.document.undo() {
            Ok(()) => {
                self.sync_selection_after_history(cx);
                self.set_ok("Undo.", cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        match self.document.redo() {
            Ok(()) => {
                self.sync_selection_after_history(cx);
                self.set_ok("Redo.", cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    fn add_root_task(&mut self, cx: &mut Context<Self>) {
        match self.document.add_task("New task", 480, None) {
            Ok(id) => {
                self.tab = Tab::Gantt;
                self.select_task(id, cx);
                self.set_ok(format!("Added task #{id}."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    fn add_subtask(&mut self, cx: &mut Context<Self>) {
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

    fn delete_selected_task(&mut self, cx: &mut Context<Self>) {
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

    fn apply_project_form(&mut self, cx: &mut Context<Self>) {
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

    fn apply_task_form(&mut self, cx: &mut Context<Self>) {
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

    fn add_dependency_from_form(&mut self, cx: &mut Context<Self>) {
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

    fn update_dependency_from_form(&mut self, cx: &mut Context<Self>) {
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

    fn delete_dependency(&mut self, cx: &mut Context<Self>) {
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

    fn add_resource(&mut self, cx: &mut Context<Self>) {
        match self.document.add_default_work_resource("New resource") {
            Ok(id) => {
                self.select_resource(id, cx);
                self.set_ok(format!("Added resource #{id}."), cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    fn apply_resource_form(&mut self, cx: &mut Context<Self>) {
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

    fn delete_resource(&mut self, cx: &mut Context<Self>) {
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

    fn add_assignment_from_form(&mut self, cx: &mut Context<Self>) {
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

    fn update_assignment_from_form(&mut self, cx: &mut Context<Self>) {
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

    fn delete_assignment(&mut self, cx: &mut Context<Self>) {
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

    fn select_relative_row(&mut self, delta: isize, cx: &mut Context<Self>) {
        let rows = if self.tab == Tab::Gantt {
            self.document.project().wbs_order()
        } else {
            self.document
                .project()
                .resources
                .iter()
                .map(|resource| TaskId(resource.id.0))
                .collect()
        };
        if rows.is_empty() {
            return;
        }
        if self.tab == Tab::Gantt {
            let current = self
                .selected_task
                .and_then(|id| rows.iter().position(|candidate| *candidate == id));
            let next = match current {
                None => 0,
                Some(index) => {
                    let index = index as isize + delta;
                    index.clamp(0, rows.len() as isize - 1) as usize
                }
            };
            let id = rows[next];
            self.select_task(id, cx);
            self.table_scroll
                .scroll_to_item(next, gpui::ScrollStrategy::Nearest);
        } else {
            let selected = self.selected_resource.map(|resource| TaskId(resource.0));
            let current =
                selected.and_then(|id| rows.iter().position(|candidate| *candidate == id));
            let next = match current {
                None => 0,
                Some(index) => {
                    let index = index as isize + delta;
                    index.clamp(0, rows.len() as isize - 1) as usize
                }
            };
            let id = ResourceId(rows[next].0);
            self.select_resource(id, cx);
            self.resource_scroll
                .scroll_to_item(next, gpui::ScrollStrategy::Nearest);
        }
    }

    fn any_input_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        use gpui::Focusable as _;
        [
            &self.path_input,
            &self.project_name_input,
            &self.project_start_input,
            &self.task_name_input,
            &self.task_notes_input,
            &self.task_duration_input,
            &self.task_parent_input,
            &self.task_constraint_date_input,
            &self.dep_pred_input,
            &self.dep_succ_input,
            &self.dep_lag_input,
            &self.resource_name_input,
            &self.resource_capacity_input,
            &self.assignment_task_input,
            &self.assignment_units_input,
        ]
        .iter()
        .any(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }

    fn action_undo(&mut self, _: &UndoAction, _window: &mut Window, cx: &mut Context<Self>) {
        self.undo(cx);
    }

    fn action_redo(&mut self, _: &RedoAction, _window: &mut Window, cx: &mut Context<Self>) {
        self.redo(cx);
    }

    fn action_save(&mut self, _: &SaveAction, _window: &mut Window, cx: &mut Context<Self>) {
        self.save_project(cx);
    }

    fn action_new(&mut self, _: &NewAction, _window: &mut Window, cx: &mut Context<Self>) {
        self.new_project(cx);
    }

    fn action_open(&mut self, _: &OpenAction, _window: &mut Window, cx: &mut Context<Self>) {
        self.open_project(cx);
    }

    fn action_select_prev(&mut self, _: &SelectPrev, window: &mut Window, cx: &mut Context<Self>) {
        if !self.any_input_focused(window, cx) {
            self.select_relative_row(-1, cx);
        }
    }

    fn action_select_next(&mut self, _: &SelectNext, window: &mut Window, cx: &mut Context<Self>) {
        if !self.any_input_focused(window, cx) {
            self.select_relative_row(1, cx);
        }
    }

    fn action_delete_selected(
        &mut self,
        _: &DeleteSelected,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.any_input_focused(window, cx) {
            return;
        }
        match self.tab {
            Tab::Gantt => self.delete_selected_task(cx),
            Tab::Resources => {
                if self.selected_assignment.is_some() {
                    self.delete_assignment(cx);
                } else {
                    self.delete_resource(cx);
                }
            }
        }
    }

    fn action_blur(&mut self, _: &BlurInput, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn action_zoom_in(&mut self, _: &ZoomIn, _window: &mut Window, cx: &mut Context<Self>) {
        self.gantt_pixels_per_day =
            (self.gantt_pixels_per_day * 1.25).clamp(GANTT_MIN_PPD, GANTT_MAX_PPD);
        cx.notify();
    }

    fn action_zoom_out(&mut self, _: &ZoomOut, _window: &mut Window, cx: &mut Context<Self>) {
        self.gantt_pixels_per_day =
            (self.gantt_pixels_per_day / 1.25).clamp(GANTT_MIN_PPD, GANTT_MAX_PPD);
        cx.notify();
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let dirty = self.document.is_dirty();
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
                    .mr_2()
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
                            .child(format!(
                                "{}{}",
                                title,
                                if dirty { " · unsaved" } else { " · saved" }
                            )),
                    ),
            )
            .child(div().w(px(370.)).child(self.path_input.clone()))
            .child(
                primary_btn("open-btn", "Open").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.open_project(cx)),
                ),
            )
            .child(
                primary_btn("save-btn", "Save").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.save_project(cx)),
                ),
            )
            .child(
                btn("new-btn", "New").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.new_project(cx)),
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
                    .text_size(px(11.))
                    .text_color(rgb(0x64748B))
                    .child("⌘S save · ⌘Z/⇧⌘Z history · ↑↓ rows"),
            )
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> gpui::Div {
        let tab_button = |id: &'static str, label: &'static str, active: bool| {
            let base = div()
                .id(id)
                .h(px(36.))
                .px(px(14.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .cursor_pointer();
            if active {
                base.bg(rgb(0xFFFFFF))
                    .text_color(rgb(0x1D4ED8))
                    .font_weight(FontWeight::BOLD)
                    .border_b_2()
                    .border_color(rgb(0x2563EB))
                    .child(label)
            } else {
                base.text_color(rgb(0x475569))
                    .hover(|style| style.bg(rgb(0xE2E8F0)))
                    .child(label)
            }
        };

        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(38.))
            .px_2()
            .bg(rgb(0xF1F5F9))
            .border_b_1()
            .border_color(rgb(0xE2E8F0))
            .gap_1()
            .child(
                tab_button("tab-gantt", "Tasks & Gantt", self.tab == Tab::Gantt).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.tab = Tab::Gantt;
                        cx.notify();
                    }),
                ),
            )
            .child(
                tab_button("tab-resources", "Resources", self.tab == Tab::Resources).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.tab = Tab::Resources;
                        cx.notify();
                    }),
                ),
            )
            .child(div().flex_1());

        if self.tab == Tab::Gantt {
            row = row
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(0x64748B))
                        .child(format!(
                            "Timeline: {:.0} px/day · start {}",
                            self.gantt_pixels_per_day,
                            self.gantt_offset_days.round()
                        )),
                )
                .child(btn("gantt-left", "◀ 7d").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.gantt_offset_days = (this.gantt_offset_days - 7.0).max(0.0);
                        cx.notify();
                    },
                )))
                .child(btn("gantt-right", "7d ▶").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.gantt_offset_days += 7.0;
                        cx.notify();
                    },
                )))
                .child(btn("gantt-zoom-out", "−").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.gantt_pixels_per_day =
                            (this.gantt_pixels_per_day / 1.25).clamp(GANTT_MIN_PPD, GANTT_MAX_PPD);
                        cx.notify();
                    },
                )))
                .child(btn("gantt-zoom-in", "+").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.gantt_pixels_per_day =
                            (this.gantt_pixels_per_day * 1.25).clamp(GANTT_MIN_PPD, GANTT_MAX_PPD);
                        cx.notify();
                    },
                )));
        } else {
            row =
                row.child(primary_btn("add-resource-btn", "+ Add resource").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.add_resource(cx)),
                ));
        }
        row
    }

    fn render_task_table(&self, cx: &mut Context<Self>) -> gpui::Div {
        let rows = self.document.project().wbs_rows();
        let rows_for_list = rows.clone();
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .bg(rgb(0xEEF2F7))
            .border_b_1()
            .border_color(rgb(0xD8DEE8))
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0x475569))
            .child(div().w(px(42.)).px(px(6.)).child("ID"))
            .child(div().w(px(238.)).px(px(6.)).child("TASK"))
            .child(div().w(px(68.)).px(px(4.)).child("DURATION"))
            .child(div().w(px(112.)).px(px(6.)).child("START"))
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
                .relative()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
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
                                let click =
                                    cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                        this.select_task(id, cx);
                                    });
                                items.push(
                                    div()
                                        .id(("task-row", index))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .h(px(ROW_HEIGHT))
                                        .w_full()
                                        .bg(bg)
                                        .hover(|style| style.bg(rgb(0xEFF6FF)))
                                        .text_color(rgb(0x0F172A))
                                        .text_size(px(12.))
                                        .cursor_pointer()
                                        .on_click(click)
                                        .child(
                                            div()
                                                .w(px(42.))
                                                .px(px(6.))
                                                .flex()
                                                .items_center()
                                                .gap_1()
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
                                                .whitespace_nowrap()
                                                .truncate()
                                                .child(duration),
                                        )
                                        .child(
                                            div()
                                                .w(px(112.))
                                                .px(px(6.))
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
                    .size_full()
                    .track_scroll(&self.table_scroll),
                )
                .into_any_element()
        };

        div()
            .w(px(580.))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(0xFFFFFF))
            .border_r_1()
            .border_color(rgb(0xE2E8F0))
            .child(header)
            .child(body)
    }

    fn gantt_data(&self) -> Rc<GanttData> {
        build_gantt_data(
            self.document.project(),
            self.document.schedule(),
            self.selected_task,
            self.gantt_pixels_per_day,
            self.gantt_offset_days,
        )
    }

    fn render_gantt_header(&self) -> gpui::Div {
        let width_guess = 800.0;
        let ppd = self.gantt_pixels_per_day.max(1.0);
        let first_day = self.gantt_offset_days.floor() as i32;
        let last_day = (self.gantt_offset_days + width_guess / ppd).ceil() as i32;
        let mut labels: Vec<gpui::Div> = Vec::new();
        for day_index in first_day..=last_day.min(first_day + 400) {
            let x = GANTT_LEFT_PAD + (day_index as f32 - self.gantt_offset_days) * ppd;
            if x > width_guess || x + ppd < 0.0 {
                continue;
            }
            let date = self.document.project().start_date + ChronoDuration::days(day_index as i64);
            let (show, label) = if ppd >= 64.0 {
                (true, date.format("%b %d").to_string())
            } else if ppd >= 28.0 {
                (true, date.format("%d").to_string())
            } else {
                (
                    date.weekday() == Weekday::Mon,
                    date.format("%b %d").to_string(),
                )
            };
            if !show {
                continue;
            }
            labels.push(
                div()
                    .absolute()
                    .left(px(x + 3.0))
                    .top(px(6.0))
                    .text_size(px(10.))
                    .text_color(rgb(0x475569))
                    .whitespace_nowrap()
                    .child(label),
            );
        }
        div()
            .relative()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .bg(rgb(0xF8FAFC))
            .border_b_1()
            .border_color(rgb(0xD8DEE8))
            .overflow_hidden()
            .children(labels)
    }

    fn render_gantt(&self, cx: &mut Context<Self>) -> gpui::Div {
        let data = self.gantt_data();
        let scroll_handle = self.table_scroll.clone();
        let data_for_prepaint = data.clone();
        let data_for_paint = data;
        let canvas_el = canvas(
            move |_bounds, _window, _cx| {
                let scroll_y = scroll_handle.0.borrow().base_handle.offset().y.as_f32();
                let _ = &data_for_prepaint;
                GanttPrepaint { scroll_y }
            },
            move |bounds, prepaint, window, _cx| {
                paint_gantt(bounds, prepaint.scroll_y, &data_for_paint, window);
            },
        )
        .size_full();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .h_full()
            .bg(rgb(0xFFFFFF))
            .child(self.render_gantt_header())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_hidden()
                    .bg(rgb(0xFFFFFF))
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                        let (dx, dy) = match event.delta {
                            ScrollDelta::Pixels(delta) => (delta.x.as_f32(), delta.y.as_f32()),
                            ScrollDelta::Lines(delta) => (delta.x * 24.0, delta.y * 32.0),
                        };
                        if event.modifiers.shift || dx.abs() > dy.abs() {
                            let delta_days = if event.modifiers.shift { dy } else { dx }
                                / this.gantt_pixels_per_day.max(1.0);
                            this.gantt_offset_days = (this.gantt_offset_days - delta_days).max(0.0);
                        } else {
                            let handle = this.table_scroll.0.borrow().base_handle.clone();
                            let current = handle.offset().y.as_f32();
                            let max_scroll = handle.max_offset().y.as_f32().abs();
                            let next = (current + dy).clamp(-max_scroll, 0.0);
                            handle.set_offset(point(px(0.), px(next)));
                        }
                        cx.notify();
                    }))
                    .child(canvas_el),
            )
    }

    fn render_inspector(&self, cx: &mut Context<Self>) -> gpui::Div {
        let body = if self.tab == Tab::Gantt {
            self.render_task_inspector(cx)
        } else {
            self.render_resource_inspector(cx)
        };
        div()
            .w(px(340.))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(0xFFFFFF))
            .border_l_1()
            .border_color(rgb(0xE2E8F0))
            .child(
                div()
                    .h(px(HEADER_HEIGHT))
                    .flex()
                    .items_center()
                    .px_3()
                    .bg(rgb(0xEEF2F7))
                    .border_b_1()
                    .border_color(rgb(0xD8DEE8))
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0x475569))
                    .child(if self.tab == Tab::Gantt {
                        "PROJECT & TASK INSPECTOR"
                    } else {
                        "RESOURCE INSPECTOR"
                    }),
            )
            .child(
                div()
                    .id("inspector-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(body),
            )
    }

    fn render_task_inspector(&self, cx: &mut Context<Self>) -> gpui::Div {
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
                        .child(
                            primary_btn("apply-task", "Apply task").on_click(cx.listener(
                                |this, _: &ClickEvent, _window, cx| this.apply_task_form(cx),
                            )),
                        )
                        .child(btn("add-subtask", "Add subtask").on_click(
                            cx.listener(|this, _: &ClickEvent, _window, cx| this.add_subtask(cx)),
                        ))
                        .child(
                            btn("delete-task", "Delete task")
                                .border_color(rgb(0xFCA5A5))
                                .text_color(rgb(0xB91C1C))
                                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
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
                .child(primary_btn("add-root-task", "+ Task").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.add_root_task(cx)),
                ))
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
                let click = cx.listener(move |this, _: &ClickEvent, _window, cx| {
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
                        |this, _: &ClickEvent, _window, cx| this.add_dependency_from_form(cx),
                    )))
                    .child(btn("update-link", "Update link").on_click(cx.listener(
                        |this, _: &ClickEvent, _window, cx| this.update_dependency_from_form(cx),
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

    fn render_resource_inspector(&self, cx: &mut Context<Self>) -> gpui::Div {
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
                            cx.listener(|this, _: &ClickEvent, _window, cx| {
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
                    primary_btn("add-resource-inspector", "+ Add resource").on_click(
                        cx.listener(|this, _: &ClickEvent, _window, cx| this.add_resource(cx)),
                    ),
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
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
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

    fn render_resource_list(&self, cx: &mut Context<Self>) -> gpui::Div {
        let resources = &self.document.project().resources;
        let count = resources.len();
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .bg(rgb(0xEEF2F7))
            .border_b_1()
            .border_color(rgb(0xD8DEE8))
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0x475569))
            .child(div().w(px(40.)).px(px(6.)).child("ID"))
            .child(div().w(px(140.)).px(px(6.)).child("RESOURCE"))
            .child(div().w(px(64.)).px(px(6.)).child("CAP"))
            .child(div().w(px(110.)).px(px(6.)).child("PEAK LOAD"));

        let body: gpui::AnyElement = if count == 0 {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .text_color(rgb(0x64748B))
                .p_4()
                .child("No resources yet. Add one to assign it to tasks.")
                .into_any_element()
        } else {
            div()
                .relative()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
                .child(
                    uniform_list(
                        "resource-rows",
                        count,
                        cx.processor(move |this, range: Range<usize>, _window, cx| {
                            let mut items = Vec::with_capacity(range.end - range.start);
                            for index in range {
                                let project = this.document.project();
                                let Some(resource) = project.resources.get(index) else {
                                    continue;
                                };
                                let id = resource.id;
                                let selected = this.selected_resource == Some(id);
                                let load = this.document.schedule().resource(id);
                                let peak = load
                                    .map(|load| format!("{}%", load.peak_units_percent))
                                    .unwrap_or_else(|| "—".to_owned());
                                let overallocated = load.is_some_and(|load| load.overallocated);
                                let name = resource.name.clone();
                                let capacity = format!("{}%", resource.max_units_percent);
                                let click =
                                    cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                        this.select_resource(id, cx);
                                    });
                                items.push(
                                    div()
                                        .id(("resource-row", index))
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
                                        .hover(|style| style.bg(rgb(0xEFF6FF)))
                                        .text_size(px(12.))
                                        .cursor_pointer()
                                        .on_click(click)
                                        .child(
                                            div().w(px(40.)).px(px(6.)).child(format!("{}", id.0)),
                                        )
                                        .child(
                                            div()
                                                .w(px(140.))
                                                .px(px(6.))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .child(name),
                                        )
                                        .child(div().w(px(64.)).px(px(6.)).child(capacity))
                                        .child(
                                            div()
                                                .w(px(110.))
                                                .px(px(6.))
                                                .text_color(if overallocated {
                                                    rgb(0xB91C1C)
                                                } else {
                                                    rgb(0x334155)
                                                })
                                                .font_weight(if overallocated {
                                                    FontWeight::BOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .child(format!(
                                                    "{}{}",
                                                    peak,
                                                    if overallocated { " !" } else { "" }
                                                )),
                                        ),
                                );
                            }
                            items
                        }),
                    )
                    .size_full()
                    .track_scroll(&self.resource_scroll),
                )
                .into_any_element()
        };

        div()
            .w(px(360.))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(0xFFFFFF))
            .border_r_1()
            .border_color(rgb(0xE2E8F0))
            .child(header)
            .child(body)
    }

    fn render_assignments(&self, cx: &mut Context<Self>) -> gpui::Div {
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
                    |this, _: &ClickEvent, _window, cx| this.add_assignment_from_form(cx),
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
            .border_color(rgb(0xD8DEE8))
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0x475569))
            .child(div().w(px(42.)).px(px(6.)).child("ID"))
            .child(div().w(px(100.)).px(px(6.)).child("TASK"))
            .child(div().w(px(150.)).px(px(6.)).child("RESOURCE"))
            .child(div().w(px(70.)).px(px(6.)).child("UNITS"))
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
                .relative()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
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
                                let click =
                                    cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                        this.select_assignment(id, cx);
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
                                        .hover(|style| style.bg(rgb(0xEFF6FF)))
                                        .text_size(px(12.))
                                        .cursor_pointer()
                                        .on_click(click)
                                        .child(
                                            div().w(px(42.)).px(px(6.)).child(format!("{}", id.0)),
                                        )
                                        .child(
                                            div()
                                                .w(px(100.))
                                                .px(px(6.))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .child(format!("{} · {}", task_id.0, task_name)),
                                        )
                                        .child(
                                            div()
                                                .w(px(150.))
                                                .px(px(6.))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .child(format!(
                                                    "{} · {}",
                                                    resource_id.0, resource_name
                                                )),
                                        )
                                        .child(
                                            div().w(px(70.)).px(px(6.)).child(format!("{units}%")),
                                        )
                                        .child(div().w(px(110.)).px(px(6.)).child(work)),
                                );
                            }
                            items
                        }),
                    )
                    .size_full()
                    .track_scroll(&self.assignment_scroll),
                )
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .bg(rgb(0xFFFFFF))
            .child(form)
            .child(header)
            .child(body)
    }

    fn render_status(&self) -> gpui::Div {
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

    fn render_main(&self, cx: &mut Context<Self>) -> gpui::Div {
        let content = match self.tab {
            Tab::Gantt => div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(self.render_task_table(cx))
                .child(self.render_gantt(cx)),
            Tab::Resources => div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(self.render_resource_list(cx))
                .child(self.render_assignments(cx)),
        };
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_hidden()
            .child(content)
            .child(self.render_inspector(cx))
    }
}

fn next_constraint(constraint: ConstraintType) -> ConstraintType {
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

fn build_gantt_data(
    project: &Project,
    schedule: &Schedule,
    selected_task: Option<TaskId>,
    pixels_per_day: f32,
    offset_days: f32,
) -> Rc<GanttData> {
    let rows = project.wbs_rows();
    let row_index: HashMap<TaskId, usize> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| (row.id, index))
        .collect();
    let origin_dt = project
        .start_date
        .and_hms_opt(0, 0, 0)
        .expect("midnight is valid");
    let mut bars = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        if let Some(task) = schedule.task(row.id) {
            bars.push(GanttBar {
                row: index,
                start_minute: (task.start - origin_dt).num_minutes() as f64,
                finish_minute: (task.finish - origin_dt).num_minutes() as f64,
                is_summary: task.is_summary,
                is_milestone: task.is_milestone,
                critical: task.critical,
            });
        }
    }
    let mut connectors = Vec::with_capacity(project.dependencies.len());
    for dependency in &project.dependencies {
        let (Some(&from_row), Some(&to_row)) = (
            row_index.get(&dependency.predecessor),
            row_index.get(&dependency.successor),
        ) else {
            continue;
        };
        let (Some(pred), Some(succ)) = (
            schedule.task(dependency.predecessor),
            schedule.task(dependency.successor),
        ) else {
            continue;
        };
        let (from, to) = match dependency.kind {
            DependencyType::FinishToStart => (pred.finish, succ.start),
            DependencyType::StartToStart => (pred.start, succ.start),
            DependencyType::FinishToFinish => (pred.finish, succ.finish),
            DependencyType::StartToFinish => (pred.start, succ.finish),
        };
        connectors.push(GanttConnector {
            from_row,
            from_minute: (from - origin_dt).num_minutes() as f64,
            to_row,
            to_minute: (to - origin_dt).num_minutes() as f64,
        });
    }
    let selected_row = selected_task.and_then(|id| row_index.get(&id).copied());
    Rc::new(GanttData {
        origin_date: project.start_date,
        pixels_per_day,
        offset_days,
        selected_row,
        bars,
        connectors,
    })
}

fn gantt_x_value(data: &GanttData, minute: f64) -> f32 {
    GANTT_LEFT_PAD + (minute as f32 / 1440.0 - data.offset_days) * data.pixels_per_day
}

fn paint_gantt(bounds: Bounds<gpui::Pixels>, scroll_y: f32, data: &GanttData, window: &mut Window) {
    let left = bounds.origin.x.as_f32();
    let top = bounds.origin.y.as_f32();
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    if width <= 0.0 || height <= 0.0 {
        return;
    }

    let ppd = data.pixels_per_day.max(1.0);
    let first_day = ((data.offset_days - GANTT_LEFT_PAD / ppd).floor() as i32 - 1).max(-3650);
    let last_day = ((data.offset_days + width / ppd).ceil() as i32 + 2).min(first_day + 2000);
    for day_index in first_day..=last_day {
        let date = data.origin_date + ChronoDuration::days(day_index as i64);
        let x = left + GANTT_LEFT_PAD + (day_index as f32 - data.offset_days) * ppd;
        let is_weekend = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
        if is_weekend {
            window.paint_quad(fill(
                Bounds::new(point(px(x), px(top)), size(px(ppd), px(height))),
                rgb(0xF1F5F9),
            ));
        }
        let line_color = if date.weekday() == Weekday::Mon {
            rgb(0xCBD5E1)
        } else {
            rgb(0xE2E8F0)
        };
        window.paint_quad(fill(
            Bounds::new(point(px(x), px(top)), size(px(1.0), px(height))),
            line_color,
        ));
    }

    let visible_first = ((-scroll_y) / ROW_HEIGHT).floor().max(0.0) as usize;
    let visible_last = ((-scroll_y + height) / ROW_HEIGHT).ceil().max(0.0) as usize + 1;

    if let Some(selected_row) = data.selected_row
        && selected_row >= visible_first
        && selected_row <= visible_last
    {
        let y = top + scroll_y + selected_row as f32 * ROW_HEIGHT;
        window.paint_quad(fill(
            Bounds::new(point(px(left), px(y)), size(px(width), px(ROW_HEIGHT))),
            rgb(0xEFF6FF),
        ));
    }

    for row in visible_first..=visible_last {
        let y = top + scroll_y + row as f32 * ROW_HEIGHT + ROW_HEIGHT;
        if y < top || y > top + height {
            continue;
        }
        window.paint_quad(fill(
            Bounds::new(point(px(left), px(y)), size(px(width), px(1.0))),
            rgb(0xF1F5F9),
        ));
    }

    // Dependency connectors behind the bars.
    for connector in &data.connectors {
        let y1 = top + scroll_y + (connector.from_row as f32 + 0.5) * ROW_HEIGHT;
        let y2 = top + scroll_y + (connector.to_row as f32 + 0.5) * ROW_HEIGHT;
        if (y1 < top - ROW_HEIGHT && y2 < top - ROW_HEIGHT)
            || (y1 > top + height + ROW_HEIGHT && y2 > top + height + ROW_HEIGHT)
        {
            continue;
        }
        let x1 = left + gantt_x_value(data, connector.from_minute);
        let x2 = left + gantt_x_value(data, connector.to_minute);
        let mid_x = if x2 >= x1 + 12.0 {
            x2 - 10.0
        } else {
            x1 + 12.0
        };
        let color = rgb(0x94A3B8);
        let h_line = |window: &mut Window, xa: f32, xb: f32, y: f32| {
            let (from, to) = if xa <= xb { (xa, xb) } else { (xb, xa) };
            if (to - from).abs() >= 0.5 {
                window.paint_quad(fill(
                    Bounds::new(point(px(from), px(y - 0.5)), size(px(to - from), px(1.0))),
                    color,
                ));
            }
        };
        h_line(window, x1, mid_x, y1);
        let (vfrom, vto) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
        if (vto - vfrom).abs() >= 0.5 {
            window.paint_quad(fill(
                Bounds::new(
                    point(px(mid_x - 0.5), px(vfrom)),
                    size(px(1.0), px(vto - vfrom)),
                ),
                color,
            ));
        }
        h_line(window, mid_x, x2, y2);
    }

    for bar in &data.bars {
        if bar.row < visible_first || bar.row > visible_last {
            continue;
        }
        let y_center = top + scroll_y + (bar.row as f32 + 0.5) * ROW_HEIGHT;
        if y_center < top - ROW_HEIGHT || y_center > top + height + ROW_HEIGHT {
            continue;
        }
        let x1 = left + gantt_x_value(data, bar.start_minute);
        let x2 = left + gantt_x_value(data, bar.finish_minute);

        if bar.is_milestone && !bar.is_summary {
            let cx = x1;
            let radius = 6.0;
            let mut builder = PathBuilder::fill();
            builder.add_polygon(
                &[
                    point(px(cx), px(y_center - radius)),
                    point(px(cx + radius), px(y_center)),
                    point(px(cx), px(y_center + radius)),
                    point(px(cx - radius), px(y_center)),
                ],
                true,
            );
            if let Ok(path) = builder.build() {
                let color = if bar.critical {
                    rgb(0xDC2626)
                } else {
                    rgb(0x7C3AED)
                };
                window.paint_path(path, color);
            }
            continue;
        }

        let bar_width = (x2 - x1).max(3.0);
        if bar.is_summary {
            let height = 7.0;
            let color = if bar.critical {
                rgb(0xDC2626)
            } else {
                rgb(0x475569)
            };
            window.paint_quad(fill(
                Bounds::new(
                    point(px(x1), px(y_center - height / 2.0)),
                    size(px(bar_width), px(height)),
                ),
                color,
            ));
            // Small summary end caps.
            window.paint_quad(fill(
                Bounds::new(point(px(x1), px(y_center - 6.0)), size(px(3.0), px(12.0))),
                color,
            ));
            window.paint_quad(fill(
                Bounds::new(
                    point(px(x2 - 3.0), px(y_center - 6.0)),
                    size(px(3.0), px(12.0)),
                ),
                color,
            ));
        } else {
            let height = 16.0;
            let color = if bar.critical {
                rgb(0xEF4444)
            } else {
                rgb(0x3B82F6)
            };
            window.paint_quad(fill(
                Bounds::new(
                    point(px(x1), px(y_center - height / 2.0)),
                    size(px(bar_width), px(height)),
                ),
                color,
            ));
        }
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match self.document.path() {
            Some(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "Untitled".to_owned()),
            None => "Untitled".to_owned(),
        };
        window.set_window_title(&format!(
            "{}{} — Open Stochogram",
            title,
            if self.document.is_dirty() { " *" } else { "" }
        ));
        div()
            .key_context("Main")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::action_undo))
            .on_action(cx.listener(Self::action_redo))
            .on_action(cx.listener(Self::action_save))
            .on_action(cx.listener(Self::action_new))
            .on_action(cx.listener(Self::action_open))
            .on_action(cx.listener(Self::action_select_prev))
            .on_action(cx.listener(Self::action_select_next))
            .on_action(cx.listener(Self::action_delete_selected))
            .on_action(cx.listener(Self::action_blur))
            .on_action(cx.listener(Self::action_zoom_in))
            .on_action(cx.listener(Self::action_zoom_out))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0xF8FAFC))
            .text_color(rgb(0x0F172A))
            .text_size(px(13.))
            .child(self.render_toolbar(cx))
            .child(self.render_tabs(cx))
            .child(self.render_main(cx))
            .child(self.render_status())
    }
}

fn run_app() {
    let initial_path = std::env::args().nth(1);
    application().run(move |cx: &mut App| {
        bind_text_input_keys(cx);
        cx.bind_keys([
            KeyBinding::new("cmd-z", UndoAction, Some("Main")),
            KeyBinding::new("cmd-shift-z", RedoAction, Some("Main")),
            KeyBinding::new("cmd-s", SaveAction, Some("Main")),
            KeyBinding::new("cmd-n", NewAction, Some("Main")),
            KeyBinding::new("cmd-o", OpenAction, Some("Main")),
            KeyBinding::new("up", SelectPrev, Some("Main")),
            KeyBinding::new("down", SelectNext, Some("Main")),
            KeyBinding::new("delete", DeleteSelected, Some("Main")),
            KeyBinding::new("cmd-backspace", DeleteSelected, Some("Main")),
            KeyBinding::new("escape", BlurInput, None),
            KeyBinding::new("cmd-=", ZoomIn, Some("Main")),
            KeyBinding::new("cmd--", ZoomOut, Some("Main")),
            KeyBinding::new("cmd-q", Quit, None),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());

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
                match Document::open(&path) {
                    Ok(document) => view.update(cx, |view, cx| {
                        view.load_document(document, cx);
                        view.path_input
                            .update(cx, |input, cx| input.set_content(path.clone(), cx));
                        view.set_ok(format!("Opened {path}"), cx);
                    }),
                    Err(error) => view.update(cx, |view, cx| {
                        view.set_error(format!("Open failed: {error}"), cx)
                    }),
                }
            }
            let focus_handle = view.read(cx).focus_handle.clone();
            window.focus(&focus_handle, cx);
            view
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

fn main() {
    run_app();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constraint_cycle_visits_every_type() {
        let mut current = ConstraintType::AsSoonAsPossible;
        let mut seen = Vec::new();
        for _ in 0..7 {
            seen.push(current);
            current = next_constraint(current);
        }
        assert_eq!(current, ConstraintType::AsSoonAsPossible);
        assert_eq!(seen.len(), 7);
    }

    #[test]
    fn date_and_number_parsers_report_clear_errors() {
        assert_eq!(
            parse_date("2026-01-05").unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()
        );
        assert!(parse_date("05.01.2026").is_err());
        assert_eq!(
            parse_datetime("2026-01-05 08:30").unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 5)
                .unwrap()
                .and_hms_opt(8, 30, 0)
                .unwrap()
        );
        assert_eq!(
            parse_datetime("2026-01-05").unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 5)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        );
        assert_eq!(parse_percent("75%").unwrap(), 75);
        assert!(parse_task_id("").is_err());
        assert_eq!(parse_optional_task_id("  ").unwrap(), None);
        assert_eq!(parse_optional_task_id("42").unwrap(), Some(TaskId(42)));
    }

    #[test]
    fn gantt_x_maps_dates_with_zoom_and_offset() {
        let data = GanttData {
            origin_date: NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(),
            pixels_per_day: 32.0,
            offset_days: 0.0,
            selected_row: None,
            bars: vec![],
            connectors: vec![],
        };
        assert_eq!(gantt_x_value(&data, 0.0), GANTT_LEFT_PAD);
        assert_eq!(gantt_x_value(&data, 1440.0), GANTT_LEFT_PAD + 32.0);
        let shifted = GanttData {
            offset_days: 2.0,
            ..data
        };
        assert_eq!(gantt_x_value(&shifted, 2.0 * 1440.0), GANTT_LEFT_PAD);
    }

    #[test]
    fn gantt_bar_building_maps_schedule_to_rows() {
        let mut document =
            Document::new("Gantt", NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()).unwrap();
        let first = document.add_task("A", 480, None).unwrap();
        let second = document.add_task("B", 480, None).unwrap();
        document
            .apply(Command::AddDependency {
                predecessor: first,
                successor: second,
                kind: DependencyType::FinishToStart,
                lag_minutes: 0,
            })
            .unwrap();

        let data = build_gantt_data(
            document.project(),
            document.schedule(),
            Some(second),
            32.0,
            0.0,
        );
        assert_eq!(
            data.origin_date,
            NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()
        );
        assert_eq!(data.selected_row, Some(1));
        assert_eq!(data.bars.len(), 2);
        assert_eq!((data.bars[0].row, data.bars[1].row), (0, 1));
        assert_eq!(data.bars[0].start_minute, 480.0);
        assert_eq!(data.bars[0].finish_minute, 1020.0);
        assert_eq!(data.bars[1].start_minute, 1920.0);
        assert_eq!(data.connectors.len(), 1);
        assert_eq!(
            (data.connectors[0].from_row, data.connectors[0].to_row),
            (0, 1)
        );
        assert_eq!(data.connectors[0].from_minute, 1020.0);
        assert_eq!(data.connectors[0].to_minute, 1920.0);
    }
}
