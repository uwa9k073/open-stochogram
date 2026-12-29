use std::collections::HashMap;
use std::rc::Rc;

use chrono::{Datelike, Duration as ChronoDuration, NaiveDate, Weekday};
use domain::{DependencyType, Project, TaskId};
use gpui::{Bounds, PathBuilder, Window, fill, point, px, rgb, size};
use scheduler::Schedule;

use crate::constants::{GANTT_LEFT_PAD, ROW_HEIGHT};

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

pub(crate) fn paint_gantt(
    bounds: Bounds<gpui::Pixels>,
    scroll_y: f32,
    data: &GanttData,
    window: &mut Window,
) {
    let left = bounds.origin.x.as_f32();
    let top = bounds.origin.y.as_f32();
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    if width <= 0.0 || height <= 0.0 {
        return;
    }

    let ppd = data.pixels_per_day.max(1.0);
    let first_day = ((data.offset_days - GANTT_LEFT_PAD / ppd).floor() as i32 - 1).max(-3650);
    let last_day = ((data.offset_days + width / ppd).ceil() as i32 + 2).min(first_day + 2000);
    for day_index in first_day..=last_day {
        let date = data.origin_date + ChronoDuration::days(day_index as i64);
        let x = left + GANTT_LEFT_PAD + (day_index as f32 - data.offset_days) * ppd;
        let is_weekend = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
        if is_weekend {
            window.paint_quad(fill(
                Bounds::new(point(px(x), px(top)), size(px(ppd), px(height))),
                rgb(0xF1F5F9),
            ));
        }
        let line_color = if date.weekday() == Weekday::Mon {
            rgb(0xCBD5E1)
        } else {
            rgb(0xD8DEE8)
        };
        window.paint_quad(fill(
            Bounds::new(point(px(x), px(top)), size(px(1.0), px(height))),
            line_color,
        ));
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
