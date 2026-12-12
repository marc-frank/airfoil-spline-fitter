//! Windows supplies fractions of wheel ticks. Chromium scales horizontal
//! movement by the system's character count and vertical movement by lines.
//! Its 100 pixels per three units then go through widgets::wheel_as_desktop.
//! https://chromium.googlesource.com/chromium/src/+/main/ui/events/blink/web_input_event_builders_win.cc

use std::sync::{Arc, Mutex, Weak};

use eframe::egui::{self, Event, MouseWheelSource, MouseWheelUnit, RawInput, ViewportId};

use crate::logitech::Wheel;
use crate::store::Store;
use crate::widgets::BROWSER_NOTCH_LINES;

// eframe's app hook skips immediate viewports. An egui plugin handles
// native dialogs too. Only the app owns the optional Logitech reader.
struct Hook {
    wheel: Weak<Mutex<Wheel>>,
    #[cfg(test)]
    speed: [u32; 2],
}

pub fn install(ctx: &egui::Context, store: &Store) -> Arc<Mutex<Wheel>> {
    let wheel = Arc::new(Mutex::new(Wheel::new(store)));
    ctx.add_plugin(Hook {
        wheel: Arc::downgrade(&wheel),
        #[cfg(test)]
        speed: [BROWSER_NOTCH_LINES as u32; 2],
    });
    wheel
}

impl egui::Plugin for Hook {
    fn debug_name(&self) -> &'static str {
        "Windows wheel"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut RawInput) {
        let Some(wheel) = self.wheel.upgrade() else { return };
        let direct = wheel.lock().unwrap().input(ctx, input);
        #[cfg(test)]
        let speed = |axis| self.speed[axis];
        #[cfg(not(test))]
        let speed = system_speed;
        normalize(ctx, input, direct, speed);
    }
}

#[cfg(test)]
pub fn set_scroll_lines(ctx: &egui::Context, lines: u32) {
    ctx.with_plugin::<Hook, _>(|hook| hook.speed[1] = lines).unwrap();
}

#[cfg(test)]
pub fn set_scroll_chars(ctx: &egui::Context, chars: u32) {
    ctx.with_plugin::<Hook, _>(|hook| hook.speed[0] = chars).unwrap();
}

#[cfg(not(test))]
fn system_speed(axis: usize) -> u32 {
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut u32, flags: u32) -> i32;
    }
    const SPI_GETWHEELSCROLLLINES: u32 = 0x0068;
    const SPI_GETWHEELSCROLLCHARS: u32 = 0x006c;
    let action = [SPI_GETWHEELSCROLLCHARS, SPI_GETWHEELSCROLLLINES][axis];
    let mut count = 0;
    // SAFETY: Each of these read-only actions writes one UINT to the pointer.
    if unsafe { SystemParametersInfoW(action, 0, &mut count, 0) } != 0 {
        count
    } else {
        // Chromium's defaults if the Windows settings cannot be read.
        [1, 3][axis]
    }
}

fn field_id(id: ViewportId) -> egui::Id {
    id.0.with("physical wheel turns")
}

/// Called after merging duplicate reports and before egui computes scrolling.
fn normalize(ctx: &egui::Context, input: &mut RawInput, direct_notches: Option<f64>, mut setting: impl FnMut(usize) -> u32) {
    if !input.events.iter().any(|e| matches!(e, Event::MouseWheel { .. })) {
        return;
    }
    let key = field_id(input.viewport_id);
    let physical = direct_notches.unwrap_or_else(|| crate::widgets::wheel_distance(&input.events));
    let mut lines = None;
    let mut characters = None;
    let mut horizontal = Vec::new();
    for event in &mut input.events {
        let Event::MouseWheel { unit, delta, source, modifiers, phase } = event else { continue };
        if *unit != MouseWheelUnit::Line || matches!(source, MouseWheelSource::Trackpad | MouseWheelSource::Momentum) {
            continue;
        }
        // winit has already flipped WM_MOUSEHWHEEL into the same direction
        // as a browser event in egui. Apply Chromium's per-axis Windows
        // scaling permanently, whether the window is focused or not.
        if delta.x != 0.0 {
            let count = *characters.get_or_insert_with(|| setting(0));
            delta.x *= count as f32 / BROWSER_NOTCH_LINES;
        }
        if delta.y == 0.0 {
            continue;
        }
        let count = *lines.get_or_insert_with(|| setting(1));
        if count == u32::MAX {
            // The page preference only applies to the vertical axis.
            if delta.x != 0.0 {
                horizontal.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: egui::vec2(std::mem::take(&mut delta.x), 0.0),
                    source: *source,
                    modifiers: *modifiers,
                    phase: *phase,
                });
            }
            *unit = MouseWheelUnit::Page;
        } else {
            delta.y *= count as f32 / BROWSER_NOTCH_LINES;
        }
    }
    input.events.extend(horizontal);
    ctx.data_mut(|d| {
        if lines != Some(0) && (lines.is_some() || direct_notches.is_some()) {
            d.insert_temp(key, physical);
        } else {
            d.remove::<f64>(key);
        }
    });
}

/// Numeric fields step by physical notches, independent of scrolling speed.
/// Respect a dialog or another control that has consumed the wheel.
pub fn field_notches(ctx: &egui::Context, motion: f64) -> f64 {
    let key = field_id(ctx.viewport_id());
    if ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::MouseWheel { .. }))) {
        ctx.data(|d| d.get_temp::<f64>(key)).unwrap_or(motion)
    } else {
        motion
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::{wheel_as_desktop, wheel_distance, wheel_log_zoom};

    fn event(unit: MouseWheelUnit, x: f32, y: f32) -> Event {
        Event::MouseWheel {
            unit,
            delta: egui::vec2(x, y),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: MouseWheelSource::Unknown,
        }
    }

    #[test]
    fn line_and_fractional_deltas_match_chromium_at_each_windows_speed() {
        let ctx = egui::Context::default();
        for lines in [0, 1, 2, 3, 5, 10] {
            for ticks in [-600, -120, -15, -3, -1, 1, 2, 7, 120, 240] {
                let y = ticks as f32 / 120.0;
                let mut desktop = RawInput { events: vec![event(MouseWheelUnit::Line, 0.0, y)], ..Default::default() };
                normalize(&ctx, &mut desktop, None, |_| lines);
                // The Windows WebMouseWheelEventBuilder converts ticks to
                // lines, then to pixels, before eframe receives the event.
                let pixels = y * lines as f32 * (100.0 / 3.0);
                let mut browser = [event(MouseWheelUnit::Point, 0.0, pixels)];
                wheel_as_desktop(&mut browser);
                let (d, b) = (wheel_distance(&desktop.events), wheel_distance(&browser));
                assert!((d - b).abs() < 2e-6, "lines {lines}, ticks {ticks}: {d}, {b}");
                assert!((wheel_log_zoom(d) - wheel_log_zoom(b)).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn both_wheels_match_the_browser_with_independent_system_speeds() {
        let ctx = egui::Context::default();
        for [chars, lines] in [[3, 1], [1, 3], [0, 2], [4, 0], [5, 6]] {
            let mut raw = RawInput::default();
            let mut web = Vec::new();
            for ticks in [-240, -120, -20, -1, 1, 3, 120, 600] {
                let t = ticks as f32 / 120.0;
                raw.events.push(event(MouseWheelUnit::Line, -t, t));
                web.push(event(MouseWheelUnit::Point, -t * chars as f32 * (100.0 / 3.0), t * lines as f32 * (100.0 / 3.0)));
            }
            let mut calls = [0; 2];
            normalize(&ctx, &mut raw, None, |axis| {
                calls[axis] += 1;
                [chars, lines][axis]
            });
            assert_eq!(calls, [1, 1]);
            wheel_as_desktop(&mut web);
            for (native, browser) in raw.events.iter().zip(web) {
                let Event::MouseWheel { delta: d, .. } = native else { unreachable!() };
                let Event::MouseWheel { delta: w, .. } = browser else { unreachable!() };
                assert!((*d - w).length() < 2e-6, "chars {chars}, lines {lines}, {d:?} vs {w:?}");
            }
        }
        for focused in [true, false] {
            let mut raw = RawInput { focused, events: vec![event(MouseWheelUnit::Line, -1.0, 1.0)], ..Default::default() };
            normalize(&ctx, &mut raw, None, |axis| [3, 1][axis]);
            assert_eq!(raw.events, [event(MouseWheelUnit::Line, -1.0, 1.0 / 3.0)], "focused={focused}");
        }
    }

    #[test]
    fn touchpad_and_page_input_keep_their_units() {
        let ctx = egui::Context::default();
        let mut input = RawInput {
            events: vec![Event::Copy, event(MouseWheelUnit::Point, 1.0, -40.0), event(MouseWheelUnit::Page, 0.0, 1.0)],
            ..Default::default()
        };
        for device in [MouseWheelSource::Trackpad, MouseWheelSource::Momentum] {
            let mut e = event(MouseWheelUnit::Line, 0.0, 1.0);
            if let Event::MouseWheel { source, .. } = &mut e {
                *source = device;
            }
            input.events.push(e);
        }
        let before = input.events.clone();
        normalize(&ctx, &mut input, None, |_| panic!("no wheel tick"));
        assert_eq!(input.events, before);
        input.events = vec![event(MouseWheelUnit::Line, 2.0, -1.0)];
        normalize(&ctx, &mut input, None, |axis| [3, u32::MAX][axis]);
        assert_eq!(input.events, [event(MouseWheelUnit::Page, 0.0, -1.0), event(MouseWheelUnit::Line, 2.0, 0.0)]);
    }
}
