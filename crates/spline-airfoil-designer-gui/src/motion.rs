//! Universal wheel smoothing and momentum across every platform and mouse.
//!
//! A two-stage momentum cascade (`dr1/dt = -r1 / τ_rise`,
//! `dr2/dt = r1 / τ_rise - r2 / τ_decay`) gives every wheel step a crisp
//! ramp-up (`τ_rise = 0.10 T`) feeding a smooth momentum coast tail
//! (`τ_decay = 0.40 T`) with zero overshoot and exact distance conservation.
//!
//! Trackpad and OS-momentum events (`Point` / `Trackpad` / `Momentum`) pass
//! through untouched so native touch gestures remain 1:1.

use std::collections::HashMap;

use eframe::egui::{self, Event, MouseWheelSource, MouseWheelUnit, RawInput, ViewportId};

/// Stage time constants as fractions of the configured duration `T`:
/// at 350 ms scrolling, `τ_rise = 35 ms` and `τ_decay = 140 ms`;
/// at 650 ms zooming, `τ_rise = 65 ms` and `τ_decay = 260 ms`.
const RISE_SHARE: f64 = 0.10;
const DECAY_SHARE: f64 = 0.40;

/// Settle thresholds so tiny sub-notch fractions glide smoothly without
/// keeping repaints alive past invisibility.
pub const SCROLL_SETTLE: f64 = 1e-3;
pub const ZOOM_SETTLE: f64 = 1e-6;
pub const UNIT_SETTLE: f64 = 1e-7;

/// One axis of a two-stage wheel momentum glide.
#[derive(Clone, Copy, Debug, Default)]
pub struct GlideAxis {
    /// Fast input reservoir (`τ_rise`).
    r1: f64,
    /// Momentum coast reservoir (`τ_decay`).
    r2: f64,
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
        // Reversing direction immediately brakes opposing coasting momentum
        // by folding it back into stage 1 while preserving exact algebraic travel.
        if self.r2 != 0.0 && delta.signum() != self.r2.signum() {
            self.r1 += self.r2;
            self.r2 = 0.0;
        }
        self.r1 += delta;
    }

    pub fn active(&self) -> bool {
        self.r1 != 0.0 || self.r2 != 0.0
    }

    pub fn fresh(&self) -> bool {
        self.fresh
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Adjust remaining travel when both view and target are shifted externally
    /// (e.g. clamping a simultaneous pan on the trace).
    pub fn shift_remaining(&mut self, delta: f64) {
        if delta.is_finite() {
            self.r1 += delta;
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
            let step = self.r1 + self.r2;
            self.clear();
            return step;
        }
        let dt = dt.clamp(0.0, 0.1);
        let t = duration_ms as f64 / 1000.0;
        let tr = RISE_SHARE * t;
        let td = DECAY_SHARE * t;
        let a1 = (-dt / tr).exp();
        let a2 = (-dt / td).exp();
        let nr1 = self.r1 * a1;
        let nr2 = self.r2 * a2 + self.r1 * (td / (td - tr)) * (a2 - a1);
        if nr1.abs() + nr2.abs() <= settle {
            let step = self.r1 + self.r2;
            self.clear();
            return step;
        }
        let step = (self.r1 + self.r2) - (nr1 + nr2);
        self.r1 = nr1;
        self.r2 = nr2;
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
    fn glide_preserves_exact_distance_and_coasts_with_chrome_like_momentum() {
        let mut g = GlideAxis::default();
        g.push(40.0);
        let dt = 1.0 / 60.0;
        let first = g.advance(dt, 350, SCROLL_SETTLE);
        let second = g.advance(dt, 350, SCROLL_SETTLE);
        // Smooth ramp-up from rest, then long momentum coast tail.
        assert!(first > 0.0 && second > first, "first={first}, second={second}");
        let mut total = first + second;
        for _ in 0..150 {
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
        assert!(g.r2 > 50.0, "continuous spin fills momentum reservoir: {}", g.r2);
        // Reversing brakes coasting reservoir while conserving algebraic sum.
        g.push(-40.0);
        assert_eq!(g.r2, 0.0);
        for _ in 0..150 {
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
        let tiny = 40.0 / 120.0;
        g.push(tiny);
        let first = g.advance(1.0 / 60.0, 350, SCROLL_SETTLE);
        assert!(first > 0.0 && first < tiny * 0.25, "first={first} of {tiny}");
        assert!(g.active());
        let mut total = first;
        for _ in 0..150 {
            total += g.advance(1.0 / 60.0, 350, SCROLL_SETTLE);
        }
        assert!((total - tiny).abs() < 1e-9);
    }
}
