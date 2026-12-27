//! Mixtape, written in Rust: a window over the music folder and a player.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod album;
mod app;
mod art;
mod care;
mod change;
mod clipboard;
mod copy;
mod cover;
mod days;
mod discord;
mod doctor;
mod draw;
mod drawn;
mod fetch;
mod films;
mod ipod;
mod left;
mod letters;
mod library;
mod lists;
mod look;
mod lyrics;
mod media;
mod notes;
mod once;
mod outside;
mod phone;
mod photo;
mod pixels;
mod plays;
mod queue;
mod reel;
mod remote;
mod renew;
mod settings;
mod smart;
mod system;
mod text;
mod tidy;
mod ui;
mod web;
mod wma;
mod words;

use settings::Settings;
use std::path::PathBuf;

/// These are for tests; with any of them but `--folder`, a real iPod is neither looked for nor written to.
///
/// `--data-dir <folder>`  settings and library somewhere else, and nothing taken from the other Mixtape
/// `--folder <folder>`    the music folder, for this time
/// `--ipod <folder>`      a folder that is taken for an iPod, as if it were a drive
/// `--away`               the window far from all screens and without the keyboard, for tests
/// `--media`              with `--away`: Windows' media buttons all the same
/// `--lang <hu|en>`       in this language, for this time
/// `--render <file.png> <width> <height> <scale> <page>`  a picture of the window instead of the window
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Rather nothing than a window that isn't wanted.
    if args.iter().any(|a| a.starts_with("--") && !["--data-dir", "--folder", "--ipod", "--away", "--media", "--render", "--lang"].contains(&a.as_str())) {
        return;
    }
    #[cfg(not(windows))]
    ipod::hold_endings();
    wma::begin();
    let after = |name: &str, n: usize| args.iter().position(|a| a == name).and_then(|i| args.get(i + n));
    let (data, other) = match after("--data-dir", 1) {
        Some(folder) => (PathBuf::from(folder), PathBuf::new()),
        None => (settings::base().join("Mixtape-rust"), settings::base().join("Mixtape").join("settings.json")),
    };
    // Without a console nobody would see why it stopped.
    let log = data.join("crash.txt");
    std::panic::set_hook(Box::new(move |why| {
        if mixtape_player::guard::is_guarded() {
            return;
        }
        let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let from = std::backtrace::Backtrace::force_capture();
        settings::write(&log, format!("{when} {}\n{why}\n{from}\n", env!("CARGO_PKG_VERSION")).as_bytes());
        #[cfg(not(windows))]
        eprintln!("Mixtape has to stop: {why}\nMore is in {}", log.display());
        // Whatever it was in the middle of: a half of a program does more harm than none.
        std::process::abort();
    }));
    if args.iter().any(|a| ["--data-dir", "--ipod", "--away", "--media", "--render"].contains(&a.as_str())) {
        ipod::only_pretend();
    }
    let ipods: Vec<PathBuf> = after("--ipod", 1).into_iter().map(PathBuf::from).collect();
    let mut settings = Settings::load(&data, &other);
    #[cfg(not(windows))]
    let _ = settings.ffmpeg.clone().map(|f| copy::CHOSEN.set(f));
    if let Some(folder) = after("--folder", 1) {
        settings.folders = vec![folder.into()];
    }
    // Tests are in English, whatever computer they are on.
    let is_test = after("--render", 1).or(after("--data-dir", 1)).is_some();
    let chosen = after("--lang", 1).or(settings.language.as_ref()).map(String::as_str);
    words::speak(if is_test { chosen.unwrap_or("en") } else { words::language(chosen) });
    if let Some(file) = after("--render", 1) {
        let number = |n: usize, or: f32| after("--render", n).and_then(|v| v.parse().ok()).unwrap_or(or);
        app::render(&settings, &data, &ipods, file.as_ref(), (number(2, 1180.0), number(3, 720.0)), number(4, 1.0), after("--render", 5).map_or("songs", |p| p));
        return;
    }
    // Two of them would play over each other.
    let away = args.iter().any(|a| a == "--away");
    let Some(_only) = once::Only::new(&data, !away) else { return };
    let lists = lists::Lists::load(&data, &other);
    let smarts = smart::Smarts::load(&data, &other);
    let plays = plays::Plays::load(&data, &other);
    let kept = lyrics::Kept { here: data.join("lyrics"), other: other.parent().filter(|_| !other.as_os_str().is_empty()).map(|f| f.join("lyrics")) };
    app::run(settings, lists, smarts, plays, data, kept, ipods, away, !away || args.iter().any(|a| a == "--media"));
}
