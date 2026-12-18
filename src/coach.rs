use crate::{
    catalog::Exercise,
    learning::now,
    runner::Run,
    store::{Stats, Store, Thread},
};
use anyhow::{Context, Result, bail, ensure};
use command_group::CommandGroup;
use serde::Deserialize;
use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub offline: bool,
    #[serde(rename = "budget")]
    legacy_budget: Option<usize>,
    pub copilot: PathBuf,
    pub seed: u64,
    pub interview_minutes: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            offline: false,
            legacy_budget: None,
            copilot: "copilot".into(),
            seed: 17,
            interview_minutes: 30,
        }
    }
}

impl Config {
    fn offline_only(&self) -> bool {
        // Previously, zero was the documented way to force offline practice.
        self.offline || self.legacy_budget == Some(0)
    }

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
    input: serde_json::Value,
    expected: serde_json::Value,
    scenario: String,
}

fn input_shape(id: &str) -> Option<&'static str> {
    match id {
        "even-squares" | "first-repeat" | "signal-gap" | "readings" => {
            Some("a JSON array of 2 to 8 integers between -100 and 100")
        }
        "headers" | "domains" | "clean-labels" | "word-counts" | "runs" | "backstage"
        | "incident" => Some("a JSON array of 2 to 8 strings, each at most 64 ASCII characters"),
        "radio" => Some("a single string of at most 64 ASCII characters"),
        _ => None,
    }
}

impl Plan {
    fn apply(self, base: &Exercise) -> Result<Exercise> {
        let short = |v: &serde_json::Value| {
            v.as_str().is_some_and(|s| {
                s.len() <= 64
                    && s.chars()
                        .all(|c| !c.is_control() || c.is_ascii_whitespace())
            })
        };
        let valid = match base.drill.id.as_str() {
            "radio" => short(&self.input),
            id => self.input.as_array().is_some_and(|xs| {
                (2..=8).contains(&xs.len())
                    && match id {
                        "even-squares" | "first-repeat" | "signal-gap" | "readings" => xs
                            .iter()
                            .all(|v| v.as_i64().is_some_and(|n| (-100..=100).contains(&n))),
                        _ => xs.iter().all(short),
                    }
            }),
        };
        ensure!(
            valid,
            "Invalid variation: wrong input shape for {}",
            base.drill.id
        );
        ensure!(
            self.scenario.len() <= 100
                && !self.scenario.trim().is_empty()
                && !self.scenario.contains(char::is_control),
            "Invalid variation: expected a short single-line scenario"
        );
        ensure!(
            self.expected.to_string().len() <= 1024,
            "Invalid variation: oversized answer"
        );
        ensure!(
            !base.drill.cases.iter().any(|(x, _)| x == &self.input),
            "Duplicate variation"
        );
        let mut item = base.clone();
        item.drill.cases.insert(0, (self.input, self.expected));
        item.drill.origin = Some(format!("Copilot {}", now()));
        item.drill.scenario = Some(self.scenario);
        Ok(item)
    }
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

const FLAGS: [&str; 5] = [
    "--no-custom-instructions",
    "--disable-builtin-mcps",
    "--available-tools",
    "--sync-session=off",
    "--output-format",
];

struct Call {
    result: Receiver<Result<String>>,
    // Dropping this sender disconnects the worker and cancels its process group.
    _lifetime: Sender<()>,
}

impl Call {
    fn start(path: PathBuf, checked: bool, prompt: String) -> Result<Self> {
        let (reply, result) = mpsc::channel();
        let (lifetime, commands) = mpsc::channel();
        thread::Builder::new()
            .name("copilot-call".into())
            .spawn(move || {
                let _ = reply.send(Self::run(path, checked, prompt, &commands));
            })?;
        Ok(Self {
            result,
            _lifetime: lifetime,
        })
    }

    fn run(
        path: PathBuf,
        checked: bool,
        prompt: String,
        commands: &Receiver<()>,
    ) -> Result<String> {
        let dir = tempfile::tempdir()?;
        let command = || {
            let mut cmd = Command::new(&path);
            cmd.current_dir(dir.path())
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            cmd
        };
        if !checked {
            let output = run_process(command().arg("--help"), commands, |stream| {
                let mut help = String::new();
                stream.take(2_000_000).read_to_string(&mut help)?;
                Ok(help)
            })?;
            ensure!(
                FLAGS
                    .iter()
                    .all(|f| output.contains(f.split('=').next().unwrap_or(f))),
                "Install GitHub Copilot CLI and sign in, or set PYTRAIN_COPILOT"
            );
        }
        run_process(
            command().args(FLAGS).args(["json", "-p", &prompt]),
            commands,
            parse,
        )
    }

    fn poll(&self, checked: &mut bool) -> Result<Option<String>> {
        match self.result.try_recv() {
            Ok(result) => {
                let answer = result?;
                *checked = true;
                Ok(Some(answer))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => bail!("Copilot worker stopped"),
        }
    }
}

fn run_process(
    command: &mut Command,
    commands: &Receiver<()>,
    read: impl FnOnce(std::process::ChildStdout) -> Result<String> + Send + 'static,
) -> Result<String> {
    ensure!(
        !matches!(commands.try_recv(), Err(TryRecvError::Disconnected)),
        "Cancelled"
    );
    let mut process = command
        .group()
        .kill_on_drop(true)
        .spawn()
        .context("Could not launch Copilot CLI")?;
    let stream = process
        .inner()
        .stdout
        .take()
        .context("No CLI event stream")?;
    let reader = thread::spawn(move || read(stream));
    let start = Instant::now();
    loop {
        let timeout = start.elapsed() >= Duration::from_secs(90);
        if timeout || matches!(commands.try_recv(), Err(TryRecvError::Disconnected)) {
            let _ = process.kill();
            let _ = process.wait();
            bail!(if timeout {
                "Copilot timed out"
            } else {
                "Cancelled"
            });
        }
        if let Some(status) = process.try_wait()? {
            ensure!(
                status.success(),
                "Copilot unavailable. Check login and connection."
            );
            let answer = reader
                .join()
                .map_err(|_| anyhow::anyhow!("CLI reader stopped"))??;
            ensure!(!answer.trim().is_empty(), "Copilot returned no response");
            return Ok(answer);
        }
        thread::sleep(Duration::from_millis(20));
    }
}

enum Job {
    Generate { call: Call, base: usize },
    Validate { item: Box<Exercise>, run: Run },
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
    failures: usize,
    enabled: bool,
    checked: bool,
    job: Option<Job>,
}

impl Coach {
    pub fn new(db: &Store, config: Config) -> Result<Self> {
        let enabled = !config.offline_only() && db.get("offline")?.as_deref() != Some("yes");
        Ok(Self {
            config,
            enabled,
            checked: false,
            failures: 0,
            job: None,
            pending: None,
            status: if enabled { "Ready" } else { "Offline" }.into(),
        })
    }

    pub fn label(&self) -> String {
        format!("Copilot | {}", self.status)
    }

    pub fn toggle(&mut self, db: &Store) -> Result<()> {
        ensure!(
            !self.config.offline_only(),
            "Copilot disabled by settings.toml"
        );
        self.job = None;
        self.pending = None;
        self.enabled = !self.enabled;
        db.set("offline", if self.enabled { "no" } else { "yes" })?;
        self.status = if self.enabled { "Ready" } else { "Offline" }.into();
        self.failures = 0;
        Ok(())
    }

    fn request(&self, prompt: &str) -> Result<Call> {
        ensure!(
            !self.config.offline_only(),
            "Copilot is offline in settings.toml"
        );
        ensure!(
            self.enabled,
            "Copilot is offline. Enable it with Esc > C > T from the editor."
        );
        Call::start(self.config.copilot.clone(), self.checked, prompt.to_owned())
    }

    pub fn pending(&self, thread: Thread) -> Option<&str> {
        self.pending
            .as_ref()
            .filter(|p| p.thread == thread)
            .map(|p| p.question.as_str())
    }

    pub fn send(&mut self, thread: Thread, question: &str, prompt: &str) -> Result<()> {
        ensure!(
            self.pending.is_none(),
            "Copilot is still answering. Your question is kept here."
        );
        let call = self.request(prompt)?;
        self.pending = Some(Pending {
            thread,
            question: question.to_owned(),
            call,
        });
        Ok(())
    }

    pub fn poll_chat(&mut self, db: &Store) -> Option<(Thread, String, Result<String>)> {
        let pending = self.pending.as_mut()?;
        let answer = pending.call.poll(&mut self.checked).transpose()?;
        let pending = self.pending.take()?;
        let result = answer.and_then(|answer| {
            let turn = format!("You: {}\n\nCopilot: {}", pending.question, clean(&answer));
            db.append_turn(pending.thread, &turn)?;
            Ok(turn)
        });
        Some((pending.thread, pending.question, result))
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
                        if items[active].drill.id == item.drill.id {
                            self.job = None;
                            self.status = "Ready".into();
                            return Ok(None);
                        }
                        db.remember(item)?;
                        let item = *item.clone();
                        self.job = None;
                        self.status = "Variation ready".into();
                        self.failures = 0;
                        return Ok(Some(item));
                    }
                }
                Job::Generate { call, base } => {
                    let Some(answer) = call.poll(&mut self.checked)? else {
                        return Ok(None);
                    };
                    let plan: Plan = serde_json::from_str(answer.trim()).context(
                        "Invalid variation: expected JSON with input, expected and scenario",
                    )?;
                    let item = plan.apply(&items[*base])?;
                    let run = Run::start(&item.drill, &item.drill.solution, Some(0))?;
                    self.job = Some(Job::Validate {
                        item: Box::new(item),
                        run,
                    });
                    self.status = "Checking local solution".into();
                }
            }
        } else if self.enabled && allow_prefetch && self.pending.is_none() && self.failures < 2 {
            if items
                .iter()
                .zip(stats)
                .filter(|(e, s)| e.drill.featured() && s.shown == 0)
                .count()
                >= 3
            {
                return Ok(None);
            }
            if let Some((i, e, shape)) = items
                .iter()
                .enumerate()
                .filter(|(i, e)| {
                    *i != active
                        && e.drill.origin.is_none()
                        && stats[*i].shown == 0
                        && e.skill == items[active].skill
                })
                .filter_map(|(i, e)| input_shape(&e.drill.id).map(|shape| (i, e, shape)))
                .next()
            {
                let prompt = format!(
                    "No tools. Invent a playful new edge case for this Python task:\n{}\nRespond with a bare JSON object only, no Markdown or explanation. The three keys must be input ({shape}, not a dictionary of arguments), expected (exact return value as JSON), scenario (one sentence under 70 ASCII characters, no extra rules or spoilers).",
                    e.drill.instructions()
                );
                let call = self.request(&prompt)?;
                self.job = Some(Job::Generate { call, base: i });
                self.status = "Creating a new example".into();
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
    fn missing_cli_does_not_block_practice() -> Result<()> {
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
        let start = Instant::now();
        let error = loop {
            if let Err(err) = coach.tick(&db, &items, &stats, 0, true) {
                break err;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "missing CLI should fail"
            );
            thread::sleep(Duration::from_millis(10));
        };
        coach.failed(error);
        assert!(coach.label().contains("Offline"));
        assert!(coach.tick(&db, &items, &stats, 0, true)?.is_none());
        assert_eq!(db.get("coach_used")?, None);
        Ok(())
    }

    #[test]
    fn legacy_counter_does_not_block_chat_or_generation() -> Result<()> {
        let db = Store::init(rusqlite::Connection::open_in_memory()?)?;
        let dir = tempfile::tempdir()?;
        let mut config: Config = toml::from_str("budget = 10")?;
        config.copilot = dir.path().join("missing-cli");
        db.set("coach_used", "10")?;
        let mut coach = Coach::new(&db, config)?;
        let items = catalog::seeds()?;
        let stats = vec![Stats::default(); items.len()];
        coach.tick(&db, &items, &stats, 0, true)?;
        assert!(matches!(coach.job, Some(Job::Generate { .. })));
        let thread = Thread::Practice(1);
        coach.send(thread, "question", "synthetic")?;
        assert_eq!(coach.pending(thread), Some("question"));
        assert_eq!(db.get("coach_used")?.as_deref(), Some("10"));
        Ok(())
    }

    #[test]
    fn offline_mode_survives_restart_and_legacy_zero_stays_offline() -> Result<()> {
        let db = Store::init(rusqlite::Connection::open_in_memory()?)?;
        let items = catalog::load()?;
        let stats = vec![Stats::default(); items.len()];
        let mut coach = Coach::new(&db, Config::default())?;
        coach.toggle(&db)?;
        let mut restored = Coach::new(&db, Config::default())?;
        assert!(restored.tick(&db, &items, &stats, 0, true)?.is_none());
        assert!(restored.job.is_none());
        assert!(restored.request("test").is_err());
        restored.toggle(&db)?;
        for settings in ["offline = true", "budget = 0"] {
            let disabled = Coach::new(&db, toml::from_str(settings)?)?;
            assert!(disabled.request("test").is_err());
        }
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
        db.set("coach_used", "10")?;
        let mut coach = Coach::new(&db, Config::read()?)?;
        let items = catalog::load()?;
        let stats = vec![Stats::default(); items.len()];
        loop {
            if let Some(item) = coach.tick(&db, &items, &stats, 0, true)? {
                assert!(item.drill.origin.is_some());
                assert_eq!(db.variants()?[0].drill.id, item.drill.id);
                assert_eq!(db.get("coach_used")?.as_deref(), Some("10"));
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }
}
