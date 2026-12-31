use std::path::PathBuf;

use app::Document;
use chrono::Local;
use domain::{
    AssignmentId, ConstraintType, DependencyId, DependencyType, ResourceId, ResourceKind, TaskId,
};
use gpui::{Context, ScrollHandle, UniformListScrollHandle, Window, point, px};

use crate::components::scrollbar::{ScrollbarDrag, ScrollbarGeometryStore};
use crate::components::text_input::TextInput;
use crate::components::widgets::field;
use crate::formatting::fmt_dt;
use crate::gantt::GanttScale;
use crate::recent;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Gantt,
    Resources,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelFocus {
    TaskTable,
    Gantt,
    ResourceList,
    Assignments,
    Inspector,
}

#[derive(Clone, Copy)]
pub(crate) enum SplitterKind {
    TaskTable,
    ResourceList,
    Inspector,
}

#[derive(Clone, Copy)]
pub(crate) struct SplitterDragStart {
    pub(crate) x: f32,
    pub(crate) width: f32,
    pub(crate) kind: SplitterKind,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum PendingAction {
    New,
    Open(PathBuf),
    Close,
}

pub(crate) struct AppView {
    pub(crate) document: Document,
    pub(crate) focus_handle: gpui::FocusHandle,
    pub(crate) tab: Tab,
    pub(crate) panel_focus: Option<PanelFocus>,
    pub(crate) show_inspector: bool,
    pub(crate) task_table_width: f32,
    pub(crate) resource_list_width: f32,
    pub(crate) inspector_width: f32,
    pub(crate) splitter_drag_start: Option<SplitterDragStart>,
    pub(crate) selected_task: Option<TaskId>,
    pub(crate) selected_resource: Option<ResourceId>,
    pub(crate) selected_dependency: Option<DependencyId>,
    pub(crate) selected_assignment: Option<AssignmentId>,
    pub(crate) status_message: String,
    pub(crate) status_error: bool,
    pub(crate) recent_projects: Vec<PathBuf>,
    pub(crate) show_recent: bool,
    pub(crate) pending_action: Option<PendingAction>,
    pub(crate) force_close: bool,
    pub(crate) constraint_type: ConstraintType,
    pub(crate) dep_kind: DependencyType,
    pub(crate) resource_kind: ResourceKind,
    pub(crate) gantt_scale: GanttScale,
    pub(crate) gantt_offset_days: f32,
    pub(crate) table_scroll: UniformListScrollHandle,
    pub(crate) resource_scroll: UniformListScrollHandle,
    pub(crate) assignment_scroll: UniformListScrollHandle,
    pub(crate) inspector_scroll: ScrollHandle,
    pub(crate) scrollbar_geometry: ScrollbarGeometryStore,
    pub(crate) scrollbar_drag: Option<ScrollbarDrag>,
    pub(crate) path_input: gpui::Entity<TextInput>,
    pub(crate) project_name_input: gpui::Entity<TextInput>,
    pub(crate) project_start_input: gpui::Entity<TextInput>,
    pub(crate) task_name_input: gpui::Entity<TextInput>,
    pub(crate) task_notes_input: gpui::Entity<TextInput>,
    pub(crate) task_duration_input: gpui::Entity<TextInput>,
    pub(crate) task_parent_input: gpui::Entity<TextInput>,
    pub(crate) task_constraint_date_input: gpui::Entity<TextInput>,
    pub(crate) dep_pred_input: gpui::Entity<TextInput>,
    pub(crate) dep_succ_input: gpui::Entity<TextInput>,
    pub(crate) dep_lag_input: gpui::Entity<TextInput>,
    pub(crate) resource_name_input: gpui::Entity<TextInput>,
    pub(crate) resource_capacity_input: gpui::Entity<TextInput>,
    pub(crate) assignment_task_input: gpui::Entity<TextInput>,
    pub(crate) assignment_units_input: gpui::Entity<TextInput>,
}

impl AppView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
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
            panel_focus: None,
            show_inspector: true,
            task_table_width: 580.0,
            resource_list_width: 360.0,
            inspector_width: 340.0,
            splitter_drag_start: None,
            selected_task: None,
            selected_resource: None,
            selected_dependency: None,
            selected_assignment: None,
            status_message: "New project — add tasks, or open a project file.".to_owned(),
            status_error: false,
            recent_projects: recent::load(),
            show_recent: false,
            pending_action: None,
            force_close: false,
            constraint_type: ConstraintType::AsSoonAsPossible,
            dep_kind: DependencyType::FinishToStart,
            resource_kind: ResourceKind::Work,
            gantt_scale: GanttScale::WeeksDays,
            gantt_offset_days: 0.0,
            table_scroll: UniformListScrollHandle::new(),
            resource_scroll: UniformListScrollHandle::new(),
            assignment_scroll: UniformListScrollHandle::new(),
            inspector_scroll: ScrollHandle::new(),
            scrollbar_geometry: ScrollbarGeometryStore::new(),
            scrollbar_drag: None,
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

    pub(crate) fn set_ok(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.status_message = message.into();
        self.status_error = false;
        cx.notify();
    }

    pub(crate) fn set_error(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.status_message = message.into();
        self.status_error = true;
        cx.notify();
    }

    pub(crate) fn load_document(&mut self, document: Document, cx: &mut Context<Self>) {
        self.document = document;
        self.pending_action = None;
        self.force_close = false;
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
        self.resource_scroll
            .0
            .borrow()
            .base_handle
            .set_offset(point(px(0.), px(0.)));
        self.assignment_scroll
            .0
            .borrow()
            .base_handle
            .set_offset(point(px(0.), px(0.)));
        self.inspector_scroll.set_offset(point(px(0.), px(0.)));
        self.scrollbar_drag = None;
    }

    pub(crate) fn select_task(&mut self, id: TaskId, cx: &mut Context<Self>) {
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

    pub(crate) fn clear_task_selection(&mut self, cx: &mut Context<Self>) {
        if self.selected_task.is_none() {
            return;
        }
        self.selected_task = None;
        self.constraint_type = ConstraintType::AsSoonAsPossible;
        for input in [
            &self.task_name_input,
            &self.task_notes_input,
            &self.task_duration_input,
            &self.task_parent_input,
            &self.task_constraint_date_input,
        ] {
            input.update(cx, |input, cx| input.set_content("", cx));
        }
        cx.notify();
    }

    pub(crate) fn clear_resource_selection(&mut self, cx: &mut Context<Self>) {
        if self.selected_resource.is_none() && self.selected_assignment.is_none() {
            return;
        }
        self.selected_resource = None;
        self.selected_assignment = None;
        self.resource_name_input
            .update(cx, |input, cx| input.set_content("", cx));
        self.resource_capacity_input
            .update(cx, |input, cx| input.set_content("100", cx));
        self.assignment_task_input
            .update(cx, |input, cx| input.set_content("", cx));
        self.assignment_units_input
            .update(cx, |input, cx| input.set_content("100", cx));
        cx.notify();
    }

    pub(crate) fn clear_assignment_selection(&mut self, cx: &mut Context<Self>) {
        if self.selected_assignment.is_none() {
            return;
        }
        self.selected_assignment = None;
        cx.notify();
    }

    pub(crate) fn fill_resource_fields(&mut self, id: ResourceId, cx: &mut Context<Self>) {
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

    pub(crate) fn select_resource(&mut self, id: ResourceId, cx: &mut Context<Self>) {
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

    pub(crate) fn select_dependency(&mut self, id: DependencyId, cx: &mut Context<Self>) {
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

    pub(crate) fn select_assignment(&mut self, id: AssignmentId, cx: &mut Context<Self>) {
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

    pub(crate) fn sync_selection_after_history(&mut self, cx: &mut Context<Self>) {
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

    pub(crate) fn undo(&mut self, cx: &mut Context<Self>) {
        match self.document.undo() {
            Ok(()) => {
                self.sync_selection_after_history(cx);
                self.set_ok("Undo.", cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn redo(&mut self, cx: &mut Context<Self>) {
        match self.document.redo() {
            Ok(()) => {
                self.sync_selection_after_history(cx);
                self.set_ok("Redo.", cx);
            }
            Err(error) => self.set_error(error.to_string(), cx),
        }
    }

    pub(crate) fn select_relative_row(&mut self, delta: isize, cx: &mut Context<Self>) {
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

    pub(crate) fn any_input_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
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
}
