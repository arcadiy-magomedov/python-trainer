use crate::catalog::Drill;
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use tempfile::TempDir;

pub type Checks = Vec<Option<String>>;

#[derive(serde::Deserialize)]
pub struct RunResult {
    pub checks: Checks,
    pub output: String,
}

pub struct Run {
    child: Child,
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
            "cases": cases, "files": drill.files, "sample": submission.is_none()
        });
        fs::write(dir.path().join("exercise.py"), source)?;
        fs::write(dir.path().join("request.json"), request.to_string())?;
        fs::write(dir.path().join("check.py"), include_str!("check.py"))?;
        let child = Command::new("python")
            .args(["-I", "-B", "-X", "utf8", "check.py"])
            .current_dir(dir.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("Could not start Python 3. Check that python is on PATH")?;
        Ok(Self {
            child,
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
            return Ok(Some(serde_json::from_slice(&data)?));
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
        for exercise in catalog::load().unwrap() {
            let d = exercise.drill;
            assert!(d.cases.len() > 1);
            assert_eq!(
                grade(&d, &d.solution, true),
                vec![None; d.cases.len()],
                "{}",
                d.id
            );
            assert!(
                grade(&d, "def solve(x): return False", true)
                    .iter()
                    .any(Option::is_some)
            );
        }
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
