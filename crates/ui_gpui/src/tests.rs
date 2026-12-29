use app::{Command, Document};
use chrono::NaiveDate;
use domain::{ConstraintType, DependencyType, TaskId};
use gpui::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point, px};

use crate::app::{PanelFocus, Tab};
use crate::components::task_inspector::next_constraint;
use crate::components::workspace::{
    PanelLayout, compute_panel_layout, toggle_inspector_visibility,
};
use crate::constants::{
    GANTT_LEFT_PAD, MAX_INSPECTOR_WIDTH, MIN_ASSIGNMENTS_WIDTH, MIN_GANTT_WIDTH,
    MIN_INSPECTOR_WIDTH, MIN_RESOURCE_LIST_WIDTH, MIN_TASK_TABLE_WIDTH, SPLITTER_WIDTH,
};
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

#[test]
fn panel_layout_respects_minimums_and_available_width() {
    assert_eq!(
        compute_panel_layout(Tab::Gantt, true, 1440.0, 580.0, 340.0),
        PanelLayout {
            left_width: 580.0,
            inspector_width: 340.0,
            main_width: 508.0,
        }
    );

    let compact = compute_panel_layout(Tab::Gantt, true, 1040.0, 580.0, 340.0);
    assert_eq!(compact.left_width, MIN_TASK_TABLE_WIDTH);
    assert_eq!(compact.main_width, MIN_GANTT_WIDTH);
    assert_eq!(
        compact.inspector_width,
        1040.0 - MIN_TASK_TABLE_WIDTH - MIN_GANTT_WIDTH - 2.0 * SPLITTER_WIDTH
    );
    assert!((MIN_INSPECTOR_WIDTH..=MAX_INSPECTOR_WIDTH).contains(&compact.inspector_width));
    assert_eq!(
        compact.left_width + compact.inspector_width + compact.main_width + 2.0 * SPLITTER_WIDTH,
        1040.0
    );

    let resources = compute_panel_layout(Tab::Resources, true, 1040.0, 700.0, 600.0);
    assert_eq!(resources.left_width, MIN_RESOURCE_LIST_WIDTH);
    assert_eq!(resources.main_width, MIN_ASSIGNMENTS_WIDTH);
    assert_eq!(
        resources.left_width
            + resources.inspector_width
            + resources.main_width
            + 2.0 * SPLITTER_WIDTH,
        1040.0
    );

    let no_inspector = compute_panel_layout(Tab::Gantt, false, 1040.0, 580.0, 340.0);
    assert_eq!(no_inspector.inspector_width, 0.0);
    assert_eq!(no_inspector.left_width, 580.0);
    assert_eq!(no_inspector.main_width, 1040.0 - 580.0 - SPLITTER_WIDTH);
}

#[test]
fn toggling_inspector_visibility_keeps_focus_consistent() {
    let mut show_inspector = false;
    let mut panel_focus = Some(PanelFocus::Gantt);
    toggle_inspector_visibility(&mut show_inspector, &mut panel_focus);
    assert!(show_inspector);
    assert_eq!(panel_focus, None);

    panel_focus = Some(PanelFocus::Inspector);
    toggle_inspector_visibility(&mut show_inspector, &mut panel_focus);
    assert!(!show_inspector);
    assert_eq!(panel_focus, None);

    let mut show_inspector = false;
    let mut panel_focus = Some(PanelFocus::Inspector);
    toggle_inspector_visibility(&mut show_inspector, &mut panel_focus);
    assert!(show_inspector);
    assert_eq!(panel_focus, Some(PanelFocus::Inspector));
}

#[gpui::test]
fn splitter_drag_updates_width_within_available_space(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| crate::app::AppView::new(cx));
    let available_width = cx.update(|window, _| window.viewport_size().width.as_f32());
    let before = compute_panel_layout(Tab::Gantt, true, available_width, 580.0, 340.0).left_width;
    let max_left =
        compute_panel_layout(Tab::Gantt, true, available_width, f32::MAX, 340.0).left_width;

    let splitter = cx.debug_bounds("task-table-splitter").unwrap();
    let start = point(
        splitter.origin.x + splitter.size.width / 2.0,
        splitter.origin.y + splitter.size.height / 2.0,
    );
    let modifiers = Modifiers::default();
    cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
    cx.simulate_mouse_move(
        point(start.x + px(12.), start.y),
        Some(MouseButton::Left),
        modifiers,
    );
    cx.simulate_mouse_move(
        point(start.x + px(40.), start.y),
        Some(MouseButton::Left),
        modifiers,
    );
    let expected = (before + 40.0).clamp(MIN_TASK_TABLE_WIDTH, max_left);
    let actual = cx.update(|_, app| view.read(app).task_table_width);
    assert!((actual - expected).abs() < 0.01);

    let far_right = point(px(available_width - 2.0), start.y);
    cx.simulate_mouse_move(far_right, Some(MouseButton::Left), modifiers);
    let actual = cx.update(|_, app| view.read(app).task_table_width);
    assert!((actual - max_left).abs() < 0.01);

    cx.simulate_mouse_up(far_right, MouseButton::Left, modifiers);
    let drag_start = cx.update(|_, app| view.read(app).splitter_drag_start.is_some());
    assert!(!drag_start);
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
    let steps = (max_offset.y.as_f32() / 36.0).ceil() as usize + 2;
    for _ in 0..steps {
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
    assert!(last_row.size.width >= body.size.width - px(1.0));
}
