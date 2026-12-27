use gpui::{ClickEvent, Context, FontWeight, div, prelude::*, px, rgb, rgba};

use crate::app::{AppView, PendingAction};
use crate::components::widgets::{btn, primary_btn};

impl AppView {
    /// Handles the platform quit shortcut and window close through the same guard.
    pub(crate) fn request_close(&mut self, cx: &mut Context<Self>) {
        if self.allow_window_close(cx) {
            cx.quit();
        }
    }

    /// Called by the window close hook. Returning `false` keeps the window open
    /// and shows the unsaved-changes dialog instead.
    pub(crate) fn allow_window_close(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.document.is_dirty() || self.force_close {
            return true;
        }
        self.pending_action = Some(PendingAction::Close);
        cx.notify();
        false
    }

    /// Called after a successful save. If the save was requested by the
    /// unsaved-changes dialog, the pending action continues now.
    pub(crate) fn perform_pending_after_save(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.pending_action.take() else {
            return;
        };
        self.perform_action(action, cx);
    }

    fn perform_pending_action(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.pending_action.take() else {
            return;
        };
        self.perform_action(action, cx);
    }

    fn perform_action(&mut self, action: PendingAction, cx: &mut Context<Self>) {
        match action {
            PendingAction::New => self.create_new_project(cx),
            PendingAction::Open(path) => self.do_open_path(path, cx),
            PendingAction::Close => {
                self.force_close = true;
                cx.quit();
            }
        }
    }

    pub(crate) fn confirm_save(&mut self, cx: &mut Context<Self>) {
        self.save_project(cx);
    }

    pub(crate) fn confirm_discard(&mut self, cx: &mut Context<Self>) {
        self.perform_pending_action(cx);
    }

    pub(crate) fn confirm_cancel(&mut self, cx: &mut Context<Self>) {
        self.pending_action = None;
        cx.notify();
    }

    pub(crate) fn render_unsaved_dialog(&self, cx: &mut Context<Self>) -> gpui::Div {
        let (title, detail) = match &self.pending_action {
            Some(PendingAction::Close) => (
                "Close with unsaved changes?",
                "This project has changes that have not been saved. Save them before closing?",
            ),
            Some(PendingAction::New) => (
                "Create a new project?",
                "This project has changes that have not been saved. Save them before starting a new project?",
            ),
            Some(PendingAction::Open(_path)) => (
                "Open another project?",
                "This project has changes that have not been saved. Save them before opening the selected file?",
            ),
            None => ("Unsaved changes", "This project has unsaved changes."),
        };
        let open_detail = match &self.pending_action {
            Some(PendingAction::Open(path)) => Some(path.display().to_string()),
            _ => None,
        };
        let mut box_content = div()
            .w(px(460.))
            .rounded(px(8.))
            .bg(rgb(0xFFFFFF))
            .border_1()
            .border_color(rgb(0xCBD5E1))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(0x475569))
                    .child(detail),
            );
        if let Some(detail) = open_detail {
            box_content = box_content.child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .bg(rgb(0xF1F5F9))
                    .text_size(px(11.))
                    .text_color(rgb(0x334155))
                    .child(detail),
            );
        }
        box_content.child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(btn("unsaved-cancel", "Cancel").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.confirm_cancel(cx)),
                ))
                .child(
                    btn("unsaved-discard", "Discard")
                        .border_color(rgb(0xFCA5A5))
                        .text_color(rgb(0xB91C1C))
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.confirm_discard(cx)
                        })),
                )
                .child(primary_btn("unsaved-save", "Save changes").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.confirm_save(cx)),
                )),
        )
    }
}

impl AppView {
    pub(crate) fn render_unsaved_overlay(&self, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .bg(rgba(0x0F172A66))
            .flex()
            .items_center()
            .justify_center()
            .child(self.render_unsaved_dialog(cx))
    }
}
