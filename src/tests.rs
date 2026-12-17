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
    press(&mut app, F(8));
    let screen = render(&app, 120, 30);
    assert!(screen.contains("Idiomatic Python") && screen.contains("result.append"));
    press(&mut app, Esc);
    assert!(!app.session.assisted());
    assert_eq!(app.stats[0].unaided, 1);
    press(&mut app, Enter);
    press(&mut app, F(2));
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
