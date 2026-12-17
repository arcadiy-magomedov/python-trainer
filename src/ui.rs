use crate::{
    app::{App, Screen},
    store::{Stats, Thread},
};
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
};

fn panel(title: impl Into<Line<'static>>) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Color::DarkGray)
        .title(title.into().cyan().bold())
}

fn text<'a>(title: &'static str, body: impl Into<Text<'a>>) -> Paragraph<'a> {
    Paragraph::new(body)
        .block(panel(title))
        .wrap(Wrap { trim: false })
}

fn prompt(app: &App) -> String {
    let d = &app.current().drill;
    let (arg, expected) = &d.cases[0];
    format!("{}\nExample: {} -> {}", d.prompt, arg, expected)
}

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    if area.width < 36 || area.height < 12 {
        f.render_widget(
            Paragraph::new("Resize to 36 x 12 or larger.\nCtrl+Q saves and quits."),
            area,
        );
        return;
    }
    let [top, body, bottom] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let s = &app.session;
    let secs = if app.interview {
        app.remaining()
    } else {
        s.elapsed_ms / 1000
    };
    let state = if app.interview {
        "Interview"
    } else if s.solved {
        "Solved"
    } else if s.assisted() {
        "Assisted"
    } else if app.stats[s.index].shown > 1 {
        "Review"
    } else {
        "Practice"
    };
    let header = Line::from(vec![
        " PYTRAIN ".black().on_cyan().bold(),
        format!(
            "  {state}  {:02}:{:02}  Attempts {}  ",
            secs / 60,
            secs % 60,
            s.attempts
        )
        .bold(),
        (if app.interview {
            ""
        } else {
            app.current().skill.name.as_str()
        })
        .cyan(),
    ]);
    f.render_widget(header, top);
    let footer = match app.screen {
        Screen::Practice => {
            practice(f, body, app);
            if app.run.is_some() {
                " Esc Cancel checks"
            } else if app.interview {
                " Esc Menu   F4 Task   F5 Run   F6 Submit and end"
            } else if s.solved {
                " Enter Next   F12 Chat   F1 Cheat sheet   F8 Compare   F2 Browse   F4 Details   Esc Menu"
            } else if s.attempts > 0 {
                " F10 Explain failure  F12 Chat  F1 Cheat sheet  F6 Submit  F5 Run  F4 Details  Esc Menu"
            } else if area.width < 74 {
                " F1 Cheat sheet  F12 Chat  Esc Menu  F5 Run  F6 Submit  F4 Info  F7 Hint  F8 Reveal"
            } else {
                " F1 Cheat sheet  F12 Chat  Esc Menu  F2 Browse  F3 Skip  F4 Info  F5 Run  F6 Submit  F7 Hint  F8 Reveal"
            }
        }
        Screen::Browse => {
            browse(f, body, app);
            " Enter Open   Left/Right Skill   S Focus skill   A Focus area   X All   Esc Back"
        }
        Screen::Dashboard => {
            let mut seen = std::collections::HashSet::new();
            let mut rows = vec![format!(
                "Focus: {} | {}",
                app.focus.as_deref().unwrap_or("All skills"),
                app.coach.label()
            )];
            let now = crate::learning::now();
            for (i, item) in app.items.iter().enumerate() {
                let skill = &item.skill;
                if !seen.insert(&skill.name) {
                    continue;
                }
                rows.push(format!(
                    "\n{} > {} > {}",
                    skill.area, skill.topic, skill.name
                ));
                let stats = app.skill_stats(i);
                rows.push(stats.summary());
                rows.push(format!(
                    "Skipped {}  Hints {}  Reveals {}",
                    stats.skipped, stats.hints, stats.reveals
                ));
                let progress = app.learning.skills.get(&skill.name);
                rows.push(
                    progress
                        .map(|p| p.summary(now))
                        .unwrap_or_else(|| "Not started".to_owned()),
                );
                if !app.learning.unlocked(item) {
                    rows.push(format!(
                        "Requires two independent passes each: {}",
                        item.drill.prerequisites.join(", ")
                    ));
                }
            }
            f.render_widget(
                text(" Learning dashboard ", rows.join("\n")).scroll((app.scroll, 0)),
                body,
            );
            " Up/Down or PgUp/PgDn Scroll   Esc Back"
        }
        Screen::History => {
            f.render_widget(
                text(" Submission history ", app.history.as_str()).scroll((app.scroll, 0)),
                body,
            );
            " Left Newer   Right Older   Up/Down Scroll   Esc Back"
        }
        Screen::Coach => {
            let body_text = format!(
                "{}\n\nEnter  Open chat\nE  Explain why my solution failed\nR  Review last submission\nT  Toggle offline / cancel request\nB  Start new call budget\n\nExplain and Review send your submitted code immediately. Chat uses the current task and last submission, never unsent editor changes. Calls may use Copilot credits.",
                app.coach.label(),
            );
            f.render_widget(text(" Copilot ", body_text).scroll((app.scroll, 0)), body);
            " Up/Down Scroll   Esc Back"
        }
        Screen::Chat => {
            chat(f, body, app);
            " Enter Send   Esc Editor   PgUp/PgDn Scroll   Shift+Enter New line"
        }
        Screen::Settings => {
            f.render_widget(text(" Settings ",format!("{}\nInterview: {} minutes\nSeed: {}\nFocus: {}\nUnavailable adapters: {}\n\nSee README for optional packages and settings.toml. Changes apply on restart.",app.coach.label(),app.coach.config.interview_minutes,app.coach.config.seed,app.focus.as_deref().unwrap_or("All"),app.missing.join(", "))).scroll((app.scroll,0)),body);
            " Esc Back"
        }
        Screen::Recover => {
            f.render_widget(
                text(
                    " Interrupted submission ",
                    "R  Re-run the saved submission\nEsc  Cancel without grading",
                ),
                body,
            );
            " R Retry   Esc Cancel"
        }
        Screen::Export => {
            f.render_widget(text(" Export ", app.notice.as_str()), body);
            " Any key Back"
        }
        Screen::Discard => {
            f.render_widget(
                text(
                    " Quit without saving? ",
                    "Y  Discard unsaved changes and quit",
                ),
                body,
            );
            " Esc Cancel"
        }
        Screen::Menu => {
            let menu = [
                "Enter   Resume",
                "K   Technical cheat sheet (assisted before solving)",
                "A   Learning dashboard",
                "L   Submission history",
                "I   Start timed interview",
                "C   Copilot chat and review",
                "E   Explain failed submission",
                "G   Settings",
                "B   Browse drills and progress",
                "N   Next / skip current drill",
                "D   Details and results",
                "R   Run example",
                "S   Submit",
                "H   Hint",
                "V   Reveal or compare",
                "X   Export draft",
                "Z   Quit without saving",
                "Q   Save and quit",
            ];
            let actions = if app.interview {
                "Enter Resume\nD Task\nR Run example\nS Submit\nI End interview\nQ Save and quit"
                    .to_owned()
            } else {
                let warning = if app.notice.is_empty() {
                    String::new()
                } else {
                    format!("{}\n", app.notice)
                };
                format!("{warning}{}\n\n{}", menu.join("\n"), app.coach.label())
            };
            f.render_widget(text(" Paused ", actions).scroll((app.scroll, 0)), body);
            " Esc Resume   Up/Down Scroll   Ctrl+Q Quit"
        }
        Screen::Reference => {
            let d = &app.current().drill;
            let sheet = d.reference();
            let mut heading = true;
            let lines = sheet
                .lines()
                .map(|line| {
                    let styled = if heading {
                        Line::from(line).cyan().bold()
                    } else if line.starts_with("    ") {
                        Line::from(line).green()
                    } else {
                        Line::from(line)
                    };
                    heading = line.is_empty();
                    styled
                })
                .collect::<Vec<_>>();
            f.render_widget(
                Paragraph::new(lines)
                    .block(panel(format!(
                        " Cheat sheet / Reference card: {} ",
                        d.title
                    )))
                    .wrap(Wrap { trim: false })
                    .scroll((app.scroll, 0)),
                body,
            );
            " Esc Back   Up/Down or PgUp/PgDn Scroll   Home Top   F1 Close"
        }
        Screen::ConfirmReveal => {
            f.render_widget(text(" Reveal solution? ", "This marks the drill as assisted. Closing the solution resets your editor to the starter so you can rewrite it from memory.\n\nY  Reveal and rewrite\nN  Keep working"),body);
            " Y Reveal   Esc Back"
        }
        Screen::Solution => {
            let d = &app.current().drill;
            let [left, right] = if body.width >= 100 {
                Layout::horizontal([Constraint::Percentage(50); 2]).areas(body)
            } else {
                Layout::vertical([Constraint::Percentage(40), Constraint::Percentage(60)])
                    .areas(body)
            };
            f.render_widget(
                text(
                    " Your code ",
                    if s.solved {
                        app.submitted.as_deref().unwrap_or(&s.draft)
                    } else {
                        &s.draft
                    },
                )
                .scroll((app.scroll, 0)),
                left,
            );
            f.render_widget(
                text(" Idiomatic Python ", format!("{}\n\n{}", d.solution, d.why))
                    .scroll((app.scroll, 0)),
                right,
            );
            if s.solved {
                " Up/Down Scroll   Esc Back to result"
            } else {
                " Up/Down Scroll   Esc Rewrite from memory"
            }
        }
        Screen::Details => {
            let e = app.current();
            let details = if app.interview {
                format!("{}\n\n{}", prompt(app), app.message)
            } else {
                format!(
                    "{} > {} > {}\n{}\n\n{}\n\n{}\n\n{}\n\nTab: indent   Ctrl+Z / Ctrl+Y: undo / redo\nCtrl+Q: save and quit",
                    e.skill.area,
                    e.skill.topic,
                    e.skill.name,
                    e.drill.title,
                    prompt(app),
                    app.message,
                    app.stats[s.index].summary()
                )
            };
            f.render_widget(
                text(" Drill details ", details).scroll((app.scroll, 0)),
                body,
            );
            " Up/Down Scroll   Esc Back"
        }
    };
    f.render_widget(footer.black().on_cyan(), bottom);
}

fn chat(f: &mut Frame, body: Rect, app: &App) {
    let Some(chat) = &app.chat else { return };
    let [messages, composer] = Layout::vertical([
        Constraint::Min(5),
        Constraint::Length((chat.input.lines().len() as u16 + 2).min(5)),
    ])
    .areas(body);
    let thread = match chat.thread {
        Thread::Practice(_) => "Task only / draft not shared".to_owned(),
        Thread::Submission(id) => format!("Submission {id}"),
    };
    let mut transcript = chat.transcript.clone();
    if let Some(question) = app.coach.pending(chat.thread) {
        transcript.push_str(&format!("\n\nYou: {question}\n\nCopilot is thinking..."));
    } else if transcript.is_empty() {
        transcript=match chat.thread {
            Thread::Practice(_)=>"Ask about this exercise. Getting help before submission counts as assisted practice.",
            Thread::Submission(_)=>"Ask about your submitted code. Edits made after submission are not shared.",
        }.into();
    }
    if !chat.error.is_empty() {
        transcript.push_str(&format!("\n\n{}", chat.error));
    }
    let panel = panel(format!(
        " Copilot chat | {thread} | {} ",
        app.current().drill.title
    ));
    let inner = panel.inner(messages);
    f.render_widget(panel, messages);
    let content = Paragraph::new(transcript.trim()).wrap(Wrap { trim: false });
    let end = content
        .line_count(inner.width)
        .saturating_sub(inner.height as usize);
    let offset = end
        .saturating_sub(app.scroll as usize)
        .min(u16::MAX as usize);
    f.render_widget(content.scroll((offset as u16, 0)), inner);
    let border = Block::bordered()
        .border_style(Color::Cyan)
        .title(format!(" Message | {} ", app.coach.label()));
    let inner = border.inner(composer);
    f.render_widget(border, composer);
    f.render_widget(&chat.input, inner);
}

fn practice(f: &mut Frame, body: Rect, app: &App) {
    let s = &app.session;
    let msg = if app.run.is_some() {
        "Running Python..."
    } else {
        &app.message
    };
    let min_height = if body.height >= 16 { 5 } else { 3 };
    let feedback_height =
        (msg.lines().count() as u16 + 2).clamp(min_height, (body.height / 3).max(min_height));
    let [task, code, results] = Layout::vertical([
        Constraint::Length(if body.height >= 19 { 6 } else { 4 }),
        Constraint::Min(3),
        Constraint::Length(feedback_height),
    ])
    .areas(body);
    let title = if app.interview {
        " Interview task ".into()
    } else {
        format!(
            " {} / {}  {} ",
            s.index + 1,
            app.items.len(),
            app.current().drill.title
        )
    };
    f.render_widget(
        Paragraph::new(prompt(app))
            .wrap(Wrap { trim: false })
            .block(panel(title)),
        task,
    );
    let frame = panel(if app.in_helpers {
        " helpers.py  /  F9 exercise.py "
    } else {
        " Python: exercise.py  /  F9 helpers.py "
    })
    .border_style(Color::Cyan);
    let inner = frame.inner(code);
    f.render_widget(frame, code);
    f.render_widget(&app.editor, inner);
    let color = if s.solved {
        Color::Green
    } else {
        Color::Yellow
    };
    f.render_widget(
        text(" Feedback  /  F4 for full details ", msg).fg(color),
        results,
    );
}

fn browse(f: &mut Frame, body: Rect, app: &App) {
    let [list, info] = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(if body.height >= 16 { 10 } else { 7 }),
    ])
    .areas(body);
    let selected = &app.items[app.selected];
    let skill = app.skill_stats(app.selected);
    let mut family = Stats::default();
    let rows = app
        .items
        .iter()
        .zip(&app.stats)
        .map(|(e, s)| {
            if e.drill.family == selected.drill.family {
                family.add(s);
            }
            let marker = if s.solved > 0 {
                "[+]"
            } else if s.shown > 0 {
                "[.]"
            } else {
                "[ ]"
            };
            let source = if e.drill.origin.is_some() { " +AI" } else { "" };
            ListItem::new(format!(
                "{marker} {:<28} {} / {}{source}",
                e.drill.title,
                e.skill.name,
                crate::learning::LEVELS[e.drill.level]
            ))
        })
        .collect::<Vec<_>>();
    let list_widget = List::new(rows)
        .block(panel(" Drill library  /  [+] solved "))
        .highlight_style(Style::new().black().on_cyan().bold())
        .highlight_symbol("> ");
    f.render_stateful_widget(
        list_widget,
        list,
        &mut ListState::default().with_selected(Some(app.selected)),
    );
    let details = format!(
        "{} > {} > {}\nDrill: {}\n{}\nFamily: {}\n{}\nSkill: {}\n{}",
        selected.skill.area,
        selected.skill.topic,
        selected.skill.name,
        selected.drill.title,
        app.stats[app.selected].summary(),
        selected.drill.family,
        family.summary(),
        selected.skill.name,
        skill.summary()
    );
    f.render_widget(text(" Progress ", details), info);
}
