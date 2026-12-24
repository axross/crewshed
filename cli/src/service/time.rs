//! times as protocol version 3 writes them: RFC 3339 in UTC, to the millisecond.

use std::time::SystemTime;

use crate::runtime::name::stamp;

/// `time` as `yyyy-MM-ddTHH:mm:ss.fffZ`; a time outside the years 1970 to 9999 as
/// the nearest of them.
pub(super) fn rfc3339(time: SystemTime) -> String {
    // the stamp of a container's name has the same parts, each at a fixed place
    let stamp = stamp(time);
    let part = |from: usize, to: usize| stamp.get(from..to).unwrap_or_default();
    format!(
        "{}-{}-{}T{}:{}:{}.{}Z",
        part(0, 4),
        part(4, 6),
        part(6, 8),
        part(8, 10),
        part(10, 12),
        part(12, 14),
        part(14, 17)
    )
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    #[test]
    fn a_time_is_written_in_utc_to_the_millisecond() {
        assert_eq!(rfc3339(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            rfc3339(UNIX_EPOCH + Duration::from_millis(1_700_000_000_123)),
            "2023-11-14T22:13:20.123Z"
        );
    }
}
