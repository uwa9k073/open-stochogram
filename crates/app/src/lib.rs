//! Application state, commands and use-cases for Open Stochogram.
//!
//! [`Document`] owns the editable project, its cached schedule, the undo/redo
//! history and the last-saved snapshot used to compute the dirty flag. Every
//! command is applied to a copy which is validated and scheduled before it can
//! become the new document state.

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use domain::{
    AssignmentId, CalendarId, ConstraintType, DependencyId, DependencyType, Project, Resource,
    ResourceId, ResourceKind, Task, TaskId, ValidationErrors,
};
use formats::{FormatError, load, save_atomic};
use scheduler::{Schedule, ScheduleError, schedule};
use thiserror::Error;

/// Errors returned by document operations.
#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Format(#[from] FormatError),

    #[error("cannot calculate schedule: {0}")]
    Schedule(#[from] ScheduleError),

    #[error("project data is invalid: {0}")]
    Validation(#[from] ValidationErrors),

    #[error("the document has no file path yet; choose a path before saving")]
    NoPath,

    #[error("task {0} does not exist")]
    TaskNotFound(TaskId),

    #[error("resource {0} does not exist")]
    ResourceIdNotFound(ResourceId),

    #[error("dependency {0} does not exist")]
    DependencyNotFound(DependencyId),

    #[error("assignment {0} does not exist")]
    AssignmentNotFound(AssignmentId),

    #[error("nothing to undo")]
    NothingToUndo,

    #[error("nothing to redo")]
    NothingToRedo,

    #[error("invalid input: {0}")]
    InvalidInput(String),
}

/// Full editable fields of a task. `UpdateTask` replaces these fields atomically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEdit {
    pub name: String,
    pub notes: String,
    pub parent: Option<TaskId>,
    pub duration_minutes: Option<i64>,
    pub constraint_type: ConstraintType,
    pub constraint_date: Option<chrono::NaiveDateTime>,
    pub calendar_id: Option<CalendarId>,
}

impl TaskEdit {
    pub fn from_task(task: &Task) -> Self {
        Self {
            name: task.name.clone(),
            notes: task.notes.clone(),
            parent: task.parent,
            duration_minutes: task.duration_minutes,
            constraint_type: task.constraint_type,
            constraint_date: task.constraint_date,
            calendar_id: task.calendar_id,
        }
    }
}

/// Full editable fields of a resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceEdit {
    pub name: String,
    pub kind: ResourceKind,
    pub max_units_percent: u32,
    pub calendar_id: Option<CalendarId>,
}

impl ResourceEdit {
    pub fn from_resource(resource: &Resource) -> Self {
        Self {
            name: resource.name.clone(),
            kind: resource.kind,
            max_units_percent: resource.max_units_percent,
            calendar_id: resource.calendar_id,
        }
    }
}

/// One undoable editing command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    SetProjectName(String),
    SetProjectStartDate(NaiveDate),
    AddTask {
        name: String,
        duration_minutes: i64,
        parent: Option<TaskId>,
    },
    UpdateTask {
        id: TaskId,
        edit: TaskEdit,
    },
    DeleteTask {
        id: TaskId,
    },
    AddDependency {
        predecessor: TaskId,
        successor: TaskId,
        kind: DependencyType,
        lag_minutes: i64,
    },
    UpdateDependency {
        id: DependencyId,
        kind: DependencyType,
        lag_minutes: i64,
    },
    DeleteDependency {
        id: DependencyId,
    },
    AddResource {
        name: String,
        kind: ResourceKind,
        max_units_percent: u32,
        calendar_id: Option<CalendarId>,
    },
    UpdateResource {
        id: ResourceId,
        edit: ResourceEdit,
    },
    DeleteResource {
        id: ResourceId,
    },
    AddAssignment {
        task_id: TaskId,
        resource_id: ResourceId,
        units_percent: u32,
    },
    UpdateAssignment {
        id: AssignmentId,
        units_percent: u32,
    },
    DeleteAssignment {
        id: AssignmentId,
    },
}

/// Identifier of an entity created by a command, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandResult {
    None,
    TaskCreated(TaskId),
    DependencyCreated(DependencyId),
    ResourceCreated(ResourceId),
    AssignmentCreated(AssignmentId),
}

/// An open project document with history and cached schedule.
#[derive(Debug, Clone)]
pub struct Document {
    project: Project,
    schedule: Schedule,
    path: Option<PathBuf>,
    saved_snapshot: Option<Project>,
    undo_stack: Vec<Project>,
    redo_stack: Vec<Project>,
}

impl Document {
    /// Creates a new empty project. It is considered dirty until saved.
    pub fn new(name: impl Into<String>, start_date: NaiveDate) -> Result<Self, AppError> {
        let project = Project::new(name, start_date);
        let schedule = schedule(&project)?;
        Ok(Self {
            project,
            schedule,
            path: None,
            saved_snapshot: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        })
    }

    /// Creates a document from an in-memory project, validating and scheduling it.
    pub fn from_project(project: Project) -> Result<Self, AppError> {
        let schedule = schedule(&project)?;
        Ok(Self {
            project,
            schedule,
            path: None,
            saved_snapshot: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        })
    }

    /// Opens a supported project file and calculates its schedule.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let path = path.as_ref();
        let project = load(path)?;
        let schedule = schedule(&project)?;
        Ok(Self {
            saved_snapshot: Some(project.clone()),
            project,
            schedule,
            path: Some(path.to_path_buf()),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        })
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// True when the project differs from the last successfully saved snapshot,
    /// or has never been saved.
    pub fn is_dirty(&self) -> bool {
        self.saved_snapshot.as_ref() != Some(&self.project)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    /// Saves to the document's current path, failing if it has none.
    pub fn save(&mut self) -> Result<(), AppError> {
        let path = self.path.clone().ok_or(AppError::NoPath)?;
        self.save_as(path)
    }

    /// Saves atomically to `path`; the document path becomes `path` on success.
    ///
    /// The destination extension selects the format: `.stochogram` / `.json`,
    /// `.yaml` / `.yml`, or MS Project XML `.xml`.
    pub fn save_as(&mut self, path: impl AsRef<Path>) -> Result<(), AppError> {
        let path = path.as_ref().to_path_buf();
        save_atomic(&path, &self.project)?;
        self.saved_snapshot = Some(self.project.clone());
        self.path = Some(path);
        Ok(())
    }

    /// Applies a command to a candidate copy. On error nothing changes and no
    /// history entry is created.
    pub fn apply(&mut self, command: Command) -> Result<CommandResult, AppError> {
        let mut candidate = self.project.clone();
        let result = apply_to_project(&mut candidate, command)?;
        domain::validate(&candidate)?;
        let candidate_schedule = schedule(&candidate)?;

        let previous = std::mem::replace(&mut self.project, candidate);
        self.undo_stack.push(previous);
        self.redo_stack.clear();
        self.schedule = candidate_schedule;
        Ok(result)
    }

    /// Reverts the last applied command.
    pub fn undo(&mut self) -> Result<(), AppError> {
        let previous = self.undo_stack.pop().ok_or(AppError::NothingToUndo)?;
        let current = std::mem::replace(&mut self.project, previous);
        let new_schedule = schedule(&self.project)?;
        self.redo_stack.push(current);
        self.schedule = new_schedule;
        Ok(())
    }

    /// Re-applies the most recently undone command.
    pub fn redo(&mut self) -> Result<(), AppError> {
        let next = self.redo_stack.pop().ok_or(AppError::NothingToRedo)?;
        let current = std::mem::replace(&mut self.project, next);
        let new_schedule = schedule(&self.project)?;
        self.undo_stack.push(current);
        self.schedule = new_schedule;
        Ok(())
    }

    /// Adds a work-calendar resource with the standard capacity and returns its id.
    pub fn add_default_work_resource(
        &mut self,
        name: impl Into<String>,
    ) -> Result<ResourceId, AppError> {
        let result = self.apply(Command::AddResource {
            name: name.into(),
            kind: ResourceKind::Work,
            max_units_percent: 100,
            calendar_id: None,
        })?;
        match result {
            CommandResult::ResourceCreated(id) => Ok(id),
            _ => unreachable!("AddResource always returns its id"),
        }
    }

    /// Adds a leaf task under `parent`, returning its id.
    pub fn add_task(
        &mut self,
        name: impl Into<String>,
        duration_minutes: i64,
        parent: Option<TaskId>,
    ) -> Result<TaskId, AppError> {
        let result = self.apply(Command::AddTask {
            name: name.into(),
            duration_minutes,
            parent,
        })?;
        match result {
            CommandResult::TaskCreated(id) => Ok(id),
            _ => unreachable!("AddTask always returns its id"),
        }
    }
}

fn apply_to_project(project: &mut Project, command: Command) -> Result<CommandResult, AppError> {
    match command {
        Command::SetProjectName(name) => {
            project.name = name;
            Ok(CommandResult::None)
        }
        Command::SetProjectStartDate(date) => {
            project.start_date = date;
            Ok(CommandResult::None)
        }
        Command::AddTask {
            name,
            duration_minutes,
            parent,
        } => {
            if let Some(parent_id) = parent {
                if project.task(parent_id).is_none() {
                    return Err(AppError::TaskNotFound(parent_id));
                }
                if project.calendar_id.0 == 0 {
                    return Err(AppError::InvalidInput("invalid project calendar".into()));
                }
            }
            let id = project.next_task_id();
            let mut task = Task::new(id, name, duration_minutes);
            task.parent = parent;
            project.tasks.push(task);
            if let Some(parent_id) = parent
                && let Some(parent_task) = project.task_mut(parent_id)
            {
                parent_task.duration_minutes = None;
            }
            Ok(CommandResult::TaskCreated(id))
        }
        Command::UpdateTask { id, edit } => {
            let old_parent = project.task(id).ok_or(AppError::TaskNotFound(id))?.parent;
            let task = project.task_mut(id).ok_or(AppError::TaskNotFound(id))?;
            task.name = edit.name;
            task.notes = edit.notes;
            task.parent = edit.parent;
            task.duration_minutes = edit.duration_minutes;
            task.constraint_type = edit.constraint_type;
            task.constraint_date = edit.constraint_date;
            task.calendar_id = edit.calendar_id;
            if old_parent != edit.parent {
                normalize_summary_flag(project, old_parent);
                normalize_summary_flag(project, edit.parent);
            }
            Ok(CommandResult::None)
        }
        Command::DeleteTask { id } => {
            let task = project.task(id).ok_or(AppError::TaskNotFound(id))?;
            let parent = task.parent;
            let mut to_delete = vec![id];
            to_delete.extend(project.descendants(id));
            let deleted: std::collections::HashSet<TaskId> = to_delete.into_iter().collect();
            project.tasks.retain(|task| !deleted.contains(&task.id));
            project.dependencies.retain(|dep| {
                !deleted.contains(&dep.predecessor) && !deleted.contains(&dep.successor)
            });
            project
                .assignments
                .retain(|assignment| !deleted.contains(&assignment.task_id));
            normalize_summary_flag(project, parent);
            Ok(CommandResult::None)
        }
        Command::AddDependency {
            predecessor,
            successor,
            kind,
            lag_minutes,
        } => {
            if project.task(predecessor).is_none() {
                return Err(AppError::TaskNotFound(predecessor));
            }
            if project.task(successor).is_none() {
                return Err(AppError::TaskNotFound(successor));
            }
            let id = project.next_dependency_id();
            project.dependencies.push(domain::Dependency::new(
                id,
                predecessor,
                successor,
                kind,
                lag_minutes,
            ));
            // Summary links are rejected by the scheduler during candidate validation.
            Ok(CommandResult::DependencyCreated(id))
        }
        Command::UpdateDependency {
            id,
            kind,
            lag_minutes,
        } => {
            let dependency = project
                .dependencies
                .iter_mut()
                .find(|dependency| dependency.id == id)
                .ok_or(AppError::DependencyNotFound(id))?;
            dependency.kind = kind;
            dependency.lag_minutes = lag_minutes;
            Ok(CommandResult::None)
        }
        Command::DeleteDependency { id } => {
            let before = project.dependencies.len();
            project
                .dependencies
                .retain(|dependency| dependency.id != id);
            if project.dependencies.len() == before {
                return Err(AppError::DependencyNotFound(id));
            }
            Ok(CommandResult::None)
        }
        Command::AddResource {
            name,
            kind,
            max_units_percent,
            calendar_id,
        } => {
            let id = project.next_resource_id();
            project.resources.push(Resource {
                id,
                name,
                kind,
                max_units_percent,
                calendar_id,
            });
            Ok(CommandResult::ResourceCreated(id))
        }
        Command::UpdateResource { id, edit } => {
            let resource = project
                .resource_mut(id)
                .ok_or(AppError::ResourceIdNotFound(id))?;
            resource.name = edit.name;
            resource.kind = edit.kind;
            resource.max_units_percent = edit.max_units_percent;
            resource.calendar_id = edit.calendar_id;
            Ok(CommandResult::None)
        }
        Command::DeleteResource { id } => {
            let before = project.resources.len();
            project.resources.retain(|resource| resource.id != id);
            if project.resources.len() == before {
                return Err(AppError::ResourceIdNotFound(id));
            }
            project
                .assignments
                .retain(|assignment| assignment.resource_id != id);
            Ok(CommandResult::None)
        }
        Command::AddAssignment {
            task_id,
            resource_id,
            units_percent,
        } => {
            if project.task(task_id).is_none() {
                return Err(AppError::TaskNotFound(task_id));
            }
            if project.resource(resource_id).is_none() {
                return Err(AppError::ResourceIdNotFound(resource_id));
            }
            let id = project.next_assignment_id();
            project.assignments.push(domain::Assignment {
                id,
                task_id,
                resource_id,
                units_percent,
            });
            Ok(CommandResult::AssignmentCreated(id))
        }
        Command::UpdateAssignment { id, units_percent } => {
            let assignment = project
                .assignments
                .iter_mut()
                .find(|assignment| assignment.id == id)
                .ok_or(AppError::AssignmentNotFound(id))?;
            assignment.units_percent = units_percent;
            Ok(CommandResult::None)
        }
        Command::DeleteAssignment { id } => {
            let before = project.assignments.len();
            project.assignments.retain(|assignment| assignment.id != id);
            if project.assignments.len() == before {
                return Err(AppError::AssignmentNotFound(id));
            }
            Ok(CommandResult::None)
        }
    }
}

/// Keeps the "summary tasks have no explicit duration, leaves have one" invariant
/// after structural edits such as adding, deleting or moving tasks.
fn normalize_summary_flag(project: &mut Project, task_id: Option<TaskId>) {
    let Some(task_id) = task_id else {
        return;
    };
    let has_children = project.has_children(task_id);
    if let Some(task) = project.task_mut(task_id) {
        if has_children {
            task.duration_minutes = None;
        } else if task.duration_minutes.is_none() {
            task.duration_minutes = Some(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn document_with_tasks() -> Document {
        let mut doc = Document::new("App test", date(2026, 1, 5)).unwrap();
        let a = doc.add_task("A", 480, None).unwrap();
        let b = doc.add_task("B", 480, None).unwrap();
        doc.apply(Command::AddDependency {
            predecessor: a,
            successor: b,
            kind: DependencyType::FinishToStart,
            lag_minutes: 0,
        })
        .unwrap();
        doc
    }

    #[test]
    fn new_document_is_dirty_until_saved() {
        let doc = Document::new("New", date(2026, 1, 5)).unwrap();
        assert!(doc.is_dirty());
        assert_eq!(doc.schedule().tasks.len(), 0);
    }

    #[test]
    fn command_changes_schedule_and_marks_dirty() {
        let mut doc = Document::new("New", date(2026, 1, 5)).unwrap();
        let task = doc.add_task("A", 480, None).unwrap();
        let schedule = doc.schedule().task(task).unwrap();
        assert_eq!(schedule.finish.to_string(), "2026-01-05 17:00:00");
        assert!(doc.can_undo());
        assert!(!doc.can_redo());
    }

    #[test]
    fn undo_redo_restores_project_and_schedule() {
        let mut doc = document_with_tasks();
        let b_schedule = doc.schedule().tasks[&TaskId(2)].clone();
        let before = doc.project().clone();

        doc.apply(Command::UpdateDependency {
            id: DependencyId(1),
            kind: DependencyType::FinishToStart,
            lag_minutes: 480,
        })
        .unwrap();
        assert_ne!(doc.schedule().tasks[&TaskId(2)], b_schedule);

        doc.undo().unwrap();
        assert_eq!(doc.project(), &before);
        assert_eq!(doc.schedule().tasks[&TaskId(2)], b_schedule);
        assert!(doc.can_redo());

        doc.redo().unwrap();
        assert_eq!(
            doc.schedule().tasks[&TaskId(2)].start.to_string(),
            "2026-01-07 08:00:00"
        );
    }

    #[test]
    fn failed_command_leaves_state_and_history_untouched() {
        let mut doc = document_with_tasks();
        let before = doc.project().clone();
        let undo_len = doc.undo_len();

        let mut edit = TaskEdit::from_task(doc.project().task(TaskId(1)).unwrap());
        edit.constraint_type = ConstraintType::MustStartOn;
        edit.constraint_date = Some(date(2026, 1, 5).and_hms_opt(12, 30, 0).unwrap());
        let error = doc
            .apply(Command::UpdateTask {
                id: TaskId(1),
                edit,
            })
            .unwrap_err();
        assert!(matches!(error, AppError::Schedule(_)));
        assert_eq!(doc.project(), &before);
        assert_eq!(doc.undo_len(), undo_len);

        // A cycle is also rejected without changing state.
        let error = doc
            .apply(Command::AddDependency {
                predecessor: TaskId(2),
                successor: TaskId(1),
                kind: DependencyType::FinishToStart,
                lag_minutes: 0,
            })
            .unwrap_err();
        assert!(matches!(error, AppError::Schedule(ScheduleError::Cycle(_))));
        assert_eq!(doc.project(), &before);
    }

    #[test]
    fn adding_child_converts_parent_to_summary_and_delete_restores_leaf() {
        let mut doc = Document::new("Tree", date(2026, 1, 5)).unwrap();
        let parent = doc.add_task("Parent", 480, None).unwrap();
        let child = doc.add_task("Child", 960, Some(parent)).unwrap();
        assert_eq!(doc.project().task(parent).unwrap().duration_minutes, None);
        assert!(doc.schedule().task(parent).unwrap().is_summary);
        assert_eq!(doc.project().task(child).unwrap().parent, Some(parent));

        doc.apply(Command::DeleteTask { id: child }).unwrap();
        assert_eq!(
            doc.project().task(parent).unwrap().duration_minutes,
            Some(0)
        );
    }

    #[test]
    fn deleting_task_cascades_to_descendants_dependencies_and_assignments() {
        let mut doc = Document::new("Delete", date(2026, 1, 5)).unwrap();
        let parent = doc.add_task("Parent", 480, None).unwrap();
        let child = doc.add_task("Child", 480, Some(parent)).unwrap();
        let other = doc.add_task("Other", 480, None).unwrap();
        let resource = doc.add_default_work_resource("Alice").unwrap();
        doc.apply(Command::AddAssignment {
            task_id: child,
            resource_id: resource,
            units_percent: 50,
        })
        .unwrap();
        doc.apply(Command::AddDependency {
            predecessor: child,
            successor: other,
            kind: DependencyType::FinishToStart,
            lag_minutes: 0,
        })
        .unwrap();

        doc.apply(Command::DeleteTask { id: parent }).unwrap();
        assert_eq!(doc.project().tasks.len(), 1);
        assert_eq!(doc.project().tasks[0].id, other);
        assert!(doc.project().dependencies.is_empty());
        assert!(doc.project().assignments.is_empty());
    }

    #[test]
    fn open_edit_save_reopen_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plan.stochogram");
        let mut doc = Document::new("Plan", date(2026, 1, 5)).unwrap();
        let a = doc.add_task("Design", 960, None).unwrap();
        let b = doc.add_task("Build", 1440, None).unwrap();
        doc.apply(Command::AddDependency {
            predecessor: a,
            successor: b,
            kind: DependencyType::FinishToStart,
            lag_minutes: 0,
        })
        .unwrap();
        let resource = doc.add_default_work_resource("Alice").unwrap();
        doc.apply(Command::AddAssignment {
            task_id: b,
            resource_id: resource,
            units_percent: 75,
        })
        .unwrap();
        doc.save_as(&path).unwrap();
        assert!(!doc.is_dirty());
        assert_eq!(doc.path(), Some(path.as_path()));

        let mut reopened = Document::open(&path).unwrap();
        assert!(!reopened.is_dirty());
        assert_eq!(reopened.project(), doc.project());
        assert_eq!(reopened.schedule(), doc.schedule());

        reopened
            .apply(Command::SetProjectName("Plan v2".into()))
            .unwrap();
        reopened
            .apply(Command::UpdateAssignment {
                id: AssignmentId(1),
                units_percent: 50,
            })
            .unwrap();
        reopened.save().unwrap();
        assert!(!reopened.is_dirty());

        let third = Document::open(&path).unwrap();
        assert_eq!(third.project().name, "Plan v2");
        assert_eq!(third.project().assignments[0].units_percent, 50);
        assert_eq!(
            third.schedule().tasks[&TaskId(2)].finish,
            reopened.schedule().tasks[&TaskId(2)].finish
        );
    }

    #[test]
    fn failed_save_keeps_document_dirty_and_old_file_intact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plan.stochogram");
        let mut doc = Document::new("Plan", date(2026, 1, 5)).unwrap();
        doc.add_task("A", 480, None).unwrap();
        doc.save_as(&path).unwrap();
        let saved_bytes = fs::read(&path).unwrap();

        doc.add_task("B", 480, None).unwrap();
        assert!(doc.is_dirty());

        // Saving to an unsupported extension fails before touching files.
        let bad = dir.path().join("plan.mpp");
        let error = doc.save_as(&bad).unwrap_err();
        assert!(matches!(error, AppError::Format(_)));
        assert_eq!(fs::read(&path).unwrap(), saved_bytes);
        assert!(doc.is_dirty());
        assert_eq!(doc.path(), Some(path.as_path()));
    }

    #[test]
    fn saving_without_path_fails() {
        let mut doc = Document::new("Plan", date(2026, 1, 5)).unwrap();
        assert!(matches!(doc.save().unwrap_err(), AppError::NoPath));
    }

    #[test]
    fn schedule_cache_updates_on_every_accepted_change() {
        let mut doc = document_with_tasks();
        assert_eq!(
            doc.schedule().tasks[&TaskId(2)].start.to_string(),
            "2026-01-06 08:00:00"
        );
        doc.apply(Command::UpdateTask {
            id: TaskId(1),
            edit: TaskEdit {
                name: "A".into(),
                notes: String::new(),
                parent: None,
                duration_minutes: Some(960),
                constraint_type: ConstraintType::AsSoonAsPossible,
                constraint_date: None,
                calendar_id: None,
            },
        })
        .unwrap();
        assert_eq!(
            doc.schedule().tasks[&TaskId(2)].start.to_string(),
            "2026-01-07 08:00:00"
        );
    }

    #[test]
    fn deleting_assigned_resource_removes_assignments() {
        let mut doc = Document::new("Resources", date(2026, 1, 5)).unwrap();
        let task = doc.add_task("A", 480, None).unwrap();
        let resource = doc.add_default_work_resource("Alice").unwrap();
        doc.apply(Command::AddAssignment {
            task_id: task,
            resource_id: resource,
            units_percent: 100,
        })
        .unwrap();
        doc.apply(Command::DeleteResource { id: resource }).unwrap();
        assert!(doc.project().resources.is_empty());
        assert!(doc.project().assignments.is_empty());
    }

    #[test]
    fn validation_errors_are_surfaced() {
        let mut doc = Document::new("Plan", date(2026, 1, 5)).unwrap();
        doc.add_task("A", 480, None).unwrap();
        let error = doc.apply(Command::SetProjectName("  ".into())).unwrap_err();
        assert!(matches!(error, AppError::Validation(_)));
        assert_eq!(doc.project().name, "Plan");
    }

    #[test]
    fn open_and_save_supported_formats_dispatch_by_extension() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = document_with_tasks();
        let resource = doc.add_default_work_resource("Alice").unwrap();
        doc.apply(Command::AddAssignment {
            task_id: TaskId(1),
            resource_id: resource,
            units_percent: 50,
        })
        .unwrap();
        for name in ["plan.json", "plan.yaml", "plan.yml", "plan.xml"] {
            let path = dir.path().join(name);
            doc.save_as(&path).unwrap();
            assert!(!doc.is_dirty());
            assert_eq!(doc.path(), Some(path.as_path()));
            let reopened = Document::open(&path).unwrap();
            assert_eq!(reopened.project(), doc.project(), "mismatch for {name}");
            assert_eq!(reopened.schedule(), doc.schedule());
        }
    }

    #[test]
    fn legacy_mpp_open_fails_without_modifying_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.mpp");
        fs::write(&path, b"not touched").unwrap();
        let error = Document::open(&path).unwrap_err();
        assert!(matches!(error, AppError::Format(_)));
        assert!(error.to_string().contains(".mpp"));
        assert_eq!(fs::read(&path).unwrap(), b"not touched");
    }
}
