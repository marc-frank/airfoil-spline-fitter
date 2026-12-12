//! Optional high-resolution vertical and horizontal scrolling on Windows. Some Logitech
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

// Match the indices of egui::Vec2. Each wheel has its own speed, pending
// Windows messages and duplicate suppression interval.
const X: usize = 0;
const Y: usize = 1;

#[derive(Clone, Copy, Default)]
struct Reports {
    fine_step: Option<f64>,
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

        // With Chrome focused, Windows delivered as little as 1/120 of a
        // notch. Approximate that response on the smallest direct report.
        let step = self.fine_step.unwrap_or(notches.abs()).min(notches.abs());
        let fine = ((1.0 / 120.0) / step).min(1.0);
        let t = ((speed - FINE_SPEED) / (FULL_SPEED - FINE_SPEED)).clamp(0.0, 1.0);
        let gain = fine + (1.0 - fine) * t * t * (3.0 - 2.0 * t);
        self.notches += notches;
        self.motion += notches * gain;
        self.last = Some((now, notches));
    }

    fn drain(&mut self) -> Self {
        let snapshot = *self;
        self.notches = 0.0;
        self.motion = 0.0;
        snapshot
    }

    fn moved(&self) -> bool {
        self.notches != 0.0 || self.motion != 0.0
    }
}

#[derive(Default)]
struct Pending {
    events: Vec<Event>,
    since: Option<Instant>,
}

impl Pending {
    fn merge(&mut self, ctx: &egui::Context, input: &mut RawInput, axis: usize, reports: Reports, now: Instant) {
        let direct = reports.moved() || reports.last.is_some_and(|(t, _)| now.saturating_duration_since(t) < ECHO);
        if direct {
            self.events.clear();
            self.since = None;
        }
        let ready = reports.fine_step.is_some();
        if ready || direct {
            input.events.retain_mut(|event| {
                let Event::MouseWheel { unit: MouseWheelUnit::Line, delta, source, .. } = event else { return true };
                if delta[axis] == 0.0 || matches!(source, egui::MouseWheelSource::Trackpad | egui::MouseWheelSource::Momentum) {
                    return true;
                }
                let amount = std::mem::take(&mut delta[axis]);
                let keep = *delta != egui::Vec2::ZERO;
                if !direct {
                    self.since.get_or_insert(now);
                    let mut held = event.clone();
                    if let Event::MouseWheel { delta, .. } = &mut held {
                        *delta = egui::Vec2::ZERO;
                        delta[axis] = amount;
                    }
                    self.events.push(held);
                }
                keep
            });
        }
        if let Some(start) = self.since {
            let elapsed = now.saturating_duration_since(start);
            if !ready || elapsed >= WAIT {
                input.events.append(&mut self.events);
                self.since = None;
            } else {
                ctx.request_repaint_after_for(WAIT - elapsed, input.viewport_id);
            }
        }
    }
}

#[derive(Default)]
struct Session {
    id: ViewportId,
    reports: Arc<Mutex<[Reports; 2]>>,
    pending: [Pending; 2],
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
        let [x, y] = self.reports.lock().unwrap().each_mut().map(Reports::drain);
        self.pending[X].merge(ctx, input, X, x, now);
        self.pending[Y].merge(ctx, input, Y, y, now);
        if x.moved() || y.moved() {
            let modifiers = input
                .events
                .iter()
                .rev()
                .find_map(|event| match event {
                    Event::ModifiersChanged(m) => Some(*m),
                    _ => None,
                })
                .unwrap_or_else(|| ctx.input_for(self.id, |i| i.modifiers));
            let physical = crate::widgets::wheel_distance(&input.events) + y.notches;
            input.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: egui::vec2(x.motion as f32, y.motion as f32),
                modifiers,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            return Some(physical);
        }
        None
    }
}

// HID++ 2.0 HiRes Wheel (0x2121) and Thumbwheel (0x2150).
// https://lekensteyn.nl/files/logitech/x2121_hires_wheel.pdf
// https://openlogi.org/hidpp/features/x2150-thumbwheel
#[derive(Clone, Copy)]
struct Sensor {
    feature: u8,
    notches_per_count: f64,
}

struct Mouse {
    slot: u8,
    sensors: [Option<Sensor>; 2],
}

type Reply = [u8; 16];

impl Mouse {
    fn probe(slot: u8, mut query: impl FnMut([u8; 5]) -> Option<Reply>) -> Option<Self> {
        // Only query feature indices, capabilities and current reporting modes.
        // Never change a wheel's diversion, resolution or direction.
        let primary = query([slot, 0, 0x0d, 0x21, 0x21])?[0];
        let horizontal = query([slot, 0, 0x0d, 0x21, 0x50]).map_or(0, |reply| reply[0]);
        let mut details = |feature| {
            if feature == 0 {
                return None;
            }
            let info = query([slot, feature, 0x0d, 0, 0])?;
            let status = query([slot, feature, 0x1d, 0, 0])?;
            Some((info, status))
        };
        let main = details(primary).and_then(|(info, status)| {
            let multiplier = info[0];
            // The mouse may switch to fine resolution after connecting.
            (multiplier > 1 && status[0] & 1 != 0).then(|| Sensor { feature: primary, notches_per_count: 1.0 / f64::from(multiplier) })
        });
        let thumb = details(horizontal).and_then(|(info, status)| {
            let native = u16::from_be_bytes([info[0], info[1]]);
            let diverted = u16::from_be_bytes([info[2], info[3]]);
            if status[0] != 1 || native == 0 || diverted <= native {
                return None;
            }
            // In egui, moving the content to the left (scrolling right)
            // has a negative X delta. Respect orientation and inversion.
            let sign = if (info[4] ^ status[1]) & 1 == 0 { 1.0 } else { -1.0 };
            Some(Sensor { feature: horizontal, notches_per_count: sign * f64::from(native) / f64::from(diverted) })
        });
        (main.is_some() || thumb.is_some()).then_some(Self { slot, sensors: [thumb, main] })
    }

    fn configure_reader(&self, reports: &mut [Reports; 2]) {
        // On the MX Master 4 the smallest main wheel report measured two
        // counts. A thumb wheel reports individual rotation increments.
        reports[X].fine_step = self.sensors[X].map(|s| s.notches_per_count.abs());
        reports[Y].fine_step = self.sensors[Y].map(|s| 2.0 * s.notches_per_count.abs());
    }

    fn notches(&self, bytes: &[u8]) -> Option<(usize, f64)> {
        let &[0x11, slot, feature, 0, a, b, ..] = bytes else { return None };
        if slot != self.slot {
            return None;
        }
        let axis = self.sensors.iter().position(|sensor| sensor.is_some_and(|s| s.feature == feature))?;
        let counts = match axis {
            // Only high-resolution reports. Windows handles ordinary ratchets.
            Y if a & 0x10 != 0 => i16::from_be_bytes([b, *bytes.get(6)?]),
            // Only actual rotation, skipping touch, proximity and taps.
            X if matches!(bytes.get(8), Some(1..=3)) => i16::from_be_bytes([a, b]),
            _ => return None,
        };
        let scale = self.sensors[axis]?.notches_per_count;
        (counts != 0).then(|| (axis, f64::from(counts) * scale))
    }
}

fn query(device: &HidDevice, reports: &Weak<Mutex<[Reports; 2]>>, request: [u8; 5]) -> Option<Reply> {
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
        if n == packet.len() && packet[2..4] == request[1..3] {
            return packet[4..].try_into().ok();
        }
        // HID++ errors echo the feature and function. Move straight to the
        // next slot if this one has no responding device.
        if packet[2] == 0xff && packet[3..5] == request[1..3] {
            return None;
        }
    }
    None
}

fn connect(reports: &Weak<Mutex<[Reports; 2]>>) -> Option<(HidDevice, Mouse)> {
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

fn listen(reports: Weak<Mutex<[Reports; 2]>>, ctx: egui::Context, id: ViewportId) {
    while reports.strong_count() > 0 {
        if let Some((device, mouse)) = connect(&reports) {
            if let Some(shared) = reports.upgrade() {
                mouse.configure_reader(&mut shared.lock().unwrap());
            }
            let mut bytes = [0; 20];
            while reports.strong_count() > 0 {
                let Ok(n) = device.read_timeout(&mut bytes, 50) else { break };
                if let Some((axis, delta)) = mouse.notches(&bytes[..n]) {
                    let Some(shared) = reports.upgrade() else { return };
                    shared.lock().unwrap()[axis].push(delta, Instant::now());
                    ctx.request_repaint_of(id);
                }
            }
            if let Some(shared) = reports.upgrade() {
                for axis in &mut *shared.lock().unwrap() {
                    axis.fine_step = None;
                }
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
        wheels(0.0, y)
    }

    fn wheels(x: f32, y: f32) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: egui::vec2(x, y),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        }
    }

    #[test]
    fn a_mouse_in_low_resolution_can_start_sending_fine_steps_without_reconnecting() {
        let probe = |mode| {
            Mouse::probe(1, |request| match request {
                [1, 0, 0x0d, 0x21, 0x21] => Some([18; 16]),
                [1, 18, 0x0d, 0, 0] => Some([15; 16]),
                [1, 18, 0x1d, 0, 0] => Some([mode; 16]),
                [1, 0, 0x0d, 0x21, 0x50] => Some([0; 16]),
                _ => panic!("unexpected command {request:?}"),
            })
        };
        for mode in [1, 3] {
            let mouse = probe(mode).unwrap();
            assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x01, 0, 1]), None);
            assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x11, 0, 2]), Some((Y, 2.0 / 15.0)));
            assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x01, 255, 255]), None);
        }
        assert!(probe(0).is_none());
        assert!(probe(2).is_none());
    }

    fn bolt_mouse(mode: u8, thumb_mode: u8, orientation: u8, invert: u8) -> Option<Mouse> {
        Mouse::probe(1, |request| {
            let mut reply = [0; 16];
            match request {
                [1, 0, 0x0d, 0x21, 0x21] => reply[0] = 18,
                [1, 18, 0x0d, 0, 0] => reply[0] = 15,
                [1, 18, 0x1d, 0, 0] => reply[0] = mode,
                [1, 0, 0x0d, 0x21, 0x50] => reply[0] = 19,
                [1, 19, 0x0d, 0, 0] => reply[..6].copy_from_slice(&[0, 20, 0, 120, orientation, 3]),
                [1, 19, 0x1d, 0, 0] => reply[..2].copy_from_slice(&[thumb_mode, invert]),
                _ => panic!("unexpected command {request:?}"),
            }
            Some(reply)
        })
    }

    #[test]
    fn thumb_wheel_obeys_native_resolution_direction_and_reporting_mode() {
        for (orientation, invert, sign) in [(0, 0, 1.0), (0, 1, -1.0), (1, 0, -1.0), (1, 1, 1.0)] {
            let mouse = bolt_mouse(0, 1, orientation, invert).unwrap();
            assert_eq!(mouse.notches(&[17, 1, 19, 0, 0, 1, 0, 0, 1, 0]), Some((X, sign / 6.0)));
            assert_eq!(mouse.notches(&[17, 1, 19, 0, 255, 250, 0, 4, 2, 0]), Some((X, -sign)));
            assert_eq!(mouse.notches(&[17, 1, 19, 0, 0, 6, 0, 6, 3, 0]), Some((X, sign)));
            for bytes in [
                &[17, 1, 19, 0, 0, 1, 0, 4][..],
                &[17, 1, 19, 0, 0, 0, 0, 4, 2, 1],
                &[17, 1, 19, 0, 0, 1, 0, 4, 0, 1],
                &[17, 2, 19, 0, 0, 1, 0, 4, 1, 0],
                &[17, 1, 18, 0, 0x11, 0, 2],
            ] {
                assert_eq!(mouse.notches(bytes), None);
            }
        }
        let main_only = bolt_mouse(1, 0, 0, 0).unwrap();
        assert_eq!(main_only.notches(&[17, 1, 19, 0, 0, 1, 0, 0, 2, 0]), None);
        assert!(bolt_mouse(0, 0, 0, 0).is_none());
    }

    #[test]
    fn signed_counts_are_fractions_of_the_reported_multiplier() {
        let mouse = bolt_mouse(3, 1, 0, 0).unwrap();
        assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x11, 0, 2]), Some((Y, 2.0 / 15.0)));
        assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x12, 255, 220]), Some((Y, -36.0 / 15.0)));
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
            session.reports.lock().unwrap()[Y].fine_step = Some(2.0 / 15.0);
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
            session.reports.lock().unwrap()[Y].push(2.0 / 15.0, t);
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
    fn thumb_echo_suppression_keeps_an_unrelated_vertical_turn() {
        let ctx = egui::Context::default();
        let now = Instant::now();
        for order in [-1, 0, 1] {
            let mut session = Session::default();
            let mouse = bolt_mouse(0, 1, 0, 0).unwrap();
            mouse.configure_reader(&mut session.reports.lock().unwrap());
            for offset in [-1, 0, 1] {
                let t = now + Duration::from_millis(((offset + 1) * 8) as u64);
                let mut input = RawInput::default();
                if offset == order {
                    input.events.push(wheels(-1.0, 0.5));
                }
                if offset == 0 {
                    session.reports.lock().unwrap()[X].push(-1.0 / 6.0, t);
                }
                let physical = session.merge(&ctx, &mut input, t);
                if offset == 0 {
                    assert_eq!(physical, Some(if order == 0 { 0.5 } else { 0.0 }));
                    assert!(matches!(input.events.pop(), Some(Event::MouseWheel { delta, .. })
                        if delta == egui::vec2(-1.0 / 120.0, 0.0)));
                }
                if offset == order {
                    assert_eq!(input.events, [line(0.5)]);
                } else {
                    assert!(input.events.is_empty());
                }
            }
        }
    }

    #[test]
    fn a_missing_direct_report_falls_back_on_its_own_axis() {
        let ctx = egui::Context::default();
        let mut session = Session::default();
        let now = Instant::now();
        let mouse = bolt_mouse(3, 1, 0, 0).unwrap();
        mouse.configure_reader(&mut session.reports.lock().unwrap());
        let mut input = RawInput { events: vec![wheels(-1.0, 1.0)], ..Default::default() };
        session.merge(&ctx, &mut input, now);
        assert!(input.events.is_empty());
        session.reports.lock().unwrap()[Y].push(2.0 / 15.0, now);
        session.merge(&ctx, &mut input, now);
        assert!(matches!(input.events.as_slice(), [Event::MouseWheel { delta, .. }]
            if *delta == egui::vec2(0.0, 1.0 / 120.0)));
        input.events.clear();
        session.merge(&ctx, &mut input, now + WAIT);
        assert_eq!(input.events, [wheels(-1.0, 0.0)]);
    }

    #[test]
    fn standard_wheels_fall_back_and_other_axes_pass_through() {
        let ctx = egui::Context::default();
        let mut session = Session::default();
        let now = Instant::now();
        let mut input = RawInput { events: vec![line(-1.0)], ..Default::default() };
        session.merge(&ctx, &mut input, now);
        assert_eq!(input.events, [line(-1.0)]);
        session.reports.lock().unwrap()[Y].fine_step = Some(2.0 / 15.0);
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
        session.reports.lock().unwrap()[Y].push(0.25, now + ECHO);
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
            let mut both = reports.lock().unwrap();
            bolt_mouse(3, 1, 0, 0).unwrap().configure_reader(&mut both);
            both[Y].push(2.0 / 15.0, now);
            both[X].push(-1.0 / 6.0, now);
        }
        let input = RawInput { events: vec![wheels(-1.0, 1.0)], ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            let notches = crate::widgets::wheel_notches(ui.ctx());
            assert!((notches - 1.0 / 360.0).abs() < 1e-7);
            assert!((crate::widgets::wheel_log_zoom(notches).exp() - 1.02f64.powf(1.0 / 24.0)).abs() < 1e-7);
            assert!((ui.input(|i| i.smooth_scroll_delta.x) + 40.0 / 120.0).abs() < 1e-5);
            assert!((ui.input(|i| i.smooth_scroll_delta.y) - 40.0 / 360.0).abs() < 1e-5);
            assert!((crate::windows_wheel::field_notches(ui.ctx(), notches) - 2.0 / 15.0).abs() < 1e-7);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn slow_turns_keep_fine_endpoints_and_fast_packets_keep_their_travel() {
        let now = Instant::now();
        let mut reports = Reports { fine_step: Some(2.0 / 15.0), ..Default::default() };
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
    fn the_two_wheels_keep_independent_speeds_across_frame_boundaries() {
        let start = Instant::now();
        let mouse = bolt_mouse(3, 1, 0, 0).unwrap();
        let ctx = egui::Context::default();
        for batch in [1, 2, 4, 8, 24] {
            let mut session = Session::default();
            mouse.configure_reader(&mut session.reports.lock().unwrap());
            let mut travel = egui::Vec2::ZERO;
            for step in 0..24 {
                let t = start + Duration::from_millis(step * 8);
                {
                    let mut r = session.reports.lock().unwrap();
                    r[Y].push(2.0 / 15.0, t);
                    if step % 12 == 0 {
                        r[X].push(-1.0 / 6.0, t);
                    }
                }
                if (step + 1) % batch == 0 {
                    let mut input = RawInput::default();
                    session.merge(&ctx, &mut input, t);
                    let [Event::MouseWheel { delta, .. }] = input.events.as_slice() else { panic!("expected one wheel event") };
                    travel += *delta;
                }
            }
            // Two slow thumb movements and one fine main wheel movement
            // followed by a fast roll, regardless of the frame rate.
            assert!((travel.x + 2.0 / 120.0).abs() < 1e-6);
            assert!((travel.y - (1.0 / 120.0 + 23.0 * 2.0 / 15.0)).abs() < 1e-6);
        }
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
            let reports = &mut reports.lock().unwrap()[Y];
            reports.fine_step = Some(2.0 / 15.0);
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
