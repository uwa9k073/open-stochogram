use gpui::{Context, FontWeight, div, prelude::*, px, rgb};

use crate::app::{AppView, Tab};
use crate::components::scrollbar::ScrollbarKind;
use crate::constants::HEADER_HEIGHT;

impl AppView {
    pub(crate) fn render_inspector(&self, cx: &mut Context<Self>) -> gpui::Div {
        let body = if self.tab == Tab::Gantt {
            self.render_task_inspector(cx)
        } else {
            self.render_resource_inspector(cx)
        };
        div()
            .w_full()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(0xFFFFFF))
            .border_l_1()
            .border_color(rgb(0x94A3B8))
            .child(
                div()
                    .h(px(HEADER_HEIGHT))
                    .flex()
                    .items_center()
                    .px_3()
                    .bg(rgb(0xEEF2F7))
                    .border_b_1()
                    .border_color(rgb(0xD8DEE8))
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0x475569))
                    .child(if self.tab == Tab::Gantt {
                        "PROJECT & TASK INSPECTOR"
                    } else {
                        "RESOURCE INSPECTOR"
                    }),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("inspector-scroll")
                            .flex_1()
                            .min_h(px(0.))
                            .w_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.inspector_scroll)
                            .p_3()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(body),
                    )
                    .child(self.render_scrollbar(ScrollbarKind::Inspector, cx)),
            )
    }
}
