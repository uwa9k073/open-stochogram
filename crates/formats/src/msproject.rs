//! Microsoft Project XML (MSPDI) import and export.
//!
//! The reader accepts documents in the `http://schemas.microsoft.com/project`
//! namespace and maps the supported subset into the domain model. The writer
//! emits the same namespace so files can be opened by Microsoft Project and
//! ProjectLibre. Unknown elements are ignored on import, which keeps the reader
//! tolerant of files produced by different Project versions.

use std::collections::{BTreeMap, HashSet};

use chrono::{NaiveDate, NaiveDateTime};
use domain::{
    Assignment, AssignmentId, Calendar, CalendarId, ConstraintType, DaySchedule, Dependency,
    DependencyId, DependencyType, MINUTES_PER_DAY, Project, Resource, ResourceId, ResourceKind,
    Task, TaskId, validate,
};
use quick_xml::escape::escape;
use roxmltree::{Document as XmlDocument, Node};

use crate::{FormatError, clamp_percent};

/// XML namespace used by MS Project XML / MSPDI files.
pub const MSPROJECT_NAMESPACE: &str = "http://schemas.microsoft.com/project";
/// File extension for MS Project XML without the leading dot.
pub const XML_EXTENSION: &str = "xml";
/// Separator ProjectLibre (1.5.5+) writes between its Java data and an embedded
/// MS Project XML copy inside `.pod` files.
pub const POD_XML_SEPARATOR: &[u8] = b"@@@@@@@@@@ProjectLibreSeparator_MSXML@@@@@@@@@@";

/// Serializes a validated project as MS Project XML (UTF-8, indented).
pub fn serialize_xml(project: &Project) -> Result<String, FormatError> {
    validate(project)?;
    let mut xml = XmlBuilder::new();

    xml.text(1, "SaveVersion", "14");
    xml.text(1, "Name", &project.name);
    xml.text(1, "Title", &project.name);
    xml.text(1, "ScheduleFromStart", "1");
    xml.text(1, "StartDate", &format!("{}T00:00:00", project.start_date));
    xml.text_display(1, "CalendarUID", project.calendar_id.0);
    xml.text(1, "DefaultStartTime", "08:00:00");
    xml.text(1, "DefaultFinishTime", "17:00:00");
    xml.text(1, "MinutesPerDay", "480");
    xml.text(1, "MinutesPerWeek", "2400");
    xml.text(1, "DaysPerMonth", "20");

    xml.open(1, "Calendars");
    for calendar in &project.calendars {
        xml.write_calendar(calendar);
    }
    xml.close(1, "Calendars");

    xml.open(1, "Tasks");
    let rows = project.wbs_rows();
    for (row_index, row) in rows.iter().enumerate() {
        let Some(task) = project.task(row.id) else {
            continue;
        };
        let is_summary = project.has_children(task.id);
        let is_milestone = !is_summary && task.duration_minutes == Some(0);
        xml.open(2, "Task");
        xml.text_display(3, "UID", task.id.0);
        xml.text_display(3, "ID", row_index + 1);
        xml.text(3, "Name", &task.name);
        xml.text(3, "Type", "1");
        xml.text_display(3, "OutlineLevel", row.level + 1);
        xml.text(3, "Summary", if is_summary { "1" } else { "0" });
        if let Some(duration) = task.duration_minutes {
            xml.text(3, "Duration", &format_iso_duration(duration));
        }
        xml.text(3, "DurationFormat", "7");
        xml.text(3, "Milestone", if is_milestone { "1" } else { "0" });
        if !task.notes.is_empty() {
            xml.text(3, "Notes", &task.notes);
        }
        xml.text_display(3, "ConstraintType", CONSTRAINT_TO_MSP(task.constraint_type));
        if let Some(date) = task.constraint_date {
            xml.text(
                3,
                "ConstraintDate",
                &date.format("%Y-%m-%dT%H:%M:%S").to_string(),
            );
        }
        if let Some(calendar_id) = task.calendar_id {
            xml.text_display(3, "CalendarUID", calendar_id.0);
        }
        for dependency in project
            .dependencies
            .iter()
            .filter(|dependency| dependency.successor == task.id)
        {
            xml.open(3, "PredecessorLink");
            xml.text_display(4, "PredecessorUID", dependency.predecessor.0);
            xml.text_display(4, "Type", DEPENDENCY_TO_MSP(dependency.kind));
            xml.text_display(4, "LinkLag", dependency.lag_minutes.saturating_mul(10));
            xml.text(4, "LagFormat", "3");
            xml.close(3, "PredecessorLink");
        }
        xml.close(2, "Task");
    }
    xml.close(1, "Tasks");

    xml.open(1, "Resources");
    for (index, resource) in project.resources.iter().enumerate() {
        xml.open(2, "Resource");
        xml.text_display(3, "UID", resource.id.0);
        xml.text_display(3, "ID", index + 1);
        xml.text(3, "Name", &resource.name);
        xml.text(
            3,
            "Type",
            match resource.kind {
                ResourceKind::Material => "0",
                ResourceKind::Work => "1",
            },
        );
        xml.text(3, "MaxUnits", &format_fraction(resource.max_units_percent));
        if let Some(calendar_id) = resource.calendar_id {
            xml.text_display(3, "CalendarUID", calendar_id.0);
        }
        xml.close(2, "Resource");
    }
    xml.close(1, "Resources");

    xml.open(1, "Assignments");
    for assignment in &project.assignments {
        xml.open(2, "Assignment");
        xml.text_display(3, "UID", assignment.id.0);
        xml.text_display(3, "TaskUID", assignment.task_id.0);
        xml.text_display(3, "ResourceUID", assignment.resource_id.0);
        xml.text(3, "Units", &format_fraction(assignment.units_percent));
        xml.close(2, "Assignment");
    }
    xml.close(1, "Assignments");

    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!("<Project xmlns=\"{MSPROJECT_NAMESPACE}\">\n"));
    out.push_str(&xml.body);
    out.push_str("</Project>\n");
    Ok(out)
}

fn format_fraction(percent: u32) -> String {
    let value = percent as f64 / 100.0;
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        let mut text = format!("{value:.4}");
        while text.ends_with('0') {
            text.pop();
        }
        text
    }
}

/// Parses and validates an MS Project XML document.
pub fn parse_xml(bytes: &[u8]) -> Result<Project, FormatError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| FormatError::Xml(format!("document is not valid UTF-8: {error}")))?;
    let document = XmlDocument::parse(text)
        .map_err(|error| FormatError::Xml(format!("malformed XML: {error}")))?;
    let root = document.root_element();
    if root.tag_name().name() != "Project" {
        return Err(FormatError::Xml(format!(
            "expected <Project> root element, found <{}>",
            root.tag_name().name()
        )));
    }
    if root.tag_name().namespace() != Some(MSPROJECT_NAMESPACE) {
        return Err(FormatError::Xml(format!(
            "expected namespace {MSPROJECT_NAMESPACE}, found {}",
            root.tag_name().namespace().unwrap_or("(none)")
        )));
    }

    let calendars = parse_calendars(root)?;
    let calendar_ids: HashSet<CalendarId> = calendars.iter().map(|calendar| calendar.id).collect();
    let project_calendar_id = parse_u64_text(child_text(root, "CalendarUID"))
        .map(CalendarId)
        .filter(|id| calendar_ids.contains(id))
        .or_else(|| calendars.first().map(|calendar| calendar.id))
        .unwrap_or(CalendarId(1));

    let name = child_text(root, "Name")
        .or_else(|| child_text(root, "Title"))
        .unwrap_or("Imported project")
        .to_owned();
    let start_text = child_text(root, "StartDate")
        .ok_or_else(|| FormatError::Xml("Project/StartDate is missing".to_owned()))?;
    let start_date = parse_msp_datetime(start_text, "Project/StartDate")?.date();

    let (tasks, dependencies) = parse_tasks(root, project_calendar_id, &calendar_ids)?;
    let resources = parse_resources(root, project_calendar_id, &calendar_ids)?;
    let summary_ids: HashSet<TaskId> = tasks
        .iter()
        .filter(|task| task.duration_minutes.is_none())
        .map(|task| task.id)
        .collect();
    let assignments = parse_assignments(root, &tasks, &resources, &summary_ids)?;

    let project = Project {
        name,
        start_date,
        calendar_id: project_calendar_id,
        calendars,
        tasks,
        resources,
        assignments,
        dependencies,
    };
    validate(&project)?;
    Ok(project)
}

fn parse_calendars(root: Node<'_, '_>) -> Result<Vec<Calendar>, FormatError> {
    let mut calendars = Vec::new();
    if let Some(calendars_node) = child(root, "Calendars") {
        for node in element_children(calendars_node, "Calendar") {
            calendars.push(parse_calendar(node)?);
        }
    }
    if calendars.is_empty() {
        let mut standard = Calendar::standard(CalendarId(1));
        standard.name = "Standard".to_owned();
        calendars.push(standard);
    }
    Ok(calendars)
}

fn parse_calendar(node: Node<'_, '_>) -> Result<Calendar, FormatError> {
    let id = parse_u64_text(child_text(node, "UID"))
        .map(CalendarId)
        .ok_or_else(|| FormatError::Xml("Calendar/UID is missing or invalid".to_owned()))?;
    let name = child_text(node, "Name")
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("Calendar")
        .to_owned();

    let mut calendar = Calendar {
        id,
        name,
        week: std::array::from_fn(|_| DaySchedule::non_working()),
        exceptions: BTreeMap::new(),
    };
    let mut found_week_day = false;

    if let Some(week_days) = child(node, "WeekDays") {
        for week_day in element_children(week_days, "WeekDay") {
            let day_type = parse_u64_text(child_text(week_day, "DayType")).unwrap_or(0);
            let day_working = parse_bool(child_text(week_day, "DayWorking")).unwrap_or(true);
            let schedule = if day_working {
                parse_working_times(week_day)?.unwrap_or_default()
            } else {
                DaySchedule::non_working()
            };
            if let Some(period) = child(week_day, "TimePeriod") {
                let (from, to) = parse_period_range(period)?;
                for_each_date(from, to, |date| {
                    calendar.exceptions.insert(date, schedule.clone());
                })?;
                continue;
            }
            if let Some(index) = weekday_index_from_msp(day_type) {
                calendar.week[index] = schedule;
                found_week_day = true;
            }
        }
    }
    if !found_week_day && calendar.exceptions.is_empty() {
        calendar.week = Calendar::standard(id).week;
    }

    if let Some(exceptions) = child(node, "Exceptions") {
        for exception in element_children(exceptions, "Exception") {
            let Some(period) = child(exception, "TimePeriod") else {
                continue;
            };
            let (from, to) = parse_period_range(period)?;
            let day_working = parse_bool(child_text(exception, "DayWorking")).unwrap_or(false);
            let schedule = if day_working {
                parse_working_times(exception)?.unwrap_or_default()
            } else {
                DaySchedule::non_working()
            };
            for_each_date(from, to, |date| {
                calendar.exceptions.insert(date, schedule.clone());
            })?;
        }
    }
    // ProjectLibre exports auxiliary "imported" calendars whose week is entirely
    // non-working. The domain requires at least one working weekday, and these
    // calendars are usually unused, so keep them loadable with the standard week.
    if !calendar.has_working_week() {
        calendar.week = Calendar::standard(id).week;
    }
    Ok(calendar)
}

fn parse_working_times(node: Node<'_, '_>) -> Result<Option<DaySchedule>, FormatError> {
    let Some(working_times) = child(node, "WorkingTimes") else {
        return Ok(None);
    };
    let mut intervals = Vec::new();
    for working_time in element_children(working_times, "WorkingTime") {
        let Some(from) = child_text(working_time, "FromTime") else {
            continue;
        };
        let Some(to) = child_text(working_time, "ToTime") else {
            continue;
        };
        let start = parse_time_minutes(from)?;
        let end = parse_time_minutes(to)?;
        intervals.push(normalize_working_interval(start, end));
    }
    // Some exporters list the last night-shift interval before earlier ones.
    intervals.sort_unstable();
    let schedule = DaySchedule::try_new(intervals)
        .map_err(|reason| FormatError::Xml(format!("invalid WorkingTimes: {reason}")))?;
    Ok(Some(schedule))
}

/// Interprets ProjectLibre/MS Project conventions for midnight:
/// `00:00:00`–`00:00:00` means a 24-hour working day, and an end of
/// `00:00:00` with a non-zero start (for example `23:00`–`00:00`) means
/// midnight at the end of that day.
fn normalize_working_interval(start: u16, end: u16) -> (u16, u16) {
    match (start, end) {
        (0, 0) => (0, MINUTES_PER_DAY),
        (start, 0) => (start, MINUTES_PER_DAY),
        _ => (start, end),
    }
}

fn weekday_index_from_msp(day_type: u64) -> Option<usize> {
    match day_type {
        2 => Some(0),
        3 => Some(1),
        4 => Some(2),
        5 => Some(3),
        6 => Some(4),
        7 => Some(5),
        1 => Some(6),
        _ => None,
    }
}

fn msp_day_type(weekday_index: usize) -> u64 {
    if weekday_index == 6 {
        1
    } else {
        weekday_index as u64 + 2
    }
}

struct RawTask {
    id: TaskId,
    name: String,
    notes: String,
    outline_level: usize,
    duration: Option<i64>,
    constraint_type: ConstraintType,
    constraint_date: Option<NaiveDateTime>,
    calendar_id: Option<CalendarId>,
    predecessor_links: Vec<RawPredecessorLink>,
}

struct RawPredecessorLink {
    predecessor: TaskId,
    kind: DependencyType,
    lag_minutes: i64,
}

fn parse_tasks(
    root: Node<'_, '_>,
    project_calendar_id: CalendarId,
    calendar_ids: &HashSet<CalendarId>,
) -> Result<(Vec<Task>, Vec<Dependency>), FormatError> {
    let mut raw_tasks = Vec::new();
    if let Some(tasks_node) = child(root, "Tasks") {
        for node in element_children(tasks_node, "Task") {
            if parse_bool(child_text(node, "IsNull")).unwrap_or(false) {
                continue;
            }
            let id_value = parse_u64_text(child_text(node, "UID"))
                .or_else(|| parse_u64_text(child_text(node, "ID")));
            let Some(id_value) = id_value else {
                continue;
            };
            // UID 0 is the project summary task in MS Project exports.
            if id_value == 0 {
                continue;
            }
            let id = TaskId(id_value);
            let name = child_text(node, "Name").unwrap_or_default().to_owned();
            let notes = child_text(node, "Notes").unwrap_or_default().to_owned();
            let outline_level = parse_u64_text(child_text(node, "OutlineLevel"))
                .map(|level| (level as usize).max(1))
                .unwrap_or(1);
            let duration = match child_text(node, "Duration") {
                Some(text) => Some(parse_iso_duration_minutes(text)?),
                None => None,
            };
            let constraint_type = match parse_u64_text(child_text(node, "ConstraintType")) {
                Some(2) => ConstraintType::MustStartOn,
                Some(3) => ConstraintType::MustFinishOn,
                Some(4) => ConstraintType::StartNoEarlierThan,
                Some(5) => ConstraintType::StartNoLaterThan,
                Some(6) => ConstraintType::FinishNoEarlierThan,
                Some(7) => ConstraintType::FinishNoLaterThan,
                // 0 = ASAP, 1 = ALAP. ALAP is not represented in the domain yet.
                _ => ConstraintType::AsSoonAsPossible,
            };
            let constraint_date = if constraint_type.requires_date()
                && let Some(text) = child_text(node, "ConstraintDate")
            {
                Some(parse_msp_datetime(text, "Task/ConstraintDate")?)
            } else {
                None
            };
            let calendar_id = parse_u64_text(child_text(node, "CalendarUID"))
                .map(CalendarId)
                .filter(|id| *id != project_calendar_id && calendar_ids.contains(id));

            let mut predecessor_links = Vec::new();
            for link in element_children(node, "PredecessorLink") {
                let Some(predecessor) =
                    parse_u64_text(child_text(link, "PredecessorUID")).map(TaskId)
                else {
                    continue;
                };
                let kind = match parse_u64_text(child_text(link, "Type")).unwrap_or(1) {
                    0 => DependencyType::FinishToFinish,
                    2 => DependencyType::StartToFinish,
                    3 => DependencyType::StartToStart,
                    _ => DependencyType::FinishToStart,
                };
                let lag_tenths = parse_i64_text(child_text(link, "LinkLag")).unwrap_or(0);
                let lag_minutes = (lag_tenths as f64 / 10.0).round() as i64;
                predecessor_links.push(RawPredecessorLink {
                    predecessor,
                    kind,
                    lag_minutes,
                });
            }
            raw_tasks.push(RawTask {
                id,
                name,
                notes,
                outline_level,
                duration,
                constraint_type,
                constraint_date,
                calendar_id,
                predecessor_links,
            });
        }
    }

    // Rebuild the parent hierarchy from OutlineLevel in document order.
    let mut parents: Vec<Option<TaskId>> = vec![None; raw_tasks.len()];
    let mut stack: Vec<(usize, TaskId)> = Vec::new();
    for (index, raw) in raw_tasks.iter().enumerate() {
        while let Some((level, _)) = stack.last()
            && *level >= raw.outline_level
        {
            stack.pop();
        }
        parents[index] = stack.last().map(|(_, id)| *id);
        stack.push((raw.outline_level, raw.id));
    }

    let mut has_children = std::collections::HashSet::new();
    for parent in parents.iter().flatten() {
        has_children.insert(*parent);
    }

    let raw_task_ids: HashSet<TaskId> = raw_tasks.iter().map(|raw| raw.id).collect();

    // Map each summary task to its leaf descendants. ProjectLibre commonly links
    // summary phases (for example "phase 1 -> phase 2"); the domain rejects
    // dependencies on summary tasks, so Finish-to-Start links are expanded to
    // equivalent leaf-to-leaf links. Other summary link types are dropped.
    let mut children_of: std::collections::HashMap<TaskId, Vec<TaskId>> =
        std::collections::HashMap::new();
    for (index, raw) in raw_tasks.iter().enumerate() {
        if let Some(parent) = parents[index] {
            children_of.entry(parent).or_default().push(raw.id);
        }
    }
    let mut leaves_by_summary: std::collections::HashMap<TaskId, Vec<TaskId>> =
        std::collections::HashMap::new();
    for raw in raw_tasks.iter().rev() {
        if !has_children.contains(&raw.id) {
            continue;
        }
        let mut leaves = Vec::new();
        if let Some(children) = children_of.get(&raw.id) {
            for child in children {
                if has_children.contains(child) {
                    if let Some(nested) = leaves_by_summary.get(child) {
                        leaves.extend(nested.iter().copied());
                    }
                } else {
                    leaves.push(*child);
                }
            }
        }
        leaves_by_summary.insert(raw.id, leaves);
    }

    // When a phase has an internal FS chain, only its first leaf needs to be
    // linked after a predecessor phase and only its last leaf needs to precede
    // a successor phase. This keeps expanded links equivalent yet minimal.
    let mut summary_starts: std::collections::HashMap<TaskId, Vec<TaskId>> =
        std::collections::HashMap::new();
    let mut summary_finishes: std::collections::HashMap<TaskId, Vec<TaskId>> =
        std::collections::HashMap::new();
    for (summary_id, leaves) in &leaves_by_summary {
        let leaf_set: HashSet<TaskId> = leaves.iter().copied().collect();
        let mut blocked_starts: HashSet<TaskId> = HashSet::new();
        let mut blocked_finishes: HashSet<TaskId> = HashSet::new();
        for raw in &raw_tasks {
            if !leaf_set.contains(&raw.id) {
                continue;
            }
            for link in &raw.predecessor_links {
                if link.kind == DependencyType::FinishToStart
                    && link.lag_minutes >= 0
                    && leaf_set.contains(&link.predecessor)
                {
                    blocked_starts.insert(raw.id);
                    blocked_finishes.insert(link.predecessor);
                }
            }
        }
        let starts: Vec<TaskId> = leaves
            .iter()
            .copied()
            .filter(|id| !blocked_starts.contains(id))
            .collect();
        let finishes: Vec<TaskId> = leaves
            .iter()
            .copied()
            .filter(|id| !blocked_finishes.contains(id))
            .collect();
        summary_starts.insert(
            *summary_id,
            if starts.is_empty() {
                leaves.clone()
            } else {
                starts
            },
        );
        summary_finishes.insert(
            *summary_id,
            if finishes.is_empty() {
                leaves.clone()
            } else {
                finishes
            },
        );
    }

    let mut tasks = Vec::with_capacity(raw_tasks.len());
    let mut dependencies = Vec::new();
    let mut next_dependency_id = 1u64;
    let mut seen_dependencies = HashSet::new();
    let mut add_dependency = |predecessor: TaskId, successor: TaskId, kind, lag_minutes: i64| {
        if predecessor == successor
            || !raw_task_ids.contains(&predecessor)
            || !raw_task_ids.contains(&successor)
            || !seen_dependencies.insert((predecessor, successor))
        {
            return;
        }
        dependencies.push(Dependency::new(
            DependencyId(next_dependency_id),
            predecessor,
            successor,
            kind,
            lag_minutes,
        ));
        next_dependency_id += 1;
    };
    for (index, raw) in raw_tasks.into_iter().enumerate() {
        let is_summary = has_children.contains(&raw.id);
        let duration_minutes = if is_summary {
            None
        } else {
            Some(raw.duration.unwrap_or(0))
        };
        for link in raw.predecessor_links {
            let predecessor_is_summary = has_children.contains(&link.predecessor);
            let successor_is_summary = has_children.contains(&raw.id);
            if !predecessor_is_summary && !successor_is_summary {
                add_dependency(link.predecessor, raw.id, link.kind, link.lag_minutes);
            } else if link.kind == DependencyType::FinishToStart {
                let predecessors: Vec<TaskId> = if predecessor_is_summary {
                    summary_finishes
                        .get(&link.predecessor)
                        .cloned()
                        .unwrap_or_default()
                } else {
                    vec![link.predecessor]
                };
                let successors: Vec<TaskId> = if successor_is_summary {
                    summary_starts.get(&raw.id).cloned().unwrap_or_default()
                } else {
                    vec![raw.id]
                };
                for predecessor in &predecessors {
                    for successor in &successors {
                        add_dependency(*predecessor, *successor, link.kind, link.lag_minutes);
                    }
                }
            }
        }
        tasks.push(Task {
            id: raw.id,
            name: raw.name,
            notes: raw.notes,
            parent: parents[index],
            duration_minutes,
            constraint_type: raw.constraint_type,
            constraint_date: raw.constraint_date,
            calendar_id: raw.calendar_id,
        });
    }

    Ok((tasks, dependencies))
}

fn parse_resources(
    root: Node<'_, '_>,
    project_calendar_id: CalendarId,
    calendar_ids: &HashSet<CalendarId>,
) -> Result<Vec<Resource>, FormatError> {
    let mut resources = Vec::new();
    let Some(resources_node) = child(root, "Resources") else {
        return Ok(resources);
    };
    for node in element_children(resources_node, "Resource") {
        if parse_bool(child_text(node, "IsNull")).unwrap_or(false) {
            continue;
        }
        let Some(id_value) = parse_u64_text(child_text(node, "UID"))
            .or_else(|| parse_u64_text(child_text(node, "ID")))
        else {
            continue;
        };
        if id_value == 0 {
            continue;
        }
        let name = child_text(node, "Name").unwrap_or_default().to_owned();
        let kind = match parse_u64_text(child_text(node, "Type")).unwrap_or(1) {
            0 => ResourceKind::Material,
            _ => ResourceKind::Work,
        };
        let max_units_percent = match child_text(node, "MaxUnits") {
            Some(text) => {
                clamp_percent(parse_f64_text(text, "Resource/MaxUnits")? * 100.0, 1, 1000)
            }
            None => 100,
        };
        // ProjectLibre may reference per-resource calendar UIDs that are not
        // included in the XML `Calendars` list; fall back to the project calendar.
        let calendar_id = parse_u64_text(child_text(node, "CalendarUID"))
            .map(CalendarId)
            .filter(|id| *id != project_calendar_id && calendar_ids.contains(id));
        resources.push(Resource {
            id: ResourceId(id_value),
            name,
            kind,
            max_units_percent,
            calendar_id,
        });
    }
    Ok(resources)
}

fn parse_assignments(
    root: Node<'_, '_>,
    tasks: &[Task],
    resources: &[Resource],
    summary_ids: &HashSet<TaskId>,
) -> Result<Vec<Assignment>, FormatError> {
    let mut assignments = Vec::new();
    let Some(assignments_node) = child(root, "Assignments") else {
        return Ok(assignments);
    };
    let task_ids: HashSet<TaskId> = tasks.iter().map(|task| task.id).collect();
    let work_resources: HashSet<ResourceId> = resources
        .iter()
        .filter(|resource| resource.kind == ResourceKind::Work)
        .map(|resource| resource.id)
        .collect();
    let mut used_ids: HashSet<AssignmentId> = HashSet::new();
    let mut seen_pairs: HashSet<(TaskId, ResourceId)> = HashSet::new();
    let mut next_id = 1u64;
    for node in element_children(assignments_node, "Assignment") {
        let Some(task_uid) = parse_u64_text(child_text(node, "TaskUID")) else {
            continue;
        };
        let Some(resource_uid) = parse_u64_text(child_text(node, "ResourceUID")) else {
            // Negative resource IDs like -65535 denote "unassigned" in MSPDI.
            continue;
        };
        let task_id = TaskId(task_uid);
        let resource_id = ResourceId(resource_uid);
        if !task_ids.contains(&task_id)
            || summary_ids.contains(&task_id)
            || !work_resources.contains(&resource_id)
        {
            // The domain schedules assignments on leaf tasks for work resources only.
            continue;
        }
        if !seen_pairs.insert((task_id, resource_id)) {
            continue;
        }
        let raw_id = parse_u64_text(child_text(node, "UID")).unwrap_or(0);
        let assignment_id = if raw_id != 0 && used_ids.insert(AssignmentId(raw_id)) {
            AssignmentId(raw_id)
        } else {
            loop {
                if used_ids.insert(AssignmentId(next_id)) {
                    break AssignmentId(next_id);
                }
                next_id += 1;
            }
        };
        next_id = next_id.max(assignment_id.0.saturating_add(1));
        let units_percent = match child_text(node, "Units") {
            Some(text) => {
                let units = parse_f64_text(text, "Assignment/Units")?;
                // MSPDI Units are a fraction of 100% (1.0 = 100%).
                clamp_percent(units * 100.0, 1, 100)
            }
            None => 100,
        };
        assignments.push(Assignment {
            id: assignment_id,
            task_id,
            resource_id,
            units_percent,
        });
    }
    Ok(assignments)
}

/// Extracts the embedded MS Project XML document from a ProjectLibre `.pod` file.
///
/// Since ProjectLibre 1.5.5 the format stores its Java data followed by
/// [`POD_XML_SEPARATOR`] and a full MSPDI copy of the project. Older `.pod`
/// files (and OpenProj files) do not contain that copy and yield `None`.
pub fn extract_pod_xml(bytes: &[u8]) -> Option<&[u8]> {
    let separator_start = rfind_subslice(bytes, POD_XML_SEPARATOR)?;
    let mut payload = &bytes[separator_start + POD_XML_SEPARATOR.len()..];
    while let Some((first, rest)) = payload.split_first() {
        if *first == 0 || first.is_ascii_whitespace() {
            payload = rest;
        } else {
            break;
        }
    }
    if !payload.starts_with(b"<") {
        let declaration = find_subslice(payload, b"<?xml");
        let project = find_subslice(payload, b"<Project");
        let start = match (declaration, project) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => return None,
        };
        payload = &payload[start..];
    }
    if let Some(close) = rfind_subslice(payload, b"</Project>") {
        payload = &payload[..close + b"</Project>".len()];
    }
    Some(payload)
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn rfind_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

fn for_each_date(
    from: NaiveDate,
    to: NaiveDate,
    mut apply: impl FnMut(NaiveDate),
) -> Result<(), FormatError> {
    if to < from {
        return Err(FormatError::Xml(format!(
            "calendar exception ends before it starts ({from} .. {to})"
        )));
    }
    let mut date = from;
    let mut guard = 0usize;
    loop {
        apply(date);
        if date == to {
            break;
        }
        guard += 1;
        if guard > 36_600 {
            return Err(FormatError::Xml(
                "calendar exception range is unreasonably long".to_owned(),
            ));
        }
        date = date
            .succ_opt()
            .ok_or_else(|| FormatError::Xml("calendar exception date overflow".to_owned()))?;
    }
    Ok(())
}

fn parse_period_range(period: Node<'_, '_>) -> Result<(NaiveDate, NaiveDate), FormatError> {
    let from_text = child_text(period, "FromDate")
        .ok_or_else(|| FormatError::Xml("TimePeriod/FromDate is missing".to_owned()))?;
    let from = parse_msp_datetime(from_text, "TimePeriod/FromDate")?.date();
    let to = match child_text(period, "ToDate") {
        Some(text) => parse_msp_datetime(text, "TimePeriod/ToDate")?.date(),
        None => from,
    };
    Ok((from, to))
}

fn parse_msp_datetime(text: &str, context: &str) -> Result<NaiveDateTime, FormatError> {
    let text = text.trim();
    if let Ok(datetime) = chrono::DateTime::parse_from_rfc3339(text) {
        return Ok(datetime.naive_utc());
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(datetime) = NaiveDateTime::parse_from_str(text, format) {
            return Ok(datetime);
        }
    }
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Ok(date.and_hms_opt(0, 0, 0).expect("midnight is valid"));
    }
    Err(FormatError::Xml(format!(
        "invalid date/time in {context}: '{text}'"
    )))
}

fn parse_time_minutes(text: &str) -> Result<u16, FormatError> {
    let text = text.trim();
    let mut parts = text.split(':');
    let hours = parts
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .ok_or_else(|| FormatError::Xml(format!("invalid time '{text}'")))?;
    let minutes = parts
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .unwrap_or(0);
    let seconds = parts
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .unwrap_or(0);
    if minutes >= 60 || seconds >= 60 || hours > 24 || (hours == 24 && (minutes > 0 || seconds > 0))
    {
        return Err(FormatError::Xml(format!("invalid time '{text}'")));
    }
    Ok((hours * 60 + minutes) as u16)
}

fn parse_iso_duration_minutes(text: &str) -> Result<i64, FormatError> {
    let text = text.trim();
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let Some(rest) = rest.strip_prefix('P') else {
        return Err(FormatError::Xml(format!(
            "invalid ISO 8601 duration '{text}'"
        )));
    };
    let mut in_time = false;
    let mut number = String::new();
    let mut total_minutes = 0i64;
    let mut saw_component = false;
    for ch in rest.chars() {
        if ch == 'T' {
            in_time = true;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            number.push(ch);
            continue;
        }
        let value: f64 = number
            .parse()
            .map_err(|_| FormatError::Xml(format!("invalid ISO 8601 duration '{text}'")))?;
        number.clear();
        if !in_time && (ch == 'Y' || ch == 'M') {
            return Err(FormatError::Xml(format!(
                "unsupported year/month component in duration '{text}'"
            )));
        }
        let minutes = match (in_time, ch) {
            (false, 'W') => value * 7.0 * 24.0 * 60.0,
            (false, 'D') => value * 24.0 * 60.0,
            (true, 'H') => value * 60.0,
            (true, 'M') => value,
            (true, 'S') => value / 60.0,
            _ => {
                return Err(FormatError::Xml(format!(
                    "invalid ISO 8601 duration '{text}'"
                )));
            }
        };
        total_minutes += minutes.round() as i64;
        saw_component = true;
    }
    if !number.is_empty() || !saw_component {
        return Err(FormatError::Xml(format!(
            "invalid ISO 8601 duration '{text}'"
        )));
    }
    Ok(if negative {
        -total_minutes
    } else {
        total_minutes
    })
}

fn format_iso_duration(minutes: i64) -> String {
    let sign = if minutes < 0 { "-" } else { "" };
    let minutes = minutes.unsigned_abs();
    let hours = minutes / 60;
    let mins = minutes % 60;
    format!("{sign}PT{hours}H{mins}M0S")
}

fn format_time_minutes(minutes: u16) -> String {
    format!("{:02}:{:02}:00", minutes / 60, minutes % 60)
}

fn parse_bool(text: Option<&str>) -> Option<bool> {
    match text?.trim().to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

fn parse_u64_text(text: Option<&str>) -> Option<u64> {
    text?.trim().parse::<u64>().ok()
}

fn parse_i64_text(text: Option<&str>) -> Option<i64> {
    text?.trim().parse::<i64>().ok()
}

fn parse_f64_text(text: &str, context: &str) -> Result<f64, FormatError> {
    let value = text
        .trim()
        .parse::<f64>()
        .map_err(|_| FormatError::Xml(format!("invalid number in {context}: '{text}'")))?;
    if !value.is_finite() {
        return Err(FormatError::Xml(format!(
            "invalid number in {context}: '{text}'"
        )));
    }
    Ok(value)
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
}

fn child_text<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(node, name)
        .and_then(|child| child.text())
        .map(str::trim)
}

fn element_children<'a, 'input>(
    node: Node<'a, 'input>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children()
        .filter(move |child| child.is_element() && child.tag_name().name() == name)
}

const CONSTRAINT_TO_MSP: fn(ConstraintType) -> u8 = |constraint| match constraint {
    ConstraintType::AsSoonAsPossible => 0,
    ConstraintType::MustStartOn => 2,
    ConstraintType::MustFinishOn => 3,
    ConstraintType::StartNoEarlierThan => 4,
    ConstraintType::StartNoLaterThan => 5,
    ConstraintType::FinishNoEarlierThan => 6,
    ConstraintType::FinishNoLaterThan => 7,
};

const DEPENDENCY_TO_MSP: fn(DependencyType) -> u8 = |kind| match kind {
    DependencyType::FinishToFinish => 0,
    DependencyType::FinishToStart => 1,
    DependencyType::StartToFinish => 2,
    DependencyType::StartToStart => 3,
};

struct XmlBuilder {
    body: String,
}

impl XmlBuilder {
    fn new() -> Self {
        Self {
            body: String::new(),
        }
    }

    fn indent(&mut self, depth: usize) {
        for _ in 0..depth {
            self.body.push_str("  ");
        }
    }

    fn open(&mut self, depth: usize, tag: &str) {
        self.indent(depth);
        self.body.push('<');
        self.body.push_str(tag);
        self.body.push_str(">\n");
    }

    fn close(&mut self, depth: usize, tag: &str) {
        self.indent(depth);
        self.body.push_str("</");
        self.body.push_str(tag);
        self.body.push_str(">\n");
    }

    fn text(&mut self, depth: usize, tag: &str, value: &str) {
        self.indent(depth);
        self.body.push('<');
        self.body.push_str(tag);
        self.body.push('>');
        self.body.push_str(&escape(value));
        self.body.push_str("</");
        self.body.push_str(tag);
        self.body.push_str(">\n");
    }

    fn text_display(&mut self, depth: usize, tag: &str, value: impl std::fmt::Display) {
        self.text(depth, tag, &value.to_string());
    }

    fn write_working_times(&mut self, depth: usize, schedule: &DaySchedule) {
        if schedule.intervals.is_empty() {
            return;
        }
        self.open(depth, "WorkingTimes");
        for interval in &schedule.intervals {
            self.open(depth + 1, "WorkingTime");
            self.text(
                depth + 2,
                "FromTime",
                &format_time_minutes(interval.start_minute),
            );
            self.text(
                depth + 2,
                "ToTime",
                &format_time_minutes(interval.end_minute),
            );
            self.close(depth + 1, "WorkingTime");
        }
        self.close(depth, "WorkingTimes");
    }

    fn write_calendar(&mut self, calendar: &Calendar) {
        self.open(2, "Calendar");
        self.text_display(3, "UID", calendar.id.0);
        self.text(3, "Name", &calendar.name);
        self.text(3, "IsBaseCalendar", "1");
        self.text(3, "BaseCalendarUID", "-1");
        self.open(3, "WeekDays");
        // MS Project day types: 1=Sunday, 2=Monday, ..., 7=Saturday.
        for day_type in 1..=7u64 {
            let weekday_index = match day_type {
                2 => 0,
                3 => 1,
                4 => 2,
                5 => 3,
                6 => 4,
                7 => 5,
                _ => 6,
            };
            let schedule = &calendar.week[weekday_index];
            self.open(4, "WeekDay");
            self.text_display(5, "DayType", msp_day_type(weekday_index));
            self.text(
                5,
                "DayWorking",
                if schedule.is_working_day() { "1" } else { "0" },
            );
            if schedule.is_working_day() {
                self.write_working_times(5, schedule);
            }
            self.close(4, "WeekDay");
        }
        self.close(3, "WeekDays");
        if !calendar.exceptions.is_empty() {
            self.open(3, "Exceptions");
            for (date, schedule) in &calendar.exceptions {
                self.open(4, "Exception");
                self.text(5, "EnteredByOccurrences", "0");
                self.open(5, "TimePeriod");
                self.text(6, "FromDate", &format!("{date}T00:00:00"));
                self.text(6, "ToDate", &format!("{date}T23:59:00"));
                self.close(5, "TimePeriod");
                self.text(5, "Name", "Exception");
                self.text(5, "Type", "1");
                self.text(
                    5,
                    "DayWorking",
                    if schedule.is_working_day() { "1" } else { "0" },
                );
                if schedule.is_working_day() {
                    self.write_working_times(5, schedule);
                }
                self.close(4, "Exception");
            }
            self.close(3, "Exceptions");
        }
        self.close(2, "Calendar");
    }
}
