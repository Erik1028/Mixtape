//! Days as people here count them: in this computer's own time.
#![allow(unsafe_code)]

use crate::words::{is_hungarian, t};

/// Seconds since 1970, everywhere the same.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Year, month and day of the how manyth day since 1970.
pub fn date(day: i64) -> (i64, u32, u32) {
    let z = day + 719_468;
    let (era, of_era) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let m = (5 * of_year + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (year + era * 400 + (month <= 2) as i64, month as u32, (of_year - (153 * m + 2) / 5 + 1) as u32)
}

/// The other way.
pub fn number(year: i64, month: u32, day: u32) -> i64 {
    let y = year - (month <= 2) as i64;
    let (era, of_era) = (y.div_euclid(400), y.rem_euclid(400));
    let of_year = (153 * ((month as i64 + 9) % 12) + 2) / 5 + day as i64 - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// How many seconds the clock here is ahead at that time.
#[cfg(windows)]
fn ahead(unix: i64) -> i64 {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
    let (year, month, day) = date(unix.div_euclid(86_400));
    if !(1601..30_000).contains(&year) {
        return 0;
    }
    let s = unix.rem_euclid(86_400);
    let there = SYSTEMTIME { wYear: year as u16, wMonth: month as u16, wDay: day as u16, wHour: (s / 3600) as u16, wMinute: (s / 60 % 60) as u16, wSecond: (s % 60) as u16, ..Default::default() };
    let mut here = SYSTEMTIME::default();
    // SAFETY: it reads one time and writes another, and both are there.
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &there, &mut here) }.is_err() {
        return 0;
    }
    number(here.wYear as i64, here.wMonth as u32, here.wDay as u32) * 86_400 + here.wHour as i64 * 3600 + here.wMinute as i64 * 60 + here.wSecond as i64 - unix
}

#[cfg(not(windows))]
fn ahead(unix: i64) -> i64 {
    // SAFETY: zeros are a good value for it, and both outlive the call that writes it.
    unsafe {
        let mut here: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&unix, &mut here).is_null() { 0 } else { here.tm_gmtoff }
    }
}

/// The how manyth day since 1970 it is here at that time.
pub fn day(unix: i64) -> i64 {
    (unix + ahead(unix)).div_euclid(86_400)
}

/// The other way: so many seconds into that day, by the clock here.
pub fn unix(day: i64, seconds: i64) -> i64 {
    let here = day * 86_400 + seconds;
    // How far it is ahead may be another one on the other side of the night when the clocks change.
    here - ahead(here - ahead(here))
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_HU: [&str; 12] = ["jan.", "febr.", "márc.", "ápr.", "máj.", "jún.", "júl.", "aug.", "szept.", "okt.", "nov.", "dec."];

/// "Today", "Yesterday", "Dec 24", or with its year if that is another one.
pub fn said(day: i64, today: i64) -> String {
    let ((year, month, of_month), this) = (date(day), date(today).0);
    match today - day {
        0 => t("Today").into(),
        1 => t("Yesterday").into(),
        _ if is_hungarian() && year == this => format!("{} {of_month}.", MONTHS_HU[month as usize - 1]),
        _ if is_hungarian() => format!("{year}. {} {of_month}.", MONTHS_HU[month as usize - 1]),
        _ if year == this => format!("{} {of_month}", MONTHS[month as usize - 1]),
        _ => format!("{} {of_month}, {year}", MONTHS[month as usize - 1]),
    }
}

/// The clock at that time: "18:30".
pub fn clock(unix: i64) -> String {
    let s = (unix + ahead(unix)).rem_euclid(86_400);
    format!("{}:{:02}", s / 3600, s / 60 % 60)
}

/// "2026-12-24T18:30:01.123+01:00" and the like; without what is after the seconds it is the time here.
pub fn read(text: &str) -> Option<i64> {
    let (date, time) = text.trim().split_once(['T', ' '])?;
    let parts = |s: &str, by: char| s.split(by).map(|n| n.parse::<i64>().ok()).collect::<Option<Vec<_>>>();
    let [year, month @ 1..=12, day @ 1..=31] = parts(date, '-')?[..] else { return None };
    let (clock, zone) = match time.find(['Z', '+', '-']) {
        Some(i) => (&time[..i], Some(&time[i..])),
        None => (time, None),
    };
    let [h @ 0..24, m @ 0..60, s @ 0..=60] = parts(clock.split('.').next()?, ':')?[..] else { return None };
    let there = number(year, month as u32, day as u32) * 86_400 + h * 3600 + m * 60 + s;
    Some(match zone {
        None => there - ahead(there),
        Some("Z") => there,
        Some(zone) => {
            let [h, m] = parts(&zone[1..], ':')?[..] else { return None };
            let ahead = h * 3600 + m * 60;
            if zone.starts_with('-') { there + ahead } else { there - ahead }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_dates() {
        assert_eq!((date(0), date(-1), date(11_016), date(20_814)), ((1970, 1, 1), (1969, 12, 31), (2000, 2, 29), (2026, 12, 27)));
        assert!((-800_000..800_000).step_by(37).all(|d| { let (y, m, n) = date(d); number(y, m, n) == d }));
        assert_eq!((said(20_814, 20_814), said(20_813, 20_814), said(20_811, 20_814), said(20_000, 20_814), said(20_815, 20_814)), ("Today".into(), "Yesterday".into(), "Dec 24".into(), "Oct 4, 2024".into(), "Dec 28".into()));
    }

    #[test]
    fn times_as_the_other_mixtape_writes_them() {
        let noon = 20_811 * 86_400 + 12 * 3600;
        assert_eq!((read("2026-12-24T12:00:00Z"), read("2026-12-24T13:00:00.1234567+01:00"), read("2026-12-24T07:30:00-04:30")), (Some(noon), Some(noon), Some(noon)));
        assert_eq!(read("2026-12-24T12:00:00").map(|t| t + ahead(t)), Some(noon));
        assert!(["", "2026-12-24", "2026-13-24T12:00:00", "x-12-24T12:00:00", "2026-12-24T12:00", "2026-12-24T12:00:00+1"].iter().all(|t| read(t).is_none()));
        // In any zone midday is on the same day as ten minutes later.
        assert_eq!(day(noon), day(noon + 600));
        assert_eq!(read(&format!("2026-12-24T{}:07", clock(noon + 240))), Some(noon + 247));
        assert!((ahead(noon) % 900 == 0) && ahead(noon).abs() <= 14 * 3600 && now() > noon);
    }
}
