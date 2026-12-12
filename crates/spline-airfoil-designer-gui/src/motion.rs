//! Universal wheel smoothing and momentum across every platform and mouse.
//!
//! A critically damped second-order glide (`e'' + 2ω e' + ω² e = 0`, where
//! `e = current - target`) preserves exact total travel while giving every
//! wheel step a smooth ramp-up, continuous velocity across rapid spins, and
//! a natural momentum coast to rest over the configured duration.
//!
//! Trackpad and OS-momentum events (`Point` / `Trackpad` / `Momentum`) pass
//! through untouched so native touch gestures remain 1:1.

use std::collections::HashMap;

use eframe::egui::{self, Event, MouseWheelSource, MouseWheelUnit, RawInput, ViewportId};

/// Natural frequency factor `ω = OMEGA_SCALE / T`.
/// At `t = T` from rest, `(1 + 10) e^-10 ≈ 0.0005` (99.95% settled),
/// peaking in velocity at `t = T / 10`.
const OMEGA_SCALE: f64 = 10.0;

/// Settle thresholds so tiny sub-notch fractions glide smoothly without
/// keeping repaints alive past invisibility.
pub const SCROLL_SETTLE: f64 = 1e-3;
pub const ZOOM_SETTLE: f64 = 1e-6;
pub const UNIT_SETTLE: f64 = 1e-7;

/// One axis of a critically damped wheel glide.
#[derive(Clone, Copy, Debug, Default)]
pub struct GlideAxis {
    /// `current - target` (negative means moving in the positive direction).
    error: f64,
    /// Current velocity in axis units per second.
    velocity: f64,
    /// True after a new impulse starts from rest, so the first step excludes
    /// prior idle time before the wheel event arrived.
    fresh: bool,
}

impl GlideAxis {
    pub fn push(&mut self, delta: f64) {
        if delta == 0.0 || !delta.is_finite() {
            return;
        }
        if !self.active() {
            self.fresh = true;
        }
        // Reversing direction immediately brakes opposing coast velocity
        // while keeping exact algebraic target travel.
        if self.velocity != 0.0 && delta.signum() != self.velocity.signum() {
            self.velocity = 0.0;
        }
        self.error -= delta;
    }

    pub fn active(&self) -> bool {
        self.error != 0.0 || self.velocity != 0.0
    }

    pub fn fresh(&self) -> bool {
        self.fresh
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Adjust `error` when both view and target are shifted externally (e.g.
    /// clamping a simultaneous pan on the trace).
    pub fn shift_error(&mut self, delta: f64) {
        if delta.is_finite() {
            self.error += delta;
        }
    }

    /// Advance by `dt` seconds over nominal duration `duration_ms` and return
    /// the displacement to apply on this frame.
    pub fn advance(&mut self, dt: f64, duration_ms: u64, settle: f64) -> f64 {
        if !self.active() {
            return 0.0;
        }
        self.fresh = false;
        if duration_ms == 0 {
            let step = -self.error;
            self.clear();
            return step;
        }
        let dt = dt.clamp(0.0, 0.1);
        let w = OMEGA_SCALE / (duration_ms as f64 / 1000.0);
        let exp = (-w * dt).exp();
        let c = self.velocity + w * self.error;
        let new_e = (self.error + c * dt) * exp;
        let new_v = (self.velocity - w * c * dt) * exp;
        if new_e.abs() <= settle && (new_v / w).abs() <= settle {
            let step = -self.error;
            self.clear();
            return step;
        }
        let step = new_e - self.error;
        self.error = new_e;
        self.velocity = new_v;
        step
    }

    /// Advance using `ctx`'s frame clock and request another repaint until
    /// settled.
    pub fn step_ctx(&mut self, ctx: &egui::Context, duration_ms: u64, settle: f64) -> f64 {
        if !self.active() {
            return 0.0;
        }
        let dt = step_dt(ctx, self.fresh);
        let step = self.advance(dt, duration_ms, settle);
        if self.active() {
            ctx.request_repaint();
        }
        step
    }
}

/// Frame time step for a glide: excludes idle time before the wheel event on
/// the first frame of a glide started from rest.
pub fn step_dt(ctx: &egui::Context, fresh: bool) -> f64 {
    f64::from(ctx.input(|i| if fresh { i.stable_dt.min(i.predicted_dt) } else { i.stable_dt }))
}

#[derive(Default)]
struct ViewportScroll {
    axes: [GlideAxis; 2],
    taken: Vec<Event>,
    emitted: egui::Vec2,
}

struct ScrollMotion {
    scroll_ms: u64,
    viewports: HashMap<ViewportId, ViewportScroll>,
}

/// Install universal wheel scrolling and horizontal-pan smoothing on `ctx`.
/// Register after platform wheel normalization (`windows_wheel::install`).
pub fn install(ctx: &egui::Context, scroll_ms: u64) {
    ctx.add_plugin(ScrollMotion { scroll_ms, viewports: HashMap::new() });
}

pub fn set_scroll_ms(ctx: &egui::Context, scroll_ms: u64) {
    let _ = ctx.with_plugin::<ScrollMotion, _>(|m| m.scroll_ms = scroll_ms);
}

pub fn cancel_scroll(ctx: &egui::Context) {
    let id = ctx.viewport_id();
    let _ = ctx.with_plugin::<ScrollMotion, _>(|m| {
        if let Some(vp) = m.viewports.get_mut(&id) {
            vp.axes[0].clear();
            vp.axes[1].clear();
        }
    });
}

pub fn cancel_scroll_y(ctx: &egui::Context) {
    let id = ctx.viewport_id();
    let _ = ctx.with_plugin::<ScrollMotion, _>(|m| {
        if let Some(vp) = m.viewports.get_mut(&id) {
            vp.axes[1].clear();
        }
    });
}

fn is_discrete_wheel(event: &Event) -> bool {
    matches!(
        event,
        Event::MouseWheel { unit: MouseWheelUnit::Line | MouseWheelUnit::Page, source, .. }
            if !matches!(source, MouseWheelSource::Trackpad | MouseWheelSource::Momentum)
    )
}

impl egui::Plugin for ScrollMotion {
    fn debug_name(&self) -> &'static str {
        "Wheel scroll motion"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut RawInput) {
        if !input.events.iter().any(is_discrete_wheel) {
            return;
        }
        let (line_speed, horiz_mod, vert_mod, zoom_mod) = ctx.options(|o| {
            (
                o.input_options.line_scroll_speed,
                o.input_options.horizontal_scroll_modifier,
                o.input_options.vertical_scroll_modifier,
                o.input_options.zoom_modifier,
            )
        });
        let page_height = input.screen_rect.map_or_else(|| ctx.viewport_rect().height(), |r| r.height());
        let vp = self.viewports.entry(input.viewport_id).or_default();
        let mut remaining = Vec::with_capacity(input.events.len());
        for event in input.events.drain(..) {
            if !is_discrete_wheel(&event) {
                remaining.push(event);
                continue;
            }
            if let Event::MouseWheel { unit, delta, modifiers, .. } = &event {
                if !modifiers.matches_any(zoom_mod) {
                    let mut pts = match unit {
                        MouseWheelUnit::Line => *delta * line_speed,
                        MouseWheelUnit::Page => *delta * page_height,
                        MouseWheelUnit::Point => *delta,
                    };
                    let is_h = modifiers.matches_any(horiz_mod);
                    let is_v = modifiers.matches_any(vert_mod);
                    if is_h && !is_v {
                        pts = egui::vec2(pts.x + pts.y, 0.0);
                    } else if !is_h && is_v {
                        pts = egui::vec2(0.0, pts.x + pts.y);
                    }
                    vp.axes[0].push(f64::from(pts.x));
                    vp.axes[1].push(f64::from(pts.y));
                }
            }
            // Hold until `on_begin_pass` so egui's built-in 100 ms filter does
            // not double-count these events while plots and fields still see
            // the original `Event::MouseWheel` events.
            vp.taken.push(event);
        }
        input.events = remaining;
    }

    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        if ui.ctx().current_pass_index() != 0 {
            return;
        }
        let id = ui.ctx().viewport_id();
        let Some(vp) = self.viewports.get_mut(&id) else { return };
        if !vp.taken.is_empty() {
            let taken = std::mem::take(&mut vp.taken);
            ui.ctx().input_mut(|i| i.events.extend(taken));
        }
        let dx = vp.axes[0].step_ctx(ui.ctx(), self.scroll_ms, SCROLL_SETTLE) as f32;
        let dy = vp.axes[1].step_ctx(ui.ctx(), self.scroll_ms, SCROLL_SETTLE) as f32;
        vp.emitted = egui::vec2(dx, dy);
        if vp.emitted != egui::Vec2::ZERO {
            ui.ctx().input_mut(|i| i.smooth_scroll_delta += vp.emitted);
        }
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        if ui.ctx().current_pass_index() != 0 {
            return;
        }
        let id = ui.ctx().viewport_id();
        let Some(vp) = self.viewports.get_mut(&id) else { return };
        if vp.emitted != egui::Vec2::ZERO {
            let rem = ui.ctx().input(|i| i.smooth_scroll_delta);
            if vp.emitted.x != 0.0 && rem.x != 0.0 {
                vp.axes[0].clear();
            }
            if vp.emitted.y != 0.0 && rem.y != 0.0 {
                vp.axes[1].clear();
            }
            // Columns view redirects vertical scroll into horizontal when all
            // rows fit; stop the vertical glide if that horizontal scroll hit
            // its bound and went unconsumed.
            if vp.emitted.x == 0.0 && vp.emitted.y != 0.0 && rem.x != 0.0 && rem.y == 0.0 {
                vp.axes[1].clear();
            }
            vp.emitted = egui::Vec2::ZERO;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glide_preserves_exact_distance_and_coasts_with_momentum() {
        let mut g = GlideAxis::default();
        g.push(40.0);
        let dt = 1.0 / 60.0;
        let first = g.advance(dt, 350, SCROLL_SETTLE);
        let second = g.advance(dt, 350, SCROLL_SETTLE);
        // Smooth acceleration from rest (peak velocity after frame 1), then coasting.
        assert!(first > 0.0 && second > first, "first={first}, second={second}");
        let mut total = first + second;
        for _ in 0..60 {
            total += g.advance(dt, 350, SCROLL_SETTLE);
        }
        assert!(!g.active());
        assert!((total - 40.0).abs() < 1e-9, "total={total}");
    }

    #[test]
    fn consecutive_spins_build_momentum_and_reversals_brake_without_overshoot() {
        let mut g = GlideAxis::default();
        let dt = 1.0 / 60.0;
        let mut total = 0.0;
        for _ in 0..6 {
            g.push(40.0);
            total += g.advance(dt, 350, SCROLL_SETTLE);
        }
        let coast_velocity = g.velocity;
        assert!(coast_velocity > 400.0, "continuous spin builds momentum: {coast_velocity}");
        // Reversing immediately brakes opposing velocity while conserving algebraic sum.
        g.push(-40.0);
        assert_eq!(g.velocity, 0.0);
        for _ in 0..80 {
            total += g.advance(dt, 350, SCROLL_SETTLE);
        }
        assert!((total - 200.0).abs() < 1e-9, "total={total}");
    }

    #[test]
    fn zero_duration_moves_immediately() {
        let mut g = GlideAxis::default();
        g.push(13.333);
        assert!((g.advance(1.0 / 60.0, 0, SCROLL_SETTLE) - 13.333).abs() < 1e-12);
        assert!(!g.active());
    }

    #[test]
    fn fractional_steps_glide_smoothly_instead_of_snapping_in_one_frame() {
        let mut g = GlideAxis::default();
        // 1/120 of a notch at 3 chars/notch = 0.333 pt (previously snapped in 1 frame by egui).
        let tiny = 40.0 / 120.0;
        g.push(tiny);
        let first = g.advance(1.0 / 60.0, 350, SCROLL_SETTLE);
        assert!(first > 0.0 && first < tiny * 0.25, "first={first} of {tiny}");
        assert!(g.active());
        let mut total = first;
        for _ in 0..60 {
            total += g.advance(1.0 / 60.0, 350, SCROLL_SETTLE);
        }
        assert!((total - tiny).abs() < 1e-9);
    }
}
