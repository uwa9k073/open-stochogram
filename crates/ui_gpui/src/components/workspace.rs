use gpui::{
    ClickEvent, Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Render, Window,
    div, prelude::*, px, rgb,
};

use crate::app::{AppView, PanelFocus, SplitterKind, Tab};
use crate::components::widgets::btn;

impl AppView {
    pub(crate) fn render_main(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_hidden()
            .child(self.render_panel_controls(cx))
            .child(self.render_panel_content(window, cx))
    }

    fn render_panel_controls(&self, cx: &mut Context<Self>) -> gpui::Div {
        let (left_panel, left_label, right_panel, right_label) = match self.tab {
            Tab::Gantt => (
                PanelFocus::TaskTable,
                "Table only",
                PanelFocus::Gantt,
                "Timeline only",
            ),
            Tab::Resources => (
                PanelFocus::ResourceList,
                "Resources only",
                PanelFocus::Assignments,
                "Assignments only",
            ),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .h(px(34.))
            .px_2()
            .bg(rgb(0xF1F5F9))
            .border_b_1()
            .border_color(rgb(0xE2E8F0))
            .child(btn("panel-split-view", "Split view").on_click(cx.listener(
                |this, _: &ClickEvent, _window, cx| {
                    this.panel_focus = None;
                    cx.notify();
                },
            )))
            .child(btn("panel-left-only", left_label).on_click(cx.listener(
                move |this, _: &ClickEvent, _window, cx| {
                    this.panel_focus = if this.panel_focus == Some(left_panel) {
                        None
                    } else {
                        Some(left_panel)
                    };
                    cx.notify();
                },
            )))
            .child(btn("panel-right-only", right_label).on_click(cx.listener(
                move |this, _: &ClickEvent, _window, cx| {
                    this.panel_focus = if this.panel_focus == Some(right_panel) {
                        None
                    } else {
                        Some(right_panel)
                    };
                    cx.notify();
                },
            )))
            .child(
                btn("panel-inspector-only", "Inspector").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.panel_focus = if this.panel_focus == Some(PanelFocus::Inspector) {
                            None
                        } else {
                            this.show_inspector = true;
                            Some(PanelFocus::Inspector)
                        };
                        cx.notify();
                    },
                )),
            )
            .child(
                btn(
                    "panel-toggle-inspector",
                    if self.show_inspector {
                        "Hide inspector"
                    } else {
                        "Show inspector"
                    },
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.show_inspector = !this.show_inspector;
                    if !this.show_inspector && this.panel_focus == Some(PanelFocus::Inspector) {
                        this.panel_focus = None;
                    }
                    cx.notify();
                })),
            )
    }

    fn render_panel_content(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let available_width = window.viewport_size().width.as_f32();
        let inspector_width = if self.show_inspector {
            self.inspector_width
                .clamp(240.0, 600.0)
                .min((available_width - 318.0).max(240.0))
        } else {
            0.0
        };
        let task_table_width = self
            .task_table_width
            .clamp(300.0, 850.0)
            .min((available_width - inspector_width - 218.0).max(300.0));
        let resource_list_width = self
            .resource_list_width
            .clamp(260.0, 700.0)
            .min((available_width - inspector_width - 318.0).max(260.0));

        let focused_panel = match (self.tab, self.panel_focus) {
            (Tab::Gantt, Some(PanelFocus::TaskTable)) => Some(self.render_task_table(cx)),
            (Tab::Gantt, Some(PanelFocus::Gantt)) => Some(self.render_gantt(cx)),
            (Tab::Resources, Some(PanelFocus::ResourceList)) => Some(self.render_resource_list(cx)),
            (Tab::Resources, Some(PanelFocus::Assignments)) => Some(self.render_assignments(cx)),
            (_, Some(PanelFocus::Inspector)) => Some(self.render_inspector(cx)),
            _ => None,
        };

        if let Some(panel) = focused_panel {
            return div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(panel);
        }

        let panels = match self.tab {
            Tab::Gantt => div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(
                    div()
                        .w(px(task_table_width))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .h_full()
                        .child(self.render_task_table(cx)),
                )
                .child(self.render_splitter(SplitterKind::TaskTable, task_table_width, cx))
                .child(self.render_gantt(cx)),
            Tab::Resources => div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(
                    div()
                        .w(px(resource_list_width))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .h_full()
                        .child(self.render_resource_list(cx)),
                )
                .child(self.render_splitter(SplitterKind::ResourceList, resource_list_width, cx))
                .child(self.render_assignments(cx)),
        };

        let workspace = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                if !event.dragging() {
                    this.splitter_drag_start = None;
                    return;
                }
                let Some(start) = this.splitter_drag_start else {
                    return;
                };
                let delta = event.position.x.as_f32() - start.x;
                match start.kind {
                    SplitterKind::TaskTable => {
                        this.task_table_width = (start.width + delta).clamp(300.0, 850.0);
                    }
                    SplitterKind::ResourceList => {
                        this.resource_list_width = (start.width + delta).clamp(260.0, 700.0);
                    }
                    SplitterKind::Inspector => {
                        this.inspector_width = (start.width - delta).clamp(240.0, 600.0);
                    }
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _window, cx| {
                    if this.splitter_drag_start.is_some() {
                        this.splitter_drag_start = None;
                        cx.notify();
                    }
                }),
            )
            .child(panels);
        if self.show_inspector {
            workspace
                .child(self.render_splitter(SplitterKind::Inspector, inspector_width, cx))
                .child(
                    div()
                        .w(px(inspector_width))
                        .flex_shrink_0()
                        .h_full()
                        .child(self.render_inspector(cx)),
                )
        } else {
            workspace
        }
    }

    fn render_splitter(
        &self,
        kind: SplitterKind,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        let id = match kind {
            SplitterKind::TaskTable => "task-table-splitter",
            SplitterKind::ResourceList => "resource-list-splitter",
            SplitterKind::Inspector => "inspector-splitter",
        };
        div()
            .id(id)
            .w(px(6.))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(0x94A3B8))
            .hover(|style| style.bg(rgb(0x2563EB)))
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _window, _cx| {
                    this.splitter_drag_start = Some(crate::app::SplitterDragStart {
                        x: event.position.x.as_f32(),
                        width,
                        kind,
                    });
                }),
            )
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
            .child(self.render_main(window, cx))
            .child(self.render_status())
            .when(self.pending_action.is_some(), |view| {
                view.child(self.render_unsaved_overlay(cx))
            })
    }
}
