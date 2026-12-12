//! Optional high-resolution vertical scrolling on Windows. Some Logitech
//! software sends whole notches to the foreground window even while the
//! Bolt receiver is reporting fine steps. Observe those reports without
//! changing diversion, resolution or any other setting on the mouse.

use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, MouseWheelUnit, RawInput, ViewportId};
use hidapi::{HidApi, HidDevice};

use crate::store::Store;

const KEY: &str = "motion/logitech_wheel";

#[derive(Default)]
pub struct Wheel {
    enabled: bool,
    inside: Option<ViewportId>,
    session: Option<Session>,
}

impl Wheel {
    pub fn stop(&mut self) {
        self.session = None;
    }

    pub fn new(store: &Store) -> Self {
        Self { enabled: store.bool(KEY, false), ..Self::default() }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool, store: &mut Store) {
        if self.enabled != enabled {
            self.enabled = enabled;
            store.set_bool(KEY, enabled);
            self.session = None;
        }
    }

    pub(crate) fn input(&mut self, ctx: &egui::Context, input: &mut RawInput) -> Option<f64> {
        let id = input.viewport_id;
        for event in &input.events {
            match event {
                Event::PointerMoved(_) => self.inside = Some(id),
                Event::PointerGone if self.inside == Some(id) => self.inside = None,
                _ => {}
            }
        }
        if !self.enabled
            || !input.focused
            || self.inside != Some(id)
            || input.viewport().minimized == Some(true)
            || input.viewport().focused == Some(false)
        {
            if self.session.as_ref().is_some_and(|s| s.id == id || self.inside != Some(s.id) || !input.viewports.contains_key(&s.id)) {
                self.session = None;
            }
            return None;
        }
        if self.session.as_ref().is_none_or(|s| s.id != id) {
            self.session = Some(Session::start(ctx.clone(), id));
        }
        self.session.as_mut()?.merge(ctx, input, Instant::now())
    }
}

// Hold Windows line events briefly only after finding a compatible mouse.
// Either source can arrive first, on different repaints of the same turn.
const WAIT: Duration = Duration::from_millis(20);
const ECHO: Duration = Duration::from_millis(50);

#[derive(Default)]
struct Reports {
    ready: bool,
    notches: f64,
    motion: f64,
    last: Option<(Instant, f64)>,
}

impl Reports {
    /// Retain the physical distance for fields. For scrolling and zooming,
    /// measure speed at the receiver, before several reports can be batched
    /// into one frame. A pause starts the next fine adjustment afresh.
    fn push(&mut self, notches: f64, now: Instant) {
        // A reversal starts a fresh adjustment too. Cap the time since
        // the last report so a whole notch always gets its full travel.
        const FINE_SPEED: f64 = 2.0; // notches per second
        const FULL_SPEED: f64 = 8.0;
        let dt = self
            .last
            .filter(|(_, prev)| prev.signum() == notches.signum())
            .map_or(1.0 / FULL_SPEED, |(t, _)| now.saturating_duration_since(t).as_secs_f64().clamp(0.001, 1.0 / FULL_SPEED));
        let speed = notches.abs() / dt;

        // The smallest MX Master 4 packet measured 2/15 of a notch.
        // Windows with Chrome focused delivered as little as 1/120.
        // Approximate that low-speed response, preserving finer input
        // from devices that already supply it.
        const FINE_GAIN: f64 = (1.0 / 120.0) / (2.0 / 15.0);
        let fine = ((1.0 / 120.0) / notches.abs()).clamp(FINE_GAIN, 1.0);
        let t = ((speed - FINE_SPEED) / (FULL_SPEED - FINE_SPEED)).clamp(0.0, 1.0);
        let gain = fine + (1.0 - fine) * t * t * (3.0 - 2.0 * t);
        self.notches += notches;
        self.motion += notches * gain;
        self.last = Some((now, notches));
    }
}

#[derive(Default)]
struct Session {
    id: ViewportId,
    reports: Arc<Mutex<Reports>>,
    pending: Vec<Event>,
    since: Option<Instant>,
}

impl Session {
    fn start(ctx: egui::Context, id: ViewportId) -> Self {
        let session = Self { id, ..Self::default() };
        if cfg!(test) {
            return session;
        }
        let reports = Arc::downgrade(&session.reports);
        // The worker has no owning reference between reads. Leaving the
        // window, losing focus or disabling the preference ends the session.
        let _ = std::thread::Builder::new().name("Logitech wheel".into()).spawn(move || listen(reports, ctx, id));
        session
    }

    /// Append one event for scrolling and zoom. Return the original wheel
    /// distance for number fields, including other devices in this frame.
    fn merge(&mut self, ctx: &egui::Context, input: &mut RawInput, now: Instant) -> Option<f64> {
        let (ready, notches, motion, last) = {
            let mut reports = self.reports.lock().unwrap();
            (reports.ready, std::mem::take(&mut reports.notches), std::mem::take(&mut reports.motion), reports.last)
        };
        let direct = notches != 0.0 || motion != 0.0 || last.is_some_and(|(t, _)| now.saturating_duration_since(t) < ECHO);
        if direct {
            self.pending.clear();
            self.since = None;
        }
        if ready || direct {
            input.events.retain_mut(|event| {
                let Event::MouseWheel { unit: MouseWheelUnit::Line, delta, source, .. } = event else { return true };
                if delta.y == 0.0 || matches!(source, egui::MouseWheelSource::Trackpad | egui::MouseWheelSource::Momentum) {
                    return true;
                }
                // Preserve horizontal scrolling, including a separate thumb wheel.
                let y = std::mem::take(&mut delta.y);
                let keep = delta.x != 0.0;
                if !direct {
                    self.since.get_or_insert(now);
                    let mut vertical = event.clone();
                    if let Event::MouseWheel { delta, .. } = &mut vertical {
                        *delta = egui::vec2(0.0, y);
                    }
                    self.pending.push(vertical);
                }
                keep
            });
        }
        if let Some(start) = self.since {
            let elapsed = now.duration_since(start);
            if !ready || elapsed >= WAIT {
                input.events.append(&mut self.pending);
                self.since = None;
            } else {
                ctx.request_repaint_after_for(WAIT - elapsed, self.id);
            }
        }
        if notches != 0.0 || motion != 0.0 {
            let modifiers = input
                .events
                .iter()
                .rev()
                .find_map(|event| match event {
                    Event::ModifiersChanged(m) => Some(*m),
                    _ => None,
                })
                .unwrap_or_else(|| ctx.input_for(self.id, |i| i.modifiers));
            let physical = crate::widgets::wheel_distance(&input.events) + notches;
            input.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: egui::vec2(0.0, motion as f32),
                modifiers,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            return Some(physical);
        }
        None
    }
}

// HID++ 2.0 feature 0x2121, HiRes Wheel, tables 2, 4 and 9.
// https://lekensteyn.nl/files/logitech/x2121_hires_wheel.pdf
struct Mouse {
    slot: u8,
    feature: u8,
    multiplier: u8,
}

impl Mouse {
    fn probe(slot: u8, mut query: impl FnMut([u8; 5]) -> Option<u8>) -> Option<Self> {
        // Root.getFeature, getWheelCapability and getWheelMode only.
        let feature = query([slot, 0, 0x0d, 0x21, 0x21])?;
        if feature == 0 {
            return None;
        }
        let multiplier = query([slot, feature, 0x0d, 0, 0])?;
        let mode = query([slot, feature, 0x1d, 0, 0])?;
        // A diverted mouse may be in low resolution while idle. Keep listening
        // and trust each movement's own resolution bit, including the first
        // fine movement after a mode change.
        (multiplier > 1 && mode & 1 != 0).then_some(Self { slot, feature, multiplier })
    }

    fn notches(&self, bytes: &[u8]) -> Option<f64> {
        let &[0x11, slot, feature, 0, flags, hi, lo, ..] = bytes else { return None };
        if slot != self.slot || feature != self.feature || flags & 0x10 == 0 {
            return None;
        }
        let counts = i16::from_be_bytes([hi, lo]);
        (counts != 0).then(|| f64::from(counts) / f64::from(self.multiplier))
    }
}

fn query(device: &HidDevice, reports: &Weak<Mutex<Reports>>, request: [u8; 5]) -> Option<u8> {
    reports.upgrade()?;
    let mut packet = [0; 20];
    packet[0] = 0x11;
    packet[1..6].copy_from_slice(&request);
    device.write(&packet).ok()?;
    let start = Instant::now();
    // The first reply can take over half a second as a mouse wakes.
    // Wait on the worker only, giving up promptly when the pointer leaves.
    let timeout = Duration::from_millis(if request[1] == 0 { 1500 } else { 180 });
    while reports.strong_count() > 0 && start.elapsed() < timeout {
        let n = device.read_timeout(&mut packet, 30).ok()?;
        if n < 5 || packet[0] != 0x11 || packet[1] != request[0] {
            continue;
        }
        if packet[2..4] == request[1..3] {
            return Some(packet[4]);
        }
        // HID++ errors echo the feature and function. Move straight to the
        // next slot if this one has no responding device.
        if packet[2] == 0xff && packet[3..5] == request[1..3] {
            return None;
        }
    }
    None
}

fn connect(reports: &Weak<Mutex<Reports>>) -> Option<(HidDevice, Mouse)> {
    let api = HidApi::new().ok()?;
    for info in api
        .device_list()
        .filter(|info| (info.vendor_id(), info.product_id(), info.usage_page(), info.usage()) == (0x046d, 0xc548, 0xff00, 2))
    {
        let Ok(device) = info.open_device(&api) else { continue };
        for slot in 1..=6 {
            reports.upgrade()?;
            if let Some(mouse) = Mouse::probe(slot, |request| query(&device, reports, request)) {
                return Some((device, mouse));
            }
        }
    }
    None
}

fn listen(reports: Weak<Mutex<Reports>>, ctx: egui::Context, id: ViewportId) {
    while reports.strong_count() > 0 {
        if let Some((device, mouse)) = connect(&reports) {
            if let Some(shared) = reports.upgrade() {
                shared.lock().unwrap().ready = true;
            }
            let mut bytes = [0; 20];
            while reports.strong_count() > 0 {
                let Ok(n) = device.read_timeout(&mut bytes, 50) else { break };
                if let Some(delta) = mouse.notches(&bytes[..n]) {
                    let Some(shared) = reports.upgrade() else { return };
                    shared.lock().unwrap().push(delta, Instant::now());
                    ctx.request_repaint_of(id);
                }
            }
            if let Some(shared) = reports.upgrade() {
                shared.lock().unwrap().ready = false;
            }
        }
        if reports.strong_count() == 0 {
            return;
        }
        // A sleeping mouse may not answer until it moves again.
        std::thread::sleep(Duration::from_secs(3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(y: f32) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: egui::vec2(0.0, y),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        }
    }

    #[test]
    fn a_mouse_in_low_resolution_can_start_sending_fine_steps_without_reconnecting() {
        let probe = |mode| {
            Mouse::probe(1, |request| match request {
                [1, 0, 0x0d, 0x21, 0x21] => Some(18),
                [1, 18, 0x0d, 0, 0] => Some(15),
                [1, 18, 0x1d, 0, 0] => Some(mode),
                _ => panic!("unexpected command {request:?}"),
            })
        };
        for mode in [1, 3] {
            let mouse = probe(mode).unwrap();
            assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x01, 0, 1]), None);
            assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x11, 0, 2]), Some(2.0 / 15.0));
            assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x01, 255, 255]), None);
        }
        assert!(probe(0).is_none());
        assert!(probe(2).is_none());
    }

    #[test]
    fn signed_counts_are_fractions_of_the_reported_multiplier() {
        let mouse = Mouse { slot: 1, feature: 18, multiplier: 15 };
        assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x11, 0, 2]), Some(2.0 / 15.0));
        assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x12, 255, 220]), Some(-36.0 / 15.0));
        for bytes in [
            &[17, 1, 18, 0, 0x11, 0][..],
            &[17, 2, 18, 0, 0x11, 0, 2],
            &[17, 1, 10, 0, 0x11, 0, 2],
            &[17, 1, 18, 1, 0x11, 0, 2],
            &[17, 1, 18, 0, 0x01, 0, 2],
            &[17, 1, 18, 0, 0x11, 0, 0],
        ] {
            assert_eq!(mouse.notches(bytes), None);
        }
    }

    #[test]
    fn direct_motion_replaces_windows_echo_in_either_order() {
        let ctx = egui::Context::default();
        let now = Instant::now();
        for order in [-1, 0, 1] {
            let mut session = Session::default();
            session.reports.lock().unwrap().ready = true;
            let mut input = RawInput::default();
            if order < 0 {
                input.events.push(line(1.0));
                session.merge(&ctx, &mut input, now);
                assert!(input.events.is_empty());
            }
            if order == 0 {
                input.events.push(line(1.0));
            }
            input.events.push(Event::ModifiersChanged(egui::Modifiers::SHIFT));
            let t = now + Duration::from_millis(8);
            session.reports.lock().unwrap().push(2.0 / 15.0, t);
            assert_eq!(session.merge(&ctx, &mut input, t), Some(2.0 / 15.0));
            assert!(matches!(input.events.as_slice(), [Event::ModifiersChanged(_),
                Event::MouseWheel { delta, modifiers, .. }] if delta.y == 1.0 / 120.0 && modifiers.shift));
            input.events.clear();
            if order > 0 {
                input.events.push(line(1.0));
            }
            session.merge(&ctx, &mut input, t + WAIT);
            assert!(input.events.is_empty());
            session.merge(&ctx, &mut input, t + ECHO);
            assert!(input.events.is_empty());
        }
    }

    #[test]
    fn standard_wheels_fall_back_and_other_axes_pass_through() {
        let ctx = egui::Context::default();
        let mut session = Session::default();
        let now = Instant::now();
        let mut input = RawInput { events: vec![line(-1.0)], ..Default::default() };
        session.merge(&ctx, &mut input, now);
        assert_eq!(input.events, [line(-1.0)]);
        session.reports.lock().unwrap().ready = true;
        session.merge(&ctx, &mut input, now);
        assert!(input.events.is_empty());
        session.merge(&ctx, &mut input, now + WAIT);
        assert_eq!(input.events, [line(-1.0)]);
        let mut pixels = line(4.0);
        if let Event::MouseWheel { unit, .. } = &mut pixels {
            *unit = MouseWheelUnit::Point;
        }
        let mut horizontal = line(0.0);
        if let Event::MouseWheel { delta, .. } = &mut horizontal {
            delta.x = 2.0;
        }
        input.events = vec![horizontal.clone(), pixels.clone(), line(1.0)];
        session.reports.lock().unwrap().push(0.25, now + ECHO);
        session.merge(&ctx, &mut input, now + ECHO);
        assert_eq!(input.events[..2], [horizontal, pixels]);
        assert_eq!(input.events.len(), 3);
    }

    #[test]
    fn egui_receives_one_fractional_event_for_both_scrolling_and_zoom() {
        let ctx = egui::Context::default();
        let mut store = Store::open();
        store.set_bool(KEY, true);
        let wheel = crate::windows_wheel::install(&ctx, &store);
        crate::windows_wheel::set_scroll_lines(&ctx, 1);
        let input = RawInput { events: vec![Event::PointerMoved(egui::pos2(32.0, 32.0))], ..Default::default() };
        ctx.run_ui(input, |_| {}).textures_delta.clear();
        let reports = wheel.lock().unwrap().session.as_ref().unwrap().reports.clone();
        let now = Instant::now();
        {
            let mut reports = reports.lock().unwrap();
            reports.ready = true;
            reports.push(2.0 / 15.0, now);
        }
        let input = RawInput { events: vec![line(1.0)], ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            let notches = crate::widgets::wheel_notches(ui.ctx());
            assert!((notches - 1.0 / 360.0).abs() < 1e-7);
            assert!((crate::widgets::wheel_log_zoom(notches).exp() - 1.02f64.powf(1.0 / 24.0)).abs() < 1e-7);
            assert!((ui.input(|i| i.smooth_scroll_delta.y) - 40.0 / 360.0).abs() < 1e-5);
            assert!((crate::windows_wheel::field_notches(ui.ctx(), notches) - 2.0 / 15.0).abs() < 1e-7);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn slow_turns_keep_fine_endpoints_and_fast_packets_keep_their_travel() {
        let now = Instant::now();
        let mut reports = Reports::default();
        let packet = 2.0 / 15.0;
        reports.push(packet, now);
        assert!((reports.motion - 1.0 / 120.0).abs() < 1e-12);
        reports.push(-packet, now + Duration::from_millis(8));
        assert_eq!(reports.motion, 0.0);
        reports.push(packet, now + Duration::from_millis(250));
        assert!((reports.motion - 1.0 / 120.0).abs() < 1e-12);
        let start = reports.motion;
        for i in 1..=15 {
            reports.push(packet, now + Duration::from_millis(250 + i * 8));
        }
        assert!((reports.motion - start - 2.0).abs() < 1e-12);
        reports.push(-1.0, now + Duration::from_secs(3));
        assert!((reports.motion - start - 1.0).abs() < 1e-12);
        reports.push(1.0 / 240.0, now + Duration::from_secs(4));
        assert!((reports.motion - start - 1.0 - 1.0 / 240.0).abs() < 1e-12);
    }

    #[test]
    fn direct_and_chrome_wheel_steps_move_the_profile_by_the_same_amount() {
        let mut h = crate::ui_tests::harness();
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.state_mut().zoom_ms = 650;
        let wheel = h.state().wheel.clone();
        wheel.lock().unwrap().enabled = true;
        crate::windows_wheel::set_scroll_lines(&h.ctx, 1);
        h.run_steps(3);
        let at = h.state().regions.profile.center();
        h.input_mut().events.push(Event::PointerMoved(at));
        h.run_steps(1);
        let reports = wheel.lock().unwrap().session.as_ref().unwrap().reports.clone();
        let initial = h.state().main_plot.view.shown.unwrap().width();
        {
            let mut reports = reports.lock().unwrap();
            reports.ready = true;
            reports.push(2.0 / 15.0, Instant::now());
        }
        h.input_mut().events.push(line(1.0));
        h.run_steps(50);
        let zoomed = h.state().main_plot.view.shown.unwrap().width();
        assert!((initial / zoomed - 1.02f64.powf(1.0 / 24.0)).abs() < 1e-5);

        // Chrome takes focus. Windows now supplies the small delta directly.
        h.input_mut().focused = false;
        h.input_mut().events.push(line(-1.0 / 120.0));
        h.run_steps(50);
        assert!(wheel.lock().unwrap().session.is_none());
        let restored = h.state().main_plot.view.shown.unwrap().width();
        assert!((initial / restored - 1.0).abs() < 1e-5);
    }

    #[test]
    fn opt_in_is_saved_and_losing_focus_releases_the_reader() {
        let mut store = Store::open();
        let mut wheel = Wheel::new(&store);
        let ctx = egui::Context::default();
        let mut input = RawInput { events: vec![Event::PointerMoved(egui::Pos2::ZERO), line(1.0)], ..Default::default() };
        wheel.input(&ctx, &mut input);
        assert!(!wheel.enabled() && wheel.session.is_none());
        wheel.set_enabled(true, &mut store);
        assert!(Wheel::new(&store).enabled());
        for leave in [false, true] {
            wheel.session = Some(Session::default());
            input.focused = leave;
            if leave {
                input.events.push(Event::PointerGone);
            }
            wheel.input(&ctx, &mut input);
            assert!(wheel.session.is_none());
            assert_eq!(input.events[1], line(1.0));
        }
        wheel.set_enabled(false, &mut store);
        assert!(!Wheel::new(&store).enabled());
    }
}
