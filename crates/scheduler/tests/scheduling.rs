use chrono::{NaiveDate, NaiveDateTime};
use domain::{
    Assignment, AssignmentId, Calendar, CalendarId, ConstraintType, DaySchedule, Dependency,
    DependencyId, DependencyType, Project, Resource, ResourceId, ResourceKind, Task, TaskId,
};
use scheduler::{ScheduleError, schedule as run_schedule};

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn dt(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    date(year, month, day).and_hms_opt(hour, minute, 0).unwrap()
}

fn mon(hour: u32, minute: u32) -> NaiveDateTime {
    dt(2026, 1, 5, hour, minute)
}

fn tue(hour: u32, minute: u32) -> NaiveDateTime {
    dt(2026, 1, 6, hour, minute)
}

fn wed(hour: u32, minute: u32) -> NaiveDateTime {
    dt(2026, 1, 7, hour, minute)
}

fn thu(hour: u32, minute: u32) -> NaiveDateTime {
    dt(2026, 1, 8, hour, minute)
}

fn fri(hour: u32, minute: u32) -> NaiveDateTime {
    dt(2026, 1, 9, hour, minute)
}

fn mon_next(hour: u32, minute: u32) -> NaiveDateTime {
    dt(2026, 1, 12, hour, minute)
}

fn base_project() -> Project {
    Project::new("Scheduler test", date(2026, 1, 5))
}

fn add_task(project: &mut Project, id: u64, name: &str, duration_minutes: i64) -> TaskId {
    let id = TaskId(id);
    project.tasks.push(Task::new(id, name, duration_minutes));
    id
}

fn add_dependency(
    project: &mut Project,
    id: u64,
    predecessor: TaskId,
    successor: TaskId,
    kind: DependencyType,
    lag_minutes: i64,
) {
    project.dependencies.push(Dependency::new(
        DependencyId(id),
        predecessor,
        successor,
        kind,
        lag_minutes,
    ));
}

fn add_assignment(
    project: &mut Project,
    id: u64,
    task_id: TaskId,
    resource_id: ResourceId,
    units_percent: u32,
) {
    project.assignments.push(Assignment {
        id: AssignmentId(id),
        task_id,
        resource_id,
        units_percent,
    });
}

#[test]
fn finish_to_start_chain_respects_evenings_and_weekend() {
    let mut project = base_project();
    project.start_date = date(2026, 1, 9); // Friday
    let a = add_task(&mut project, 1, "A", 480); // Friday
    let b = add_task(&mut project, 2, "B", 480); // Monday
    let c = add_task(&mut project, 3, "C", 0); // Monday milestone at end of B
    add_dependency(&mut project, 1, a, b, DependencyType::FinishToStart, 0);
    add_dependency(&mut project, 2, b, c, DependencyType::FinishToStart, 0);

    let schedule = run_schedule(&project).unwrap();
    let a = schedule.task(a).unwrap();
    let b = schedule.task(b).unwrap();
    let c = schedule.task(c).unwrap();

    assert_eq!(a.start, fri(8, 0));
    assert_eq!(a.finish, fri(17, 0));
    assert_eq!(b.start, mon_next(8, 0));
    assert_eq!(b.finish, mon_next(17, 0));
    assert_eq!(c.start, mon_next(17, 0));
    assert_eq!(c.finish, mon_next(17, 0));
    assert!(c.is_milestone);
    assert_eq!(schedule.project_finish, Some(mon_next(17, 0)));
    assert_eq!(
        schedule.critical_path,
        vec![a.task_id, b.task_id, c.task_id]
    );
}

#[test]
fn duration_spans_lunch_break() {
    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 300); // 5 hours
    let schedule = run_schedule(&project).unwrap();
    let a = schedule.task(a).unwrap();
    assert_eq!(a.start, mon(8, 0));
    assert_eq!(a.finish, mon(14, 0));
    assert_eq!(a.duration_minutes, 300);
}

#[test]
fn start_to_start_with_lag() {
    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 960);
    let b = add_task(&mut project, 2, "B", 480);
    add_dependency(&mut project, 1, a, b, DependencyType::StartToStart, 480);

    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.task(a).unwrap().start, mon(8, 0));
    assert_eq!(schedule.task(a).unwrap().finish, tue(17, 0));
    assert_eq!(schedule.task(b).unwrap().start, tue(8, 0));
    assert_eq!(schedule.task(b).unwrap().finish, tue(17, 0));
}

#[test]
fn finish_to_finish_alignment() {
    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 960); // Mon-Wed
    let b = add_task(&mut project, 2, "B", 480);
    add_dependency(&mut project, 1, a, b, DependencyType::FinishToFinish, 0);

    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.task(a).unwrap().finish, tue(17, 0));
    assert_eq!(schedule.task(b).unwrap().finish, tue(17, 0));
    assert_eq!(schedule.task(b).unwrap().start, tue(8, 0));
}

#[test]
fn start_to_finish_alignment() {
    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 960); // starts Mon 08:00
    let b = add_task(&mut project, 2, "B", 480);
    // B must finish no earlier than two working days after A starts (Wed 08:00).
    add_dependency(&mut project, 1, a, b, DependencyType::StartToFinish, 960);

    let schedule = run_schedule(&project).unwrap();
    // A starts Mon 08:00; 960 working minutes later is Tue 17:00, which is the
    // earliest finish threshold for B. A one-day B then runs Tue 08:00-17:00.
    assert_eq!(schedule.task(b).unwrap().start, tue(8, 0));
    assert_eq!(schedule.task(b).unwrap().finish, tue(17, 0));
}

#[test]
fn negative_lag_pulls_successor_earlier() {
    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 960); // Mon-Wed
    let b = add_task(&mut project, 2, "B", 480);
    add_dependency(&mut project, 1, a, b, DependencyType::FinishToStart, -480);

    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.task(a).unwrap().finish, tue(17, 0));
    assert_eq!(schedule.task(b).unwrap().start, tue(8, 0));
    assert_eq!(schedule.task(b).unwrap().finish, tue(17, 0));
}

#[test]
fn dependency_cycle_is_reported_with_path() {
    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 480);
    let b = add_task(&mut project, 2, "B", 480);
    let c = add_task(&mut project, 3, "C", 480);
    add_dependency(&mut project, 1, a, b, DependencyType::FinishToStart, 0);
    add_dependency(&mut project, 2, b, c, DependencyType::FinishToStart, 0);
    add_dependency(&mut project, 3, c, a, DependencyType::FinishToStart, 0);

    let error = run_schedule(&project).unwrap_err();
    match error {
        ScheduleError::Cycle(path) => {
            assert!(path.contains("1"));
            assert!(path.contains("2"));
            assert!(path.contains("3"));
            let arrows = path.matches("->").count();
            assert_eq!(arrows, 3, "cycle path should close: {path}");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn summary_dependency_is_rejected_explicitly() {
    let mut project = base_project();
    let mut summary = Task::new(TaskId(1), "Summary", 0);
    summary.duration_minutes = None;
    let mut child = Task::new(TaskId(2), "Child", 480);
    child.parent = Some(TaskId(1));
    let other = add_task(&mut project, 3, "Other", 480);
    project.tasks = vec![summary, child, Task::new(other, "Other", 480)];
    add_dependency(
        &mut project,
        1,
        TaskId(1),
        other,
        DependencyType::FinishToStart,
        0,
    );

    let error = run_schedule(&project).unwrap_err();
    assert!(matches!(
        error,
        ScheduleError::SummaryDependency {
            task: TaskId(1),
            ..
        }
    ));
}

#[test]
fn milestones_attach_to_predecessor_finish_and_can_start_project() {
    let mut project = base_project();
    let m0 = add_task(&mut project, 1, "Kickoff", 0);
    let work = add_task(&mut project, 2, "Work", 480);
    let m1 = add_task(&mut project, 3, "Done", 0);
    add_dependency(&mut project, 1, m0, work, DependencyType::FinishToStart, 0);
    add_dependency(&mut project, 2, work, m1, DependencyType::FinishToStart, 0);

    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.task(m0).unwrap().start, mon(8, 0));
    assert_eq!(schedule.task(work).unwrap().start, mon(8, 0));
    assert_eq!(schedule.task(m1).unwrap().start, mon(17, 0));
    assert_eq!(schedule.task(m1).unwrap().finish, mon(17, 0));
    assert_eq!(schedule.project_finish, Some(mon(17, 0)));
    assert!(schedule.task(m0).unwrap().critical);
}

#[test]
fn start_no_earlier_than_snaps_to_working_time() {
    let mut project = base_project();
    let mut task = Task::new(TaskId(1), "Constrained", 480);
    task.constraint_type = ConstraintType::StartNoEarlierThan;
    task.constraint_date = Some(tue(12, 30));
    project.tasks = vec![task];

    let schedule = run_schedule(&project).unwrap();
    let task = schedule.task(TaskId(1)).unwrap();
    assert_eq!(task.start, tue(13, 0));
    // Tue 13:00-17:00 = 4h, Wed 08:00-12:00 = 4h.
    assert_eq!(task.finish, wed(12, 0));
    assert_eq!(task.total_float_minutes, Some(0));
    assert!(task.critical);
}

#[test]
fn start_no_later_than_violation_uses_earliest_start() {
    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 960); // finishes Wed 17:00
    let mut b = Task::new(TaskId(2), "B", 480);
    b.constraint_type = ConstraintType::StartNoLaterThan;
    b.constraint_date = Some(tue(8, 0));
    project.tasks.push(b);
    add_dependency(
        &mut project,
        1,
        a,
        TaskId(2),
        DependencyType::FinishToStart,
        0,
    );

    let error = run_schedule(&project).unwrap_err();
    match error {
        ScheduleError::StartNoLaterThanViolation {
            task,
            deadline,
            earliest,
        } => {
            assert_eq!(task, TaskId(2));
            assert_eq!(deadline, tue(8, 0));
            assert_eq!(earliest, wed(8, 0));
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn finish_constraints_are_applied_and_checked() {
    let mut project = base_project();
    let mut fnet = Task::new(TaskId(1), "FNET", 480);
    fnet.constraint_type = ConstraintType::FinishNoEarlierThan;
    fnet.constraint_date = Some(thu(17, 0));
    let mut fnlt = Task::new(TaskId(2), "FNLT", 480);
    fnlt.constraint_type = ConstraintType::FinishNoLaterThan;
    fnlt.constraint_date = Some(fri(17, 0));
    project.tasks = vec![fnet, fnlt];

    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.task(TaskId(1)).unwrap().start, thu(8, 0));
    assert_eq!(schedule.task(TaskId(1)).unwrap().finish, thu(17, 0));
    assert_eq!(schedule.task(TaskId(2)).unwrap().start, mon(8, 0));
    assert_eq!(schedule.task(TaskId(2)).unwrap().finish, mon(17, 0));

    let mut project = base_project();
    let mut fnlt = Task::new(TaskId(1), "FNLT", 960);
    fnlt.constraint_type = ConstraintType::FinishNoLaterThan;
    fnlt.constraint_date = Some(mon(17, 0));
    project.tasks = vec![fnlt];
    let error = run_schedule(&project).unwrap_err();
    assert!(matches!(
        error,
        ScheduleError::FinishNoLaterThanViolation {
            task: TaskId(1),
            ..
        }
    ));
}

#[test]
fn must_start_on_constraints() {
    let mut project = base_project();
    let mut task = Task::new(TaskId(1), "Must", 480);
    task.constraint_type = ConstraintType::MustStartOn;
    task.constraint_date = Some(wed(9, 0));
    project.tasks = vec![task];

    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.task(TaskId(1)).unwrap().start, wed(9, 0));
    // 180 minutes before lunch and 300 after lunch: finish is Thursday 09:00.
    assert_eq!(schedule.task(TaskId(1)).unwrap().finish, thu(9, 0));
    // Delaying a task by two working days reduces float to zero only if it is on
    // the project finish; it now defines the project finish, so float is zero.
    assert_eq!(
        schedule.task(TaskId(1)).unwrap().total_float_minutes,
        Some(0)
    );

    let mut project = base_project();
    let mut task = Task::new(TaskId(1), "Must", 480);
    task.constraint_type = ConstraintType::MustStartOn;
    task.constraint_date = Some(tue(12, 30)); // lunch break: not a working start
    project.tasks = vec![task];
    assert!(matches!(
        run_schedule(&project).unwrap_err(),
        ScheduleError::MustStartNotExact {
            task: TaskId(1),
            ..
        }
    ));

    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 960);
    let mut b = Task::new(TaskId(2), "B", 480);
    b.constraint_type = ConstraintType::MustStartOn;
    b.constraint_date = Some(tue(8, 0));
    project.tasks.push(b);
    add_dependency(
        &mut project,
        1,
        a,
        TaskId(2),
        DependencyType::FinishToStart,
        0,
    );
    assert!(matches!(
        run_schedule(&project).unwrap_err(),
        ScheduleError::MustStartConflict {
            task: TaskId(2),
            ..
        }
    ));
}

#[test]
fn must_finish_on_constraints() {
    let mut project = base_project();
    let mut task = Task::new(TaskId(1), "Must finish", 960);
    task.constraint_type = ConstraintType::MustFinishOn;
    task.constraint_date = Some(fri(17, 0));
    project.tasks = vec![task];

    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.task(TaskId(1)).unwrap().start, thu(8, 0));
    assert_eq!(schedule.task(TaskId(1)).unwrap().finish, fri(17, 0));

    let mut project = base_project();
    let mut task = Task::new(TaskId(1), "Too early", 960);
    task.constraint_type = ConstraintType::MustFinishOn;
    task.constraint_date = Some(mon(17, 0));
    project.tasks = vec![task];
    assert!(matches!(
        run_schedule(&project).unwrap_err(),
        ScheduleError::MustFinishConflict {
            task: TaskId(1),
            ..
        }
    ));

    let mut project = base_project();
    let mut task = Task::new(TaskId(1), "Not exact", 480);
    task.constraint_type = ConstraintType::MustFinishOn;
    task.constraint_date = Some(tue(12, 30)); // lunch break
    project.tasks = vec![task];
    assert!(matches!(
        run_schedule(&project).unwrap_err(),
        ScheduleError::MustFinishNotExact {
            task: TaskId(1),
            ..
        }
    ));
}

#[test]
fn summary_tasks_roll_up_children() {
    let mut project = base_project();
    let mut summary = Task::new(TaskId(1), "Phase 1", 0);
    summary.duration_minutes = None;
    let mut a = Task::new(TaskId(2), "A", 960);
    a.parent = Some(TaskId(1));
    let mut b = Task::new(TaskId(3), "B", 480);
    b.parent = Some(TaskId(1));
    let mut summary2 = Task::new(TaskId(4), "Phase 2", 0);
    summary2.duration_minutes = None;
    let mut c = Task::new(TaskId(5), "C", 480);
    c.parent = Some(TaskId(4));
    project.tasks = vec![summary, a, b, summary2, c];
    add_dependency(
        &mut project,
        1,
        TaskId(2),
        TaskId(3),
        DependencyType::FinishToStart,
        0,
    );
    add_dependency(
        &mut project,
        2,
        TaskId(3),
        TaskId(5),
        DependencyType::FinishToStart,
        0,
    );

    let schedule = run_schedule(&project).unwrap();
    let phase = schedule.task(TaskId(1)).unwrap();
    assert!(phase.is_summary);
    assert_eq!(phase.start, mon(8, 0));
    assert_eq!(phase.finish, wed(17, 0));
    assert_eq!(phase.duration_minutes, 3 * 480);
    assert_eq!(phase.outline_level, 0);
    assert!(phase.critical);
    assert!(schedule.task(TaskId(4)).unwrap().is_summary);
    assert_eq!(schedule.task(TaskId(5)).unwrap().outline_level, 1);
    assert_eq!(schedule.task(TaskId(5)).unwrap().finish, thu(17, 0));
    assert_eq!(
        schedule.critical_path,
        vec![TaskId(2), TaskId(3), TaskId(5)]
    );
}

#[test]
fn calendar_exception_holiday_is_skipped() {
    let mut project = base_project();
    project.start_date = date(2026, 1, 8); // Thursday
    project
        .calendars
        .first_mut()
        .unwrap()
        .exceptions
        .insert(fri(0, 0).date(), DaySchedule::non_working());
    let a = add_task(&mut project, 1, "Across holiday", 960);

    let schedule = run_schedule(&project).unwrap();
    let a = schedule.task(a).unwrap();
    assert_eq!(a.start, thu(8, 0));
    assert_eq!(a.finish, mon_next(17, 0));
    assert_eq!(a.duration_minutes, 960);
}

#[test]
fn resource_overallocation_and_work_are_calculated() {
    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 960);
    let b = add_task(&mut project, 2, "B", 480);
    let mut summary = Task::new(TaskId(3), "All", 0);
    summary.duration_minutes = None;
    project.tasks.push(summary);
    project.task_mut(a).unwrap().parent = Some(TaskId(3));
    project.task_mut(b).unwrap().parent = Some(TaskId(3));
    project
        .resources
        .push(Resource::work(ResourceId(1), "Alice"));
    add_assignment(&mut project, 1, a, ResourceId(1), 100);
    add_assignment(&mut project, 2, b, ResourceId(1), 50);

    let schedule = run_schedule(&project).unwrap();
    let alice = schedule.resource(ResourceId(1)).unwrap();
    assert_eq!(alice.peak_units_percent, 150);
    assert!((alice.average_units_percent - (250.0 / 3.0)).abs() < 1e-9);
    assert_eq!(alice.allocated_minutes, 1440);
    assert_eq!(alice.unavailable_minutes, 0);
    assert!(alice.overallocated);
    assert_eq!(schedule.assignments[&AssignmentId(1)].work_minutes, 960);
    assert_eq!(schedule.assignments[&AssignmentId(2)].work_minutes, 240);
    assert_eq!(schedule.task(TaskId(3)).unwrap().work_minutes, 1200);
}

#[test]
fn resource_calendar_marks_unavailable_assignment_time() {
    let mut project = base_project();
    project.start_date = date(2026, 1, 6); // Tuesday
    let a = add_task(&mut project, 1, "Tuesday work", 480);
    project.resources.push(Resource::work(ResourceId(1), "Bob"));
    // Bob works Monday, Wednesday and Friday only.
    let bob_calendar = Calendar {
        id: CalendarId(2),
        name: "MWF".into(),
        week: [
            DaySchedule::try_new([(480, 1020)]).unwrap(),
            DaySchedule::non_working(),
            DaySchedule::try_new([(480, 1020)]).unwrap(),
            DaySchedule::non_working(),
            DaySchedule::try_new([(480, 1020)]).unwrap(),
            DaySchedule::non_working(),
            DaySchedule::non_working(),
        ],
        exceptions: Default::default(),
    };
    project.calendars.push(bob_calendar);
    project.resource_mut(ResourceId(1)).unwrap().calendar_id = Some(CalendarId(2));
    add_assignment(&mut project, 1, a, ResourceId(1), 100);

    let schedule = run_schedule(&project).unwrap();
    let bob = schedule.resource(ResourceId(1)).unwrap();
    assert_eq!(bob.peak_units_percent, 100);
    assert_eq!(bob.unavailable_minutes, 480);
    assert!(bob.overallocated);
}

#[test]
fn task_calendar_override_changes_schedule_and_disables_cpm_float() {
    let mut project = base_project();
    project
        .calendars
        .push(Calendar::twenty_four_seven(CalendarId(2)));
    let a = add_task(&mut project, 1, "Normal", 480);
    let mut b = Task::new(TaskId(2), "Around the clock", 1440);
    b.calendar_id = Some(CalendarId(2));
    project.tasks.push(b);
    add_dependency(
        &mut project,
        1,
        a,
        TaskId(2),
        DependencyType::FinishToStart,
        0,
    );

    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.task(a).unwrap().start, mon(8, 0));
    assert_eq!(schedule.task(a).unwrap().finish, mon(17, 0));
    // A 24x7 task can start immediately at the predecessor's finish instant.
    assert_eq!(schedule.task(TaskId(2)).unwrap().start, mon(17, 0));
    assert_eq!(schedule.task(TaskId(2)).unwrap().finish, tue(17, 0));
    assert!(!schedule.cpm_available);
    assert_eq!(schedule.task(a).unwrap().total_float_minutes, None);
    assert!(schedule.critical_path.is_empty());
}

#[test]
fn material_resources_and_invalid_models_are_rejected() {
    let mut project = base_project();
    let a = add_task(&mut project, 1, "A", 480);
    project.resources.push(Resource {
        id: ResourceId(1),
        name: "Cement".into(),
        kind: ResourceKind::Material,
        max_units_percent: 100,
        calendar_id: None,
    });
    add_assignment(&mut project, 1, a, ResourceId(1), 50);
    assert!(matches!(
        run_schedule(&project).unwrap_err(),
        ScheduleError::InvalidModel(_)
    ));
}

#[test]
fn empty_project_schedules_to_start() {
    let project = base_project();
    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.project_start, mon(8, 0));
    assert_eq!(schedule.project_finish, None);
    assert!(schedule.tasks.is_empty());
    assert!(schedule.critical_path.is_empty());
}

#[test]
fn recalculation_is_deterministic_and_independent_of_task_input_order() {
    let mut first = base_project();
    let a = add_task(&mut first, 1, "A", 960);
    let b = add_task(&mut first, 2, "B", 480);
    let c = add_task(&mut first, 3, "C", 1440);
    add_dependency(&mut first, 1, a, b, DependencyType::FinishToStart, 0);
    add_dependency(&mut first, 2, b, c, DependencyType::StartToStart, 240);

    let again = run_schedule(&first).unwrap();
    let repeat = run_schedule(&first).unwrap();
    assert_eq!(again, repeat);

    let mut reordered = first.clone();
    reordered.tasks.reverse();
    reordered.dependencies.reverse();
    let reordered_schedule = run_schedule(&reordered).unwrap();
    assert_eq!(again.tasks, reordered_schedule.tasks);
    assert_eq!(again.project_finish, reordered_schedule.project_finish);
}

#[test]
fn long_chain_is_scheduled_without_recursion_overflow() {
    let mut project = base_project();
    let count = 1500u64;
    for id in 1..=count {
        add_task(&mut project, id, &format!("Task {id}"), 480);
        if id > 1 {
            add_dependency(
                &mut project,
                id - 1,
                TaskId(id - 1),
                TaskId(id),
                DependencyType::FinishToStart,
                0,
            );
        }
    }

    let schedule = run_schedule(&project).unwrap();
    assert_eq!(schedule.tasks.len() as u64, count);
    assert_eq!(schedule.critical_path.len() as u64, count);
    assert!(schedule.project_finish.is_some());
}
