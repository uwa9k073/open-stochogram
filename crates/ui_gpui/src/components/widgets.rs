use gpui::{Context, FontWeight, SharedString, Stateful, div, prelude::*, px, rgb};

use crate::app::AppView;
use crate::components::text_input::TextInput;

pub(crate) fn field(
    cx: &mut Context<AppView>,
    placeholder: &str,
    initial: &str,
) -> gpui::Entity<TextInput> {
    let placeholder = placeholder.to_owned();
    let initial = initial.to_owned();
    cx.new(|cx| TextInput::new(placeholder, initial, cx))
}

pub(crate) fn btn_base(id: &'static str, label: impl Into<SharedString>) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(26.))
        .px(px(10.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(0xCBD5E1))
        .bg(rgb(0xFFFFFF))
        .text_color(rgb(0x1F2937))
        .text_size(px(12.))
        .whitespace_nowrap()
        .cursor_pointer()
        .child(label.into())
}

pub(crate) fn btn(id: &'static str, label: impl Into<SharedString>) -> Stateful<gpui::Div> {
    btn_base(id, label).hover(|style| style.bg(rgb(0xF1F5F9)))
}

pub(crate) fn btn_toggled(
    id: &'static str,
    label: impl Into<SharedString>,
    active: bool,
) -> Stateful<gpui::Div> {
    let button = btn_base(id, label);
    if active {
        button
            .bg(rgb(0xDBEAFE))
            .border_color(rgb(0x93C5FD))
            .text_color(rgb(0x1D4ED8))
            .hover(|style| style.bg(rgb(0xBFDBFE)))
    } else {
        button.hover(|style| style.bg(rgb(0xF1F5F9)))
    }
}

pub(crate) fn tool_btn(
    id: &'static str,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<gpui::Div> {
    let button = btn_base(id, label).px(px(8.));
    if enabled {
        button.hover(|style| style.bg(rgb(0xF1F5F9)))
    } else {
        button.text_color(rgb(0x94A3B8)).bg(rgb(0xF8FAFC))
    }
}

pub(crate) fn primary_btn(id: &'static str, label: impl Into<SharedString>) -> Stateful<gpui::Div> {
    btn_base(id, label)
        .bg(rgb(0x2563EB))
        .border_color(rgb(0x2563EB))
        .text_color(rgb(0xFFFFFF))
        .hover(|style| style.bg(rgb(0x1D4ED8)))
}

pub(crate) fn field_box(label: &'static str, input: &gpui::Entity<TextInput>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .child(
            div()
                .text_size(px(11.))
                .text_color(rgb(0x475569))
                .child(label),
        )
        .child(input.clone())
}

pub(crate) fn section_title(title: &'static str) -> gpui::Div {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(0x334155))
        .child(title)
}
