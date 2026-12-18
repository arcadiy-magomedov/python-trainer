use crate::{
    catalog::{self, Exercise},
    chat::{Action, Chat},
    coach::{Coach, Config},
    learning::{self, Learning},
    runner::{Checks, FILE_BREAK, Run},
    store::{Session, Stats, Store, Thread},
    vocabulary::{APIS, Goal, Mode},
};
use anyhow::Result;
use crossterm::event::{Event, KeyCode::*, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::style::Stylize;
use std::time::{Duration, Instant};
use tui_textarea::{CursorMove, TextArea};

#[derive(PartialEq, Clone, Copy)]
pub enum Screen {
    Practice,
    Menu,
    Browse,
    ConfirmReveal,
    Reference,
    Solution,
    Details,
    History,
    Dashboard,
    Vocabulary,
    Coach,
    Chat,
    Recover,
    Settings,
    Export,
    Discard,
}

pub struct App {
    db: Store,
    pub items: Vec<Exercise>,
    pub stats: Vec<Stats>,
    pub session: Session,
    pub editor: TextArea<'static>,
    second: TextArea<'static>,
    pub in_helpers: bool,
    pub submitted: Option<String>,
    pub screen: Screen,
    pub selected: usize,
    pub api_index: usize,
    pub message: String,
    pub run: Option<Run>,
    pub scroll: u16,
    pub learning: Learning,
    pub coach: Coach,
    pub focus: Option<String>,
    pub interview: bool,
    pub history: String,
    pub page: usize,
    pub notice: String,
    pub missing: Vec<String>,
    pub chat: Option<Chat>,
    focused: bool,
    last_saved: Instant,
    dirty: bool,
}

fn editor(text: &str) -> TextArea<'static> {
    let mut editor = TextArea::new(text.split('\n').map(str::to_owned).collect());
    editor.set_tab_length(4);
    editor.set_hard_tab_indent(false);
    editor.move_cursor(CursorMove::Bottom);
    editor.move_cursor(CursorMove::End);
    editor.set_line_number_style(ratatui::style::Style::new().dark_gray());
    editor.set_cursor_line_style(
        ratatui::style::Style::new().bg(ratatui::style::Color::Rgb(30, 42, 57)),
    );
    editor
}

fn buffers(source: &str) -> (TextArea<'static>, TextArea<'static>) {
    let (main, helpers) = source.split_once(FILE_BREAK).unwrap_or((source, ""));
    (editor(main), editor(helpers))
}

fn feedback(checks: &Checks) -> String {
    let passed = checks.iter().filter(|c| c.is_none()).count();
    let mut text = format!("{passed}/{} passed", checks.len());
    for (i, error) in checks.iter().enumerate() {
        if let Some(error) = error {
            let clean = error.replace(char::is_control, " ");
            text.push_str(&format!("\nCase {}: {clean}", i + 1));
        }
    }
    text
}

impl App {
    pub fn new(mut db: Store) -> Result<Self> {
        let config = if cfg!(test) {
            let mut config = Config::default();
            config.offline = true;
            config
        } else {
            Config::read()?
        };
        let coach = Coach::new(&db, config)?;
        let mut items = catalog::load()?;
        for saved in db.variants()? {
            catalog::restore_variant(&mut items, saved);
        }
        let missing: Vec<String> = ["api", "sdk"]
            .into_iter()
            .filter(|kind| !crate::runner::available(kind))
            .map(String::from)
            .collect();
        items.retain(|item| !missing.iter().any(|kind| kind == item.drill.kind()));
        let session = db.resume(&mut items)?;
        let stats = db.stats(&items)?;
        let learning = db.learning()?;
        let focus = db.get("focus")?.filter(|s| {
            !s.is_empty()
                && items.iter().any(|e| {
                    (e.skill.area == *s || e.skill.name == *s)
                        && !missing.iter().any(|kind| kind == e.drill.kind())
                })
        });
        let interview =
            db.get("interview")?.as_deref() == Some(&session.id.to_string()) && !session.solved;
        let screen = if db.pending(session.id)?.is_some() {
            Screen::Recover
        } else {
            Screen::Practice
        };
        let message = if missing
            .iter()
            .any(|kind| kind == items[session.index].drill.kind())
        {
            "This drill needs extra Python packages. Install them from requirements.txt or press F3 to skip.".into()
        } else if session.attempts == 0
            && matches!(session.goal.mode, Mode::Discover | Mode::Rewrite)
        {
            session.goal.lesson()
        } else {
            session
                .last_result
                .as_ref()
                .map(feedback)
                .unwrap_or_else(|| {
                    "Complete solve(). F5 runs the example. F6 checks all cases.".into()
                })
        };
        let (editor, second) = buffers(&session.draft);
        let submitted = db.last_submission(session.id)?.map(|p| p.code);
        Ok(Self {
            editor,
            second,
            in_helpers: false,
            submitted,
            coach,
            learning,
            focus,
            interview,
            missing,
            history: String::new(),
            page: 0,
            chat: None,
            notice: String::new(),
            db,
            items,
            stats,
            selected: session.index,
            api_index: 0,
            session,
            screen,
            message,
            run: None,
            scroll: 0,
            focused: true,
            last_saved: Instant::now(),
            dirty: false,
        })
    }

    pub fn current(&self) -> &Exercise {
        &self.items[self.session.index]
    }

    pub fn skill_stats(&self, index: usize) -> Stats {
        let skill = &self.items[index].skill;
        let mut total = Stats::default();
        for (item, stats) in self.items.iter().zip(&self.stats) {
            if item.skill == *skill {
                total.add(stats);
            }
        }
        total
    }

    fn snapshot(&self) -> String {
        let (main, helper) = if self.in_helpers {
            (&self.second, &self.editor)
        } else {
            (&self.editor, &self.second)
        };
        let mut text = main.lines().join("\n");
        let helpers = helper.lines().join("\n");
        if !helpers.is_empty() {
            text.push_str(FILE_BREAK);
            text.push_str(&helpers);
        }
        text
    }

    fn save(&mut self) -> Result<()> {
        self.session.draft = self.snapshot();
        self.db.save(&self.session)?;
        self.dirty = false;
        self.last_saved = Instant::now();
        Ok(())
    }

    fn begin(&mut self, index: usize) -> Result<()> {
        self.start_goal(index, Goal::default())
    }

    fn start_goal(&mut self, index: usize, goal: Goal) -> Result<()> {
        self.ensure_available(index)?;
        self.save()?;
        self.interview = false;
        self.session = self.db.begin_goal(&self.items[index], index, &goal)?;
        self.chat = None;
        (self.editor, self.second) = buffers(&self.session.draft);
        self.in_helpers = false;
        self.submitted = None;
        self.screen = Screen::Practice;
        self.message = if matches!(goal.mode, Mode::Discover | Mode::Rewrite) {
            goal.lesson()
        } else if self.stats[index].shown > 0 {
            "Review: practice from memory. Repeats are not new skill evidence.".into()
        } else {
            "New drill. F5 runs the example. F6 checks all cases.".into()
        };
        self.stats = self.db.stats(&self.items)?;
        self.learning = self.db.learning()?;
        Ok(())
    }

    fn advance(&mut self, interview: bool) -> Result<()> {
        let (index, reason, goal) = self
            .learning
            .select(
                &self.items,
                &self.stats,
                self.session.id,
                learning::now(),
                self.focus.as_deref(),
                self.coach.config.seed,
            )
            .ok_or_else(|| {
                anyhow::anyhow!("No drills for this focus. Reset focus in the browser.")
            })?;
        self.start_goal(index, if interview { Goal::default() } else { goal })?;
        if !matches!(self.session.goal.mode, Mode::Discover | Mode::Rewrite) {
            self.message = reason.into();
        }
        Ok(())
    }

    pub fn rewrite(&self) -> Option<Goal> {
        let s = &self.session;
        if !s.solved || self.interview {
            return None;
        }
        if s.goal.mode != Mode::Free {
            return (!s.goal.met(&s.used)).then(|| Goal {
                mode: Mode::Rewrite,
                names: s.goal.names.clone(),
            });
        }
        if self.current().drill.starter.is_some() || self.current().drill.kind() == "counterexample"
        {
            return None;
        }
        self.learning
            .vocabulary
            .alternative(&self.current().drill, &s.used)
    }

    fn practice_api(&mut self) -> Result<()> {
        let api = &APIS[self.api_index];
        let index = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                !e.drill.manual_only()
                    && api.fits(&e.drill)
                    && !self.missing.iter().any(|k| k == e.drill.kind())
            })
            .min_by_key(|(i, e)| {
                (
                    self.learning
                        .last_problem
                        .get(e.drill.root())
                        .copied()
                        .unwrap_or(0),
                    e.drill.level,
                    e.drill.starter.is_some(),
                    self.stats[*i].last_id,
                )
            })
            .map(|(i, _)| i)
            .ok_or_else(|| {
                anyhow::anyhow!("API unavailable. Install requirements.txt and restart.")
            })?;
        let mode = if self
            .learning
            .vocabulary
            .get(api)
            .is_some_and(|p| p.passes > 0)
        {
            Mode::Recall
        } else {
            Mode::Discover
        };
        self.start_goal(index, Goal::new(mode, &[api]))
    }

    pub fn remaining(&self) -> u64 {
        (self.coach.config.interview_minutes * 60).saturating_sub(self.session.elapsed_ms / 1000)
    }

    fn end_interview(&mut self) -> Result<()> {
        self.db.set("interview", "")?;
        self.interview = false;
        Ok(())
    }

    fn update_coach(&mut self) -> Result<()> {
        let allow = !self.interview
            && self.focused
            && self.screen == Screen::Practice
            && self.run.is_none();
        if let Some(item) = self.coach.tick(
            &self.db,
            &self.items,
            &self.stats,
            self.session.index,
            allow,
        )? {
            catalog::restore_variant(&mut self.items, item);
        }
        Ok(())
    }

    pub fn tick(&mut self, elapsed: Duration) {
        if let Some((thread, question, result)) = self.coach.poll_chat(&self.db) {
            if let Some(chat) = &mut self.chat
                && chat.thread == thread
            {
                let result = result.and_then(|turn| {
                    if thread == Thread::Practice(self.session.id) {
                        self.db.use_reference(&mut self.session)?;
                    }
                    Ok(turn)
                });
                chat.receive(question, result);
                if self.screen == Screen::Chat {
                    self.scroll = 0;
                }
            } else if let Err(err) = result {
                self.coach.status = err.to_string();
            }
        }
        if let Err(err) = self.update_coach() {
            self.coach.failed(err);
        }
        if self.interview && self.remaining() == 0 && self.run.is_none() {
            match self.end_interview() {
                Ok(()) => {
                    self.message = "Time is up. Interview ended; continue in practice mode.".into()
                }
                Err(err) => self.message = err.to_string(),
            }
        }
        if let Some(run) = &mut self.run {
            let result = run.poll();
            if matches!(result, Ok(None)) {
                return;
            }
            let id = run.submission;
            self.run = None;
            match result {
                Ok(Some(result)) => {
                    self.message = feedback(&result.checks);
                    if let Some(id) = id {
                        if let Err(err) =
                            self.db
                                .finish(&mut self.session, id, result.checks, result.used)
                        {
                            self.screen = Screen::Recover;
                            self.message = format!("Result not saved: {err}. Retry or cancel.");
                        } else {
                            if let Err(err) = self.refresh() {
                                self.message = format!("Progress unavailable: {err}");
                            }
                        }
                    } else {
                        self.message = format!("Example only: {}", self.message);
                        if !result.output.is_empty() {
                            self.message.push_str("\nOutput: ");
                            self.message.extend(result.output.chars().map(|c| match c {
                                '\n' => '\n',
                                c if c.is_control() => ' ',
                                c => c,
                            }));
                        }
                    }
                }
                Err(err) => {
                    self.message = format!("Not graded: {err:#}");
                    if let Err(err) = self.db.cancel(self.session.id) {
                        self.message = format!("Recovery error: {err}");
                    }
                }
                Ok(None) => unreachable!(),
            }
        } else if self.focused && self.screen == Screen::Practice && !self.session.solved {
            self.session.elapsed_ms += elapsed.as_millis() as u64;
            let interval = if self.dirty {
                Duration::from_millis(400)
            } else {
                Duration::from_secs(5)
            };
            if self.last_saved.elapsed() >= interval
                && let Err(err) = self.save()
            {
                self.last_saved = Instant::now();
                self.message = format!("Draft not saved: {err}");
            }
        }
    }

    fn refresh(&mut self) -> Result<()> {
        self.chat = None;
        if self.interview {
            self.end_interview()?;
        }
        self.stats = self.db.stats(&self.items)?;
        self.learning = self.db.learning()?;
        self.submitted = self.db.last_submission(self.session.id)?.map(|p| p.code);
        if self.submitted.as_deref() != Some(self.snapshot().as_str()) {
            self.message
                .push_str("\nEarlier submission graded. Your later edits are preserved.");
            self.save()?;
        }
        Ok(())
    }

    fn ensure_available(&self, index: usize) -> Result<()> {
        let kind = self.items[index].drill.kind();
        anyhow::ensure!(
            !self.missing.iter().any(|m| m == kind),
            "Missing {kind} packages. Install the packages in requirements.txt and restart."
        );
        Ok(())
    }

    pub fn event(&mut self, event: Event) -> bool {
        match event {
            Event::FocusLost => {
                self.focused = false;
                if let Err(err) = self.save() {
                    self.message = format!("Draft not saved: {err}");
                }
            }
            Event::FocusGained => self.focused = true,
            Event::Paste(text) if self.screen == Screen::Chat => {
                if let Some(chat) = &mut self.chat {
                    chat.input.insert_str(&text);
                }
            }
            Event::Paste(text) if self.editable() => {
                self.session.pasted = true;
                self.editor.insert_str(&text);
                self.dirty = true;
            }
            Event::Key(key) if key.kind != KeyEventKind::Release => match self.key(key) {
                Ok(quit) => return quit,
                Err(err) => {
                    self.screen = Screen::Practice;
                    self.message = format!("Action failed: {err:#}");
                }
            },
            _ => {}
        }
        false
    }

    fn editable(&self) -> bool {
        self.screen == Screen::Practice && !self.session.solved
    }

    fn open_chat(&mut self, action: Action) -> Result<()> {
        if self.chat.is_none() {
            self.chat = Some(Chat::load(
                &self.db,
                self.session.id,
                &self.current().drill,
            )?);
        }
        let chat = self.chat.as_mut().expect("chat initialized above");
        let question = chat.starter(action)?;
        self.screen = Screen::Chat;
        self.scroll = 0;
        if let Some(question) = question
            && self.coach.pending(chat.thread).is_none()
            && let Err(err) = chat.send(&mut self.coach, question)
        {
            chat.error = err.to_string();
        }
        Ok(())
    }

    fn key(&mut self, key: KeyEvent) -> Result<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == Char('q') {
            self.save()?;
            return Ok(true);
        }
        if self.run.is_some()
            && (matches!(key.code, Esc | F(_)) || ctrl && matches!(key.code, Char('n' | 'p')))
        {
            if key.code == Esc {
                self.run = None;
                self.db.cancel(self.session.id)?;
                self.message = "Cancelled. No grade recorded.".into();
            }
            return Ok(false);
        }
        match self.screen {
            Screen::Recover => {
                if key.code == Char('r') {
                    self.ensure_available(self.session.index)?;
                    if let Some((id, code)) = self.db.pending(self.session.id)? {
                        self.run = Some(Run::start(&self.current().drill, &code, Some(id))?);
                    }
                    self.screen = Screen::Practice;
                } else if key.code == Esc {
                    self.db.cancel(self.session.id)?;
                    self.screen = Screen::Practice;
                }
            }
            Screen::Discard => match key.code {
                Char('y') => return Ok(true),
                _ => self.screen = Screen::Menu,
            },
            Screen::Export => self.screen = Screen::Menu,
            Screen::Chat => {
                let chat = self.chat.as_mut().expect("chat screen requires a thread");
                match key.code {
                    Esc | F(12) => {
                        self.screen = Screen::Practice;
                        self.scroll = 0;
                    }
                    PageUp => self.scroll = self.scroll.saturating_add(5),
                    PageDown => self.scroll = self.scroll.saturating_sub(5),
                    Enter if key.modifiers.contains(KeyModifiers::SHIFT) => {
                        chat.input.insert_newline()
                    }
                    Enter => {
                        let question = chat.input.lines().join("\n");
                        match chat.send(&mut self.coach, &question) {
                            Ok(()) => {
                                chat.input = TextArea::default();
                                self.scroll = 0;
                            }
                            Err(err) => chat.error = err.to_string(),
                        }
                    }
                    _ => {
                        chat.input.input(key);
                    }
                }
            }
            Screen::Coach => match key.code {
                Esc => self.screen = Screen::Menu,
                Char('t') => self.coach.toggle(&self.db)?,
                Enter => self.open_chat(Action::Open)?,
                Char('r') => self.open_chat(Action::Review)?,
                Char('e') => self.open_chat(Action::Explain)?,
                _ => self.move_scroll(key.code),
            },
            Screen::Vocabulary => match key.code {
                Char('p') if ctrl => self.screen = Screen::Practice,
                Esc | F(11) => self.screen = Screen::Practice,
                Up => self.api_index = (self.api_index + APIS.len() - 1) % APIS.len(),
                Down => self.api_index = (self.api_index + 1) % APIS.len(),
                PageUp => self.api_index = self.api_index.saturating_sub(8),
                PageDown => self.api_index = (self.api_index + 8).min(APIS.len() - 1),
                Home => self.api_index = 0,
                End => self.api_index = APIS.len() - 1,
                Enter => self.practice_api()?,
                _ => {}
            },
            Screen::Dashboard | Screen::History | Screen::Settings => match key.code {
                Esc => self.screen = Screen::Menu,
                Left | Right if self.screen == Screen::History => {
                    let offset = if key.code == Left {
                        self.page.saturating_sub(1)
                    } else {
                        self.page + 1
                    };
                    if let Some(entry) = self.db.history(offset)? {
                        self.history = entry;
                        self.page = offset;
                        self.scroll = 0;
                    }
                }
                _ => self.move_scroll(key.code),
            },
            Screen::Menu => {
                if matches!(key.code, Up | Down | PageDown | PageUp | Home) {
                    self.move_scroll(key.code);
                    return Ok(false);
                }
                self.scroll = 0;
                if self.interview
                    && !matches!(key.code, Esc | Enter | Char('q' | 'i' | 'r' | 's' | 'd'))
                {
                    return Ok(false);
                }
                let action = match key.code {
                    Char('a') => {
                        self.screen = Screen::Dashboard;
                        return Ok(false);
                    }
                    Char('c') => {
                        self.screen = Screen::Coach;
                        return Ok(false);
                    }
                    Char('g') => {
                        self.screen = Screen::Settings;
                        return Ok(false);
                    }
                    Char('l') => {
                        self.history = self
                            .db
                            .history(0)?
                            .unwrap_or_else(|| "No submissions yet".into());
                        self.page = 0;
                        self.screen = Screen::History;
                        return Ok(false);
                    }
                    Char('x') => {
                        let mut file = tempfile::Builder::new()
                            .prefix("pytrain-")
                            .suffix(".py")
                            .tempfile()?;
                        use std::io::Write;
                        file.write_all(self.snapshot().as_bytes())?;
                        self.notice = format!("Exported to {}", file.keep()?.1.display());
                        self.screen = Screen::Export;
                        return Ok(false);
                    }
                    Char('z') => {
                        self.screen = Screen::Discard;
                        return Ok(false);
                    }
                    Char('i') => {
                        if self.interview {
                            self.end_interview()?;
                        } else {
                            self.advance(true)?;
                            self.db.set("interview", &self.session.id.to_string())?;
                            self.interview = true;
                            self.message =
                                "Interview: submit to finish. No hints or reveals.".into();
                        }
                        self.screen = Screen::Practice;
                        return Ok(false);
                    }
                    Char('q') => {
                        self.save()?;
                        return Ok(true);
                    }
                    Char('b') => F(2),
                    Char('n') => F(3),
                    Char('r') => F(5),
                    Char('s') => F(6),
                    Char('e') => F(10),
                    Char('k') => F(1),
                    Char('p') => F(11),
                    Char('w') if self.session.solved => {
                        self.screen = Screen::Practice;
                        self.start_rewrite()?;
                        return Ok(false);
                    }
                    Char('h') => F(7),
                    Char('v') => F(8),
                    Char('d') => F(4),
                    Esc | Enter => {
                        self.screen = Screen::Practice;
                        return Ok(false);
                    }
                    _ => return Ok(false),
                };
                self.screen = Screen::Practice;
                self.action(action)?;
            }
            Screen::Browse => match key.code {
                Left | Right => {
                    let skill = &self.items[self.selected].skill;
                    let mut skills = Vec::new();
                    for (i, item) in self.items.iter().enumerate() {
                        if !item.drill.manual_only()
                            && !skills
                                .iter()
                                .any(|&j: &usize| self.items[j].skill == item.skill)
                        {
                            skills.push(i);
                        }
                    }
                    if let Some(pos) = skills.iter().position(|&i| self.items[i].skill == *skill) {
                        let step = if key.code == Right {
                            1
                        } else {
                            skills.len() - 1
                        };
                        self.selected = skills[(pos + step) % skills.len()];
                    }
                }
                Home => self.selected = 0,
                End => self.selected = self.items.len() - 1,
                PageUp => self.selected = self.selected.saturating_sub(10),
                PageDown => self.selected = (self.selected + 10).min(self.items.len() - 1),
                Char('a' | 's' | 'x') => {
                    if key.code != Char('x') {
                        self.ensure_available(self.selected)?;
                    }
                    let skill = &self.items[self.selected].skill;
                    self.focus = match key.code {
                        Char('s') => Some(skill.name.clone()),
                        Char('a') => Some(skill.area.clone()),
                        _ => None,
                    };
                    self.db.set("focus", self.focus.as_deref().unwrap_or(""))?;
                    self.advance(false)?;
                }
                Esc => self.screen = Screen::Practice,
                Up | Char('k') => {
                    self.selected = (self.selected + self.items.len() - 1) % self.items.len()
                }
                Down | Char('j') => self.selected = (self.selected + 1) % self.items.len(),
                Enter if self.selected == self.session.index => self.screen = Screen::Practice,
                Enter => self.begin(self.selected)?,
                _ => {}
            },
            Screen::ConfirmReveal => match key.code {
                Char('y') => {
                    self.session.revealed = true;
                    self.save()?;
                    self.stats = self.db.stats(&self.items)?;
                    self.screen = Screen::Solution;
                }
                Esc | Char('n') => self.screen = Screen::Practice,
                _ => {}
            },
            Screen::Solution | Screen::Details | Screen::Reference => match key.code {
                F(1) if self.screen == Screen::Reference => self.screen = Screen::Practice,
                Esc | Enter => {
                    if self.screen == Screen::Solution && !self.session.solved {
                        (self.editor, self.second) = buffers(&self.current().starter());
                        self.in_helpers = false;
                        self.message = "Rewrite from memory. This round is assisted.".into();
                        self.save()?;
                    }
                    self.screen = Screen::Practice;
                }
                _ => self.move_scroll(key.code),
            },
            Screen::Practice => match key.code {
                Esc => {
                    self.scroll = 0;
                    self.screen = Screen::Menu;
                    self.notice.clear();
                    if let Err(err) = self.save() {
                        self.notice = format!("Draft not saved: {err}");
                    }
                }
                F(9) => {
                    std::mem::swap(&mut self.editor, &mut self.second);
                    self.in_helpers = !self.in_helpers;
                }
                F(_) => self.action(key.code)?,
                Enter if self.session.solved => {
                    if self.session.goal.required()
                        && let Some(goal) = self.rewrite()
                    {
                        self.start_goal(self.session.index, goal)?;
                    } else {
                        self.advance(false)?;
                    }
                }
                Char('w') if self.session.solved => self.start_rewrite()?,
                Char('n') if ctrl => self.action(F(4))?,
                Char('p') if ctrl => self.action(F(11))?,
                _ if self.editable() => {
                    if key.code == Enter {
                        let (row, col) = self.editor.cursor();
                        let prefix: String = self.editor.lines()[row].chars().take(col).collect();
                        let indent = prefix.chars().take_while(|c| *c == ' ').count()
                            + if prefix.trim_end().ends_with(':') {
                                4
                            } else {
                                0
                            };
                        self.editor.insert_str(format!("\n{}", " ".repeat(indent)));
                    } else if ctrl && key.code == Char('z') {
                        self.editor.undo();
                    } else if ctrl && key.code == Char('y') {
                        self.editor.redo();
                    } else {
                        self.editor.input(key);
                    }
                    self.dirty = true;
                }
                _ => {}
            },
        }
        Ok(false)
    }

    fn start_rewrite(&mut self) -> Result<()> {
        if let Some(goal) = self.rewrite() {
            self.start_goal(self.session.index, goal)?;
        }
        Ok(())
    }

    fn move_scroll(&mut self, key: crossterm::event::KeyCode) {
        match key {
            Down => self.scroll = self.scroll.saturating_add(1),
            Up => self.scroll = self.scroll.saturating_sub(1),
            PageDown => self.scroll = self.scroll.saturating_add(8),
            PageUp => self.scroll = self.scroll.saturating_sub(8),
            Home => self.scroll = 0,
            _ => {}
        }
    }

    fn action(&mut self, code: crossterm::event::KeyCode) -> Result<()> {
        if self.interview && !matches!(code, F(4..=6)) {
            return Ok(());
        }
        self.save()?;
        self.scroll = 0;
        match code {
            F(1) => {
                self.db.use_reference(&mut self.session)?;
                self.screen = Screen::Reference;
            }
            F(2) => {
                self.selected = self.session.index;
                self.screen = Screen::Browse;
            }
            F(3) => self.advance(false)?,
            F(11) => self.screen = Screen::Vocabulary,
            F(4) => self.screen = Screen::Details,
            F(10) => self.open_chat(Action::Explain)?,
            F(12) => self.open_chat(Action::Open)?,
            F(5) | F(6) if !self.session.solved => {
                self.ensure_available(self.session.index)?;
                let id = if code == F(6) {
                    Some(self.db.submit(&self.session)?)
                } else {
                    None
                };
                match Run::start(&self.current().drill, &self.session.draft, id) {
                    Ok(run) => self.run = Some(run),
                    Err(err) => {
                        self.db.cancel(self.session.id)?;
                        return Err(err);
                    }
                }
            }
            F(7) if !self.session.solved => {
                self.session.hints += 1;
                self.save()?;
                self.stats = self.db.stats(&self.items)?;
                if self.session.hints > 1 {
                    self.db.use_reference(&mut self.session)?;
                    self.screen = Screen::Reference;
                } else if self.session.goal.required() {
                    self.message = format!("{}\nF7 again: reference", self.session.goal.lesson());
                } else {
                    self.message = format!(
                        "Hint: {} (F7 again for the cheat sheet)",
                        self.current().drill.hint
                    );
                }
            }
            F(8) if self.session.solved => self.screen = Screen::Solution,
            F(8) => self.screen = Screen::ConfirmReveal,
            _ => {}
        }
        Ok(())
    }
}
