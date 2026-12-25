//! Domain model for Open Stochogram.
//!
//! The crate contains pure data types and structural validation. Scheduling and
//! persistence live in separate crates so the model has no dependency on UI or I/O.

mod calendar;
mod dependency;
mod ids;
mod project;
mod resource;
mod task;
mod validation;

pub use calendar::{Calendar, DaySchedule, MINUTES_PER_DAY, WorkInterval, validate_day_schedule};
pub use dependency::{Dependency, DependencyType, MAX_DEPENDENCY_LAG_MINUTES};
pub use ids::{AssignmentId, CalendarId, DependencyId, ParseIdError, ResourceId, TaskId};
pub use project::{Project, WbsRow};
pub use resource::{
    Assignment, MAX_ASSIGNMENT_UNITS_PERCENT, MAX_RESOURCE_CAPACITY_PERCENT, Resource, ResourceKind,
};
pub use task::{ConstraintType, MAX_TASK_DURATION_MINUTES, Task};
pub use validation::{ValidationErrors, ValidationIssue, validate};

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn sample_project() -> Project {
        Project::new("Sample", date(2026, 1, 5))
    }

    #[test]
    fn standard_calendar_has_expected_workweek() {
        let calendar = Calendar::standard(CalendarId(1));
        assert_eq!(calendar.working_minutes_on(date(2026, 1, 5)), 480); // Monday
        assert_eq!(calendar.working_minutes_on(date(2026, 1, 9)), 480); // Friday
        assert_eq!(calendar.working_minutes_on(date(2026, 1, 10)), 0); // Saturday
        assert_eq!(calendar.working_minutes_on(date(2026, 1, 11)), 0); // Sunday
        assert!(calendar.has_working_week());
    }

    #[test]
    fn calendar_exception_replaces_weekday_schedule() {
        let mut calendar = Calendar::standard(CalendarId(1));
        calendar.exceptions.insert(
            date(2026, 1, 5),
            DaySchedule::try_new([(9 * 60, 11 * 60)]).unwrap(),
        );
        calendar
            .exceptions
            .insert(date(2026, 1, 6), DaySchedule::non_working());
        assert_eq!(calendar.working_minutes_on(date(2026, 1, 5)), 120);
        assert_eq!(calendar.working_minutes_on(date(2026, 1, 6)), 0);
        assert_eq!(calendar.working_minutes_on(date(2026, 1, 7)), 480);
    }

    #[test]
    fn invalid_day_schedule_is_rejected() {
        assert!(DaySchedule::try_new([(600, 500)]).is_err());
        assert!(DaySchedule::try_new([(0, 1441)]).is_err());
        assert!(DaySchedule::try_new([(480, 720), (700, 800)]).is_err());
        assert!(DaySchedule::try_new([(780, 1020), (480, 720)]).is_err());
        assert!(DaySchedule::try_new([(480, 720), (720, 1020)]).is_ok());
    }

    #[test]
    fn wbs_rows_follow_tree_order() {
        let mut project = sample_project();
        let root = Task::new(TaskId(1), "Root", 480);
        let child_a = Task::new(TaskId(2), "A", 480);
        let grandchild = Task::new(TaskId(3), "A.1", 480);
        let child_b = Task::new(TaskId(4), "B", 480);
        let mut parent = Task::new(TaskId(5), "Summary", 0);
        parent.parent = None;
        parent.duration_minutes = None;
        let mut a = child_a;
        a.parent = Some(TaskId(5));
        let mut gc = grandchild;
        gc.parent = Some(TaskId(2));
        let mut b = child_b;
        b.parent = Some(TaskId(5));
        project.tasks = vec![root, a, gc, b, parent];

        let rows = project.wbs_rows();
        let ids: Vec<u64> = rows.iter().map(|row| row.id.0).collect();
        let levels: Vec<usize> = rows.iter().map(|row| row.level).collect();
        assert_eq!(ids, vec![1, 5, 2, 3, 4]);
        assert_eq!(levels, vec![0, 0, 1, 2, 1]);
        assert_eq!(
            project.descendants(TaskId(5)),
            vec![TaskId(2), TaskId(3), TaskId(4)]
        );
    }

    #[test]
    fn valid_project_passes_validation() {
        let mut project = sample_project();
        project.tasks = vec![
            Task::new(TaskId(1), "First", 480),
            Task::new(TaskId(2), "Second", 0),
        ];
        project.resources = vec![Resource::work(ResourceId(1), "Alice")];
        project.assignments = vec![Assignment {
            id: AssignmentId(1),
            task_id: TaskId(1),
            resource_id: ResourceId(1),
            units_percent: 50,
        }];
        project.dependencies = vec![Dependency::new(
            DependencyId(1),
            TaskId(1),
            TaskId(2),
            DependencyType::FinishToStart,
            0,
        )];
        validate(&project).unwrap();
    }

    #[test]
    fn validation_collects_multiple_issues() {
        let mut project = sample_project();
        project.name = "  ".into();
        project.tasks = vec![
            Task::new(TaskId(1), "", -5),
            Task::new(TaskId(1), "Duplicate", 480),
        ];
        let errors = validate(&project).unwrap_err();
        assert!(errors.issues().contains(&ValidationIssue::EmptyProjectName));
        assert!(
            errors
                .issues()
                .contains(&ValidationIssue::DuplicateTaskId(TaskId(1)))
        );
        assert!(
            errors
                .issues()
                .contains(&ValidationIssue::NegativeTaskDuration(TaskId(1)))
        );
        assert!(
            errors
                .issues()
                .contains(&ValidationIssue::EmptyTaskName(TaskId(1)))
        );
    }

    #[test]
    fn summary_must_not_have_explicit_duration() {
        let mut project = sample_project();
        let mut summary = Task::new(TaskId(1), "Summary", 480);
        summary.duration_minutes = Some(480);
        let mut child = Task::new(TaskId(2), "Child", 480);
        child.parent = Some(TaskId(1));
        project.tasks = vec![summary, child];
        let errors = validate(&project).unwrap_err();
        assert_eq!(
            errors.issues(),
            &[ValidationIssue::SummaryTaskWithDuration(TaskId(1))]
        );
    }

    #[test]
    fn parent_cycle_is_detected() {
        let mut project = sample_project();
        let mut a = Task::new(TaskId(1), "A", 480);
        a.duration_minutes = None;
        a.parent = Some(TaskId(2));
        let mut b = Task::new(TaskId(2), "B", 480);
        b.duration_minutes = None;
        b.parent = Some(TaskId(1));
        project.tasks = vec![a, b];
        let errors = validate(&project).unwrap_err();
        assert!(
            errors
                .issues()
                .iter()
                .any(|issue| matches!(issue, ValidationIssue::ParentCycle(_)))
        );
    }

    #[test]
    fn constraint_dates_are_validated() {
        let mut project = sample_project();
        let mut task = Task::new(TaskId(1), "Constrained", 480);
        task.constraint_type = ConstraintType::StartNoEarlierThan;
        project.tasks = vec![task];
        let errors = validate(&project).unwrap_err();
        assert_eq!(
            errors.issues(),
            &[ValidationIssue::ConstraintDateRequired {
                task: TaskId(1),
                constraint: ConstraintType::StartNoEarlierThan,
            }]
        );
    }
}
