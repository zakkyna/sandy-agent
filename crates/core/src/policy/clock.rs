//! When something that the person planned is due, in the time their computer
//! shows. Nothing here knows of time zones.
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Moment {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

fn month_days(year: u16, month: u8) -> u8 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
fn number(s: &str) -> Result<u16, ()> {
    if s.bytes().all(|b| b.is_ascii_digit()) && !s.is_empty() {
        s.parse().map_err(|_| ())
    } else {
        Err(())
    }
}
/// As in `2026-12-28T07:00`, so that the order of the texts is that of the times.
impl FromStr for Moment {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        let b = s.as_bytes();
        if b.len() != 16
            || b[4] != b'-'
            || b[7] != b'-'
            || b[10] != b'T'
            || b[13] != b':'
            || !s.is_ascii()
        {
            return Err(());
        }
        let year = number(&s[0..4])?;
        let month = number(&s[5..7])? as u8;
        let day = number(&s[8..10])? as u8;
        let hour = number(&s[11..13])? as u8;
        let minute = number(&s[14..16])? as u8;
        if year == 0
            || !(1..=12).contains(&month)
            || day == 0
            || day > month_days(year, month)
            || hour > 23
            || minute > 59
        {
            return Err(());
        }
        Ok(Self {
            year,
            month,
            day,
            hour,
            minute,
        })
    }
}
impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02}T{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute
        )
    }
}
const WEEK: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// On which days: `daily`, `weekdays`, `monday`, `monthly:15` or `2026-12-31`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Days {
    Daily,
    Weekdays,
    /// From Monday, which is 0.
    Weekday(u8),
    /// The last day of a month that has no such day.
    Monthly(u8),
    Date(u16, u8, u8),
}
impl FromStr for Days {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        if let Some(day) = WEEK.iter().position(|name| *name == s) {
            return Ok(Self::Weekday(day as u8));
        }
        if let Some(day) = s.strip_prefix("monthly:") {
            let number = number(day)?;
            let plain = (1..=31).contains(&number) && day == number.to_string();
            return plain.then_some(Self::Monthly(number as u8)).ok_or(());
        }
        match s {
            "daily" => Ok(Self::Daily),
            "weekdays" => Ok(Self::Weekdays),
            _ => {
                let date: Moment = format!("{s}T00:00").parse()?;
                Ok(Self::Date(date.year, date.month, date.day))
            }
        }
    }
}
fn day_count(m: Moment) -> u32 {
    // The first of January of the year 1 was a Monday.
    let years = u32::from(m.year) - 1;
    let months = (1..m.month).map(|month| u32::from(month_days(m.year, month)));
    let days = years * 365 + years / 4 - years / 100 + years / 400 + months.sum::<u32>();
    days + u32::from(m.day) - 1
}
fn weekday(m: Moment) -> u8 {
    (day_count(m) % 7) as u8
}

/// Whether the sent time is more than ten minutes after the planned time.
pub fn late(planned: Moment, sent: Moment) -> bool {
    let minutes =
        |m: Moment| i64::from(day_count(m)) * 1440 + i64::from(m.hour) * 60 + i64::from(m.minute);
    minutes(sent) - minutes(planned) > 10
}
fn advance(m: &mut Moment) -> bool {
    if m.day < month_days(m.year, m.month) {
        m.day += 1;
    } else if m.month < 12 {
        m.month += 1;
        m.day = 1;
    } else if m.year < 9999 {
        m.year += 1;
        m.month = 1;
        m.day = 1;
    } else {
        return false;
    }
    true
}
fn falls_on(days: Days, m: Moment) -> bool {
    match days {
        Days::Daily => true,
        Days::Weekdays => weekday(m) < 5,
        Days::Weekday(day) => day == weekday(m),
        Days::Monthly(day) => m.day == day.min(month_days(m.year, m.month)),
        Days::Date(year, month, day) => (m.year, m.month, m.day) == (year, month, day),
    }
}
/// The first planned time after `after`. None for a date that is over.
pub fn next(at: &str, days: Days, after: Moment) -> Option<Moment> {
    let mut one: Moment = format!("{}T{at}", &after.to_string()[..10]).parse().ok()?;
    if let Days::Date(year, month, day) = days {
        one = Moment {
            year,
            month,
            day,
            ..one
        };
        return (one > after).then_some(one);
    }
    while one <= after || !falls_on(days, one) {
        if !advance(&mut one) {
            return None;
        }
    }
    Some(one)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Use, U28: a morning reminder follows the calendar.
    #[test]
    fn calendar_and_strict_text() {
        for (at, days, after, want) in [
            (
                "07:00",
                "daily",
                "2026-12-28T07:00",
                Some("2026-12-29T07:00"),
            ),
            (
                "07:00",
                "weekdays",
                "2027-01-01T08:00",
                Some("2027-01-04T07:00"),
            ),
            (
                "07:00",
                "sunday",
                "2026-12-28T00:00",
                Some("2027-01-03T07:00"),
            ),
            (
                "07:00",
                "monthly:31",
                "2028-01-31T07:00",
                Some("2028-02-29T07:00"),
            ),
            ("07:00", "2026-12-31", "2026-12-31T07:00", None),
        ] {
            assert_eq!(
                next(
                    at,
                    Days::from_str(days).unwrap(),
                    Moment::from_str(after).unwrap()
                )
                .map(|m| m.to_string()),
                want.map(str::to_owned)
            );
        }
        for (day, expected) in [
            ("monday", "2026-12-28T07:00"),
            ("tuesday", "2026-12-29T07:00"),
            ("wednesday", "2026-12-30T07:00"),
            ("thursday", "2026-12-31T07:00"),
            ("friday", "2027-01-01T07:00"),
            ("saturday", "2027-01-02T07:00"),
            ("sunday", "2027-01-03T07:00"),
        ] {
            let days: Days = day.parse().unwrap();
            assert_eq!(
                next("07:00", days, "2026-12-28T00:00".parse().unwrap())
                    .unwrap()
                    .to_string(),
                expected
            );
        }
        for (days, after, expected) in [
            ("monthly:31", "2027-01-31T07:00", "2027-02-28T07:00"),
            ("monthly:15", "2026-12-15T07:00", "2027-01-15T07:00"),
            ("2028-02-29", "2028-02-28T07:00", "2028-02-29T07:00"),
            ("daily", "2026-12-31T23:59", "2027-01-01T07:00"),
            ("9999-12-31", "2026-12-31T23:59", "9999-12-31T07:00"),
        ] {
            assert_eq!(
                next("07:00", days.parse().unwrap(), after.parse().unwrap())
                    .unwrap()
                    .to_string(),
                expected
            );
        }
        for bad in ["Daily", "monthly:01", "monthly:32", "2026-02-29", "monday "] {
            assert!(Days::from_str(bad).is_err());
        }
        for bad in ["2026-2-01T07:00", "2026-02-29T07:00", "2026-01-01T24:00"] {
            assert!(Moment::from_str(bad).is_err());
        }
        assert!(
            next(
                "7:00",
                Days::from_str("daily").unwrap(),
                Moment::from_str("2026-01-01T00:00").unwrap()
            )
            .is_none()
        );
    }
}
