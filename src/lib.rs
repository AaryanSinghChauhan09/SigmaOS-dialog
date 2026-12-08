//! sigmaos-dialog — console dialog TUI.
//!
//! Centered-box widgets over crossterm: msgbox, yesno, inputbox, menu,
//! checklist, textbox. Each returns the user's result; callers decide
//! stdout/stderr/exit-code policy (dialog/whiptail semantics).

#![forbid(unsafe_code)]

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use crossterm::terminal::{self, ClearType};
use crossterm::{cursor, execute, queue, style};
use std::io::{self, Write};

#[derive(Debug)]
pub enum DialogError {
    Io(io::Error),
    NotTerminal,
    Cancelled,
}
impl std::fmt::Display for DialogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DialogError::Io(e) => write!(f, "{e}"),
            DialogError::NotTerminal => write!(f, "output is not a terminal"),
            DialogError::Cancelled => write!(f, "dialog cancelled"),
        }
    }
}
impl std::error::Error for DialogError {}
impl From<io::Error> for DialogError {
    fn from(e: io::Error) -> Self {
        DialogError::Io(e)
    }
}

/// Terminal guard: raw mode + cursor hide, restored on drop.
pub struct Term {
    size: (u16, u16),
}
impl Term {
    pub fn enter() -> Result<Self, DialogError> {
        if !io::stdout().is_terminal() {
            return Err(DialogError::NotTerminal);
        }
        terminal::enable_raw_mode()?;
        let mut out = io::stdout();
        execute!(out, cursor::Hide)?;
        let size = terminal::size()?;
        Ok(Term { size })
    }
    pub fn size(&self) -> (u16, u16) {
        self.size
    }
}
impl Drop for Term {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let _ = execute!(io::stdout(), cursor::Show);
    }
}

use std::io::IsTerminal;

fn center(size: (u16, u16), w: u16, h: u16) -> (u16, u16) {
    (size.0.saturating_sub(w) / 2, size.1.saturating_sub(h) / 2)
}

/// Word-wrap text into lines of at most `width` columns.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            if cur.is_empty() {
                cur.push_str(word);
            } else if cur.len() + 1 + word.len() <= width {
                cur.push(' ');
                cur.push_str(word);
            } else {
                lines.push(std::mem::take(&mut cur));
                cur.push_str(word);
            }
        }
        lines.push(cur);
    }
    lines
}

struct Frame {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
}

impl Frame {
    fn draw(&self, title: &str, body: &[String], footer: &str) -> io::Result<()> {
        let mut out = io::stdout();
        let (x, y, w, h) = (self.x, self.y, self.w, self.h);
        queue!(
            out,
            cursor::MoveTo(x, y),
            style::SetAttribute(style::Attribute::Reverse)
        )?;
        // top border with title
        write!(out, " {} ", title)?;
        for _ in 0..w.saturating_sub(title.len() as u16 + 2) {
            write!(out, " ")?;
        }
        // body lines
        for i in 0..h.saturating_sub(2) {
            queue!(
                out,
                cursor::MoveToNextLine(1),
                style::SetAttribute(style::Attribute::Reset)
            )?;
            write!(out, " ")?;
            if let Some(line) = body.get(i as usize) {
                write!(out, "{:<width$}", line, width = (w - 2) as usize)?;
            } else {
                write!(out, "{:width$}", "", width = (w - 2) as usize)?;
            }
        }
        // footer bar
        queue!(
            out,
            cursor::MoveToNextLine(1),
            style::SetAttribute(style::Attribute::Reverse)
        )?;
        write!(out, " {footer:<width$} ", width = (w - 2) as usize)?;
        queue!(
            out,
            style::SetAttribute(style::Attribute::Reset),
            cursor::MoveTo(x.saturating_add(w / 2), y)
        )?;
        out.flush()
    }
}

fn read_key() -> io::Result<KeyEvent> {
    loop {
        if let Event::Key(k) = event::read()? {
            if k.kind == event::KeyEventKind::Press || k.kind == event::KeyEventKind::Repeat {
                return Ok(k);
            }
        }
    }
}

/// Draw a framed box and run `on_key` until it returns Some(result).
fn box_loop<T, F>(
    term: &Term,
    title: &str,
    body: &[String],
    footer: &str,
    mut on_key: F,
) -> Result<T, DialogError>
where
    T: Default,
    F: FnMut(KeyEvent, &mut T) -> bool,
{
    let (tw, th) = term.size();
    let w = (tw.saturating_sub(4)).clamp(20, 70);
    let h = (body.len() as u16 + 4).min(th.saturating_sub(2)).max(5);
    let (x, y) = center(term.size(), w, h);
    let frame = Frame { x, y, w, h };
    let mut state = T::default();
    loop {
        frame.draw(title, body, footer)?;
        let k = read_key()?;
        if on_key(k, &mut state) {
            // clear the box area
            let mut out = io::stdout();
            queue!(
                out,
                cursor::MoveTo(x, y),
                terminal::Clear(ClearType::UntilNewLine)
            )?;
            for _ in 0..h {
                queue!(
                    out,
                    cursor::MoveToNextLine(1),
                    terminal::Clear(ClearType::UntilNewLine)
                )?;
            }
            out.flush()?;
            return Ok(state);
        }
    }
}

// ---------------- widgets ----------------

/// msgbox: display text, wait for any key. Returns ().
pub fn msgbox(title: &str, text: &str, _height: u16, _width: u16) -> Result<(), DialogError> {
    let term = Term::enter()?;
    let lines = wrap(text, 66);
    box_loop(&term, title, &lines, "<OK>", |k, _done: &mut bool| {
        matches!(
            k.code,
            KeyCode::Enter
                | KeyCode::Esc
                | KeyCode::Char(' ')
                | KeyCode::Char('o')
                | KeyCode::Char('O')
        )
    })
    .map(|_: bool| ())
}

/// yesno: returns true for Yes/Enter-on-Yes, false for No/Esc.
pub fn yesno(title: &str, text: &str, _height: u16, _width: u16) -> Result<bool, DialogError> {
    let term = Term::enter()?;
    let lines = wrap(text, 66);
    let mut chosen = false;
    box_loop(&term, title, &lines, "<No> <Yes>", |k, s: &mut usize| {
        match k.code {
            KeyCode::Left | KeyCode::Up => *s = (*s + 1) % 2,
            KeyCode::Right | KeyCode::Down | KeyCode::Tab => *s = (*s + 1) % 2,
            KeyCode::Enter => {
                chosen = *s == 0;
                return true;
            }
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                chosen = true;
                return true;
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                chosen = false;
                return true;
            }
            _ => {}
        }
        false
    })?;
    Ok(chosen)
}

/// inputbox: returns the entered string (empty on cancel -> Err).
pub fn inputbox(
    title: &str,
    text: &str,
    init: &str,
    _height: u16,
    _width: u16,
) -> Result<String, DialogError> {
    let term = Term::enter()?;
    let mut lines = wrap(text, 66);
    lines.push(String::new());
    lines.push(format!("> {init}"));
    let mut buf = init.to_string();
    let mut cancelled = false;
    box_loop(
        &term,
        title,
        &lines,
        "<OK> <Cancel>",
        |k, _s: &mut String| {
            match k.code {
                KeyCode::Enter => return true,
                KeyCode::Esc => {
                    cancelled = true;
                    return true;
                }
                KeyCode::Backspace => {
                    buf.pop();
                }
                KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                    buf.push(c);
                }
                KeyCode::Left => {
                    // no cursor movement model — buffer edits only
                }
                _ => {}
            }
            false
        },
    )?;
    if cancelled {
        return Err(DialogError::Cancelled);
    }
    Ok(buf)
}

/// menu: returns index of chosen item.
pub fn menu(
    title: &str,
    text: &str,
    items: &[String],
    _height: u16,
    _width: u16,
) -> Result<usize, DialogError> {
    let term = Term::enter()?;
    let mut lines = wrap(text, 60);
    lines.push(String::new());
    for it in items {
        lines.push(format!("  {it}"));
    }
    let mut chosen = 0usize;
    box_loop(&term, title, &lines, "<OK> <Cancel>", |k, s: &mut usize| {
        match k.code {
            KeyCode::Up => *s = (*s + items.len() - 1) % items.len().max(1),
            KeyCode::Down => *s = (*s + 1) % items.len().max(1),
            KeyCode::Enter => {
                chosen = *s;
                return true;
            }
            KeyCode::Esc => {
                chosen = usize::MAX;
                return true;
            }
            _ => {}
        }
        false
    })?;
    if chosen == usize::MAX {
        return Err(DialogError::Cancelled);
    }
    Ok(chosen)
}

/// checklist: returns indices of toggled items.
pub fn checklist(
    title: &str,
    text: &str,
    items: &[String],
    _height: u16,
    _width: u16,
) -> Result<Vec<usize>, DialogError> {
    let term = Term::enter()?;
    let mut lines = wrap(text, 60);
    lines.push(String::new());
    for it in items {
        lines.push(format!("  [ ] {it}"));
    }
    let mut sel = 0usize;
    let mut checked = vec![false; items.len()];
    let mut cancelled = false;
    let (tw, th) = term.size();
    let w = (tw.saturating_sub(4)).clamp(20, 70);
    let h = (lines.len() as u16 + 4).min(th.saturating_sub(2)).max(5);
    let (x, y) = center(term.size(), w, h);
    let frame = Frame { x, y, w, h };
    loop {
        // rebuild body with checkmarks
        let mut body = wrap(text, 60);
        body.push(String::new());
        for (i, it) in items.iter().enumerate() {
            let mark = if checked[i] { "[x]" } else { "[ ]" };
            let prefix = if i == sel { "> " } else { "  " };
            body.push(format!("{prefix}{mark} {it}"));
        }
        frame.draw(title, &body, "<Space> toggle  <OK> <Cancel>")?;
        match read_key()?.code {
            KeyCode::Up => sel = (sel + items.len() - 1) % items.len().max(1),
            KeyCode::Down => sel = (sel + 1) % items.len().max(1),
            KeyCode::Char(' ') => {
                if sel < checked.len() {
                    checked[sel] = !checked[sel];
                }
            }
            KeyCode::Enter => break,
            KeyCode::Esc => {
                cancelled = true;
                break;
            }
            _ => {}
        }
    }
    // clear
    let mut out = io::stdout();
    queue!(
        out,
        cursor::MoveTo(x, y),
        terminal::Clear(ClearType::UntilNewLine)
    )?;
    for _ in 0..h {
        queue!(
            out,
            cursor::MoveToNextLine(1),
            terminal::Clear(ClearType::UntilNewLine)
        )?;
    }
    out.flush()?;
    if cancelled {
        return Err(DialogError::Cancelled);
    }
    Ok(checked
        .iter()
        .enumerate()
        .filter(|(_, c)| **c)
        .map(|(i, _)| i)
        .collect())
}

/// textbox: scrollable text viewer; any key exits.
pub fn textbox(title: &str, file: &str, _height: u16, _width: u16) -> Result<(), DialogError> {
    let term = Term::enter()?;
    let content = match std::fs::read_to_string(file) {
        Ok(c) => c,
        Err(e) => return Err(DialogError::Io(e)),
    };
    let all: Vec<String> = content.lines().map(|l| l.to_string()).collect();
    let mut offset = 0usize;
    let (tw, th) = term.size();
    let w = (tw.saturating_sub(4)).clamp(20, 78);
    let h = (th.saturating_sub(2)).clamp(5, 30);
    let (x, y) = center(term.size(), w, h);
    let frame = Frame { x, y, w, h };
    loop {
        let visible = h.saturating_sub(3) as usize;
        let slice: Vec<String> = all.iter().skip(offset).take(visible).cloned().collect();
        frame.draw(title, &slice, "<Space> next page  <Esc> quit")?;
        match read_key()?.code {
            KeyCode::Esc | KeyCode::Char('q') => break,
            KeyCode::PageDown | KeyCode::Char(' ') | KeyCode::Down => {
                offset = (offset + visible).min(all.len().saturating_sub(1));
            }
            KeyCode::PageUp | KeyCode::Up => {
                offset = offset.saturating_sub(visible);
            }
            _ => {}
        }
    }
    let mut out = io::stdout();
    queue!(
        out,
        cursor::MoveTo(x, y),
        terminal::Clear(ClearType::UntilNewLine)
    )?;
    for _ in 0..h {
        queue!(
            out,
            cursor::MoveToNextLine(1),
            terminal::Clear(ClearType::UntilNewLine)
        )?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_short_text_single_line() {
        // Arrange
        let text = "hello world";
        // Act
        let lines = wrap(text, 80);
        // Assert
        assert_eq!(lines, vec!["hello world"]);
    }

    #[test]
    fn wrap_breaks_at_word_boundaries() {
        // Arrange
        let text = "the quick brown fox";
        // Act
        let lines = wrap(text, 10);
        // Assert
        assert_eq!(lines, vec!["the quick", "brown fox"]);
    }

    #[test]
    fn wrap_preserves_paragraphs() {
        // Arrange
        let text = "one\ntwo three";
        // Act
        let lines = wrap(text, 80);
        // Assert
        assert_eq!(lines, vec!["one", "two three"]);
    }

    #[test]
    fn wrap_empty_paragraph_yields_empty_line() {
        // Arrange
        let text = "a\n\nb";
        // Act
        let lines = wrap(text, 80);
        // Assert
        assert_eq!(lines, vec!["a", "", "b"]);
    }

    #[test]
    fn wrap_word_longer_than_width_gets_own_line() {
        // Arrange
        let text = "supercalifragilistic ok";
        // Act
        let lines = wrap(text, 5);
        // Assert — long word is not split; it occupies its own line
        assert_eq!(lines, vec!["supercalifragilistic", "ok"]);
    }

    #[test]
    fn center_clamps_when_box_exceeds_terminal() {
        // Arrange — box wider than screen
        // Act
        let (x, y) = center((10, 5), 70, 20);
        // Assert — saturating_sub yields 0, no panic
        assert_eq!((x, y), (0, 0));
    }

    #[test]
    fn dialog_error_display_is_informative() {
        // Arrange
        let err = DialogError::NotTerminal;
        // Act
        let msg = err.to_string();
        // Assert
        assert!(msg.contains("terminal"));
    }
}
