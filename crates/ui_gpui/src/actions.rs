use gpui::{App, Context, KeyBinding, Window, actions};

use crate::app::{AppView, Tab};

actions!(
    stochogram,
    [
        UndoAction,
        RedoAction,
        SaveAction,
        SaveAsAction,
        NewAction,
        OpenAction,
        SelectPrev,
        SelectNext,
        DeleteSelected,
        BlurInput,
        ZoomIn,
        ZoomOut,
        Quit,
    ]
);

impl AppView {
    pub(crate) fn action_undo(
        &mut self,
        _: &UndoAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.undo(cx);
    }

    pub(crate) fn action_redo(
        &mut self,
        _: &RedoAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.redo(cx);
    }

    pub(crate) fn action_save(
        &mut self,
        _: &SaveAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_project(cx);
    }

    pub(crate) fn action_save_as(
        &mut self,
        _: &SaveAsAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_project_dialog(cx);
    }

    pub(crate) fn action_new(
        &mut self,
        _: &NewAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request_new_project(cx);
    }

    pub(crate) fn action_open(
        &mut self,
        _: &OpenAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_project_dialog(cx);
    }

    pub(crate) fn action_select_prev(
        &mut self,
        _: &SelectPrev,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.any_input_focused(window, cx) {
            self.select_relative_row(-1, cx);
        }
    }

    pub(crate) fn action_select_next(
        &mut self,
        _: &SelectNext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.any_input_focused(window, cx) {
            self.select_relative_row(1, cx);
        }
    }

    pub(crate) fn action_delete_selected(
        &mut self,
        _: &DeleteSelected,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.any_input_focused(window, cx) {
            return;
        }
        match self.tab {
            Tab::Gantt => self.delete_selected_task(cx),
            Tab::Resources => {
                if self.selected_assignment.is_some() {
                    self.delete_assignment(cx);
                } else {
                    self.delete_resource(cx);
                }
            }
        }
    }

    pub(crate) fn action_blur(
        &mut self,
        _: &BlurInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn action_zoom_in(
        &mut self,
        _: &ZoomIn,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.zoom_in(cx);
    }

    pub(crate) fn action_zoom_out(
        &mut self,
        _: &ZoomOut,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.zoom_out(cx);
    }

    pub(crate) fn action_quit(&mut self, _: &Quit, _window: &mut Window, cx: &mut Context<Self>) {
        self.request_close(cx);
    }
}

pub(crate) fn bind_key_bindings(cx: &mut App) {
    macro_rules! key_bindings {
        ($modifier:literal) => {
            [
                KeyBinding::new(concat!($modifier, "-z"), UndoAction, Some("Main")),
                KeyBinding::new(concat!($modifier, "-shift-z"), RedoAction, Some("Main")),
                KeyBinding::new(concat!($modifier, "-s"), SaveAction, Some("Main")),
                KeyBinding::new(concat!($modifier, "-shift-s"), SaveAsAction, Some("Main")),
                KeyBinding::new(concat!($modifier, "-n"), NewAction, Some("Main")),
                KeyBinding::new(concat!($modifier, "-o"), OpenAction, Some("Main")),
                KeyBinding::new("up", SelectPrev, Some("Main")),
                KeyBinding::new("down", SelectNext, Some("Main")),
                KeyBinding::new("delete", DeleteSelected, Some("Main")),
                KeyBinding::new(
                    concat!($modifier, "-backspace"),
                    DeleteSelected,
                    Some("Main"),
                ),
                KeyBinding::new("escape", BlurInput, None),
                KeyBinding::new(concat!($modifier, "-="), ZoomIn, Some("Main")),
                KeyBinding::new(concat!($modifier, "--"), ZoomOut, Some("Main")),
                KeyBinding::new(concat!($modifier, "-q"), Quit, None),
            ]
        };
    }

    cx.bind_keys(if cx.platform_info().is_mac() {
        key_bindings!("cmd")
    } else {
        key_bindings!("ctrl")
    });
}
