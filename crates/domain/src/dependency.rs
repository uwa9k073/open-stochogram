use serde::{Deserialize, Serialize};

use crate::{DependencyId, TaskId};

/// Maximum absolute dependency lag: ten million working minutes.
pub const MAX_DEPENDENCY_LAG_MINUTES: i64 = 10_000_000;

/// The four classic dependency link types.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyType {
    #[default]
    FinishToStart,
    StartToStart,
    FinishToFinish,
    StartToFinish,
}

impl DependencyType {
    pub const ALL: [Self; 4] = [
        Self::FinishToStart,
        Self::StartToStart,
        Self::FinishToFinish,
        Self::StartToFinish,
    ];

    pub fn short_code(self) -> &'static str {
        match self {
            Self::FinishToStart => "FS",
            Self::StartToStart => "SS",
            Self::FinishToFinish => "FF",
            Self::StartToFinish => "SF",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FinishToStart => "Finish-to-start",
            Self::StartToStart => "Start-to-start",
            Self::FinishToFinish => "Finish-to-finish",
            Self::StartToFinish => "Start-to-finish",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::FinishToStart => Self::StartToStart,
            Self::StartToStart => Self::FinishToFinish,
            Self::FinishToFinish => Self::StartToFinish,
            Self::StartToFinish => Self::FinishToStart,
        }
    }
}

/// A directed link from predecessor to successor, with lag in working minutes.
///
/// Lag follows the scheduling calendar of the successor task. A lag may be negative
/// (a lead), but dependencies must still form an acyclic graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dependency {
    pub id: DependencyId,
    pub predecessor: TaskId,
    pub successor: TaskId,
    #[serde(default)]
    pub kind: DependencyType,
    #[serde(default)]
    pub lag_minutes: i64,
}

impl Dependency {
    pub fn new(
        id: DependencyId,
        predecessor: TaskId,
        successor: TaskId,
        kind: DependencyType,
        lag_minutes: i64,
    ) -> Self {
        Self {
            id,
            predecessor,
            successor,
            kind,
            lag_minutes,
        }
    }
}
