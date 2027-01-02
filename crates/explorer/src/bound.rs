//! What somebody types to say where values start or end, written like the values
//! of the column. A failure says why.

use std::ops::RangeInclusive;

use crate::calendar::{DAY, Date};
use crate::zone::Zone;

/// The first and the last number that the text means: a day is a whole one.
type Bound = Result<RangeInclusive<f64>, &'static str>;

pub fn number(text: &str) -> Bound {
    let number = text.parse().ok().filter(|x: &f64| !x.is_nan());
    number.map(only).ok_or("not a number, such as 12.5")
}

/// Days since 1970.
pub fn date(text: &str) -> Bound {
    let days = days(text).ok_or("not a date, such as 2024-12-31")?;
    Ok(span(days, days + 1))
}

/// Seconds since midnight.
pub fn time(text: &str) -> Bound {
    clock(text).map(only).ok_or("not a time, such as 18:30:00")
}

/// Seconds since 1970. The time can be left out. The abbreviation of the zone can
/// follow, and tells apart the times that clocks showed twice.
pub fn date_time(text: &str, zone: &Zone) -> Bound {
    const WRONG: &str = "not a time, such as 2024-12-31 18:30";
    const NEVER: &str = "clocks never showed this time";
    let (date, rest) = text.split_once(' ').unwrap_or((text, ""));
    let days = days(date).ok_or(WRONG)?;
    if !rest.contains(':') {
        let (start, _) = midnight(days, zone).ok_or(NEVER)?;
        let (_, end) = midnight(days + 1, zone).ok_or(NEVER)?;
        let mut names = [start, end - 1].into_iter().filter_map(|x| zone.at(x));
        let is_shown = rest.is_empty() || names.any(|(_, name)| name == rest);
        return is_shown.then(|| span(start, end)).ok_or(NEVER);
    }
    let (time, name) = rest.split_once(' ').unwrap_or((rest, ""));
    let time = clock(time).filter(|x| (0.0..DAY as f64).contains(x));
    let time = time.ok_or(WRONG)?;
    let local = days * DAY + time as i64;
    // With the offset of the day before, or after: clocks change once at most.
    let seconds = |near| {
        let seconds = local - zone.at(local + near)?.0;
        let (offset, found) = zone.at(seconds)?;
        let is_shown = seconds + offset == local && (name.is_empty() || name == found);
        is_shown.then_some(seconds)
    };
    match (seconds(-DAY), seconds(DAY)) {
        (Some(one), Some(other)) if one != other => Err("clocks showed this time twice"),
        (Some(seconds), _) | (None, Some(seconds)) => Ok(only(seconds as f64 + time.fract())),
        (None, None) => Err(NEVER),
    }
}

/// The first and the last time that clocks come to this day: they can pass over
/// midnight, or come back before it.
fn midnight(days: i64, zone: &Zone) -> Option<(i64, i64)> {
    let local = days * DAY;
    let (mut before, mut after) = (local - DAY, local + DAY);
    let offset = zone.at(before)?.0;
    let old = local - offset;
    let new = local - zone.at(after)?.0;
    // Ends at the second when they change.
    while after - before > 1 {
        let middle = i64::midpoint(before, after);
        if zone.at(middle)?.0 == offset {
            before = middle;
        } else {
            after = middle;
        }
    }
    let first = if old < after { old } else { new.max(after) };
    let last = if new > after { new } else { old.min(after) };
    Some((first, last))
}

fn only(x: f64) -> RangeInclusive<f64> {
    x..=x
}

/// All that comes before the end.
fn span(start: i64, end: i64) -> RangeInclusive<f64> {
    start as f64..=(end as f64).next_down()
}

fn days(text: &str) -> Option<i64> {
    let (text, day) = text.rsplit_once('-')?;
    let (year, month) = text.rsplit_once('-')?;
    let date = Date {
        year: year.parse::<i32>().ok()?.into(),
        month: month.parse::<u8>().ok()?.into(),
        day: day.parse::<u8>().ok()?.into(),
    };
    let days = date.to_days();
    // Another date when there is no such day.
    (Date::from_days(days) == date).then_some(days)
}

/// Seconds, from `18:30` or `18:30:15.5`.
fn clock(text: &str) -> Option<f64> {
    let after_sign = text.strip_prefix('-');
    let (hours, rest) = after_sign.unwrap_or(text).split_once(':')?;
    let (minutes, seconds) = rest.split_once(':').unwrap_or((rest, "0"));
    let hours: u32 = hours.parse().ok()?;
    let minutes: u8 = minutes.parse().ok().filter(|x| *x < 60)?;
    let seconds: f64 = seconds.parse().ok().filter(|x| (0.0..60.0).contains(x))?;
    let time = f64::from(hours) * 3600.0 + f64::from(minutes) * 60.0 + seconds;
    Some(if after_sign.is_some() { -time } else { time })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_times_are_read() {
        let start = |text| date(text).map(|days| *days.start());
        assert_eq!(start("2024-02-29"), Ok(19_782.0));
        assert_eq!(start("-1-12-31"), Ok(-719_529.0));
        for text in [
            "2024-02-30",
            "2023-02-29",
            "2024-13-01",
            "2024-00-10",
            "2024-1",
            "29/02/2024",
            "",
        ] {
            assert_eq!(date(text), Err("not a date, such as 2024-12-31"), "{text}");
        }
        assert_eq!(time("18:30"), Ok(66_600.0..=66_600.0));
        assert_eq!(time("-100:00:01.5"), Ok(-360_001.5..=-360_001.5));
        for text in ["18", "18:60", "18:30:60", "18:30:NaN", "a:b"] {
            assert_eq!(time(text), Err("not a time, such as 18:30:00"), "{text}");
        }
        assert_eq!(number("-1e5"), Ok(-1e5..=-1e5));
        assert_eq!(number("Inf"), Ok(f64::INFINITY..=f64::INFINITY));
        for text in ["NaN", "1,000", "1 000", "0x10", ""] {
            assert_eq!(number(text), Err("not a number, such as 12.5"), "{text}");
        }
    }

    /// The seconds are those of `as.POSIXct()` in R 4.6.
    #[test]
    fn a_time_is_the_one_of_its_zone() {
        let paris = Zone::find("Europe/Paris").unwrap();
        let read = |text| {
            let seconds = date_time(text, &paris)?;
            assert_eq!(seconds.start(), seconds.end());
            Ok(*seconds.start())
        };
        assert_eq!(read("2024-07-01 12:30:15.5"), Ok(1_719_829_815.5));
        assert_eq!(read("2024-07-01 12:30 CEST"), Ok(1_719_829_800.0));
        // Clocks go from 2 to 3 in spring, and from 3 to 2 in autumn.
        assert_eq!(read("2024-03-31 03:00"), Ok(1_711_846_800.0));
        assert_eq!(
            read("2024-03-31 02:30"),
            Err("clocks never showed this time")
        );
        assert_eq!(
            read("2024-07-01 12:30 CET"),
            Err("clocks never showed this time")
        );
        assert_eq!(
            read("2024-10-27 02:30"),
            Err("clocks showed this time twice")
        );
        assert_eq!(read("2024-10-27 02:30 CEST"), Ok(1_729_989_000.0));
        assert_eq!(read("2024-10-27 02:30 CET"), Ok(1_729_992_600.0));
        for text in ["2024-07-01 24:00", "2024-07-01 -1:00", "2024-07", "12:30"] {
            assert_eq!(
                read(text),
                Err("not a time, such as 2024-12-31 18:30"),
                "{text}"
            );
        }
    }
    /// Found by looking at each second with `format()` in R 4.6.
    #[test]
    fn a_day_goes_from_its_first_second_to_its_last() {
        for (zone, day, start, end) in [
            ("Europe/Paris", "2024-03-01", 1_709_247_600, 1_709_334_000),
            ("Europe/Paris", "2024-03-31", 1_711_839_600, 1_711_922_400),
            // Clocks pass over midnight.
            (
                "America/Santiago",
                "2024-09-07",
                1_725_681_600,
                1_725_768_000,
            ),
            (
                "America/Santiago",
                "2024-09-08",
                1_725_768_000,
                1_725_850_800,
            ),
            ("Africa/Cairo", "2024-04-26", 1_714_082_400, 1_714_165_200),
            // They show midnight twice.
            ("America/Havana", "2024-11-02", 1_730_520_000, 1_730_606_400),
            ("America/Havana", "2024-11-03", 1_730_606_400, 1_730_696_400),
            // They come back before it, at once and then a minute after.
            (
                "America/Santiago",
                "2024-04-06",
                1_712_372_400,
                1_712_462_400,
            ),
            (
                "America/St_Johns",
                "2006-10-28",
                1_162_002_600,
                1_162_092_600,
            ),
            (
                "America/St_Johns",
                "2006-10-29",
                1_162_089_000,
                1_162_179_000,
            ),
            // Samoa had no such day.
            ("Pacific/Apia", "2011-12-29", 1_325_152_800, 1_325_239_200),
            ("Pacific/Apia", "2011-12-30", 1_325_239_200, 1_325_239_200),
            ("Pacific/Apia", "2011-12-31", 1_325_239_200, 1_325_325_600),
        ] {
            let found = date_time(day, &Zone::find(zone).unwrap()).unwrap();
            assert_eq!(found, span(start, end), "{zone} {day}");
        }
        assert_eq!(date("2024-02-29"), Ok(span(19_782, 19_783)));
        let paris = Zone::find("Europe/Paris").unwrap();
        let day = date_time("2024-03-31", &paris);
        for name in ["CET", "CEST"] {
            assert_eq!(date_time(&format!("2024-03-31 {name}"), &paris), day);
        }
        assert_eq!(
            date_time("2024-03-01 CEST", &paris),
            Err("clocks never showed this time")
        );
    }
}
