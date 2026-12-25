//! Working-time arithmetic on civil dates and minute precision local times.
//!
//! An "instant" is a naive local date-time with second and nanosecond equal to zero.
//! Working intervals are half-open `[start, end)`, matching standard scheduling
//! semantics: a task started at 08:00 with a 480-minute duration finishes at 17:00.

use chrono::{Duration, NaiveDateTime};
use domain::Calendar;

#[derive(Debug, Clone, Copy)]
pub struct WorkCalendar<'a> {
    calendar: &'a Calendar,
}

impl<'a> WorkCalendar<'a> {
    pub fn new(calendar: &'a Calendar) -> Self {
        Self { calendar }
    }

    pub fn calendar(&self) -> &'a Calendar {
        self.calendar
    }

    /// Working segments for a civil date as concrete `(start, end)` instants.
    pub fn day_segments(&self, date: chrono::NaiveDate) -> Vec<(NaiveDateTime, NaiveDateTime)> {
        let midnight = date.and_hms_opt(0, 0, 0).expect("midnight is a valid time");
        self.calendar
            .day_schedule(date)
            .intervals
            .iter()
            .map(|interval| {
                (
                    midnight + Duration::minutes(interval.start_minute as i64),
                    midnight + Duration::minutes(interval.end_minute as i64),
                )
            })
            .collect()
    }

    /// Earliest valid instant `>= t` at which a task can start.
    ///
    /// Positive-duration tasks start inside `[segment_start, segment_end)`;
    /// zero-duration milestones may also sit exactly at a segment end (`include_end`).
    pub fn snap_forward(&self, t: NaiveDateTime, include_end: bool) -> NaiveDateTime {
        let mut date = t.date();
        loop {
            for (start, end) in self.day_segments(date) {
                if t <= start {
                    return start;
                }
                if include_end {
                    if t <= end {
                        return t;
                    }
                } else if t < end {
                    return t;
                }
            }
            date = date
                .succ_opt()
                .expect("calendar date is within chrono's supported range");
        }
    }

    /// Latest working point `<= t`, where both interval starts and ends are working points.
    pub fn snap_backward_point(&self, t: NaiveDateTime) -> NaiveDateTime {
        let mut date = t.date();
        loop {
            for (start, end) in self.day_segments(date).into_iter().rev() {
                if t >= start {
                    return if t <= end { t } else { end };
                }
            }
            date = date
                .pred_opt()
                .expect("calendar date is within chrono's supported range");
        }
    }

    /// Latest valid task start `<= t`. Positive-duration tasks cannot start at the
    /// exclusive end of a working segment, so such a boundary steps back one minute.
    pub fn latest_start_not_after(&self, t: NaiveDateTime, milestone: bool) -> NaiveDateTime {
        let point = self.snap_backward_point(t);
        if milestone || self.is_working_start(point, false) {
            point
        } else {
            point - Duration::minutes(1)
        }
    }

    pub fn is_working_start(&self, t: NaiveDateTime, milestone: bool) -> bool {
        self.snap_forward(t, milestone) == t
    }

    /// Moves `delta` working minutes from arbitrary instant `t`.
    ///
    /// Positive deltas consume working time forward from `t`; negative deltas consume
    /// working time backward from `t`. A zero delta returns `t` unchanged.
    pub fn add_working(&self, t: NaiveDateTime, delta: i64) -> NaiveDateTime {
        if delta == 0 {
            return t;
        }
        if delta < 0 {
            let amount = delta
                .checked_neg()
                .expect("dependency lags are bounded by domain validation");
            return self.retreat_working(t, amount);
        }

        let mut remaining = delta;
        let mut date = t.date();
        let mut cursor = Some(t);
        loop {
            for (start, end) in self.day_segments(date) {
                let from = match cursor {
                    Some(c) if c > start => c,
                    _ => start,
                };
                if from >= end {
                    continue;
                }
                let available = (end - from).num_minutes();
                if remaining <= available {
                    return from + Duration::minutes(remaining);
                }
                remaining -= available;
            }
            cursor = None;
            date = date
                .succ_opt()
                .expect("calendar date is within chrono's supported range");
        }
    }

    /// Returns the instant obtained by consuming `minutes` working minutes backward
    /// from `t`. With zero minutes returns `t`.
    pub fn retreat_working(&self, t: NaiveDateTime, minutes: i64) -> NaiveDateTime {
        if minutes == 0 {
            return t;
        }
        let mut remaining = minutes;
        let mut date = t.date();
        let mut cursor = Some(t);
        loop {
            for (start, end) in self.day_segments(date).into_iter().rev() {
                let upper = match cursor {
                    Some(c) if c < end => c,
                    _ => end,
                };
                if upper <= start {
                    continue;
                }
                let available = (upper - start).num_minutes();
                if remaining <= available {
                    return upper - Duration::minutes(remaining);
                }
                remaining -= available;
            }
            cursor = None;
            date = date
                .pred_opt()
                .expect("calendar date is within chrono's supported range");
        }
    }

    /// Working minutes in the half-open interval `[start, finish)`; zero if equal,
    /// negative if `finish < start`.
    pub fn work_between(&self, start: NaiveDateTime, finish: NaiveDateTime) -> i64 {
        if finish < start {
            return -self.work_between(finish, start);
        }
        if finish == start {
            return 0;
        }
        let mut total = 0;
        let mut date = start.date();
        while date <= finish.date() {
            for (segment_start, segment_end) in self.day_segments(date) {
                let from = start.max(segment_start);
                let to = finish.min(segment_end);
                if to > from {
                    total += (to - from).num_minutes();
                }
            }
            match date.succ_opt() {
                Some(next) => date = next,
                None => break,
            }
        }
        total
    }

    /// Working segments clipped to `[start, finish)`, in chronological order.
    pub fn work_intervals(
        &self,
        start: NaiveDateTime,
        finish: NaiveDateTime,
    ) -> Vec<(NaiveDateTime, NaiveDateTime)> {
        let mut intervals = Vec::new();
        if finish <= start {
            return intervals;
        }
        let mut date = start.date();
        while date <= finish.date() {
            for (segment_start, segment_end) in self.day_segments(date) {
                let from = start.max(segment_start);
                let to = finish.min(segment_end);
                if to > from {
                    intervals.push((from, to));
                }
            }
            match date.succ_opt() {
                Some(next) => date = next,
                None => break,
            }
        }
        intervals
    }

    /// Working segment whose finish window contains `t`: `segment_start < t <= segment_end`.
    fn finish_segment(&self, t: NaiveDateTime) -> Option<(NaiveDateTime, NaiveDateTime)> {
        let mut dates = Vec::with_capacity(2);
        if let Some(previous) = t.date().pred_opt() {
            dates.push(previous);
        }
        dates.push(t.date());
        for date in dates {
            for (start, end) in self.day_segments(date) {
                if start < t && t <= end {
                    return Some((start, end));
                }
            }
        }
        None
    }

    /// Earliest start whose finish is `>= threshold` for a task of `duration_minutes`.
    pub fn start_for_finish_threshold(
        &self,
        threshold: NaiveDateTime,
        duration_minutes: i64,
    ) -> NaiveDateTime {
        if duration_minutes == 0 {
            return self.snap_forward(threshold, true);
        }
        if self.finish_segment(threshold).is_some() {
            return self.retreat_working(threshold, duration_minutes);
        }
        self.snap_forward(threshold, false)
    }

    /// Start producing an exact finish at `target`, if `target` is a valid finish.
    pub fn exact_finish_start(
        &self,
        target: NaiveDateTime,
        duration_minutes: i64,
    ) -> Option<NaiveDateTime> {
        if duration_minutes == 0 {
            if self.snap_forward(target, true) == target {
                Some(target)
            } else {
                None
            }
        } else {
            self.finish_segment(target)
                .map(|_| self.retreat_working(target, duration_minutes))
        }
    }

    /// Latest start that still finishes no later than `latest_finish`.
    pub fn latest_start_for_finish(
        &self,
        latest_finish: NaiveDateTime,
        duration_minutes: i64,
    ) -> NaiveDateTime {
        if duration_minutes == 0 {
            self.snap_backward_point(latest_finish)
        } else {
            self.retreat_working(latest_finish, duration_minutes)
        }
    }

    /// Inverse of applying `lag` to a predecessor anchor for a late successor start.
    pub fn inverse_lag_latest(
        &self,
        late_anchor: NaiveDateTime,
        lag_minutes: i64,
    ) -> NaiveDateTime {
        if lag_minutes >= 0 {
            self.retreat_working(late_anchor, lag_minutes)
        } else {
            self.add_working(late_anchor, -lag_minutes)
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, NaiveDateTime};

    use super::*;
    use domain::{Calendar, CalendarId};

    fn dt(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    }

    fn standard() -> Calendar {
        // Monday 2026-01-05 .. Friday 2026-01-09, weekend 10-11.
        Calendar::standard(CalendarId(1))
    }

    #[test]
    fn snap_forward_skips_weekend() {
        let cal = standard();
        let wc = WorkCalendar::new(&cal);
        assert_eq!(
            wc.snap_forward(dt(2026, 1, 9, 17, 0), false),
            dt(2026, 1, 12, 8, 0)
        );
        assert_eq!(
            wc.snap_forward(dt(2026, 1, 10, 10, 0), false),
            dt(2026, 1, 12, 8, 0)
        );
        assert_eq!(
            wc.snap_forward(dt(2026, 1, 5, 12, 30), false),
            dt(2026, 1, 5, 13, 0)
        );
        assert_eq!(
            wc.snap_forward(dt(2026, 1, 5, 9, 15), false),
            dt(2026, 1, 5, 9, 15)
        );
        // Milestones may coincide with the end of a working segment.
        assert_eq!(
            wc.snap_forward(dt(2026, 1, 9, 17, 0), true),
            dt(2026, 1, 9, 17, 0)
        );
    }

    #[test]
    fn add_working_respects_lunch_and_weekend() {
        let cal = standard();
        let wc = WorkCalendar::new(&cal);
        assert_eq!(
            wc.add_working(dt(2026, 1, 5, 8, 0), 480),
            dt(2026, 1, 5, 17, 0)
        );
        assert_eq!(
            wc.add_working(dt(2026, 1, 5, 11, 0), 120),
            dt(2026, 1, 5, 14, 0)
        );
        assert_eq!(
            wc.add_working(dt(2026, 1, 5, 12, 0), 60),
            dt(2026, 1, 5, 14, 0)
        );
        assert_eq!(
            wc.add_working(dt(2026, 1, 5, 17, 0), 60),
            dt(2026, 1, 6, 9, 0)
        );
        assert_eq!(
            wc.add_working(dt(2026, 1, 9, 16, 30), 60),
            dt(2026, 1, 12, 8, 30)
        );
        assert_eq!(
            wc.add_working(dt(2026, 1, 5, 10, 0), 0),
            dt(2026, 1, 5, 10, 0)
        );
    }

    #[test]
    fn retreat_working_is_the_inverse_on_work_starts() {
        let cal = standard();
        let wc = WorkCalendar::new(&cal);
        assert_eq!(
            wc.retreat_working(dt(2026, 1, 5, 17, 0), 480),
            dt(2026, 1, 5, 8, 0)
        );
        assert_eq!(
            wc.retreat_working(dt(2026, 1, 12, 8, 0), 60),
            dt(2026, 1, 9, 16, 0)
        );
        assert_eq!(
            wc.retreat_working(dt(2026, 1, 5, 14, 0), 120),
            dt(2026, 1, 5, 11, 0)
        );
        assert_eq!(
            wc.retreat_working(dt(2026, 1, 5, 8, 30), 30),
            dt(2026, 1, 5, 8, 0)
        );
        assert_eq!(
            wc.retreat_working(dt(2026, 1, 5, 8, 30), 60),
            dt(2026, 1, 2, 16, 30)
        );

        for (start, minutes) in [
            (dt(2026, 1, 5, 8, 0), 1),
            (dt(2026, 1, 5, 8, 0), 480),
            (dt(2026, 1, 5, 8, 0), 481),
            (dt(2026, 1, 5, 11, 30), 120),
            (dt(2026, 1, 5, 11, 30), 2000),
            (dt(2026, 1, 5, 9, 17), 17),
        ] {
            let finish = wc.add_working(start, minutes);
            assert_eq!(wc.retreat_working(finish, minutes), start);
            assert_eq!(wc.work_between(start, finish), minutes);
        }
    }

    #[test]
    fn negative_working_delta_moves_backwards() {
        let cal = standard();
        let wc = WorkCalendar::new(&cal);
        assert_eq!(
            wc.add_working(dt(2026, 1, 12, 9, 0), -60),
            dt(2026, 1, 12, 8, 0)
        );
        assert_eq!(
            wc.add_working(dt(2026, 1, 5, 17, 0), -15),
            dt(2026, 1, 5, 16, 45)
        );
    }

    #[test]
    fn finish_thresholds_handle_boundaries() {
        let cal = standard();
        let wc = WorkCalendar::new(&cal);
        // Finish at/after Monday 10:00 with 120 minutes -> start Monday 08:00.
        assert_eq!(
            wc.start_for_finish_threshold(dt(2026, 1, 5, 10, 0), 120),
            dt(2026, 1, 5, 8, 0)
        );
        // At Monday 08:00 a positive task cannot finish exactly at the boundary start.
        assert_eq!(
            wc.start_for_finish_threshold(dt(2026, 1, 5, 8, 0), 120),
            dt(2026, 1, 5, 8, 0)
        );
        // During the weekend, the earliest start is Monday 08:00.
        assert_eq!(
            wc.start_for_finish_threshold(dt(2026, 1, 10, 12, 0), 480),
            dt(2026, 1, 12, 8, 0)
        );
        // Exact finish must be a valid finish instant.
        assert_eq!(
            wc.exact_finish_start(dt(2026, 1, 5, 17, 0), 480),
            Some(dt(2026, 1, 5, 8, 0))
        );
        assert_eq!(
            wc.exact_finish_start(dt(2026, 1, 5, 17, 0), 0),
            Some(dt(2026, 1, 5, 17, 0))
        );
        assert_eq!(wc.exact_finish_start(dt(2026, 1, 10, 12, 0), 0), None);
        assert_eq!(
            wc.exact_finish_start(dt(2026, 1, 5, 16, 0), 0),
            Some(dt(2026, 1, 5, 16, 0))
        );
        // A milestone may sit at the end of a working segment.
        assert_eq!(
            wc.start_for_finish_threshold(dt(2026, 1, 5, 17, 0), 0),
            dt(2026, 1, 5, 17, 0)
        );
    }

    #[test]
    fn calendar_exceptions_are_respected() {
        let mut cal = standard();
        let holiday = NaiveDate::from_ymd_opt(2026, 1, 6).unwrap();
        cal.exceptions
            .insert(holiday, domain::DaySchedule::non_working());
        let wc = WorkCalendar::new(&cal);
        assert_eq!(
            wc.add_working(dt(2026, 1, 5, 17, 0), 0),
            dt(2026, 1, 5, 17, 0)
        );
        assert_eq!(
            wc.add_working(dt(2026, 1, 5, 17, 0), 1),
            dt(2026, 1, 7, 8, 1)
        );
        assert_eq!(
            wc.work_between(dt(2026, 1, 5, 8, 0), dt(2026, 1, 7, 17, 0)),
            960
        );
    }

    #[test]
    fn work_between_counts_partial_segments() {
        let cal = standard();
        let wc = WorkCalendar::new(&cal);
        assert_eq!(
            wc.work_between(dt(2026, 1, 5, 8, 0), dt(2026, 1, 5, 17, 0)),
            480
        );
        assert_eq!(
            wc.work_between(dt(2026, 1, 5, 11, 0), dt(2026, 1, 5, 14, 0)),
            120
        );
        assert_eq!(
            wc.work_between(dt(2026, 1, 5, 14, 0), dt(2026, 1, 5, 11, 0)),
            -120
        );
        assert_eq!(
            wc.work_between(dt(2026, 1, 9, 17, 0), dt(2026, 1, 12, 8, 0)),
            0
        );
    }

    #[test]
    fn twenty_four_seven_midnight_boundary() {
        let cal = Calendar::twenty_four_seven(CalendarId(1));
        let wc = WorkCalendar::new(&cal);
        let finish = wc.add_working(dt(2026, 1, 5, 0, 0), 1440);
        assert_eq!(finish, dt(2026, 1, 6, 0, 0));
        assert_eq!(wc.work_between(dt(2026, 1, 5, 0, 0), finish), 1440);
        assert_eq!(wc.retreat_working(finish, 1440), dt(2026, 1, 5, 0, 0));
        assert_eq!(
            wc.start_for_finish_threshold(finish, 1440),
            dt(2026, 1, 5, 0, 0)
        );
    }
}
