//! A small floating dictionary for Wayland.

mod app;
mod config;
mod field;
mod highlight;
mod print;
mod view;
mod wayland;

use fdict_core::Dict;
use rustix::fs::{FlockOperation, flock};
use std::{
    env,
    fs::File,
    io::{self, Write},
    os::unix::net::UnixDatagram,
    path::{Path, PathBuf},
    process::ExitCode,
    thread,
    time::{Duration, Instant},
};

const USAGE: &str = "\
Usage: fdict [OPTIONS] [WORD]

Opens a dictionary window. Run it again to close it, so one key can do both.
With WORD, opens there, or shows WORD in the open window.

  -s, --selection   look up what is highlighted in any window, now and while open
  -p, --print       print WORD's entry in the terminal
      --raw         print WORD's entry as stored
      --dict FILE   read FILE  [~/.local/share/fdict/en.fdict]
  -h, --help
  -V, --version";

const VERSION: &str = concat!("\
fdict ", env!("CARGO_PKG_VERSION"), "
Definitions, pronunciations and origins from Wiktionary (CC BY-SA 4.0),
extracted by wiktextract. Synonyms from Wiktionary and Open English WordNet
(CC BY 4.0), derived from Princeton WordNet. Word frequencies from
FrequencyWords (CC BY-SA 4.0).
Set in EB Garamond (SIL Open Font License 1.1).");

#[derive(PartialEq)]
enum Mode {
    Window,
    Print,
    Raw,
}

fn main() -> ExitCode {
    let start = Instant::now();
    let mut mode = Mode::Window;
    let mut selection = false;
    let mut path = fdict_core::default_dict_path();
    let mut words: Vec<String> = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-s" | "--selection" => selection = true,
            "-p" | "--print" => mode = Mode::Print,
            "--raw" => mode = Mode::Raw,
            "--dict" => match args.next() {
                Some(file) => path = file.into(),
                None => return usage_error("--dict needs a file"),
            },
            "-h" | "--help" => return say(USAGE),
            "-V" | "--version" => return say(VERSION),
            "--" => words.extend(args.by_ref()),
            flag if flag.starts_with('-') && flag.len() > 1 => return usage_error(&format!("unknown option {flag}")),
            word => words.push(word.to_owned()),
        }
    }
    let word = words.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");

    let dict = Dict::open(&path);
    if matches!(mode, Mode::Print | Mode::Raw) {
        return print_entry(dict, &path, &word, mode == Mode::Raw);
    }

    let socket = match single_instance(&word) {
        Some(socket) => socket,
        None => return ExitCode::SUCCESS,
    };
    let dict: Option<&'static Dict> = match dict {
        Ok(d) => Some(Box::leak(Box::new(d))),
        Err(e) => {
            eprintln!("fdict: {}: {e}", path.display());
            None
        }
    };
    let config = config::Config::load();
    let size = (config.width, config.height);
    let mut app = app::App::new(dict, config);
    if !word.is_empty() {
        app.visit(&word);
    }
    match wayland::run(app, size, selection, socket, start) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fdict: {e}");
            ExitCode::FAILURE
        }
    }
}

fn say(text: &str) -> ExitCode {
    println!("{text}");
    ExitCode::SUCCESS
}

fn usage_error(why: &str) -> ExitCode {
    eprintln!("fdict: {why}\n\n{USAGE}");
    ExitCode::from(2)
}

fn print_entry(dict: io::Result<Dict>, path: &Path, word: &str, raw: bool) -> ExitCode {
    let dict = match dict {
        Ok(d) => d,
        Err(e) => {
            eprintln!("fdict: {}: {e}\n{}", path.display(), app::NO_DICTIONARY);
            return ExitCode::FAILURE;
        }
    };
    let Some(i) = dict.find(word) else {
        let near: Vec<&str> = dict.search(word, 5).0.into_iter().map(|i| dict.head(i)).collect();
        eprintln!("fdict: no entry for “{word}”");
        if !near.is_empty() {
            eprintln!("Close to it: {}", near.join(", "));
        }
        return ExitCode::FAILURE;
    };
    let text = if raw { dict.entry(i).to_owned() } else { print::text(dict.head(i), &dict.lines(i)) };
    // Piping into `head` closes the pipe early; that is not an error.
    let _ = io::stdout().write_all(text.as_bytes());
    ExitCode::SUCCESS
}

/// Hands `word` to a running fdict and returns `None`, or returns the socket
/// on which this one should listen. An empty word tells the other to close.
///
/// A locked file decides who is first, so that two started at the same moment
/// cannot both open. The lock goes when the process does, even in a crash.
fn single_instance(word: &str) -> Option<Option<UnixDatagram>> {
    let Some(dir) = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else { return Some(None) };
    let display = env::var("WAYLAND_DISPLAY").unwrap_or_default().replace('/', "_");
    let path = dir.join(format!("fdict-{display}.sock"));
    let Ok(lock) = File::create(path.with_extension("lock")) else { return Some(None) };
    if flock(&lock, FlockOperation::NonBlockingLockExclusive).is_ok() {
        std::mem::forget(lock);
        // Any socket there is left over from a crash.
        let _ = std::fs::remove_file(&path);
        return Some(UnixDatagram::bind(&path).ok());
    }
    // The other may have started so recently that it is not listening yet.
    for _ in 0..20 {
        if UnixDatagram::unbound().is_ok_and(|s| s.send_to(word.as_bytes(), &path).is_ok()) {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    None
}
