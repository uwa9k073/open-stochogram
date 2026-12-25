use serde::{Deserialize, Serialize};

use crate::{CalendarId, ResourceId, TaskId};

/// Maximum capacity accepted for a resource, in percent.
pub const MAX_RESOURCE_CAPACITY_PERCENT: u32 = 1000;

/// Maximum allocation of a single assignment, in percent.
pub const MAX_ASSIGNMENT_UNITS_PERCENT: u32 = 100;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    #[default]
    Work,
    Material,
}

impl ResourceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Work => "Work",
            Self::Material => "Material",
        }
    }
}

/// A resource available for assignment to leaf tasks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resource {
    pub id: ResourceId,
    pub name: String,
    #[serde(default)]
    pub kind: ResourceKind,
    /// Maximum simultaneous allocation, in percent. 100 means one full-time person.
    pub max_units_percent: u32,
    /// Working calendar for availability. `None` uses the project calendar.
    #[serde(default)]
    pub calendar_id: Option<CalendarId>,
}

impl Resource {
    pub fn work(id: ResourceId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            kind: ResourceKind::Work,
            max_units_percent: 100,
            calendar_id: None,
        }
    }
}

/// Allocation of a work resource to a leaf task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub id: crate::AssignmentId,
    pub task_id: TaskId,
    pub resource_id: ResourceId,
    pub units_percent: u32,
}
