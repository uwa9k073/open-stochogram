use gpui::{
    ClickEvent, Context, DragMoveEvent, MouseButton, MouseDownEvent, MouseUpEvent, Render, Window,
    div, prelude::*, px, rgb,
};

use crate::app::{AppView, PanelFocus, SplitterKind, Tab};
use crate::components::widgets::btn_toggled;
use crate::constants::{
    MAX_INSPECTOR_WIDTH, MAX_RESOURCE_LIST_WIDTH, MAX_TASK_TABLE_WIDTH, MIN_ASSIGNMENTS_WIDTH,
    MIN_GANTT_WIDTH, MIN_INSPECTOR_WIDTH, MIN_RESOURCE_LIST_WIDTH, MIN_TASK_TABLE_WIDTH,
    SPLITTER_WIDTH,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PanelLayout {
    pub(crate) left_width: f32,
    pub(crate) inspector_width: f32,
    pub(crate) main_width: f32,
}

fn left_width_limits(tab: Tab) -> (f32, f32) {
    match tab {
        Tab::Gantt => (MIN_TASK_TABLE_WIDTH, MAX_TASK_TABLE_WIDTH),
        Tab::Resources => (MIN_RESOURCE_LIST_WIDTH, MAX_RESOURCE_LIST_WIDTH),
    }
}

fn main_min_width(tab: Tab) -> f32 {
    match tab {
        Tab::Gantt => MIN_GANTT_WIDTH,
        Tab::Resources => MIN_ASSIGNMENTS_WIDTH,
    }
}

fn splitter_space(show_inspector: bool) -> f32 {
    SPLITTER_WIDTH * if show_inspector { 2.0 } else { 1.0 }
}

fn inspector_width_for(
    tab: Tab,
    show_inspector: bool,
    available_width: f32,
    desired_inspector_width: f32,
) -> f32 {
    if !show_inspector {
        return 0.0;
    }
    let (left_min, _) = left_width_limits(tab);
    let max_inspector = (available_width - splitter_space(true) - left_min - main_min_width(tab))
        .clamp(MIN_INSPECTOR_WIDTH, MAX_INSPECTOR_WIDTH);
    desired_inspector_width.clamp(MIN_INSPECTOR_WIDTH, max_inspector)
}

pub(crate) fn compute_panel_layout(
    tab: Tab,
    show_inspector: bool,
    available_width: f32,
    desired_left_width: f32,
    desired_inspector_width: f32,
) -> PanelLayout {
    let inspector_width = inspector_width_for(
        tab,
        show_inspector,
        available_width,
        desired_inspector_width,
    );
    let (left_min, left_max) = left_width_limits(tab);
    let max_left =
        (available_width - splitter_space(show_inspector) - inspector_width - main_min_width(tab))
            .clamp(left_min, left_max);
    let left_width = desired_left_width.clamp(left_min, max_left);
    let main_width =
        (available_width - splitter_space(show_inspector) - inspector_width - left_width)
            .max(main_min_width(tab));
    PanelLayout {
        left_width,
        inspector_width,
        main_width,
    }
}

pub(crate) fn toggle_inspector_visibility(
    show_inspector: &mut bool,
    panel_focus: &mut Option<PanelFocus>,
) {
    if *show_inspector {
        *show_inspector = false;
        if *panel_focus == Some(PanelFocus::Inspector) {
            *panel_focus = None;
        }
    } else {
        *show_inspector = true;
        if panel_focus.is_some_and(|focus| focus != PanelFocus::Inspector) {
            *panel_focus = None;
        }
    }
}

impl AppView {
    pub(crate) fn render_main(&mut self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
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
            .child(
                btn_toggled("panel-split-view", "Split view", self.panel_focus.is_none()).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.panel_focus = None;
                        cx.notify();
                    }),
                ),
            )
            .child(
                btn_toggled(
                    "panel-left-only",
                    left_label,
                    self.panel_focus == Some(left_panel),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.panel_focus = if this.panel_focus == Some(left_panel) {
                        None
                    } else {
                        Some(left_panel)
                    };
                    cx.notify();
                })),
            )
            .child(
                btn_toggled(
                    "panel-right-only",
                    right_label,
                    self.panel_focus == Some(right_panel),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.panel_focus = if this.panel_focus == Some(right_panel) {
                        None
                    } else {
                        Some(right_panel)
                    };
                    cx.notify();
                })),
            )
            .child(
                btn_toggled(
                    "panel-inspector-only",
                    "Inspector",
                    self.panel_focus == Some(PanelFocus::Inspector),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.panel_focus = if this.panel_focus == Some(PanelFocus::Inspector) {
                        None
                    } else {
                        this.show_inspector = true;
                        Some(PanelFocus::Inspector)
                    };
                    cx.notify();
                })),
            )
            .child(
                btn_toggled(
                    "panel-toggle-inspector",
                    if self.show_inspector {
                        "Hide inspector"
                    } else {
                        "Show inspector"
                    },
                    self.show_inspector,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    toggle_inspector_visibility(&mut this.show_inspector, &mut this.panel_focus);
                    cx.notify();
                })),
            )
    }

    fn panel_layout(&self, available_width: f32) -> PanelLayout {
        let desired_left = match self.tab {
            Tab::Gantt => self.task_table_width,
            Tab::Resources => self.resource_list_width,
        };
        compute_panel_layout(
            self.tab,
            self.show_inspector,
            available_width,
            desired_left,
            self.inspector_width,
        )
    }

    fn max_left_width(&self, available_width: f32) -> f32 {
        let inspector_width = inspector_width_for(
            self.tab,
            self.show_inspector,
            available_width,
            self.inspector_width,
        );
        let (left_min, left_max) = left_width_limits(self.tab);
        (available_width
            - splitter_space(self.show_inspector)
            - inspector_width
            - main_min_width(self.tab))
        .clamp(left_min, left_max)
    }

    fn max_inspector_width(&self, available_width: f32) -> f32 {
        let layout = self.panel_layout(available_width);
        (available_width
            - splitter_space(self.show_inspector)
            - layout.left_width
            - main_min_width(self.tab))
        .clamp(MIN_INSPECTOR_WIDTH, MAX_INSPECTOR_WIDTH)
    }

    fn render_panel_content(&mut self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let available_width = window.viewport_size().width.as_f32();
        let layout = self.panel_layout(available_width);
        let left_width = layout.left_width;
        let inspector_width = layout.inspector_width;
        let main_width = layout.main_width;
        let tab = self.tab;
        let panel_focus = self.panel_focus;

        let focused_panel = match (tab, panel_focus) {
            (Tab::Gantt, Some(PanelFocus::TaskTable)) => Some(self.render_task_table(cx)),
            (Tab::Gantt, Some(PanelFocus::Gantt)) => Some(self.render_gantt(available_width, cx)),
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
                .min_h(px(0.))
                .h_full()
                .child(panel);
        }

        let panels = match tab {
            Tab::Gantt => div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .h_full()
                .child(
                    div()
                        .w(px(left_width))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .h_full()
                        .child(self.render_task_table(cx)),
                )
                .child(self.render_splitter(SplitterKind::TaskTable, left_width, cx))
                .child(self.render_gantt(main_width, cx)),
            Tab::Resources => div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .h_full()
                .child(
                    div()
                        .w(px(left_width))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .h_full()
                        .child(self.render_resource_list(cx)),
                )
                .child(self.render_splitter(SplitterKind::ResourceList, left_width, cx))
                .child(self.render_assignments(cx)),
        };

        let workspace = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .h_full()
            .child(panels);
        if self.show_inspector {
            workspace
                .child(self.render_splitter(SplitterKind::Inspector, inspector_width, cx))
                .child(
                    div()
                        .w(px(inspector_width))
                        .flex_shrink_0()
                        .min_h(px(0.))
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
            .debug_selector(move || id.to_owned())
            .w(px(SPLITTER_WIDTH))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(0x94A3B8))
            .hover(|style| style.bg(rgb(0x2563EB)))
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.splitter_drag_start = Some(crate::app::SplitterDragStart {
                        x: event.position.x.as_f32(),
                        width,
                        kind,
                    });
                }),
            )
            .on_drag(kind, |_, _, _, cx| cx.new(|_| gpui::Empty))
            .on_drag_move(cx.listener(
                move |this, event: &DragMoveEvent<SplitterKind>, window, cx| {
                    let Some(start) = this.splitter_drag_start else {
                        return;
                    };
                    let delta = event.event.position.x.as_f32() - start.x;
                    let available_width = window.viewport_size().width.as_f32();
                    match start.kind {
                        SplitterKind::TaskTable => {
                            let max_width = this.max_left_width(available_width);
                            this.task_table_width =
                                (start.width + delta).clamp(MIN_TASK_TABLE_WIDTH, max_width);
                        }
                        SplitterKind::ResourceList => {
                            let max_width = this.max_left_width(available_width);
                            this.resource_list_width =
                                (start.width + delta).clamp(MIN_RESOURCE_LIST_WIDTH, max_width);
                        }
                        SplitterKind::Inspector => {
                            let max_width = this.max_inspector_width(available_width);
                            this.inspector_width =
                                (start.width - delta).clamp(MIN_INSPECTOR_WIDTH, max_width);
                        }
                    }
                    cx.notify();
                },
            ))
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
            .capture_any_mouse_up(cx.listener(|this, _: &MouseUpEvent, _window, cx| {
                let splitter_ended = this.splitter_drag_start.take().is_some();
                let scrollbar_ended = this.scrollbar_drag.take().is_some();
                if splitter_ended || scrollbar_ended {
                    cx.notify();
                }
            }))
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
