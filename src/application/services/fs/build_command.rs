// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Run a project's own build command after the font is saved.
//!
//! A project opts in with an executable `.runebender/build-command` in the directory that holds the font, or in one of its ancestors.
//! The command receives the saved source path as its only argument and runs in the directory that holds `.runebender`.
//! Its combined output replaces `.runebender/build-command.log`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::application::state::workspace::Workspace;
use crate::application::state::workspace::notifications::BackgroundJob;

/// The project-relative location of the build command.
const COMMAND_PATH: &str = ".runebender/build-command";
/// The project-relative location of the last run's output.
const LOG_PATH: &str = ".runebender/build-command.log";

/// One build command in progress.
#[derive(Clone)]
pub(crate) struct BuildCommandJob {
    /// Filled once by the worker and consumed by the Xilem pump.
    pub(crate) finished: Arc<Mutex<Option<Result<String, String>>>>,
}

/// Find the nearest `.runebender/build-command`, starting beside the font source.
pub(crate) fn locate(source: &Path) -> Option<PathBuf> {
    source
        .parent()?
        .ancestors()
        .map(|directory| directory.join(COMMAND_PATH))
        .find(|candidate| candidate.is_file())
}

/// Run the command to completion and describe the outcome in one status line.
fn execute(command: &Path, source: &Path) -> Result<String, String> {
    let project = command
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "Build command has no project directory".to_owned())?;
    let log = project.join(LOG_PATH);
    let started = Instant::now();
    let output = Command::new(command)
        .arg(source)
        .current_dir(project)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Build command could not start: {error}"))?;
    let mut transcript = output.stdout;
    transcript.extend_from_slice(&output.stderr);
    let _ = std::fs::write(&log, &transcript);
    let seconds = started.elapsed().as_secs_f64();
    if output.status.success() {
        return Ok(format!("Build finished in {seconds:.1} s"));
    }
    let last_line = String::from_utf8_lossy(&transcript)
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .trim()
        .to_owned();
    Err(format!(
        "Build failed ({}). {last_line} See {}",
        output.status,
        log.display()
    ))
}

impl Workspace {
    /// Start the project's build command for the saved source.
    pub(crate) fn start_build_command(&mut self) {
        if self.jobs.build_command_job.is_some() {
            self.note = "A build is already running".into();
            return;
        }
        if self.untitled {
            self.note = "Save the font before building".into();
            return;
        }
        let source = self.font.document_source().to_path_buf();
        let Some(command) = locate(&source) else {
            self.note = format!("No build command: add {COMMAND_PATH} beside the font");
            return;
        };
        let finished = Arc::new(Mutex::new(None));
        let worker = finished.clone();
        let notifications = self.notifications.clone();
        std::thread::spawn(move || {
            let result = execute(&command, &source);
            *worker.lock().unwrap_or_else(|error| error.into_inner()) = Some(result);
            notifications.ready(BackgroundJob::BuildCommand);
        });
        self.jobs.build_command_job = Some(BuildCommandJob { finished });
        self.note = "Building…".into();
    }

    /// Consume the worker result posted by the Xilem pump.
    pub(crate) fn build_command_pump(&mut self) {
        let Some(job) = self.jobs.build_command_job.as_ref() else {
            return;
        };
        let result = job
            .finished
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(result) = result {
            self.note = result.unwrap_or_else(|error| error);
            self.jobs.build_command_job = None;
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn locate_finds_the_nearest_ancestor_command() {
        let root = tempfile::tempdir().unwrap();
        let font = root.path().join("fonts/Example.ufo");
        std::fs::create_dir_all(&font).unwrap();
        assert_eq!(locate(&font), None);
        std::fs::create_dir_all(root.path().join(".runebender")).unwrap();
        std::fs::write(root.path().join(COMMAND_PATH), "").unwrap();
        assert_eq!(locate(&font), Some(root.path().join(COMMAND_PATH)));
    }

    #[test]
    fn execute_passes_the_source_and_records_output() {
        use std::os::unix::fs::PermissionsExt as _;

        let root = tempfile::tempdir().unwrap();
        let command = root.path().join(COMMAND_PATH);
        std::fs::create_dir_all(command.parent().unwrap()).unwrap();
        std::fs::write(&command, "#!/bin/sh\necho \"built $1\"\n").unwrap();
        std::fs::set_permissions(&command, std::fs::Permissions::from_mode(0o755)).unwrap();
        let source = root.path().join("Example.ufo");
        assert!(
            execute(&command, &source)
                .unwrap()
                .starts_with("Build finished")
        );
        let log = std::fs::read_to_string(root.path().join(LOG_PATH)).unwrap();
        assert_eq!(log.trim(), format!("built {}", source.display()));

        std::fs::write(&command, "#!/bin/sh\necho broken >&2\nexit 3\n").unwrap();
        let error = execute(&command, &source).unwrap_err();
        assert!(error.contains("broken"), "{error}");
    }
}
