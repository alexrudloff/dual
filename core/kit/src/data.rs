//! Days, amounts and numbers as people write them, so that no app has to work them out.
use crate::*;
use std::fmt;

/// A day, kept as "2026-12-24". `day + 7`, `a - b` (days between), and `<` work.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Day(i64);
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

impl Day {
    pub fn today() -> Day { let t = local(); Day::of(t.tm_year as i64 + 1900, t.tm_mon as i64 + 1, t.tm_mday as i64) }
    /// Months and days beyond the end run on: `Day::of(2026, 13, 1)` is 1 January 2027.
    pub fn of(year: i64, month: i64, day: i64) -> Day {
        // Days from the first of March of year 0, so that a leap day is the last of its year.
        let m = year * 12 + month - 3;
        let (y, m) = (m.div_euclid(12), m.rem_euclid(12));
        Day(y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (m * 153 + 2) / 5 + day - 1 - 719468)
    }
    /// "2026-12-24", "today", "yesterday" or "tomorrow".
    pub fn read(s: &str) -> Option<Day> {
        match s.trim().to_lowercase().as_str() { "today" => return Some(Day::today()), "yesterday" => return Some(Day::today() + -1), "tomorrow" => return Some(Day::today() + 1), _ => {} }
        let mut p = s.trim().get(..10).unwrap_or(s.trim()).splitn(3, '-').map(|n| n.parse::<i64>().ok());
        let (y, m, d) = (p.next()??, p.next()??, p.next()??);
        let day = Day::of(y, m, d);
        (day.date() == (y, m, d)).then_some(day)
    }
    /// Year, month and day.
    pub fn date(self) -> (i64, i64, i64) {
        let z = self.0 + 719468;
        let c = z.div_euclid(146097); let r = z.rem_euclid(146097);
        let y = (r - r / 1460 + r / 36524 - r / 146096) / 365;
        let d = r - (365 * y + y / 4 - y / 100); let m = (5 * d + 2) / 153;
        let (day, month) = (d - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
        (c * 400 + y + (month < 3) as i64, month, day)
    }
    /// The first of this month, or of one that is `by` months away.
    pub fn month(self, by: i64) -> Day { let (y, m, _) = self.date(); Day::of(y, m + by, 1) }
    /// The Monday of this week.
    pub fn week(self) -> Day { self + -(self.nth()) }
    fn nth(self) -> i64 { (self.0 + 3).rem_euclid(7) }
    /// "Thursday"
    pub fn weekday(self) -> &'static str { DAYS[self.nth() as usize] }
    /// "24 Dec"
    pub fn short(self) -> String { let (_, m, d) = self.date(); format!("{d} {}", &MONTHS[m as usize - 1][..3]) }
    /// "December 2026"
    pub fn month_name(self) -> String { let (y, m, _) = self.date(); format!("{} {y}", MONTHS[m as usize - 1]) }
}
impl Default for Day { fn default() -> Day { Day::today() } }
impl std::ops::Add<i64> for Day { type Output = Day; fn add(self, n: i64) -> Day { Day(self.0 + n) } }
impl std::ops::Sub<i64> for Day { type Output = Day; fn sub(self, n: i64) -> Day { Day(self.0 - n) } }
impl std::ops::Sub for Day { type Output = i64; fn sub(self, o: Day) -> i64 { self.0 - o.0 } }
impl fmt::Display for Day { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { let (y, m, d) = self.date(); write!(f, "{y:04}-{m:02}-{d:02}") } }
impl Serialize for Day { fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.collect_str(self) } }
impl<'de> Deserialize<'de> for Day { fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Day, D::Error> { let s = String::deserialize(d)?; Day::read(&s).ok_or_else(|| serde::de::Error::custom(format!("{s:?} is not a day"))) } }

fn local() -> libc::tm { unsafe { let t = libc::time(std::ptr::null_mut()); let mut m = std::mem::zeroed(); libc::localtime_r(&t, &mut m); m } }
/// The time now, as "14:05".
pub fn clock() -> String { let t = local(); format!("{:02}:{:02}", t.tm_hour, t.tm_min) }

/// What somebody typed, as a number: "1,250.50", "1.250,50" and "12,5" as well.
pub fn number(s: &str) -> Option<f64> {
    let s: String = s.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')).collect();
    // The last mark is the decimal one, unless it comes more than once or stands before exactly three digits as a comma.
    let at = s.rfind(['.', ',']).filter(|i| { let c = &s[*i..*i + 1]; s.matches(c).count() == 1 && !(c == "," && s.len() - i == 4 && !s.contains('.')) });
    let (a, b) = at.map_or((s.as_str(), ""), |i| (&s[..i], &s[i + 1..]));
    format!("{}.{b}0", a.replace(['.', ','], "")).parse().ok().filter(|_| s.contains(|c: char| c.is_ascii_digit()))
}
/// An amount in the money of this computer's language: "$1,250.50".
pub fn money(v: f64) -> String {
    let l = std::fs::read_to_string(PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config/dual/settings")).unwrap_or_default();
    let l = l.lines().find_map(|l| l.strip_prefix("lang")).unwrap_or("").to_string();
    let sign = if l.contains("GB") { "£" } else if l.contains("BR") { "R$" } else if ["de", "es", "fr", "it", "pt"].iter().any(|c| l.trim_start_matches(['=', ' ', '\t']).starts_with(c)) { "€" } else { "$" };
    let t = format!("{:.2}", v.abs()); let (a, b) = t.split_once('.').unwrap();
    let n = a.len(); let a: String = a.chars().enumerate().flat_map(|(i, c)| (i > 0 && (n - i) % 3 == 0).then_some(',').into_iter().chain([c])).collect();
    format!("{}{sign}{a}.{b}", if v < 0.0 && t != "0.00" { "-" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_and_numbers() {
        let d = Day::read("2026-12-24").unwrap();
        assert_eq!((d.weekday(), d.short().as_str(), d.month_name().as_str(), d.week().to_string().as_str()), ("Thursday", "24 Dec", "December 2026", "2026-12-21"));
        assert_eq!((Day::of(1970, 1, 1).0, (d + 8).to_string().as_str(), d.month(1).to_string().as_str(), d.month(-12).to_string().as_str()), (0, "2027-01-01", "2027-01-01", "2025-12-01"));
        for n in (-800_000..800_000).step_by(17) { let (y, m, a) = Day(n).date(); assert_eq!(Day::of(y, m, a).0, n); }
        assert!(Day::read("2026-02-30").is_none() && Day::read("soon").is_none() && Day::read("2024-02-29").is_some());
        for (s, n) in [("1,250.50", 1250.5), ("1.250,50", 1250.5), ("12,5", 12.5), ("1,250", 1250.0), ("€ 900", 900.0), ("-3", -3.0), ("1.234.567", 1234567.0), (".5", 0.5)] { assert_eq!(number(s), Some(n), "{s}"); }
        assert_eq!((number("abc"), number("")), (None, None));
        assert_eq!((money(-1250.5), money(0.0), money(999.999)), ("-$1,250.50".into(), "$0.00".into(), "$1,000.00".into()));
    }
}
