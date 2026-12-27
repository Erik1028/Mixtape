//! For trying the player on real things.
//!
//!     try files <the same sound as .wav> <files...>   decodes them and compares: length, place, place after a jump
//!     try output <file> <seconds>                      plays it, muted, on the real sound output
//!     try ends <files...>                              jumps near the end of each: what is left there
//!     try levels <files...>                            how loud they are; compare with ffmpeg -af ebur128

use mixtape_player::decode::Source;
use mixtape_player::output::Speakers;
use mixtape_player::{Player, Song};
use std::path::Path;
use std::time::{Duration, Instant};

type Sound = (Vec<[f32; 2]>, u32, Option<f64>);

fn all(path: &str, at: f64) -> Result<Sound, String> {
    let mut source = Source::open(Path::new(path), at)?;
    let mut out = vec![];
    while source.read(&mut out)? {}
    Ok((out, source.rate, source.seconds))
}

/// Where in `whole` the beginning of `part` is, near `about`: how far off in samples, and how different in dB.
fn place(whole: &[[f32; 2]], part: &[[f32; 2]], about: usize) -> (i64, f64) {
    let n = 6000.min(part.len());
    let skip = 2500.min(part.len() - n);
    let part = &part[skip..skip + n];
    let mut best = (0, f64::MAX);
    for off in -2400i64..=2400 {
        let from = about as i64 + skip as i64 + off;
        if from < 0 || from as usize + n > whole.len() {
            continue;
        }
        let whole = &whole[from as usize..][..n];
        let wrong: f64 = whole.iter().zip(part).map(|(a, b)| ((a[0] - b[0]) as f64).powi(2)).sum();
        let right: f64 = whole.iter().map(|a| (a[0] as f64).powi(2)).sum();
        if wrong / right < best.1 {
            best = (off, wrong / right);
        }
    }
    (best.0, 10.0 * best.1.max(1e-12).log10())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["files", reference, files @ ..] => {
            let (whole, rate, _) = all(reference, 0.0)?;
            println!("{:<12} {:>9} {:>9} {:>14} {:>14} {:>14} {:>7}", "", "frames", "said (s)", "start", "jump to 7.3", "jump to 19.9", "ms");
            for file in files {
                let name = Path::new(file).file_name().unwrap().to_string_lossy().to_string();
                let start = Instant::now();
                let (sound, its_rate, seconds) = match all(file, 0.0) {
                    Ok(all) => all,
                    Err(why) => {
                        println!("{name:<12} {why}");
                        continue;
                    }
                };
                let took = start.elapsed().as_millis();
                let mut line = format!("{name:<12} {:>+9} {:>9.3}", sound.len() as i64 - whole.len() as i64, seconds.unwrap_or(-1.0));
                if its_rate != rate {
                    println!("{line}  another rate: {its_rate}");
                    continue;
                }
                for at in [0.0, 7.3, 19.9] {
                    let part = if at == 0.0 { sound.clone() } else { all(file, at)?.0 };
                    let (off, db) = place(&whole, &part, (at * rate as f64).round() as usize);
                    line += &format!(" {off:>+6} {db:>4.0} dB");
                }
                println!("{line} {took:>7}");
            }
        }
        ["output", file, seconds] => {
            let start = Instant::now();
            let player = Player::new(Speakers::default(), None, move |e| println!("{:7.3} {e:?}", start.elapsed().as_secs_f64()));
            player.set_volume(0.0);
            player.start(Song { id: 1, path: file.into() }, 0.0, true);
            let seconds: f64 = seconds.parse().map_err(|_| "seconds?")?;
            while start.elapsed().as_secs_f64() < seconds {
                std::thread::sleep(Duration::from_millis(500));
                let p = player.position();
                println!("{:7.3} at {:7.3} playing {}", start.elapsed().as_secs_f64(), p.at, p.playing);
            }
        }
        ["ends", files @ ..] => {
            let mut bad = 0;
            for file in files {
                let (whole, rate, _) = all(file, 0.0)?;
                let seconds = Source::open(Path::new(file), 0.0)?.seconds.unwrap_or(whole.len() as f64 / rate as f64);
                let mut wrong = String::new();
                for before in [-1.0, 0.0, 0.0005, 0.002, 0.01, 0.03, 0.06, 0.1, 0.2, 0.4, 0.6, 1.0, 3.0].into_iter().filter(|b| *b < seconds) {
                    match all(file, seconds - before) {
                        // Up to a tenth of a second more or less: lossy files are cut at their packets.
                        Ok((left, ..)) if (left.len() as f64 / rate as f64 - before.max(0.0)).abs() < 0.1 => {}
                        Ok((left, ..)) => wrong += &format!("  -{before}: {:.3} s left", left.len() as f64 / rate as f64),
                        Err(why) => wrong += &format!("  -{before}: {why}"),
                    }
                }
                bad += !wrong.is_empty() as usize;
                println!("{} {seconds:8.3} s  {file}{wrong}", if wrong.is_empty() { "ok " } else { "BAD" });
            }
            println!("{} files, {bad} bad", files.len());
        }
        ["levels", files @ ..] => {
            let levels = mixtape_player::level::Levels::new(None);
            for file in files {
                let start = Instant::now();
                let gain = levels.gain(Path::new(file));
                println!("  at a glance: gain {gain:.2}, {:?}", start.elapsed());
                let start = Instant::now();
                let level = mixtape_player::level::measure(Path::new(file));
                println!("{:<14} {level:?} gain {:.2}, {:?}", Path::new(file).file_name().unwrap().to_string_lossy(), level.map_or(1.0, |l| l.gain()), start.elapsed());
            }
        }
        _ => return Err("files <wav> <files...> | output <file> <seconds> | ends <files...> | levels <files...>".into()),
    }
    Ok(())
}
