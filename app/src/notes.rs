//! Notes on an iPod: text files in its folder "Notes", which it shows under Extras. Nothing here touches its list of
//! songs, so this works on every iPod.

use crate::words::t;
use crate::{ipod, letters};
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

/// The iPod shows no more of a note than this, in bytes.
pub const MOST: usize = 4096;
/// Larger ones are no notes.
const LARGE: u64 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    /// As its file is called, and how it is shown.
    pub file: String,
    pub name: String,
    pub text: String,
    pub size: u64,
}

fn folder(root: &Path) -> PathBuf {
    root.join("Notes")
}

/// Those that are there, by name. Folders in it, and files that hold no text, are left out.
pub fn all(root: &Path) -> Result<Vec<Note>> {
    let entries = match std::fs::read_dir(folder(root)) {
        Err(e) if e.kind() == ErrorKind::NotFound && root.is_dir() => return Ok(vec![]),
        entries => entries?,
    };
    let mut all = vec![];
    for entry in entries {
        let entry = entry?;
        let (is, file) = (entry.metadata()?, entry.file_name().to_string_lossy().into_owned());
        let (name, ending) = file.rsplit_once('.').unwrap_or((&file, ""));
        // Macs leave files behind that begin with a dot.
        if !is.is_file() || is.len() > LARGE || file.starts_with('.') || !["", "txt"].contains(&ending.to_lowercase().as_str()) {
            continue;
        }
        let text = read(&std::fs::read(entry.path())?);
        all.push(Note { name: name.into(), text, size: is.len(), file });
    }
    all.sort_by_cached_key(|n| crate::library::fold(&n.name));
    Ok(all)
}

/// Text of whatever kind.
pub fn read(bytes: &[u8]) -> String {
    let wide = |of: fn([u8; 2]) -> u16| String::from_utf16_lossy(&bytes[2..].as_chunks().0.iter().map(|b| of(*b)).collect::<Vec<_>>());
    let text = match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8(bytes.to_vec()).unwrap_or_else(|_| letters::read(bytes)),
    };
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// How it is written there.
fn written(text: &str) -> Vec<u8> {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend(text.trim_end().replace("\r\n", "\n").replace('\n', "\r\n").bytes());
    bytes
}

/// So many bytes it takes there.
pub fn size(text: &str) -> usize {
    written(text).len()
}

/// A name that a file can have.
fn plain(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c)).take(40).collect();
    let name = name.trim().trim_end_matches(['.', ' ']).trim_start_matches('.');
    let first = name.split('.').next().unwrap_or_default().trim().to_uppercase();
    let is_taken = ["CON", "PRN", "AUX", "NUL"].contains(&first.as_str()) || first.len() == 4 && (first.starts_with("COM") || first.starts_with("LPT")) && first.as_bytes()[3].is_ascii_digit();
    if name.is_empty() { t("Note").into() } else if is_taken { format!("{name}_") } else { name.into() }
}

fn may(root: &Path) -> Result<()> {
    if !ipod::may_write(root) {
        return Err(Error::other(t("this is a test: a real iPod is only read")));
    }
    // An iPod that was pulled out may have left its folder's name to something else.
    if root.join("iPod_Control").is_dir() { Ok(()) } else { Err(Error::other(t("the iPod isn't there any more"))) }
}

/// Is this note still there as it was? There may be another one by its name: somebody else has written it, or it is
/// another iPod.
fn is_still(root: &Path, note: &Note) -> Result<bool> {
    match std::fs::read(folder(root).join(&note.file)) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        there => Ok(read(&there?) == note.text),
    }
}

/// One that is only to be read can't be written over, or deleted.
fn open_up(file: &Path) {
    if let Ok(mut may) = std::fs::metadata(file).map(|m| m.permissions()) && may.readonly() {
        #[allow(clippy::permissions_set_readonly_false)] // FAT knows nothing of users
        may.set_readonly(false);
        let _ = std::fs::set_permissions(file, may);
    }
}

/// A new one, or `was` with another text and maybe another name. No other note is ever written over.
pub fn write(root: &Path, was: Option<&Note>, name: &str, text: &str) -> Result<()> {
    may(root)?;
    let folder = folder(root);
    std::fs::create_dir_all(&folder)?;
    // Else it is a new one.
    let was = match was {
        Some(was) if is_still(root, was)? => Some(was),
        _ => None,
    };
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let file = match was {
        Some(was) if was.name == name.trim() => was.file.clone(),
        _ => {
            let name = plain(name);
            let is_free = |file: &String| was.is_some_and(|w| same(&w.file, file)) || !folder.join(file).exists();
            std::iter::once(format!("{name}.txt")).chain((2..).map(|i| format!("{name} ({i}).txt"))).find(is_free).expect("endless")
        }
    };
    // Whole or not at all.
    let new = folder.join(".new");
    let put = std::fs::write(&new, written(text)).and_then(|()| std::fs::File::options().write(true).open(&new)?.sync_all()).and_then(|()| {
        open_up(&folder.join(&file));
        std::fs::rename(&new, folder.join(&file))
    });
    if put.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    put?;
    let _ = crate::ipod::settle(root);
    // It is written: if the one by its old name can't go, that one is seen in the list.
    if let Some(was) = was.filter(|w| !same(&w.file, &file)) {
        open_up(&folder.join(&was.file));
        let _ = std::fs::remove_file(folder.join(&was.file));
    }
    Ok(())
}

pub fn delete(root: &Path, note: &Note) -> Result<()> {
    may(root)?;
    let file = folder(root).join(&note.file);
    if !is_still(root, note)? {
        return if file.exists() { Err(Error::other(t("it was changed meanwhile"))) } else { Ok(()) };
    }
    open_up(&file);
    std::fs::remove_file(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_come_and_go() {
        let root = std::env::temp_dir().join(format!("mixtape-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(all(&root).is_err() && write(&root, None, "x", "y").is_err());
        std::fs::create_dir_all(root.join("iPod_Control")).unwrap();
        assert_eq!(all(&root).unwrap(), []);
        write(&root, None, "Bevásárlás: hét?", "tej\nkenyér\r\n\n").unwrap();
        let there = root.join("Notes/Bevásárlás hét.txt");
        assert_eq!(std::fs::read(&there).unwrap(), "\u{feff}tej\r\nkenyér".as_bytes());
        let one = all(&root).unwrap().remove(0);
        assert_eq!((one.name.as_str(), one.text.as_str(), one.size as usize), ("Bevásárlás hét", "tej\nkenyér", size("tej\nkenyér")));
        // One of the same name is another one. An iPod takes big and small letters for the same; not every folder does.
        let (small, big) = if cfg!(windows) { ("bevásárlás hét", "NOTE") } else { ("Bevásárlás hét", "Note") };
        write(&root, None, small, "x").unwrap();
        write(&root, None, "..", "névtelen").unwrap();
        assert_eq!(all(&root).unwrap().iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Bevásárlás hét", &format!("{small} (2)"), "Note"]);
        // Another text; another name; and the name of one that is there.
        write(&root, Some(&one), "Bevásárlás hét", "vaj").unwrap();
        let one = all(&root).unwrap().remove(0);
        write(&root, Some(&one), big, "vaj 2").unwrap();
        let now = all(&root).unwrap();
        assert_eq!(now.iter().map(|n| (n.name.as_str(), n.text.as_str())).collect::<Vec<_>>(), [(format!("{small} (2)").as_str(), "x"), ("Note", "névtelen"), (format!("{big} (2)").as_str(), "vaj 2")]);
        write(&root, Some(&now[2]), "Note (2)", "nagy és kicsi").unwrap();
        assert_eq!(all(&root).unwrap()[2].text, "nagy és kicsi");
        delete(&root, &now[1]).unwrap();
        delete(&root, &now[1]).unwrap(); // it is gone already
        assert_eq!(all(&root).unwrap().len(), 2);
        // Files of others: one without an ending, a picture, one of a Mac.
        [("Instructions", &b"\x41rv\xEDzt\xFBr\xF5"[..]), ("a.jpg", b"x"), ("._x.txt", b"x"), ("w.TXT", b"\xFF\xFEa\0\x51\x01")].into_iter().for_each(|(name, text)| std::fs::write(root.join("Notes").join(name), text).unwrap());
        let now = all(&root).unwrap();
        assert_eq!(now.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["x", "Arvíztűrő", "nagy és kicsi", "aő"]);
        write(&root, Some(&now[1]), "Instructions", "más").unwrap();
        assert_eq!(std::fs::read(root.join("Notes/Instructions")).unwrap(), "\u{feff}más".as_bytes());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_note_that_is_another_one_by_now() {
        let root = std::env::temp_dir().join(format!("mixtape-notes-other-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("iPod_Control")).unwrap();
        let now = || all(&root).unwrap().into_iter().map(|n| (n.name, n.text)).collect::<Vec<_>>();
        let is = |name: &str, text: &str| (name.to_string(), text.to_string());
        write(&root, None, "List", "one").unwrap();
        let was = all(&root).unwrap().remove(0);
        // Another iPod has this letter, or it was written elsewhere: both stay, by whatever name.
        std::fs::write(root.join("Notes/List.txt"), "another").unwrap();
        write(&root, Some(&was), "List", "one and two").unwrap();
        write(&root, Some(&was), "Todo", "three").unwrap();
        assert_eq!(now(), [is("List", "another"), is("List (2)", "one and two"), is("Todo", "three")]);
        assert!(delete(&root, &was).is_err() && now().len() == 3);
        // It is gone: then it is a new one, once.
        std::fs::remove_file(root.join("Notes/List.txt")).unwrap();
        write(&root, Some(&was), "Else", "four").unwrap();
        assert_eq!(now(), [is("Else", "four"), is("List (2)", "one and two"), is("Todo", "three")]);
        // One that is only to be read is changed, renamed and deleted as any other.
        let lock = |name: &str| {
            let file = root.join("Notes").join(name);
            let mut may = std::fs::metadata(&file).unwrap().permissions();
            may.set_readonly(true);
            std::fs::set_permissions(file, may).unwrap();
        };
        lock("Todo.txt");
        write(&root, all(&root).unwrap().last(), "Todo", "five").unwrap();
        lock("Todo.txt");
        write(&root, all(&root).unwrap().last(), "Zero", "six").unwrap();
        lock("Zero.txt");
        assert_eq!(now(), [is("Else", "four"), is("List (2)", "one and two"), is("Zero", "six")]);
        delete(&root, all(&root).unwrap().last().unwrap()).unwrap();
        assert_eq!(now().len(), 2);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn names_for_files() {
        assert_eq!([" a/b ", "...", "CON", "com1.x", "aux", &"x".repeat(60), "Ő. "].map(plain), ["ab".to_string(), "Note".into(), "CON_".into(), "com1.x_".into(), "aux_".into(), "x".repeat(40), "Ő".into()]);
    }
}
