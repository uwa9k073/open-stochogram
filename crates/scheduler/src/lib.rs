//! Deterministic scheduling engine for Open Stochogram.
//!
//! Scheduling is a pure function of [`domain::Project`]: it has no UI, file-system or
//! clock dependencies. The engine implements forward scheduling with four dependency
//! types, working-minute lags, seven date constraint types, summary roll-up, resource
//! load checks and a single-calendar critical-path pass.

mod engine;
mod work_calendar;

use std::collections::BTreeMap;

use chrono::NaiveDateTime;
use domain::{AssignmentId, DependencyId, ResourceId, TaskId, ValidationErrors};
use thiserror::Error;

pub use work_calendar::WorkCalendar;

/// Result of scheduling a project.
#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    /// First working start on the project start date in the project calendar.
    pub project_start: NaiveDateTime,
    /// Latest leaf task finish, or `None` when the project has no leaf tasks.
    pub project_finish: Option<NaiveDateTime>,
    /// Scheduled dates and roll-ups for every task.
    pub tasks: BTreeMap<TaskId, TaskSchedule>,
    /// Time-phased load summary for every resource.
    pub resources: BTreeMap<ResourceId, ResourceLoad>,
    /// Work contributed by each assignment.
    pub assignments: BTreeMap<AssignmentId, AssignmentSchedule>,
    /// Critical leaf tasks in WBS order.
    pub critical_path: Vec<TaskId>,
    /// True when every leaf uses the project calendar, so total float is meaningful
    /// under this engine's single-calendar backward pass.
    pub cpm_available: bool,
}

impl Schedule {
    pub fn task(&self, id: TaskId) -> Option<&TaskSchedule> {
        self.tasks.get(&id)
    }

    pub fn resource(&self, id: ResourceId) -> Option<&ResourceLoad> {
        self.resources.get(&id)
    }
}

/// Scheduled dates and calculated values of one task.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskSchedule {
    pub task_id: TaskId,
    pub start: NaiveDateTime,
    pub finish: NaiveDateTime,
    /// Leaf duration in working minutes. Summary duration spans first start to last finish.
    pub duration_minutes: i64,
    pub work_minutes: i64,
    pub outline_level: usize,
    pub is_summary: bool,
    pub is_milestone: bool,
    /// Working minutes a task can slip without delaying project finish.
    /// `None` when the critical-path pass is unavailable.
    pub total_float_minutes: Option<i64>,
    /// Zero total float. Summary tasks are critical when any descendant is critical.
    pub critical: bool,
}

/// Peak and average allocation of a resource.
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceLoad {
    pub resource_id: ResourceId,
    pub peak_units_percent: u32,
    pub average_units_percent: f64,
    /// Sum of assignment-minutes over task working periods.
    pub allocated_minutes: i64,
    /// Assignment-minutes falling outside the resource's own working calendar.
    pub unavailable_minutes: i64,
    /// True when peak demand exceeds capacity or work is assigned while unavailable.
    pub overallocated: bool,
}

/// Calculated work for one assignment. Work is rounded down to whole minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssignmentSchedule {
    pub assignment_id: AssignmentId,
    pub task_id: TaskId,
    pub resource_id: ResourceId,
    pub work_minutes: i64,
}

/// Errors that prevent a schedule from being calculated.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ScheduleError {
    #[error("invalid project: {0}")]
    InvalidModel(#[from] ValidationErrors),

    #[error(
        "dependency {dependency} references summary task {task}; summary dependencies are not supported"
    )]
    SummaryDependency {
        dependency: DependencyId,
        task: TaskId,
    },

    #[error(
        "assignment {assignment} targets summary task {task}; assign resources to leaf tasks instead"
    )]
    SummaryAssignment {
        assignment: AssignmentId,
        task: TaskId,
    },

    #[error("dependency cycle detected: {0}")]
    Cycle(String),

    #[error("task {task}: must start on {required}, which is not a valid working start")]
    MustStartNotExact {
        task: TaskId,
        required: NaiveDateTime,
    },

    #[error(
        "task {task}: must start on {required}, but its dependencies and project start require {earliest} or later"
    )]
    MustStartConflict {
        task: TaskId,
        required: NaiveDateTime,
        earliest: NaiveDateTime,
    },

    #[error("task {task}: must finish on {required}, which is not a valid working finish")]
    MustFinishNotExact {
        task: TaskId,
        required: NaiveDateTime,
    },

    #[error(
        "task {task}: must finish on {required}, but its dependencies and project start require a start no earlier than {earliest}"
    )]
    MustFinishConflict {
        task: TaskId,
        required: NaiveDateTime,
        earliest: NaiveDateTime,
    },

    #[error(
        "task {task}: start no later than {deadline} cannot be met; earliest start is {earliest}"
    )]
    StartNoLaterThanViolation {
        task: TaskId,
        deadline: NaiveDateTime,
        earliest: NaiveDateTime,
    },

    #[error(
        "task {task}: finish no later than {deadline} cannot be met; calculated finish is {finish}"
    )]
    FinishNoLaterThanViolation {
        task: TaskId,
        deadline: NaiveDateTime,
        finish: NaiveDateTime,
    },
}

/// Schedules a project from its start date.
///
/// The function validates the domain model first, so callers can rely on every
/// reference in `project` being consistent when this returns `Ok`.
pub fn schedule(project: &domain::Project) -> Result<Schedule, ScheduleError> {
    engine::compute(project)
}
