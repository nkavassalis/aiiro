use smithay::{
    backend::renderer::{
        element::{
            solid::{SolidColorBuffer, SolidColorRenderElement},
            AsRenderElements, Kind,
        },
        Renderer,
    },
    desktop::WindowSurface,
    input::Seat,
    utils::{Logical, Point, Serial},
};

use std::cell::{RefCell, RefMut};

use crate::{state::Backend, AnvilState};

use super::WindowElement;

pub struct WindowState {
    pub is_ssd: bool,
    pub header_bar: HeaderBar,
    /// Iconified to the (Phase-5) Front Panel: unmapped, not rendered.
    /// `minimized_loc` + `minimized_at` let the Super+Shift+Tab stopgap
    /// (and the future panel) restore it where it was, most-recent-first.
    pub minimized: bool,
    pub minimized_loc: Option<Point<i32, Logical>>,
    pub minimized_at: u64,
    /// Roll-up: frame chrome only, client contents hidden.
    pub shaded: bool,
    /// Stays on ALL desks (4DWM "Stick" — the desk this window ignores).
    pub stuck: bool,
    /// 4DWM desk (0-based). Assigned from `current_desk` at map time.
    pub desk: u8,
    /// Stacking preferences set via the frame menu Above/Below.
    pub above: bool,
    pub below: bool,
}

#[derive(Debug, Clone)]
pub struct HeaderBar {
    /// FRAME-local pointer position (frame pixmap coordinates: origin at
    /// the frame's top-left, i.e. window loc minus (inset, TOP_CHROME)).
    /// Painting and hit-testing share `aiiro_theme`'s geometry — the
    /// legacy anvil two-right-buttons model was removed (it contradicted
    /// the MEASURED theme: minimize left, realize right, no close).
    pub pointer_loc: Option<Point<f64, Logical>>,
    /// FRAME width (content + 2 * inset), matching `draw_frame`'s width.
    pub width: u32,
    pub hovered: Option<aiiro_theme::Button>,
    pub close_button_hover: bool,
    pub maximize_button_hover: bool,
    pub background: SolidColorBuffer,
    pub close_button: SolidColorBuffer,
    pub maximize_button: SolidColorBuffer,
}

const BG_COLOR: [f32; 4] = [0.75f32, 0.9f32, 0.78f32, 1f32];
const MAX_COLOR: [f32; 4] = [1f32, 0.965f32, 0.71f32, 1f32];
const CLOSE_COLOR: [f32; 4] = [1f32, 0.66f32, 0.612f32, 1f32];
const MAX_COLOR_HOVER: [f32; 4] = [0.71f32, 0.624f32, 0f32, 1f32];
const CLOSE_COLOR_HOVER: [f32; 4] = [0.75f32, 0.11f32, 0.016f32, 1f32];

pub const HEADER_BAR_HEIGHT: i32 = 32;
const BUTTON_HEIGHT: u32 = HEADER_BAR_HEIGHT as u32;
const BUTTON_WIDTH: u32 = 32;

impl HeaderBar {
    pub fn pointer_enter(&mut self, loc: Point<f64, Logical>) {
        self.pointer_loc = Some(loc);
        let hovered = if loc.x >= 0.0 && loc.y >= 0.0 {
            aiiro_theme::hit_test_button(self.width, loc.x as u32, loc.y as u32)
        } else {
            None
        };
        self.hovered = hovered;
        // GL-path cosmetics (Phase 7 GPU box; offscreen uses `hovered`).
        self.maximize_button_hover = hovered == Some(aiiro_theme::Button::Realize);
        self.close_button_hover = hovered == Some(aiiro_theme::Button::Minimize);
    }

    /// Touch on the header behaves like a press (no hover tracking).
    pub fn touch_down<BackendData: Backend>(
        &mut self,
        seat: &Seat<AnvilState<BackendData>>,
        state: &mut AnvilState<BackendData>,
        window: &WindowElement,
        serial: Serial,
    ) {
        self.clicked(seat, state, window, serial);
    }

    pub fn touch_up<BackendData: Backend>(
        &mut self,
        _seat: &Seat<AnvilState<BackendData>>,
        _state: &mut AnvilState<BackendData>,
        _window: &WindowElement,
        _serial: Serial,
    ) {
    }

    /// Hover computed against the current FRAME width (the render pass
    /// knows it exactly; `self.width` is GL-path bookkeeping).
    pub fn hovered_at(&self, frame_width: u32) -> Option<aiiro_theme::Button> {
        self.pointer_loc.as_ref().and_then(|loc| {
            if loc.x >= 0.0 && loc.y >= 0.0 {
                aiiro_theme::hit_test_button(frame_width, loc.x as u32, loc.y as u32)
            } else {
                None
            }
        })
    }

    pub fn pointer_leave(&mut self) {
        self.pointer_loc = None;
        self.hovered = None;
        self.maximize_button_hover = false;
        self.close_button_hover = false;
    }

    pub fn clicked<BackendData: Backend>(
        &mut self,
        seat: &Seat<AnvilState<BackendData>>,
        state: &mut AnvilState<BackendData>,
        window: &WindowElement,
        serial: Serial,
    ) {
        // The MEASURED frame has two buttons (minimize left, realize
        // right, NO close) — hit-testing goes through aiiro_theme so
        // painting and clicks cannot disagree (invariant #12 discipline).
        // The legacy anvil close/maximize-right-buttons model was
        // removed: it contradicted the painted theme.
        let frame_width =
            (window.0.geometry().size.w + 2 * (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP) as i32)
                .max(0) as u32;
        let button = self.hovered_at(frame_width);
        match button {
            Some(aiiro_theme::Button::Minimize) => {
                state.activate_menu_item(window, "Minimize");
            }
            Some(aiiro_theme::Button::Realize) => {
                state.activate_menu_item(window, "Maximize");
            }
            None => {
                // Plain title-bar press: 4DWM drags the window from the
                // title bar (same grab as Super+drag from anywhere).
                match window.0.underlying_surface() {
                    WindowSurface::Wayland(w) => {
                        let seat = seat.clone();
                        let toplevel = w.clone();
                        state
                            .handle
                            .insert_idle(move |data| data.move_request_xdg(&toplevel, &seat, serial));
                    }
                    #[cfg(feature = "xwayland")]
                    WindowSurface::X11(w) => {
                        let window = w.clone();
                        state
                            .handle
                            .insert_idle(move |data| data.move_request_x11(&window));
                    }
                }
            }
        }
    }

    pub fn redraw(&mut self, width: u32) {
        if width == 0 {
            self.width = 0;
            return;
        }

        self.background
            .update((width as i32, HEADER_BAR_HEIGHT), BG_COLOR);

        let mut needs_redraw_buttons = false;
        if width != self.width {
            needs_redraw_buttons = true;
            self.width = width;
        }

        if self
            .pointer_loc
            .as_ref()
            .map(|l| l.x >= (width - BUTTON_WIDTH) as f64)
            .unwrap_or(false)
            && (needs_redraw_buttons || !self.close_button_hover)
        {
            self.close_button
                .update((BUTTON_WIDTH as i32, BUTTON_HEIGHT as i32), CLOSE_COLOR_HOVER);
            self.close_button_hover = true;
        } else if !self
            .pointer_loc
            .as_ref()
            .map(|l| l.x >= (width - BUTTON_WIDTH) as f64)
            .unwrap_or(false)
            && (needs_redraw_buttons || self.close_button_hover)
        {
            self.close_button
                .update((BUTTON_WIDTH as i32, BUTTON_HEIGHT as i32), CLOSE_COLOR);
            self.close_button_hover = false;
        }

        if self
            .pointer_loc
            .as_ref()
            .map(|l| l.x >= (width - BUTTON_WIDTH * 2) as f64 && l.x <= (width - BUTTON_WIDTH) as f64)
            .unwrap_or(false)
            && (needs_redraw_buttons || !self.maximize_button_hover)
        {
            self.maximize_button
                .update((BUTTON_WIDTH as i32, BUTTON_HEIGHT as i32), MAX_COLOR_HOVER);
            self.maximize_button_hover = true;
        } else if !self
            .pointer_loc
            .as_ref()
            .map(|l| l.x >= (width - BUTTON_WIDTH * 2) as f64 && l.x <= (width - BUTTON_WIDTH) as f64)
            .unwrap_or(false)
            && (needs_redraw_buttons || self.maximize_button_hover)
        {
            self.maximize_button
                .update((BUTTON_WIDTH as i32, BUTTON_HEIGHT as i32), MAX_COLOR);
            self.maximize_button_hover = false;
        }
    }
}

impl<R: Renderer> AsRenderElements<R> for HeaderBar {
    type RenderElement = SolidColorRenderElement;

    fn render_elements<C: From<Self::RenderElement>>(
        &self,
        _renderer: &mut R,
        location: Point<i32, smithay::utils::Physical>,
        scale: smithay::utils::Scale<f64>,
        alpha: f32,
    ) -> Vec<C> {
        // `location` is the FRAME origin (see `ssd_frame_origin`).
        // Button placement comes from the same `aiiro_theme::button_rect`
        // the offscreen painter uses — painting and hit-testing share one
        // geometry. The SolidColor buffers are Phase-7 placeholders for
        // theme-painted buttons (their 32px squares overshoot the 27x21
        // rects; the GPU box iteration replaces them wholesale).
        let (mx, my, _, _) = aiiro_theme::button_rect(self.width, aiiro_theme::Button::Minimize);
        let (rx, ry, _, _) = aiiro_theme::button_rect(self.width, aiiro_theme::Button::Realize);

        vec![
            SolidColorRenderElement::from_buffer(
                &self.close_button,
                location + Point::<i32, Logical>::from((mx as i32, my as i32))
                    .to_physical_precise_round(scale),
                scale,
                alpha,
                Kind::Unspecified,
            )
            .into(),
            SolidColorRenderElement::from_buffer(
                &self.maximize_button,
                location + Point::<i32, Logical>::from((rx as i32, ry as i32))
                    .to_physical_precise_round(scale),
                scale,
                alpha,
                Kind::Unspecified,
            )
            .into(),
            SolidColorRenderElement::from_buffer(&self.background, location, scale, alpha, Kind::Unspecified)
                .into(),
        ]
    }
}

impl WindowElement {
    pub fn decoration_state(&self) -> RefMut<'_, WindowState> {
        self.user_data().insert_if_missing(|| {
            RefCell::new(WindowState {
                is_ssd: false,
                header_bar: HeaderBar {
                    hovered: None,
                    pointer_loc: None,
                    width: 0,
                    close_button_hover: false,
                    maximize_button_hover: false,
                    background: SolidColorBuffer::default(),
                    close_button: SolidColorBuffer::default(),
                    maximize_button: SolidColorBuffer::default(),
                },
                minimized: false,
                minimized_loc: None,
                minimized_at: 0,
                shaded: false,
                stuck: false,
                desk: 0,
                above: false,
                below: false,
            })
        });

        self.user_data()
            .get::<RefCell<WindowState>>()
            .unwrap()
            .borrow_mut()
    }

    pub fn set_ssd(&self, ssd: bool) {
        self.decoration_state().is_ssd = ssd;
    }
}
