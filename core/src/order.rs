//! Newer versions of iTunes keep all the songs in order in the master playlist, one list each by title, album, artist
//! and so on (mhod 52), and where in it every letter begins (mhod 53), so that the iPod needn't sort them. They name a
//! song by its place in the song list. An iPod can do without them: it sorts by itself then, which takes it longer.

use crate::chunk::get_u32;
use crate::edit::{joined, mhods};
use std::collections::HashMap;

const SORTED: u32 = 52;
const LETTERS: u32 = 53;

/// The playlist's prefix after these songs were taken out of the song list: `gone` has all that were in it. None when
/// there is no such list in it.
pub(crate) fn without(prefix: &[u8], gone: &[bool]) -> Option<Vec<u8>> {
    changed(prefix, |all| shifted(all, gone))
}

/// Without those lists: they lack a song, or its name has changed, and how iTunes would sort it isn't known.
pub(crate) fn dropped(prefix: &[u8]) -> Option<Vec<u8>> {
    changed(prefix, |_| None)
}

/// If `new` can't make sense of them, none of these lists stays: a wrong one is worse.
fn changed(prefix: &[u8], new: impl Fn(&[&[u8]]) -> Option<Vec<Vec<u8>>>) -> Option<Vec<u8>> {
    let (all, trailing) = mhods(prefix);
    let trailing = trailing.filter(|_| all.iter().any(|m| is_ours(m)))?;
    let mhods = new(&all).unwrap_or_else(|| all.iter().filter(|m| !is_ours(m)).map(|m| m.to_vec()).collect());
    Some(joined(prefix[..get_u32(prefix, 4)? as usize].to_vec(), &mhods, trailing))
}

fn is_ours(mhod: &[u8]) -> bool {
    matches!(get_u32(mhod, 0x0C), Some(SORTED | LETTERS))
}

fn shifted(all: &[&[u8]], gone: &[bool]) -> Option<Vec<Vec<u8>>> {
    // Where each song is afterwards.
    let places: Vec<u32> = (0..gone.len()).scan(0, |n, i| Some(std::mem::replace(n, *n + !gone[i] as u32))).collect();
    // For each list, by what it is sorted by: how many of its first songs stay.
    let mut stay: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut new = vec![];
    for mhod in all.iter().filter(|m| get_u32(m, 0x0C) == Some(SORTED)) {
        let mut seen = vec![false; gone.len()];
        let (mut left, mut entries) = (vec![0], vec![]);
        for entry in entries_of(mhod, 72, 4)? {
            let place = get_u32(entry, 0)? as usize;
            if std::mem::replace(seen.get_mut(place)?, true) {
                return None;
            }
            if !gone[place] {
                entries.extend(places[place].to_le_bytes());
            }
            left.push(entries.len() as u32 / 4);
        }
        if stay.insert(get_u32(mhod, 0x18)?, left).is_some() {
            return None;
        }
        new.push(with_entries(&mhod[..72], &entries, 4));
    }
    let mut new = new.into_iter();
    let each = |mhod: &&[u8]| match get_u32(mhod, 0x0C)? {
        SORTED => new.next(),
        LETTERS => {
            let left = stay.get(&get_u32(mhod, 0x18)?)?;
            let mut entries = vec![];
            for entry in entries_of(mhod, 40, 12)? {
                let (start, count) = (get_u32(entry, 4)? as usize, get_u32(entry, 8)? as usize);
                let (from, to) = (*left.get(start)?, *left.get(start.checked_add(count)?)?);
                if to > from {
                    entries.extend(&entry[..4]);
                    entries.extend([from, to - from].map(u32::to_le_bytes).as_flattened());
                }
            }
            Some(with_entries(&mhod[..40], &entries, 12))
        }
        _ => Some(mhod.to_vec()),
    };
    all.iter().map(each).collect()
}

fn entries_of(mhod: &[u8], header: usize, size: usize) -> Option<impl Iterator<Item = &[u8]>> {
    let count = get_u32(mhod, 0x1C)? as usize;
    let is_whole = header.checked_add(count.checked_mul(size)?)? == mhod.len();
    is_whole.then(|| mhod[header..].chunks_exact(size))
}

fn with_entries(header: &[u8], entries: &[u8], size: usize) -> Vec<u8> {
    let mut mhod = [header, entries].concat();
    let total = mhod.len() as u32;
    mhod[0x08..0x0C].copy_from_slice(&total.to_le_bytes());
    mhod[0x1C..0x20].copy_from_slice(&((entries.len() / size) as u32).to_le_bytes());
    mhod
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::chunk::{header, text_mhod};

    /// What it is sorted by, the places of the songs, and the letters: which, from where on, how many.
    pub(crate) type Sorted<'a> = (u32, &'a [u32], &'a [(char, u32, u32)]);

    fn mhod(kind: u32, sort: u32, head: usize, entries: &[u32], size: usize) -> Vec<u8> {
        let mut h = header(b"mhod", 0x18);
        h.resize(head, 0);
        h[0x0C..0x10].copy_from_slice(&kind.to_le_bytes());
        h[0x18..0x1C].copy_from_slice(&sort.to_le_bytes());
        with_entries(&h, entries.iter().flat_map(|e| e.to_le_bytes()).collect::<Vec<_>>().as_slice(), size)
    }

    /// A master playlist's prefix with these lists put behind what it has.
    pub(crate) fn with_lists(prefix: &[u8], lists: &[Sorted]) -> Vec<u8> {
        let mut all: Vec<Vec<u8>> = mhods(prefix).0.iter().map(|m| m.to_vec()).collect();
        for (sort, places, letters) in lists {
            all.push(mhod(SORTED, *sort, 72, places, 4));
            all.push(mhod(LETTERS, *sort, 40, &letters.iter().flat_map(|l| [l.0 as u32, l.1, l.2]).collect::<Vec<_>>(), 12));
        }
        joined(prefix[..get_u32(prefix, 4).unwrap() as usize].to_vec(), &all, &[])
    }

    /// The numbers in each of them.
    pub(crate) fn lists(prefix: &[u8]) -> Vec<(u32, u32, Vec<u32>)> {
        let (all, rest) = mhods(prefix);
        assert_eq!(rest, Some(&[][..]));
        let read = |m: &&[u8]| {
            let head = if get_u32(m, 0x0C) == Some(SORTED) { 72 } else { 40 };
            (get_u32(m, 0x0C).unwrap(), get_u32(m, 0x18).unwrap(), m[head..].as_chunks().0.iter().map(|b| u32::from_le_bytes(*b)).collect())
        };
        all.iter().filter(|m| is_ours(m)).map(read).collect()
    }

    fn prefix(lists: &[Sorted]) -> Vec<u8> {
        with_lists(&joined(header(b"mhyp", 0x6C), &[text_mhod(1, "iPod"), text_mhod(100, "x")], &[]), lists)
    }

    #[test]
    fn the_places_move_up() {
        // By title: d a | b | c e; by artist only four of them, as when one is a podcast.
        let was = prefix(&[(3, &[3, 0, 1, 2, 4], &[('A', 0, 2), ('B', 2, 1), ('Z', 3, 2)]), (5, &[4, 2, 0, 1], &[('K', 0, 4)])]);
        let now = without(&was, &[false, true, false, true, false]).unwrap();
        assert_eq!(lists(&now), [(52, 3, vec![0, 1, 2]), (53, 3, vec!['A' as u32, 0, 1, 'Z' as u32, 1, 2]), (52, 5, vec![2, 1, 0]), (53, 5, vec!['K' as u32, 0, 3])]);
        assert_eq!((mhods(&now).0.len(), get_u32(&now, 8)), (6, Some(now.len() as u32)));
        assert_eq!(without(&was, &[false; 5]).unwrap(), was);
        assert_eq!(lists(&without(&was, &[true; 5]).unwrap()), [(52, 3, vec![]), (53, 3, vec![]), (52, 5, vec![]), (53, 5, vec![])]);
        assert_eq!((lists(&dropped(&was).unwrap()), mhods(&dropped(&was).unwrap()).0.len()), (vec![], 2));
        assert!(without(&prefix(&[]), &[true]).is_none() && dropped(&prefix(&[])).is_none());
    }

    #[test]
    fn those_that_make_no_sense_go() {
        let gone = [true, false, false];
        let bad: [&[Sorted]; 5] = [
            &[(3, &[0, 1, 3], &[])],                       // a place that isn't there
            &[(3, &[0, 1, 1], &[])],                       // one twice
            &[(3, &[0, 1, 2], &[('A', 2, 2)])],            // letters past the end
            &[(3, &[0, 1, 2], &[('A', u32::MAX, u32::MAX)])],
            &[(3, &[0, 1, 2], &[]), (3, &[0, 1, 2], &[])], // which one is it?
        ];
        for lists_of in bad {
            assert_eq!(lists(&without(&prefix(lists_of), &gone).unwrap()), [], "{lists_of:?}");
        }
        // A count that isn't true.
        let mut short = prefix(&[(3, &[0, 1, 2], &[])]);
        let at = short.windows(8).position(|w| w == [3, 0, 0, 0, 3, 0, 0, 0]).unwrap();
        short[at + 4] = 200;
        assert_eq!(lists(&without(&short, &gone).unwrap()), []);
    }
}
