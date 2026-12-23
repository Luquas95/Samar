//! Místní čas podle časové zóny systému (na Linuxu `TZ` a `/etc/localtime`, na Androidu
//! vlastnost `persist.sys.timezone`). Nenajde-li se zóna, počítá se v UTC.

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

/// Teď, místní datum a čas.
pub(crate) fn now() -> DateTime {
    ZonedDateTime::now().datetime()
}

/// Dnešní místní datum.
pub(crate) fn today() -> Date {
    ZonedDateTime::now().date()
}

/// Okamžik `time` v místním čase.
pub(crate) fn local(time: Timestamp) -> DateTime {
    time.to_zoned_datetime(TimeZone::system()).datetime()
}

/// Čas změny souboru v nanosekundách od roku 1970 v místním čase.
pub(crate) fn local_from_nanos(nanos: i64) -> DateTime {
    local(Timestamp::from_nanosecond(i128::from(nanos)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_time_follows_the_system_zone() {
        let zone = TimeZone::system();
        let stamp = Timestamp::from_second(1_797_000_000).unwrap();
        assert_eq!(
            local(stamp),
            stamp.to_zoned_datetime(zone.clone()).datetime()
        );
        assert_eq!(
            local_from_nanos(1_797_000_000_123_456_789),
            Timestamp::from_nanosecond(1_797_000_000_123_456_789)
                .unwrap()
                .to_zoned_datetime(zone)
                .datetime()
        );
        // Dnešek a teď se shodují (kromě okamžiku půlnoci mezi voláními).
        let (day, time) = (today(), now());
        assert!(time.date() == day || time.date() == day.tomorrow().unwrap());
    }
}
