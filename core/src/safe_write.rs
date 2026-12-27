//! Putting a database on the iPod: the one there is kept, the new one is written beside it, swapped in, read back and
//! checked. If anything is off, the old one goes back.

use crate::words;
use crate::edit::Database;
use crate::read::Library;
use crate::{Error, Result};
use std::fs::{self, File};
use std::io::{self, ErrorKind::StorageFull, Write};
use std::path::{Path, PathBuf};

/// What must be true of the database once it is on the iPod.
#[derive(Clone, Copy, Debug)]
pub struct Expected {
    pub tracks: usize,
    /// [`Database::master_count`] from before the write.
    pub masters: usize,
    /// Warnings the library had before the write; one more means that the write broke something.
    pub warnings: usize,
}

/// `kept`: what the copy of the present list is to say, if that is more than the list itself.
pub fn write(database: &Path, bytes: &[u8], kept: Option<&[u8]>, expected: Expected) -> Result<()> {
    write_by(database, bytes, kept, expected, &|to, bytes| {
        let mut file = File::create(to)?;
        file.write_all(bytes)?;
        file.sync_all()
    })
}

fn write_by(database: &Path, bytes: &[u8], kept: Option<&[u8]>, expected: Expected, put: &dyn Fn(&Path, &[u8]) -> io::Result<()>) -> Result<()> {
    let beside = |ending: &str| -> PathBuf {
        let mut name = database.as_os_str().to_owned();
        name.push(ending);
        name.into()
    };
    let (backup, new, original, begun) = (beside(".bak"), beside(".tmp"), beside(".original"), beside(".original.tmp"));
    if let Some(folder) = database.parent() {
        fs::create_dir_all(folder)?;
    }
    let had_one = database.exists();
    let was = if had_one { fs::read(database)? } else { vec![] };
    let is_first = had_one && !original.exists();
    // A copy is as old as what it was made of: that says which list it is.
    let age = fs::metadata(database).and_then(|m| m.modified());
    let aged = |copy: &Path| age.as_ref().is_ok_and(|age| File::options().write(true).open(copy).is_ok_and(|f| f.set_modified(*age).is_ok()));
    let all = |keep_original: bool| {
        // The first one ever written over is kept for good, and has its name only when it is whole; the backup is always
        // the last one.
        if keep_original {
            put(&begun, &was)?;
            fs::rename(&begun, &original)?;
            aged(&original);
        }
        if had_one {
            put(&backup, kept.unwrap_or(&was))?;
            aged(&backup);
        }
        put(&new, bytes)
    };
    let mut done = all(is_first);
    let is_full = |done: &io::Result<()>| done.as_ref().is_err_and(|e| e.kind() == StorageFull);
    // Songs are deleted when it is full, and this needs room first: then without the one that is kept for good.
    if is_full(&done) && is_first {
        let _ = (fs::remove_file(&begun), fs::remove_file(&original), fs::remove_file(&new));
        done = all(false);
    }
    if is_full(&done) {
        // The list is as it was, and these only take up room.
        let _ = (fs::remove_file(&new), fs::remove_file(&backup));
        let needed = (was.len() + bytes.len()) as f64 / 1e6;
        return Err(Error::Refused(crate::say!("The iPod is so full that its song list can't be written: that needs {} MB. Nothing was changed", crate::words::dec(needed, 1))));
    }
    done.inspect_err(|_| drop(fs::remove_file(&new)))?;

    let written = swap_in(&new, database).and_then(|()| check(database, bytes, expected));
    let Err(why) = written else { return Ok(()) };
    if !had_one {
        let _ = fs::remove_file(database);
    } else if let Err(e) = fs::write(database, &was) {
        return Err(Error::NotRestored(crate::say!(
            "The iTunesDB could not be written, and putting the earlier one back failed too. A good copy is at \"{}\": copy it over \"{}\". ({}; {})",
            backup.display(),
            database.display(),
            why,
            e
        )));
    }
    Err(why)
}

fn swap_in(new: &Path, database: &Path) -> Result<()> {
    // FAT32 may refuse to replace a file by renaming.
    if fs::rename(new, database).is_err() {
        fs::copy(new, database)?;
        File::options().write(true).open(database)?.sync_all()?;
        let _ = fs::remove_file(new);
    }
    Ok(())
}

fn check(database: &Path, bytes: &[u8], expected: Expected) -> Result<()> {
    let there = fs::read(database)?;
    let fail = |what: String| Err(Error::NotVerified(crate::say!("The written database is not right: {}. The earlier one is back in place.", what)));
    if there != bytes {
        return fail(words::t("it isn't what was written").into());
    }
    let library = Library::read(&there)?;
    if library.tracks.len() != expected.tracks {
        return fail(crate::say!("{} songs instead of {}", library.tracks.len(), expected.tracks));
    }
    let masters = Database::parse(&there)?.master_count();
    if masters != expected.masters {
        return fail(crate::say!("{} master playlists instead of {}", masters, expected.masters));
    }
    if library.warnings.len() > expected.warnings {
        return fail(library.warnings.join(" "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    #[test]
    fn a_list_is_written_to_a_full_ipod() {
        let folder = std::env::temp_dir().join(format!("mixtape-full-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let (list, old, new) = (folder.join("iTunesDB"), sample::database(6), sample::database(5));
        let expected = Expected { tracks: 5, masters: Database::parse(&new).unwrap().master_count(), warnings: 0 };
        // So many bytes fit in the folder.
        let write = |room: usize| {
            for f in fs::read_dir(&folder).unwrap().flatten() {
                fs::remove_file(f.path()).unwrap();
            }
            fs::write(&list, &old).unwrap();
            let done = write_by(&list, &new, None, expected, &|to, bytes| {
                let there: u64 = fs::read_dir(&folder).unwrap().flatten().filter(|f| f.path() != to).map(|f| f.metadata().unwrap().len()).sum();
                let fits = there as usize + bytes.len() <= room;
                fs::write(to, &bytes[..if fits { bytes.len() } else { 9 }]).unwrap();
                if fits { Ok(()) } else { Err(StorageFull.into()) }
            });
            let mut names: Vec<_> = fs::read_dir(&folder).unwrap().flatten().map(|f| f.file_name().to_string_lossy().replace("iTunesDB", "")).collect();
            names.sort();
            (done.map_err(|e| e.to_string()), names.join(" "), fs::read(&list).unwrap() == new)
        };
        let (one, two) = (old.len(), new.len());
        assert_eq!(write(3 * one + two), (Ok(()), " .bak .original".into(), true));
        assert_eq!(write(3 * one), (Ok(()), " .bak".into(), true));
        for room in [2 * one, one + 10] {
            let (done, names, is_new) = write(room);
            assert!(done.unwrap_err().contains("so full") && names.is_empty() && !is_new && fs::read(&list).unwrap() == old);
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
