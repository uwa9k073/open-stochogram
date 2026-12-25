use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap, HashSet},
};

use chrono::NaiveDateTime;
use domain::{
    Assignment, AssignmentId, Calendar, CalendarId, ConstraintType, Dependency, DependencyType,
    Project, ResourceId, ResourceKind, Task, TaskId, validate,
};

use crate::{
    AssignmentSchedule, ResourceLoad, Schedule, ScheduleError, TaskSchedule, WorkCalendar,
};

pub(crate) fn compute(project: &Project) -> Result<Schedule, ScheduleError> {
    validate(project)?;

    let project_calendar = project
        .calendar(project.calendar_id)
        .expect("validated project calendar exists");
    let project_wc = WorkCalendar::new(project_calendar);
    let start_of_day = project
        .start_date
        .and_hms_opt(0, 0, 0)
        .expect("midnight is valid");
    let project_start = project_wc.snap_forward(start_of_day, false);

    let rows = project.wbs_rows();
    let levels: HashMap<TaskId, usize> = rows.iter().map(|row| (row.id, row.level)).collect();
    let summary_ids: HashSet<TaskId> = project
        .tasks
        .iter()
        .filter(|task| project.is_summary(task.id))
        .map(|task| task.id)
        .collect();

    // Dependencies and assignments on summary tasks are deliberately unsupported in
    // the MVP. Reject them explicitly instead of silently ignoring data.
    for dependency in &project.dependencies {
        for task in [dependency.predecessor, dependency.successor] {
            if summary_ids.contains(&task) {
                return Err(ScheduleError::SummaryDependency {
                    dependency: dependency.id,
                    task,
                });
            }
        }
    }
    for assignment in &project.assignments {
        if summary_ids.contains(&assignment.task_id) {
            return Err(ScheduleError::SummaryAssignment {
                assignment: assignment.id,
                task: assignment.task_id,
            });
        }
    }

    let leaf_tasks: Vec<&Task> = rows
        .iter()
        .filter(|row| !summary_ids.contains(&row.id))
        .filter_map(|row| project.task(row.id))
        .collect();
    let leaf_map: HashMap<TaskId, &Task> = leaf_tasks.iter().map(|task| (task.id, *task)).collect();
    let order_index: HashMap<TaskId, usize> = leaf_tasks
        .iter()
        .enumerate()
        .map(|(index, task)| (task.id, index))
        .collect();

    let mut incoming: HashMap<TaskId, Vec<&Dependency>> = HashMap::new();
    let mut outgoing: HashMap<TaskId, Vec<&Dependency>> = HashMap::new();
    let mut indegree: HashMap<TaskId, usize> = leaf_tasks.iter().map(|task| (task.id, 0)).collect();
    for dependency in &project.dependencies {
        incoming
            .entry(dependency.successor)
            .or_default()
            .push(dependency);
        outgoing
            .entry(dependency.predecessor)
            .or_default()
            .push(dependency);
        *indegree.entry(dependency.successor).or_insert(0) += 1;
    }
    for edges in incoming.values_mut() {
        edges.sort_by_key(|dependency| order_index[&dependency.predecessor]);
    }
    for edges in outgoing.values_mut() {
        edges.sort_by_key(|dependency| order_index[&dependency.successor]);
    }

    // Kahn's algorithm with deterministic tie-breaking by WBS order.
    let mut ready: BinaryHeap<Reverse<usize>> = leaf_tasks
        .iter()
        .enumerate()
        .filter(|(_, task)| indegree[&task.id] == 0)
        .map(|(index, _)| Reverse(index))
        .collect();
    let mut topo_order = Vec::with_capacity(leaf_tasks.len());
    while let Some(Reverse(index)) = ready.pop() {
        let id = leaf_tasks[index].id;
        topo_order.push(id);
        for dependency in outgoing.get(&id).into_iter().flatten() {
            let entry = indegree
                .get_mut(&dependency.successor)
                .expect("dependency endpoints are leaves");
            *entry -= 1;
            if *entry == 0 {
                ready.push(Reverse(order_index[&dependency.successor]));
            }
        }
    }
    if topo_order.len() != leaf_tasks.len() {
        let remaining: HashSet<TaskId> = indegree
            .iter()
            .filter(|(_, degree)| **degree > 0)
            .map(|(id, _)| *id)
            .collect();
        let path = find_cycle(&leaf_tasks, &outgoing, &remaining);
        return Err(ScheduleError::Cycle(format_cycle(&path)));
    }

    let assignments_by_task = assignments_by_task(project);
    let mut task_schedules: BTreeMap<TaskId, TaskSchedule> = BTreeMap::new();

    // Forward pass for leaf tasks.
    for &id in &topo_order {
        let task = leaf_map[&id];
        let duration = task
            .duration_minutes
            .expect("validated leaf task has a duration");
        let milestone = duration == 0;
        let wc = WorkCalendar::new(task_calendar(project, task));
        let mut earliest = wc.snap_forward(start_of_day, milestone);

        for dependency in incoming.get(&id).into_iter().flatten() {
            let predecessor = task_schedules
                .get(&dependency.predecessor)
                .expect("topological order schedules predecessors first");
            let anchor = match dependency.kind {
                DependencyType::FinishToStart | DependencyType::FinishToFinish => {
                    predecessor.finish
                }
                DependencyType::StartToStart | DependencyType::StartToFinish => predecessor.start,
            };
            let lagged = wc.add_working(anchor, dependency.lag_minutes);
            let candidate = match dependency.kind {
                DependencyType::FinishToStart | DependencyType::StartToStart => {
                    wc.snap_forward(lagged, milestone)
                }
                DependencyType::FinishToFinish | DependencyType::StartToFinish => {
                    wc.start_for_finish_threshold(lagged, duration)
                }
            };
            earliest = earliest.max(candidate);
        }

        let constraint_date = task.constraint_date;
        let mut start = earliest;
        match task.constraint_type {
            ConstraintType::AsSoonAsPossible => {}
            ConstraintType::StartNoEarlierThan => {
                let date = constraint_date.expect("validated constraint date");
                start = start.max(wc.snap_forward(date, milestone));
            }
            ConstraintType::StartNoLaterThan => {
                let deadline = constraint_date.expect("validated constraint date");
                if earliest > deadline {
                    return Err(ScheduleError::StartNoLaterThanViolation {
                        task: id,
                        deadline,
                        earliest,
                    });
                }
            }
            ConstraintType::FinishNoEarlierThan => {
                let date = constraint_date.expect("validated constraint date");
                start = start.max(wc.start_for_finish_threshold(date, duration));
            }
            ConstraintType::FinishNoLaterThan => {}
            ConstraintType::MustStartOn => {
                let date = constraint_date.expect("validated constraint date");
                if !wc.is_working_start(date, milestone) {
                    return Err(ScheduleError::MustStartNotExact {
                        task: id,
                        required: date,
                    });
                }
                if date < earliest {
                    return Err(ScheduleError::MustStartConflict {
                        task: id,
                        required: date,
                        earliest,
                    });
                }
                start = date;
            }
            ConstraintType::MustFinishOn => {
                let date = constraint_date.expect("validated constraint date");
                let Some(forced_start) = wc.exact_finish_start(date, duration) else {
                    return Err(ScheduleError::MustFinishNotExact {
                        task: id,
                        required: date,
                    });
                };
                if forced_start < earliest {
                    return Err(ScheduleError::MustFinishConflict {
                        task: id,
                        required: date,
                        earliest,
                    });
                }
                start = forced_start;
            }
        }

        let finish = if duration == 0 {
            start
        } else {
            wc.add_working(start, duration)
        };

        if task.constraint_type == ConstraintType::FinishNoLaterThan {
            let deadline = constraint_date.expect("validated constraint date");
            if finish > deadline {
                return Err(ScheduleError::FinishNoLaterThanViolation {
                    task: id,
                    deadline,
                    finish,
                });
            }
        }

        let total_units: u32 = assignments_by_task
            .get(&id)
            .into_iter()
            .flatten()
            .map(|assignment| assignment.units_percent)
            .sum();
        let work_minutes = ((duration as i128 * total_units as i128) / 100) as i64;

        task_schedules.insert(
            id,
            TaskSchedule {
                task_id: id,
                start,
                finish,
                duration_minutes: duration,
                work_minutes,
                outline_level: levels[&id],
                is_summary: false,
                is_milestone: milestone,
                total_float_minutes: None,
                critical: false,
            },
        );
    }

    let project_finish = task_schedules.values().map(|task| task.finish).max();

    // Critical path is computed only when all leaf tasks share the project calendar.
    // With mixed calendars the backward pass needs a more involved inverse relation;
    // rather than print misleading float values we mark CPM as unavailable.
    let cpm_available =
        !topo_order.is_empty() && leaf_tasks.iter().all(|task| task.calendar_id.is_none());
    let mut critical_path = Vec::new();
    if cpm_available && let Some(project_finish) = project_finish {
        let mut late_start: HashMap<TaskId, NaiveDateTime> = HashMap::new();
        for &id in topo_order.iter().rev() {
            let task = leaf_map[&id];
            let duration = task
                .duration_minutes
                .expect("validated leaf task has a duration");
            let milestone = duration == 0;
            let mut latest: Option<NaiveDateTime> = None;

            for dependency in outgoing.get(&id).into_iter().flatten() {
                let successor_start = late_start[&dependency.successor];
                let successor_duration = leaf_map[&dependency.successor]
                    .duration_minutes
                    .expect("validated leaf task has a duration");
                let successor_finish = if successor_duration == 0 {
                    successor_start
                } else {
                    project_wc.add_working(successor_start, successor_duration)
                };

                let raw_candidate = match dependency.kind {
                    DependencyType::FinishToStart => {
                        let latest_pred_finish =
                            project_wc.inverse_lag_latest(successor_start, dependency.lag_minutes);
                        project_wc.latest_start_for_finish(latest_pred_finish, duration)
                    }
                    DependencyType::StartToStart => {
                        project_wc.inverse_lag_latest(successor_start, dependency.lag_minutes)
                    }
                    DependencyType::FinishToFinish => {
                        let latest_pred_finish =
                            project_wc.inverse_lag_latest(successor_finish, dependency.lag_minutes);
                        project_wc.latest_start_for_finish(latest_pred_finish, duration)
                    }
                    DependencyType::StartToFinish => {
                        project_wc.inverse_lag_latest(successor_finish, dependency.lag_minutes)
                    }
                };
                let candidate = project_wc.latest_start_not_after(raw_candidate, milestone);
                latest = Some(match latest {
                    Some(current) => current.min(candidate),
                    None => candidate,
                });
            }

            let late = match latest {
                Some(candidate) => candidate,
                None => {
                    let raw = project_wc.latest_start_for_finish(project_finish, duration);
                    project_wc.latest_start_not_after(raw, milestone)
                }
            };
            late_start.insert(id, late);

            let scheduled = task_schedules
                .get_mut(&id)
                .expect("leaf schedule exists before backward pass");
            let float = project_wc.work_between(scheduled.start, late).max(0);
            scheduled.total_float_minutes = Some(float);
            scheduled.critical = float == 0;
        }

        critical_path = leaf_tasks
            .iter()
            .filter(|task| {
                task_schedules
                    .get(&task.id)
                    .is_some_and(|schedule| schedule.critical)
            })
            .map(|task| task.id)
            .collect();
    }

    // Roll leaf schedules up into summary tasks. Reverse WBS order guarantees that
    // every child is calculated before its parent.
    let mut direct_children: HashMap<TaskId, Vec<TaskId>> = HashMap::new();
    for task in &project.tasks {
        if let Some(parent) = task.parent {
            direct_children.entry(parent).or_default().push(task.id);
        }
    }
    for row in rows.iter().rev() {
        if !summary_ids.contains(&row.id) {
            continue;
        }
        let Some(task) = project.task(row.id) else {
            continue;
        };
        let Some(children) = direct_children.get(&row.id) else {
            continue;
        };
        let child_schedules: Vec<&TaskSchedule> = children
            .iter()
            .filter_map(|child| task_schedules.get(child))
            .collect();
        if child_schedules.is_empty() {
            continue;
        }
        let start = child_schedules
            .iter()
            .map(|child| child.start)
            .min()
            .expect("non-empty children");
        let finish = child_schedules
            .iter()
            .map(|child| child.finish)
            .max()
            .expect("non-empty children");
        let work_minutes = child_schedules.iter().map(|child| child.work_minutes).sum();
        let wc = WorkCalendar::new(task_calendar(project, task));
        let duration_minutes = wc.work_between(start, finish);
        let critical = child_schedules.iter().any(|child| child.critical);
        let total_float_minutes = if cpm_available {
            child_schedules
                .iter()
                .filter_map(|child| child.total_float_minutes)
                .min()
        } else {
            None
        };
        task_schedules.insert(
            row.id,
            TaskSchedule {
                task_id: row.id,
                start,
                finish,
                duration_minutes,
                work_minutes,
                outline_level: row.level,
                is_summary: true,
                is_milestone: false,
                total_float_minutes,
                critical,
            },
        );
    }

    let (resources, assignments) = compute_loads(project, &task_schedules, project_calendar);

    Ok(Schedule {
        project_start,
        project_finish,
        tasks: task_schedules,
        resources,
        assignments,
        critical_path,
        cpm_available,
    })
}

fn task_calendar<'a>(project: &'a Project, task: &Task) -> &'a Calendar {
    match task.calendar_id {
        Some(calendar_id) => project
            .calendar(calendar_id)
            .expect("validated task calendar exists"),
        None => project
            .calendar(project.calendar_id)
            .expect("validated project calendar exists"),
    }
}

fn assignments_by_task(project: &Project) -> HashMap<TaskId, Vec<&Assignment>> {
    let mut result: HashMap<TaskId, Vec<&Assignment>> = HashMap::new();
    for assignment in &project.assignments {
        result
            .entry(assignment.task_id)
            .or_default()
            .push(assignment);
    }
    result
}

fn find_cycle(
    leaf_tasks: &[&Task],
    outgoing: &HashMap<TaskId, Vec<&Dependency>>,
    remaining: &HashSet<TaskId>,
) -> Vec<TaskId> {
    let mut state: HashMap<TaskId, u8> = HashMap::new();
    let mut path = Vec::new();
    let mut positions: HashMap<TaskId, usize> = HashMap::new();
    for task in leaf_tasks {
        if remaining.contains(&task.id)
            && !state.contains_key(&task.id)
            && let Some(cycle) = dfs_cycle(
                task.id,
                outgoing,
                remaining,
                &mut state,
                &mut path,
                &mut positions,
            )
        {
            return cycle;
        }
    }
    Vec::new()
}

fn dfs_cycle(
    node: TaskId,
    outgoing: &HashMap<TaskId, Vec<&Dependency>>,
    remaining: &HashSet<TaskId>,
    state: &mut HashMap<TaskId, u8>,
    path: &mut Vec<TaskId>,
    positions: &mut HashMap<TaskId, usize>,
) -> Option<Vec<TaskId>> {
    state.insert(node, 1);
    positions.insert(node, path.len());
    path.push(node);

    for dependency in outgoing.get(&node).into_iter().flatten() {
        let next = dependency.successor;
        if !remaining.contains(&next) {
            continue;
        }
        match state.get(&next).copied().unwrap_or(0) {
            0 => {
                if let Some(cycle) = dfs_cycle(next, outgoing, remaining, state, path, positions) {
                    return Some(cycle);
                }
            }
            1 => {
                let start = positions[&next];
                let mut cycle = path[start..].to_vec();
                cycle.push(next);
                return Some(cycle);
            }
            _ => {}
        }
    }

    path.pop();
    positions.remove(&node);
    state.insert(node, 2);
    None
}

fn format_cycle(path: &[TaskId]) -> String {
    if path.is_empty() {
        "unknown cycle".to_owned()
    } else {
        path.iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(" -> ")
    }
}

fn compute_loads(
    project: &Project,
    task_schedules: &BTreeMap<TaskId, TaskSchedule>,
    project_calendar: &Calendar,
) -> (
    BTreeMap<ResourceId, ResourceLoad>,
    BTreeMap<AssignmentId, AssignmentSchedule>,
) {
    let mut assignments_by_resource: HashMap<ResourceId, Vec<&Assignment>> = HashMap::new();
    let mut assignment_schedules = BTreeMap::new();

    for assignment in &project.assignments {
        assignments_by_resource
            .entry(assignment.resource_id)
            .or_default()
            .push(assignment);
        let task = project
            .task(assignment.task_id)
            .expect("validated assignment task exists");
        let duration = task.duration_minutes.unwrap_or(0);
        assignment_schedules.insert(
            assignment.id,
            AssignmentSchedule {
                assignment_id: assignment.id,
                task_id: assignment.task_id,
                resource_id: assignment.resource_id,
                work_minutes: ((duration as i128 * assignment.units_percent as i128) / 100) as i64,
            },
        );
    }

    let mut loads = BTreeMap::new();
    for resource in &project.resources {
        let resource_calendar = resource
            .calendar_id
            .and_then(|calendar_id: CalendarId| project.calendar(calendar_id))
            .unwrap_or(project_calendar);
        let resource_wc = WorkCalendar::new(resource_calendar);
        let mut events: Vec<(NaiveDateTime, i64)> = Vec::new();
        let mut allocated_minutes = 0i64;
        let mut weighted_minutes = 0i128;
        let mut unavailable_minutes = 0i64;

        if resource.kind == ResourceKind::Work {
            for assignment in assignments_by_resource
                .get(&resource.id)
                .into_iter()
                .flatten()
            {
                let task = project
                    .task(assignment.task_id)
                    .expect("validated assignment task exists");
                if project.is_summary(task.id) {
                    continue;
                }
                let Some(task_schedule) = task_schedules.get(&task.id) else {
                    continue;
                };
                let wc = WorkCalendar::new(task_calendar(project, task));
                for (start, finish) in wc.work_intervals(task_schedule.start, task_schedule.finish)
                {
                    let units = assignment.units_percent as i64;
                    let minutes = (finish - start).num_minutes();
                    events.push((start, units));
                    events.push((finish, -units));
                    allocated_minutes += minutes;
                    weighted_minutes += minutes as i128 * units as i128;
                    unavailable_minutes += minutes - resource_wc.work_between(start, finish);
                }
            }
        }

        events.sort_by_key(|(time, delta)| (*time, *delta));
        let mut current = 0i64;
        let mut peak = 0i64;
        let mut index = 0;
        while index < events.len() {
            let time = events[index].0;
            let mut delta_at_time = 0i64;
            while index < events.len() && events[index].0 == time {
                delta_at_time += events[index].1;
                index += 1;
            }
            current += delta_at_time;
            peak = peak.max(current);
        }

        let average = if allocated_minutes > 0 {
            (weighted_minutes as f64) / (allocated_minutes as f64)
        } else {
            0.0
        };
        let overallocated = peak > resource.max_units_percent as i64 || unavailable_minutes > 0;
        loads.insert(
            resource.id,
            ResourceLoad {
                resource_id: resource.id,
                peak_units_percent: peak.max(0) as u32,
                average_units_percent: average,
                allocated_minutes,
                unavailable_minutes,
                overallocated,
            },
        );
    }
    (loads, assignment_schedules)
}
