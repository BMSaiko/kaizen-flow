use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

pub(crate) fn zoned(instant: Timestamp) -> Zoned {
    instant.to_zoned(TimeZone::system())
}

pub(crate) const LOCAL_FORMATS: [&str; 6] = [
    "%Y-%m-%dT%H:%M:%S%.f",
    "%Y-%m-%dT%H:%M%.f",
    "%Y-%m-%dT%H:%M",
    "%Y-%m-%d %H:%M:%S%.f",
    "%Y-%m-%d %H:%M",
    "%Y-%m-%d",
];

fn unambiguous(dt: DateTime) -> Option<Timestamp> {
    let tz = TimeZone::system();
    tz.to_ambiguous_timestamp(dt).unambiguous().ok()
}

pub(crate) fn midnight(date: Date) -> Option<Timestamp> {
    unambiguous(date.at(0, 0, 0, 0))
}

pub(crate) fn parse_local(value: &str, formats: &[&str]) -> Option<Timestamp> {
    if let Ok(instant) = value.parse::<Timestamp>() {
        return Some(instant);
    }
    for format in formats {
        if let Ok(found) = DateTime::strptime(format, value) {
            if let Some(instant) = unambiguous(found) {
                return Some(instant);
            }
        }
    }
    Date::strptime("%Y-%m-%d", value).ok().and_then(midnight)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_offsets_local_stamps_and_bare_dates() {
        let utc = parse_local("2026-12-20T13:30:00Z", &LOCAL_FORMATS).unwrap();
        assert_eq!(utc.as_second(), 1_797_773_400);
        let spaced = parse_local("2026-12-20 13:30", &LOCAL_FORMATS).unwrap();
        assert_eq!(zoned(spaced).strftime("%H:%M").to_string(), "13:30");
        let day = parse_local("2026-12-20", &LOCAL_FORMATS).unwrap();
        assert_eq!(Some(day), midnight(jiff::civil::date(2026, 12, 20)));
        assert!(parse_local("2026-02-30", &LOCAL_FORMATS).is_none());
        assert!(parse_local("garbage", &LOCAL_FORMATS).is_none());
    }
}
