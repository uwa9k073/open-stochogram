use std::rc::Rc;

use gpui::{Context, FontWeight, ScrollEvent, canvas, div, point, prelude::*, px, rgb};

use crate::app::AppView;
use crate::components::scrollbar::ScrollbarKind;
use crate::constants::{GANTT_HEADER_TIER_HEIGHT, HEADER_HEIGHT};
use crate::gantt::{
    GanttData, GanttScale, build_gantt_data, gantt_major_segments, gantt_minor_segments,
    paint_gantt, timeline_max_offset_days,
};

struct GanttPrepaint {
    scroll_y: f32,
}

impl AppView {
    pub(crate) fn gantt_data(&self) -> Rc<GanttData> {
        build_gantt_data(
            self.document.project(),
            self.document.schedule(),
            self.selected_task,
            self.gantt_scale.pixels_per_day(),
            self.gantt_offset_days,
        )
    }

    pub(crate) fn render_gantt_header(&self, width: f32) -> gpui::Div {
        let scale = self.gantt_scale;
        let origin = self.document.project().start_date;
        let width = width.max(0.0);
        let major_font = if scale == GanttScale::DaysHours {
            9.0
        } else {
            10.0
        };
        let minor_font = match scale {
            GanttScale::YearsQuarters | GanttScale::YearsMonths => 10.0,
            GanttScale::MonthsWeeks | GanttScale::WeeksDays => 9.0,
            GanttScale::DaysHours => 7.0,
        };
        let major_min_width = match scale {
            GanttScale::YearsQuarters | GanttScale::YearsMonths => 32.0,
            GanttScale::MonthsWeeks | GanttScale::WeeksDays => 80.0,
            GanttScale::DaysHours => 72.0,
        };
        let minor_min_width = match scale {
            GanttScale::YearsQuarters => 20.0,
            GanttScale::YearsMonths => 44.0,
            GanttScale::MonthsWeeks => 48.0,
            GanttScale::WeeksDays => 20.0,
            GanttScale::DaysHours => 14.0,
        };

        let major_cells: Vec<gpui::Div> =
            gantt_major_segments(origin, self.gantt_offset_days, width, scale)
                .into_iter()
                .map(|segment| {
                    let mut cell = div()
                        .absolute()
                        .left(px(segment.left))
                        .top(px(0.0))
                        .w(px(segment.width))
                        .h(px(GANTT_HEADER_TIER_HEIGHT))
                        .bg(if segment.weekend {
                            rgb(0xDCE5F0)
                        } else {
                            rgb(0xF1F5F9)
                        })
                        .border_l_1()
                        .border_color(rgb(0xCBD5E1))
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .px(px(4.0))
                        .text_size(px(major_font))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0x334155))
                        .whitespace_nowrap();
                    if segment.width >= major_min_width {
                        cell = cell.child(segment.label);
                    }
                    cell
                })
                .collect();

        let minor_cells: Vec<gpui::Div> =
            gantt_minor_segments(origin, self.gantt_offset_days, width, scale)
                .into_iter()
                .map(|segment| {
                    let mut cell = div()
                        .absolute()
                        .left(px(segment.left))
                        .top(px(GANTT_HEADER_TIER_HEIGHT))
                        .w(px(segment.width))
                        .h(px(GANTT_HEADER_TIER_HEIGHT))
                        .bg(if segment.weekend {
                            rgb(0xDCE5F0)
                        } else {
                            rgb(0xF8FAFC)
                        })
                        .border_l_1()
                        .border_color(rgb(0xD8DEE8))
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(minor_font))
                        .text_color(if segment.weekend {
                            rgb(0x334155)
                        } else {
                            rgb(0x475569)
                        })
                        .font_weight(if segment.weekend {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .whitespace_nowrap();
                    if segment.width >= minor_min_width {
                        cell = cell.child(segment.label);
                    }
                    cell
                })
                .collect();

        div()
            .relative()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .bg(rgb(0xF8FAFC))
            .border_b_1()
            .border_color(rgb(0x94A3B8))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .right(px(0.0))
                    .h(px(GANTT_HEADER_TIER_HEIGHT))
                    .bg(rgb(0xF1F5F9))
                    .border_b_1()
                    .border_color(rgb(0xCBD5E1)),
            )
            .children(major_cells)
            .children(minor_cells)
    }

    pub(crate) fn render_gantt(&mut self, width: f32, cx: &mut Context<Self>) -> gpui::Div {
        let scale = self.gantt_scale;
        let probe = self.gantt_data();
        let max_days = timeline_max_offset_days(&probe, width);
        let offset_changed = self.gantt_offset_days < 0.0 || self.gantt_offset_days > max_days;
        if offset_changed {
            self.gantt_offset_days = self.gantt_offset_days.clamp(0.0, max_days);
        }
        let data = if offset_changed {
            self.gantt_data()
        } else {
            probe
        };
        let data_for_scrollbar = data.clone();
        let scroll_handle = self.table_scroll.clone();
        let data_for_paint = data;
        let canvas_el = canvas(
            move |_bounds, _window, _cx| {
                let scroll_y = scroll_handle.0.borrow().base_handle.offset().y.as_f32();
                GanttPrepaint { scroll_y }
            },
            move |bounds, prepaint, window, _cx| {
                paint_gantt(bounds, prepaint.scroll_y, &data_for_paint, scale, window);
            },
        )
        .size_full();

        let body = div()
            .id("gantt-body")
            .debug_selector(|| "gantt-body".to_owned())
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden()
            .bg(rgb(0xFFFFFF))
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _window, cx| {
                let delta = event.delta.pixel_delta(px(36.0));
                let (dx, dy) = (delta.x.as_f32(), delta.y.as_f32());

                if event.modifiers.shift || dx.abs() > dy.abs() {
                    let raw_delta = if dx.abs() > dy.abs() { dx } else { dy };
                    let ppd = this.gantt_scale.pixels_per_day();
                    let delta_days = raw_delta / ppd;
                    let max_days = timeline_max_offset_days(&this.gantt_data(), width);
                    this.gantt_offset_days =
                        (this.gantt_offset_days - delta_days).clamp(0.0, max_days);
                } else {
                    let handle = this.table_scroll.0.borrow().base_handle.clone();
                    let current = handle.offset().y.as_f32();
                    let max_scroll = handle.max_offset().y.as_f32().abs();
                    let next = (current + dy).clamp(-max_scroll, 0.0);
                    handle.set_offset(point(px(0.0), px(next)));
                }
                cx.notify();
            }))
            .child(div().size_full().child(canvas_el))
            .child(self.render_scrollbar(ScrollbarKind::GanttVertical, cx))
            .child(self.render_gantt_horizontal_scrollbar(data_for_scrollbar, width, cx));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .bg(rgb(0xFFFFFF))
            .child(self.render_gantt_header(width))
            .child(body)
    }
}
