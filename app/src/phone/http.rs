//! The little of HTTP that is needed: what a request says, and how an answer begins.

use crate::days;
use std::net::Ipv6Addr;
use std::path::Path;

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    /// The names are small letters.
    lines: Vec<(String, String)>,
    is_new: bool,
    pub body: Vec<u8>,
}

impl Request {
    /// From all that is before the empty line.
    pub fn read(head: &[u8]) -> Option<Request> {
        let text: String = head.iter().map(|b| *b as char).collect();
        let mut lines = text.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let (method, target, version) = (first.next()?, first.next()?, first.next()?);
        if method.is_empty() || first.next().is_some() || !["HTTP/1.1", "HTTP/1.0"].contains(&version) {
            return None;
        }
        // It may be the whole address.
        let target = match ["http://", "https://"].iter().find_map(|s| target.get(..s.len()).filter(|t| t.eq_ignore_ascii_case(s)).map(|_| &target[s.len()..])) {
            Some(rest) => rest.find('/').map_or("/", |i| &rest[i..]),
            None => target,
        };
        if !target.starts_with('/') {
            return None;
        }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let mut r = Request { method: method.into(), path: path.into(), query: query.into(), is_new: version == "HTTP/1.1", ..Request::default() };
        for line in lines {
            let (name, value) = line.split_once(':').filter(|(n, _)| !n.is_empty())?;
            let (name, value) = (name.trim().to_ascii_lowercase(), value.trim());
            match r.lines.iter_mut().find(|l| l.0 == name) {
                Some((_, all)) => *all += &format!(", {value}"),
                None => r.lines.push((name, value.into())),
            }
        }
        Some(r)
    }

    pub fn of(&self, name: &str) -> Option<&str> {
        self.lines.iter().find(|l| l.0 == name).map(|l| &l.1[..])
    }

    /// Another request may follow.
    pub fn keeps(&self) -> bool {
        let says = |what: &str| self.of("connection").is_some_and(|c| c.split(',').any(|t| t.trim().eq_ignore_ascii_case(what)));
        if self.is_new { !says("close") } else { says("keep-alive") }
    }

    pub fn takes_gzip(&self) -> bool {
        let mut any = false;
        for one in self.of("accept-encoding").unwrap_or_default().split(',') {
            let mut parts = one.split(';').map(|p| p.trim().replace(' ', "").to_ascii_lowercase());
            let name = parts.next().unwrap_or_default();
            let never = parts.any(|p| p.strip_prefix("q=").is_some_and(|q| q.parse() == Ok(0.0f32)));
            match &name[..] {
                "gzip" | "x-gzip" => return !never,
                "*" => any = !never,
                _ => {}
            }
        }
        any
    }
}

/// Whether the name that was asked for can only be this computer: a number, localhost, or its own name. None at all is
/// good, too: a browser always says one.
pub fn is_us(host: Option<&str>) -> bool {
    let Some(host) = host.map(str::trim) else { return true };
    let is_port = |s: &str| s.is_empty() || s.strip_prefix(':').is_some_and(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
    if let Some(rest) = host.strip_prefix('[') {
        return rest.split_once(']').is_some_and(|(name, port)| is_port(port) && name.parse::<Ipv6Addr>().is_ok());
    }
    let (name, port) = host.split_at(host.find(':').unwrap_or(host.len()));
    let me = super::door::name();
    let is_name = name.eq_ignore_ascii_case("localhost") || !me.is_empty() && (name.eq_ignore_ascii_case(&me) || name.eq_ignore_ascii_case(&format!("{me}.local")));
    is_port(port) && (is_name || name.split('.').count() == 4 && name.split('.').all(|p| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u8>().is_ok()))
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        421 => "Misdirected Request",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

pub fn head(status: u16, kind: &str, long: u64, keep: bool, more: &[(&'static str, String)]) -> Vec<u8> {
    let mut all = format!("HTTP/1.1 {status} {}\r\nServer: Mixtape\r\nContent-Type: {kind}\r\nContent-Length: {long}\r\nConnection: {}\r\n", reason(status), if keep { "keep-alive" } else { "close" });
    more.iter().for_each(|(name, what)| all += &format!("{name}: {what}\r\n"));
    (all + "\r\n").into_bytes()
}

/// What of a file is wanted: from the first byte to before the last.
#[derive(Debug, PartialEq)]
pub enum Span {
    All,
    Part(u64, u64),
    Bad,
}

impl Span {
    /// "bytes=5-", "bytes=5-9" or "bytes=-5", the last five. Anything else is ignored, as HTTP allows it.
    pub fn read(range: Option<&str>, long: u64) -> Span {
        let number = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<u64>().ok()).flatten();
        let parts = range.map(str::trim).and_then(|r| r.split_once('=')).filter(|(unit, r)| unit.eq_ignore_ascii_case("bytes") && !r.contains(',')).and_then(|(_, r)| r.split_once('-'));
        let Some((from, to)) = parts.map(|(a, b)| (a.trim(), b.trim())) else { return Span::All };
        match (number(from), number(to)) {
            _ if from.is_empty() => match number(to) {
                None => Span::All,
                Some(0) => Span::Bad,
                Some(_) if long == 0 => Span::Bad,
                Some(last) => Span::Part(long.saturating_sub(last), long),
            },
            (Some(from), Some(to)) if to < from => Span::All,
            (Some(from), Some(_) | None) if from >= long && (to.is_empty() || number(to).is_some()) => Span::Bad,
            (Some(from), Some(to)) => Span::Part(from, to.saturating_add(1).min(long)),
            (Some(from), None) if to.is_empty() => Span::Part(from, long),
            _ => Span::All,
        }
    }
}

pub fn kind(file: &Path) -> &'static str {
    match &file.extension().unwrap_or_default().to_string_lossy().to_lowercase()[..] {
        "mp3" => "audio/mpeg",
        "m4a" | "m4b" | "aac" | "alac" | "mp4" => "audio/mp4",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "aif" | "aiff" => "audio/aiff",
        "ogg" | "oga" | "opus" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

pub fn escaped(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// "Sun, 27 Dec 2026 14:05:09 GMT"
pub fn date(unix: i64) -> String {
    let (day, rest) = (unix.div_euclid(86400), unix.rem_euclid(86400));
    let (year, month, d) = days::date(day);
    let week = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][day.rem_euclid(7) as usize];
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][month as usize - 1];
    format!("{week}, {d:02} {month} {year} {:02}:{:02}:{:02} GMT", rest / 3600, rest / 60 % 60, rest % 60)
}
