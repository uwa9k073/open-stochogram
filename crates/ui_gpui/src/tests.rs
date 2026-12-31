use app::{Command, CommandResult, Document};
use chrono::{NaiveDate, Weekday};
use domain::{ConstraintType, DependencyType, ResourceKind, TaskId};
use gpui::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point, px};

use crate::app::{AppView, PanelFocus, Tab};
use crate::components::scrollbar::{ScrollbarGeometry, ScrollbarKind, thumb_metrics};
use crate::components::task_inspector::next_constraint;
use crate::components::workspace::{
    PanelLayout, compute_panel_layout, toggle_inspector_visibility,
};
use crate::constants::{
    GANTT_LEFT_PAD, MAX_INSPECTOR_WIDTH, MIN_ASSIGNMENTS_WIDTH, MIN_GANTT_WIDTH,
    MIN_INSPECTOR_WIDTH, MIN_RESOURCE_LIST_WIDTH, MIN_TASK_TABLE_WIDTH, SPLITTER_WIDTH,
};
use crate::formatting::{
    fmt_short_dt, parse_date, parse_datetime, parse_optional_task_id, parse_percent, parse_task_id,
};
use crate::gantt::{
    GanttBar, GanttData, GanttScale, GanttUnit, build_gantt_data, gantt_day_header_label,
    gantt_day_title, gantt_major_segments, gantt_minor_segments, gantt_month_label, gantt_x_value,
    is_weekend, timeline_content_width, timeline_max_offset_days,
};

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

fn many_tasks_document() -> Document {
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
    document
}

fn resource_document() -> Document {
    let mut document =
        Document::new("Resources", NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()).unwrap();
    let mut resources = Vec::new();
    let mut tasks = Vec::new();
    for index in 0..40 {
        let created = document
            .apply(Command::AddResource {
                name: format!("Resource {index}"),
                kind: ResourceKind::Work,
                max_units_percent: 100,
                calendar_id: None,
            })
            .unwrap();
        let CommandResult::ResourceCreated(id) = created else {
            panic!("AddResource must return an id");
        };
        resources.push(id);
        tasks.push(
            document
                .add_task(format!("Task {index}"), 480, None)
                .unwrap(),
        );
    }
    for index in 0..40 {
        document
            .apply(Command::AddAssignment {
                task_id: tasks[index],
                resource_id: resources[index],
                units_percent: 100,
            })
            .unwrap();
    }
    document
}

fn inspector_document() -> (Document, TaskId) {
    let mut document =
        Document::new("Inspector", NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()).unwrap();
    let mut tasks = Vec::new();
    for index in 0..50 {
        tasks.push(
            document
                .add_task(format!("Task {index}"), 480, None)
                .unwrap(),
        );
    }
    for index in 1..tasks.len() {
        document
            .apply(Command::AddDependency {
                predecessor: tasks[index - 1],
                successor: tasks[index],
                kind: DependencyType::FinishToStart,
                lag_minutes: 0,
            })
            .unwrap();
    }
    (document, tasks[0])
}

fn drag_scrollbar_to(
    cx: &mut gpui::VisualTestContext,
    view: &gpui::Entity<AppView>,
    kind: ScrollbarKind,
    target_fraction: f32,
) -> ScrollbarGeometry {
    let geometry = cx.update(|_, app| view.read(app).scrollbar_geometry(kind));
    assert!(geometry.scrollable, "{kind:?} should be scrollable");
    let horizontal = kind.is_horizontal();
    let track_origin = if horizontal {
        geometry.track.origin.x.as_f32()
    } else {
        geometry.track.origin.y.as_f32()
    };
    let track_length = if horizontal {
        geometry.track.size.width.as_f32()
    } else {
        geometry.track.size.height.as_f32()
    };
    let thumb_length = if horizontal {
        geometry.thumb.size.width.as_f32()
    } else {
        geometry.thumb.size.height.as_f32()
    };
    let travel = (track_length - thumb_length).max(0.0);
    let start = point(
        geometry.thumb.origin.x + geometry.thumb.size.width / 2.0,
        geometry.thumb.origin.y + geometry.thumb.size.height / 2.0,
    );
    let target_coord = track_origin + travel * target_fraction.clamp(0.0, 1.0) + thumb_length / 2.0;
    let target = if horizontal {
        point(px(target_coord), start.y)
    } else {
        point(start.x, px(target_coord))
    };
    let warm = if horizontal {
        point(px(start.x.as_f32() + 12.0), start.y)
    } else {
        point(start.x, px(start.y.as_f32() + 12.0))
    };
    let modifiers = Modifiers::default();
    cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
    cx.simulate_mouse_move(warm, Some(MouseButton::Left), modifiers);
    cx.simulate_mouse_move(target, Some(MouseButton::Left), modifiers);
    cx.run_until_parked();
    cx.simulate_mouse_up(target, MouseButton::Left, modifiers);
    cx.run_until_parked();
    cx.update(|_, app| assert!(view.read(app).scrollbar_drag.is_none()));
    geometry
}

#[test]
fn short_dates_include_year() {
    let dt = NaiveDate::from_ymd_opt(2026, 1, 5)
        .unwrap()
        .and_hms_opt(8, 0, 0)
        .unwrap();
    assert_eq!(fmt_short_dt(dt), "Jan 05, 2026 08:00");
}

#[test]
fn scrollbar_thumb_metrics_maps_offset_and_clamps() {
    let top = thumb_metrics(200.0, 100.0, 400.0, 0.0);
    assert!(top.scrollable);
    assert_eq!(top.max_offset, 300.0);
    assert_eq!(top.thumb_length, 50.0);
    assert_eq!(top.thumb_start, 0.0);

    let middle = thumb_metrics(200.0, 100.0, 400.0, 150.0);
    assert!((middle.thumb_start - 75.0).abs() < 0.001);

    let end = thumb_metrics(200.0, 100.0, 400.0, 1000.0);
    assert!((end.thumb_start - 150.0).abs() < 0.001);

    let none = thumb_metrics(200.0, 100.0, 90.0, 0.0);
    assert!(!none.scrollable);
    assert_eq!(none.max_offset, 0.0);
}

#[test]
fn scrollbar_kinds_have_distinct_selectors() {
    let mut selectors: Vec<_> = ScrollbarKind::ALL
        .iter()
        .map(|kind| kind.debug_selector())
        .collect();
    selectors.sort();
    selectors.dedup();
    assert_eq!(selectors.len(), ScrollbarKind::ALL.len());
}

#[test]
fn gantt_scale_presets_follow_projectlibre_timescale_tiers() {
    let scales = GanttScale::ALL;
    assert_eq!(
        scales.map(GanttScale::label),
        [
            "Year / Quarter",
            "Year / Month",
            "Month / Week",
            "Week / Day",
            "Day / Hour",
        ]
    );
    assert_eq!(
        scales.map(|scale| (scale.major_unit(), scale.minor_unit())),
        [
            (GanttUnit::Year, GanttUnit::Quarter),
            (GanttUnit::Year, GanttUnit::Month),
            (GanttUnit::Month, GanttUnit::Week),
            (GanttUnit::Week, GanttUnit::Day),
            (GanttUnit::Day, GanttUnit::Hour),
        ]
    );
    for pair in scales.windows(2) {
        assert!(pair[0].pixels_per_day() < pair[1].pixels_per_day());
        assert_eq!(pair[0].zoom_in(), pair[1]);
        assert_eq!(pair[1].zoom_out(), pair[0]);
    }
    assert_eq!(scales[0].zoom_out(), scales[0]);
    assert_eq!(scales[4].zoom_in(), scales[4]);
}

#[test]
fn gantt_header_helpers_and_segments_scale_like_projectlibre() {
    let monday = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    assert_eq!(gantt_month_label(monday), "January 2026");
    assert_eq!(gantt_day_header_label(monday, 96.0), "Mon 5");
    assert_eq!(gantt_day_header_label(monday, 24.0), "Mon");
    assert_eq!(gantt_day_header_label(monday, 8.0), "Mo");
    assert_eq!(gantt_day_title(monday), "Mon 5 Jan 2026");
    let all_weekdays: Vec<String> = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
        Weekday::Sat,
        Weekday::Sun,
    ]
    .into_iter()
    .map(|weekday| {
        let date = NaiveDate::from_isoywd_opt(2026, 2, weekday).unwrap();
        gantt_day_header_label(date, 8.0)
    })
    .collect();
    let mut unique = all_weekdays.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(
        unique.len(),
        7,
        "weekday labels must stay distinct: {all_weekdays:?}"
    );
    for ppd in [4.0, 8.0, 12.0, 20.0, 32.0, 48.0, 96.0] {
        let label = gantt_day_header_label(monday, ppd);
        assert!(!label.is_empty(), "unexpected label {label:?} at {ppd}");
    }
    let saturday = NaiveDate::from_ymd_opt(2026, 1, 10).unwrap();
    let sunday = NaiveDate::from_ymd_opt(2026, 1, 11).unwrap();
    assert!(is_weekend(saturday));
    assert!(is_weekend(sunday));
    assert!(!is_weekend(monday));

    let major = gantt_major_segments(monday, 0.0, 800.0, GanttScale::YearsQuarters);
    let minor = gantt_minor_segments(monday, 0.0, 800.0, GanttScale::YearsQuarters);
    assert_eq!(major[0].label, "2026");
    assert_eq!(major[0].left, GANTT_LEFT_PAD);
    assert_eq!(minor[0].label, "Q1");
    assert_eq!(minor[0].left, GANTT_LEFT_PAD);
    assert!(minor.iter().any(|segment| segment.label == "Q2"));

    let major = gantt_major_segments(monday, 0.0, 500.0, GanttScale::YearsMonths);
    let minor = gantt_minor_segments(monday, 0.0, 500.0, GanttScale::YearsMonths);
    assert_eq!(major[0].label, "2026");
    assert_eq!(minor[0].label, "January");
    assert!(minor.iter().any(|segment| segment.label == "February"));

    let major = gantt_major_segments(monday, 0.0, 500.0, GanttScale::MonthsWeeks);
    let minor = gantt_minor_segments(monday, 0.0, 500.0, GanttScale::MonthsWeeks);
    assert_eq!(major[0].label, "January 2026");
    assert_eq!(minor[0].label, "Jan 5");
    assert_eq!(minor[0].left, GANTT_LEFT_PAD);
    assert!((minor[0].width - 7.0 * 16.0).abs() < 0.001);

    let major = gantt_major_segments(monday, 0.0, 500.0, GanttScale::WeeksDays);
    let minor = gantt_minor_segments(monday, 0.0, 500.0, GanttScale::WeeksDays);
    assert_eq!(major[0].label, "January 5, 2026");
    assert_eq!(major[0].left, GANTT_LEFT_PAD);
    assert!((major[0].width - 7.0 * 32.0).abs() < 0.001);
    assert_eq!(major[1].label, "January 12, 2026");
    assert_eq!(minor[0].label, "Mon");
    assert_eq!(minor[0].left, GANTT_LEFT_PAD);
    assert!((minor[0].width - 32.0).abs() < 0.001);
    let saturday_cell = minor
        .iter()
        .find(|segment| (segment.left - (GANTT_LEFT_PAD + 5.0 * 32.0)).abs() < 0.001)
        .expect("saturday header cell");
    assert!(saturday_cell.weekend);
    assert_eq!(saturday_cell.label, "Sat");

    let major = gantt_major_segments(monday, 0.0, 900.0, GanttScale::DaysHours);
    let minor = gantt_minor_segments(monday, 0.0, 900.0, GanttScale::DaysHours);
    assert_eq!(major[0].label, "Mon 5 Jan 2026");
    assert!(!major[0].weekend);
    assert_eq!(minor[0].label, "00");
    assert_eq!(minor[0].left, GANTT_LEFT_PAD);
    assert!((minor[0].width - 24.0).abs() < 0.001);
    assert_eq!(minor[1].label, "06");
    assert!((minor[1].left - (GANTT_LEFT_PAD + 24.0)).abs() < 0.001);
    let saturday_header = major
        .iter()
        .find(|segment| segment.label == "Sat 10 Jan 2026")
        .expect("saturday day header");
    assert!(saturday_header.weekend);
    let saturday_hours = minor
        .iter()
        .find(|segment| (segment.left - (GANTT_LEFT_PAD + 5.0 * 96.0)).abs() < 0.001)
        .expect("saturday hour header");
    assert_eq!(saturday_hours.label, "00");
    assert!(saturday_hours.weekend);
}

#[test]
fn gantt_timeline_width_and_max_offset_follow_latest_bar() {
    let origin = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    let data = GanttData {
        origin_date: origin,
        pixels_per_day: 32.0,
        offset_days: 0.0,
        selected_row: None,
        bars: vec![GanttBar {
            row: 0,
            start_minute: 480.0,
            finish_minute: 30.0 * 1440.0,
            is_summary: false,
            is_milestone: false,
            critical: false,
        }],
        connectors: vec![],
    };
    let content_width = timeline_content_width(&data);
    assert!(content_width > 500.0);
    let max_days = timeline_max_offset_days(&data, 500.0);
    assert!(max_days > 0.0);
    assert!(((content_width - 500.0) / 32.0 - max_days).abs() < 0.001);
}

#[gpui::test]
fn gantt_vertical_scrollbar_drags_synced_task_table_offset(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = AppView::new(cx);
        view.document = many_tasks_document();
        view
    });

    assert!(cx.debug_bounds("task-table-scrollbar").is_none());
    assert!(cx.debug_bounds("gantt-vertical-scrollbar").is_some());

    let gantt_geometry = drag_scrollbar_to(cx, &view, ScrollbarKind::GanttVertical, 0.25);
    let expected = -0.25 * gantt_geometry.max_offset;
    let actual = cx.update(|_, app| {
        view.read(app)
            .table_scroll
            .0
            .borrow()
            .base_handle
            .offset()
            .y
            .as_f32()
    });
    assert!((actual - expected).abs() < 1.0);
}

#[gpui::test]
fn horizontal_gantt_scrollbar_drags_timeline_offset(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = AppView::new(cx);
        view.gantt_scale = GanttScale::DaysHours;
        view.document = many_tasks_document();
        view
    });

    let geometry = drag_scrollbar_to(cx, &view, ScrollbarKind::GanttHorizontal, 0.5);
    let expected = 0.5 * geometry.max_offset / GanttScale::DaysHours.pixels_per_day();
    let actual = cx.update(|_, app| view.read(app).gantt_offset_days);
    assert!(expected > 0.0);
    assert!((actual - expected).abs() < 0.2);
    let track = cx.debug_bounds("gantt-horizontal-scrollbar").unwrap();
    assert!((track.size.width.as_f32() - geometry.track.size.width.as_f32()).abs() < 0.5);
}

#[gpui::test]
fn resource_and_assignment_scrollbars_drag(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = AppView::new(cx);
        view.tab = Tab::Resources;
        view.document = resource_document();
        view
    });

    let geometry = drag_scrollbar_to(cx, &view, ScrollbarKind::ResourceList, 0.5);
    let expected = -0.5 * geometry.max_offset;
    let actual = cx.update(|_, app| {
        view.read(app)
            .resource_scroll
            .0
            .borrow()
            .base_handle
            .offset()
            .y
            .as_f32()
    });
    assert!((actual - expected).abs() < 1.0);

    let geometry = drag_scrollbar_to(cx, &view, ScrollbarKind::Assignments, 0.5);
    let expected = -0.5 * geometry.max_offset;
    let actual = cx.update(|_, app| {
        view.read(app)
            .assignment_scroll
            .0
            .borrow()
            .base_handle
            .offset()
            .y
            .as_f32()
    });
    assert!((actual - expected).abs() < 1.0);
}

#[gpui::test]
fn inspector_scrollbar_drags(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = AppView::new(cx);
        let (document, selected) = inspector_document();
        view.document = document;
        view.selected_task = Some(selected);
        view
    });

    let before = cx.update(|_, app| view.read(app).scrollbar_geometry(ScrollbarKind::Inspector));
    let geometry = drag_scrollbar_to(cx, &view, ScrollbarKind::Inspector, 0.5);
    let expected = -0.5 * geometry.max_offset;
    let actual = cx.update(|_, app| view.read(app).inspector_scroll.offset().y.as_f32());
    assert!((actual - expected).abs() < 1.0);

    let after = cx.update(|_, app| view.read(app).scrollbar_geometry(ScrollbarKind::Inspector));
    assert!((before.track.origin.y.as_f32() - after.track.origin.y.as_f32()).abs() < 0.5);
    assert!((before.track.size.height.as_f32() - after.track.size.height.as_f32()).abs() < 0.5);
    assert!((after.thumb.origin.y - after.track.origin.y).as_f32() > 0.0);
}

#[gpui::test]
fn tall_inspector_keeps_last_row_and_gantt_scrollbar_inside_workspace(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = AppView::new(cx);
        let (document, selected) = inspector_document();
        view.document = document;
        view.selected_task = Some(selected);
        view
    });

    let viewport = cx.update(|window, _| window.viewport_size());
    let scroll = cx.update(|_, app| view.read(app).table_scroll.clone());
    let handle = scroll.0.borrow().base_handle.clone();
    assert!(handle.max_offset().y > px(0.));

    let gantt = cx.debug_bounds("gantt-body").unwrap();
    let steps = (handle.max_offset().y.as_f32() / 36.0).ceil() as usize + 2;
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

    let status_top = viewport.height - px(26.0);
    let horizontal = cx.debug_bounds("gantt-horizontal-scrollbar").unwrap();
    let inspector = cx.debug_bounds("inspector-scrollbar").unwrap();
    let last_row = cx.debug_bounds("last-task-row").unwrap();
    assert!(
        horizontal.origin.y + horizontal.size.height <= status_top + px(1.0),
        "horizontal scrollbar bottom {} exceeds workspace bottom {status_top:?}",
        horizontal.origin.y + horizontal.size.height
    );
    assert!(
        inspector.origin.y + inspector.size.height <= status_top + px(1.0),
        "inspector scrollbar bottom {} exceeds workspace bottom {status_top:?}",
        inspector.origin.y + inspector.size.height
    );
    assert!(last_row.origin.y + last_row.size.height <= status_top + px(1.0));
}
