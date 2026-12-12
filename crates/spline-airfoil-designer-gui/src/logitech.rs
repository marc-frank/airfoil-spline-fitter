//! Optional high-resolution vertical and horizontal scrolling on Windows. Some
//! Logitech software sends whole notches to non-browser windows even while the
//! mouse is reporting fine HID++ steps. Observe those reports over our window,
//! focused or not, without changing diversion, resolution or any other setting
//! on the mouse.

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
        let mut left = false;
        for event in &input.events {
            match event {
                Event::PointerMoved(_) => {
                    self.inside = Some(id);
                    left = false;
                }
                Event::PointerGone if self.inside == Some(id) => {
                    self.inside = None;
                    left = true;
                }
                Event::MouseWheel { .. } if !left => self.inside = Some(id),
                _ => {}
            }
        }
        let over_window = self.inside == Some(id)
            && input.viewport().minimized != Some(true)
            && pointer_over_our_process();
        if !self.enabled || !over_window {
            if self.session.as_ref().is_some_and(|s| {
                s.id == id || !self.enabled || self.inside != Some(s.id) || !input.viewports.contains_key(&s.id)
            }) {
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

#[cfg(test)]
fn pointer_over_our_process() -> bool {
    true
}

#[cfg(not(test))]
fn pointer_over_our_process() -> bool {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(pt: *mut Point) -> i32;
        fn WindowFromPoint(pt: Point) -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    let mut pt = Point { x: 0, y: 0 };
    // SAFETY: Read-only cursor position and window-ownership queries.
    unsafe {
        if GetCursorPos(&mut pt) == 0 {
            return false;
        }
        let hwnd = WindowFromPoint(pt);
        if hwnd == 0 {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid == GetCurrentProcessId()
    }
}

// Hold Windows line events briefly only after finding a compatible mouse.
// Either source can arrive first, on different repaints of the same turn.
const WAIT: Duration = Duration::from_millis(20);
const ECHO: Duration = Duration::from_millis(50);
// When a browser has focus while hovering our unfocused window, Logitech's
// smooth-scroll tail can keep sending fractional Windows echoes briefly after
// the physical wheel stops. Suppress only same-sign fractional tails up to cap.
const TAIL_CAP: Duration = Duration::from_millis(400);

// Match the indices of egui::Vec2. Each wheel has its own pending Windows
// messages, duplicate suppression interval and software-inversion sign.
const X: usize = 0;
const Y: usize = 1;

#[derive(Clone, Copy)]
struct Reports {
    ready: bool,
    sign: f64,
    notches: f64,
    last: Option<Instant>,
    streak_sign: f64,
    aligned: bool,
}

impl Default for Reports {
    fn default() -> Self {
        Self { ready: false, sign: 1.0, notches: 0.0, last: None, streak_sign: 0.0, aligned: false }
    }
}

impl Reports {
    fn push(&mut self, notches: f64, now: Instant) {
        let delta = notches * self.sign;
        let s = delta.signum();
        if self.last.is_some_and(|t| now.saturating_duration_since(t) < ECHO) && self.streak_sign != 0.0 && self.streak_sign != s {
            // A reversal within the echo window makes echo sign matching ambiguous.
            self.streak_sign = 0.0;
        } else if self.streak_sign == 0.0 || self.last.is_none_or(|t| now.saturating_duration_since(t) >= ECHO) {
            self.streak_sign = s;
        }
        self.notches += delta;
        self.last = Some(now);
    }

    fn drain(&mut self) -> Self {
        let snapshot = *self;
        self.notches = 0.0;
        snapshot
    }

    fn moved(&self) -> bool {
        self.notches != 0.0
    }

    /// Match software scroll inversion if Windows delivers an echo with the
    /// opposite sign during a clean monotonic turn. Returns `true` if flipped.
    fn align_with_echo(&mut self, echo: f32) -> bool {
        if self.aligned || self.streak_sign == 0.0 || echo == 0.0 {
            return false;
        }
        let expected = f64::from(echo).signum();
        self.aligned = true;
        if expected != self.streak_sign {
            self.sign = -self.sign;
            self.streak_sign = expected;
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
struct Pending {
    events: Vec<Event>,
    since: Option<Instant>,
    tail: Option<(Instant, f32)>,
}

impl Pending {
    /// Suppress Windows echoes for `axis`. Returns any suppressed non-zero echo
    /// amount seen while direct HID++ input was active, for sign alignment.
    fn merge(&mut self, ctx: &egui::Context, input: &mut RawInput, axis: usize, reports: Reports, now: Instant) -> Option<f32> {
        let direct = reports.moved() || reports.last.is_some_and(|t| now.saturating_duration_since(t) < ECHO);
        if direct {
            self.events.clear();
            self.since = None;
        }
        let in_tail_window = reports.last.is_some_and(|t| now.saturating_duration_since(t) < TAIL_CAP);
        if !in_tail_window {
            self.tail = None;
        }
        let mut echo_sample = None;
        let ready = reports.ready;
        if ready || direct || self.tail.is_some() {
            input.events.retain_mut(|event| {
                let Event::MouseWheel { unit: MouseWheelUnit::Line, delta, source, .. } = event else { return true };
                if delta[axis] == 0.0 || matches!(source, egui::MouseWheelSource::Trackpad | egui::MouseWheelSource::Momentum) {
                    return true;
                }
                let amount = delta[axis];
                let is_tail = !direct
                    && in_tail_window
                    && amount.abs() < 1.0
                    && self
                        .tail
                        .is_some_and(|(t, sign)| now.saturating_duration_since(t) < ECHO && amount.signum() == sign);
                if direct || is_tail {
                    if direct && echo_sample.is_none() {
                        echo_sample = Some(amount);
                    }
                    self.tail = Some((now, amount.signum()));
                    delta[axis] = 0.0;
                    return *delta != egui::Vec2::ZERO;
                }
                if !ready {
                    return true;
                }
                let amount = std::mem::take(&mut delta[axis]);
                let keep = *delta != egui::Vec2::ZERO;
                self.since.get_or_insert(now);
                let mut held = event.clone();
                if let Event::MouseWheel { delta, .. } = &mut held {
                    *delta = egui::Vec2::ZERO;
                    delta[axis] = amount;
                }
                self.events.push(held);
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
        echo_sample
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
        // window or disabling the preference ends the session.
        let _ = std::thread::Builder::new().name("Logitech wheel".into()).spawn(move || listen(reports, ctx, id));
        session
    }

    /// Append one honest fractional event for scrolling and zoom. Return the
    /// physical vertical wheel distance for number fields, including other
    /// devices in this frame.
    fn merge(&mut self, ctx: &egui::Context, input: &mut RawInput, now: Instant) -> Option<f64> {
        let [mut x, mut y] = self.reports.lock().unwrap().each_mut().map(Reports::drain);
        let echo_x = self.pending[X].merge(ctx, input, X, x, now);
        let echo_y = self.pending[Y].merge(ctx, input, Y, y, now);
        if echo_x.is_some() || echo_y.is_some() {
            let mut locked = self.reports.lock().unwrap();
            if let Some(echo) = echo_x {
                if locked[X].align_with_echo(echo) {
                    x.notches = -x.notches;
                }
            }
            if let Some(echo) = echo_y {
                if locked[Y].align_with_echo(echo) {
                    y.notches = -y.notches;
                }
            }
        }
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
                delta: egui::vec2(x.notches as f32, y.notches as f32),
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
            // HID++ 0x2150 default_direction: 0 = PositiveWhenLeftOrBack
            // (rolling back/down on MX Master scrolls right -> WM_MOUSEHWHEEL > 0
            // -> winit/egui negative delta.x). Hardware invert (status[1] bit 0)
            // flips the sign.
            let sign = if (info[4] ^ status[1]) & 1 == 0 { -1.0 } else { 1.0 };
            Some(Sensor { feature: horizontal, notches_per_count: sign * f64::from(native) / f64::from(diverted) })
        });
        (main.is_some() || thumb.is_some()).then_some(Self { slot, sensors: [thumb, main] })
    }

    fn configure_reader(&self, reports: &mut [Reports; 2]) {
        for axis in [X, Y] {
            reports[axis].ready = self.sensors[axis].is_some();
        }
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
        .filter(|info| info.vendor_id() == 0x046d && info.usage_page() == 0xff00 && info.usage() == 2)
    {
        let Ok(device) = info.open_device(&api) else { continue };
        for slot in [1, 2, 3, 4, 5, 6, 0xff] {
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
                    axis.ready = false;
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
        for (orientation, invert, sign) in [(0, 0, -1.0), (0, 1, 1.0), (1, 0, 1.0), (1, 1, -1.0)] {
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
            session.reports.lock().unwrap()[Y].ready = true;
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
                Event::MouseWheel { delta, modifiers, .. }] if (delta.y - 2.0 / 15.0).abs() < 1e-6 && modifiers.shift));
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
    fn software_inverted_windows_echo_aligns_direct_sign_permanently() {
        let ctx = egui::Context::default();
        let now = Instant::now();
        let mut session = Session::default();
        session.reports.lock().unwrap()[X].ready = true;
        // Suppose HID++ emitted -1/6, but Logi Options+ software inversion sent +1.0 to Windows.
        session.reports.lock().unwrap()[X].push(-1.0 / 6.0, now);
        let mut input = RawInput { events: vec![wheels(1.0, 0.0)], ..Default::default() };
        session.merge(&ctx, &mut input, now);
        assert!(matches!(input.events.as_slice(), [Event::MouseWheel { delta, .. }] if (delta.x - 1.0 / 6.0).abs() < 1e-6));
        // Subsequent turns keep the aligned sign even without another echo.
        session.reports.lock().unwrap()[X].push(-1.0 / 6.0, now + Duration::from_millis(100));
        let mut next = RawInput::default();
        session.merge(&ctx, &mut next, now + Duration::from_millis(100));
        assert!(matches!(next.events.as_slice(), [Event::MouseWheel { delta, .. }] if (delta.x - 1.0 / 6.0).abs() < 1e-6));
    }

    #[test]
    fn fractional_windows_momentum_tail_is_suppressed_after_direct_input() {
        let ctx = egui::Context::default();
        let now = Instant::now();
        let mut session = Session::default();
        session.reports.lock().unwrap()[Y].ready = true;
        session.reports.lock().unwrap()[Y].push(1.0, now);
        let mut input = RawInput { events: vec![line(0.2)], ..Default::default() };
        session.merge(&ctx, &mut input, now);
        assert_eq!(input.events.len(), 1);
        // Fractional tail messages continue every 20 ms for 200 ms after the wheel stops.
        for step in 1..=10 {
            let t = now + Duration::from_millis(step * 20);
            let mut tail = RawInput { events: vec![line(0.05)], ..Default::default() };
            session.merge(&ctx, &mut tail, t);
            assert!(tail.events.is_empty(), "tail step {step} should be suppressed");
        }
        // A full notch after ECHO from another mouse or ratchet mode still passes through.
        let t = now + Duration::from_millis(250);
        let mut ratchet = RawInput { events: vec![line(1.0)], ..Default::default() };
        session.merge(&ctx, &mut ratchet, t);
        assert!(ratchet.events.is_empty());
        session.merge(&ctx, &mut ratchet, t + WAIT);
        assert_eq!(ratchet.events, [line(1.0)]);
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
                        if (delta - egui::vec2(-1.0 / 6.0, 0.0)).length() < 1e-6));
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
            if (*delta - egui::vec2(0.0, 2.0 / 15.0)).length() < 1e-6));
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
        session.reports.lock().unwrap()[Y].ready = true;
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
    fn egui_receives_one_honest_fractional_event_for_both_scrolling_and_zoom() {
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
            assert!((notches - 2.0 / 45.0).abs() < 1e-7);
            assert!((crate::widgets::wheel_log_zoom(notches).exp() - 1.02f64.powf(2.0 / 3.0)).abs() < 1e-7);
            assert!((crate::windows_wheel::field_notches(ui.ctx(), notches) - 2.0 / 15.0).abs() < 1e-7);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn direct_and_windows_steps_match_focused_or_unfocused() {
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
            reports.ready = true;
            reports.push(2.0 / 15.0, Instant::now());
        }
        h.input_mut().events.push(line(1.0));
        h.run_steps(55);
        let zoomed = h.state().main_plot.view.shown.unwrap().width();
        assert!((initial / zoomed - 1.02f64.powf(2.0 / 3.0)).abs() < 1e-5);

        // Unfocused keeps the exact same reader, direction and zoom scale.
        h.input_mut().focused = false;
        h.input_mut().viewports.get_mut(&ViewportId::ROOT).unwrap().focused = Some(false);
        {
            let reports = &mut reports.lock().unwrap()[Y];
            reports.push(-2.0 / 15.0, Instant::now());
        }
        h.input_mut().events.push(line(-1.0));
        h.run_steps(55);
        assert!(wheel.lock().unwrap().session.is_some());
        let restored = h.state().main_plot.view.shown.unwrap().width();
        assert!((initial / restored - 1.0).abs() < 1e-5);
    }

    #[test]
    fn opt_in_is_saved_and_leaving_the_window_releases_the_reader() {
        let mut store = Store::open();
        let mut wheel = Wheel::new(&store);
        let ctx = egui::Context::default();
        let mut input = RawInput { events: vec![Event::PointerMoved(egui::Pos2::ZERO), line(1.0)], ..Default::default() };
        wheel.input(&ctx, &mut input);
        assert!(!wheel.enabled() && wheel.session.is_none());
        wheel.set_enabled(true, &mut store);
        assert!(Wheel::new(&store).enabled());

        // Losing focus while the pointer remains over the window keeps the session active.
        input.focused = false;
        wheel.input(&ctx, &mut input);
        assert!(wheel.session.is_some());

        // Leaving the window releases the reader immediately.
        let mut leave = RawInput { events: vec![Event::PointerGone, line(1.0)], ..Default::default() };
        wheel.input(&ctx, &mut leave);
        assert!(wheel.session.is_none());
        assert_eq!(leave.events[1], line(1.0));

        wheel.set_enabled(false, &mut store);
        assert!(!Wheel::new(&store).enabled());
    }
}
