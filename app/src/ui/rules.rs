//! The rules of a smart playlist, asked in the middle of the window. It is a dialog as the others; its lines are the
//! name, what the rules compare with, and how many songs at most.

use super::dialog::{Dialog, Line, Spots, What};
use super::menu::{Menu, Pick};
use super::*;
use crate::words::hungarian;
use crate::smart::{Field, Kind, Rule, Smart, Sort};

const WIDE: f32 = 610.0;
const HIGH: f32 = 36.0;
/// More would only be a trap.
const MOST: usize = 20;

pub(super) struct Rules {
    /// Its name, the values and the limit are in the lines.
    smart: Smart,
    /// As it was; None for a new one.
    was: Option<Smart>,
    /// Those that they are for.
    songs: Vec<Arc<Track>>,
    /// So many of them go by these rules.
    counted: Option<(Smart, usize)>,
    /// The first rule that is seen, if there are more than fit.
    first: usize,
}

#[derive(Default)]
pub(super) struct RuleSpots {
    all_or_any: Rect,
    add: Rect,
    /// What is asked of the songs, how, and away with it. Those that aren't seen have no size.
    rows: Vec<[Rect; 3]>,
    list: Rect,
    sort: Rect,
    most: Rect,
}

fn line(value: &str, kind: Kind, field: Field) -> Line {
    let most = match (kind, field) {
        (Kind::Text, _) => 255,
        (Kind::Stars, _) => 1,
        (_, Field::Year) => 4,
        _ => 5,
    };
    Line::with("", value, most, kind != Kind::Text)
}

/// What a rule about this begins with.
fn usual(field: Field) -> &'static str {
    match field {
        Field::Rating => "4",
        Field::PlayCount => "1",
        Field::Year => "2000",
        Field::Bitrate => "256",
        Field::DateAdded | Field::LastPlayed => "30",
        _ => "",
    }
}

impl Rules {
    fn lines(&self) -> Vec<Line> {
        let limit = if self.smart.limit == 0 { String::new() } else { self.smart.limit.to_string() };
        let values = self.smart.rules.iter().map(|r| line(&r.value, r.field.kind(), r.field));
        std::iter::once(Line::with("Name", &self.smart.name, 255, false)).chain(values).chain([Line::with("", &limit, 5, true)]).collect()
    }

    /// With what stands in the lines now.
    pub fn now(&self, lines: &[Line]) -> Smart {
        let text = |i: usize| lines.get(i).map(|l| l.field.text().trim().to_string()).unwrap_or_default();
        let rules = self.smart.rules.iter().enumerate().map(|(i, r)| Rule { value: text(i + 1), ..r.clone() }).collect();
        Smart { name: text(0), rules, limit: text(self.smart.rules.len() + 1).parse().unwrap_or(0), ..self.smart.clone() }
    }

    /// None if all is as it was.
    pub fn change(&self, lines: &[Line]) -> Option<Change> {
        let now = self.now(lines);
        (self.was.as_ref() != Some(&now)).then_some(Change::Smart(now))
    }
}

impl Dialog {
    fn of_rules(place: Place, smart: Smart, songs: Vec<Arc<Track>>, is_new: bool) -> Dialog {
        let rules = Rules { was: (!is_new).then(|| smart.clone()), smart, songs, counted: None, first: 0 };
        let (title, button) = if is_new { (t("New smart playlist"), t("Create")) } else { (t("Rules of a smart playlist"), t("Save")) };
        let mut dialog = Dialog::new(place, What::Smart, title, button);
        dialog.note = t("Its songs are chosen anew each time something is written to the iPod.").into();
        dialog.lines = rules.lines();
        dialog.rules = Some(Box::new(rules));
        dialog
    }

    /// How many songs go by the rules, counted again only when they are others.
    fn count_songs(&mut self) -> usize {
        let Some(rules) = &mut self.rules else { return 0 };
        let now = rules.now(&self.lines);
        if rules.counted.as_ref().is_none_or(|(of, _)| of.rules != now.rules || of.match_all != now.match_all) {
            let time = crate::days::now();
            let n = rules.songs.iter().filter(|t| now.meets(t, time)).count();
            rules.counted = Some((now, n));
        }
        rules.counted.as_ref().map_or(0, |c| c.1)
    }

    /// After the rules have changed: their lines, with the caret in that one.
    fn new_lines(&mut self, smart: Smart, focus: usize) {
        let Some(rules) = &mut self.rules else { return };
        rules.smart = smart;
        self.lines = rules.lines();
        self.lines.iter_mut().for_each(|l| l.field.none());
        self.focus = focus.min(self.lines.len() - 1);
        self.lines[self.focus].field.all();
    }
}

impl Ui {
    /// The rules of a playlist of that iPod.
    pub(super) fn smart(&self, place: &Place, pid: u64) -> Option<&Smart> {
        place.as_ref()?;
        self.smarts.iter().find(|s| s.pid == pid && pid != 0)
    }

    /// Of the one that is shown.
    pub(super) fn smart_here(&self) -> Option<&Smart> {
        let View::Playlist(key) = &self.view else { return None };
        self.smart(&self.place(), self.list(key)?.pid)
    }

    /// Songs can be put into this list, taken out of it and moved in it.
    pub(super) fn is_free(&self, place: &Place, list: &List) -> bool {
        !list.fixed && self.smart(place, list.pid).is_none()
    }

    /// What can be new here: a playlist, one with rules, or one of those that are often wanted.
    pub(super) fn menu_of_new(&mut self, at: (f32, f32)) {
        let mut menu = Menu::at(at);
        menu.add(Pick::NewList, t("New playlist…"), true);
        menu.add(Pick::NewSmart, t("New smart playlist…"), true);
        menu.group(|m| {
            for (i, usual) in Smart::usual().iter().enumerate() {
                m.add(Pick::Usual(i), usual.name.clone(), self.lists().iter().all(|l| !is_same(&l.name, &usual.name)));
            }
        });
        self.menu = Some(menu);
    }

    pub(super) fn usual_list(&mut self, i: usize, acts: &mut Vec<Act>) {
        let (place, smart) = (self.place(), Smart::usual()[i].clone());
        if place.is_some() && self.may_change(&place) {
            acts.push(Act::Change(place, Change::Smart(smart)));
        }
    }

    /// Those of the one that is shown.
    pub fn edit_rules(&mut self) {
        self.ask_rules(self.smart_here().map(|s| s.pid));
    }

    pub(super) fn ask_rules(&mut self, pid: Option<u64>) {
        let place = self.place();
        let Some(songs) = self.ipod().map(|i| i.songs.clone()) else { return };
        let known = pid.and_then(|pid| self.smart(&place, pid)).cloned();
        if (pid.is_some() && known.is_none()) || !self.may_change(&place) {
            return;
        }
        let is_new = known.is_none();
        let smart = known.unwrap_or_else(|| Smart::new("", Rule::default(), Sort::Artist, 0));
        // The iPod may have been given another name for it elsewhere.
        let name = pid.and_then(|pid| self.lists().iter().find(|l| l.pid == pid)).map(|l| l.name.clone());
        self.dialog = Some(Dialog::of_rules(place, Smart { name: name.unwrap_or_default(), ..smart }, songs, is_new));
    }

    pub(super) fn refresh_list(&mut self, pid: u64, acts: &mut Vec<Act>) {
        let place = self.place();
        if let Some(smart) = self.smart(&place, pid).cloned() && self.may_change(&place) {
            acts.push(Act::Change(place, Change::Refresh(smart)));
        }
    }

    // ---- where things are ----

    /// So many rules are seen at the same time.
    fn fit(&self) -> usize {
        ((self.size.1 / self.scale - 24.0 - 268.0) / HIGH).max(1.0) as usize
    }

    pub(super) fn rule_spots(&self, rules: &Rules) -> Spots {
        let s = |v: f32| (v * self.scale).round();
        let n = rules.smart.rules.len();
        let seen = n.clamp(1, self.fit());
        let first = rules.first.min(n - seen.min(n));
        let (w, h) = (s(WIDE), s(268.0) + s(HIGH) * seen as f32);
        let all = Rect::new(((self.size.0 - w) / 2.0).round(), ((self.size.1 - h) / 2.0).round(), w, h);
        let (left, right, high, beside) = (all.x + s(20.0), all.right() - s(20.0), s(30.0), s(84.0));
        let name = Rect::new(left, all.y + s(78.0), beside, high);
        let second = name.bottom() + s(8.0);
        let list = Rect::new(left, second + s(HIGH) + s(4.0), right - left, s(HIGH) * seen as f32);
        let row = |i: usize| (first..first + seen).contains(&i).then(|| list.y + (i - first) as f32 * s(HIGH));
        let part = |i: usize, x: f32, w: f32| row(i).map_or(Rect::default(), |y| Rect::new(list.x + s(x), y, s(w), high));
        let third = list.bottom() + s(8.0);
        let limit = Rect::new(left + beside + s(202.0 + either(64.0, 74.0)), third, s(64.0), high);
        let values = (0..n).map(|i| (part(i, 0.0, 0.0), part(i, 308.0, 152.0)));
        let lines = std::iter::once((name, Rect::new(name.right(), name.y, right - name.right(), high))).chain(values).chain([(Rect::default(), limit)]).collect();
        let bottom = all.bottom() - s(16.0) - s(32.0);
        let go = Rect::new(right - s(110.0), bottom, s(110.0), s(32.0));
        let more = RuleSpots {
            all_or_any: Rect::new(left + beside, second, s(190.0), high),
            add: Rect::new(right - s(112.0), second, s(112.0), high),
            rows: (0..n).map(|i| [part(i, 0.0, 140.0), part(i, 148.0, 152.0), part(i, 540.0, 30.0)]).collect(),
            list,
            sort: Rect::new(left + beside, third, s(190.0), high),
            most: Rect::new(limit.x - s(either(60.0, 70.0)), third, s(either(60.0, 70.0)), high),
        };
        Spots { all, lines, stars: None, cancel: Rect::new(go.x - s(10.0) - s(96.0), bottom, s(96.0), s(32.0)), go, other: None, rules: Some(more), choices: None, pad: None }
    }

    pub(super) fn rule_hit(&self, at: &RuleSpots, p: (f32, f32)) -> Option<Hit> {
        let row = |part: usize| at.rows.iter().position(|r| r[part].has(p)).map(|i| i as u8);
        match () {
            () if at.all_or_any.has(p) => Some(Hit::AllOrAny),
            () if at.add.has(p) => Some(Hit::RuleAdd),
            () if at.sort.has(p) => Some(Hit::RuleSort),
            () => row(0).map(Hit::RuleField).or(row(1).map(Hit::RuleIs)).or(row(2).map(Hit::RuleOut)),
        }
    }

    // ---- the mouse ----

    pub(super) fn click_rules(&mut self, hit: Hit) {
        let Some(mut d) = self.dialog.take() else { return };
        if let Some(rules) = &d.rules {
            let (at, mut now, focus) = (self.rule_spots(rules).rules.unwrap_or_default(), rules.now(&d.lines), d.focus);
            let mut menu = None;
            let mut open = |under: Rect, items: Vec<(Pick, &str, bool)>| {
                let mut m = Menu::at((under.x, under.bottom() + 4.0 * self.scale));
                m.wide = under.w / self.scale;
                items.into_iter().for_each(|(pick, text, now)| m.choice(pick, text, now));
                menu = Some(m);
            };
            match hit {
                Hit::AllOrAny => open(at.all_or_any, vec![(Pick::AllOrAny(true), t(ALL), now.match_all), (Pick::AllOrAny(false), t(ANY), !now.match_all)]),
                Hit::RuleSort => open(at.sort, Sort::ALL.iter().map(|(sort, name)| (Pick::Sort(*sort), t(name), *sort == now.sort)).collect()),
                Hit::RuleField(i) => open(at.rows[i as usize][0], Field::ALL.iter().map(|(f, name)| (Pick::Field(i, *f), t(name), *f == now.rules[i as usize].field)).collect()),
                Hit::RuleIs(i) => open(at.rows[i as usize][1], now.rules[i as usize].field.kind().all().iter().map(|(is, name)| (Pick::Is(i, *is), t(name), *is == now.rules[i as usize].is)).collect()),
                Hit::RuleAdd if now.rules.len() < MOST => {
                    now.rules.push(Rule::default());
                    let n = now.rules.len();
                    d.new_lines(now, n);
                }
                Hit::RuleOut(i) => {
                    now.rules.remove(i as usize);
                    // The caret stays where it was, if that is still there.
                    let i = i as usize + 1;
                    d.new_lines(now, if focus > i { focus - 1 } else if focus == i { 0 } else { focus });
                }
                _ => {}
            }
            self.menu = menu;
        }
        self.dialog = Some(d);
        self.see_rule();
    }

    /// Something of a menu in the dialog.
    pub(super) fn picked_rule(&mut self, pick: Pick) {
        let Some(d) = &mut self.dialog else { return };
        let Some(mut now) = d.rules.as_ref().map(|r| r.now(&d.lines)) else { return };
        let mut focus = d.focus;
        match pick {
            Pick::AllOrAny(all) => now.match_all = all,
            Pick::Sort(sort) => now.sort = sort,
            Pick::Is(i, is) => {
                now.rules[i as usize].is = is;
                focus = i as usize + 1;
            }
            Pick::Field(i, field) => {
                let rule = &mut now.rules[i as usize];
                let (was, kind) = (rule.field, field.kind());
                rule.field = field;
                if was.kind() != kind {
                    rule.is = kind.all()[0].0;
                }
                if field != was && (kind != Kind::Text || was.kind() != Kind::Text) {
                    rule.value = usual(field).into();
                }
                focus = i as usize + 1;
            }
            _ => return,
        }
        d.new_lines(now, focus);
        self.see_rule();
    }

    /// The one that is written to comes to be seen.
    pub(super) fn see_rule(&mut self) {
        let fit = self.fit();
        if let Some(d) = &mut self.dialog && let Some(rules) = &mut d.rules {
            let n = rules.smart.rules.len();
            if let Some(i) = d.focus.checked_sub(1).filter(|i| *i < n) {
                rules.first = rules.first.clamp((i + 1).saturating_sub(fit), i);
            }
            rules.first = rules.first.min(n.saturating_sub(fit));
        }
    }

    /// Up is positive.
    pub(super) fn scroll_rules(&mut self, steps: f32) {
        let fit = self.fit();
        if let Some(rules) = self.dialog.as_mut().and_then(|d| d.rules.as_mut()) {
            let last = rules.smart.rules.len().saturating_sub(fit);
            rules.first = if steps > 0.0 { rules.first.saturating_sub(1) } else { (rules.first + 1).min(last) };
        }
        self.hover = self.hit(self.mouse);
    }

    // ---- the look ----

    pub(super) fn paint_rules(&self, c: &mut Canvas, d: &mut Dialog, at: &Spots) {
        let n = d.count_songs();
        let (Some(rules), Some(more)) = (&d.rules, &at.rules) else { return };
        let (s, small, now) = (self.scale, self.font(13.5, Weight::Regular), rules.now(&d.lines));
        let left = at.lines[0].0;
        let beside = |r: Rect, name: &str, c: &mut Canvas| {
            c.text(small, name, Rect::new(left.x, r.y, left.w, r.h), self.look.subtle, Align::Left);
        };
        beside(more.all_or_any, t("Must meet"), c);
        self.drop_button(c, more.all_or_any, t(if now.match_all { ALL } else { ANY }), Hit::AllOrAny);
        self.button(c, more.add, Some(Icon::Plus), t("Add rule"), Hit::RuleAdd, false, now.rules.len() >= MOST);
        if now.rules.is_empty() {
            c.text(small, t("No rules: all songs"), more.list, self.look.faint, Align::Left);
        }
        for (i, (rule, row)) in now.rules.iter().zip(&more.rows).enumerate().filter(|(_, (_, r))| r[0].w > 0.0) {
            self.drop_button(c, row[0], rule.field.name(), Hit::RuleField(i as u8));
            self.drop_button(c, row[1], rule.word(), Hit::RuleIs(i as u8));
            let value = at.lines[i + 1].1;
            if !rule.is_good() {
                c.outline(value.inset(-1.5 * s, -1.5 * s), 8.0 * s, self.look.warn);
            }
            let unit = match rule.field {
                Field::Rating => t("stars"),
                Field::Bitrate => t("kbit/s"),
                Field::DateAdded | Field::LastPlayed => t("days"),
                _ => "",
            };
            c.text(small, unit, Rect::new(value.right() + 8.0 * s, value.y, 68.0 * s, value.h), self.look.subtle, Align::Left);
            self.icon_button(c, row[2], Icon::Close, Hit::RuleOut(i as u8), false);
        }
        let (all, seen) = (now.rules.len() as f32, self.fit() as f32);
        if all > seen {
            let bar = Rect::new(more.list.right() + 6.0 * s, more.list.y + more.list.h * rules.first as f32 / all, 4.0 * s, more.list.h * seen / all);
            c.round(bar, 2.0 * s, self.look.thumb);
        }
        beside(more.sort, t("In order of"), c);
        self.drop_button(c, more.sort, now.sort.name(), Hit::RuleSort);
        c.text(small, t("At most"), more.most, self.look.subtle, Align::Left);
        let limit = at.lines[at.lines.len() - 1].1;
        c.text(small, t("songs"), Rect::new(limit.right() + 8.0 * s, limit.y, 60.0 * s, limit.h), self.look.subtle, Align::Left);
        let most = now.limit as usize;
        let said = match n {
            0 => t("No song goes by these rules now").to_string(),
            n if most > 0 && n > most => say!("{} of {}", most, count(n, "song")),
            n => count(n, "song"),
        };
        c.text(self.font(13.5, Weight::Semibold), &said, Rect::new(left.x, at.go.y, at.cancel.x - left.x - 10.0 * s, at.go.h), if n == 0 { self.look.warn } else { self.look.bright }, Align::Left);
    }

    /// One of several can be chosen in the menu under it.
    fn drop_button(&self, c: &mut Canvas, r: Rect, text: &str, hit: Hit) {
        let s = self.scale;
        if self.look.is_classic() {
            let at = self.plate_of(c, r, self.pressed == hit, false, false);
            c.sign(Icon::Unfold, Rect::new(at.right() - 24.0 * s, at.y, 16.0 * s, at.h), 10.0 * s, self.look.text);
            c.text(self.font(13.5, Weight::Regular), text, Rect::new(at.x + 10.0 * s, at.y, at.w - 34.0 * s, at.h), self.look.text, Align::Left);
            return;
        }
        c.round(r, 7.0 * s, if self.look.is_cyber() { mix(self.look.field, self.look.hover, self.warm(hit)) } else { self.look.border });
        c.outline(r, 7.0 * s, self.look.frame);
        c.text(self.font(13.5, Weight::Regular), text, Rect::new(r.x + 10.0 * s, r.y, r.w - 32.0 * s, r.h), self.look.text, Align::Left);
        c.icon(Icon::Unfold, Rect::new(r.right() - 24.0 * s, r.y, 16.0 * s, r.h), 10.0 * s, self.look.subtle);
    }
}

/// The same name, or what it is in the other language.
fn is_same(a: &str, b: &str) -> bool {
    a == b || hungarian(a) == Some(b) || hungarian(b) == Some(a)
}

const ALL: &str = "all of these rules";
const ANY: &str = "any of these rules";

#[cfg(test)]
mod tests;
