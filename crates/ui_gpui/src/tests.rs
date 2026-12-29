use app::{Command, Document};
use chrono::NaiveDate;
use domain::{ConstraintType, DependencyType, TaskId};
use gpui::{ScrollDelta, ScrollEvent, TestAppContext, point, px};

use crate::components::task_inspector::next_constraint;
use crate::constants::{GANTT_LEFT_PAD, ROW_HEIGHT};
use crate::formatting::{
    parse_date, parse_datetime, parse_optional_task_id, parse_percent, parse_task_id,
};
use crate::gantt::{GanttData, build_gantt_data, gantt_x_value};

#[test]
fn constraint_cycle_visits_every_type() {
    let mut current = ConstraintType::AsSoonAsPossible;
    let mut seen = Vec::new();
    for _ in 0..7 {
        seen.push(current);
        current = next_constraint(current);
    }
    assert_eq!(current, ConstraintType::AsSoonAsPossible);
    assert_eq!(seen.len(), 7);
}

#[test]
fn date_and_number_parsers_report_clear_errors() {
    assert_eq!(
        parse_date("2026-01-05").unwrap(),
        NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()
    );
    assert!(parse_date("05.01.2026").is_err());
    assert_eq!(
        parse_datetime("2026-01-05 08:30").unwrap(),
        NaiveDate::from_ymd_opt(2026, 1, 5)
            .unwrap()
            .and_hms_opt(8, 30, 0)
            .unwrap()
    );
    assert_eq!(
        parse_datetime("2026-01-05").unwrap(),
        NaiveDate::from_ymd_opt(2026, 1, 5)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    );
    assert_eq!(parse_percent("75%").unwrap(), 75);
    assert!(parse_task_id("").is_err());
    assert_eq!(parse_optional_task_id("  ").unwrap(), None);
    assert_eq!(parse_optional_task_id("42").unwrap(), Some(TaskId(42)));
}

#[test]
fn gantt_x_maps_dates_with_zoom_and_offset() {
    let data = GanttData {
        origin_date: NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(),
        pixels_per_day: 32.0,
        offset_days: 0.0,
        selected_row: None,
        bars: vec![],
        connectors: vec![],
    };
    assert_eq!(gantt_x_value(&data, 0.0), GANTT_LEFT_PAD);
    assert_eq!(gantt_x_value(&data, 1440.0), GANTT_LEFT_PAD + 32.0);
    let shifted = GanttData {
        offset_days: 2.0,
        ..data
    };
    assert_eq!(gantt_x_value(&shifted, 2.0 * 1440.0), GANTT_LEFT_PAD);
}

#[test]
fn gantt_bar_building_maps_schedule_to_rows() {
    let mut document =
        Document::new("Gantt", NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()).unwrap();
    let first = document.add_task("A", 480, None).unwrap();
    let second = document.add_task("B", 480, None).unwrap();
    document
        .apply(Command::AddDependency {
            predecessor: first,
            successor: second,
            kind: DependencyType::FinishToStart,
            lag_minutes: 0,
        })
        .unwrap();

    let data = build_gantt_data(
        document.project(),
        document.schedule(),
        Some(second),
        32.0,
        0.0,
    );
    assert_eq!(
        data.origin_date,
        NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()
    );
    assert_eq!(data.selected_row, Some(1));
    assert_eq!(data.bars.len(), 2);
    assert_eq!((data.bars[0].row, data.bars[1].row), (0, 1));
    assert_eq!(data.bars[0].start_minute, 480.0);
    assert_eq!(data.bars[0].finish_minute, 1020.0);
    assert_eq!(data.bars[1].start_minute, 1920.0);
    assert_eq!(data.connectors.len(), 1);
    assert_eq!(
        (data.connectors[0].from_row, data.connectors[0].to_row),
        (0, 1)
    );
    assert_eq!(data.connectors[0].from_minute, 1020.0);
    assert_eq!(data.connectors[0].to_minute, 1920.0);
}

#[gpui::test]
fn last_task_is_visible_when_scrolling_over_gantt(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = crate::app::AppView::new(cx);
        let mut document =
            Document::new("Many tasks", NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()).unwrap();
        for group in 0..17 {
            let parent = document
                .add_task(format!("Summary {group}"), 480, None)
                .unwrap();
            for task in 0..4 {
                document
                    .add_task(format!("Task {group}.{task}"), 480, Some(parent))
                    .unwrap();
            }
        }
        view.document = document;
        view
    });

    let gantt_data = cx.update(|_, app| view.read(app).gantt_data());
    assert_eq!(gantt_data.bars.len(), 85);
    assert_eq!(gantt_data.bars.last().unwrap().row, 84);

    let scroll = cx.update(|_, app| view.read(app).table_scroll.clone());
    let handle = scroll.0.borrow().base_handle.clone();
    let max_offset = handle.max_offset();
    assert!(max_offset.y > px(0.));
    let gantt = cx.debug_bounds("gantt-body").unwrap();
    for _ in 0..100 {
        cx.simulate_event(ScrollEvent {
            position: point(
                gantt.origin.x + gantt.size.width / 2.0,
                gantt.origin.y + gantt.size.height / 2.0,
            ),
            delta: ScrollDelta::Pixels(point(px(0.), px(-36.))),
            ..Default::default()
        });
    }
    cx.run_until_parked();

    let body = cx.debug_bounds("task-table-body").unwrap();
    assert_eq!(handle.offset().y, -handle.max_offset().y);
    let last_row = cx.debug_bounds("last-task-row").unwrap();
    assert!(last_row.origin.y >= body.origin.y);
    assert!(last_row.origin.y + last_row.size.height <= body.origin.y + body.size.height);
    assert!(
        body.origin.y + body.size.height - (last_row.origin.y + last_row.size.height)
            >= px(ROW_HEIGHT)
    );
}
