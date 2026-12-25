use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

use crate::CalendarId;

/// Number of minutes in one civil day.
pub const MINUTES_PER_DAY: u16 = 24 * 60;

/// A half-open working interval `[start_minute, end_minute)` within a civil day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkInterval {
    pub start_minute: u16,
    pub end_minute: u16,
}

impl WorkInterval {
    /// Creates an interval if it lies within a day and has positive length.
    pub fn try_new(start_minute: u16, end_minute: u16) -> Result<Self, &'static str> {
        if start_minute >= end_minute {
            return Err("interval start must be before interval end");
        }
        if end_minute > MINUTES_PER_DAY {
            return Err("interval end must not exceed 24:00");
        }
        Ok(Self {
            start_minute,
            end_minute,
        })
    }

    pub fn duration_minutes(self) -> u16 {
        self.end_minute - self.start_minute
    }
}

/// Working intervals for one weekday or one calendar exception date.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaySchedule {
    pub intervals: Vec<WorkInterval>,
}

impl DaySchedule {
    pub fn non_working() -> Self {
        Self::default()
    }

    /// Builds a validated day schedule. Intervals must be sorted and non-overlapping.
    pub fn try_new(intervals: impl IntoIterator<Item = (u16, u16)>) -> Result<Self, &'static str> {
        let intervals = intervals
            .into_iter()
            .map(|(start, end)| WorkInterval::try_new(start, end))
            .collect::<Result<Vec<_>, _>>()?;
        let schedule = Self { intervals };
        validate_day_schedule(&schedule)?;
        Ok(schedule)
    }

    pub fn is_working_day(&self) -> bool {
        !self.intervals.is_empty()
    }

    pub fn total_minutes(&self) -> u16 {
        self.intervals
            .iter()
            .map(|interval| interval.duration_minutes())
            .sum()
    }
}

/// Returns a human-readable problem with a day schedule, if any.
pub fn validate_day_schedule(schedule: &DaySchedule) -> Result<(), &'static str> {
    let mut previous_end = 0u16;
    for interval in &schedule.intervals {
        if interval.start_minute >= interval.end_minute {
            return Err("interval start must be before interval end");
        }
        if interval.end_minute > MINUTES_PER_DAY {
            return Err("interval end must not exceed 24:00");
        }
        if interval.start_minute < previous_end {
            return Err("intervals must be sorted and non-overlapping");
        }
        previous_end = interval.end_minute;
    }
    Ok(())
}

/// A weekly working calendar with optional date-specific exceptions.
///
/// Weeks are indexed from Monday (`0`) to Sunday (`6`). An exception replaces the
/// recurring weekday schedule for that exact date; an exception with no intervals is
/// a holiday.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Calendar {
    pub id: CalendarId,
    pub name: String,
    pub week: [DaySchedule; 7],
    #[serde(default)]
    pub exceptions: BTreeMap<NaiveDate, DaySchedule>,
}

impl Calendar {
    /// Standard five-day, eight-hour working calendar: Mon-Fri, 08:00-12:00 and 13:00-17:00.
    pub fn standard(id: CalendarId) -> Self {
        let workday = DaySchedule::try_new([(8 * 60, 12 * 60), (13 * 60, 17 * 60)])
            .expect("the standard working day is valid");
        let weekend = DaySchedule::non_working();
        Self {
            id,
            name: "Standard (Mon-Fri, 8h/day)".to_owned(),
            week: [
                workday.clone(),
                workday.clone(),
                workday.clone(),
                workday.clone(),
                workday,
                weekend.clone(),
                weekend,
            ],
            exceptions: BTreeMap::new(),
        }
    }

    /// Seven-day, twenty-four-hour calendar. Useful for continuous processes.
    pub fn twenty_four_seven(id: CalendarId) -> Self {
        let workday = DaySchedule::try_new([(0, MINUTES_PER_DAY)]).expect("a 24-hour day is valid");
        Self {
            id,
            name: "24x7".to_owned(),
            week: std::array::from_fn(|_| workday.clone()),
            exceptions: BTreeMap::new(),
        }
    }

    /// Schedule for a specific civil date, taking exceptions into account.
    pub fn day_schedule(&self, date: NaiveDate) -> &DaySchedule {
        if let Some(exception) = self.exceptions.get(&date) {
            return exception;
        }
        &self.week[date.weekday().num_days_from_monday() as usize]
    }

    pub fn working_minutes_on(&self, date: NaiveDate) -> u16 {
        self.day_schedule(date).total_minutes()
    }

    pub fn is_working_day(&self, date: NaiveDate) -> bool {
        self.day_schedule(date).is_working_day()
    }

    /// Weekly schedule must contain at least one working day, otherwise scheduling
    /// could never terminate after the last exception date.
    pub fn has_working_week(&self) -> bool {
        self.week.iter().any(DaySchedule::is_working_day)
    }

    pub fn weekday_name(index: usize) -> &'static str {
        match index {
            0 => "Monday",
            1 => "Tuesday",
            2 => "Wednesday",
            3 => "Thursday",
            4 => "Friday",
            5 => "Saturday",
            6 => "Sunday",
            _ => "Unknown day",
        }
    }

    pub fn weekday_index(weekday: Weekday) -> usize {
        weekday.num_days_from_monday() as usize
    }
}
