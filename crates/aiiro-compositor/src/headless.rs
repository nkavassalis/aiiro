//! Minimal [`Backend`] with no output and no renderer — the host for the
//! nested test tier and the `aiiro-headless` dev binary on this GPU-less
//! box. All scene output goes through [`crate::AnvilState::render_offscreen`].

use smithay::{
    input::keyboard::LedState,
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::Transform,
};

use crate::{state::{AnvilState, Backend}};

#[derive(Debug, Default)]
pub struct HeadlessData;

impl Backend for HeadlessData {
    fn seat_name(&self) -> String {
        String::from("aiiro-headless")
    }
    fn reset_buffers(&mut self, _output: &Output) {}
    fn early_import(&mut self, _surface: &WlSurface) {}
    fn update_led_state(&mut self, _led_state: LedState) {}
}

/// A virtual 1280x1024 output mapped at the origin of the space.
///
/// Not cosmetic: smithay's `Space::element_under` and
/// `AnvilState::update_keyboard_focus` hit-test **through outputs** — with
/// zero mapped outputs nothing is ever focused or raised (scar
/// 2026-12-14). Both the nested test harness and `aiiro-headless` map this
/// so focus/stacking logic is exercisable without a real display.
pub fn map_headless_output<BackendData: Backend + 'static>(
    state: &mut AnvilState<BackendData>,
    width: i32,
    height: i32,
) -> Output {
    let mode = Mode {
        size: (width, height).into(),
        refresh: 60_000,
    };
    let output = Output::new(
        String::from("aiiro-headless-0"),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: String::from("aiiro"),
            model: String::from("headless"),
        },
    );
    output.change_current_state(
        Some(mode),
        Some(Transform::Normal),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);
    state.space.map_output(&output, (0, 0));
    output
}
