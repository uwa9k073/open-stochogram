use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::{CalendarId, TaskId};

/// Maximum accepted leaf duration: ten million working minutes (about 19,000 years).
pub const MAX_TASK_DURATION_MINUTES: i64 = 10_000_000;

/// Constraint applied to a leaf task's start or finish.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintType {
    #[default]
    AsSoonAsPossible,
    StartNoEarlierThan,
    StartNoLaterThan,
    MustStartOn,
    MustFinishOn,
    FinishNoEarlierThan,
    FinishNoLaterThan,
}

impl ConstraintType {
    pub fn requires_date(self) -> bool {
        !matches!(self, Self::AsSoonAsPossible)
    }

    pub fn allows_date(self) -> bool {
        self.requires_date()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AsSoonAsPossible => "As soon as possible",
            Self::StartNoEarlierThan => "Start no earlier than",
            Self::StartNoLaterThan => "Start no later than",
            Self::MustStartOn => "Must start on",
            Self::MustFinishOn => "Must finish on",
            Self::FinishNoEarlierThan => "Finish no earlier than",
            Self::FinishNoLaterThan => "Finish no later than",
        }
    }
}

/// A task or summary task.
///
/// `duration_minutes` is `None` for summary tasks (a task that has children) and
/// `Some(minutes)` for leaf tasks. A leaf with zero duration is a milestone.
/// Summary task dates are always computed by the scheduler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    pub name: String,
    #[serde(default)]
    pub notes: String,
    /// Parent summary task; `None` means a top-level task.
    #[serde(default)]
    pub parent: Option<TaskId>,
    pub duration_minutes: Option<i64>,
    #[serde(default)]
    pub constraint_type: ConstraintType,
    #[serde(default)]
    pub constraint_date: Option<NaiveDateTime>,
    /// Working calendar override. `None` uses the project calendar.
    #[serde(default)]
    pub calendar_id: Option<CalendarId>,
}

impl Task {
    pub fn new(id: TaskId, name: impl Into<String>, duration_minutes: i64) -> Self {
        Self {
            id,
            name: name.into(),
            notes: String::new(),
            parent: None,
            duration_minutes: Some(duration_minutes),
            constraint_type: ConstraintType::AsSoonAsPossible,
            constraint_date: None,
            calendar_id: None,
        }
    }

    pub fn is_milestone(&self) -> bool {
        self.duration_minutes == Some(0)
    }
}
