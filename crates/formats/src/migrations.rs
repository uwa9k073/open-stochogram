//! Version migrations for the native `.stochogram` envelope.
//!
//! Compatibility policy:
//! - the reader accepts every schema version up to [`crate::FORMAT_VERSION`];
//! - versions newer than this build are rejected with an explicit error;
//! - each older version is converted step by step into the current envelope;
//! - additive fields inside a version use `#[serde(default)]`, so older files
//!   that omit them keep loading.

use serde_json::Value;

use crate::{Envelope, FORMAT_VERSION, FormatError};

/// Converts a parsed envelope value from `version` to the current schema.
pub fn migrate(value: Value, version: u64) -> Result<Value, FormatError> {
    if version > FORMAT_VERSION as u64 {
        return Err(FormatError::UnsupportedVersion {
            found: version,
            supported: FORMAT_VERSION,
        });
    }
    let mut value = value;
    let mut current = version;
    while current < FORMAT_VERSION as u64 {
        match current {
            0 => value = migrate_v0_to_v1(value)?,
            _ => {
                return Err(FormatError::UnsupportedVersion {
                    found: current,
                    supported: FORMAT_VERSION,
                });
            }
        }
        current += 1;
    }
    Ok(value)
}

/// Version 0 was the pre-release layout that stored the raw project object at
/// the top level, without the `format`/`version` envelope.
fn migrate_v0_to_v1(value: Value) -> Result<Value, FormatError> {
    let project: domain::Project = serde_json::from_value(value)?;
    serde_json::to_value(Envelope::new(project)).map_err(Into::into)
}
