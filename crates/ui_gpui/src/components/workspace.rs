use gpui::{Context, Render, Window, div, prelude::*, px, rgb};

use crate::app::{AppView, Tab};

impl AppView {
    pub(crate) fn render_main(&self, cx: &mut Context<Self>) -> gpui::Div {
        let content = match self.tab {
            Tab::Gantt => div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(self.render_task_table(cx))
                .child(self.render_gantt(cx)),
            Tab::Resources => div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(self.render_resource_list(cx))
                .child(self.render_assignments(cx)),
        };
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_hidden()
            .child(content)
            .child(self.render_inspector(cx))
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match self.document.path() {
            Some(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "Untitled".to_owned()),
            None => "Untitled".to_owned(),
        };
        window.set_window_title(&format!(
            "{}{} — Open Stochogram",
            title,
            if self.document.is_dirty() { " *" } else { "" }
        ));
        div()
            .key_context("Main")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::action_undo))
            .on_action(cx.listener(Self::action_redo))
            .on_action(cx.listener(Self::action_save))
            .on_action(cx.listener(Self::action_save_as))
            .on_action(cx.listener(Self::action_new))
            .on_action(cx.listener(Self::action_open))
            .on_action(cx.listener(Self::action_select_prev))
            .on_action(cx.listener(Self::action_select_next))
            .on_action(cx.listener(Self::action_delete_selected))
            .on_action(cx.listener(Self::action_blur))
            .on_action(cx.listener(Self::action_zoom_in))
            .on_action(cx.listener(Self::action_zoom_out))
            .on_action(cx.listener(Self::action_quit))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0xF8FAFC))
            .text_color(rgb(0x0F172A))
            .text_size(px(13.))
            .child(self.render_toolbar(cx))
            .when(self.show_recent, |view| {
                view.child(self.render_recent_bar(cx))
            })
            .child(self.render_tabs(cx))
            .child(self.render_main(cx))
            .child(self.render_status())
            .when(self.pending_action.is_some(), |view| {
                view.child(self.render_unsaved_overlay(cx))
            })
    }
}
