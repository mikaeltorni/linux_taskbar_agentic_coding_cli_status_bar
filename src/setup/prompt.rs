//! Questions asked on the controlling terminal.

use std::io::{BufRead, BufReader, IsTerminal, Write};

use rustyline::error::ReadlineError;
use rustyline::{Behavior, Config, DefaultEditor};

use super::report::complain;
use super::Failed;

/// Tell whether the installer was started from a terminal.
/// Parameters: none.
/// Returns: true when stdin is a terminal.
pub fn interactive() -> bool {
    eprintln!("parameters=none");
    let result = std::io::stdin().is_terminal();
    eprintln!("{result}");
    result
}

/// Ask for one line with an editable starting value.
/// Parameters: question - prompt text; initial - prefilled answer.
/// Returns: the answer, or a failure when the terminal is closed.
pub fn edit(question: &str, initial: &str) -> Result<String, Failed> {
    eprintln!("initial={initial}");
    let config = Config::builder().behavior(Behavior::PreferTerm).build();
    let mut editor = DefaultEditor::with_config(config).map_err(|_| Failed)?;
    let answer = match editor.readline_with_initial(question, (initial, "")) {
        Ok(answer) => answer.trim().to_string(),
        Err(ReadlineError::Interrupted) => {
            // The editor reads Ctrl+C as a key; pass it on so the installer stops too.
            unsafe { libc::kill(0, libc::SIGINT) };
            return Err(Failed);
        }
        Err(_) => return Err(Failed),
    };
    eprintln!("answer={answer}");
    Ok(answer)
}

/// Repeat an editable question until the answer is accepted.
/// Parameters: question - prompt text; initial - prefilled answer; hint - shown
/// after a rejected answer; accept - answer check.
/// Returns: the accepted answer, or a failure when the terminal is closed.
pub fn edit_until(
    question: &str,
    initial: &str,
    hint: &str,
    accept: impl Fn(&str) -> bool,
) -> Result<String, Failed> {
    eprintln!("initial={initial}");
    loop {
        let answer = edit(question, initial)?;
        if accept(&answer) {
            eprintln!("{answer}");
            return Ok(answer);
        }
        complain(hint);
    }
}

/// Ask for one plain line, which may be a secret.
/// Parameters: question - prompt text.
/// Returns: the trimmed answer, or a failure when the terminal is closed. The
/// answer is not printed.
pub fn ask(question: &str) -> Result<String, Failed> {
    eprintln!("question={question}");
    let mut terminal = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .map_err(|_| Failed)?;
    let _ = terminal.write_all(question.as_bytes());
    let mut answer = String::new();
    let count = BufReader::new(terminal)
        .read_line(&mut answer)
        .map_err(|_| Failed)?;
    eprintln!("read={}", count > 0);
    if count == 0 {
        return Err(Failed);
    }
    Ok(answer.trim().to_string())
}

/// Ask for a numbered choice until a listed one is given.
/// Parameters: question - prompt text; default - used for an empty answer;
/// allowed - accepted answers; hint - shown after a rejected answer.
/// Returns: the choice, or a failure when the terminal is closed.
pub fn choose(
    question: &str,
    default: &str,
    allowed: &[&str],
    hint: &str,
) -> Result<String, Failed> {
    eprintln!("default={default}");
    loop {
        let mut answer = ask(question)?;
        if answer.is_empty() {
            answer = default.to_string();
        }
        if allowed.contains(&answer.as_str()) {
            eprintln!("{answer}");
            return Ok(answer);
        }
        complain(hint);
    }
}
