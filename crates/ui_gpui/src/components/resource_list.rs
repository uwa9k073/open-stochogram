use std::ops::Range;

use gpui::{ClickEvent, Context, FontWeight, div, prelude::*, px, rgb, uniform_list};

use crate::app::AppView;
use crate::components::scrollbar::ScrollbarKind;
use crate::constants::{HEADER_HEIGHT, ROW_HEIGHT};

impl AppView {
    pub(crate) fn render_resource_list(&self, cx: &mut Context<Self>) -> gpui::Div {
        let resources = &self.document.project().resources;
        let count = resources.len();
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .bg(rgb(0xEEF2F7))
            .border_b_1()
            .border_color(rgb(0x94A3B8))
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0x475569))
            .child(
                div()
                    .w(px(40.))
                    .px(px(6.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("ID"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .px(px(6.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("RESOURCE"),
            )
            .child(
                div()
                    .w(px(64.))
                    .px(px(6.))
                    .border_r_1()
                    .border_color(rgb(0xCBD5E1))
                    .child("CAP"),
            )
            .child(div().w(px(110.)).px(px(6.)).child("PEAK LOAD"));

        let body: gpui::AnyElement = if count == 0 {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .text_color(rgb(0x64748B))
                .p_4()
                .child("No resources yet. Add one to assign it to tasks.")
                .into_any_element()
        } else {
            div()
                .id("resource-list-body")
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.clear_resource_selection(cx);
                }))
                .child(
                    uniform_list(
                        "resource-rows",
                        count,
                        cx.processor(move |this, range: Range<usize>, _window, cx| {
                            let mut items = Vec::with_capacity(range.end - range.start);
                            for index in range {
                                let project = this.document.project();
                                let Some(resource) = project.resources.get(index) else {
                                    continue;
                                };
                                let id = resource.id;
                                let selected = this.selected_resource == Some(id);
                                let load = this.document.schedule().resource(id);
                                let peak = load
                                    .map(|load| format!("{}%", load.peak_units_percent))
                                    .unwrap_or_else(|| "—".to_owned());
                                let overallocated = load.is_some_and(|load| load.overallocated);
                                let name = resource.name.clone();
                                let capacity = format!("{}%", resource.max_units_percent);
                                let click = cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    window.focus(&this.focus_handle, cx);
                                    this.select_resource(id, cx);
                                    cx.stop_propagation();
                                });
                                items.push(
                                    div()
                                        .id(("resource-row", index))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .h(px(ROW_HEIGHT))
                                        .w_full()
                                        .bg(if selected {
                                            rgb(0xDBEAFE)
                                        } else if index % 2 == 0 {
                                            rgb(0xFFFFFF)
                                        } else {
                                            rgb(0xFAFBFC)
                                        })
                                        .border_b_1()
                                        .border_color(rgb(0xCBD5E1))
                                        .hover(|style| style.bg(rgb(0xEFF6FF)))
                                        .text_size(px(12.))
                                        .cursor_pointer()
                                        .on_click(click)
                                        .child(
                                            div()
                                                .w(px(40.))
                                                .px(px(6.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .child(format!("{}", id.0)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.))
                                                .px(px(6.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .whitespace_nowrap()
                                                .truncate()
                                                .child(name),
                                        )
                                        .child(
                                            div()
                                                .w(px(64.))
                                                .px(px(6.))
                                                .border_r_1()
                                                .border_color(rgb(0xDDE3EA))
                                                .child(capacity),
                                        )
                                        .child(
                                            div()
                                                .w(px(110.))
                                                .px(px(6.))
                                                .text_color(if overallocated {
                                                    rgb(0xB91C1C)
                                                } else {
                                                    rgb(0x334155)
                                                })
                                                .font_weight(if overallocated {
                                                    FontWeight::BOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .child(format!(
                                                    "{}{}",
                                                    peak,
                                                    if overallocated { " !" } else { "" }
                                                )),
                                        ),
                                );
                            }
                            items
                        }),
                    )
                    .flex_1()
                    .w_full()
                    .track_scroll(&self.resource_scroll),
                )
                .child(self.render_scrollbar(ScrollbarKind::ResourceList, cx))
                .into_any_element()
        };

        div()
            .w_full()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .flex()
            .flex_col()
            .bg(rgb(0xFFFFFF))
            .border_r_1()
            .border_color(rgb(0x94A3B8))
            .child(header)
            .child(body)
    }
}
