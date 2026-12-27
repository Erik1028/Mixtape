//! Small databases to try things on.

use crate::chunk::{header, put_u32, text_mhod};
use crate::edit::{Database, NewTrack};

/// Without songs: a master playlist and these others, by name and identity, in both copies.
pub fn empty(header_len: usize, others: &[(&str, u8)]) -> Database {
    let mut b = header(b"mhbd", header_len);
    b[0x10] = 0x13;
    b[0x14] = 3;
    for kind in 1..=3u8 {
        let mut set = header(b"mhsd", 0x60);
        set[0x0C] = kind;
        set.extend(header(if kind == 1 { b"mhlt" } else { b"mhlp" }, 0x5C));
        if kind > 1 {
            for (i, (name, pid)) in [("iPod", 0x90)].iter().chain(others).enumerate() {
                let mut list = header(b"mhyp", 0x6C);
                (list[0x0C], list[0x14], list[0x1C], list[0x2C]) = (1, (i == 0) as u8, *pid, 1);
                list.extend(text_mhod(1, name));
                let len = list.len() as u32;
                put_u32(&mut list, 8, len).unwrap();
                set.extend(list);
                set[0x68] += 1;
            }
        }
        let len = set.len() as u32;
        put_u32(&mut set, 8, len).unwrap();
        b.extend(set);
    }
    Database::parse(&b).unwrap()
}

/// With so many songs, and no playlist.
pub fn database(songs: u32) -> Vec<u8> {
    let mut db = empty(0xBC, &[]);
    for i in 1..=songs {
        let (title, location) = (format!("Song {i}"), format!(":iPod_Control:Music:F00:{i}.mp3"));
        db.add_track(&NewTrack { id: 100 + i, dbid: 7000 + i as u64, title: &title, artist: "Valaki", album: "Valami", location: &location, length_ms: 60_000, media_type: 1, ..Default::default() }).unwrap();
    }
    db.to_bytes().unwrap()
}
