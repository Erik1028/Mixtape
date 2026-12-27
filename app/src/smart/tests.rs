use super::*;
use crate::change::{Change, Changing};
use crate::ipod;

const DAY: i64 = 86_400;
const NOW: i64 = 1_800_000_000;

fn rule(field: Field, is: How, value: &str) -> Rule {
    Rule { field, is, value: value.into() }
}

fn song(id: u32, title: &str, plays: u32, stars: u8, added: i64) -> Arc<Track> {
    let mut t = Track::named(title, "Előadó", "Lemez");
    (t.id, t.plays, t.stars, t.added) = (id, plays, stars, added);
    t.last = if plays > 0 { NOW - id as i64 * DAY } else { 0 };
    t.more = Some(Box::new(crate::library::More { genre: "Rock & Roll".into(), year: 1990 + id, bitrate: 128 * id, ..Default::default() }));
    Arc::new(t)
}

fn songs() -> Vec<Arc<Track>> {
    vec![song(1, "Béka", 3, 5, NOW - 40 * DAY), song(2, "alma", 0, 0, NOW - 3 * DAY), song(3, "Cica", 9, 4, NOW - 10 * DAY), song(4, "dió", 3, 4, 0)]
}

fn found(rules: &[Rule], all: bool) -> Vec<u32> {
    let smart = Smart { rules: rules.to_vec(), match_all: all, sort: Sort::Title, ..Smart::default() };
    let mut ids: Vec<u32> = smart.pick(&songs(), NOW, 1).iter().map(|t| t.id).collect();
    ids.sort_unstable();
    ids
}

#[test]
fn what_rules_mean() {
    use Field::*;
    let one = |field, is, value: &str| found(&[rule(field, is, value)], true);
    // Texts: upper and lower case are the same, accents are not.
    assert_eq!((one(Title, How::Contains, " IC "), one(Title, How::Is, "ALMA"), one(Title, How::StartsWith, "dI"), one(Title, How::Contains, "beka")), (vec![3], vec![2], vec![4], vec![]));
    assert_eq!((one(Title, How::IsNot, "alma"), one(Title, How::NotContains, "a"), one(Genre, How::Contains, "roll").len()), (vec![1, 3, 4], vec![4], 4));
    // Nothing asked keeps nobody out; "is nothing" finds those without.
    for is in [How::Contains, How::NotContains, How::StartsWith] {
        assert_eq!(one(Artist, is, "").len(), 4);
    }
    assert_eq!((one(Comment, How::Is, "").len(), one(Genre, How::Is, "").len()), (4, 0));
    // Numbers, and what is none.
    assert_eq!((one(PlayCount, How::AtLeast, "3"), one(PlayCount, How::More, "3"), one(PlayCount, How::AtMost, "3"), one(PlayCount, How::Less, "3")), (vec![1, 3, 4], vec![3], vec![1, 2, 4], vec![2]));
    assert_eq!((one(Year, How::Is, "1992"), one(Rating, How::IsNot, "4"), one(Bitrate, How::More, "255,5"), one(Year, How::AtLeast, "x"), one(Year, How::IsNot, "")), (vec![2], vec![1, 2], vec![2, 3, 4], vec![], vec![]));
    // Days: one that never was isn't in the last ones.
    assert_eq!((one(DateAdded, How::Within, "10"), one(DateAdded, How::NotWithin, "10"), one(LastPlayed, How::Within, "1"), one(LastPlayed, How::NotWithin, "1")), (vec![2, 3], vec![1, 4], vec![1], vec![2, 3, 4]));
    // What this version doesn't know.
    assert!(one(Year, How::Contains, "1992").is_empty() && one(Title, How::Unknown, "a").is_empty());

    let (a, b) = (rule(PlayCount, How::Is, "3"), rule(Rating, How::Is, "4"));
    assert_eq!((found(&[a.clone(), b.clone()], true), found(&[a, b], false), found(&[], true).len(), found(&[], false).len()), (vec![4], vec![1, 3, 4], 4, 4));
}

#[test]
fn their_order_and_their_limit() {
    let of = |sort: Sort, limit: u32| Smart { sort, limit, ..Smart::default() }.pick(&songs(), NOW, 7).iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!((of(Sort::Title, 0), of(Sort::Added, 0), of(Sort::MostPlayed, 0), of(Sort::LeastPlayed, 0)), (vec![2, 1, 3, 4], vec![2, 3, 1, 4], vec![3, 1, 4, 2], vec![2, 1, 4, 3]));
    assert_eq!((of(Sort::HighestRated, 0), of(Sort::RecentlyPlayed, 0), of(Sort::MostPlayed, 2), of(Sort::Artist, 9)), (vec![1, 3, 4, 2], vec![1, 3, 4, 2], vec![3, 1], vec![1, 2, 3, 4]));
    // By chance: the same number gives the same order, others give others.
    let many: Vec<_> = (0..200).map(|i| song(i, "x", 0, 0, 0)).collect();
    let by = |chance| Smart { sort: Sort::Random, limit: 20, ..Smart::default() }.pick(&many, NOW, chance).iter().map(|t| t.id).collect::<Vec<_>>();
    assert!(by(1) == by(1) && by(1) != by(2) && by(1).len() == 20 && by(1).iter().any(|i| *i > 100));
}

#[test]
fn what_they_say_of_themselves() {
    let two = Smart { match_all: true, rules: vec![rule(Field::Rating, How::AtLeast, "4"), rule(Field::DateAdded, How::Within, "30")], limit: 25, ..Smart::default() };
    assert_eq!(two.said(), "stars at least 4 and added in the last 30 days, 25 at most");
    let any = Smart { match_all: false, limit: 0, rules: vec![rule(Field::Artist, How::Contains, ""), rule(Field::Genre, How::Is, "Rock"), rule(Field::Title, How::IsNot, "")], ..Smart::default() };
    assert_eq!((any.said().as_str(), Smart::default().said().as_str()), ("genre is “Rock” or title isn't “”", "all songs"));
    assert!(Smart::usual().iter().all(|s| s.pid != 0 && s.rules.iter().all(Rule::is_good)) && Smart::usual()[0].pid != Smart::usual()[0].pid);
}

#[test]
fn they_are_taken_over_and_kept() {
    let folder = std::env::temp_dir().join(format!("mixtape-smart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let (file, other) = (folder.join("smart.json"), folder.join("settings.json"));
    let theirs = r#"{"Volume":0.5,"SmartPlaylists":[
        {"PersistentId":17293822569102704640,"Name":"Kedvencek","MatchAll":false,"Rules":[{"Field":"Rating","Op":"atleast","Value":"4"},{"Field":"LastPlayed","Op":"notwithin","Value":"30"}],"Limit":25,"LimitSort":"MostPlayed"},
        {"PersistentId":5,"Name":"Jövő","MatchAll":true,"Rules":[{"Field":"Mood","Op":"sounds","Value":"x"}],"Limit":0,"LimitSort":"Mood"},
        {"PersistentId":0,"Name":"Sehol"}]}"#;
    std::fs::write(&other, format!("\u{feff}{theirs}")).unwrap();
    let mut smarts = Smarts::load(&folder, &other);
    assert_eq!(smarts.all.len(), 2);
    let first = smarts.of(17293822569102704640).unwrap().clone();
    assert_eq!(first, Smart { pid: 17293822569102704640, name: "Kedvencek".into(), match_all: false, rules: vec![rule(Field::Rating, How::AtLeast, "4"), rule(Field::LastPlayed, How::NotWithin, "30")], limit: 25, sort: Sort::MostPlayed });
    let later = smarts.of(5).unwrap();
    assert_eq!((later.rules[0].field, later.rules[0].is, later.sort), (Field::Artist, How::Unknown, Sort::Added));

    // Changed here: theirs doesn't come back over it, and what is new there comes.
    assert!(smarts.keep(Smart { limit: 10, ..first.clone() }) && smarts.rename(first.pid, "Legjobbak") && smarts.rename(1, "x"));
    std::fs::write(&other, theirs.replace(r#""PersistentId":0"#, r#""PersistentId":6"#)).unwrap();
    let mut smarts = Smarts::load(&folder, &other);
    let now = smarts.of(first.pid).unwrap();
    assert_eq!((smarts.all.len(), now.limit, now.name.as_str()), (3, 10, "Legjobbak"));
    assert!(smarts.forget(6) && smarts.forget(6) && smarts.of(6).is_none());
    assert_eq!(Smarts::load(&folder, Path::new("")).all.len(), 2);
    // Not a list of rules: it is put aside.
    std::fs::write(&file, "nothing").unwrap();
    assert!(Smarts::load(&folder, Path::new("")).all.is_empty() && folder.join("smart.damaged.json").is_file());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn an_ipod_gets_them() {
    let root = std::env::temp_dir().join(format!("mixtape-smart-ipod-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for f in ["iPod_Control/iTunes", "iPod_Control/Device", "iPod_Control/Music/F00"] {
        std::fs::create_dir_all(root.join(f)).unwrap();
    }
    std::fs::write(root.join("iPod_Control/Device/SysInfo"), "ModelNumStr: M9807\n").unwrap();
    let list = root.join("iPod_Control/iTunes/iTunesDB");
    std::fs::write(&list, mixtape_core::sample::database(6)).unwrap();
    let look = || ipod::look(&root, &root).unwrap();
    let apply = |change: Change, smarts: &[Smart]| {
        let (tell, told) = std::sync::mpsc::channel();
        drop(Changing::start(root.clone(), change, smarts.to_vec(), root.clone(), move |done| tell.send(done).unwrap()));
        told.recv().unwrap()
    };
    let titles = |pid: u64| look().playlists.iter().find(|p| p.pid == pid).map(|p| p.songs.iter().map(|t| t.title.clone()).collect::<Vec<_>>());
    let stars = Smart::new("Csillagos", rule(Field::Rating, How::AtLeast, "4"), Sort::Title, 0);
    let chance = Smart { sort: Sort::Random, rules: vec![], limit: 3, ..Smart::new("Bármi", Rule::default(), Sort::Random, 3) };
    assert_eq!(apply(Change::Smart(stars.clone()), &[]).unwrap(), "“Csillagos” was made");
    assert_eq!(apply(Change::Smart(chance.clone()), std::slice::from_ref(&stars)).unwrap(), "“Bármi” was made, with 3 songs");
    let drawn = titles(chance.pid).unwrap();
    assert_eq!((titles(stars.pid).unwrap().len(), drawn.len()), (0, 3));

    // Something else is changed: those that go by rules go along, those by chance stay as they are.
    let all = [stars.clone(), chance.clone()];
    let songs = look().songs;
    let given = Change::Edit(songs[3..5].to_vec(), crate::change::Edit { stars: Some(5), ..Default::default() });
    assert_eq!(apply(given, &all).unwrap(), "2 songs were changed");
    assert_eq!((titles(stars.pid).unwrap(), titles(chance.pid).unwrap()), (vec!["Song 4".to_string(), "Song 5".into()], drawn));
    assert_eq!(apply(Change::Refresh(stars.clone()), &all).unwrap(), "“Csillagos” is up to date, with 2 songs");
    apply(Change::DeleteSongs(songs[3..4].to_vec()), &all).unwrap();
    assert_eq!(titles(stars.pid).unwrap(), ["Song 5"]);

    // Other rules and another name; the old ones are not to win.
    let other = Smart { name: "Az eleje".into(), rules: vec![rule(Field::Title, How::IsNot, "Song 5")], limit: 2, ..stars.clone() };
    assert_eq!(apply(Change::Smart(other.clone()), &[]).unwrap(), "“Az eleje” has 2 songs now");
    assert_eq!((titles(stars.pid).unwrap(), look().playlists[0].name.as_str()), (vec!["Song 1".to_string(), "Song 2".into()], "Az eleje"));
    // Nothing new: the list isn't written.
    let before = std::fs::read(&list).unwrap();
    assert_eq!(apply(Change::Refresh(other.clone()), &[]).unwrap(), "“Az eleje” is up to date, with 2 songs");
    assert!(std::fs::read(&list).unwrap() == before);
    apply(Change::Delete((other.pid, other.name.clone())), std::slice::from_ref(&other)).unwrap();
    assert!(apply(Change::Refresh(other.clone()), &[]).unwrap_err().contains("isn't there any more") && titles(other.pid).is_none());
    // The master isn't one that rules may fill.
    let master = Smart { pid: 0x90, ..other };
    assert!(apply(Change::Smart(master), &[]).is_err());
    assert_eq!(look().songs.len(), 5);
    std::fs::remove_dir_all(&root).unwrap();
}
