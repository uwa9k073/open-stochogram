//! Project file formats for Open Stochogram.
//!
//! Supported formats:
//! - `.stochogram`: native JSON envelope (`format: "open-stochogram"`), versioned;
//! - `.json`: the same versioned envelope in plain JSON;
//! - `.yaml` / `.yml`: the same versioned envelope in YAML;
//! - `.xml`: MS Project XML (MSPDI, namespace `http://schemas.microsoft.com/project`).
//!
//! Every save is transactional: the complete document is serialized and
//! validated in memory first, written to a temporary file next to the target,
//! flushed, and only then renamed over the destination. A failed save never
//! truncates or overwrites an existing project file. Unsupported formats,
//! including `.mpp` and `.pod`, fail with a clear error before any I/O on the
//! destination.

mod migrations;
mod msproject;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use domain::{Project, ValidationErrors, validate};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub use msproject::serialize_xml as serialize_msproject_xml;
pub use msproject::{MSPROJECT_NAMESPACE, POD_XML_SEPARATOR, parse_xml as parse_msproject_xml};

/// Value stored in the envelope's `format` field.
pub const FORMAT_TAG: &str = "open-stochogram";
/// Current schema version of the native format.
pub const FORMAT_VERSION: u32 = 1;
/// Native file extension without the leading dot.
pub const NATIVE_EXTENSION: &str = "stochogram";
/// Plain JSON extension without the leading dot.
pub const JSON_EXTENSION: &str = "json";
/// YAML extension without the leading dot.
pub const YAML_EXTENSION: &str = "yaml";
/// MS Project XML extension without the leading dot.
pub const XML_EXTENSION: &str = msproject::XML_EXTENSION;

/// Top-level document written to `.stochogram`, `.json` and `.yaml` files.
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

    #[error("invalid YAML project file: {0}")]
    Yaml(String),

    #[error("invalid MS Project XML: {0}")]
    Xml(String),

    #[error("unsupported file format: expected {expected}, found {actual}")]
    UnsupportedFormat { expected: String, actual: String },

    #[error(
        "unsupported file format version {found}; this build supports versions up to {supported}"
    )]
    UnsupportedVersion { found: u64, supported: u32 },

    #[error("project data is invalid: {0}")]
    Validation(#[from] ValidationErrors),

    #[error(
        "unsupported file format for {}: supported extensions are .stochogram, .json, .yaml, .yml and .xml",
        path.display()
    )]
    UnsupportedExtension { path: PathBuf },

    #[error(
        "cannot use {format} file {}: this format is not supported yet; open it in its native application and export MS Project XML (.xml)",
        path.display()
    )]
    LegacyFormatUnsupported { path: PathBuf, format: &'static str },

    #[error(
        "cannot import ProjectLibre file {}: this .pod file has no embedded MS Project XML part (ProjectLibre before 1.5.5 or OpenProj); open it in ProjectLibre and export MS Project XML (.xml)",
        path.display()
    )]
    PodWithoutXml { path: PathBuf },

    #[error("target path has no file name: {}", path.display())]
    MissingFileName { path: PathBuf },
}

impl From<serde_json::Error> for FormatError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error.to_string())
    }
}

impl From<yaml_serde::Error> for FormatError {
    fn from(error: yaml_serde::Error) -> Self {
        Self::Yaml(error.to_string())
    }
}

pub(crate) fn clamp_percent(value: f64, min: u32, max: u32) -> u32 {
    if !value.is_finite() {
        return min;
    }
    value.round().clamp(min as f64, max as f64) as u32
}

fn extension_lowercase(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

/// Checks that a path uses the native extension (case-insensitive).
pub fn has_native_extension(path: &Path) -> bool {
    extension_lowercase(path).is_some_and(|extension| extension == NATIVE_EXTENSION)
}

/// Checks that a path uses one of the JSON project extensions.
pub fn has_json_extension(path: &Path) -> bool {
    extension_lowercase(path).is_some_and(|extension| extension == JSON_EXTENSION)
}

/// Checks that a path uses a YAML extension (`.yaml` or `.yml`).
pub fn has_yaml_extension(path: &Path) -> bool {
    extension_lowercase(path).is_some_and(|extension| extension == "yaml" || extension == "yml")
}

/// Checks that a path uses the MS Project XML extension.
pub fn has_xml_extension(path: &Path) -> bool {
    extension_lowercase(path).is_some_and(|extension| extension == XML_EXTENSION)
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

fn reject_legacy_extension(path: &Path) -> Result<(), FormatError> {
    match extension_lowercase(path).as_deref() {
        Some("mpp") => Err(FormatError::LegacyFormatUnsupported {
            path: path.to_path_buf(),
            format: "Microsoft Project (.mpp)",
        }),
        Some("pod") => Err(FormatError::LegacyFormatUnsupported {
            path: path.to_path_buf(),
            format: "ProjectLibre (.pod)",
        }),
        _ => Ok(()),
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

/// Validates and serializes a project to the versioned YAML envelope.
pub fn serialize_yaml(project: &Project) -> Result<String, FormatError> {
    validate(project)?;
    let envelope = Envelope::new(project.clone());
    let mut text = yaml_serde::to_string(&envelope)?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

/// Parses and validates native document bytes.
///
/// The format tag and version are checked before deserializing the project, so a
/// future or foreign file produces a clear error instead of a confusing field error.
pub fn parse(bytes: &[u8]) -> Result<Project, FormatError> {
    let value: Value = serde_json::from_slice(bytes)?;
    parse_envelope_value(value, EnvelopeKind::Json)
}

/// Parses and validates YAML document bytes containing the versioned envelope.
pub fn parse_yaml(bytes: &[u8]) -> Result<Project, FormatError> {
    let value: Value = yaml_serde::from_slice(bytes)?;
    parse_envelope_value(value, EnvelopeKind::Yaml)
}

#[derive(Clone, Copy)]
enum EnvelopeKind {
    Json,
    Yaml,
}

impl EnvelopeKind {
    fn error(self, message: &str) -> FormatError {
        match self {
            Self::Json => FormatError::Json(message.to_owned()),
            Self::Yaml => FormatError::Yaml(message.to_owned()),
        }
    }
}

fn parse_envelope_value(value: Value, kind: EnvelopeKind) -> Result<Project, FormatError> {
    let object = value
        .as_object()
        .ok_or_else(|| kind.error("top-level project document must be an object"))?;
    let version = object
        .get("version")
        .and_then(|value| value.as_u64())
        .ok_or_else(|| kind.error("missing integer field `version`"))?;
    if let Some(format_value) = object.get("format") {
        let format = format_value
            .as_str()
            .ok_or_else(|| kind.error("field `format` must be a string"))?;
        if format != FORMAT_TAG {
            return Err(FormatError::UnsupportedFormat {
                expected: FORMAT_TAG.to_owned(),
                actual: format.to_owned(),
            });
        }
    } else if version != 0 {
        return Err(kind.error("missing string field `format`"));
    }
    let migrated = migrations::migrate(value, version)?;
    let envelope: Envelope = serde_json::from_value(migrated)?;
    validate(&envelope.project)?;
    Ok(envelope.project)
}

/// Reads and validates a project file, dispatching by extension.
///
/// In addition to the native formats, `.xml` (MS Project XML) and `.pod`
/// (ProjectLibre 1.5.5+, via its embedded MS Project XML copy) are supported.
pub fn load(path: &Path) -> Result<Project, FormatError> {
    match extension_lowercase(path).as_deref() {
        Some(NATIVE_EXTENSION) | Some(JSON_EXTENSION) => {
            let bytes = fs::read(path)?;
            parse(&bytes)
        }
        Some("yaml") | Some("yml") => {
            let bytes = fs::read(path)?;
            parse_yaml(&bytes)
        }
        Some(XML_EXTENSION) => load_msproject_xml(path),
        Some("pod") => load_pod(path),
        Some("mpp") => Err(FormatError::LegacyFormatUnsupported {
            path: path.to_path_buf(),
            format: "Microsoft Project (.mpp)",
        }),
        _ => Err(FormatError::UnsupportedExtension {
            path: path.to_path_buf(),
        }),
    }
}

/// Reads and validates a ProjectLibre `.pod` file by extracting its embedded
/// MS Project XML copy.
///
/// ProjectLibre 1.5.5+ stores the plan twice: Java serialized data, then
/// [`POD_XML_SEPARATOR`], then a full MSPDI document. Files from older versions
/// or OpenProj contain only the Java data and fail with [`FormatError::PodWithoutXml`].
/// The source file is opened read-only and is never modified.
pub fn load_pod(path: &Path) -> Result<Project, FormatError> {
    let bytes = fs::read(path)?;
    let xml = msproject::extract_pod_xml(&bytes).ok_or_else(|| FormatError::PodWithoutXml {
        path: path.to_path_buf(),
    })?;
    msproject::parse_xml(xml)
}

/// Reads and validates an MS Project XML file.
pub fn load_msproject_xml(path: &Path) -> Result<Project, FormatError> {
    reject_legacy_extension(path)?;
    if !has_xml_extension(path) {
        return Err(FormatError::UnsupportedExtension {
            path: path.to_path_buf(),
        });
    }
    let bytes = fs::read(path)?;
    msproject::parse_xml(&bytes)
}

/// Saves a project atomically to a `.stochogram`, `.json`, `.yaml`/`.yml` or `.xml`
/// file chosen by the destination extension.
pub fn save_atomic(path: &Path, project: &Project) -> Result<(), FormatError> {
    reject_legacy_extension(path)?;
    match extension_lowercase(path).as_deref() {
        Some(NATIVE_EXTENSION) => save_native_atomic(path, project),
        Some(JSON_EXTENSION) => save_json_atomic(path, project),
        Some("yaml") | Some("yml") => save_yaml_atomic(path, project),
        Some(XML_EXTENSION) => save_msproject_xml_atomic(path, project),
        _ => Err(FormatError::UnsupportedExtension {
            path: path.to_path_buf(),
        }),
    }
}

/// Saves a project atomically to a `.stochogram` file.
pub fn save_native_atomic(path: &Path, project: &Project) -> Result<(), FormatError> {
    ensure_native_extension(path)?;
    let document = serialize(project)?;
    write_atomic(path, &document)
}

/// Saves the versioned envelope atomically to a `.json` file.
pub fn save_json_atomic(path: &Path, project: &Project) -> Result<(), FormatError> {
    if !has_json_extension(path) {
        return Err(FormatError::UnsupportedExtension {
            path: path.to_path_buf(),
        });
    }
    let document = serialize(project)?;
    write_atomic(path, &document)
}

/// Saves the versioned envelope atomically to a `.yaml`/`.yml` file.
pub fn save_yaml_atomic(path: &Path, project: &Project) -> Result<(), FormatError> {
    if !has_yaml_extension(path) {
        return Err(FormatError::UnsupportedExtension {
            path: path.to_path_buf(),
        });
    }
    let document = serialize_yaml(project)?;
    write_atomic(path, &document)
}

/// Saves a project atomically as MS Project XML.
pub fn save_msproject_xml_atomic(path: &Path, project: &Project) -> Result<(), FormatError> {
    if !has_xml_extension(path) {
        return Err(FormatError::UnsupportedExtension {
            path: path.to_path_buf(),
        });
    }
    let document = msproject::serialize_xml(project)?;
    write_atomic(path, &document)
}

/// Writes already-validated text through a temporary file and an atomic rename.
fn write_atomic(path: &Path, document: &str) -> Result<(), FormatError> {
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
    use domain::{
        CalendarId, ConstraintType, Dependency, DependencyId, DependencyType, Resource,
        ResourceKind, Task, TaskId,
    };

    use super::*;

    fn sample_project() -> Project {
        let mut project =
            Project::new("Formats test", NaiveDate::from_ymd_opt(2026, 1, 5).unwrap());
        project.tasks = vec![
            Task::new(TaskId(1), "Design", 960),
            Task::new(TaskId(2), "Build", 1440),
            Task::new(TaskId(3), "Release", 0),
        ];
        project.tasks[0].notes = "Kickoff <notes> & plans".to_owned();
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

    fn rich_project() -> Project {
        let mut project = sample_project();
        project.tasks.push(Task {
            id: TaskId(4),
            name: "Summary".into(),
            notes: "Parent".into(),
            parent: None,
            duration_minutes: None,
            constraint_type: ConstraintType::AsSoonAsPossible,
            constraint_date: None,
            calendar_id: None,
        });
        // Give the first two tasks a summary parent to exercise hierarchy.
        project.tasks[0].parent = Some(TaskId(4));
        project.tasks[1].parent = Some(TaskId(4));
        project.tasks[1].constraint_type = ConstraintType::StartNoEarlierThan;
        project.tasks[1].constraint_date = Some(
            NaiveDate::from_ymd_opt(2026, 1, 8)
                .unwrap()
                .and_hms_opt(8, 0, 0)
                .unwrap(),
        );
        project.resources = vec![
            Resource::work(domain::ResourceId(1), "Alice"),
            Resource {
                id: domain::ResourceId(2),
                name: "Steel".into(),
                kind: ResourceKind::Material,
                max_units_percent: 250,
                calendar_id: None,
            },
        ];
        project.assignments = vec![domain::Assignment {
            id: domain::AssignmentId(1),
            task_id: TaskId(1),
            resource_id: domain::ResourceId(1),
            units_percent: 75,
        }];
        let mut calendar = project.calendars[0].clone();
        calendar.id = CalendarId(2);
        calendar.name = "Exceptions".into();
        calendar.exceptions.insert(
            NaiveDate::from_ymd_opt(2026, 1, 7).unwrap(),
            domain::DaySchedule::non_working(),
        );
        calendar.exceptions.insert(
            NaiveDate::from_ymd_opt(2026, 1, 8).unwrap(),
            domain::DaySchedule::try_new([(9 * 60, 13 * 60)]).unwrap(),
        );
        project.calendars.push(calendar);
        project.tasks[2].calendar_id = Some(CalendarId(2));
        // MS Project XML stores tasks in WBS order; keep the fixture in the same
        // order so strict equality checks the semantic round trip.
        let summary = project.tasks.remove(3);
        project.tasks.insert(0, summary);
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
    fn json_and_yaml_round_trip() {
        let project = rich_project();
        let json = serialize(&project).unwrap();
        assert_eq!(parse(json.as_bytes()).unwrap(), project);
        let yaml = serialize_yaml(&project).unwrap();
        assert!(yaml.contains("format: open-stochogram"));
        assert_eq!(parse_yaml(yaml.as_bytes()).unwrap(), project);
    }

    #[test]
    fn msproject_xml_round_trip_preserves_project() {
        let project = rich_project();
        let xml = serialize_msproject_xml(&project).unwrap();
        assert!(xml.contains(MSPROJECT_NAMESPACE));
        assert!(xml.contains("<Name>Formats test</Name>"));
        assert!(xml.contains("Kickoff &lt;notes&gt; &amp; plans"));
        let parsed = parse_msproject_xml(xml.as_bytes()).unwrap();
        assert_eq!(parsed, project);
    }

    #[test]
    fn msproject_xml_rejects_wrong_namespace_and_malformed_input() {
        let project = sample_project();
        let xml = serialize_msproject_xml(&project).unwrap();
        let wrong = xml.replace(MSPROJECT_NAMESPACE, "http://example.com/not-project");
        assert!(matches!(
            parse_msproject_xml(wrong.as_bytes()).unwrap_err(),
            FormatError::Xml(_)
        ));
        assert!(matches!(
            parse_msproject_xml(b"<Project>").unwrap_err(),
            FormatError::Xml(_)
        ));
        assert!(matches!(
            parse_msproject_xml(b"<Other xmlns=\"http://schemas.microsoft.com/project\"/>")
                .unwrap_err(),
            FormatError::Xml(_)
        ));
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
        let future = text.replace("\"version\": 1", "\"version\": 99");
        assert!(matches!(
            parse(future.as_bytes()).unwrap_err(),
            FormatError::UnsupportedVersion {
                found: 99,
                supported: 1
            }
        ));
    }

    #[test]
    fn malformed_json_and_yaml_report_errors() {
        assert!(matches!(
            parse(b"{not json").unwrap_err(),
            FormatError::Json(_)
        ));
        assert!(matches!(parse(b"[]").unwrap_err(), FormatError::Json(_)));
        assert!(matches!(
            parse_yaml(b"format: [unterminated").unwrap_err(),
            FormatError::Yaml(_)
        ));
        assert!(matches!(
            parse_yaml(b"project: {}\n").unwrap_err(),
            FormatError::Yaml(_)
        ));
    }

    #[test]
    fn version_zero_raw_project_is_migrated_to_current_envelope() {
        let project = sample_project();
        let mut legacy = serde_json::to_value(&project).unwrap();
        legacy
            .as_object_mut()
            .unwrap()
            .insert("version".into(), serde_json::json!(0));
        let parsed = parse(serde_json::to_string(&legacy).unwrap().as_bytes()).unwrap();
        assert_eq!(parsed, project);
    }

    #[test]
    fn v1_files_without_optional_collections_still_load() {
        let mut value = serde_json::to_value(Envelope::new(sample_project())).unwrap();
        let project = value.get_mut("project").unwrap().as_object_mut().unwrap();
        project.remove("resources");
        project.remove("assignments");
        project.remove("dependencies");
        let text = serde_json::to_string(&value).unwrap();
        let parsed = parse(text.as_bytes()).unwrap();
        assert!(parsed.resources.is_empty());
        assert!(parsed.assignments.is_empty());
        assert!(parsed.dependencies.is_empty());
    }

    #[test]
    fn non_native_extension_is_rejected_without_reading() {
        let path = Path::new("project.txt");
        assert!(matches!(
            load(path).unwrap_err(),
            FormatError::UnsupportedExtension { .. }
        ));
        assert!(!has_native_extension(path));
        assert!(has_native_extension(Path::new("a/b/Project.STOCHOGRAM")));
        assert!(has_yaml_extension(Path::new("plan.YML")));
        assert!(has_json_extension(Path::new("plan.json")));
        assert!(has_xml_extension(Path::new("plan.XML")));
    }

    #[test]
    fn mpp_and_old_pod_fail_with_clear_errors_without_touching_files() {
        let dir = tempfile::tempdir().unwrap();
        let mpp = dir.path().join("legacy.mpp");
        fs::write(&mpp, b"binary").unwrap();
        let before = fs::read(&mpp).unwrap();
        let error = load(&mpp).unwrap_err();
        assert!(matches!(error, FormatError::LegacyFormatUnsupported { .. }));
        assert!(error.to_string().contains("MS Project XML"));
        assert_eq!(fs::read(&mpp).unwrap(), before);
        assert!(matches!(
            save_atomic(&mpp, &sample_project()).unwrap_err(),
            FormatError::LegacyFormatUnsupported { .. }
        ));
        assert_eq!(fs::read(&mpp).unwrap(), before);

        let pod = dir.path().join("legacy.pod");
        fs::write(&pod, b"\xac\xed\x00\x05old-java-payload").unwrap();
        let pod_before = fs::read(&pod).unwrap();
        let error = load(&pod).unwrap_err();
        assert!(matches!(error, FormatError::PodWithoutXml { .. }));
        assert!(error.to_string().contains("MS Project XML"));
        assert_eq!(fs::read(&pod).unwrap(), pod_before);
        assert!(matches!(
            save_atomic(&pod, &sample_project()).unwrap_err(),
            FormatError::LegacyFormatUnsupported { .. }
        ));
        assert_eq!(fs::read(&pod).unwrap(), pod_before);
    }

    #[test]
    fn projectlibre_pod_embedded_xml_is_imported_and_never_modified() {
        let dir = tempfile::tempdir().unwrap();
        let project = rich_project();
        let xml = serialize_msproject_xml(&project).unwrap();
        let path = dir.path().join("plan.pod");
        let mut bytes = b"\xac\xed\x00\x05java-serialized-data".to_vec();
        bytes.extend_from_slice(&[0, 1, 0, 0]);
        bytes.extend_from_slice(POD_XML_SEPARATOR);
        bytes.extend_from_slice(xml.as_bytes());
        bytes.push(b'\n');
        fs::write(&path, &bytes).unwrap();

        let loaded = load(&path).unwrap();
        assert_eq!(loaded, project);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert!(matches!(
            save_atomic(&path, &loaded).unwrap_err(),
            FormatError::LegacyFormatUnsupported { .. }
        ));
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn projectlibre_xml_quirks_are_tolerated() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>ProjectLibre import</Name>
  <StartDate>2026-09-10T08:00:00</StartDate>
  <CalendarUID>2</CalendarUID>
  <Calendars>
    <Calendar>
      <UID>1</UID><Name>24 hours</Name>
      <WeekDays>
        <WeekDay><DayType>1</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>00:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>00:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>3</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>00:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>4</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>00:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>5</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>00:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>6</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>00:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>7</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>00:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
      </WeekDays>
    </Calendar>
    <Calendar>
      <UID>2</UID><Name>Five days</Name>
      <WeekDays>
        <WeekDay><DayType>1</DayType><DayWorking>0</DayWorking></WeekDay>
        <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>3</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>4</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>5</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>6</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>7</DayType><DayWorking>0</DayWorking></WeekDay>
      </WeekDays>
    </Calendar>
    <Calendar>
      <UID>3</UID><Name>Night shift</Name>
      <WeekDays>
        <WeekDay><DayType>1</DayType><DayWorking>0</DayWorking></WeekDay>
        <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>23:00:00</FromTime><ToTime>00:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>3</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>23:00:00</FromTime><ToTime>00:00:00</ToTime></WorkingTime><WorkingTime><FromTime>00:00:00</FromTime><ToTime>03:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>4</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>03:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>5</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>03:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>6</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>00:00:00</FromTime><ToTime>03:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>7</DayType><DayWorking>0</DayWorking></WeekDay>
      </WeekDays>
    </Calendar>
    <Calendar>
      <UID>4</UID><Name>Unused imported calendar</Name>
      <WeekDays>
        <WeekDay><DayType>1</DayType><DayWorking>0</DayWorking></WeekDay>
        <WeekDay><DayType>2</DayType><DayWorking>0</DayWorking></WeekDay>
        <WeekDay><DayType>3</DayType><DayWorking>0</DayWorking></WeekDay>
        <WeekDay><DayType>4</DayType><DayWorking>0</DayWorking></WeekDay>
        <WeekDay><DayType>5</DayType><DayWorking>0</DayWorking></WeekDay>
        <WeekDay><DayType>6</DayType><DayWorking>0</DayWorking></WeekDay>
        <WeekDay><DayType>7</DayType><DayWorking>0</DayWorking></WeekDay>
      </WeekDays>
    </Calendar>
  </Calendars>
  <Tasks>
    <Task>
      <UID>1</UID><ID>1</ID><Name>Phase</Name><OutlineLevel>1</OutlineLevel>
      <Summary>1</Summary><Duration>PT16H0M0S</Duration><ConstraintType>0</ConstraintType>
      <ConstraintDate>1970-01-01T00:00:00</ConstraintDate><CalendarUID>-1</CalendarUID>
    </Task>
    <Task>
      <UID>2</UID><ID>2</ID><Name>Design</Name><OutlineLevel>2</OutlineLevel>
      <Summary>0</Summary><Duration>PT16H0M0S</Duration><ConstraintType>0</ConstraintType>
      <CalendarUID>-1</CalendarUID>
    </Task>
    <Task>
      <UID>3</UID><ID>3</ID><Name>Build</Name><OutlineLevel>2</OutlineLevel>
      <Summary>0</Summary><Duration>PT8H0M0S</Duration><ConstraintType>0</ConstraintType>
      <CalendarUID>-1</CalendarUID>
      <PredecessorLink><PredecessorUID>2</PredecessorUID><Type>1</Type></PredecessorLink>
      <PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type></PredecessorLink>
    </Task>
    <Task>
      <UID>4</UID><ID>4</ID><Name>Summary link target</Name><OutlineLevel>1</OutlineLevel>
      <Summary>0</Summary><Duration>PT8H0M0S</Duration><ConstraintType>0</ConstraintType>
      <CalendarUID>-1</CalendarUID>
      <PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type></PredecessorLink>
    </Task>
  </Tasks>
  <Resources>
    <Resource>
      <UID>0</UID><ID>0</ID><Name>Unassigned</Name><Type>1</Type><MaxUnits>1</MaxUnits>
    </Resource>
    <Resource>
      <UID>1</UID><ID>1</ID><Name>Alice</Name><Type>1</Type><MaxUnits>1</MaxUnits>
      <CalendarUID>99</CalendarUID>
    </Resource>
  </Resources>
  <Assignments>
    <Assignment><UID>1</UID><TaskUID>1</TaskUID><ResourceUID>-65535</ResourceUID><Units>1</Units></Assignment>
    <Assignment><UID>2</UID><TaskUID>1</TaskUID><ResourceUID>1</ResourceUID><Units>1</Units></Assignment>
    <Assignment><UID>3</UID><TaskUID>2</TaskUID><ResourceUID>1</ResourceUID><Units>0.5</Units></Assignment>
  </Assignments>
</Project>"#;
        let project = parse_msproject_xml(xml.as_bytes()).unwrap();
        assert_eq!(project.name, "ProjectLibre import");
        assert_eq!(project.tasks.len(), 4);
        assert!(project.tasks[0].duration_minutes.is_none());
        assert_eq!(project.tasks[1].parent, Some(TaskId(1)));
        assert_eq!(project.tasks[2].duration_minutes, Some(480));
        // Leaf links survive; summary FS links are expanded to the relevant
        // boundary leaves. Summary task 1 has leaves 2 -> 3, so its only
        // finishing leaf 3 is linked to task 4 (task 3's own link from
        // summary 1 collapses to a self-link and is ignored).
        assert_eq!(project.dependencies.len(), 2);
        let pairs: Vec<(TaskId, TaskId)> = project
            .dependencies
            .iter()
            .map(|dependency| (dependency.predecessor, dependency.successor))
            .collect();
        assert!(pairs.contains(&(TaskId(2), TaskId(3))));
        assert!(pairs.contains(&(TaskId(3), TaskId(4))));
        assert!(
            project
                .dependencies
                .iter()
                .all(|dependency| dependency.predecessor != TaskId(1)
                    && dependency.successor != TaskId(1))
        );
        assert_eq!(project.resources.len(), 1);
        assert_eq!(project.resources[0].calendar_id, None);
        // The summary assignment and the -65535 placeholder are skipped.
        assert_eq!(project.assignments.len(), 1);
        assert_eq!(project.assignments[0].task_id, TaskId(2));
        assert_eq!(project.assignments[0].resource_id, domain::ResourceId(1));
        assert_eq!(project.assignments[0].units_percent, 50);

        // Night shift: Monday 23:00-00:00 ends at midnight; Tuesday has
        // 00:00-03:00 and 23:00-00:00 and the intervals are sorted by start.
        let monday = &project.calendars[2].week[0];
        assert_eq!(monday.total_minutes(), 60);
        assert_eq!(monday.intervals[0].start_minute, 23 * 60);
        assert_eq!(monday.intervals[0].end_minute, 24 * 60);
        let tuesday = &project.calendars[2].week[1];
        assert_eq!(tuesday.total_minutes(), 240);
        assert_eq!(tuesday.intervals[0].start_minute, 0);
        assert_eq!(tuesday.intervals[0].end_minute, 3 * 60);
        assert_eq!(tuesday.intervals[1].start_minute, 23 * 60);
        assert_eq!(tuesday.intervals[1].end_minute, 24 * 60);
        // 24-hour calendar: 00:00-00:00 is a full day.
        assert_eq!(project.calendars[0].week[0].total_minutes(), 1440);
        // Unused all-non-working calendar is normalized to a working week.
        assert!(project.calendars[3].has_working_week());
    }

    #[test]
    fn save_and_load_round_trip_every_format() {
        let dir = tempfile::tempdir().unwrap();
        let project = rich_project();
        for name in [
            "demo.stochogram",
            "demo.json",
            "demo.yaml",
            "demo.yml",
            "demo.xml",
        ] {
            let path = dir.path().join(name);
            save_atomic(&path, &project).unwrap();
            let loaded = load(&path).unwrap();
            assert_eq!(loaded, project, "round trip failed for {name}");
            let temp_name = format!("{name}.tmp");
            assert!(!dir.path().join(temp_name).exists());
        }
    }

    #[test]
    fn save_native_atomic_rejects_other_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.json");
        assert!(matches!(
            save_native_atomic(&path, &sample_project()).unwrap_err(),
            FormatError::UnsupportedExtension { .. }
        ));
        assert!(!path.exists());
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

        assert!(save_atomic(&path, &invalid).is_err());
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
