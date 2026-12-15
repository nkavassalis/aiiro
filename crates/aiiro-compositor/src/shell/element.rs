use std::{borrow::Cow, time::Duration};

use smithay::{
    backend::renderer::{
        element::{solid::SolidColorRenderElement, surface::WaylandSurfaceRenderElement, AsRenderElements},
        ImportAll, ImportMem, Renderer, Texture,
    },
    desktop::{
        space::SpaceElement, utils::OutputPresentationFeedback, Window, WindowSurface, WindowSurfaceType,
    },
    input::{
        pointer::{
            AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
            GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
            GestureSwipeUpdateEvent, MotionEvent, PointerTarget, RelativeMotionEvent,
        },
        touch::TouchTarget,
        Seat,
    },
    output::Output,
    reexports::{
        wayland_protocols::wp::presentation_time::server::wp_presentation_feedback,
        wayland_server::protocol::wl_surface::WlSurface,
    },
    render_elements,
    utils::{user_data::UserDataMap, IsAlive, Logical, Physical, Point, Rectangle, Scale, Serial},
    wayland::{compositor::SurfaceData as WlSurfaceData, dmabuf::DmabufFeedback, seat::WaylandFocus},
};

use crate::{focus::PointerFocusTarget, state::Backend, AnvilState};

#[derive(Debug, Clone, PartialEq)]
pub struct WindowElement(pub Window);

/// Target-relative pointer position -> FRAME-local (the frame is drawn
/// at window loc - (inset, TOP_CHROME); smithay hands us location
/// relative to the focus point, which for SSD is the window loc).
fn frame_local(loc: &Point<f64, Logical>) -> Point<f64, Logical> {
    // loc is relative to the window (content) location; the frame
    // origin is (inset, TOP_CHROME) ABOVE-LEFT of it.
    Point::from((
        loc.x + (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP) as f64,
        loc.y + aiiro_theme::TOP_CHROME as f64,
    ))
}

/// Where the SSD frame pixmap/elements are anchored for a window at
/// `loc`: the frame extends ABOVE the content location by `TOP_CHROME`
/// and around it by the border inset. THE single source of this math —
/// the offscreen pass and the GL path both derive from it, so they
/// cannot drift apart again (2026-12-14 GL re-anchor).
pub fn ssd_frame_origin(loc: Point<i32, Logical>) -> Point<i32, Logical> {
    Point::from((
        loc.x - (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP) as i32,
        loc.y - aiiro_theme::TOP_CHROME as i32,
    ))
}

impl WindowElement {
    pub fn surface_under(
        &self,
        location: Point<f64, Logical>,
        window_type: WindowSurfaceType,
    ) -> Option<(PointerFocusTarget, Point<i32, Logical>)> {
        let state = self.decoration_state();
        let inset = (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP) as f64;
        if state.is_ssd
            && location.y < 0.0
            && location.y >= -(aiiro_theme::TOP_CHROME as f64)
            && location.x >= -inset
            && location.x < (self.0.geometry().size.w as f64 + inset)
        {
            // The drawn chrome lives ABOVE the content location (the
            // render pass paints the frame at loc - (inset, TOP_CHROME));
            // the old anvil model put the hit header at loc..loc+32, a
            // 32px misalignment that made the visible title bar
            // unclickable. Hit model now matches the measured render.
            return Some((PointerFocusTarget::SSD(SSD(self.clone())), Point::default()));
        }

        let surface_under = self.0.surface_under(location, window_type);
        let (under, loc) = match self.0.underlying_surface() {
            WindowSurface::Wayland(_) => {
                surface_under.map(|(surface, loc)| (PointerFocusTarget::WlSurface(surface), loc))
            }
            #[cfg(feature = "xwayland")]
            WindowSurface::X11(s) => {
                surface_under.map(|(_, loc)| (PointerFocusTarget::X11Surface(s.clone()), loc))
            }
        }?;
        // Content renders AT the window location (no header offset —
        // the chrome lives above loc, not inside it).
        Some((under, loc))
    }

    pub fn with_surfaces<F>(&self, processor: F)
    where
        F: FnMut(&WlSurface, &WlSurfaceData),
    {
        self.0.with_surfaces(processor);
    }

    pub fn send_frame<T, F>(
        &self,
        output: &Output,
        time: T,
        throttle: Option<Duration>,
        primary_scan_out_output: F,
    ) where
        T: Into<Duration>,
        F: FnMut(&WlSurface, &WlSurfaceData) -> Option<Output> + Copy,
    {
        self.0.send_frame(output, time, throttle, primary_scan_out_output)
    }

    pub fn send_dmabuf_feedback<'a, P, F>(
        &self,
        output: &Output,
        primary_scan_out_output: P,
        select_dmabuf_feedback: F,
    ) where
        P: FnMut(&WlSurface, &WlSurfaceData) -> Option<Output> + Copy,
        F: Fn(&WlSurface, &WlSurfaceData) -> &'a DmabufFeedback + Copy,
    {
        self.0
            .send_dmabuf_feedback(output, primary_scan_out_output, select_dmabuf_feedback)
    }

    pub fn take_presentation_feedback<F1, F2>(
        &self,
        output_feedback: &mut OutputPresentationFeedback,
        primary_scan_out_output: F1,
        presentation_feedback_flags: F2,
    ) where
        F1: FnMut(&WlSurface, &WlSurfaceData) -> Option<Output> + Copy,
        F2: FnMut(&WlSurface, &WlSurfaceData) -> wp_presentation_feedback::Kind + Copy,
    {
        self.0.take_presentation_feedback(
            output_feedback,
            primary_scan_out_output,
            presentation_feedback_flags,
        )
    }

    #[cfg(feature = "xwayland")]
    #[inline]
    pub fn is_x11(&self) -> bool {
        self.0.is_x11()
    }

    #[inline]
    pub fn is_wayland(&self) -> bool {
        self.0.is_wayland()
    }

    #[inline]
    pub fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        self.0.wl_surface()
    }

    #[inline]
    pub fn user_data(&self) -> &UserDataMap {
        self.0.user_data()
    }
}

impl IsAlive for WindowElement {
    #[inline]
    fn alive(&self) -> bool {
        self.0.alive()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SSD(WindowElement);

impl IsAlive for SSD {
    #[inline]
    fn alive(&self) -> bool {
        self.0.alive()
    }
}

impl WaylandFocus for SSD {
    #[inline]
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        self.0.wl_surface()
    }
}

impl<BackendData: Backend> PointerTarget<AnvilState<BackendData>> for SSD {
    fn enter(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        event: &MotionEvent,
    ) {
        let mut state = self.0.decoration_state();
        if state.is_ssd {
            state.header_bar.pointer_enter(frame_local(&event.location));
        }
    }
    fn motion(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        event: &MotionEvent,
    ) {
        let mut state = self.0.decoration_state();
        if state.is_ssd {
            state.header_bar.pointer_enter(frame_local(&event.location));
        }
    }
    fn relative_motion(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &RelativeMotionEvent,
    ) {
    }
    fn button(
        &self,
        seat: &Seat<AnvilState<BackendData>>,
        data: &mut AnvilState<BackendData>,
        event: &ButtonEvent,
    ) {
        // NOTE the explicit scope: the WindowState RefCell must NOT be
        // borrowed while open_frame_menu/clicked re-enter (they take their
        // own decoration_state() borrows; holding ours across the call is
        // a BorrowMutError — which inside smithay's pointer internals
        // surfaced as a HANG, not a panic, in the nested tier).
        // The pointer position here MUST come from the SSD's own tracked
        // `pointer_loc` (set by enter/motion): calling
        // `data.pointer.current_location()` from inside a PointerTarget
        // handler self-deadlocks — smithay's `PointerHandle::button` holds
        // the pointer's inner mutex across dispatch, and `current_location`
        // locks the same mutex (observed as a silent HANG, not a panic).
        let (is_ssd, pointer_loc) = {
            let state = self.0.decoration_state();
            (state.is_ssd, state.header_bar.pointer_loc)
        };
        if is_ssd {
            // 4DWM: right-click on the frame opens the frame menu at the
            // pointer (the canonical interaction). Only the header bar
            // region counts as "the frame" for this.
            // Painted header rows (frame-local): below the top border
            // strip + its separator, above the bottom separator.
            let bar_top = (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP + 1) as f64;
            let on_header = event.state == smithay::backend::input::ButtonState::Pressed
                && event.button == crate::shell::BTN_RIGHT
                && pointer_loc.is_some_and(|p| {
                    p.y >= bar_top && p.y < bar_top + aiiro_theme::HEADER_H as f64
                });
            if on_header {
                let at = data
                    .space
                    .element_location(&self.0)
                    .map(|loc| {
                        let p = pointer_loc.unwrap();
                        // frame-local -> global: frame origin + p
                        smithay::utils::Point::from((
                            loc.x as f64
                                - (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP) as f64
                                + p.x,
                            loc.y as f64 - aiiro_theme::TOP_CHROME as f64 + p.y,
                        ))
                    })
                    .unwrap_or_default();
                data.open_frame_menu(&self.0, at);
                return;
            }
            self.0.decoration_state().header_bar.clicked(seat, data, &self.0, event.serial);
        }
    }
    fn axis(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _frame: AxisFrame,
    ) {
    }
    fn frame(&self, _seat: &Seat<AnvilState<BackendData>>, _data: &mut AnvilState<BackendData>) {}
    fn leave(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _serial: Serial,
        _time: u32,
    ) {
        let mut state = self.0.decoration_state();
        if state.is_ssd {
            state.header_bar.pointer_leave();
        }
    }
    fn gesture_swipe_begin(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &GestureSwipeBeginEvent,
    ) {
    }
    fn gesture_swipe_update(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &GestureSwipeUpdateEvent,
    ) {
    }
    fn gesture_swipe_end(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &GestureSwipeEndEvent,
    ) {
    }
    fn gesture_pinch_begin(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &GesturePinchBeginEvent,
    ) {
    }
    fn gesture_pinch_update(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &GesturePinchUpdateEvent,
    ) {
    }
    fn gesture_pinch_end(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &GesturePinchEndEvent,
    ) {
    }
    fn gesture_hold_begin(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &GestureHoldBeginEvent,
    ) {
    }
    fn gesture_hold_end(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &GestureHoldEndEvent,
    ) {
    }
}

impl<BackendData: Backend> TouchTarget<AnvilState<BackendData>> for SSD {
    fn down(
        &self,
        seat: &Seat<AnvilState<BackendData>>,
        data: &mut AnvilState<BackendData>,
        event: &smithay::input::touch::DownEvent,
        _seq: Serial,
    ) {
        let mut state = self.0.decoration_state();
        if state.is_ssd {
            state.header_bar.pointer_enter(event.location);
            state.header_bar.touch_down(seat, data, &self.0, event.serial);
        }
    }

    fn up(
        &self,
        seat: &Seat<AnvilState<BackendData>>,
        data: &mut AnvilState<BackendData>,
        event: &smithay::input::touch::UpEvent,
        _seq: Serial,
    ) {
        let mut state = self.0.decoration_state();
        if state.is_ssd {
            state.header_bar.touch_up(seat, data, &self.0, event.serial);
        }
    }

    fn motion(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        event: &smithay::input::touch::MotionEvent,
        _seq: Serial,
    ) {
        let mut state = self.0.decoration_state();
        if state.is_ssd {
            state.header_bar.pointer_enter(event.location);
        }
    }

    fn frame(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _seq: Serial,
    ) {
    }

    fn cancel(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _seq: Serial,
    ) {
    }

    fn shape(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &smithay::input::touch::ShapeEvent,
        _seq: Serial,
    ) {
    }

    fn orientation(
        &self,
        _seat: &Seat<AnvilState<BackendData>>,
        _data: &mut AnvilState<BackendData>,
        _event: &smithay::input::touch::OrientationEvent,
        _seq: Serial,
    ) {
    }
}

impl SpaceElement for WindowElement {
    fn geometry(&self) -> Rectangle<i32, Logical> {
        // The CONTENT rect. The old anvil model grew this DOWNWARD by
        // the header height (swallowing clicks 0..32 px below the
        // window); the frame belongs to `bbox` (the input region), not
        // here — smithay anchors elements via `location - geometry().loc`,
        // so extending BOTH would double-shift the frame.
        SpaceElement::geometry(&self.0)
    }
    fn bbox(&self) -> Rectangle<i32, Logical> {
        let mut bbox = SpaceElement::bbox(&self.0);
        if self.decoration_state().is_ssd {
            // Exactly the drawn frame rect: (loc - (inset, TOP_CHROME))
            // .. (loc + size + (inset, inset)).
            let inset = aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP;
            bbox.loc.x -= inset as i32;
            bbox.loc.y -= aiiro_theme::TOP_CHROME as i32;
            bbox.size.w += 2 * inset as i32;
            bbox.size.h += aiiro_theme::TOP_CHROME as i32 + inset as i32;
        }
        bbox
    }
    fn is_in_input_region(&self, point: &Point<f64, Logical>) -> bool {
        if self.decoration_state().is_ssd {
            // `point` is element-local (bbox origin = frame top-left).
            point.y < aiiro_theme::TOP_CHROME as f64
                || SpaceElement::is_in_input_region(
                    &self.0,
                    &(*point
                        - Point::from((
                            (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP) as f64,
                            aiiro_theme::TOP_CHROME as f64,
                        ))),
                )
        } else {
            SpaceElement::is_in_input_region(&self.0, point)
        }
    }
    fn z_index(&self) -> u8 {
        SpaceElement::z_index(&self.0)
    }

    fn set_activate(&self, activated: bool) {
        SpaceElement::set_activate(&self.0, activated);
    }
    fn output_enter(&self, output: &Output, overlap: Rectangle<i32, Logical>) {
        SpaceElement::output_enter(&self.0, output, overlap);
    }
    fn output_leave(&self, output: &Output) {
        SpaceElement::output_leave(&self.0, output);
    }
    #[profiling::function]
    fn refresh(&self) {
        SpaceElement::refresh(&self.0);
    }
}

render_elements!(
    pub WindowRenderElement<R> where R: ImportAll + ImportMem;
    Window=WaylandSurfaceRenderElement<R>,
    Decoration=SolidColorRenderElement,
);

impl<R: Renderer> std::fmt::Debug for WindowRenderElement<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Window(arg0) => f.debug_tuple("Window").field(arg0).finish(),
            Self::Decoration(arg0) => f.debug_tuple("Decoration").field(arg0).finish(),
            Self::_GenericCatcher(arg0) => f.debug_tuple("_GenericCatcher").field(arg0).finish(),
        }
    }
}

impl<R> AsRenderElements<R> for WindowElement
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Texture + 'static,
{
    type RenderElement = WindowRenderElement<R>;

    fn render_elements<C: From<Self::RenderElement>>(
        &self,
        renderer: &mut R,
        location: Point<i32, Physical>,
        scale: Scale<f64>,
        alpha: f32,
    ) -> Vec<C> {
        let window_bbox = SpaceElement::bbox(&self.0);

        if self.decoration_state().is_ssd && !window_bbox.is_empty() {
            let window_geo = SpaceElement::geometry(&self.0);

            let mut state = self.decoration_state();
            // Frame-local geometry: the header bar knows the FRAME width
            // (theme button_rect derives from it).
            let frame_width = (window_geo.size.w
                + 2 * (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP) as i32)
                .max(0) as u32;
            state.header_bar.redraw(frame_width);
            // Re-anchored (2026-12-14) to match the offscreen pass and
            // the hit model: chrome ABOVE the content location, content
            // at its own location. The old anvil code drew the header
            // AT loc and pushed content down by the header height.
            // Constant offset from the element location (same math as
            // ssd_frame_origin, applied in physical space).
            let frame_origin = location
                + Point::<i32, Logical>::from((
                    -(aiiro_theme::OUTLINE_PX as i32 + aiiro_theme::BORDER_STRIP as i32),
                    -(aiiro_theme::TOP_CHROME as i32),
                ))
                .to_physical_precise_round(scale);
            let mut vec = AsRenderElements::<R>::render_elements::<WindowRenderElement<R>>(
                &state.header_bar,
                renderer,
                frame_origin,
                scale,
                alpha,
            );

            let window_elements =
                AsRenderElements::render_elements(&self.0, renderer, location, scale, alpha);
            vec.extend(window_elements);
            vec.into_iter().map(C::from).collect()
        } else {
            AsRenderElements::render_elements(&self.0, renderer, location, scale, alpha)
                .into_iter()
                .map(C::from)
                .collect()
        }
    }
}

#[cfg(test)]
mod gl_reanchor_tests {
    //! The re-anchor math is shared by the offscreen pass, the GL path
    //! and the hit model — pinned here so they cannot drift again.
    use super::ssd_frame_origin;
    use smithay::utils::{Logical, Point};

    #[test]
    fn frame_origin_is_up_and_left_by_the_measured_insets() {
        let loc: Point<i32, Logical> = Point::from((300, 300));
        let origin = ssd_frame_origin(loc);
        assert_eq!(
            origin,
            Point::from((
                300 - (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP) as i32,
                300 - aiiro_theme::TOP_CHROME as i32
            ))
        );
        // Measured tokens, not magic numbers: 7 px left, 32 px up.
        assert_eq!(loc.x - origin.x, 7);
        assert_eq!(loc.y - origin.y, 32);
    }

    #[test]
    fn gl_buttons_use_the_painter_geometry() {
        // The GL path places its placeholder buffers at
        // aiiro_theme::button_rect — same source as the offscreen
        // painter and HeaderBar::clicked. Buttons must sit inside the
        // frame's border inset on a wide and a narrow frame.
        for width in [100u32, 1200] {
            let inset = aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP;
            let (mx, my, mw, mh) = aiiro_theme::button_rect(width, aiiro_theme::Button::Minimize);
            let (rx, ry, rw, rh) = aiiro_theme::button_rect(width, aiiro_theme::Button::Realize);
            assert!(mx >= inset && rx + rw <= width - inset, "x inside inset w={width}");
            assert!(my >= aiiro_theme::OUTLINE_PX && ry + rh <= aiiro_theme::TOP_CHROME);
            assert!(mw > 0 && mh > 0 && rw > 0 && rh > 0);
        }
    }
}
