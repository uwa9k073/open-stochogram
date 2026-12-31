use std::collections::HashMap;
use std::rc::Rc;

use chrono::{Datelike, Duration as ChronoDuration, NaiveDate, Weekday};
use domain::{DependencyType, Project, TaskId};
use gpui::{Bounds, PathBuilder, Window, fill, point, px, rgb, size};
use scheduler::Schedule;

use crate::constants::{GANTT_LEFT_PAD, ROW_HEIGHT};

const GANTT_TRAILING_DAYS: f32 = 7.0;
const GANTT_MIN_TIMELINE_DAYS: f32 = 21.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GanttUnit {
    Year,
    Quarter,
    Month,
    Week,
    Day,
    Hour,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GanttScale {
    YearsQuarters,
    YearsMonths,
    MonthsWeeks,
    WeeksDays,
    DaysHours,
}

impl GanttScale {
    pub(crate) const ALL: [Self; 5] = [
        Self::YearsQuarters,
        Self::YearsMonths,
        Self::MonthsWeeks,
        Self::WeeksDays,
        Self::DaysHours,
    ];

    fn index(self) -> usize {
        match self {
            Self::YearsQuarters => 0,
            Self::YearsMonths => 1,
            Self::MonthsWeeks => 2,
            Self::WeeksDays => 3,
            Self::DaysHours => 4,
        }
    }

    pub(crate) fn pixels_per_day(self) -> f32 {
        match self {
            Self::YearsQuarters => 4.0,
            Self::YearsMonths => 8.0,
            Self::MonthsWeeks => 16.0,
            Self::WeeksDays => 32.0,
            Self::DaysHours => 96.0,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::YearsQuarters => "Year / Quarter",
            Self::YearsMonths => "Year / Month",
            Self::MonthsWeeks => "Month / Week",
            Self::WeeksDays => "Week / Day",
            Self::DaysHours => "Day / Hour",
        }
    }

    pub(crate) fn major_unit(self) -> GanttUnit {
        match self {
            Self::YearsQuarters | Self::YearsMonths => GanttUnit::Year,
            Self::MonthsWeeks => GanttUnit::Month,
            Self::WeeksDays => GanttUnit::Week,
            Self::DaysHours => GanttUnit::Day,
        }
    }

    pub(crate) fn minor_unit(self) -> GanttUnit {
        match self {
            Self::YearsQuarters => GanttUnit::Quarter,
            Self::YearsMonths => GanttUnit::Month,
            Self::MonthsWeeks => GanttUnit::Week,
            Self::WeeksDays => GanttUnit::Day,
            Self::DaysHours => GanttUnit::Hour,
        }
    }

    pub(crate) fn zoom_in(self) -> Self {
        Self::ALL[(self.index() + 1).min(Self::ALL.len() - 1)]
    }

    pub(crate) fn zoom_out(self) -> Self {
        Self::ALL[self.index().saturating_sub(1)]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GanttHeaderSegment {
    pub(crate) label: String,
    pub(crate) left: f32,
    pub(crate) width: f32,
    pub(crate) weekend: bool,
}

#[derive(Clone)]
pub(crate) struct GanttBar {
    pub(crate) row: usize,
    pub(crate) start_minute: f64,
    pub(crate) finish_minute: f64,
    pub(crate) is_summary: bool,
    pub(crate) is_milestone: bool,
    pub(crate) critical: bool,
}

#[derive(Clone)]
pub(crate) struct GanttConnector {
    pub(crate) from_row: usize,
    pub(crate) from_minute: f64,
    pub(crate) to_row: usize,
    pub(crate) to_minute: f64,
}

pub(crate) struct GanttData {
    pub(crate) origin_date: NaiveDate,
    pub(crate) pixels_per_day: f32,
    pub(crate) offset_days: f32,
    pub(crate) selected_row: Option<usize>,
    pub(crate) bars: Vec<GanttBar>,
    pub(crate) connectors: Vec<GanttConnector>,
}

pub(crate) fn build_gantt_data(
    project: &Project,
    schedule: &Schedule,
    selected_task: Option<TaskId>,
    pixels_per_day: f32,
    offset_days: f32,
) -> Rc<GanttData> {
    let rows = project.wbs_rows();
    let row_index: HashMap<TaskId, usize> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| (row.id, index))
        .collect();
    let origin_dt = project
        .start_date
        .and_hms_opt(0, 0, 0)
        .expect("midnight is valid");
    let mut bars = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        if let Some(task) = schedule.task(row.id) {
            bars.push(GanttBar {
                row: index,
                start_minute: (task.start - origin_dt).num_minutes() as f64,
                finish_minute: (task.finish - origin_dt).num_minutes() as f64,
                is_summary: task.is_summary,
                is_milestone: task.is_milestone,
                critical: task.critical,
            });
        }
    }
    let mut connectors = Vec::with_capacity(project.dependencies.len());
    for dependency in &project.dependencies {
        let (Some(&from_row), Some(&to_row)) = (
            row_index.get(&dependency.predecessor),
            row_index.get(&dependency.successor),
        ) else {
            continue;
        };
        let (Some(pred), Some(succ)) = (
            schedule.task(dependency.predecessor),
            schedule.task(dependency.successor),
        ) else {
            continue;
        };
        let (from, to) = match dependency.kind {
            DependencyType::FinishToStart => (pred.finish, succ.start),
            DependencyType::StartToStart => (pred.start, succ.start),
            DependencyType::FinishToFinish => (pred.finish, succ.finish),
            DependencyType::StartToFinish => (pred.start, succ.finish),
        };
        connectors.push(GanttConnector {
            from_row,
            from_minute: (from - origin_dt).num_minutes() as f64,
            to_row,
            to_minute: (to - origin_dt).num_minutes() as f64,
        });
    }
    let selected_row = selected_task.and_then(|id| row_index.get(&id).copied());
    Rc::new(GanttData {
        origin_date: project.start_date,
        pixels_per_day,
        offset_days,
        selected_row,
        bars,
        connectors,
    })
}

pub(crate) fn gantt_x_value(data: &GanttData, minute: f64) -> f32 {
    GANTT_LEFT_PAD + (minute as f32 / 1440.0 - data.offset_days) * data.pixels_per_day
}

pub(crate) fn timeline_content_width(data: &GanttData) -> f32 {
    let ppd = data.pixels_per_day.max(1.0);
    let last_finish_day = data
        .bars
        .iter()
        .map(|bar| bar.finish_minute as f32 / 1440.0)
        .fold(0.0, f32::max);
    let days =
        (last_finish_day.ceil().max(0.0) + 1.0 + GANTT_TRAILING_DAYS).max(GANTT_MIN_TIMELINE_DAYS);
    GANTT_LEFT_PAD + days * ppd
}

pub(crate) fn timeline_max_offset_days(data: &GanttData, viewport_width: f32) -> f32 {
    let ppd = data.pixels_per_day.max(1.0);
    ((timeline_content_width(data) - viewport_width.max(0.0)) / ppd).max(0.0)
}

pub(crate) fn is_weekend(date: NaiveDate) -> bool {
    matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
}

pub(crate) fn gantt_month_label(date: NaiveDate) -> String {
    date.format("%B %Y").to_string()
}

fn gantt_month_name(date: NaiveDate) -> String {
    date.format("%B").to_string()
}

fn gantt_week_label(date: NaiveDate) -> String {
    format!("{} {}", date.format("%b"), date.day())
}

fn gantt_week_title(date: NaiveDate) -> String {
    format!("{} {}, {}", date.format("%B"), date.day(), date.year())
}

fn weekday_short(date: NaiveDate) -> &'static str {
    match date.weekday() {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

fn weekday_compact(date: NaiveDate) -> &'static str {
    match date.weekday() {
        Weekday::Mon => "Mo",
        Weekday::Tue => "Tu",
        Weekday::Wed => "We",
        Weekday::Thu => "Th",
        Weekday::Fri => "Fr",
        Weekday::Sat => "Sa",
        Weekday::Sun => "Su",
    }
}

pub(crate) fn gantt_day_title(date: NaiveDate) -> String {
    format!(
        "{} {} {} {}",
        weekday_short(date),
        date.day(),
        date.format("%b"),
        date.year()
    )
}

pub(crate) fn gantt_day_header_label(date: NaiveDate, pixels_per_day: f32) -> String {
    let short = weekday_short(date);
    let compact = weekday_compact(date);
    if pixels_per_day >= 48.0 {
        format!("{short} {}", date.day())
    } else if pixels_per_day >= 24.0 {
        short.to_owned()
    } else {
        compact.to_owned()
    }
}

fn month_starts(first: NaiveDate, last: NaiveDate) -> Vec<(NaiveDate, u32)> {
    let mut months = Vec::new();
    let mut year = first.year();
    let mut month = first.month();
    while let Some(start) = NaiveDate::from_ymd_opt(year, month, 1) {
        if start > last {
            break;
        }
        let (next_year, next_month) = if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        };
        let next = NaiveDate::from_ymd_opt(next_year, next_month, 1).expect("month start is valid");
        months.push((start, (next - start).num_days() as u32));
        year = next_year;
        month = next_month;
    }
    months
}

fn visible_bounds(
    origin_date: NaiveDate,
    offset_days: f32,
    ppd: f32,
    width: f32,
) -> (NaiveDate, NaiveDate) {
    let first_day = (offset_days - GANTT_LEFT_PAD / ppd).floor() as i32 - 1;
    let last_day = (offset_days + width.max(0.0) / ppd).ceil() as i32 + 2;
    (
        origin_date + ChronoDuration::days(first_day as i64),
        origin_date + ChronoDuration::days(last_day as i64),
    )
}

fn segment_x(origin_date: NaiveDate, date: NaiveDate, offset_days: f32, ppd: f32) -> f32 {
    GANTT_LEFT_PAD + ((date - origin_date).num_days() as f32 - offset_days) * ppd
}

fn push_segment(
    segments: &mut Vec<GanttHeaderSegment>,
    label: String,
    start_x: f32,
    segment_width: f32,
    width: f32,
    weekend: bool,
) {
    let left = start_x.max(GANTT_LEFT_PAD);
    let right = (start_x + segment_width).min(width);
    if right > left + 0.01 {
        segments.push(GanttHeaderSegment {
            label,
            left,
            width: right - left,
            weekend,
        });
    }
}

fn year_segments(
    origin_date: NaiveDate,
    offset_days: f32,
    ppd: f32,
    width: f32,
) -> Vec<GanttHeaderSegment> {
    let (first, last) = visible_bounds(origin_date, offset_days, ppd, width);
    let mut segments = Vec::new();
    for year in first.year()..=last.year() {
        let start = NaiveDate::from_ymd_opt(year, 1, 1).expect("year start is valid");
        let next = NaiveDate::from_ymd_opt(year + 1, 1, 1).expect("next year start is valid");
        let days = (next - start).num_days() as f32;
        let x = segment_x(origin_date, start, offset_days, ppd);
        push_segment(&mut segments, year.to_string(), x, days * ppd, width, false);
    }
    segments
}

fn quarter_segments(
    origin_date: NaiveDate,
    offset_days: f32,
    ppd: f32,
    width: f32,
) -> Vec<GanttHeaderSegment> {
    let (first, last) = visible_bounds(origin_date, offset_days, ppd, width);
    let mut segments = Vec::new();
    let mut year = first.year();
    let mut quarter = (first.month() - 1) / 3 + 1;
    loop {
        let start_month = (quarter - 1) * 3 + 1;
        let Some(start) = NaiveDate::from_ymd_opt(year, start_month, 1) else {
            break;
        };
        if start > last {
            break;
        }
        let (next_year, next_quarter) = if quarter == 4 {
            (year + 1, 1)
        } else {
            (year, quarter + 1)
        };
        let next_month = (next_quarter - 1) * 3 + 1;
        let next =
            NaiveDate::from_ymd_opt(next_year, next_month, 1).expect("next quarter start is valid");
        let days = (next - start).num_days() as f32;
        let x = segment_x(origin_date, start, offset_days, ppd);
        push_segment(
            &mut segments,
            format!("Q{quarter}"),
            x,
            days * ppd,
            width,
            false,
        );
        year = next_year;
        quarter = next_quarter;
    }
    segments
}

fn month_segments(
    origin_date: NaiveDate,
    offset_days: f32,
    ppd: f32,
    width: f32,
    with_year: bool,
) -> Vec<GanttHeaderSegment> {
    let (first, last) = visible_bounds(origin_date, offset_days, ppd, width);
    let mut segments = Vec::new();
    for (start, days) in month_starts(first, last) {
        let label = if with_year {
            gantt_month_label(start)
        } else {
            gantt_month_name(start)
        };
        let x = segment_x(origin_date, start, offset_days, ppd);
        push_segment(&mut segments, label, x, days as f32 * ppd, width, false);
    }
    segments
}

fn week_segments(
    origin_date: NaiveDate,
    offset_days: f32,
    ppd: f32,
    width: f32,
    full_title: bool,
) -> Vec<GanttHeaderSegment> {
    let (first, last) = visible_bounds(origin_date, offset_days, ppd, width);
    let offset_from_monday = first.weekday().num_days_from_monday() as i64;
    let mut start = first - ChronoDuration::days(offset_from_monday);
    let mut segments = Vec::new();
    while start <= last {
        let x = segment_x(origin_date, start, offset_days, ppd);
        let label = if full_title {
            gantt_week_title(start)
        } else {
            gantt_week_label(start)
        };
        push_segment(&mut segments, label, x, 7.0 * ppd, width, false);
        start += ChronoDuration::days(7);
    }
    segments
}

fn day_segments(
    origin_date: NaiveDate,
    offset_days: f32,
    ppd: f32,
    width: f32,
    full_title: bool,
) -> Vec<GanttHeaderSegment> {
    let first_day = ((offset_days - GANTT_LEFT_PAD / ppd).floor() as i32).max(0);
    let last_day = (offset_days + width / ppd).ceil() as i32 + 1;
    let mut segments = Vec::new();
    for day_index in first_day..=last_day {
        let date = origin_date + ChronoDuration::days(day_index as i64);
        let x = GANTT_LEFT_PAD + (day_index as f32 - offset_days) * ppd;
        let label = if full_title {
            gantt_day_title(date)
        } else {
            gantt_day_header_label(date, ppd)
        };
        push_segment(&mut segments, label, x, ppd, width, is_weekend(date));
    }
    segments
}

fn hour_segments(
    origin_date: NaiveDate,
    offset_days: f32,
    ppd: f32,
    width: f32,
) -> Vec<GanttHeaderSegment> {
    let first_day = ((offset_days - GANTT_LEFT_PAD / ppd).floor() as i32).max(0);
    let last_day = (offset_days + width / ppd).ceil() as i32 + 1;
    let mut segments = Vec::new();
    for day_index in first_day..=last_day {
        let date = origin_date + ChronoDuration::days(day_index as i64);
        let day_x = GANTT_LEFT_PAD + (day_index as f32 - offset_days) * ppd;
        let weekend = is_weekend(date);
        for block in 0..4 {
            let start_x = day_x + ppd * (block as f32 * 6.0 / 24.0);
            push_segment(
                &mut segments,
                format!("{:02}", block * 6),
                start_x,
                ppd * 0.25,
                width,
                weekend,
            );
        }
    }
    segments
}

pub(crate) fn gantt_major_segments(
    origin_date: NaiveDate,
    offset_days: f32,
    width: f32,
    scale: GanttScale,
) -> Vec<GanttHeaderSegment> {
    if width <= GANTT_LEFT_PAD {
        return Vec::new();
    }
    let ppd = scale.pixels_per_day();
    match scale {
        GanttScale::YearsQuarters | GanttScale::YearsMonths => {
            year_segments(origin_date, offset_days, ppd, width)
        }
        GanttScale::MonthsWeeks => month_segments(origin_date, offset_days, ppd, width, true),
        GanttScale::WeeksDays => week_segments(origin_date, offset_days, ppd, width, true),
        GanttScale::DaysHours => day_segments(origin_date, offset_days, ppd, width, true),
    }
}

pub(crate) fn gantt_minor_segments(
    origin_date: NaiveDate,
    offset_days: f32,
    width: f32,
    scale: GanttScale,
) -> Vec<GanttHeaderSegment> {
    if width <= GANTT_LEFT_PAD {
        return Vec::new();
    }
    let ppd = scale.pixels_per_day();
    match scale {
        GanttScale::YearsQuarters => quarter_segments(origin_date, offset_days, ppd, width),
        GanttScale::YearsMonths => month_segments(origin_date, offset_days, ppd, width, false),
        GanttScale::MonthsWeeks => week_segments(origin_date, offset_days, ppd, width, false),
        GanttScale::WeeksDays => day_segments(origin_date, offset_days, ppd, width, false),
        GanttScale::DaysHours => hour_segments(origin_date, offset_days, ppd, width),
    }
}

pub(crate) fn paint_gantt(
    bounds: Bounds<gpui::Pixels>,
    scroll_y: f32,
    data: &GanttData,
    scale: GanttScale,
    window: &mut Window,
) {
    let left = bounds.origin.x.as_f32();
    let top = bounds.origin.y.as_f32();
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    if width <= 0.0 || height <= 0.0 {
        return;
    }

    let visible_first = ((-scroll_y) / ROW_HEIGHT).floor().max(0.0) as usize;
    let visible_last = ((-scroll_y + height) / ROW_HEIGHT).ceil().max(0.0) as usize + 1;

    if let Some(selected_row) = data.selected_row
        && selected_row >= visible_first
        && selected_row <= visible_last
    {
        let y = top + scroll_y + selected_row as f32 * ROW_HEIGHT;
        window.paint_quad(fill(
            Bounds::new(point(px(left), px(y)), size(px(width), px(ROW_HEIGHT))),
            rgb(0xEFF6FF),
        ));
    }

    let ppd = data.pixels_per_day.max(1.0);
    let first_day = ((data.offset_days - GANTT_LEFT_PAD / ppd).floor() as i32 - 1).max(0);
    let last_day = ((data.offset_days + width / ppd).ceil() as i32 + 2).min(first_day + 2000);
    let weekend_tint = rgb(0x475569).alpha(0.15);
    for day_index in first_day..=last_day {
        let date = data.origin_date + ChronoDuration::days(day_index as i64);
        let x = left + GANTT_LEFT_PAD + (day_index as f32 - data.offset_days) * ppd;
        if is_weekend(date) {
            window.paint_quad(fill(
                Bounds::new(point(px(x), px(top)), size(px(ppd), px(height))),
                weekend_tint,
            ));
        }
        let major_boundary = match scale.major_unit() {
            GanttUnit::Year => date.month() == 1 && date.day() == 1,
            GanttUnit::Quarter => date.month() == 1 && date.day() == 1,
            GanttUnit::Month => date.day() == 1,
            GanttUnit::Week => date.weekday() == Weekday::Mon,
            GanttUnit::Day => true,
            GanttUnit::Hour => false,
        };
        let minor_boundary = match scale.minor_unit() {
            GanttUnit::Year => date.month() == 1 && date.day() == 1,
            GanttUnit::Quarter => date.day() == 1 && matches!(date.month(), 1 | 4 | 7 | 10),
            GanttUnit::Month => date.day() == 1,
            GanttUnit::Week => date.weekday() == Weekday::Mon,
            GanttUnit::Day => true,
            GanttUnit::Hour => false,
        };
        if major_boundary || minor_boundary {
            let line_color = if major_boundary {
                rgb(0xCBD5E1)
            } else {
                rgb(0xD8DEE8)
            };
            window.paint_quad(fill(
                Bounds::new(point(px(x), px(top)), size(px(1.0), px(height))),
                line_color,
            ));
        }
        if scale.minor_unit() == GanttUnit::Hour {
            for step in 1..4 {
                let hour_x = x + ppd * (step as f32 * 6.0 / 24.0);
                window.paint_quad(fill(
                    Bounds::new(point(px(hour_x), px(top)), size(px(1.0), px(height))),
                    rgb(0xE2E8F0),
                ));
            }
        }
    }

    for row in visible_first..=visible_last {
        let y = top + scroll_y + row as f32 * ROW_HEIGHT + ROW_HEIGHT;
        if y < top || y > top + height {
            continue;
        }
        window.paint_quad(fill(
            Bounds::new(point(px(left), px(y)), size(px(width), px(1.0))),
            rgb(0xCBD5E1),
        ));
    }

    // Dependency connectors behind the bars.
    for connector in &data.connectors {
        let y1 = top + scroll_y + (connector.from_row as f32 + 0.5) * ROW_HEIGHT;
        let y2 = top + scroll_y + (connector.to_row as f32 + 0.5) * ROW_HEIGHT;
        if (y1 < top - ROW_HEIGHT && y2 < top - ROW_HEIGHT)
            || (y1 > top + height + ROW_HEIGHT && y2 > top + height + ROW_HEIGHT)
        {
            continue;
        }
        let x1 = left + gantt_x_value(data, connector.from_minute);
        let x2 = left + gantt_x_value(data, connector.to_minute);
        let mid_x = if x2 >= x1 + 12.0 {
            x2 - 10.0
        } else {
            x1 + 12.0
        };
        let color = rgb(0x94A3B8);
        let h_line = |window: &mut Window, xa: f32, xb: f32, y: f32| {
            let (from, to) = if xa <= xb { (xa, xb) } else { (xb, xa) };
            if (to - from).abs() >= 0.5 {
                window.paint_quad(fill(
                    Bounds::new(point(px(from), px(y - 0.5)), size(px(to - from), px(1.0))),
                    color,
                ));
            }
        };
        h_line(window, x1, mid_x, y1);
        let (vfrom, vto) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
        if (vto - vfrom).abs() >= 0.5 {
            window.paint_quad(fill(
                Bounds::new(
                    point(px(mid_x - 0.5), px(vfrom)),
                    size(px(1.0), px(vto - vfrom)),
                ),
                color,
            ));
        }
        h_line(window, mid_x, x2, y2);
    }

    for bar in &data.bars {
        if bar.row < visible_first || bar.row > visible_last {
            continue;
        }
        let y_center = top + scroll_y + (bar.row as f32 + 0.5) * ROW_HEIGHT;
        if y_center < top - ROW_HEIGHT || y_center > top + height + ROW_HEIGHT {
            continue;
        }
        let x1 = left + gantt_x_value(data, bar.start_minute);
        let x2 = left + gantt_x_value(data, bar.finish_minute);

        if bar.is_milestone && !bar.is_summary {
            let cx = x1;
            let radius = 6.0;
            let mut builder = PathBuilder::fill();
            builder.add_polygon(
                &[
                    point(px(cx), px(y_center - radius)),
                    point(px(cx + radius), px(y_center)),
                    point(px(cx), px(y_center + radius)),
                    point(px(cx - radius), px(y_center)),
                ],
                true,
            );
            if let Ok(path) = builder.build() {
                let color = if bar.critical {
                    rgb(0xDC2626)
                } else {
                    rgb(0x7C3AED)
                };
                window.paint_path(path, color);
            }
            continue;
        }

        let bar_width = (x2 - x1).max(3.0);
        if bar.is_summary {
            let height = 7.0;
            let color = if bar.critical {
                rgb(0xDC2626)
            } else {
                rgb(0x475569)
            };
            window.paint_quad(fill(
                Bounds::new(
                    point(px(x1), px(y_center - height / 2.0)),
                    size(px(bar_width), px(height)),
                ),
                color,
            ));
            // Small summary end caps.
            window.paint_quad(fill(
                Bounds::new(point(px(x1), px(y_center - 6.0)), size(px(3.0), px(12.0))),
                color,
            ));
            window.paint_quad(fill(
                Bounds::new(
                    point(px(x2 - 3.0), px(y_center - 6.0)),
                    size(px(3.0), px(12.0)),
                ),
                color,
            ));
        } else {
            let height = 16.0;
            let color = if bar.critical {
                rgb(0xEF4444)
            } else {
                rgb(0x3B82F6)
            };
            window.paint_quad(fill(
                Bounds::new(
                    point(px(x1), px(y_center - height / 2.0)),
                    size(px(bar_width), px(height)),
                ),
                color,
            ));
        }
    }
}
