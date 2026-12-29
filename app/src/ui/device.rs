//! The iPod's own page: how full it is, what it is, and what can be done for it.

use super::choices::Lower;
use super::dialog::What;
use super::pages::Spot;
use super::*;
use crate::care::Care;
use crate::days;

pub(super) struct Device {
    /// What takes how much room, what is free, and all.
    room: Vec<(&'static str, u64, Color)>,
    free: u64,
    all: u64,
    facts: Vec<(&'static str, String)>,
    rows: Vec<Row>,
}

struct Row {
    name: &'static str,
    note: String,
    warns: bool,
    does: Option<(Does, &'static str)>,
    off: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Does {
    Ask,
    Check,
    Tidy,
    Covers,
    Words,
    Notes,
    GoBack,
    Show,
    Report,
}

const HIGH: f32 = 64.0;
const FACT: f32 = 25.0;
const RING: f32 = 62.0;

/// Sizes as on the iPod's box; small ones too.
pub(super) fn small(n: u64) -> String {
    match n {
        0 => "0 MB".into(),
        n if n < 1_000_000 => format!("{} KB", n.div_ceil(1000)),
        n => bytes(n),
    }
}

impl Ui {
    pub(super) fn make_device(&self) -> Device {
        let Some(ipod) = self.ipod() else { return Device { room: vec![], free: 0, all: 0, facts: vec![], rows: vec![] } };
        let facts = &ipod.facts;
        let (free, all) = ipod.space.unwrap_or_default();
        let folder: u64 = ipod.files.iter().map(|t| t.size()).sum();
        let [music, videos, photos] = facts.used;
        let known = music + folder + videos + photos;
        let colors = match self.look.style {
            Style::Modern => [rgb(236, 130, 190), rgb(240, 190, 90), rgb(110, 122, 160)],
            Style::Classic => [rgb(0, 128, 128), rgb(128, 128, 0), rgb(128, 128, 128)],
            Style::Cyber => [self.look.tag, self.look.bad, rgb(134, 129, 122)],
        };
        let first = if self.look.is_classic() { rgb(0, 0, 255) } else { self.look.accent };
        let room = [(t("Music"), music + folder, first), (t("Videos"), videos, colors[0]), (t("Photos"), photos, colors[1]), (t("Other"), all.saturating_sub(free + known), colors[2])];

        let said = |s: &Option<String>| s.clone().filter(|s| !s.is_empty());
        let songs = count(ipod.songs.len(), "song") + &if !ipod.videos.is_empty() { format!(", {}", count(ipod.videos.len(), "video")) } else { String::new() };
        let skipped: usize = facts.skipped.iter().map(|s| s.1).sum();
        let plays = || match ipod.songs.len() - skipped {
            n if skipped == 0 => say!("All {}", n),
            n => say!("{} of {}, not {}", n, ipod.songs.len(), facts.skipped.iter().map(|(kind, n)| format!("{n} {kind}")).collect::<Vec<_>>().join(", ")),
        };
        let is_encore = ipod.system.as_ref().is_some_and(|s| s.starts_with("Encore"));
        let lines = [
            (t("Model"), Some(ipod.model.clone())),
            (t("Number"), said(&facts.number)),
            (t("System"), Some(ipod.system.clone().unwrap_or(t("Apple's own").into()))),
            (t("In its list"), Some(songs)),
            (t("In its photos"), ipod.photos.as_ref().map(|a| count(a.list.len(), "photo"))),
            (t("Encore plays"), (is_encore && !ipod.songs.is_empty()).then(plays)),
            (t("In its folder"), (!ipod.files.is_empty()).then(|| count(ipod.files.len(), "song"))),
            (t("Signature"), Some(facts.signature.into())),
            (t("Serial number"), said(&facts.serial)),
            ("FireWire GUID", said(&facts.guid)),
        ];
        let lines = lines.into_iter().filter_map(|(name, value)| Some((name, value?))).collect();

        let row = |name, note: &str, does, off| Row { name, note: note.into(), warns: false, does: Some(does), off };
        let refuses = ipod.refuses.is_some();
        let broken = ipod.trouble.is_some() || ipod.damaged > 0;
        let kept = match facts.kept.iter().flatten().next() {
            None => t("Before each change the list is kept as it was. There is no such copy yet.").to_string(),
            Some(_) => say!("Before each change the list is kept as it was. The last copy: {}.", when(facts.kept[0].or(facts.kept[1]).unwrap_or(0)).to_lowercase_first()),
        };
        let mut rows = vec![];
        if let Some(why) = ipod.trouble.as_ref().or(ipod.refuses.as_ref()) {
            rows.push(Row { name: t("Its songs can't be changed here"), note: why.clone(), warns: true, does: facts.may_know.then(|| (Does::Ask, t("Ask it…"))), off: false });
        }
        rows.extend([
            row(t("Library Doctor"), t("Looks for songs without a file, songs that are there twice, and files that belong to no song."), (Does::Check, t("Check…")), broken),
            row(t("Tidy tags"), t("Finds spaces too many, and artists or albums that are written in several ways."), (Does::Tidy, t("Look…")), refuses || broken),
            row(t("Covers"), t("For the songs that are on it already: from their files, or as they were found for their albums."), (Does::Covers, t("Renew…")), refuses || broken || !ipod.shows_covers),
            row(t("Lyrics"), t("For the songs on it that have none. It shows them while a song plays: press its middle button."), (Does::Words, t("Add…")), refuses || broken || !ipod.shows_words),
            row(t("Notes"), t("Short texts that the iPod shows under Extras, Notes."), (Does::Notes, t("Notes…")), false),
            row(t("Its song list"), &kept, (Does::GoBack, t("Go back…")), !facts.writable || facts.kept == [None, None]),
            row(t("Files"), if cfg!(windows) { t("What is on the iPod, in Windows' Explorer.") } else { t("What is on the iPod, in the file manager.") }, (Does::Show, t("Show")), false),
            row(t("Report"), t("A text file that says what this iPod is and why it can be written to or not. It names the serial number."), (Does::Report, t("Save…")), false),
        ]);
        // Not what it could never show.
        rows.retain(|r| !matches!(r.does, Some((Does::Covers, _)) if !ipod.shows_covers) && !matches!(r.does, Some((Does::Words, _)) if !ipod.shows_words));
        Device { room: room.into(), free, all, facts: lines, rows }
    }

    // ---- where things are ----

    pub(super) fn device_spots(&self, page: &Device, list: Rect, top: f32, spots: &mut Vec<(Spot, Rect)>) -> f32 {
        let s = |v: f32| (v * self.scale).round();
        let (x, wide, gap) = (list.x + s(6.0), list.w - s(12.0), s(14.0));
        let y = top + s(14.0);
        let beside = wide >= s(620.0);
        let w = if beside { ((wide - gap) / 2.0).floor() } else { wide };
        let facts = s(40.0) + page.facts.len() as f32 * s(FACT) + s(12.0);
        let ring = s(2.0 * RING + 34.0 + 28.0);
        let (first, second) = if beside { (Rect::new(x, y, w, ring.max(facts)), Rect::new(x + w + gap, y, w, ring.max(facts))) } else { (Rect::new(x, y, w, ring), Rect::new(x, y + ring + gap, w, facts)) };
        spots.extend([(Spot::Card(0), first), (Spot::Card(1), second)]);
        spots.extend((0..page.facts.len()).map(|i| (Spot::Fact(i), Rect::new(second.x + s(16.0), second.y + s(38.0) + i as f32 * s(FACT), second.w - s(32.0), s(FACT)))));
        let third = Rect::new(x, second.bottom() + gap, wide, s(40.0) + page.rows.len() as f32 * s(HIGH) + s(6.0));
        spots.push((Spot::Card(2), third));
        for i in 0..page.rows.len() {
            let r = Rect::new(third.x + s(16.0), third.y + s(38.0) + i as f32 * s(HIGH), third.w - s(32.0), s(HIGH));
            spots.push((Spot::Row(i), r));
            spots.push((Spot::Do(i), Rect::new(r.right() - s(104.0), r.y + s(16.0), s(104.0), s(32.0))));
        }
        third.bottom() + s(14.0)
    }

    pub(super) fn does(&self, i: usize) -> Option<Does> {
        let Rows::Device(page) = &self.rows else { return None };
        page.rows.get(i).filter(|r| !r.off).and_then(|r| r.does).map(|d| d.0)
    }

    // ---- the mouse ----

    pub(super) fn do_care(&mut self, does: Does, acts: &mut Vec<Act>) {
        let Some(root) = self.ipod().map(|i| i.root.clone()) else { return };
        match does {
            Does::Ask => self.ask_what_it_is(root),
            Does::Check => self.look_at(Care::Check, acts),
            Does::Tidy => self.look_at(Care::Tidy, acts),
            Does::Covers => self.ask_renew(root, Kind::Covers),
            Does::Words => self.ask_renew(root, Kind::Words),
            Does::Notes => self.look_at(Care::Notes, acts),
            Does::GoBack => self.ask_back(),
            Does::Show => acts.push(Act::Explore(root)),
            Does::Report => acts.push(Act::Report(root)),
        }
    }

    /// It gets a new file.
    pub fn ask_what_it_is(&mut self, root: PathBuf) {
        if let Some(why) = self.is_written(&root) {
            return self.say(why);
        }
        let note = t("Mixtape asks the iPod for its ID, as iTunes does. If its songs can be changed with that, what it says is kept in a small file on it. Nothing else on it is changed.");
        self.dialog = Some(Dialog { note: note.into(), ..Dialog::new(Some(root), What::Ask, t("Ask the iPod what it is?"), t("Ask")) });
    }

    /// It takes a while, and all songs get something.
    pub fn ask_renew(&mut self, root: PathBuf, kind: Kind) {
        if let Some(why) = self.is_written(&root) {
            return self.say(why);
        }
        let (title, note, yes) = match kind {
            Kind::Covers => (t("Renew all covers?"), t("Every song on the iPod gets the cover from its file, or the one that was found for its album. Songs without one keep what they have.").to_string(), t("Renew")),
            _ => {
                let from = if self.online { t("Those that aren't on this computer are looked for at lrclib.net, one after the other, so it can take a while.") } else { t("Only those that are on this computer: looking for lyrics on the internet is switched off.") };
                (t("Add lyrics to the songs?"), format!("{} {from}", t("Every song on the iPod that has no lyrics gets them, into its file there. You can stop at any time.")), t("Add"))
            }
        };
        self.dialog = Some(Dialog { note, ..Dialog::new(Some(root), What::Renew(kind), title, yes) });
    }

    // ---- the look ----

    pub(super) fn paint_device(&self, c: &mut Canvas, page: &Device, spot: Spot, r: Rect, hit: Hit) {
        let s = self.scale;
        let (name, small_font) = (self.font(14.5, Weight::Semibold), self.font(13.0, Weight::Regular));
        match spot {
            Spot::Card(i) => {
                self.board(c, r, [t("STORAGE"), t("THIS IPOD"), t("CARE")][i]);
                if i == 0 {
                    self.paint_ring(c, page, r);
                }
            }
            Spot::Fact(i) => {
                let (what, value) = &page.facts[i];
                let wide = (112.0 * s).round();
                c.text(small_font, what, Rect::new(r.x, r.y, wide, r.h), self.look.subtle, Align::Left);
                c.text(self.font(13.0, Weight::Semibold), value, Rect::new(r.x + wide, r.y, r.w - wide, r.h), self.look.text, Align::Left);
            }
            Spot::Row(i) => {
                let row = &page.rows[i];
                if i > 0 {
                    c.fill(Rect::new(r.x, r.y, r.w, 1.0), mix(self.look.panel, self.look.border, 0.9));
                }
                let wide = r.w - if row.does.is_some() { 124.0 * s } else { 0.0 };
                let mut lines = stage::wrap(c, small_font, &row.note, wide);
                if lines.len() > 2 {
                    let rest = lines.split_off(1).join(" ");
                    lines.push(rest);
                }
                let top = r.y + (r.h - 20.0 * s - lines.len() as f32 * 17.0 * s) / 2.0;
                c.text(name, row.name, Rect::new(r.x, top, wide, 20.0 * s), self.look.text, Align::Left);
                for (i, line) in lines.iter().enumerate() {
                    c.text(small_font, line, Rect::new(r.x, top + 20.0 * s + i as f32 * 17.0 * s, wide, 17.0 * s), if row.warns { self.look.warn } else { self.look.subtle }, Align::Left);
                }
            }
            Spot::Do(i) => {
                if let Some((_, text)) = page.rows[i].does {
                    self.button(c, r, None, text, hit, false, page.rows[i].off);
                }
            }
            _ => {}
        }
    }

    fn paint_ring(&self, c: &mut Canvas, page: &Device, card: Rect) {
        let s = self.scale;
        let (r, thick) = (RING * s, 19.0 * s);
        let grown = soft(self.motion.at(Thing::Grow, 1.0));
        let text = 172.0 * s;
        let x = card.x + ((card.w - 2.0 * r - 26.0 * s - text) / 2.0).max(16.0 * s) + r;
        let y = card.y + 34.0 * s + (card.h - 34.0 * s - 12.0 * s) / 2.0;
        let old = self.look.is_classic();
        let free = if old { rgb(255, 0, 255) } else { self.look.edge };
        if old {
            let mut to = 0.0;
            let parts: Vec<_> = page.room.iter().filter(|p| p.1 > 0 && page.all > 0).map(|p| {
                to += (p.1 as f64 / page.all as f64) as f32;
                (to, p.2)
            }).collect();
            self.cake(c, (x, y - 6.0 * s), r + 6.0 * s, &parts.into_iter().chain([(1.0, free)]).collect::<Vec<_>>());
        } else {
            c.arc((x, y), r, thick, 0.0, 1.0, free);
        }
        let mut at = 0.0;
        for (_, n, color) in page.room.iter().filter(|p| p.1 > 0 && page.all > 0 && !old) {
            let part = (*n as f64 / page.all as f64) as f32 * grown;
            c.arc((x, y), r, thick, at, (at + part).min(1.0), *color);
            at = (at + part).min(1.0);
        }
        if self.look.is_cyber() {
            // Sixty pieces instead of one ring.
            (0..60).for_each(|i| c.arc((x, y), r + 1.0, thick + 2.0, (i as f32 - 0.15) / 60.0, (i as f32 + 0.15) / 60.0, self.look.panel));
        }
        let middle = |y: f32, h: f32| Rect::new(x - r + thick, y, 2.0 * (r - thick), h);
        if page.all > 0 && !old {
            c.text(self.font(17.0, Weight::Semibold), &small(page.free), middle(y - 21.0 * s, 24.0 * s), self.look.text, Align::Centre);
            c.text(self.font(12.0, Weight::Regular), t("free\u{4}ring"), middle(y + 2.0 * s, 17.0 * s), self.look.subtle, Align::Centre);
        }
        let lines: Vec<_> = page.room.iter().filter(|p| p.1 > 0).map(|p| (p.0, p.1, p.2)).chain([(t("Free"), page.free, free), (t("In all"), page.all, self.look.panel)]).collect();
        let high = 23.0 * s;
        let left = x + r + 26.0 * s;
        let wide = text.min(card.right() - 16.0 * s - left);
        for (i, (what, n, color)) in lines.iter().enumerate() {
            let line = Rect::new(left, y + (i as f32 - lines.len() as f32 / 2.0) * high, wide, high);
            let half = 4.5 * s;
            if self.look.style != Style::Modern {
                let square = Rect::new(line.x, (line.y + line.h / 2.0 - half).round(), 2.0 * half, 2.0 * half);
                c.fill(square, *color);
                if old {
                    c.outline(square, 0.0, self.look.text);
                }
            } else { c.circle(line.x + 5.0 * s, line.y + line.h / 2.0, half, *color) }
            c.text(self.font(13.0, Weight::Regular), what, Rect::new(line.x + 18.0 * s, line.y, line.w, line.h), self.look.subtle, Align::Left);
            c.text(self.font(13.0, Weight::Semibold), &small(*n), line, self.look.text, Align::Right);
        }
    }
}

/// "Today, 14:03".
pub(super) fn when(unix: i64) -> String {
    say!("{}, {}", days::said(days::day(unix), days::day(days::now())), days::clock(unix))
}
