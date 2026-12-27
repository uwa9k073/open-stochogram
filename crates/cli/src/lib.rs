//! Headless command-line operations for Open Stochogram.
//!
//! The UI binary calls into this crate before opening a window. Keeping argument
//! parsing and the headless commands here makes them usable in scripts and tests
//! without starting GPUI.

use std::path::PathBuf;

use app::{AppError, Document};
use thiserror::Error;

/// Command line usage text.
pub const USAGE: &str = "\
Open Stochogram — project planner

USAGE:
    stochogram [PROJECT]                  Open the GUI, optionally with PROJECT
    stochogram smoke [PROJECT]            Open the GUI, render a few frames and exit
    stochogram check <PROJECT>            Validate and schedule PROJECT (headless)
    stochogram export <INPUT> <OUTPUT>    Validate, schedule and convert INPUT to OUTPUT
    stochogram --help | --version

The smoke command checks that the desktop window can be created and painted.
On Linux it requires a real display server (X11 or Wayland) and can verify the
backend with STOCHOGRAM_SMOKE_COMPOSITOR=X11 or STOCHOGRAM_SMOKE_COMPOSITOR=Wayland.

PROJECT/INPUT formats are detected by extension:
    .stochogram, .json, .yaml, .yml   Open Stochogram formats
    .xml                              MS Project XML (MSPDI)
    .pod                              ProjectLibre 1.5.5+ (embedded MSPDI copy, read-only)
OUTPUT additionally supports .xml; .mpp and writing .pod are rejected with a clear error.
";

/// Parsed top-level command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Gui { path: Option<String> },
    Smoke { path: Option<PathBuf> },
    Check { path: PathBuf },
    Export { input: PathBuf, output: PathBuf },
    Help,
    Version,
}

/// Errors from argument parsing or command execution.
#[derive(Debug, Error)]
pub enum CliError {
    #[error("{0}")]
    Usage(String),

    #[error(transparent)]
    App(#[from] AppError),
}

/// Parses command-line arguments (without the executable name).
pub fn parse_command(args: impl IntoIterator<Item = String>) -> Result<Command, CliError> {
    let args: Vec<String> = args.into_iter().collect();
    match args.as_slice() {
        [] => Ok(Command::Gui { path: None }),
        [flag] if flag == "--help" || flag == "-h" || flag == "help" => Ok(Command::Help),
        [flag] if flag == "--version" || flag == "-V" => Ok(Command::Version),
        [command] if command == "smoke" => Ok(Command::Smoke { path: None }),
        [command, path] if command == "smoke" => Ok(Command::Smoke {
            path: Some(PathBuf::from(path)),
        }),
        [command, path] if command == "check" || command == "validate" => Ok(Command::Check {
            path: PathBuf::from(path),
        }),
        [command, input, output] if command == "export" => Ok(Command::Export {
            input: PathBuf::from(input),
            output: PathBuf::from(output),
        }),
        [command] if matches!(command.as_str(), "check" | "validate" | "export") => {
            Err(CliError::Usage(format!(
                "command '{command}' needs more arguments.\n\n{USAGE}"
            )))
        }
        [flag, ..] if flag.starts_with('-') => Err(CliError::Usage(format!(
            "unknown option '{flag}'.\n\n{USAGE}"
        ))),
        [path] => Ok(Command::Gui {
            path: Some(path.clone()),
        }),
        _ => Err(CliError::Usage(format!(
            "invalid arguments: {}.\n\n{USAGE}",
            args.join(" ")
        ))),
    }
}

/// Runs a headless command and returns the text to print on success.
pub fn run(command: &Command) -> Result<String, CliError> {
    match command {
        Command::Help => Ok(USAGE.to_owned()),
        Command::Version => Ok(format!("stochogram {}", env!("CARGO_PKG_VERSION"))),
        Command::Check { path } => {
            let document = Document::open(path)?;
            Ok(schedule_summary(&document))
        }
        Command::Export { input, output } => {
            let mut document = Document::open(input)?;
            document.save_as(output)?;
            Ok(format!(
                "Exported {} to {}.\n{}",
                input.display(),
                output.display(),
                schedule_summary(&document)
            ))
        }
        Command::Gui { .. } | Command::Smoke { .. } => Err(CliError::Usage(
            "the GUI and smoke commands cannot be run headlessly".to_owned(),
        )),
    }
}

fn schedule_summary(document: &Document) -> String {
    let project = document.project();
    let schedule = document.schedule();
    let finish = schedule
        .project_finish
        .map(|finish| finish.to_string())
        .unwrap_or_else(|| "none".to_owned());
    format!(
        "OK: {} — {} tasks, {} resources, {} links, {} assignments, finish {finish}",
        project.name,
        project.tasks.len(),
        project.resources.len(),
        project.dependencies.len(),
        project.assignments.len()
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use chrono::NaiveDate;
    use domain::{Dependency, DependencyId, DependencyType, Task, TaskId};

    use super::*;

    #[test]
    fn parses_gui_and_headless_commands() {
        assert_eq!(
            parse_command(Vec::<String>::new()).unwrap(),
            Command::Gui { path: None }
        );
        assert_eq!(
            parse_command(["plan.stochogram".to_owned()]).unwrap(),
            Command::Gui {
                path: Some("plan.stochogram".into())
            }
        );
        assert_eq!(
            parse_command(["smoke".into()]).unwrap(),
            Command::Smoke { path: None }
        );
        assert_eq!(
            parse_command(["smoke".into(), "fixtures/smoke.stochogram".into()]).unwrap(),
            Command::Smoke {
                path: Some("fixtures/smoke.stochogram".into())
            }
        );
        assert!(matches!(
            run(&Command::Smoke { path: None }),
            Err(CliError::Usage(_))
        ));
        assert_eq!(
            parse_command(["check".into(), "plan.xml".into()]).unwrap(),
            Command::Check {
                path: "plan.xml".into()
            }
        );
        assert_eq!(
            parse_command(["export".into(), "a.xml".into(), "b.yaml".into()]).unwrap(),
            Command::Export {
                input: "a.xml".into(),
                output: "b.yaml".into()
            }
        );
        assert_eq!(parse_command(["--help".to_owned()]).unwrap(), Command::Help);
        assert_eq!(
            parse_command(["--version".to_owned()]).unwrap(),
            Command::Version
        );
        assert!(parse_command(["--nope".to_owned()]).is_err());
        assert!(parse_command(["check".into()]).is_err());
    }

    #[test]
    fn check_and_export_work_headlessly() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("plan.stochogram");
        let output = dir.path().join("plan.xml");
        let mut project =
            domain::Project::new("CLI test", NaiveDate::from_ymd_opt(2026, 1, 5).unwrap());
        project.tasks = vec![
            Task::new(TaskId(1), "A", 480),
            Task::new(TaskId(2), "B", 480),
        ];
        project.dependencies = vec![Dependency::new(
            DependencyId(1),
            TaskId(1),
            TaskId(2),
            DependencyType::FinishToStart,
            0,
        )];
        formats_save_for_test(&input, &project);

        let summary = run(&Command::Check {
            path: input.clone(),
        })
        .unwrap();
        assert!(summary.contains("OK: CLI test"));
        assert!(summary.contains("finish 2026-01-06 17:00:00"));

        let exported = run(&Command::Export {
            input: input.clone(),
            output: output.clone(),
        })
        .unwrap();
        assert!(exported.contains("Exported"));
        assert!(fs::read_to_string(&output).unwrap().contains("CLI test"));
        assert!(run(&Command::Check { path: output }).is_ok());

        let error = run(&Command::Check {
            path: dir.path().join("missing.stochogram"),
        })
        .unwrap_err();
        assert!(error.to_string().contains("I/O error"));
    }

    fn formats_save_for_test(path: &std::path::Path, project: &domain::Project) {
        let text = formats::serialize(project).unwrap();
        fs::write(path, text).unwrap();
    }
}
