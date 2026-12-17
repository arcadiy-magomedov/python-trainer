use super::*;
use crossterm::event::{
    Event,
    KeyCode::{self, *},
    KeyEvent, KeyModifiers,
};
use ratatui::{Terminal, backend::TestBackend};
use rusqlite::Connection;

fn press(app: &mut App, code: KeyCode) {
    assert!(!app.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE))));
}

fn type_code(app: &mut App, source: &str) {
    for c in source.chars() {
        press(app, Char(c));
    }
}

fn check(app: &mut App, key: KeyCode) {
    press(app, key);
    assert!(app.run.is_some(), "{}", app.message);
    while app.run.is_some() {
        std::thread::sleep(Duration::from_millis(10));
        app.tick(Duration::ZERO);
    }
}

fn render(app: &App, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| ui::draw(f, app)).unwrap();
    term.backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

#[test]
fn explain_uses_first_failure_from_submission_and_ignores_newer_edits() -> Result<()> {
    let mut app = App::new(store::Store::init(Connection::open_in_memory()?)?)?;
    type_code(&mut app, "return [4, 16]");
    check(&mut app, F(5));
    press(&mut app, F(10));
    assert!(app.screen == app::Screen::Practice);
    check(&mut app, F(6));
    assert!(render(&app, 90, 24).contains("F10 Explain"));
    type_code(&mut app, "  # not submitted");
    press(&mut app, F(10));
    assert!(app.screen == app::Screen::Chat);
    let prompt = app.chat.as_ref().unwrap().prompt("Why?")?;
    for part in [
        "Failing case 2",
        "Input: []",
        "Expected: []",
        "got [4, 16]",
        "return [4, 16]",
    ] {
        assert!(prompt.contains(part), "{prompt}");
    }
    assert!(!prompt.contains("not submitted"));
    assert!(!prompt.contains("Failing case 3"));
    assert!(!prompt.contains(&app.current().drill.solution));
    press(&mut app, Esc);
    assert_eq!(app.session.attempts, 1);
    assert_eq!(app.stats[0].failures, 1);
    Ok(())
}

#[test]
fn explanation_includes_exception_after_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = || {
        App::new(store::Store::init(Connection::open(
            dir.path().join("progress.db"),
        )?)?)
    };
    let mut app = open()?;
    type_code(&mut app, "return missing");
    check(&mut app, F(6));
    drop(app);
    let mut app = open()?;
    press(&mut app, Esc);
    press(&mut app, Char('e'));
    let prompt = app.chat.as_ref().unwrap().prompt("Why?")?;
    assert!(prompt.contains("Line 2: NameError"));
    assert!(prompt.contains("Expected: [4,16]"));
    Ok(())
}

#[test]
fn review_opens_chat_directly_and_typing_does_not_edit_code() -> Result<()> {
    let mut app = App::new(store::Store::init(Connection::open_in_memory()?)?)?;
    type_code(&mut app, "return []");
    check(&mut app, F(6));
    type_code(&mut app, " # private edit");
    press(&mut app, Esc);
    press(&mut app, Char('c'));
    press(&mut app, Char('r'));
    let prompt = app.chat.as_ref().unwrap().prompt("Explain that.")?;
    assert!(prompt.contains("return []"));
    assert!(!prompt.contains("private edit"));
    type_code(&mut app, "try another example");
    let chat = render(&app, 100, 25);
    assert!(chat.contains("try another example") && chat.contains("Enter Send"));
    press(&mut app, Enter);
    assert!(render(&app, 100, 25).contains("try another example"));
    press(&mut app, Esc);
    assert!(app.editor.lines().join("\n").ends_with("# private edit"));
    assert!(app.coach.label().contains("0/0 calls"));
    Ok(())
}

#[test]
fn task_chat_keeps_unsent_code_local_and_restores_its_own_history() -> Result<()> {
    let mut db = store::Store::init(Connection::open_in_memory()?)?;
    let mut items = catalog::load()?;
    let mut session = db.resume(&mut items)?;
    session.draft = "private editor buffer".into();
    db.save(&session)?;
    db.append_turn(
        store::Thread::Practice(session.id),
        "You: Show an example\n\nCopilot: Use a list.",
    )?;
    let mut app = App::new(db)?;
    press(&mut app, F(12));
    let prompt = app.chat.as_ref().unwrap().prompt("Which one?")?;
    assert!(prompt.contains("Use a list.") && prompt.contains("Which one?"));
    assert!(!prompt.contains("private editor buffer"));
    assert!(render(&app, 60, 16).contains("Use a list."));
    press(&mut app, Esc);
    check(&mut app, F(6));
    press(&mut app, F(12));
    let new_prompt = app.chat.as_ref().unwrap().prompt("What happened?")?;
    assert!(new_prompt.contains("private editor buffer"));
    assert!(!new_prompt.contains("Use a list."));
    Ok(())
}

#[test]
#[ignore = "uses two signed-in Copilot calls for a synthetic submission"]
fn live_explanation_and_follow_up() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = || {
        App::new(store::Store::init(Connection::open(
            dir.path().join("test.db"),
        )?)?)
    };
    let mut app = open()?;
    type_code(&mut app, "return [n*n for n in nums]");
    check(&mut app, F(6));
    app.coach.config = coach::Config {
        budget: 2,
        ..coach::Config::read()?
    };
    press(&mut app, Esc);
    press(&mut app, Char('c'));
    press(&mut app, Char('t'));
    press(&mut app, Esc);
    press(&mut app, Esc);
    press(&mut app, F(10));
    let thread = app.chat.as_ref().unwrap().thread;
    for n in 1..=2 {
        if n == 2 {
            type_code(&mut app, "How would your explanation apply to [-1, 0, 2]?");
            press(&mut app, Enter);
        }
        assert!(
            app.coach.pending(thread).is_some(),
            "{}",
            app.chat.as_ref().unwrap().error
        );
        while app.coach.pending(thread).is_some() {
            std::thread::sleep(Duration::from_millis(100));
            app.tick(Duration::ZERO);
        }
        let chat = app.chat.as_ref().unwrap();
        assert_eq!(
            chat.transcript.matches("Copilot:").count(),
            n,
            "{}",
            chat.error
        );
        assert!(chat.prompt("Continue")?.contains(&chat.transcript));
    }
    let transcript = app.chat.as_ref().unwrap().transcript.clone();
    println!("{transcript}");
    drop(app);
    let mut restored = open()?;
    press(&mut restored, F(12));
    assert_eq!(restored.chat.as_ref().unwrap().transcript, transcript);
    press(&mut restored, Esc);
    press(&mut restored, Esc);
    press(&mut restored, Char('l'));
    assert!(restored.history.contains(&transcript));
    Ok(())
}

#[test]
fn log_cheat_sheet_is_direct_scrollable_and_keeps_the_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = || {
        App::new(store::Store::init(Connection::open(
            dir.path().join("progress.db"),
        )?)?)
    };
    let mut app = open()?;
    press(&mut app, F(2));
    app.selected = app
        .items
        .iter()
        .position(|e| e.drill.id == "log-errors")
        .unwrap();
    press(&mut app, Enter);
    type_code(&mut app, "print(root)");
    let draft = app.editor.lines().to_vec();
    let cursor = app.editor.cursor();
    assert!(render(&app, 48, 14).contains("F1 Cheat sheet"));
    press(&mut app, F(1));
    let top = render(&app, 90, 24);
    assert!(top.contains("from pathlib import Path") && top.contains("base.rglob"));
    assert!(top.contains("is_file()") && top.contains("p.suffix"));
    press(&mut app, PageDown);
    press(&mut app, PageDown);
    let lower = render(&app, 90, 24);
    assert!(lower.contains("encoding=\"utf-8\"") && lower.contains("startswith"));
    press(&mut app, Esc);
    assert_eq!(app.editor.lines(), draft);
    assert_eq!(app.editor.cursor(), cursor);
    drop(app);
    let mut app = open()?;
    assert!(app.session.assisted() && !app.session.revealed);
    assert_eq!(app.session.hints, 0);
    assert_eq!(app.editor.lines(), draft);
    press(&mut app, Esc);
    press(&mut app, Char('k'));
    assert!(render(&app, 90, 24).contains("from pathlib import Path"));
    press(&mut app, F(1));
    assert!(app.screen == app::Screen::Practice);
    Ok(())
}

#[test]
fn offline_variants_have_api_notes_separate_from_hints_and_solutions() -> Result<()> {
    for item in catalog::load()? {
        let d = item.drill;
        let sheet = d.reference();
        assert!(
            !sheet.starts_with(&d.hint) && !sheet.contains("def solve("),
            "{}",
            d.id
        );
        if d.id.contains(':') {
            assert!(sheet.contains("Working with sequences"), "{}", d.id);
        }
    }
    Ok(())
}

#[test]
fn focused_practice_navigates_by_skill_and_tracks_reference_use() -> Result<()> {
    let mut app = App::new(store::Store::init(Connection::open_in_memory()?)?)?;
    press(&mut app, F(2));
    press(&mut app, Right);
    let name = app.items[app.selected].skill.name.clone();
    assert_ne!(name, app.current().skill.name);
    press(&mut app, Char('s'));
    press(&mut app, F(3));
    assert_eq!(name, app.current().skill.name);
    press(&mut app, F(7));
    press(&mut app, F(7));
    assert!(render(&app, 80, 24).contains("Reference card"));
    assert!(app.session.assisted());
    Ok(())
}

#[test]
fn helper_draft_and_earlier_submission_are_isolated() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = || {
        App::new(store::Store::init(Connection::open(
            dir.path().join("progress.db"),
        )?)?)
    };
    let mut app = open()?;
    type_code(&mut app, "from helpers import evens");
    press(&mut app, Enter);
    type_code(&mut app, "return evens(nums)");
    press(&mut app, F(9));
    type_code(
        &mut app,
        "def evens(nums): return [n*n for n in nums if n%2==0]",
    );
    press(&mut app, Esc);
    drop(app);
    let mut app = open()?;
    press(&mut app, F(6));
    assert!(app.run.is_some());
    type_code(&mut app, "  # later change");
    while app.run.is_some() {
        app.tick(Duration::ZERO);
    }
    assert!(app.session.solved, "{}", app.message);
    assert!(app.session.draft.contains("later change"));
    assert!(!app.submitted.as_deref().unwrap().contains("later change"));
    Ok(())
}

#[test]
fn interview_hides_help_and_ends_on_submit() -> Result<()> {
    let mut app = App::new(store::Store::init(Connection::open_in_memory()?)?)?;
    press(&mut app, Esc);
    press(&mut app, Char('i'));
    assert!(app.interview);
    let code = app.current().drill.solution.clone();
    for key in [F(1), F(2), F(7), F(8), F(10), F(12), F(4)] {
        press(&mut app, key);
    }
    let view = render(&app, 100, 28);
    assert!(!view.contains(&app.current().skill.name));
    assert!(!view.contains(&app.current().drill.hint));
    assert!(!app.session.assisted());
    press(&mut app, Esc);
    app.editor = tui_textarea::TextArea::new(code.lines().map(String::from).collect());
    check(&mut app, F(6));
    assert!(!app.interview && app.session.solved);
    press(&mut app, Esc);
    press(&mut app, Char('l'));
    assert!(render(&app, 100, 28).contains("Passed"));
    Ok(())
}

#[test]
fn interrupted_submission_replays_only_once() -> Result<()> {
    let mut db = store::Store::init(Connection::open_in_memory()?)?;
    let mut items = catalog::load()?;
    let mut session = db.resume(&mut items)?;
    session.draft = items[0].drill.solution.clone();
    db.save(&session)?;
    db.submit(&session)?;
    let mut app = App::new(db)?;
    assert!(render(&app, 80, 20).contains("Interrupted submission"));
    check(&mut app, Char('r'));
    assert!(app.session.solved);
    assert_eq!(app.stats[0].graded, 1);
    Ok(())
}

#[test]
fn cancelling_a_run_keeps_the_next_submission_unassisted() -> Result<()> {
    let mut app = App::new(store::Store::init(Connection::open_in_memory()?)?)?;
    type_code(&mut app, "while True: pass");
    press(&mut app, F(6));
    press(&mut app, Esc);
    assert!(app.run.is_none());
    app.editor = tui_textarea::TextArea::new(
        app.current()
            .drill
            .solution
            .lines()
            .map(String::from)
            .collect(),
    );
    check(&mut app, F(6));
    assert_eq!(app.stats[0].unaided, 1);
    Ok(())
}

#[test]
fn sample_shows_debug_output_before_assertion_without_grading() -> Result<()> {
    let mut app = App::new(store::Store::init(Connection::open_in_memory()?)?)?;
    type_code(&mut app, "print('nums:', nums)");
    press(&mut app, Enter);
    type_code(&mut app, "print('checking', file=__import__('sys').stderr)");
    press(&mut app, Enter);
    type_code(&mut app, "assert len(nums) == 2");
    check(&mut app, F(5));
    let screen = render(&app, 90, 24);
    assert!(
        screen.contains("Line 4: AssertionError: assert len(nums) == 2"),
        "{}",
        app.message
    );
    assert!(screen.contains("nums: [1, 2, 3, 4]"));
    assert!(screen.contains("checking"));
    assert_eq!(app.session.attempts, 0);
    check(&mut app, F(6));
    assert!(!app.message.contains("nums:"));
    assert_eq!(app.session.attempts, 1);
    Ok(())
}

#[test]
fn verbose_sample_output_is_bounded_and_does_not_affect_results() -> Result<()> {
    let mut app = App::new(store::Store::init(Connection::open_in_memory()?)?)?;
    type_code(&mut app, "print('debug' * 100000); return [4, 16]");
    check(&mut app, F(5));
    assert!(app.message.contains("1/1 passed"));
    assert!(app.message.contains("[output truncated]"));
    assert!(app.message.len() < 9000);
    press(&mut app, F(4));
    let details = render(&app, 80, 24);
    assert!(
        details.contains("Output:") && details.contains("debugdebug"),
        "{details}"
    );
    Ok(())
}

#[test]
fn keyboard_practice_and_post_pass_comparison() -> Result<()> {
    let mut app = App::new(store::Store::init(Connection::open_in_memory()?)?)?;
    assert!(render(&app, 48, 14).contains("Even squares"));
    type_code(&mut app, "result = []");
    press(&mut app, Enter);
    type_code(&mut app, "for n in nums:");
    press(&mut app, Enter);
    type_code(&mut app, "if not n % 2: result.append(n ** 2)");
    press(&mut app, Enter);
    for _ in 0..4 {
        press(&mut app, Backspace);
    }
    type_code(&mut app, "return result");
    check(&mut app, F(5));
    assert_eq!(app.session.attempts, 0);
    check(&mut app, F(6));
    assert!(app.session.solved, "{}: {}", app.session.draft, app.message);
    press(&mut app, F(1));
    assert!(render(&app, 80, 24).contains("Filtering and transforming"));
    press(&mut app, Esc);
    press(&mut app, F(10));
    assert!(app.screen == app::Screen::Practice);
    assert!(app.message.contains("passed"));
    press(&mut app, F(8));
    let screen = render(&app, 120, 30);
    assert!(screen.contains("Idiomatic Python") && screen.contains("result.append"));
    press(&mut app, Esc);
    assert!(!app.session.assisted());
    assert_eq!(app.stats[0].unaided, 1);
    press(&mut app, Enter);
    press(&mut app, F(2));
    press(&mut app, Home);
    assert!(render(&app, 90, 24).contains("[+] Even squares"));
    Ok(())
}

#[test]
fn reveal_restart_and_targeted_follow_up() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = || {
        App::new(store::Store::init(Connection::open(
            dir.path().join("progress.db"),
        )?)?)
    };
    let mut app = open()?;
    type_code(&mut app, "return []");
    check(&mut app, F(6));
    press(&mut app, F(8));
    press(&mut app, Char('y'));
    assert!(render(&app, 48, 14).contains("Idiomatic Python"));
    press(&mut app, Esc);
    assert_eq!(app.session.draft, app.current().starter());
    drop(app);
    let mut app = open()?;
    assert!(app.session.revealed);
    assert_eq!((app.stats[0].shown, app.stats[0].failures), (1, 1));
    for _ in 0..2 {
        press(&mut app, F(3));
        assert_ne!(app.current().skill.name, app.items[0].skill.name);
    }
    press(&mut app, F(3));
    assert_eq!(app.current().drill.id, "clean-labels");
    Ok(())
}
