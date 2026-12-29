//! The dates in formulas.

use std::fmt;

use jiff::{ToSpan, civil::Date};

/// A date in a formula. An age like `30d` is kept as it is, so that a saved query
/// follows the current date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum When {
    On(Date),
    DaysAgo(i32),
    MonthsAgo(i32),
    YearsAgo(i32),
}

impl When {
    pub(super) fn parse(s: &str) -> Result<Self, String> {
        let age = || {
            let unit = s.chars().last()?;
            let number = s.strip_suffix(unit)?;
            // At most 4 digits, so there is no overflow.
            if number.len() > 4 || !number.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let number = number.parse().ok()?;
            match unit {
                'd' => Some(Self::DaysAgo(number)),
                'm' => Some(Self::MonthsAgo(number)),
                'y' => Some(Self::YearsAgo(number)),
                _ => None,
            }
        };
        Date::strptime("%Y-%m-%d", s)
            .or_else(|_| Date::strptime("%d/%m/%Y", s))
            .ok()
            // "25/12/26" would be in the year 26.
            .filter(|date| date.year() >= 1000)
            .map(Self::On)
            .or_else(age)
            .ok_or_else(|| {
                format!("invalid date {s:?}; examples: 2026-12-25, 25/12/2026, 30d, 6m, 1y")
            })
    }

    pub fn date(self, today: Date) -> Date {
        match self {
            Self::On(date) => date,
            Self::DaysAgo(n) => today.saturating_sub(n.days()),
            Self::MonthsAgo(n) => today.saturating_sub(n.months()),
            Self::YearsAgo(n) => today.saturating_sub(n.years()),
        }
    }
}

impl fmt::Display for When {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::On(date) => write!(f, "{date}"),
            Self::DaysAgo(n) => write!(f, "{n}d"),
            Self::MonthsAgo(n) => write!(f, "{n}m"),
            Self::YearsAgo(n) => write!(f, "{n}y"),
        }
    }
}
