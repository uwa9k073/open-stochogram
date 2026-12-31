use chrono::{NaiveDate, NaiveDateTime};
use domain::TaskId;
use gpui::App;
use scheduler::TaskSchedule;

use crate::components::text_input::TextInput;

pub(crate) fn fmt_dt(dt: NaiveDateTime) -> String {
    dt.format("%Y-%m-%d %H:%M").to_string()
}

pub(crate) fn fmt_short_dt(dt: NaiveDateTime) -> String {
    dt.format("%b %d, %Y %H:%M").to_string()
}

pub(crate) fn fmt_minutes(minutes: i64) -> String {
    let sign = if minutes < 0 { "-" } else { "" };
    let minutes = minutes.abs();
    let hours = minutes / 60;
    let mins = minutes % 60;
    match (hours, mins) {
        (0, m) => format!("{sign}{m}m"),
        (h, 0) => format!("{sign}{h}h"),
        (h, m) => format!("{sign}{h}h {m}m"),
    }
}

pub(crate) fn fmt_float(task: &TaskSchedule) -> String {
    match task.total_float_minutes {
        Some(minutes) => format!("float {}", fmt_minutes(minutes)),
        None => "float unavailable (mixed calendars)".to_owned(),
    }
}

pub(crate) fn parse_date(text: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map_err(|_| format!("expected date YYYY-MM-DD, got '{}'", text.trim()))
}

pub(crate) fn parse_datetime(text: &str) -> Result<NaiveDateTime, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("enter a date as YYYY-MM-DD HH:MM".to_owned());
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M") {
        return Ok(dt);
    }
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Ok(date.and_hms_opt(0, 0, 0).expect("midnight is valid"));
    }
    Err(format!(
        "expected date/time YYYY-MM-DD HH:MM, got '{}'",
        text
    ))
}

pub(crate) fn parse_optional_task_id(text: &str) -> Result<Option<TaskId>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<u64>()
        .map(|id| Some(TaskId(id)))
        .map_err(|_| format!("expected a numeric task id, got '{}'", text))
}

pub(crate) fn parse_task_id(text: &str) -> Result<TaskId, String> {
    parse_optional_task_id(text)?.ok_or_else(|| "enter a task id".to_owned())
}

pub(crate) fn parse_i64(text: &str, what: &str) -> Result<i64, String> {
    text.trim()
        .parse::<i64>()
        .map_err(|_| format!("expected a whole number of {what}, got '{}'", text.trim()))
}

pub(crate) fn parse_u32(text: &str, what: &str) -> Result<u32, String> {
    text.trim()
        .parse::<u32>()
        .map_err(|_| format!("expected a whole number of {what}, got '{}'", text.trim()))
}

pub(crate) fn parse_percent(text: &str) -> Result<u32, String> {
    let text = text.trim().trim_end_matches('%');
    parse_u32(text, "percent")
}

pub(crate) fn input_text(input: &gpui::Entity<TextInput>, cx: &App) -> String {
    input.read(cx).content().trim().to_owned()
}
