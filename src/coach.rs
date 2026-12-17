use crate::{
    catalog::Exercise,
    learning::now,
    recipes,
    runner::Run,
    store::{Stats, Store, Thread},
};
use anyhow::{Context, Result, bail, ensure};
use command_group::{CommandGroup, GroupChild};
use serde::Deserialize;
use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Command, Stdio},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tempfile::TempDir;

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub budget: usize,
    pub copilot: PathBuf,
    pub seed: u64,
    pub interview_minutes: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            budget: 10,
            copilot: "copilot".into(),
            seed: 17,
            interview_minutes: 30,
        }
    }
}

impl Config {
    pub fn read() -> Result<Self> {
        let path = dirs::config_dir()
            .context("No configuration directory")?
            .join("pytrain")
            .join("settings.toml");
        let mut config = if path.exists() {
            toml::from_str::<Config>(&std::fs::read_to_string(path)?)?
        } else {
            Self::default()
        };
        if let Some(path) = std::env::var_os("PYTRAIN_COPILOT") {
            config.copilot = path.into();
        } else if cfg!(windows) && config.copilot == std::path::Path::new("copilot") {
            // A project-local CLI avoids the VS Code launcher shim on Windows.
            for platform in ["win32-arm64", "win32-x64"] {
                let binary = PathBuf::from("target")
                    .join("coach-cli")
                    .join("node_modules")
                    .join("@github")
                    .join(format!("copilot-{platform}"))
                    .join("copilot.exe");
                if binary.is_file() {
                    config.copilot = std::path::absolute(binary)?;
                    break;
                }
            }
        }
        ensure!(
            (1..=180).contains(&config.interview_minutes),
            "interview_minutes must be 1..180"
        );
        Ok(config)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    variant: String,
    scenario: String,
}

fn parse(events: impl Read) -> Result<String> {
    let mut message = None;
    for line in BufReader::new(events.take(2_000_000)).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let event: serde_json::Value =
            serde_json::from_str(&line).context("Invalid Copilot event")?;
        match event["type"].as_str() {
            Some("assistant.message") => {
                message = event["data"]["content"].as_str().map(str::to_owned)
            }
            Some("session.error") => bail!("Copilot error. Check login and connection."),
            Some("tool.execution_start") => bail!("Unexpected tool use; disabling coach"),
            Some("result") if event["is_error"] == true || event["subtype"] == "error" => {
                bail!("Copilot request failed")
            }
            _ => {}
        }
    }
    message.context("Missing assistant response. Check Copilot CLI login.")
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(3000)
        .collect()
}

struct Call {
    process: GroupChild,
    reader: Option<JoinHandle<Result<String>>>,
    start: Instant,
    _dir: TempDir,
}

impl Call {
    fn poll(&mut self) -> Result<Option<String>> {
        ensure!(
            self.start.elapsed() < Duration::from_secs(90),
            "Copilot timed out"
        );
        let Some(status) = self.process.try_wait()? else {
            return Ok(None);
        };
        ensure!(
            status.success(),
            "Copilot unavailable. Check login and connection."
        );
        let reader = self.reader.take().context("Response already read")?;
        let answer = reader
            .join()
            .map_err(|_| anyhow::anyhow!("CLI reader stopped"))??;
        ensure!(!answer.trim().is_empty(), "Copilot returned no response");
        Ok(Some(answer))
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        if self.reader.is_some() {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }
}

enum Job {
    Generate {
        call: Call,
        base: usize,
        options: Vec<&'static str>,
    },
    Validate {
        item: Box<Exercise>,
        run: Run,
    },
}

struct Pending {
    thread: Thread,
    question: String,
    call: Call,
}

pub struct Coach {
    pub config: Config,
    pub status: String,
    pending: Option<Pending>,
    used: usize,
    failures: usize,
    enabled: bool,
    checked: bool,
    job: Option<Job>,
}

impl Coach {
    pub fn new(db: &Store, config: Config) -> Result<Self> {
        let used = db
            .get("coach_used")?
            .map(|s| s.parse())
            .transpose()?
            .unwrap_or(0);
        let enabled = config.budget > 0 && db.get("offline")?.as_deref() != Some("yes");
        Ok(Self {
            config,
            used,
            enabled,
            checked: false,
            failures: 0,
            job: None,
            pending: None,
            status: if enabled { "Ready" } else { "Offline" }.into(),
        })
    }

    pub fn label(&self) -> String {
        format!(
            "Copilot {}/{} calls | {}",
            self.used, self.config.budget, self.status
        )
    }

    pub fn toggle(&mut self, db: &Store) -> Result<()> {
        ensure!(self.config.budget > 0, "Copilot disabled by settings.toml");
        self.job = None;
        self.pending = None;
        self.enabled = !self.enabled;
        db.set("offline", if self.enabled { "no" } else { "yes" })?;
        self.status = if self.enabled { "Ready" } else { "Offline" }.into();
        self.failures = 0;
        Ok(())
    }

    pub fn reset(&mut self, db: &Store) -> Result<()> {
        ensure!(
            self.job.is_none() && self.pending.is_none(),
            "Wait for the current coach request"
        );
        db.set("coach_used", "0")?;
        self.used = 0;
        self.failures = 0;
        self.status = if self.enabled { "Ready" } else { "Offline" }.into();
        Ok(())
    }

    fn request(&mut self, db: &Store, prompt: &str) -> Result<Call> {
        ensure!(
            self.enabled && self.used < self.config.budget,
            "Coach disabled or session budget exhausted"
        );
        let dir = tempfile::tempdir()?;
        let flags = [
            "--no-custom-instructions",
            "--disable-builtin-mcps",
            "--available-tools",
            "--sync-session=off",
            "--output-format",
        ];
        if !self.checked {
            let info = Command::new(&self.config.copilot)
                .arg("--help")
                .current_dir(dir.path())
                .stdin(Stdio::null())
                .output()?;
            let help = String::from_utf8_lossy(&info.stdout);
            ensure!(
                info.status.success()
                    && flags
                        .iter()
                        .all(|f| help.contains(f.split('=').next().unwrap_or(f))),
                "Install GitHub Copilot CLI and sign in, or set PYTRAIN_COPILOT"
            );
            self.checked = true;
        }
        db.set("coach_used", &(self.used + 1).to_string())?;
        self.used += 1;
        let mut process = Command::new(&self.config.copilot)
            .args(flags)
            .args(["json", "-p", prompt])
            .current_dir(dir.path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .group_spawn()?;
        let stream = process
            .inner()
            .stdout
            .take()
            .context("No CLI event stream")?;
        let reader = thread::spawn(move || parse(stream));
        Ok(Call {
            process,
            reader: Some(reader),
            start: Instant::now(),
            _dir: dir,
        })
    }

    pub fn pending(&self, thread: Thread) -> Option<&str> {
        self.pending
            .as_ref()
            .filter(|p| p.thread == thread)
            .map(|p| p.question.as_str())
    }

    pub fn send(&mut self, db: &Store, thread: Thread, question: &str, prompt: &str) -> Result<()> {
        ensure!(
            self.pending.is_none(),
            "Copilot is still answering. Your question is kept here."
        );
        let call = self.request(db, prompt)?;
        self.pending = Some(Pending {
            thread,
            question: question.to_owned(),
            call,
        });
        Ok(())
    }

    pub fn poll_chat(&mut self, db: &Store) -> Option<(Thread, Result<String>)> {
        let pending = self.pending.as_mut()?;
        let answer = pending.call.poll().transpose()?;
        let pending = self.pending.take()?;
        let result = answer.and_then(|answer| {
            let turn = format!("You: {}\n\nCopilot: {}", pending.question, clean(&answer));
            db.append_turn(pending.thread, &turn)?;
            Ok(turn)
        });
        Some((pending.thread, result))
    }

    pub fn tick(
        &mut self,
        db: &Store,
        items: &[Exercise],
        stats: &[Stats],
        active: usize,
        allow_prefetch: bool,
    ) -> Result<Option<Exercise>> {
        if let Some(job) = &mut self.job {
            match job {
                Job::Validate { item, run } => {
                    if let Some(result) = run.poll()? {
                        ensure!(
                            result.checks.iter().all(Option::is_none),
                            "Generated challenge failed local validation"
                        );
                        db.remember(item)?;
                        let item = *item.clone();
                        self.job = None;
                        self.status = "Variation ready".into();
                        self.failures = 0;
                        return Ok(Some(item));
                    }
                }
                Job::Generate {
                    call,
                    base,
                    options,
                } => {
                    let Some(answer) = call.poll()? else {
                        return Ok(None);
                    };
                    let plan: Plan =
                        serde_json::from_str(answer.trim()).context("Invalid variation")?;
                    let mode = plan.variant.as_str();
                    ensure!(
                        options.contains(&mode)
                            && plan.scenario.len() <= 100
                            && !plan.scenario.is_empty()
                            && !plan.scenario.contains(['\r', '\n']),
                        "Invalid variation"
                    );
                    let mut item = recipes::variant(&items[*base], mode);
                    ensure!(
                        !items.iter().any(|e| e.drill.id == item.drill.id),
                        "Duplicate variation"
                    );
                    item.drill.origin = Some(format!("Copilot {}", now()));
                    item.drill.prompt = format!("{} {}", clean(&plan.scenario), item.drill.prompt);
                    let run = Run::start(&item.drill, &item.drill.solution, Some(0))?;
                    self.job = Some(Job::Validate {
                        item: Box::new(item),
                        run,
                    });
                    self.status = "Checking local solution".into();
                }
            }
        } else if self.enabled
            && allow_prefetch
            && self.pending.is_none()
            && self.used < self.config.budget
            && self.failures < 2
        {
            if items
                .iter()
                .zip(stats)
                .filter(|(e, s)| e.drill.origin.is_some() && s.shown == 0)
                .count()
                >= 3
            {
                return Ok(None);
            }
            for (i, e) in items
                .iter()
                .enumerate()
                .filter(|(_, e)| !e.drill.id.contains(':') && e.skill == items[active].skill)
            {
                let options: Vec<_> = recipes::EXTRA
                    .iter()
                    .copied()
                    .filter(|mode| {
                        !items
                            .iter()
                            .any(|x| x.drill.id == format!("{}:{mode}", e.drill.id))
                    })
                    .collect();
                if options.is_empty() {
                    continue;
                }
                let prompt = format!(
                    "No tools. Create an interview practice variant for {} / {}. Choose one variant from {options:?}: tail discards first, middle removes both ends, alternate groups even then odd positions. Return only JSON with fields variant (one allowed string), scenario (a short context sentence under 100 characters with no extra rules).",
                    e.skill.name, e.drill.family
                );
                let call = self.request(db, &prompt)?;
                self.job = Some(Job::Generate {
                    call,
                    base: i,
                    options,
                });
                self.status = "Generating variation".into();
                break;
            }
        }
        Ok(None)
    }

    pub fn failed(&mut self, err: anyhow::Error) {
        self.job = None;
        self.failures += 1;
        if !err.to_string().contains("variation") {
            self.failures = 2;
        }
        self.status = format!("Offline: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    #[test]
    fn missing_cli_does_not_spend_budget_or_block_practice() -> Result<()> {
        let db = Store::init(rusqlite::Connection::open_in_memory()?)?;
        let dir = tempfile::tempdir()?;
        let mut coach = Coach::new(
            &db,
            Config {
                copilot: dir.path().join("missing-cli"),
                ..Config::default()
            },
        )?;
        let items = catalog::load()?;
        let stats = vec![Stats::default(); items.len()];
        let error = coach
            .tick(&db, &items, &stats, 0, true)
            .err()
            .expect("missing CLI");
        coach.failed(error);
        assert!(coach.label().contains("Offline"));
        assert!(coach.tick(&db, &items, &stats, 0, true)?.is_none());
        assert_eq!(db.get("coach_used")?, None);
        Ok(())
    }

    #[test]
    fn exhausted_budget_and_offline_mode_survive_restart() -> Result<()> {
        let db = Store::init(rusqlite::Connection::open_in_memory()?)?;
        let items = catalog::load()?;
        let stats = vec![Stats::default(); items.len()];
        db.set("coach_used", "10")?;
        let mut coach = Coach::new(&db, Config::default())?;
        assert!(coach.tick(&db, &items, &stats, 0, true)?.is_none());
        assert!(coach.job.is_none());
        coach.toggle(&db)?;
        let mut restored = Coach::new(&db, Config::default())?;
        restored.reset(&db)?;
        assert!(restored.tick(&db, &items, &stats, 0, true)?.is_none());
        assert!(restored.job.is_none());
        Ok(())
    }

    #[test]
    fn parse_only_final_model_messages() {
        let data=b"{\"type\":\"assistant.message_delta\"}\n{\"type\":\"assistant.message\",\"data\":{\"content\":\"ok\"}}\n{\"type\":\"result\"}";
        assert_eq!(parse(&data[..]).unwrap(), "ok");
        for bad in [
            "not json",
            r#"{"type":"session.error"}"#,
            r#"{"type":"tool.execution_start"}"#,
        ] {
            assert!(parse(bad.as_bytes()).is_err());
        }
    }

    #[test]
    #[ignore = "uses one signed-in CLI call on a synthetic drill"]
    fn live_generation() -> Result<()> {
        let db = Store::init(rusqlite::Connection::open_in_memory()?)?;
        let mut config = Config::read()?;
        config.budget = 1;
        let mut coach = Coach::new(&db, config)?;
        let items = catalog::load()?;
        let stats = vec![Stats::default(); items.len()];
        loop {
            if let Some(item) = coach.tick(&db, &items, &stats, 0, true)? {
                assert!(item.drill.origin.is_some());
                assert_eq!(db.variants()?[0].drill.id, item.drill.id);
                assert_eq!(db.get("coach_used")?.as_deref(), Some("1"));
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }
}
