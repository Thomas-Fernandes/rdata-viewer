//! Days and years, in the calendar that R uses for all times.

use crate::number::{PRECISE, alone};

pub const DAY: i64 = 86_400;
/// Four centuries always have the same number of days.
const CYCLE: i64 = 146_097;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: i64,
    pub month: i64,
    pub day: i64,
}

impl Date {
    /// `days` are counted from 1970-01-01.
    pub fn from_days(days: i64) -> Self {
        // Years that start in March end with the day that not all of them have.
        let days = days + 719_468; // from 0000-03-01
        let day = days.rem_euclid(CYCLE);
        let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
        let day = day - (365 * year + year / 4 - year / 100);
        let month = (5 * day + 2) / 153;
        let is_next_year = month >= 10;
        Date {
            year: year + 400 * days.div_euclid(CYCLE) + i64::from(is_next_year),
            month: if is_next_year { month - 9 } else { month + 3 },
            day: day - (153 * month + 2) / 5 + 1,
        }
    }

    pub fn to_days(self) -> i64 {
        let is_last_year = self.month <= 2;
        let year = self.year - i64::from(is_last_year);
        let month = if is_last_year {
            self.month + 9
        } else {
            self.month - 3
        };
        let in_cycle = year.rem_euclid(400);
        let day = (153 * month + 2) / 5 + self.day - 1;
        let day = in_cycle * 365 + in_cycle / 4 - in_cycle / 100 + day;
        year.div_euclid(400) * CYCLE + day - 719_468
    }

    /// Like `format()`. `None` for the years that R does not know.
    pub fn text(self) -> Option<String> {
        i32::try_from(self.year).ok()?;
        Some(format!("{}-{:02}-{:02}", self.year, self.month, self.day))
    }
}

/// `Date` objects are numbers of days. R ignores what is after the point.
pub fn date(days: f64) -> Option<String> {
    Date::from_days(whole(days)?).text()
}

/// `Jan 2024`, from 2024. `None` where R stops: it has no month for the last days
/// of a year, nor for years that do not have one to four digits.
pub fn month(years: f64) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (year, month) = year_and_part(years, 12.0);
    if !(0.0..10_000.0).contains(&year) {
        return None;
    }
    Some(format!("{} {year}", MONTHS.get(month as usize)?))
}

/// `2024 Q1`, from 2024.
pub fn quarter(years: f64) -> String {
    let (year, quarter) = year_and_part(years, 4.0);
    let text = |x| alone(x, PRECISE);
    format!("{} Q{}", text(year), text(quarter + 1.0))
}

/// The year, and the closest of its parts, counted from 0. R goes to the next
/// ones a little early.
fn year_and_part(years: f64, parts: f64) -> (f64, f64) {
    const EARLY: f64 = 0.001;
    let year = (years + EARLY).floor();
    (year, (parts * (years - year) + 0.5 + EARLY).floor())
}

/// Rounded down, or `None` for a number so large that it has no date.
pub fn whole(x: f64) -> Option<i64> {
    (x.abs() < 1e17).then(|| x.floor() as i64)
}

/// Hours, minutes and seconds.
pub fn clock(seconds: i64) -> String {
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    format!("{:02}:{:02}:{seconds:02}", minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_years_have_no_month() {
        for years in [2024.97, -1.0, 10_000.0, 9999.9995, f64::INFINITY] {
            assert_eq!(month(years), None, "{years}");
        }
        assert_eq!(month(9999.95).unwrap(), "Dec 9999");
    }

    #[test]
    fn days_and_dates_go_together() {
        let mut days = -800_000;
        let mut date = Date::from_days(days);
        assert_eq!(date.text().unwrap(), "-221-09-04");
        while days < 800_000 {
            days += 1;
            let next = Date::from_days(days);
            let is_next_day = next.month == date.month && next.day == date.day + 1;
            let is_next_month = next.day == 1 && next.month == date.month % 12 + 1;
            assert!(is_next_day || is_next_month, "{date:?} then {next:?}");
            assert_eq!(next.to_days(), days);
            date = next;
        }
        assert_eq!(date.text().unwrap(), "4160-04-29");
    }
}
