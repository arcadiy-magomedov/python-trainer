use crate::{
    catalog::{self, Exercise},
    runner::{Checks, Run},
    store::{Session, Stats, Store},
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
    Solution,
    Details,
}

pub struct App {
    db: Store,
    pub items: Vec<Exercise>,
    pub stats: Vec<Stats>,
    pub session: Session,
    pub editor: TextArea<'static>,
    pub screen: Screen,
    pub selected: usize,
    pub message: String,
    pub run: Option<Run>,
    pub scroll: u16,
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
        let mut items = catalog::load()?;
        let session = db.resume(&mut items)?;
        let stats = db.stats(&items)?;
        let message = session
            .last_result
            .as_ref()
            .map(feedback)
            .unwrap_or_else(|| "Write solve, then F5 to check the example.".into());
        Ok(Self {
            db,
            items,
            stats,
            editor: editor(&session.draft),
            selected: session.index,
            session,
            screen: Screen::Practice,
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

    fn save(&mut self) -> Result<()> {
        self.session.draft = self.editor.lines().join("\n");
        self.db.save(&self.session)?;
        self.dirty = false;
        self.last_saved = Instant::now();
        Ok(())
    }

    fn begin(&mut self, index: usize) -> Result<()> {
        self.save()?;
        self.session = self.db.begin(&self.items[index], index)?;
        self.editor = editor(&self.session.draft);
        self.screen = Screen::Practice;
        self.message = if self.stats[index].shown > 0 {
            "Review: practice from memory. Repeats are not new skill evidence.".into()
        } else {
            "New drill. F5 runs the example; F6 submits all cases.".into()
        };
        self.stats = self.db.stats(&self.items)?;
        Ok(())
    }

    fn next(&self) -> usize {
        // Return to a struggling skill after two intervening drills, preferring a new variant.
        self.stats
            .iter()
            .enumerate()
            .min_by_key(|(i, s)| {
                let skill = self.skill_stats(*i);
                let due = s.shown == 0
                    && skill.graded > skill.unaided
                    && self.session.id - skill.last_id >= 2;
                (s.shown > 0, !due, skill.last_id, s.last_id)
            })
            .unwrap()
            .0
    }

    pub fn tick(&mut self, elapsed: Duration) {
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
                        if let Err(err) = self.db.finish(&mut self.session, id, result.checks) {
                            self.message = format!("Result not saved: {err}. Submit again.");
                        } else {
                            match self.db.stats(&self.items) {
                                Ok(stats) => self.stats = stats,
                                Err(err) => self.message = format!("Stats unavailable: {err}"),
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
                Err(err) => self.message = format!("Not graded: {err:#}"),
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

    pub fn event(&mut self, event: Event) -> bool {
        match event {
            Event::FocusLost => self.focused = false,
            Event::FocusGained => self.focused = true,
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
        self.screen == Screen::Practice && self.run.is_none() && !self.session.solved
    }

    fn key(&mut self, key: KeyEvent) -> Result<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == Char('q') {
            self.save()?;
            return Ok(true);
        }
        if self.run.is_some() {
            if key.code == Esc {
                self.run = None;
                self.message = "Cancelled. No grade recorded.".into();
            }
            return Ok(false);
        }
        match self.screen {
            Screen::Menu => {
                let action = match key.code {
                    Char('q') => {
                        self.save()?;
                        return Ok(true);
                    }
                    Char('b') => F(2),
                    Char('n') => F(3),
                    Char('r') => F(5),
                    Char('s') => F(6),
                    Char('h') => F(7),
                    Char('i') => F(8),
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
                    self.screen = Screen::Solution;
                }
                Esc | Char('n') => self.screen = Screen::Practice,
                _ => {}
            },
            Screen::Solution | Screen::Details => match key.code {
                Esc | Enter => {
                    if self.screen == Screen::Solution && !self.session.solved {
                        self.editor = editor(&self.current().starter());
                        self.message = "Rewrite from memory. This round is assisted.".into();
                        self.save()?;
                    }
                    self.screen = Screen::Practice;
                }
                Down => self.scroll = self.scroll.saturating_add(1),
                Up => self.scroll = self.scroll.saturating_sub(1),
                Home => self.scroll = 0,
                _ => {}
            },
            Screen::Practice => match key.code {
                Esc => {
                    self.save()?;
                    self.screen = Screen::Menu;
                }
                F(_) => self.action(key.code)?,
                Enter if self.session.solved => self.begin(self.next())?,
                Char('n') if ctrl => self.action(F(4))?,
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

    fn action(&mut self, code: crossterm::event::KeyCode) -> Result<()> {
        self.save()?;
        self.scroll = 0;
        match code {
            F(2) => {
                self.selected = self.session.index;
                self.screen = Screen::Browse;
            }
            F(3) => self.begin(self.next())?,
            F(4) => self.screen = Screen::Details,
            F(5) | F(6) if !self.session.solved => {
                let id = if code == F(6) {
                    Some(self.db.submit(&self.session)?)
                } else {
                    None
                };
                self.run = Some(Run::start(&self.current().drill, &self.session.draft, id)?);
            }
            F(7) if !self.session.solved => {
                self.session.hints += 1;
                self.save()?;
                self.message = format!("Hint: {}", self.current().drill.hint);
            }
            F(8) if self.session.solved => self.screen = Screen::Solution,
            F(8) => self.screen = Screen::ConfirmReveal,
            _ => {}
        }
        Ok(())
    }
}
