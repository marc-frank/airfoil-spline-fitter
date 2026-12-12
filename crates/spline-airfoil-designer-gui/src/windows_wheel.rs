//! Windows supplies wheel ticks. Chromium first converts them to the
//! user's configured lines per tick, then to 100 pixels per three lines.
//! Do the same conversion once, whichever window has focus.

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
    lines: Option<u32>,
}

pub fn install(ctx: &egui::Context, store: &Store) -> Arc<Mutex<Wheel>> {
    let wheel = Arc::new(Mutex::new(Wheel::new(store)));
    ctx.add_plugin(Hook {
        wheel: Arc::downgrade(&wheel),
        #[cfg(test)]
        lines: Some(BROWSER_NOTCH_LINES as u32),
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
        normalize(ctx, input, direct, || {
            #[cfg(test)]
            if let Some(lines) = self.lines {
                return lines;
            }
            scroll_lines()
        });
    }
}

/// Keep headless tests independent of the host's mouse preferences.
#[cfg(test)]
pub fn set_scroll_lines(ctx: &egui::Context, lines: u32) {
    ctx.with_plugin::<Hook, _>(|hook| hook.lines = Some(lines)).unwrap();
}

fn scroll_lines() -> u32 {
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut u32, flags: u32) -> i32;
    }
    const SPI_GETWHEELSCROLLLINES: u32 = 0x0068;
    let mut lines = 0;
    // SAFETY: SPI_GETWHEELSCROLLLINES writes one UINT to the supplied pointer.
    if unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, &mut lines, 0) } != 0 {
        lines
    } else {
        BROWSER_NOTCH_LINES as u32
    }
}

fn field_id(id: ViewportId) -> egui::Id {
    id.0.with("physical wheel turns")
}

/// Called after merging duplicate reports and before egui computes scrolling.
fn normalize(ctx: &egui::Context, input: &mut RawInput, direct_notches: Option<f64>, mut lines: impl FnMut() -> u32) {
    if !input.events.iter().any(|e| matches!(e, Event::MouseWheel { .. })) {
        return;
    }
    let key = field_id(input.viewport_id);
    let physical = direct_notches.unwrap_or_else(|| crate::widgets::wheel_distance(&input.events));
    let mut speed = None;
    let mut horizontal = Vec::new();
    for event in &mut input.events {
        let Event::MouseWheel { unit, delta, source, modifiers, phase } = event else { continue };
        if *unit != MouseWheelUnit::Line || delta.y == 0.0 || matches!(source, MouseWheelSource::Trackpad | MouseWheelSource::Momentum) {
            continue;
        }
        let count = *speed.get_or_insert_with(&mut lines);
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
        if speed != Some(0) && (speed.is_some() || direct_notches.is_some()) {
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
                normalize(&ctx, &mut desktop, None, || lines);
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
    fn horizontal_touchpad_and_page_input_keep_their_units() {
        let ctx = egui::Context::default();
        let mut input = RawInput {
            events: vec![
                Event::Copy,
                event(MouseWheelUnit::Line, 2.0, 0.0),
                event(MouseWheelUnit::Point, 1.0, -40.0),
                event(MouseWheelUnit::Page, 0.0, 1.0),
            ],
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
        normalize(&ctx, &mut input, None, || panic!("no vertical line event"));
        assert_eq!(input.events, before);
        input.events = vec![event(MouseWheelUnit::Line, 2.0, -1.0)];
        normalize(&ctx, &mut input, None, || u32::MAX);
        assert_eq!(input.events, [event(MouseWheelUnit::Page, 0.0, -1.0), event(MouseWheelUnit::Line, 2.0, 0.0)]);
    }
}
