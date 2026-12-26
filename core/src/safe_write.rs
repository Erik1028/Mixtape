//! Putting a database on the iPod: the one there is kept, the new one is written beside it, swapped in, read back and
//! checked. If anything is off, the old one goes back.

use crate::edit::Database;
use crate::read::Library;
use crate::{Error, Result};
use std::fs::{self, File};
use std::io::Write;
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

pub fn write(database: &Path, bytes: &[u8], expected: Expected) -> Result<()> {
    let beside = |ending: &str| -> PathBuf {
        let mut name = database.as_os_str().to_owned();
        name.push(ending);
        name.into()
    };
    let (backup, new, original) = (beside(".bak"), beside(".tmp"), beside(".original"));
    if let Some(folder) = database.parent() {
        fs::create_dir_all(folder)?;
    }
    let had_one = database.exists();
    if had_one {
        // The first one ever written over is kept for good; the backup is always the last one.
        if !original.exists() {
            fs::copy(database, &original)?;
        }
        fs::copy(database, &backup)?;
    }

    let mut file = File::create(&new)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);

    let written = swap_in(&new, database).and_then(|()| check(database, bytes, expected));
    let Err(why) = written else { return Ok(()) };
    if !had_one {
        let _ = fs::remove_file(database);
    } else if let Err(e) = fs::copy(&backup, database) {
        return Err(Error::NotRestored(format!(
            "The iTunesDB could not be written, and putting the earlier one back failed too. A good copy is at \"{}\": copy it over \"{}\". ({why}; {e})",
            backup.display(),
            database.display()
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
    let fail = |what: String| Err(Error::NotVerified(format!("The written database is not right: {what}. The earlier one is back in place.")));
    if there != bytes {
        return fail("it isn't what was written".into());
    }
    let library = Library::read(&there)?;
    if library.tracks.len() != expected.tracks {
        return fail(format!("{} songs instead of {}", library.tracks.len(), expected.tracks));
    }
    let masters = Database::parse(&there)?.master_count();
    if masters != expected.masters {
        return fail(format!("{masters} master playlists instead of {}", expected.masters));
    }
    if library.warnings.len() > expected.warnings {
        return fail(library.warnings.join(" "));
    }
    Ok(())
}
