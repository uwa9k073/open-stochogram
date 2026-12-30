use gpui::{ClickEvent, Context, FontWeight, div, prelude::*, px, rgb};

use crate::app::{AppView, Tab};
use crate::components::widgets::{btn, primary_btn};
use crate::constants::{GANTT_MAX_PPD, GANTT_MIN_PPD};

impl AppView {
    pub(crate) fn render_tabs(&self, cx: &mut Context<Self>) -> gpui::Div {
        let tab_button = |id: &'static str, label: &'static str, active: bool| {
            let base = div()
                .id(id)
                .h(px(36.))
                .px(px(14.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .cursor_pointer();
            if active {
                base.bg(rgb(0xFFFFFF))
                    .text_color(rgb(0x1D4ED8))
                    .font_weight(FontWeight::BOLD)
                    .border_b_2()
                    .border_color(rgb(0x2563EB))
                    .child(label)
            } else {
                base.text_color(rgb(0x475569))
                    .hover(|style| style.bg(rgb(0xE2E8F0)))
                    .child(label)
            }
        };

        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(38.))
            .px_2()
            .bg(rgb(0xF1F5F9))
            .border_b_1()
            .border_color(rgb(0xE2E8F0))
            .gap_1()
            .child(
                tab_button("tab-gantt", "Tasks & Gantt", self.tab == Tab::Gantt).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.tab = Tab::Gantt;
                        this.panel_focus = None;
                        cx.notify();
                    }),
                ),
            )
            .child(
                tab_button("tab-resources", "Resources", self.tab == Tab::Resources).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.tab = Tab::Resources;
                        this.panel_focus = None;
                        cx.notify();
                    }),
                ),
            )
            .child(div().flex_1());

        if self.tab == Tab::Gantt {
            row = row
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(0x64748B))
                        .child(format!(
                            "Timeline: {:.0} px/day · start {}",
                            self.gantt_pixels_per_day,
                            self.gantt_offset_days.round()
                        )),
                )
                .child(btn("gantt-left", "◀ 7d").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.gantt_offset_days = (this.gantt_offset_days - 7.0).max(0.0);
                        cx.notify();
                    },
                )))
                .child(btn("gantt-right", "7d ▶").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.gantt_offset_days += 7.0;
                        cx.notify();
                    },
                )))
                .child(btn("gantt-zoom-out", "−").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.zoom_out(cx);
                    },
                )))
                .child(btn("gantt-zoom-in", "+").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.zoom_in(cx);
                    },
                )));
        } else {
            row = row.child(primary_btn("add-resource-btn", "+ Add resource").on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.add_resource(cx);
                }),
            ));
        }
        row
    }

    pub(crate) fn zoom_in(&mut self, cx: &mut Context<Self>) {
        self.gantt_pixels_per_day =
            (self.gantt_pixels_per_day * 1.25).clamp(GANTT_MIN_PPD, GANTT_MAX_PPD);
        cx.notify();
    }

    pub(crate) fn zoom_out(&mut self, cx: &mut Context<Self>) {
        self.gantt_pixels_per_day =
            (self.gantt_pixels_per_day / 1.25).clamp(GANTT_MIN_PPD, GANTT_MAX_PPD);
        cx.notify();
    }
}
