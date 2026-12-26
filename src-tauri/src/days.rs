//! Local-day and hour edges as unix seconds, right on days when the clocks change.

use chrono::{
    DateTime, Datelike, Days, Duration, Months, NaiveDate, NaiveTime, TimeZone, Timelike,
};

/// History older than this is deleted.
const MONTHS_KEPT: u32 = 2;

/// The oldest day whose history is kept.
pub fn first_day_kept(today: NaiveDate) -> NaiveDate {
    today - Months::new(MONTHS_KEPT)
}

/// Monday of the week a day is in.
pub fn monday(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.weekday().num_days_from_monday().into())
}

/// First moment of a local day. Where the clocks skip midnight, the first time that exists.
pub fn day_start<Tz: TimeZone>(tz: &Tz, date: NaiveDate) -> i64 {
    let mut local = date.and_time(NaiveTime::MIN);
    loop {
        if let Some(at) = tz.from_local_datetime(&local).earliest() {
            return at.timestamp();
        }
        local += Duration::minutes(15);
    }
}

/// Edges of `count` local days starting at `first` (count + 1 values).
pub fn day_edges<Tz: TimeZone>(tz: &Tz, first: NaiveDate, count: u64) -> Vec<i64> {
    (0..=count).map(|n| day_start(tz, first + Days::new(n))).collect()
}

/// Edges of every hour in a local day: 24 hours, or 23 / 25 when the clocks change.
pub fn hour_edges<Tz: TimeZone>(tz: &Tz, date: NaiveDate) -> Vec<i64> {
    let end = day_start(tz, date + Days::new(1));
    let mut edges: Vec<i64> = (day_start(tz, date)..end).step_by(3600).collect();
    edges.push(end);
    edges
}

/// The local date at a unix time.
pub fn date_at<Tz: TimeZone>(tz: &Tz, at: i64) -> NaiveDate {
    DateTime::from_timestamp(at, 0).unwrap_or_default().with_timezone(tz).date_naive()
}

/// Seconds of `spans` (start and end) in each hour of the local clock, all days together.
pub fn by_hour_of_day<Tz: TimeZone>(tz: &Tz, spans: &[(i64, i64)]) -> [i64; 24] {
    let mut hours = [0; 24];
    for &(start, end) in spans {
        let mut at = start;
        while at < end {
            let local = DateTime::from_timestamp(at, 0).unwrap_or_default().with_timezone(tz);
            let left_in_hour = 3600 - i64::from(local.minute() * 60 + local.second());
            let next = end.min(at + left_in_hour);
            hours[local.hour() as usize] += next - at;
            at = next;
        }
    }
    hours
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Tz;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn time_is_split_over_the_hours_of_the_local_clock() {
        // India is 5 h 30 min ahead, so its hours start halfway through UTC hours.
        let tz: Tz = "Asia/Kolkata".parse().unwrap();
        let nine = day_start(&tz, day(2026, 12, 26)) + 9 * 3600;
        let hours = by_hour_of_day(&tz, &[(nine - 600, nine + 4000), (nine + 86400, nine + 86460)]);
        assert_eq!((hours[8], hours[9], hours[10]), (600, 3660, 400));
        assert_eq!(hours.iter().sum::<i64>(), 4660);
    }

    #[test]
    fn two_months_of_history_are_kept() {
        assert_eq!(first_day_kept(day(2026, 12, 26)), day(2026, 10, 26));
        assert_eq!(first_day_kept(day(2027, 1, 15)), day(2026, 11, 15));
        assert_eq!(first_day_kept(day(2027, 4, 30)), day(2027, 2, 28)); // no 30 February
    }

    #[test]
    fn weeks_start_on_monday() {
        assert_eq!(monday(day(2026, 12, 26)), day(2026, 12, 21));
        assert_eq!(monday(day(2026, 12, 28)), day(2026, 12, 28));
        assert_eq!(monday(day(2027, 1, 3)), day(2026, 12, 28));
    }

    #[test]
    fn days_have_the_right_number_of_hours() {
        let ny: Tz = "America/New_York".parse().unwrap();
        assert_eq!(hour_edges(&ny, day(2026, 6, 1)).len(), 25); // 24 hours
        assert_eq!(hour_edges(&ny, day(2026, 3, 8)).len(), 24); // 23, clocks go forward
        assert_eq!(hour_edges(&ny, day(2026, 11, 1)).len(), 26); // 25, clocks go back
    }

    #[test]
    fn half_hour_offsets_and_date_round_trip() {
        let kolkata: Tz = "Asia/Kolkata".parse().unwrap();
        let start = day_start(&kolkata, day(2026, 12, 26));
        assert_eq!(date_at(&kolkata, start), day(2026, 12, 26));
        assert_eq!(date_at(&kolkata, start - 1), day(2026, 12, 25));
        assert_eq!(day_edges(&kolkata, day(2026, 12, 20), 7)[6], start);
    }

    #[test]
    fn a_day_without_midnight_starts_at_the_first_real_time() {
        // Santiago skips 00:00-01:00 when summer time starts.
        let santiago: Tz = "America/Santiago".parse().unwrap();
        let edges = hour_edges(&santiago, day(2024, 9, 8));
        assert_eq!(edges.len(), 24); // 23 hours
        assert_eq!(date_at(&santiago, edges[0]), day(2024, 9, 8));
    }
}
