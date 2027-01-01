#![forbid(unsafe_code)]
#![deny(clippy::all)]
//! dialog/whiptail — console dialog CLI.
//!
//! Usage (dialog style): dialog --title T --msgbox "text" H W
//! Usage (whiptail style): whiptail --msgbox "text" H W --title T
//! argv[0] selects the flavor; both grammars accepted.

use sigmaos_dialog::{checklist, inputbox, menu, msgbox, textbox, yesno, DialogError};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

struct Opts {
    title: String,
    separate: bool,
    infobox: bool,
    tailbox: bool,
    args: Vec<String>,
}

fn parse_args() -> Opts {
    let argv0 = env::args().next().unwrap_or_default();
    let whiptail = PathBuf::from(&argv0)
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.contains("whiptail"))
        .unwrap_or(false);
    let mut o = Opts {
        title: if whiptail { "".into() } else { "Dialog".into() },
        separate: false,
        infobox: false,
        tailbox: false,
        args: Vec::new(),
    };
    let mut it = env::args().skip(1).peekable();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--title" | "-t" => o.title = it.next().unwrap_or_default(),
            "--separate-output" => o.separate = true,
            "--infobox" => o.infobox = true,
            "--tailbox" => o.tailbox = true,
            "--ascii" | "--no-lines" | "--no_shadow" | "--shadow" | "--nocancel" => {}
            "-V" | "--version" => {
                println!("dialog {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "-h" | "--help" => {
                println!("usage: dialog --title T --<widget> ARGS...\n       whiptail --<widget> ARGS... --title T");
                std::process::exit(0);
            }
            _ => o.args.push(a),
        }
    }
    o
}

fn num(s: Option<&String>, default: u16) -> u16 {
    s.and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn main() -> ExitCode {
    let o = parse_args();
    if o.args.is_empty() {
        eprintln!("dialog: no widget specified");
        return ExitCode::from(2);
    }
    let widget = o.args[0].clone();
    let rest = &o.args[1..];
    let r: Result<String, DialogError> = (|| {
        match widget.as_str() {
            "--msgbox" | "--infobox" => {
                let text = rest.first().cloned().unwrap_or_default();
                let h = num(rest.get(1), 10);
                let w = num(rest.get(2), 40);
                msgbox(&o.title, &text, h, w)?;
                Ok(String::new())
            }
            "--yesno" => {
                let text = rest.first().cloned().unwrap_or_default();
                let h = num(rest.get(1), 7);
                let w = num(rest.get(2), 40);
                Ok(if yesno(&o.title, &text, h, w)? {
                    "0".into()
                } else {
                    "1".into()
                })
            }
            "--inputbox" => {
                let text = rest.first().cloned().unwrap_or_default();
                let init = rest.get(1).cloned().unwrap_or_default();
                let h = num(rest.get(2), 10);
                let w = num(rest.get(3), 40);
                inputbox(&o.title, &text, &init, h, w)
            }
            "--menu" | "--radiolist" => {
                let text = rest.first().cloned().unwrap_or_default();
                let h = num(rest.get(1), 15);
                let w = num(rest.get(2), 60);
                // remaining args: height width menu-height menu-width tag item ...
                // simplified: items are tag" "item pairs after the 4 dims
                let items: Vec<String> = rest[3.min(rest.len())..]
                    .chunks(2)
                    .filter_map(|c| c.get(1).cloned())
                    .collect();
                let idx = menu(&o.title, &text, &items, h, w)?;
                Ok(idx.to_string())
            }
            "--checklist" => {
                let text = rest.first().cloned().unwrap_or_default();
                let h = num(rest.get(1), 15);
                let w = num(rest.get(2), 60);
                let items: Vec<String> = rest[3.min(rest.len())..]
                    .chunks(2)
                    .filter_map(|c| c.get(1).cloned())
                    .collect();
                let sel = checklist(&o.title, &text, &items, h, w)?;
                Ok(sel
                    .iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(" "))
            }
            "--textbox" | "--tailbox" => {
                let file = rest.first().cloned().unwrap_or_default();
                let h = num(rest.get(1), 20);
                let w = num(rest.get(2), 70);
                textbox(&o.title, &file, h, w)?;
                Ok(String::new())
            }
            "--passwordbox" => {
                let text = rest.first().cloned().unwrap_or_default();
                let init = rest.get(1).cloned().unwrap_or_default();
                let h = num(rest.get(2), 10);
                let w = num(rest.get(3), 40);
                inputbox(&o.title, &text, &init, h, w)
            }
            other => {
                eprintln!("dialog: unknown widget '{other}'");
                std::process::exit(2);
            }
        }
    })();
    match r {
        Ok(s) => {
            if o.separate && !s.is_empty() {
                println!("{s}");
            } else if !s.is_empty() {
                eprint!("{s}");
            }
            ExitCode::SUCCESS
        }
        Err(DialogError::Cancelled) | Err(DialogError::NotTerminal) => ExitCode::from(1),
        Err(DialogError::Io(e)) => {
            eprintln!("dialog: {e}");
            ExitCode::FAILURE
        }
    }
}
