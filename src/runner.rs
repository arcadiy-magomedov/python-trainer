use crate::catalog::Drill;
use anyhow::{Context, Result, bail, ensure};
use command_group::{CommandGroup, GroupChild};
use std::{
    fs,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tempfile::TempDir;

pub type Checks = Vec<Option<String>>;
pub const FILE_BREAK: &str = "\n\n# --- helpers.py ---\n";

pub fn python() -> std::ffi::OsString {
    let local = std::path::Path::new(if cfg!(windows) {
        ".venv/Scripts/python.exe"
    } else {
        ".venv/bin/python"
    });
    if local.is_file()
        && let Ok(path) = std::path::absolute(local)
    {
        return path.into_os_string();
    }
    "python".into()
}

pub fn available(kind: &str) -> bool {
    let imports = match kind {
        "api" => "from fastapi.testclient import TestClient; import httpx",
        "sdk" => "from azure.storage.blob import ContainerClient",
        _ => return true,
    };
    Command::new(python())
        .args(["-I", "-c", imports])
        .output()
        .is_ok_and(|r| r.status.success())
}

#[derive(serde::Deserialize)]
pub struct RunResult {
    pub checks: Checks,
    pub output: String,
    pub used: Vec<String>,
}

pub struct Run {
    child: GroupChild,
    expected_cases: usize,
    dir: TempDir,
    start: Instant,
    pub submission: Option<i64>,
}

impl Run {
    pub fn start(drill: &Drill, source: &str, submission: Option<i64>) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let cases = if submission.is_some() {
            &drill.cases[..]
        } else {
            &drill.cases[..1]
        };
        let request = serde_json::json!({
            "cases": cases, "adapter":drill.kind(), "exercise":drill.root(), "sample": submission.is_none(),
            "targets": crate::vocabulary::APIS.iter().map(|a|a.name).collect::<Vec<_>>()
        });
        let (main, helpers) = source.split_once(FILE_BREAK).unwrap_or((source, ""));
        fs::write(dir.path().join("exercise.py"), main)?;
        fs::write(dir.path().join("helpers.py"), helpers)?;
        fs::write(dir.path().join("request.json"), request.to_string())?;
        fs::write(dir.path().join("check.py"), include_str!("check.py"))?;
        fs::write(dir.path().join("usage.py"), include_str!("usage.py"))?;
        fs::write(dir.path().join("adapters.py"), include_str!("adapters.py"))?;
        let child = Command::new(python())
            .args(["-I", "-B", "-X", "utf8", "check.py"])
            .current_dir(dir.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .group_spawn()
            .context("Could not start Python 3. Check that python is on PATH")?;
        Ok(Self {
            child,
            expected_cases: cases.len(),
            dir,
            start: Instant::now(),
            submission,
        })
    }

    pub fn poll(&mut self) -> Result<Option<RunResult>> {
        if let Some(status) = self.child.try_wait()? {
            ensure!(
                status.success(),
                "Python runner exited with {status}; check your Python installation"
            );
            let data = fs::read(self.dir.path().join("results.json"))?;
            let result: RunResult = serde_json::from_slice(&data)?;
            ensure!(
                result.checks.len() == self.expected_cases && self.expected_cases > 0,
                "Incomplete Python check results"
            );
            return Ok(Some(result));
        }
        if self.start.elapsed() > Duration::from_secs(5) {
            bail!("Timed out after 5 seconds. Check for an infinite loop.");
        }
        Ok(None)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // Reap the interpreter before removing its working tree, including on Esc.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    fn grade(drill: &Drill, source: &str, submit: bool) -> Checks {
        let mut run = Run::start(drill, source, submit.then_some(1)).unwrap();
        loop {
            if let Some(results) = run.poll().unwrap() {
                return results.checks;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn offline_solutions_pass_and_cases_detect_wrong_answers() {
        let api = available("api");
        let sdk = available("sdk");
        let mut all = catalog::load().unwrap();
        for base in catalog::seeds().unwrap() {
            for mode in crate::recipes::EXTRA {
                all.push(crate::recipes::variant(&base, mode));
            }
        }
        for exercise in all {
            let d = exercise.drill;
            if d.kind() == "api" && !api || d.kind() == "sdk" && !sdk {
                continue;
            }
            assert!(d.cases.len() > 1);
            assert_eq!(
                grade(&d, &d.solution, true),
                vec![None; d.cases.len()],
                "{}",
                d.id
            );
            if let Some(starter) = &d.starter {
                assert!(
                    grade(&d, starter, true).iter().any(Option::is_some),
                    "{} already passes",
                    d.id
                );
            }
            if !d.manual_only() {
                assert!(
                    grade(&d, "def solve(*args): return object()", true)
                        .iter()
                        .any(Option::is_some)
                );
            }
        }
    }

    #[test]
    fn log_size_counts_files_even_when_they_have_no_errors() {
        let mut d = catalog::load()
            .unwrap()
            .into_iter()
            .find(|item| item.drill.id == "log-errors:size")
            .unwrap()
            .drill;
        assert!(d.prompt.contains("files with no errors"));
        assert!(!d.prompt.contains("sorted"));
        d.cases.push((
            serde_json::json!({"quiet.log":"","sub/info.log":"INFO ok","ignore.LOG":"ERROR no"}),
            serde_json::json!([0, [2]]),
        ));
        assert_eq!(grade(&d, &d.solution, true), vec![None; d.cases.len()]);
    }

    #[test]
    fn example_is_not_a_submission() {
        let d = &catalog::load().unwrap()[0].drill;
        let code = "def solve(nums): return [4, 16]";
        assert_eq!(grade(d, code, false), vec![None]);
        assert!(grade(d, code, true)[1].is_some());
        assert!(
            grade(d, "def solve(nums):\n    return unknown", false)[0]
                .as_ref()
                .unwrap()
                .contains("Line 2: NameError")
        );
    }
}
