use super::*;

#[test]
fn reset_tracks_new_york_in_winter_and_summer() {
    for (utc, day) in [
        ("2026-01-02T04:59:59Z", "2026-01-01"),
        ("2026-01-02T05:00:00Z", "2026-01-02"),
        ("2026-07-02T03:59:59Z", "2026-07-01"),
        ("2026-07-02T04:00:00Z", "2026-07-02"),
    ] {
        assert_eq!(date(utc.parse().unwrap()), day);
    }
}
