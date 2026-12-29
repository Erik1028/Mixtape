//! Which iPod a drive is. An iPod is a drive with a folder "iPod_Control"; what kind it is, it says in several places,
//! some of which are often empty. Nothing is written here.

use crate::sign::{self, Scheme};
use crate::sysinfo::{self, Values};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    Unknown,
    Fourth,
    Photo,
    Mini1,
    Mini2,
    Video,
    Nano1,
    Nano2,
    Nano3,
    Nano4,
    Nano5,
    Nano6,
    Nano7,
    Classic1,
    Classic2,
    Classic3,
    Shuffle,
}

use Generation::*;

impl Generation {
    /// It has a screen with colors, and shows photos on it.
    pub fn shows_photos(self) -> bool {
        self.shows_films() || matches!(self, Photo | Nano1 | Nano2)
    }

    /// The words of a song, while it plays.
    pub fn shows_words(self) -> bool {
        self.shows_films() || matches!(self, Nano1 | Nano2)
    }

    pub fn shows_films(self) -> bool {
        matches!(self, Video | Nano3 | Nano4 | Nano5 | Nano6 | Nano7 | Classic1 | Classic2 | Classic3)
    }
}

/// By the four signs in the middle of the model number: "MA146LL/A", "xM9807". The numbers are those of libgpod's list.
/// Those of the first three iPods aren't here: nothing was tried on one.
const MODELS: [(&str, Generation, &str); 20] = [
    ("9160 9434 9435 9436 9437", Mini1, "iPod mini (1st gen)"),
    ("9800 9801 9802 9803 9804 9805 9806 9807", Mini2, "iPod mini (2nd gen)"),
    ("9268 9282 9787 E436", Fourth, "iPod (4th gen)"),
    ("9585 9586 9829 9830 A079 A127 S492", Photo, "iPod photo"),
    ("A002 A003 A146 A147 A452", Video, "iPod (5th gen, video)"),
    ("A444 A446 A448 A450 A664", Video, "iPod (5.5 gen, video)"),
    ("A004 A005 A099 A107 A350 A352", Nano1, "iPod nano (1st gen)"),
    ("A426 A428 A477 A487 A489 A497 A725 A726", Nano2, "iPod nano (2nd gen)"),
    ("A978 A980 B249 B253 B257 B261", Nano3, "iPod nano (3rd gen)"),
    ("B480 B598 B651 B654 B657 B660 B663 B666 B732 B735 B739 B742 B745 B748 B751 B754", Nano4, "iPod nano (4th gen)"),
    ("B903 B905 B907 B909 B911 B913 B915 B917 B918", Nano4, "iPod nano (4th gen)"),
    ("C027 C031 C034 C037 C040 C043 C046 C049 C050", Nano5, "iPod nano (5th gen)"),
    ("C060 C062 C064 C066 C068 C070 C072 C074 C075", Nano5, "iPod nano (5th gen)"),
    ("C525 C526 C688 C689 C690 C691 C692 C693 C694 C695 C696 C697 C698 C699", Nano6, "iPod nano (6th gen)"),
    ("B029 B147", Classic1, "iPod classic (80 GB)"),
    ("B145 B150", Classic1, "iPod classic (160 GB)"),
    ("B562 B565", Classic2, "iPod classic (120 GB)"),
    ("C293 C297", Classic3, "iPod classic (160 GB, late)"),
    ("9724 9725 A546 A947 A949 A951 A953 B225 B227 B228 B229 B231 B233 B518 B520 B522 B524 B526 C167", Shuffle, "iPod shuffle"),
    ("B867 C164 C303 C306 C307 C323 C328 C331 C381 C384 C387 C584 C585 C749 C750 C751", Shuffle, "iPod shuffle"),
];

fn by_model(number: &str) -> Option<(Generation, &'static str)> {
    let number = number.trim().to_ascii_uppercase();
    let find = |code: &str| MODELS.iter().find(|m| m.0.split(' ').any(|c| c == code)).map(|m| (m.1, m.2));
    // Up to two letters come first, of which the second is an M.
    let rest = number.strip_prefix(|c: char| c.is_ascii_uppercase());
    let more = rest.and_then(|r| r.strip_prefix('M'));
    let code = |s: &str| s.get(..4).and_then(find);
    find(&number).or_else(|| [more, rest, number.strip_prefix('M'), Some(&number)].into_iter().flatten().find_map(code))
}

fn by_family(family: i64, updater: Option<i64>) -> Option<(Generation, &'static str)> {
    Some(match (family, updater) {
        (3, Some(6)) => (Mini1, "iPod mini (1st gen)"),
        (3, Some(7)) => (Mini2, "iPod mini (2nd gen)"),
        (3, _) => (Mini2, "iPod mini"),
        (4, _) => (Fourth, "iPod (4th gen)"),
        (5, _) => (Photo, "iPod photo"),
        (6, _) => (Video, "iPod (5th gen, video)"),
        (7, _) => (Nano1, "iPod nano (1st gen)"),
        (9, _) => (Nano2, "iPod nano (2nd gen)"),
        (11, Some(38)) => (Classic3, "iPod classic (Late 2009)"),
        (11, _) => (Classic1, "iPod classic"),
        (12, _) => (Nano3, "iPod nano (3rd gen)"),
        (15, _) => (Nano4, "iPod nano (4th gen)"),
        (16, _) => (Nano5, "iPod nano (5th gen)"),
        (17, _) => (Nano6, "iPod nano (6th gen)"),
        (18, _) => (Nano7, "iPod nano (7th gen)"),
        (128 | 130 | 132 | 133, _) => (Shuffle, "iPod shuffle"),
        _ => return None,
    })
}

/// By the sizes of the pictures it keeps: "F1029_1.ithmb" holds those of kind 1029. Most kinds belong to one family.
fn by_pictures(root: &Path, drive_bytes: u64) -> Option<(Generation, &'static str)> {
    let mut kinds = HashSet::new();
    for folder in ["Photos/Thumbs", "iPod_Control/Artwork"] {
        for file in fs::read_dir(root.join(folder)).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().to_ascii_lowercase();
            let kind = name.strip_prefix('f').and_then(|n| n.strip_suffix(".ithmb")).and_then(|n| n.split('_').next()?.parse::<u32>().ok());
            kinds.extend(kind);
        }
    }
    let any = |of: &[u32]| of.iter().any(|k| kinds.contains(k));
    Some(match () {
        () if any(&[1087, 1056, 1073]) => (Nano5, "iPod nano (5th gen)"),
        () if any(&[1083, 1084]) => (Nano4, "iPod nano (4th gen)"),
        () if any(&[1036, 1028]) => (Video, "iPod (5th gen, video)"),
        // The nano 3 and the classics have the same ones; but nanos had 8 GB at most, classics 80 at least.
        () if any(&[1067, 1060, 1061]) && (1..=40_000_000_000).contains(&drive_bytes) => (Nano3, "iPod nano (3rd gen)"),
        () if any(&[1067, 1060, 1061]) => (Classic1, "iPod classic"),
        () if any(&[1009, 1013, 1016, 1017]) => (Photo, "iPod photo"),
        () if any(&[1032, 1023, 1031, 1027]) => (Nano1, "iPod nano (1st/2nd gen)"),
        () => return None,
    })
}

/// What it runs. Encore OS is started by Rockbox' loader from the same place; the file's first bytes tell them apart.
#[derive(Clone, Debug, PartialEq)]
pub enum System {
    Apple,
    Rockbox(Option<String>),
    Encore(Option<String>),
}

impl System {
    pub fn find(root: &Path) -> System {
        let folder = root.join(".rockbox");
        let Ok(file) = fs::read(folder.join("rockbox.ipod")) else { return System::Apple };
        if has(&file[..file.len().min(256)], b"EncoreOS").is_some() {
            return System::Encore(encore_version(&file));
        }
        let info = fs::read(folder.join("rockbox-info.txt")).map(|f| sysinfo::text(&f)).unwrap_or_default();
        System::Rockbox(info.get("version").filter(|v| !v.is_empty()).cloned())
    }

    /// None for Apple's own, which needs no mention.
    pub fn name(&self) -> Option<String> {
        let (name, version) = match self {
            System::Apple => return None,
            System::Rockbox(v) => ("Rockbox", v),
            System::Encore(v) => ("Encore OS", v),
        };
        Some(version.as_ref().map_or(name.into(), |v| format!("{name} {v}")))
    }
}

fn has(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).position(|w| w == what)
}

/// Its version stands right before its name.
fn encore_version(file: &[u8]) -> Option<String> {
    let name = b"\0Encore OS\0";
    let mut from = 0;
    while let Some(at) = has(&file[from..], name).map(|i| i + from) {
        let version = file[..at].rsplit(|b| *b == 0).next().and_then(|v| std::str::from_utf8(v).ok());
        let is_version = |v: &&str| v.len() < 16 && (2..=3).contains(&v.split('.').count()) && v.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if let Some(version) = version.filter(is_version) {
            return Some(version.into());
        }
        from = at + 1;
    }
    None
}

#[derive(Clone, Debug)]
pub struct Device {
    pub root: PathBuf,
    pub generation: Generation,
    /// "iPod mini (2nd gen)".
    pub model: Option<&'static str>,
    /// What told the generation: "model number", "FamilyID" or "photo formats".
    pub known_by: Option<&'static str>,
    pub model_number: Option<String>,
    pub serial: Option<String>,
    /// 16 hex digits.
    pub guid: Option<String>,
    pub scheme: Scheme,
    /// For [`Scheme::Hash58`]: would we sign its database as it is signed? None when that can't be told.
    pub signature_matches: Option<bool>,
}

impl Device {
    /// The iPod at a drive's root (or in a folder that looks like one); None if there is none.
    pub fn find(root: &Path, drive_bytes: u64) -> Option<Device> {
        Device::find_with(root, drive_bytes, None)
    }

    /// As it would be if this file, by its name in the folder "Device", said this.
    pub(crate) fn find_with(root: &Path, drive_bytes: u64, instead: Option<(&str, &[u8])>) -> Option<Device> {
        let control = root.join("iPod_Control");
        if !control.is_dir() {
            return None;
        }
        let read = |name: &str| match instead {
            Some((other, bytes)) if other == name => Some(bytes.to_vec()),
            _ => fs::read(control.join("Device").join(name)).ok(),
        };
        let info = read("SysInfo").map(|f| sysinfo::text(&f)).unwrap_or_default();
        let more = read("SysInfoExtended").and_then(|f| sysinfo::plist(&f)).unwrap_or_default();
        let text = |values: &Values, key: &str| values.get(key).filter(|v| !v.is_empty()).cloned();
        let number = |key: &str| more.get(key).and_then(|v| v.parse::<i64>().ok());

        let model_number = text(&info, "modelnumstr");
        let known = model_number.as_deref().and_then(by_model).map(|m| (m, "model number"))
            .or_else(|| Some((by_family(number("familyid")?, number("updaterfamilyid"))?, "FamilyID")))
            .or_else(|| Some((by_pictures(root, drive_bytes)?, "photo formats")));
        let generation = known.map_or(Unknown, |k| k.0.0);
        let guid = [&info, &more].into_iter().find_map(|v| v.get("firewireguid").and_then(|g| plain_guid(g)));
        let database = fs::read(control.join("iTunes").join("iTunesDB")).ok();

        // How it wants its database signed: what it says itself, else as it is signed now, else as its kind does.
        let scheme = match number("dbversion") {
            Some(0..=2) => Scheme::None,
            Some(3) => Scheme::Hash58,
            Some(4) => Scheme::Hash72,
            Some(5) => Scheme::HashAb,
            _ => match database.as_deref().and_then(sign::scheme_of) {
                Some(scheme) => scheme,
                None => match generation {
                    Unknown => Scheme::Unknown,
                    Classic1 | Classic2 | Classic3 | Nano3 | Nano4 => Scheme::Hash58,
                    Nano5 => Scheme::Hash72,
                    Nano6 | Nano7 => Scheme::HashAb,
                    _ => Scheme::None,
                },
            },
        };
        let signature_matches = database.zip(guid.as_ref()).filter(|_| scheme == Scheme::Hash58).and_then(|(db, guid)| sign::matches(&db, guid));
        Some(Device {
            root: root.into(), generation, model: known.map(|k| k.0.1), known_by: known.map(|k| k.1), model_number,
            serial: text(&info, "pszserialnumber").or_else(|| text(&more, "serialnumber")), guid, scheme, signature_matches,
        })
    }

    pub fn database(&self) -> PathBuf {
        self.root.join("iPod_Control").join("iTunes").join("iTunesDB")
    }

    /// Where a song's file is on this computer: the database says ":iPod_Control:Music:F12:ABCD.mp3".
    pub fn file(&self, location: &str) -> Option<PathBuf> {
        file_at(&self.root, location)
    }
}

pub fn file_at(root: &Path, location: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = location.trim_start_matches(':').split(':').collect();
    // Nothing that leads out of the iPod.
    let good = |p: &&str| !p.is_empty() && **p != *"." && **p != *".." && !p.contains(['/', '\\', '\0']);
    parts.iter().all(good).then(|| parts.iter().fold(root.to_path_buf(), |path, p| path.join(p)))
}

fn plain_guid(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text.strip_prefix("0x").or(text.strip_prefix("0X")).unwrap_or(text).trim();
    (text.len() == 16 && text.bytes().all(|b| b.is_ascii_hexdigit())).then(|| text.to_ascii_uppercase())
}
