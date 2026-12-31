use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Bounds, Context, DragMoveEvent, MouseDownEvent, Pixels, ScrollHandle, Window, canvas, div,
    fill, point, prelude::*, px, rgb, size,
};

use crate::app::AppView;
use crate::gantt::{GanttData, timeline_content_width};

pub(crate) const SCROLLBAR_WIDTH: f32 = 10.0;
const SCROLLBAR_THUMB_WIDTH: f32 = 6.0;
const SCROLLBAR_MIN_THUMB: f32 = 24.0;
const SCROLLBAR_TRACK_PADDING: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollbarKind {
    GanttVertical,
    GanttHorizontal,
    ResourceList,
    Assignments,
    Inspector,
}

impl ScrollbarKind {
    #[cfg(test)]
    pub(crate) const ALL: [Self; 5] = [
        Self::GanttVertical,
        Self::GanttHorizontal,
        Self::ResourceList,
        Self::Assignments,
        Self::Inspector,
    ];

    pub(crate) fn index(self) -> usize {
        match self {
            Self::GanttVertical => 0,
            Self::GanttHorizontal => 1,
            Self::ResourceList => 2,
            Self::Assignments => 3,
            Self::Inspector => 4,
        }
    }

    pub(crate) fn is_horizontal(self) -> bool {
        matches!(self, Self::GanttHorizontal)
    }

    pub(crate) fn debug_selector(self) -> &'static str {
        match self {
            Self::GanttVertical => "gantt-vertical-scrollbar",
            Self::GanttHorizontal => "gantt-horizontal-scrollbar",
            Self::ResourceList => "resource-list-scrollbar",
            Self::Assignments => "assignments-scrollbar",
            Self::Inspector => "inspector-scrollbar",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScrollbarGeometry {
    pub(crate) track: Bounds<Pixels>,
    pub(crate) thumb: Bounds<Pixels>,
    pub(crate) max_offset: f32,
    pub(crate) scrollable: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ScrollbarGeometryStore {
    inner: Rc<RefCell<[ScrollbarGeometry; 5]>>,
}

impl ScrollbarGeometryStore {
    pub(crate) fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new([ScrollbarGeometry::default(); 5])),
        }
    }

    pub(crate) fn get(&self, kind: ScrollbarKind) -> ScrollbarGeometry {
        self.inner.borrow()[kind.index()]
    }

    pub(crate) fn set(&self, kind: ScrollbarKind, geometry: ScrollbarGeometry) {
        self.inner.borrow_mut()[kind.index()] = geometry;
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollbarDrag {
    pub(crate) kind: ScrollbarKind,
    pub(crate) track_origin: f32,
    pub(crate) track_length: f32,
    pub(crate) thumb_length: f32,
    pub(crate) max_offset: f32,
    pub(crate) grab_offset: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ThumbMetrics {
    pub(crate) thumb_start: f32,
    pub(crate) thumb_length: f32,
    pub(crate) max_offset: f32,
    pub(crate) scrollable: bool,
}

/// Computes the thumb length, travel, and maximum scroll offset of a scrollbar.
/// All lengths are in the same units as `offset` and `max_offset`.
pub(crate) fn thumb_metrics(
    track_length: f32,
    viewport_length: f32,
    content_length: f32,
    offset: f32,
) -> ThumbMetrics {
    let max_offset = (content_length - viewport_length).max(0.0);
    if track_length <= 0.0 || viewport_length <= 0.0 || max_offset <= 0.5 {
        return ThumbMetrics {
            thumb_start: 0.0,
            thumb_length: track_length.max(0.0),
            max_offset,
            scrollable: false,
        };
    }
    let ratio = (viewport_length / content_length.max(viewport_length)).clamp(0.0, 1.0);
    let thumb_length =
        (track_length * ratio).clamp(SCROLLBAR_MIN_THUMB.min(track_length), track_length);
    let travel = (track_length - thumb_length).max(0.0);
    let progress = (offset / max_offset).clamp(0.0, 1.0);
    ThumbMetrics {
        thumb_start: travel * progress,
        thumb_length,
        max_offset,
        scrollable: true,
    }
}

fn build_geometry(
    bounds: Bounds<Pixels>,
    horizontal: bool,
    viewport_length: f32,
    content_length: f32,
    offset: f32,
) -> ScrollbarGeometry {
    let track_length = if horizontal {
        bounds.size.width.as_f32()
    } else {
        bounds.size.height.as_f32()
    };
    let metrics = thumb_metrics(track_length, viewport_length, content_length, offset);
    if !metrics.scrollable {
        return ScrollbarGeometry {
            track: bounds,
            thumb: Bounds::default(),
            max_offset: 0.0,
            scrollable: false,
        };
    }
    let thumb = if horizontal {
        let track_y = bounds.origin.y.as_f32();
        let track_height = bounds.size.height.as_f32();
        let thumb_height = SCROLLBAR_THUMB_WIDTH.min(track_height);
        Bounds::new(
            point(
                px(bounds.origin.x.as_f32() + metrics.thumb_start),
                px(track_y + (track_height - thumb_height) / 2.0),
            ),
            size(px(metrics.thumb_length), px(thumb_height)),
        )
    } else {
        let track_x = bounds.origin.x.as_f32();
        let track_width = bounds.size.width.as_f32();
        let thumb_width = SCROLLBAR_THUMB_WIDTH.min(track_width);
        Bounds::new(
            point(
                px(track_x + (track_width - thumb_width) / 2.0),
                px(bounds.origin.y.as_f32() + metrics.thumb_start),
            ),
            size(px(thumb_width), px(metrics.thumb_length)),
        )
    };
    ScrollbarGeometry {
        track: bounds,
        thumb,
        max_offset: metrics.max_offset,
        scrollable: true,
    }
}

fn paint_scrollbar(geometry: ScrollbarGeometry, window: &mut Window) {
    if !geometry.scrollable {
        return;
    }
    let track = geometry.track;
    let pad = SCROLLBAR_TRACK_PADDING;
    let track_bounds = Bounds::new(
        point(
            px(track.origin.x.as_f32() + pad),
            px(track.origin.y.as_f32() + pad),
        ),
        size(
            px((track.size.width.as_f32() - pad * 2.0).max(0.0)),
            px((track.size.height.as_f32() - pad * 2.0).max(0.0)),
        ),
    );
    window.paint_quad(fill(track_bounds, rgb(0xE2E8F0)).corner_radii(px(4.0)));
    window.paint_quad(fill(geometry.thumb, rgb(0x64748B)).corner_radii(px(3.0)));
}

impl AppView {
    fn scroll_handle_for(&self, kind: ScrollbarKind) -> ScrollHandle {
        match kind {
            ScrollbarKind::GanttVertical => self.table_scroll.0.borrow().base_handle.clone(),
            ScrollbarKind::ResourceList => self.resource_scroll.0.borrow().base_handle.clone(),
            ScrollbarKind::Assignments => self.assignment_scroll.0.borrow().base_handle.clone(),
            ScrollbarKind::Inspector => self.inspector_scroll.clone(),
            ScrollbarKind::GanttHorizontal => {
                unreachable!("the Gantt timeline is not a ScrollHandle")
            }
        }
    }

    pub(crate) fn scrollbar_geometry(&self, kind: ScrollbarKind) -> ScrollbarGeometry {
        self.scrollbar_geometry.get(kind)
    }

    pub(crate) fn render_scrollbar(
        &self,
        kind: ScrollbarKind,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        self.render_scrollbar_inner(kind, None, cx)
    }

    pub(crate) fn render_gantt_horizontal_scrollbar(
        &self,
        data: Rc<GanttData>,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        self.render_scrollbar_inner(ScrollbarKind::GanttHorizontal, Some((data, width)), cx)
    }

    fn render_scrollbar_inner(
        &self,
        kind: ScrollbarKind,
        gantt: Option<(Rc<GanttData>, f32)>,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        let horizontal = kind.is_horizontal();
        let geometry_store = self.scrollbar_geometry.clone();
        let debug_id = kind.debug_selector();
        let canvas_el = if let Some((data, width)) = gantt {
            canvas(
                move |bounds, _window, _cx| {
                    let ppd = data.pixels_per_day.max(1.0);
                    let content_width = timeline_content_width(&data);
                    let viewport_width = width.max(0.0);
                    let max_offset = (content_width - viewport_width).max(0.0);
                    let offset = (data.offset_days * ppd).clamp(0.0, max_offset);
                    let geometry =
                        build_geometry(bounds, true, viewport_width, content_width, offset);
                    geometry_store.set(kind, geometry);
                    geometry
                },
                move |_bounds, geometry, window, _cx| paint_scrollbar(geometry, window),
            )
            .size_full()
            .into_any_element()
        } else {
            let handle = self.scroll_handle_for(kind);
            canvas(
                move |bounds, _window, _cx| {
                    let max_offset = if horizontal {
                        handle.max_offset().x.as_f32().max(0.0)
                    } else {
                        handle.max_offset().y.as_f32().max(0.0)
                    };
                    let handle_viewport = if horizontal {
                        handle.bounds().size.width.as_f32()
                    } else {
                        handle.bounds().size.height.as_f32()
                    };
                    let track_length = if horizontal {
                        bounds.size.width.as_f32()
                    } else {
                        bounds.size.height.as_f32()
                    };
                    let viewport_length = if handle_viewport > 0.0 {
                        handle_viewport
                    } else {
                        track_length
                    };
                    let content_length = viewport_length + max_offset;
                    let offset = if horizontal {
                        (-handle.offset().x.as_f32()).clamp(0.0, max_offset)
                    } else {
                        (-handle.offset().y.as_f32()).clamp(0.0, max_offset)
                    };
                    let geometry =
                        build_geometry(bounds, horizontal, viewport_length, content_length, offset);
                    geometry_store.set(kind, geometry);
                    geometry
                },
                move |_bounds, geometry, window, _cx| {
                    paint_scrollbar(geometry, window);
                },
            )
            .size_full()
            .into_any_element()
        };

        let mut track = div()
            .id(debug_id)
            .debug_selector(move || debug_id.to_owned())
            .absolute()
            .cursor_pointer();
        track = if horizontal {
            track
                .left(px(0.0))
                .right(px(SCROLLBAR_WIDTH))
                .bottom(px(0.0))
                .h(px(SCROLLBAR_WIDTH))
        } else {
            track
                .top(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .w(px(SCROLLBAR_WIDTH))
        };

        track
            .child(canvas_el)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    let geometry = this.scrollbar_geometry(kind);
                    if !geometry.scrollable {
                        return;
                    }
                    let horizontal = kind.is_horizontal();
                    let track_origin = if horizontal {
                        geometry.track.origin.x.as_f32()
                    } else {
                        geometry.track.origin.y.as_f32()
                    };
                    let track_length = if horizontal {
                        geometry.track.size.width.as_f32()
                    } else {
                        geometry.track.size.height.as_f32()
                    };
                    let thumb_origin = if horizontal {
                        geometry.thumb.origin.x.as_f32()
                    } else {
                        geometry.thumb.origin.y.as_f32()
                    };
                    let thumb_length = if horizontal {
                        geometry.thumb.size.width.as_f32()
                    } else {
                        geometry.thumb.size.height.as_f32()
                    };
                    let pointer = if horizontal {
                        event.position.x.as_f32()
                    } else {
                        event.position.y.as_f32()
                    };
                    let grab_offset =
                        if pointer >= thumb_origin && pointer <= thumb_origin + thumb_length {
                            pointer - thumb_origin
                        } else {
                            let travel = (track_length - thumb_length).max(0.0);
                            let centered = thumb_length / 2.0;
                            let local = pointer - track_origin - centered;
                            let fraction = if travel > 0.0 {
                                (local / travel).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            this.set_scrollbar_offset(
                                kind,
                                fraction * geometry.max_offset,
                                geometry.max_offset,
                                cx,
                            );
                            centered
                        };
                    this.scrollbar_drag = Some(ScrollbarDrag {
                        kind,
                        track_origin,
                        track_length,
                        thumb_length,
                        max_offset: geometry.max_offset,
                        grab_offset,
                    });
                    cx.stop_propagation();
                }),
            )
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_drag(kind, |_, _, _, cx| cx.new(|_| gpui::Empty))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<ScrollbarKind>, _window, cx| {
                    this.handle_scrollbar_mouse_move(&event.event, cx);
                }),
            )
    }

    pub(crate) fn handle_scrollbar_mouse_move(
        &mut self,
        event: &gpui::MouseMoveEvent,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.scrollbar_drag else {
            return;
        };
        let pointer = if drag.kind.is_horizontal() {
            event.position.x.as_f32()
        } else {
            event.position.y.as_f32()
        };
        let travel = (drag.track_length - drag.thumb_length).max(0.0);
        let local = pointer - drag.track_origin - drag.grab_offset;
        let fraction = if travel > 0.0 {
            (local / travel).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.set_scrollbar_offset(drag.kind, fraction * drag.max_offset, drag.max_offset, cx);
    }

    pub(crate) fn set_scrollbar_offset(
        &mut self,
        kind: ScrollbarKind,
        offset: f32,
        max_offset: f32,
        cx: &mut Context<Self>,
    ) {
        if kind == ScrollbarKind::GanttHorizontal {
            let ppd = self.gantt_scale.pixels_per_day();
            let max_days = (max_offset / ppd).max(0.0);
            let days = (offset / ppd).clamp(0.0, max_days);
            if (self.gantt_offset_days - days).abs() > 0.0001 {
                self.gantt_offset_days = days;
                cx.notify();
            }
            return;
        }
        let handle = self.scroll_handle_for(kind);
        let handle_max = handle.max_offset().y.as_f32().abs().max(0.0);
        let limit = max_offset.min(handle_max);
        let current = handle.offset();
        let target_y = -offset.clamp(0.0, limit);
        if (current.y.as_f32() - target_y).abs() > 0.01 {
            handle.set_offset(point(current.x, px(target_y)));
            cx.notify();
        }
    }
}
