//! Time zones: what clocks show in a place, at any time.
//!
//! The crate `tzdb_data` has the public database of IANA, and `tz-rs` reads it. As
//! on most computers, zones that only became the same in 1970 keep their own past.

use tz::TimeZone;
use tz::timezone::TimeZoneSettings;

/// A time zone, and everything that happens to its clocks.
#[derive(Debug)]
pub struct Zone {
    pub name: String,
    clocks: TimeZone,
}

impl Zone {
    /// `None` when nobody knows this name.
    pub fn find(name: &str) -> Option<Self> {
        // The crate ignores the case of names. R does not.
        let clocks = if tzdb_data::TZ_NAMES.contains(&name) {
            TimeZone::from_tz_data(tzdb_data::find_raw(name.as_bytes())?).ok()
        } else {
            rule(name)
        };
        Some(Zone {
            name: name.to_owned(),
            clocks: clocks?,
        })
    }

    pub fn utc() -> Self {
        Zone {
            name: "UTC".into(),
            clocks: TimeZone::utc(),
        }
    }

    /// The offset from UTC and the abbreviation of the zone. `None` when the year
    /// is too far.
    pub fn at(&self, seconds: i64) -> Option<(i64, &str)> {
        let clock = self.clocks.find_local_time_type(seconds).ok()?;
        Some((clock.ut_offset().into(), clock.time_zone_designation()))
    }
}

/// A name can also say everything itself: `GMT+1`, `CET-1CEST,M3.5.0,M10.5.0/3`.
fn rule(name: &str) -> Option<TimeZone> {
    // R takes what starts with a space for an unknown name.
    if name.starts_with(char::is_whitespace) {
        return None;
    }
    // Without files, as the name could be the one of any file.
    let settings = TimeZoneSettings::new(&[], |_| Err("no files".into()));
    settings.parse_posix_tz(name).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_zone_can_be_read() {
        let names = tzdb_data::TZ_NAMES;
        assert!(names.len() > 400, "only {} zones", names.len());
        for name in names {
            let zone = Zone::find(name).unwrap_or_else(|| panic!("{name}"));
            assert!(zone.at(0).is_some(), "{name}");
        }
    }

    #[test]
    fn other_names_are_unknown() {
        for name in [
            "",
            "Nowhere/City",
            "Europe",
            "europe/paris",
            "localtime",
            ":/etc/localtime",
            " GMT+1",
            // R would have to guess the dates.
            "CET-1CEST",
        ] {
            assert!(Zone::find(name).is_none(), "{name}");
        }
    }
}
