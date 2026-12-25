//! Project file formats for Open Stochogram.
//!
//! The native format is a versioned JSON envelope with a single `project` payload.
//! Saving is transactional: the complete document is serialized and validated in
//! memory first, written to a temporary file next to the target, flushed, and only
//! then renamed over the destination. A failed save never truncates an existing
//! project file.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use domain::{Project, ValidationErrors, validate};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Value stored in the envelope's `format` field.
pub const FORMAT_TAG: &str = "open-stochogram";
/// Current schema version of the native format.
pub const FORMAT_VERSION: u32 = 1;
/// Native file extension without the leading dot.
pub const NATIVE_EXTENSION: &str = "stochogram";

/// Top-level document written to `.stochogram` files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub format: String,
    pub version: u32,
    pub project: Project,
}

impl Envelope {
    pub fn new(project: Project) -> Self {
        Self {
            format: FORMAT_TAG.to_owned(),
            version: FORMAT_VERSION,
            project,
        }
    }
}

/// Errors produced while reading, validating or writing a project file.
#[derive(Debug, Error)]
pub enum FormatError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid project file: {0}")]
    Json(String),

    #[error("unsupported file format: expected {expected}, found {actual}")]
    UnsupportedFormat { expected: String, actual: String },

    #[error("unsupported file format version {found}; this build supports version {supported}")]
    UnsupportedVersion { found: u64, supported: u32 },

    #[error("project data is invalid: {0}")]
    Validation(#[from] ValidationErrors),

    #[error("unsupported import format for {}: only .{NATIVE_EXTENSION} files are supported", path.display())]
    UnsupportedExtension { path: PathBuf },

    #[error("target path has no file name: {}", path.display())]
    MissingFileName { path: PathBuf },
}

impl From<serde_json::Error> for FormatError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error.to_string())
    }
}

/// Checks that a path uses the native extension (case-insensitive).
pub fn has_native_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(NATIVE_EXTENSION))
}

fn ensure_native_extension(path: &Path) -> Result<(), FormatError> {
    if has_native_extension(path) {
        Ok(())
    } else {
        Err(FormatError::UnsupportedExtension {
            path: path.to_path_buf(),
        })
    }
}

/// Validates and serializes a project to the native JSON envelope.
pub fn serialize(project: &Project) -> Result<String, FormatError> {
    validate(project)?;
    let envelope = Envelope::new(project.clone());
    let mut text = serde_json::to_string_pretty(&envelope)?;
    text.push('\n');
    Ok(text)
}

/// Parses and validates native document bytes.
///
/// The format tag and version are checked before deserializing the project, so a
/// future or foreign file produces a clear error instead of a confusing field error.
pub fn parse(bytes: &[u8]) -> Result<Project, FormatError> {
    let value: serde_json::Value = serde_json::from_slice(bytes)?;
    let object = value
        .as_object()
        .ok_or_else(|| FormatError::Json("top-level JSON value must be an object".to_owned()))?;
    let format = object
        .get("format")
        .and_then(|value| value.as_str())
        .ok_or_else(|| FormatError::Json("missing string field `format`".to_owned()))?;
    if format != FORMAT_TAG {
        return Err(FormatError::UnsupportedFormat {
            expected: FORMAT_TAG.to_owned(),
            actual: format.to_owned(),
        });
    }
    let version = object
        .get("version")
        .and_then(|value| value.as_u64())
        .ok_or_else(|| FormatError::Json("missing integer field `version`".to_owned()))?;
    if version != FORMAT_VERSION as u64 {
        return Err(FormatError::UnsupportedVersion {
            found: version,
            supported: FORMAT_VERSION,
        });
    }
    let envelope: Envelope = serde_json::from_value(value)?;
    validate(&envelope.project)?;
    Ok(envelope.project)
}

/// Reads and validates a native project file.
pub fn load(path: &Path) -> Result<Project, FormatError> {
    ensure_native_extension(path)?;
    let bytes = fs::read(path)?;
    parse(&bytes)
}

/// Saves a project atomically to a `.stochogram` file.
///
/// Validation and serialization happen before any file is touched, and the temp
/// file is created in the destination directory so the final rename stays on the
/// same filesystem and is atomic on platforms that guarantee rename semantics.
pub fn save_native_atomic(path: &Path, project: &Project) -> Result<(), FormatError> {
    ensure_native_extension(path)?;
    let document = serialize(project)?;
    let file_name = path
        .file_name()
        .ok_or_else(|| FormatError::MissingFileName {
            path: path.to_path_buf(),
        })?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let directory = parent.unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(directory)?;

    let mut temp_name = file_name.to_os_string();
    temp_name.push(".tmp");
    let temp_path = directory.join(&temp_name);

    let write_result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&temp_path)?;
        file.write_all(document.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(error.into());
    }

    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(error.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use domain::{Dependency, DependencyId, DependencyType, Task, TaskId};

    use super::*;

    fn sample_project() -> Project {
        let mut project =
            Project::new("Formats test", NaiveDate::from_ymd_opt(2026, 1, 5).unwrap());
        project.tasks = vec![
            Task::new(TaskId(1), "Design", 960),
            Task::new(TaskId(2), "Build", 1440),
            Task::new(TaskId(3), "Release", 0),
        ];
        project.dependencies = vec![
            Dependency::new(
                DependencyId(1),
                TaskId(1),
                TaskId(2),
                DependencyType::FinishToStart,
                0,
            ),
            Dependency::new(
                DependencyId(2),
                TaskId(2),
                TaskId(3),
                DependencyType::FinishToStart,
                480,
            ),
        ];
        project
    }

    #[test]
    fn round_trip_preserves_project() {
        let project = sample_project();
        let text = serialize(&project).unwrap();
        assert!(text.contains("\"format\": \"open-stochogram\""));
        assert!(text.contains("\"version\": 1"));
        let parsed = parse(text.as_bytes()).unwrap();
        assert_eq!(parsed, project);
    }

    #[test]
    fn wrong_format_and_version_are_rejected() {
        let project = sample_project();
        let text = serialize(&project).unwrap();
        let foreign = text.replace("\"open-stochogram\"", "\"something-else\"");
        assert!(matches!(
            parse(foreign.as_bytes()).unwrap_err(),
            FormatError::UnsupportedFormat { .. }
        ));
        let future = text.replace("\"version\": 1", "\"version\": 2");
        assert!(matches!(
            parse(future.as_bytes()).unwrap_err(),
            FormatError::UnsupportedVersion {
                found: 2,
                supported: 1
            }
        ));
    }

    #[test]
    fn malformed_json_reports_error() {
        assert!(matches!(
            parse(b"{not json").unwrap_err(),
            FormatError::Json(_)
        ));
        assert!(matches!(parse(b"[]").unwrap_err(), FormatError::Json(_)));
    }

    #[test]
    fn non_native_extension_is_rejected_without_reading() {
        let path = Path::new("project.xml");
        assert!(matches!(
            load(path).unwrap_err(),
            FormatError::UnsupportedExtension { .. }
        ));
        assert!(!has_native_extension(path));
        assert!(has_native_extension(Path::new("a/b/Project.STOCHOGRAM")));
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.stochogram");
        let project = sample_project();
        save_native_atomic(&path, &project).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, project);
        assert!(!dir.path().join("demo.stochogram.tmp").exists());
    }

    #[test]
    fn invalid_project_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.stochogram");
        let mut project = sample_project();
        project.tasks[0].name.clear();
        assert!(matches!(
            save_native_atomic(&path, &project).unwrap_err(),
            FormatError::Validation(_)
        ));
        assert!(!path.exists());
    }

    #[test]
    fn failed_save_does_not_overwrite_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("existing.stochogram");
        let original = sample_project();
        save_native_atomic(&path, &original).unwrap();
        let original_bytes = fs::read(&path).unwrap();

        let mut invalid = original.clone();
        invalid.tasks[0].name.clear();
        assert!(save_native_atomic(&path, &invalid).is_err());
        assert_eq!(fs::read(&path).unwrap(), original_bytes);

        let mut future = original.clone();
        future.tasks[1].duration_minutes = Some(-1);
        assert!(save_native_atomic(&path, &future).is_err());
        assert_eq!(fs::read(&path).unwrap(), original_bytes);
    }

    #[test]
    fn saving_then_loading_after_edit_preserves_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("edit.stochogram");
        let mut project = sample_project();
        save_native_atomic(&path, &project).unwrap();

        project.tasks[0].name = "Renamed".into();
        project.tasks[0].duration_minutes = Some(600);
        save_native_atomic(&path, &project).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.tasks[0].name, "Renamed");
        assert_eq!(loaded.tasks[0].duration_minutes, Some(600));
    }
}
