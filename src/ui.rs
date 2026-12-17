use crate::{
    app::{App, Screen},
    store::Stats,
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
    let secs = s.elapsed_ms / 1000;
    let state = if s.solved {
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
        app.current().skill.name.as_str().cyan(),
    ]);
    f.render_widget(header, top);
    let footer = match app.screen {
        Screen::Practice => {
            practice(f, body, app);
            if app.run.is_some() {
                " Esc Cancel checks"
            } else if s.solved {
                " Enter Next   F8 Compare   F2 Browse   F4 Details   Esc Menu"
            } else if area.width < 74 {
                " Esc Menu  F5 Run  F6 Submit  F4 Info  F7 Hint  F8 Reveal"
            } else {
                " Esc Menu   F2 Browse   F3 Skip   F4 Details   F5 Run   F6 Submit   F7 Hint   F8 Reveal"
            }
        }
        Screen::Browse => {
            browse(f, body, app);
            " Up/Down Select   Enter Open (leaves current drill)   Esc Back"
        }
        Screen::Menu => {
            let menu = [
                "Enter   Resume",
                "B   Browse drills and progress",
                "N   Next / skip current drill",
                "D   Details and results",
                "R   Run example",
                "S   Submit",
                "H   Hint",
                "I   Reveal or compare",
                "Q   Save and quit",
            ];
            f.render_widget(text(" Paused ", menu.join("\n")), body);
            " Esc Resume   Ctrl+Q Save and quit"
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
                text(" Your code ", s.draft.as_str()).scroll((app.scroll, 0)),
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
            let details = format!(
                "{} > {} > {}\n{}\n\n{}\n\n{}\n\n{}\n\nTab: indent   Ctrl+Z / Ctrl+Y: undo / redo\nCtrl+Q: save and quit",
                e.skill.area,
                e.skill.topic,
                e.skill.name,
                e.drill.title,
                prompt(app),
                app.message,
                app.stats[s.index].summary()
            );
            f.render_widget(
                text(" Drill details ", details).scroll((app.scroll, 0)),
                body,
            );
            " Up/Down Scroll   Esc Back"
        }
    };
    f.render_widget(footer.black().on_cyan(), bottom);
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
    let title = format!(
        " {} / {}  {} ",
        s.index + 1,
        app.items.len(),
        app.current().drill.title
    );
    f.render_widget(
        Paragraph::new(prompt(app))
            .wrap(Wrap { trim: false })
            .block(panel(title)),
        task,
    );
    let frame = panel(if s.solved {
        " Accepted solution "
    } else {
        " Python "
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
            ListItem::new(format!("{marker} {:<24} {}", e.drill.title, e.skill.name))
        })
        .collect::<Vec<_>>();
    let list_widget = List::new(rows)
        .block(panel(" Offline drills  /  [+] solved "))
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
