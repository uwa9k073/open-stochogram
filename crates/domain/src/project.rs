use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::{
    Assignment, AssignmentId, Calendar, CalendarId, Dependency, DependencyId, Resource, ResourceId,
    Task, TaskId,
};

/// A complete planning project.
///
/// The order of `tasks` is the persisted order. UI and reports should present tasks
/// in WBS order, obtained from [`Project::wbs_rows`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub start_date: NaiveDate,
    pub calendar_id: CalendarId,
    pub calendars: Vec<Calendar>,
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub resources: Vec<Resource>,
    #[serde(default)]
    pub assignments: Vec<Assignment>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

/// A task together with its zero-based outline depth in the WBS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WbsRow {
    pub id: TaskId,
    pub level: usize,
}

impl Project {
    /// Creates an empty project with the standard calendar and no tasks.
    pub fn new(name: impl Into<String>, start_date: NaiveDate) -> Self {
        let calendar_id = CalendarId(1);
        Self {
            name: name.into(),
            start_date,
            calendar_id,
            calendars: vec![Calendar::standard(calendar_id)],
            tasks: Vec::new(),
            resources: Vec::new(),
            assignments: Vec::new(),
            dependencies: Vec::new(),
        }
    }

    pub fn next_task_id(&self) -> TaskId {
        TaskId(self.tasks.iter().map(|task| task.id.0).max().unwrap_or(0) + 1)
    }

    pub fn next_resource_id(&self) -> ResourceId {
        ResourceId(
            self.resources
                .iter()
                .map(|resource| resource.id.0)
                .max()
                .unwrap_or(0)
                + 1,
        )
    }

    pub fn next_assignment_id(&self) -> AssignmentId {
        AssignmentId(
            self.assignments
                .iter()
                .map(|assignment| assignment.id.0)
                .max()
                .unwrap_or(0)
                + 1,
        )
    }

    pub fn next_dependency_id(&self) -> DependencyId {
        DependencyId(
            self.dependencies
                .iter()
                .map(|dependency| dependency.id.0)
                .max()
                .unwrap_or(0)
                + 1,
        )
    }

    pub fn next_calendar_id(&self) -> CalendarId {
        CalendarId(
            self.calendars
                .iter()
                .map(|calendar| calendar.id.0)
                .max()
                .unwrap_or(0)
                + 1,
        )
    }

    pub fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks.iter().find(|task| task.id == id)
    }

    pub fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|task| task.id == id)
    }

    pub fn resource(&self, id: ResourceId) -> Option<&Resource> {
        self.resources.iter().find(|resource| resource.id == id)
    }

    pub fn resource_mut(&mut self, id: ResourceId) -> Option<&mut Resource> {
        self.resources.iter_mut().find(|resource| resource.id == id)
    }

    pub fn calendar(&self, id: CalendarId) -> Option<&Calendar> {
        self.calendars.iter().find(|calendar| calendar.id == id)
    }

    pub fn calendar_mut(&mut self, id: CalendarId) -> Option<&mut Calendar> {
        self.calendars.iter_mut().find(|calendar| calendar.id == id)
    }

    pub fn has_children(&self, id: TaskId) -> bool {
        self.tasks.iter().any(|task| task.parent == Some(id))
    }

    pub fn is_summary(&self, id: TaskId) -> bool {
        self.has_children(id)
    }

    pub fn child_ids(&self, parent: Option<TaskId>) -> Vec<TaskId> {
        self.tasks
            .iter()
            .filter(|task| task.parent == parent)
            .map(|task| task.id)
            .collect()
    }

    /// Returns `id` and all of its descendants in WBS order. The input task is not included.
    pub fn descendants(&self, id: TaskId) -> Vec<TaskId> {
        let mut result = Vec::new();
        let mut stack = self.child_ids(Some(id));
        stack.reverse();
        let mut visited = HashSet::new();
        visited.insert(id);
        while let Some(current) = stack.pop() {
            if !visited.insert(current) {
                continue;
            }
            result.push(current);
            let children = self.child_ids(Some(current));
            for child in children.into_iter().rev() {
                stack.push(child);
            }
        }
        result
    }

    /// Flattens the task tree into display order (depth-first pre-order).
    ///
    /// For a validated project every task is visited exactly once. To stay safe on
    /// malformed in-memory data, unvisited tasks (orphans or cycles) are appended.
    pub fn wbs_rows(&self) -> Vec<WbsRow> {
        let mut children: HashMap<Option<TaskId>, Vec<TaskId>> = HashMap::new();
        for task in &self.tasks {
            children.entry(task.parent).or_default().push(task.id);
        }

        let mut rows = Vec::with_capacity(self.tasks.len());
        let mut visited = HashSet::new();
        for root in children.get(&None).cloned().unwrap_or_default() {
            self.push_wbs_subtree(root, 0, &children, &mut visited, &mut rows);
        }
        for task in &self.tasks {
            if !visited.contains(&task.id) {
                self.push_wbs_subtree(task.id, 0, &children, &mut visited, &mut rows);
            }
        }
        rows
    }

    fn push_wbs_subtree(
        &self,
        id: TaskId,
        level: usize,
        children: &HashMap<Option<TaskId>, Vec<TaskId>>,
        visited: &mut HashSet<TaskId>,
        rows: &mut Vec<WbsRow>,
    ) {
        if !visited.insert(id) {
            return;
        }
        rows.push(WbsRow { id, level });
        if let Some(child_ids) = children.get(&Some(id)) {
            for &child in child_ids {
                self.push_wbs_subtree(child, level + 1, children, visited, rows);
            }
        }
    }

    pub fn wbs_order(&self) -> Vec<TaskId> {
        self.wbs_rows().into_iter().map(|row| row.id).collect()
    }
}
