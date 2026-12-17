mod app;
mod catalog;
mod chat;
mod coach;
mod learning;
mod recipes;
mod reference;
mod runner;
mod store;
#[cfg(test)]
mod tests;
mod ui;

use anyhow::Result;
use app::App;
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableFocusChange, EnableBracketedPaste, EnableFocusChange,
    },
    execute,
};
use std::{
    io::{ErrorKind, stdout},
    time::{Duration, Instant},
};

fn main() -> Result<()> {
    let mut app = App::new(store::Store::open()?)?;
    let mut terminal = ratatui::init();
    let mut paste = false;
    let result = (|| -> Result<()> {
        execute!(stdout(), EnableFocusChange)?;
        match execute!(stdout(), EnableBracketedPaste) {
            Ok(()) => paste = true,
            Err(err) if err.kind() == ErrorKind::Unsupported => {}
            Err(err) => return Err(err.into()),
        }
        let mut last = Instant::now();
        loop {
            app.tick(last.elapsed());
            last = Instant::now();
            terminal.draw(|f| ui::draw(f, &app))?;
            if event::poll(Duration::from_millis(100))? && app.event(event::read()?) {
                break;
            }
        }
        Ok(())
    })();
    let cleanup = if paste {
        execute!(stdout(), DisableBracketedPaste, DisableFocusChange)
    } else {
        execute!(stdout(), DisableFocusChange)
    };
    ratatui::restore();
    result?;
    Ok(cleanup?)
}
