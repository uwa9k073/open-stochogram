use std::rc::Rc;

use chrono::{Datelike, Duration as ChronoDuration, Weekday};
use gpui::{Context, ScrollDelta, ScrollEvent, canvas, div, point, prelude::*, px, rgb};

use crate::app::AppView;
use crate::constants::{GANTT_LEFT_PAD, HEADER_HEIGHT};
use crate::gantt::{GanttData, build_gantt_data, paint_gantt};

struct GanttPrepaint {
    scroll_y: f32,
}

impl AppView {
    pub(crate) fn gantt_data(&self) -> Rc<GanttData> {
        build_gantt_data(
            self.document.project(),
            self.document.schedule(),
            self.selected_task,
            self.gantt_pixels_per_day,
            self.gantt_offset_days,
        )
    }

    pub(crate) fn render_gantt_header(&self) -> gpui::Div {
        let width_guess = 800.0;
        let ppd = self.gantt_pixels_per_day.max(1.0);
        let first_day = self.gantt_offset_days.floor() as i32;
        let last_day = (self.gantt_offset_days + width_guess / ppd).ceil() as i32;
        let mut labels: Vec<gpui::Div> = Vec::new();
        for day_index in first_day..=last_day.min(first_day + 400) {
            let x = GANTT_LEFT_PAD + (day_index as f32 - self.gantt_offset_days) * ppd;
            if x > width_guess || x + ppd < 0.0 {
                continue;
            }
            let date = self.document.project().start_date + ChronoDuration::days(day_index as i64);
            let (show, label) = if ppd >= 64.0 {
                (true, date.format("%b %d").to_string())
            } else if ppd >= 28.0 {
                (true, date.format("%d").to_string())
            } else {
                (
                    date.weekday() == Weekday::Mon,
                    date.format("%b %d").to_string(),
                )
            };
            if !show {
                continue;
            }
            labels.push(
                div()
                    .absolute()
                    .left(px(x + 3.0))
                    .top(px(6.0))
                    .text_size(px(10.))
                    .text_color(rgb(0x475569))
                    .whitespace_nowrap()
                    .child(label),
            );
        }
        div()
            .relative()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .bg(rgb(0xF8FAFC))
            .border_b_1()
            .border_color(rgb(0xD8DEE8))
            .overflow_hidden()
            .children(labels)
    }

    pub(crate) fn render_gantt(&self, cx: &mut Context<Self>) -> gpui::Div {
        let data = self.gantt_data();
        let scroll_handle = self.table_scroll.clone();
        let data_for_prepaint = data.clone();
        let data_for_paint = data;
        let canvas_el = canvas(
            move |_bounds, _window, _cx| {
                let scroll_y = scroll_handle.0.borrow().base_handle.offset().y.as_f32();
                let _ = &data_for_prepaint;
                GanttPrepaint { scroll_y }
            },
            move |bounds, prepaint, window, _cx| {
                paint_gantt(bounds, prepaint.scroll_y, &data_for_paint, window);
            },
        )
        .size_full();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .h_full()
            .bg(rgb(0xFFFFFF))
            .child(self.render_gantt_header())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_hidden()
                    .bg(rgb(0xFFFFFF))
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                        let (dx, dy) = match event.delta {
                            ScrollDelta::Pixels(delta) => (delta.x.as_f32(), delta.y.as_f32()),
                            ScrollDelta::Lines(delta) => (delta.x * 24.0, delta.y * 32.0),
                        };
                        if event.modifiers.shift || dx.abs() > dy.abs() {
                            let delta_days = if event.modifiers.shift { dy } else { dx }
                                / this.gantt_pixels_per_day.max(1.0);
                            this.gantt_offset_days = (this.gantt_offset_days - delta_days).max(0.0);
                        } else {
                            let handle = this.table_scroll.0.borrow().base_handle.clone();
                            let current = handle.offset().y.as_f32();
                            let max_scroll = handle.max_offset().y.as_f32().abs();
                            let next = (current + dy).clamp(-max_scroll, 0.0);
                            handle.set_offset(point(px(0.), px(next)));
                        }
                        cx.notify();
                    }))
                    .child(canvas_el),
            )
    }
}
