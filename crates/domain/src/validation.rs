use std::collections::{HashMap, HashSet};

use chrono::Timelike;
use thiserror::Error;

use crate::{
    AssignmentId, Calendar, CalendarId, ConstraintType, DependencyId, MAX_ASSIGNMENT_UNITS_PERCENT,
    MAX_DEPENDENCY_LAG_MINUTES, MAX_RESOURCE_CAPACITY_PERCENT, MAX_TASK_DURATION_MINUTES, Project,
    ResourceId, ResourceKind, TaskId, validate_day_schedule,
};

/// One structural or semantic problem found in a project.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationIssue {
    #[error("project name must not be empty")]
    EmptyProjectName,

    #[error("duplicate calendar id {0}")]
    DuplicateCalendarId(CalendarId),
    #[error("calendar {0} has an empty name")]
    EmptyCalendarName(CalendarId),
    #[error("calendar {0} has no working days in its weekly schedule")]
    CalendarWithoutWorkingWeek(CalendarId),
    #[error("project calendar {0} does not exist")]
    MissingProjectCalendar(CalendarId),
    #[error("calendar {calendar} has an invalid schedule for {day}: {reason}")]
    InvalidCalendarInterval {
        calendar: CalendarId,
        day: String,
        reason: &'static str,
    },

    #[error("duplicate task id {0}")]
    DuplicateTaskId(TaskId),
    #[error("task {0} has an empty name")]
    EmptyTaskName(TaskId),
    #[error("task {task} refers to missing parent {parent}")]
    ParentNotFound { task: TaskId, parent: TaskId },
    #[error("task {0} cannot be its own parent")]
    SelfParent(TaskId),
    #[error("task hierarchy contains a cycle involving task {0}")]
    ParentCycle(TaskId),
    #[error("leaf task {0} must have an explicit duration")]
    LeafTaskWithoutDuration(TaskId),
    #[error("summary task {0} must not have an explicit duration; its duration is calculated")]
    SummaryTaskWithDuration(TaskId),
    #[error("task {0} has a negative duration")]
    NegativeTaskDuration(TaskId),
    #[error("task {task} duration exceeds the limit of {limit} minutes")]
    TaskDurationTooLong { task: TaskId, limit: i64 },
    #[error("task {task} requires a constraint date for {constraint:?}")]
    ConstraintDateRequired {
        task: TaskId,
        constraint: ConstraintType,
    },
    #[error("task {0} has a constraint date but is scheduled as soon as possible")]
    ConstraintDateNotAllowed(TaskId),
    #[error("task {0} constraint date must be aligned to a whole minute")]
    ConstraintDateNotMinuteAligned(TaskId),
    #[error("task {task} refers to missing calendar {calendar}")]
    MissingTaskCalendar { task: TaskId, calendar: CalendarId },

    #[error("duplicate resource id {0}")]
    DuplicateResourceId(ResourceId),
    #[error("resource {0} has an empty name")]
    EmptyResourceName(ResourceId),
    #[error("resource {0} capacity must be between 1 and 1000 percent")]
    InvalidResourceCapacity(ResourceId),
    #[error("resource {resource} refers to missing calendar {calendar}")]
    MissingResourceCalendar {
        resource: ResourceId,
        calendar: CalendarId,
    },

    #[error("duplicate assignment id {0}")]
    DuplicateAssignmentId(AssignmentId),
    #[error("assignment {assignment} refers to missing task {task}")]
    MissingAssignmentTask {
        assignment: AssignmentId,
        task: TaskId,
    },
    #[error("assignment {assignment} refers to missing resource {resource}")]
    MissingAssignmentResource {
        assignment: AssignmentId,
        resource: ResourceId,
    },
    #[error("assignment {0} units must be between 1 and 100 percent")]
    InvalidAssignmentUnits(AssignmentId),
    #[error("resource {resource} is assigned to task {task} more than once")]
    DuplicateAssignment { task: TaskId, resource: ResourceId },
    #[error("assignment {0} assigns a material resource; only work resources are supported")]
    MaterialResourceAssigned(AssignmentId),

    #[error("duplicate dependency id {0}")]
    DuplicateDependencyId(DependencyId),
    #[error("dependency {dependency} refers to missing predecessor {task}")]
    MissingDependencyPredecessor {
        dependency: DependencyId,
        task: TaskId,
    },
    #[error("dependency {dependency} refers to missing successor {task}")]
    MissingDependencySuccessor {
        dependency: DependencyId,
        task: TaskId,
    },
    #[error("task {0} cannot depend on itself")]
    SelfDependency(TaskId),
    #[error("a dependency from task {predecessor} to task {successor} already exists")]
    DuplicateDependency {
        predecessor: TaskId,
        successor: TaskId,
    },
    #[error("dependency {0} lag exceeds the allowed limit of 10000000 minutes")]
    DependencyLagTooLarge(DependencyId),
}

/// A non-empty collection of validation issues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationErrors(pub Vec<ValidationIssue>);

impl ValidationErrors {
    pub fn issues(&self) -> &[ValidationIssue] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (index, issue) in self.0.iter().enumerate() {
            if index > 0 {
                write!(f, "; ")?;
            }
            write!(f, "{issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ValidationErrors {}

impl From<ValidationIssue> for ValidationErrors {
    fn from(issue: ValidationIssue) -> Self {
        Self(vec![issue])
    }
}

impl From<Vec<ValidationIssue>> for ValidationErrors {
    fn from(issues: Vec<ValidationIssue>) -> Self {
        Self(issues)
    }
}

/// Validates a project and returns every issue found, in deterministic order.
pub fn validate(project: &Project) -> Result<(), ValidationErrors> {
    let mut issues = Vec::new();

    if project.name.trim().is_empty() {
        issues.push(ValidationIssue::EmptyProjectName);
    }

    let mut calendar_ids = HashSet::new();
    for calendar in &project.calendars {
        if !calendar_ids.insert(calendar.id) {
            issues.push(ValidationIssue::DuplicateCalendarId(calendar.id));
        }
        if calendar.name.trim().is_empty() {
            issues.push(ValidationIssue::EmptyCalendarName(calendar.id));
        }
        if !calendar.has_working_week() {
            issues.push(ValidationIssue::CalendarWithoutWorkingWeek(calendar.id));
        }
        validate_calendar_days(calendar, &mut issues);
    }
    if !calendar_ids.contains(&project.calendar_id) {
        issues.push(ValidationIssue::MissingProjectCalendar(project.calendar_id));
    }

    let mut task_ids = HashSet::new();
    for task in &project.tasks {
        if !task_ids.insert(task.id) {
            issues.push(ValidationIssue::DuplicateTaskId(task.id));
        }
        if task.name.trim().is_empty() {
            issues.push(ValidationIssue::EmptyTaskName(task.id));
        }
        if let Some(calendar_id) = task.calendar_id
            && !calendar_ids.contains(&calendar_id)
        {
            issues.push(ValidationIssue::MissingTaskCalendar {
                task: task.id,
                calendar: calendar_id,
            });
        }
        if let Some(parent) = task.parent {
            if parent == task.id {
                issues.push(ValidationIssue::SelfParent(task.id));
            } else if !project.tasks.iter().any(|candidate| candidate.id == parent) {
                issues.push(ValidationIssue::ParentNotFound {
                    task: task.id,
                    parent,
                });
            }
        }
        validate_task_constraint(task, &mut issues);
    }

    let children: HashSet<TaskId> = project
        .tasks
        .iter()
        .filter_map(|task| task.parent)
        .collect();
    for task in &project.tasks {
        let is_summary = children.contains(&task.id);
        match (is_summary, task.duration_minutes) {
            (true, Some(_)) => {
                issues.push(ValidationIssue::SummaryTaskWithDuration(task.id));
            }
            (false, None) => {
                issues.push(ValidationIssue::LeafTaskWithoutDuration(task.id));
            }
            (false, Some(duration)) if duration < 0 => {
                issues.push(ValidationIssue::NegativeTaskDuration(task.id));
            }
            (false, Some(duration)) if duration > MAX_TASK_DURATION_MINUTES => {
                issues.push(ValidationIssue::TaskDurationTooLong {
                    task: task.id,
                    limit: MAX_TASK_DURATION_MINUTES,
                });
            }
            _ => {}
        }
    }
    validate_parent_cycles(project, &mut issues);

    let mut resources_by_id: HashMap<ResourceId, &crate::Resource> = HashMap::new();
    let mut resource_ids = HashSet::new();
    for resource in &project.resources {
        if !resource_ids.insert(resource.id) {
            issues.push(ValidationIssue::DuplicateResourceId(resource.id));
        }
        resources_by_id.entry(resource.id).or_insert(resource);
        if resource.name.trim().is_empty() {
            issues.push(ValidationIssue::EmptyResourceName(resource.id));
        }
        if !(1..=MAX_RESOURCE_CAPACITY_PERCENT).contains(&resource.max_units_percent) {
            issues.push(ValidationIssue::InvalidResourceCapacity(resource.id));
        }
        if let Some(calendar_id) = resource.calendar_id
            && !calendar_ids.contains(&calendar_id)
        {
            issues.push(ValidationIssue::MissingResourceCalendar {
                resource: resource.id,
                calendar: calendar_id,
            });
        }
    }

    let mut assignment_ids = HashSet::new();
    let mut assignment_pairs = HashSet::new();
    for assignment in &project.assignments {
        if !assignment_ids.insert(assignment.id) {
            issues.push(ValidationIssue::DuplicateAssignmentId(assignment.id));
        }
        if !task_ids.contains(&assignment.task_id) {
            issues.push(ValidationIssue::MissingAssignmentTask {
                assignment: assignment.id,
                task: assignment.task_id,
            });
        }
        match resources_by_id.get(&assignment.resource_id) {
            None => issues.push(ValidationIssue::MissingAssignmentResource {
                assignment: assignment.id,
                resource: assignment.resource_id,
            }),
            Some(resource) => {
                if !(1..=MAX_ASSIGNMENT_UNITS_PERCENT).contains(&assignment.units_percent) {
                    issues.push(ValidationIssue::InvalidAssignmentUnits(assignment.id));
                }
                if resource.kind == ResourceKind::Material {
                    issues.push(ValidationIssue::MaterialResourceAssigned(assignment.id));
                }
            }
        }
        if !assignment_pairs.insert((assignment.task_id, assignment.resource_id)) {
            issues.push(ValidationIssue::DuplicateAssignment {
                task: assignment.task_id,
                resource: assignment.resource_id,
            });
        }
    }

    let mut dependency_ids = HashSet::new();
    let mut dependency_pairs = HashSet::new();
    for dependency in &project.dependencies {
        if !dependency_ids.insert(dependency.id) {
            issues.push(ValidationIssue::DuplicateDependencyId(dependency.id));
        }
        if dependency.lag_minutes.unsigned_abs() > MAX_DEPENDENCY_LAG_MINUTES as u64 {
            issues.push(ValidationIssue::DependencyLagTooLarge(dependency.id));
        }
        let predecessor_exists = task_ids.contains(&dependency.predecessor);
        let successor_exists = task_ids.contains(&dependency.successor);
        if !predecessor_exists {
            issues.push(ValidationIssue::MissingDependencyPredecessor {
                dependency: dependency.id,
                task: dependency.predecessor,
            });
        }
        if !successor_exists {
            issues.push(ValidationIssue::MissingDependencySuccessor {
                dependency: dependency.id,
                task: dependency.successor,
            });
        }
        if predecessor_exists && successor_exists {
            if dependency.predecessor == dependency.successor {
                issues.push(ValidationIssue::SelfDependency(dependency.predecessor));
            }
            if !dependency_pairs.insert((dependency.predecessor, dependency.successor)) {
                issues.push(ValidationIssue::DuplicateDependency {
                    predecessor: dependency.predecessor,
                    successor: dependency.successor,
                });
            }
        }
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(ValidationErrors(issues))
    }
}

fn validate_calendar_days(calendar: &Calendar, issues: &mut Vec<ValidationIssue>) {
    for (index, day) in calendar.week.iter().enumerate() {
        if let Err(reason) = validate_day_schedule(day) {
            issues.push(ValidationIssue::InvalidCalendarInterval {
                calendar: calendar.id,
                day: Calendar::weekday_name(index).to_owned(),
                reason,
            });
        }
    }
    for (date, day) in &calendar.exceptions {
        if let Err(reason) = validate_day_schedule(day) {
            issues.push(ValidationIssue::InvalidCalendarInterval {
                calendar: calendar.id,
                day: date.to_string(),
                reason,
            });
        }
    }
}

fn validate_task_constraint(task: &crate::Task, issues: &mut Vec<ValidationIssue>) {
    match (task.constraint_type, task.constraint_date) {
        (ConstraintType::AsSoonAsPossible, Some(_)) => {
            issues.push(ValidationIssue::ConstraintDateNotAllowed(task.id));
        }
        (constraint, None) if constraint.requires_date() => {
            issues.push(ValidationIssue::ConstraintDateRequired {
                task: task.id,
                constraint,
            });
        }
        (_, Some(date)) if date.second() != 0 || date.nanosecond() != 0 => {
            issues.push(ValidationIssue::ConstraintDateNotMinuteAligned(task.id));
        }
        _ => {}
    }
}

fn validate_parent_cycles(project: &Project, issues: &mut Vec<ValidationIssue>) {
    let parents: HashMap<TaskId, Option<TaskId>> = project
        .tasks
        .iter()
        .map(|task| (task.id, task.parent))
        .collect();
    let mut reported = HashSet::new();
    for task in &project.tasks {
        let mut seen = HashSet::new();
        let mut current = Some(task.id);
        while let Some(id) = current {
            if !seen.insert(id) {
                if reported.insert(id) {
                    issues.push(ValidationIssue::ParentCycle(id));
                }
                break;
            }
            match parents.get(&id) {
                Some(Some(parent)) => current = Some(*parent),
                _ => break,
            }
        }
    }
}
