//! The body of the window right of the settings column: the sheet (its
//! title row, the profile and the legend strip, with the report column at
//! its right where there is room) over the log, a draggable rule between
//! them. Every size follows from the window and the user's drags, measured
//! anew on every frame (Logbook, section 5).

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Ui};

use spline_airfoil_designer::formatting::number;
use spline_airfoil_designer::models::ToleranceMetric;

use crate::app::App;
use crate::plots::{ProfileFacts, Swatch, WorstPoint};
use crate::trace::{Channel, Corridor, State, TraceFacts};
use crate::theme::{size, typeface, Glyph};
use crate::widgets;

/// The empty window's one line.
pub const INVITATION: &str = "Start with an airfoil";

/// The recent files the empty window offers.
const RECENT_SHOWN: usize = 5;

/// The legend strip's chevron, which folds the trace under it and shows
/// it again.
pub const HIDE_TRACE: &str = "Hide the trace";
pub const SHOW_TRACE: &str = "Show the trace";

/// Where the regions of the body were drawn on the last frame (the tests
/// read them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regions {
    pub body: Rect,
    pub sheet: Rect,
    pub title: Rect,
    pub profile: Rect,
    pub legend: Rect,
    /// The trace under the legend strip; none where it does not fit (or
    /// is hidden), and in the folded sheet's Trace tab where it is shown.
    pub trace: Option<Rect>,
    /// The trace is wanted and does not fit under the profile: a tab of
    /// the title row.
    pub trace_tab: bool,
    /// The rule above the trace, dragged to set each channel's height;
    /// none where the trace is not under the profile.
    pub trace_rule: Option<Rect>,
    /// The report column, the 1-point rule at its left included; none
    /// while it is folded into the title row or hidden.
    pub report: Option<Rect>,
    /// Whether the report column has room beside the profile (shown or
    /// hidden by the user): View > Fit report picks the sheet's Report tab
    /// only where it has not.
    pub column_fits: bool,
    /// The log; none while it is hidden.
    pub log: Option<Rect>,
    /// The rule between the sheet and the log.
    pub rule: Option<Rect>,
    /// The notice floating over the profile while the report column is
    /// folded.
    pub notice: Option<Rect>,
}

impl Default for Regions {
    fn default() -> Self {
        let none = Rect::NOTHING;
        Regions {
            body: none,
            sheet: none,
            title: none,
            profile: none,
            legend: none,
            trace: None,
            trace_tab: false,
            trace_rule: None,
            report: None,
            column_fits: false,
            log: None,
            rule: None,
            notice: None,
        }
    }
}

/// The tabs of the sheet's title row, in their order: Profile, then
/// Trace where the trace does not fit under the profile, then Report and
/// Points while the report column is folded.
pub const SHEET_TABS: [&str; 4] = ["Profile", "Trace", "Report", "Points"];
/// What `sheet_tab` holds for each tab (the report's tabs keep 1 and 2).
pub const TAB_PROFILE: usize = 0;
pub const TAB_REPORT: usize = 1;
pub const TAB_POINTS: usize = 2;
pub const TAB_TRACE: usize = 3;
/// The tabs of `SHEET_TABS`, by what `sheet_tab` holds for them.
const TAB_IDS: [usize; 4] = [TAB_PROFILE, TAB_TRACE, TAB_REPORT, TAB_POINTS];

/// The verdict's lamp glyph in the title row.
const LAMP: f32 = 10.0;

/// The log's height by default for a body this tall: about 48 % of it, in
/// whole rows.
pub fn default_log_height(body: f32) -> f32 {
    let rows = ((size::LOG_SHARE * body - size::LOG_FIXED) / size::ROW_HEIGHT).floor().max(1.0);
    size::LOG_FIXED + rows * size::ROW_HEIGHT
}

/// The least and the most height of the log in a body this tall while the
/// sheet is not folded: one row, and what leaves the sheet its minimum.
fn log_range(body: f32) -> (f32, f32) {
    let least = size::LOG_FIXED + size::ROW_HEIGHT;
    (least, (body - size::SHEET_MIN_HEIGHT - 1.0).max(least))
}

/// The display toggles of the legend strip.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PlotToggle {
    Curve,
    Polygon,
    Knots,
    Comb,
    Extrema,
    Deviation,
}

impl PlotToggle {
    const ALL: [PlotToggle; 6] =
        [PlotToggle::Curve, PlotToggle::Polygon, PlotToggle::Knots, PlotToggle::Comb, PlotToggle::Extrema, PlotToggle::Deviation];

    /// Whether it has an arrow that opens its settings.
    fn has_settings(self) -> bool {
        matches!(self, PlotToggle::Curve | PlotToggle::Comb | PlotToggle::Extrema | PlotToggle::Deviation)
    }

    fn text(self) -> &'static str {
        match self {
            PlotToggle::Curve => crate::dialogs::CURVE_TOGGLE,
            PlotToggle::Polygon => "Control polygon",
            PlotToggle::Knots => "Knots",
            PlotToggle::Comb => crate::dialogs::COMB_TOGGLE,
            PlotToggle::Extrema => crate::dialogs::EXTREMA_TOGGLE,
            PlotToggle::Deviation => crate::dialogs::DEVIATION_TOGGLE,
        }
    }
}

impl App {
    /// The body: the sheet over the log, or the sheet alone while the log
    /// is hidden (Ctrl+Shift+E).
    pub fn body(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.frame)).show(ui, |ui| {
            let body = ui.max_rect();
            let window = ui.ctx().content_rect().width();
            let mut regions = Regions { body, ..Default::default() };
            self.convergence_seen = None;
            // The log says again which row is under the pointer.
            self.explorer.hovered_row = None;
            // Hidden, the log follows no run into view.
            if !self.explorer_visible {
                self.explorer.follow.frame_done(false);
            }
            let sheet = if self.explorer_visible {
                let (sheet, rule, log) = self.split(body);
                regions.rule = Some(rule);
                regions.log = Some(log);
                {
                    let _s = crate::perf::span("log");
                    self.log_band(ui, log);
                }
                let response = widgets::drag_rule(ui, &p, egui::Id::unique("sheet_log_rule"), rule);
                if response.double_clicked() {
                    // Back to the share it starts with.
                    self.log_height = None;
                    self.sheet_folded = false;
                    self.store.set_float("panels/log_height", -1.0);
                    self.store.set_bool("panels/sheet_folded", false);
                } else if response.dragged() {
                    if let Some(at) = response.interact_pointer_pos() {
                        let sheet = at.y - body.top();
                        self.sheet_folded = sheet < size::SHEET_MIN_HEIGHT;
                        // Kept within what the log can be, so a drag past
                        // the window's edge is remembered as the least.
                        let (least, most) = log_range(body.height());
                        self.log_height = Some((body.bottom() - at.y).clamp(least, most));
                    }
                } else if response.drag_stopped() {
                    if let Some(h) = self.log_height {
                        self.store.set_float("panels/log_height", f64::from(h));
                    }
                    self.store.set_bool("panels/sheet_folded", self.sheet_folded);
                }
                sheet
            } else {
                body
            };
            // The probe: a pin on a data point the shown airfoil does not
            // have goes; what was under the pointer this frame is the hover
            // of the next (drawn again at once when it changed), and a new
            // pin brings its row into view in the Points table.
            if self.probe.pinned().is_some_and(|i| i >= self.main_plot.data_len()) {
                self.probe.pin = None;
            }
            let (pinned, hover) = (self.probe.pinned(), self.probe.hover);
            {
                let _s = crate::perf::span("sheet");
                self.sheet(ui, sheet, window, &mut regions);
            }
            self.regions = regions;
            self.probe.settle();
            if self.probe.hover != hover || self.probe.pinned() != pinned {
                ui.ctx().request_repaint();
            }
            if let Some(i) = self.probe.pinned().filter(|i| Some(*i) != pinned && self.point_kind == 0) {
                self.explorer.points_scroll_to = Some(i);
            }
        });
    }

    /// The sheet, the rule and the log in `body`: the log by the user's
    /// drag or its default, whole rows, never past the sheet's minimum
    /// (unless the sheet was folded to its title row).
    fn split(&self, body: Rect) -> (Rect, Rect, Rect) {
        let log = if self.sheet_folded {
            body.height() - size::BAR_HEIGHT - 1.0
        } else {
            let (least, most) = log_range(body.height());
            self.log_height.unwrap_or_else(|| self.default_log(body.height())).clamp(least, most)
        };
        let log = log.min(body.height() - size::BAR_HEIGHT - 1.0).max(0.0);
        let sheet = Rect::from_min_size(body.min, egui::vec2(body.width(), body.height() - log - 1.0));
        let rule = Rect::from_min_size(egui::pos2(body.left(), sheet.bottom()), egui::vec2(body.width(), 1.0));
        let log = Rect::from_min_max(egui::pos2(body.left(), rule.bottom()), body.max);
        (sheet, rule, log)
    }

    /// The log's height by default: about 48 % of the body in whole rows,
    /// and with the trace hidden (View > Trace), the rows the trace would
    /// take as well.
    fn default_log(&self, body: f32) -> f32 {
        let log = default_log_height(body);
        if !self.trace.wanted().is_empty() {
            return log;
        }
        let sheet = body - log - 1.0;
        let trace = crate::trace::height(&crate::trace::channels(sheet, &Channel::ALL, Channel::Deviation));
        log + (trace / size::ROW_HEIGHT).floor() * size::ROW_HEIGHT
    }

    /// The trace's channels in a sheet `sheet` tall, at the height the
    /// user dragged, and whether it is wanted but does not fit (a tab of
    /// the title row then). Folded, it has neither: View > Trace's choice
    /// is kept, and its room is the profile's.
    fn trace_channels(&self, sheet: f32) -> (Vec<(Channel, f32)>, bool) {
        let wanted = if self.trace_folded { vec![] } else { self.trace.wanted() };
        let shown = self.airfoil.is_some() || self.main_plot.has_data();
        let channels = if shown {
            crate::trace::dragged(sheet, crate::trace::channels(sheet, &wanted, self.trace.last), self.trace_height)
        } else {
            vec![]
        };
        let tab = shown && !wanted.is_empty() && channels.is_empty();
        (channels, tab)
    }

    /// The report column's width in a sheet `sheet` wide, in a window
    /// `window` wide; none where it does not fit. Its default is 280, or
    /// 320 in windows of 1440 and more. It shows while the smaller of the
    /// user's width and the default leaves the profile 640 (section 5: a
    /// window of 1262 at the least settings column), and then has the
    /// user's width as far as the profile keeps its 640: a column dragged
    /// wide narrows in a smaller window before it folds. The 1-point rule at
    /// its left is part of it.
    pub fn report_column_width(&self, sheet: f32, window: f32) -> Option<f32> {
        let default = if window >= size::REPORT_WIDE_WINDOW { size::REPORT_WIDE } else { size::REPORT_NARROW };
        let wanted = self.report_width.unwrap_or(default).clamp(size::REPORT_MIN, size::REPORT_MAX);
        let room = sheet - size::PROFILE_MIN_WIDTH;
        (room >= wanted.min(default)).then(|| wanted.min(room))
    }

    /// The sheet in `rect`: the report column at its right when it leaves
    /// the profile 640, else its tabs in the title row.
    fn sheet(&mut self, ui: &mut Ui, rect: Rect, window: f32, regions: &mut Regions) {
        let p = self.palette.clone();
        regions.sheet = rect;
        // The runs compared with the shown one, drawn in ink while their
        // row is under the pointer in the log.
        let compared_span = crate::perf::span("compared");
        self.refresh_compared();
        self.main_plot.compared_ink = self.compared_ink();
        drop(compared_span);
        self.explorer.hovered_on_plot = None;
        let fits = self.report_column_width(rect.width(), window);
        regions.column_fits = fits.is_some();
        let column = fits.filter(|_| self.report_column);
        let left = if let Some(width) = column {
            let report = Rect::from_min_max(egui::pos2(rect.right() - width, rect.top()), rect.max);
            let line = Rect::from_min_max(report.min, egui::pos2(report.left() + 1.0, rect.bottom()));
            regions.report = Some(report);
            let _s = crate::perf::span("report");
            self.report_side(ui, report.with_min_x(line.right()));
            let response = widgets::drag_rule(ui, &p, egui::Id::unique("report_rule"), line);
            if response.double_clicked() {
                self.report_width = None;
                self.store.set_float("panels/report_width", -1.0);
            } else if response.dragged() {
                if let Some(at) = response.interact_pointer_pos() {
                    let most = (rect.width() - size::PROFILE_MIN_WIDTH).min(size::REPORT_MAX);
                    self.report_width = Some((rect.right() - at.x).clamp(size::REPORT_MIN, most.max(size::REPORT_MIN)));
                }
            } else if response.drag_stopped() {
                if let Some(w) = self.report_width {
                    self.store.set_float("panels/report_width", f64::from(w));
                }
            }
            Rect::from_min_max(rect.min, egui::pos2(report.left(), rect.bottom()))
        } else {
            rect
        };
        let title = Rect::from_min_size(left.min, egui::vec2(left.width(), size::BAR_HEIGHT.min(left.height())));
        regions.title = title;
        let (channels, trace_tab) = self.trace_channels(rect.height());
        regions.trace_tab = trace_tab;
        // A tab that is gone shows the profile.
        let report_tab = matches!(self.sheet_tab, TAB_REPORT | TAB_POINTS);
        if (report_tab && column.is_some()) || (self.sheet_tab == TAB_TRACE && !trace_tab) {
            self.sheet_tab = TAB_PROFILE;
        }
        let title_span = crate::perf::span("title_row");
        self.title_row(ui, title, column.is_none(), fits.is_some(), trace_tab);
        drop(title_span);
        ui.painter().hline(title.x_range(), title.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        let below = Rect::from_min_max(egui::pos2(left.left(), title.bottom()), left.max);
        if below.height() < 1.0 {
            return;
        }
        // Folded, the title row's tabs choose what the sheet shows.
        if column.is_none() && matches!(self.sheet_tab, TAB_REPORT | TAB_POINTS) {
            self.trace.hide();
            self.report_tab_content(ui, below);
            return;
        }
        if self.sheet_tab == TAB_TRACE {
            // The trace's tab: its channels at their tallest that fit.
            let wanted = self.trace.wanted();
            let tallest = size::TRACE_CHANNELS[0].1;
            let h = ((below.height() - size::TRACE_AXIS) / wanted.len().max(1) as f32).min(tallest).floor();
            let channels: Vec<(Channel, f32)> = wanted.into_iter().map(|c| (c, h)).collect();
            let trace = Rect::from_min_size(below.min, egui::vec2(below.width(), crate::trace::height(&channels).min(below.height())));
            ui.painter().rect_filled(below, 0.0, p.sheet);
            regions.trace = Some(trace);
            let tolerance = self.profile_tolerance();
            let facts = self.profile_facts(tolerance);
            // The place chosen shows on the profile, so the sheet turns to it.
            if self.show_trace(ui, trace, &channels, facts) {
                self.set_sheet_tab(TAB_PROFILE);
                ui.ctx().request_repaint();
            }
            ui.painter().hline(trace.x_range(), trace.top() + 0.5, egui::Stroke::new(1.0, p.rule));
            return;
        }
        // Nothing loaded: the invitation in place of the profile and its
        // legend strip.
        if self.airfoil.is_none() && !self.main_plot.has_data() {
            regions.profile = below;
            self.trace.hide();
            self.invitation(ui, below);
            return;
        }
        let strip = size::BAR_HEIGHT.min(below.height());
        let trace_height = crate::trace::height(&channels);
        let profile = Rect::from_min_max(below.min, egui::pos2(below.right(), below.bottom() - strip - trace_height));
        let legend = Rect::from_min_max(egui::pos2(below.left(), profile.bottom()), egui::pos2(below.right(), profile.bottom() + strip));
        regions.profile = profile;
        regions.legend = legend;
        let facts_span = crate::perf::span("profile_facts");
        let tolerance = self.profile_tolerance();
        let facts = self.profile_facts(tolerance);
        drop(facts_span);
        self.main_plot.notice = None;
        if profile.height() > 1.0 {
            self.main_plot.set_tolerance(tolerance);
            ui.painter().rect_filled(profile, 0.0, p.sheet);
            // The report column folded, its notice floats over the
            // profile's top-left margin, never pushing the plot: the plot
            // keeps its band clear above the airfoil.
            if column.is_none() {
                regions.notice = self.floating_notice(ui, profile);
                self.main_plot.notice = regions.notice;
            }
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(profile).layout(Layout::top_down(Align::Min)));
            inside.set_clip_rect(profile.intersect(ui.clip_rect()));
            // The probe's ring, where the probe stands.
            let at = self.probe.shown().filter(|i| *i < self.main_plot.data_len());
            self.main_plot.probe = at.map(|i| self.main_plot.point_of(i));
            self.main_plot.probe_pinned = at.is_some() && at == self.probe.pinned();
            let profile_span = crate::perf::span("profile");
            let shown = self.main_plot.show(&mut inside, &p, self.zoom_ms, &facts);
            drop(profile_span);
            if let Some(i) = shown {
                self.pick_point(i, column.is_some());
            }
            // The pointer on a data point or the curve moves the probe; a
            // click on the curve pins it there, or lets go of a pin.
            if let Some(i) = self.main_plot.drawn.probe_hover {
                self.probe.hovered(i);
            }
            if self.main_plot.drawn.probe_clicked {
                let at = self.main_plot.drawn.probe_hover.map(|i| (i, self.trace.station_of(i, &self.main_plot)));
                self.probe.click(at);
            }
            // A compared run's line under the pointer: its row in the log
            // has the hover fill; a click shows it.
            let hover = self.main_plot.drawn.compared_hover;
            self.explorer.hovered_on_plot = hover.and_then(|k| self.comparing.rows.get(k)).map(|(r, _)| *r);
            if let Some(k) = self.main_plot.drawn.compared_clicked {
                self.show_compared(k);
            }
            // A click on the worst point's target, or on the triangle that
            // points to it, goes there as Z does.
            if self.main_plot.drawn.worst_clicked {
                self.go_to_worst();
            }
        }
        ui.painter().hline(legend.x_range(), legend.top() + 0.5, egui::Stroke::new(1.0, p.rule));
        let legend_span = crate::perf::span("legend");
        self.legend_strip(ui, legend);
        drop(legend_span);
        if trace_height > 0.0 {
            let trace = Rect::from_min_max(egui::pos2(below.left(), legend.bottom()), below.max);
            regions.trace = Some(trace);
            let trace_span = crate::perf::span("trace");
            self.show_trace(ui, trace, &channels, facts);
            drop(trace_span);
            // The rule above it sets each channel's height: after the trace,
            // so its grab wins over the trace's top pixels, as the log's
            // rule does over the log.
            let line = Rect::from_min_size(trace.min, egui::vec2(trace.width(), 1.0));
            regions.trace_rule = Some(line);
            self.trace_rule(ui, line, rect.height(), below.bottom(), channels.len());
        } else {
            self.trace.hide();
        }
    }

    /// The shown run's first notice over the top-left margin of `profile`:
    /// level 1 (sheet, a rule outline, 4 corners, the level-1 shadow), at
    /// most 520 wide and three lines, whole on hover. Where it stands: the
    /// profile keeps the data below it. None where the profile is too
    /// narrow or too short to hold it whole.
    fn floating_notice(&mut self, ui: &mut Ui, profile: Rect) -> Option<Rect> {
        let notice = self.notices().into_iter().next()?;
        let p = self.palette.clone();
        let margin = size::INSET;
        // At most 520 wide with its frame: the frame's margins and rule
        // come off the text's width.
        let pad = 2.0 * size::CONTROL_GAP;
        // Inside the plot's axes, at its top left: the axes stay readable.
        let area = crate::plots::profile_frame(profile, self.main_plot.left_gutter()).intersect(profile);
        let width = (area.width() - 2.0 * margin).min(size::NOTICE_MAX_WIDTH) - 2.0 * (pad + 1.0);
        if width < size::NOTICE_MIN_WIDTH {
            return None;
        }
        // Whole inside the plot's frame, or not at all: it never covers the
        // legend strip or the trace below the profile.
        let tall = crate::report::notice_height(ui, &notice, width, Some(3)) + 2.0 * (pad + 1.0);
        if tall > area.height() - 2.0 * margin {
            return None;
        }
        let at = area.min + egui::vec2(margin, margin);
        let mut action = None;
        let area = egui::Area::new(egui::Id::unique("floating_notice")).order(egui::Order::Middle).fixed_pos(at).show(ui.ctx(), |ui| {
            let frame = egui::Frame::new()
                .fill(p.sheet)
                .stroke(egui::Stroke::new(1.0, p.rule))
                .corner_radius(egui::CornerRadius::same(size::MENU_RADIUS))
                .shadow(ui.ctx().global_style().visuals.popup_shadow)
                .inner_margin(egui::Margin::same(pad as i8));
            frame.show(ui, |ui| {
                ui.set_max_width(width);
                action = crate::report::notice_block(ui, &p, &notice, Some(3));
            });
        });
        if let Some(action) = action {
            self.notice_action(action);
        }
        Some(area.response.rect)
    }

    /// The trace in `rect` with `channels`, of the shown run; whether
    /// "Show this place on the profile" was chosen.
    fn show_trace(&mut self, ui: &mut Ui, rect: Rect, channels: &[(Channel, f32)], profile: ProfileFacts) -> bool {
        let p = self.palette.clone();
        let mut facts = self.trace_facts(profile);
        facts.popup_open = egui::Popup::is_any_open(ui.ctx()) || self.modal_open() || self.explorer.popup_open();
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
        inside.set_clip_rect(rect.intersect(ui.clip_rect()));
        self.trace.show(&mut inside, &p, rect, channels, &mut self.main_plot, &mut self.probe, &facts, self.zoom_ms)
    }

    /// The draggable rule `line` above the trace, whose bottom is at
    /// `bottom`, in a sheet `sheet` tall: dragged, each of its `n` channels
    /// takes an equal share of the room down to the axis row, within
    /// `trace::channel_range`, and that is remembered; a double-click
    /// gives the steps the sheet's height picks back.
    fn trace_rule(&mut self, ui: &mut Ui, line: Rect, sheet: f32, bottom: f32, n: usize) {
        let p = self.palette.clone();
        let response = widgets::drag_rule(ui, &p, egui::Id::unique("trace_rule"), line);
        if response.double_clicked() {
            self.trace_height = None;
            self.store.set_float("panels/trace_height", -1.0);
        } else if response.dragged() {
            if let Some(at) = response.interact_pointer_pos() {
                let (least, most) = crate::trace::channel_range(sheet, n);
                self.trace_height = Some(((bottom - at.y - size::TRACE_AXIS) / n.max(1) as f32).floor().clamp(least, most));
            }
        } else if response.drag_stopped() {
            if let Some(h) = self.trace_height {
                self.store.set_float("panels/trace_height", f64::from(h));
            }
        }
    }

    /// What the trace shows of the shown run beside its curve: its state,
    /// the corridor of its goal, the data's rounding and the junctions'
    /// chips (the profile's).
    fn trace_facts(&mut self, profile: ProfileFacts) -> TraceFacts {
        let state = if self.fit_failed().is_some() {
            State::Failed
        } else if self.fitting() {
            State::Fitting
        } else if !self.main_plot.has_curve() {
            State::NotFitted
        } else if self.fit.as_ref().is_some_and(|f| f.cancelled) {
            State::Cancelled
        } else {
            State::Fitted
        };
        let corridor_of = |t: Option<f64>, metric: ToleranceMetric, rms: Option<f64>| match t.filter(|t| t.is_finite() && *t > 0.0) {
            Some(t) if metric == ToleranceMetric::RmsDeviation => Corridor::Rms { tolerance: t, rms },
            Some(t) => Corridor::Max(t),
            None => Corridor::None,
        };
        let mut facts = TraceFacts { state, junctions: profile.junctions, ..Default::default() };
        // In chords, as the deviation; 0 decimals are whole numbers.
        facts.rounding = self.airfoil.as_ref().map(|a| a.chord_frame().per_chord(spline_airfoil_designer::analysis::rounding_of_decimals(a.precision)));
        match state {
            State::Fitting => {
                if let Some(running) = &self.running {
                    let options = running.configs().1;
                    facts.corridor = corridor_of(options.tolerance, options.tolerance_metric, None);
                }
            }
            State::Fitted | State::Cancelled if self.ensure_report_panel() => {
                let run = self.reported_run().map(|(_, r)| r);
                if let Some(report) = self.fit.as_ref().and_then(|f| f.report.clone()) {
                    if let Some((t, metric)) = self.tolerance_of(&report, run.as_ref()) {
                        facts.corridor = corridor_of(Some(t), metric, Some(report.rms_deviation));
                    }
                    facts.rounding = report.precision_floor.or(facts.rounding);
                }
            }
            _ => {}
        }
        facts
    }

    /// The title row: the airfoil and the run at the left, then (folded)
    /// the short verdict and the tabs; at the right the Export icon, and
    /// the icon that shows a hidden report column where it fits.
    fn title_row(&mut self, ui: &mut Ui, rect: Rect, folded: bool, column_fits: bool, trace_tab: bool) {
        let p = self.palette.clone();
        ui.painter().rect_filled(rect, 0.0, p.frame);
        let mut row = ui.new_child(
            egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)),
        );
        row.set_clip_rect(rect.intersect(ui.clip_rect()));
        row.spacing_mut().item_spacing.x = size::LABEL_GAP;
        // The right end first, so the texts at the left take what it leaves.
        let right = row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            if folded
                && !self.report_column
                && column_fits
                && widgets::flat_icon_button(ui, &p, Glyph::ChevronLeft, "Show the report column").clicked()
            {
                self.set_report_column(true);
            }
            if folded && matches!(self.sheet_tab, TAB_REPORT | TAB_POINTS) {
                self.copy_icon(ui);
            }
            self.export_menu(ui);
            if self.comparing.any() && widgets::flat_icon_button(ui, &p, Glyph::Cross, "Stop comparing (Esc)").clicked() {
                self.stop_comparing();
            }
            ui.min_rect().width()
        });
        let gap = size::LABEL_GAP;
        let room = (rect.width() - 2.0 * size::INSET - right.inner - gap).max(0.0);
        let mut left = row.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(row.max_rect().min, egui::vec2(room, row.max_rect().height())))
                .layout(Layout::left_to_right(Align::Center)),
        );
        left.spacing_mut().item_spacing.x = gap;
        let name = match &self.airfoil {
            Some(a) => a.display_name().to_string(),
            None => "No airfoil".to_string(),
        };
        let title_font = crate::fonts::bold_id(typeface::TITLE);
        let base = egui::FontId::proportional(typeface::BASE);
        let run = self.run_words();
        // Folded, the tabs keep their room and the verdict joins the run.
        // Where the row is still too narrow the run drops first, then the
        // verdict keeps only its lamp and first word, and only then is the
        // name cut short (section 7.2).
        let verdict = if folded {
            // An older project's run gets its worst point measured here too.
            self.ensure_report_panel();
            self.verdict()
        } else {
            None
        };
        // The tabs: Trace where the trace does not fit, Report and Points
        // while the column is folded, after Profile.
        let ids: Vec<usize> =
            TAB_IDS.into_iter().filter(|t| match *t { TAB_TRACE => trace_tab, TAB_REPORT | TAB_POINTS => folded, _ => true }).collect();
        let ids = if ids.len() > 1 { ids } else { vec![] };
        let names: Vec<&str> = ids.iter().map(|id| SHEET_TABS[TAB_IDS.iter().position(|t| t == id).unwrap()]).collect();
        let tabs = if ids.is_empty() { 0.0 } else { widgets::caption_tabs_width(&left, &names) + gap };
        let texts = (room - tabs).max(0.0);
        let width = |text: &str, font: &egui::FontId| if text.is_empty() { 0.0 } else { crate::fonts::layout_width(&left, text, font) + gap };
        let name_width = crate::fonts::layout_width(&left, &name, &title_font);
        // Compared runs follow the run: "compared with run 9410 and run
        // 9411", where too narrow ", 2 compared" (before the run drops).
        let compared = self.comparing.title_words().filter(|_| !run.is_empty());
        let runs: Vec<String> = match &compared {
            Some((long, short)) => vec![format!("{run}{long}"), format!("{run}{short}")],
            None => vec![run.clone()],
        };
        let lamp = verdict.as_ref().and_then(|v| v.lamp).map_or(0.0, |_| LAMP + size::CONTROL_GAP);
        let short = verdict.as_ref().map(|v| v.short.clone()).unwrap_or_default();
        let first = short.split_whitespace().next().unwrap_or_default().to_string();
        let fitting_run = runs.iter().find(|r| name_width + width(r, &base) + lamp + width(&short, &base) <= texts).cloned();
        let (run, show_run, short) = if let Some(r) = fitting_run {
            (r, true, short)
        } else if name_width + lamp + width(&short, &base) <= texts {
            (run, false, short)
        } else {
            (run, false, first)
        };
        let run_width = width(&run, &base);
        let verdict_width = verdict.as_ref().map_or(0.0, |_| lamp + width(&short, &base));
        let name_room = (texts - verdict_width - if show_run { run_width } else { 0.0 }).max(0.0);
        left.scope(|ui| {
            ui.set_max_width(name_room);
            ui.add(egui::Label::new(RichText::new(name).font(title_font).color(p.ink)).truncate());
        });
        if show_run && !run.is_empty() {
            let label = left.add(egui::Label::new(RichText::new(run).color(p.pencil)).truncate());
            if compared.is_some() {
                label.on_hover_text(self.comparing.title_tooltip());
            }
        }
        if let Some(v) = verdict {
            let shown = left.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                if let Some(lamp) = v.lamp {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(LAMP, size::CONTROL_HEIGHT), Sense::hover());
                    let color = if lamp == Glyph::LampCancelled { p.pencil } else { p.alert };
                    lamp.paint(ui.painter(), r.center(), LAMP, color);
                }
                ui.add(egui::Label::new(RichText::new(&short).color(p.ink)).truncate());
            });
            shown.response.on_hover_text(&v.full);
        }
        if ids.is_empty() {
            return;
        }
        let mut tab = ids.iter().position(|t| *t == self.sheet_tab).unwrap_or(0);
        if widgets::caption_tabs(&mut left, &p, &mut tab, &names) {
            self.set_sheet_tab(ids[tab]);
        }
    }

    /// The shown run in words for the title row: "run 17", "run 17 of
    /// search 3", "fitting" or "not fitted yet".
    fn run_words(&self) -> String {
        if self.fitting() {
            return "fitting".into();
        }
        if self.airfoil.is_none() || self.fit_failed().is_some() {
            return String::new();
        }
        match self.projects.shown() {
            Some(run) => match run.search {
                Some(s) => format!("run {} of search {s}", run.number),
                None => format!("run {}", run.number),
            },
            None if self.fit.is_some() => String::new(),
            None => "not fitted yet".into(),
        }
    }

    /// Chooses the sheet's tab: the profile, the report's Report or Points
    /// tab (`TAB_REPORT`, `TAB_POINTS`) or the trace (`TAB_TRACE`).
    pub fn set_sheet_tab(&mut self, tab: usize) {
        self.sheet_tab = tab.min(TAB_TRACE);
        if matches!(self.sheet_tab, TAB_REPORT | TAB_POINTS) {
            self.set_report_tab(self.sheet_tab - 1);
        }
    }

    /// The Export icon and its menu: the three ways out for the shown fit,
    /// dimmed with none.
    fn export_menu(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let has_fit = self.fit.is_some() && !self.fitting();
        let tip = if has_fit { "Export the shown fit" } else { "Export the shown fit: fit the airfoil first" };
        let button = widgets::named_icon_button(ui, &p, Glyph::Export, has_fit, "Export", tip);
        let entries =
            [("Export CAD (STEP, IGES, DXF)...", "Ctrl+E"), ("Save spline (.spline.dat)...", ""), ("Save fitted airfoil (.dat)...", "")];
        let style = crate::app::menu_items_style(&p);
        egui::Popup::menu(&button).style(style).align(egui::RectAlign::BOTTOM_END).show(|ui| {
            let m = crate::app::MenuLayout::of(ui, &entries);
            if m.item(ui, &p, entries[0], has_fit, None) {
                self.on_export_cad();
            }
            if m.item(ui, &p, entries[1], has_fit, None) {
                self.on_save_spline();
            }
            if m.item(ui, &p, entries[2], has_fit, None) {
                self.on_save_airfoil();
            }
        });
    }

    /// The legend strip: the plot's toggles in one row, each its swatch and
    /// name; where the names do not all fit, every toggle shows its swatch
    /// alone, its name in its tooltip (never a mix, never a second row).
    /// At its right end, while View > Trace has a channel on, the chevron
    /// that folds the trace under it and unfolds it again.
    fn legend_strip(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        ui.painter().rect_filled(rect.with_min_y(rect.top() + 1.0), 0.0, p.frame);
        let mut inner = rect.shrink2(egui::vec2(size::CONTROL_GAP, 0.0)).with_min_y(rect.top() + 1.0);
        let gap = size::CONTROL_GAP;
        if !self.trace.wanted().is_empty() {
            let chevron = Rect::from_min_max(egui::pos2(inner.right() - size::CONTROL_HEIGHT, inner.top()), inner.max);
            // Apart from the toggles, as the log's own chevron is from the
            // actions on runs.
            inner.max.x = chevron.left() - size::LABEL_GAP;
            let mut end = ui.new_child(egui::UiBuilder::new().max_rect(chevron).layout(Layout::right_to_left(Align::Center)));
            end.set_clip_rect(chevron.intersect(ui.clip_rect()));
            let (glyph, tip) = if self.trace_folded { (Glyph::ChevronUp, SHOW_TRACE) } else { (Glyph::ChevronDown, HIDE_TRACE) };
            if widgets::flat_icon_button(&mut end, &p, glyph, tip).clicked() {
                self.set_trace_folded(!self.trace_folded);
            }
        }
        let width = |names: bool| {
            let toggles: f32 = PlotToggle::ALL
                .iter()
                .map(|t| widgets::legend_toggle_width(ui, t.text(), names) + if t.has_settings() { 1.0 + size::SPLIT_ARROW } else { 0.0 })
                .sum();
            toggles + gap * (PlotToggle::ALL.len() - 1) as f32
        };
        let names = width(true) <= inner.width();
        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
        strip.set_clip_rect(inner.intersect(ui.clip_rect()));
        strip.spacing_mut().item_spacing.x = gap;
        for toggle in PlotToggle::ALL {
            self.plot_toggle(&mut strip, toggle, names);
        }
    }

    /// Whether the profile's display toggles have a curve to draw on: a
    /// fit shown, or one running (its live curve may come any moment).
    /// Without, every toggle is disabled (section 8.1); the arrows of
    /// those with settings stay live, so the settings can be chosen first.
    pub(crate) fn overlays_live(&self) -> bool {
        self.fitting() || self.main_plot.has_curve()
    }

    /// One of the plot's display toggles.
    fn plot_toggle(&mut self, ui: &mut Ui, toggle: PlotToggle, names: bool) {
        let p = self.palette.clone();
        let live = self.overlays_live();
        let plot = &mut self.main_plot;
        let radius = egui::CornerRadius::same(size::CONTROL_RADIUS);
        let plain = |ui: &mut Ui, swatch: Swatch, on: bool, tip: &str| {
            let paint = |painter: &egui::Painter, centre, look| swatch.paint(painter, &p, centre, look);
            ui.add_enabled_ui(live, |ui| widgets::legend_toggle(ui, &p, toggle.text(), names, on, tip, radius, paint)).inner.clicked()
        };
        match toggle {
            PlotToggle::Curve => crate::dialogs::curve_toggle(self, ui, names),
            PlotToggle::Polygon => {
                let tip = "Display the control points of every section\nand the lines joining them.";
                if plain(ui, Swatch::Polygon, plot.show_polygon, tip) {
                    plot.show_polygon = !plot.show_polygon;
                }
            }
            PlotToggle::Knots => {
                if plain(ui, Swatch::Knots, plot.show_knots, "Mark the curve points at the knots of every section.") {
                    plot.show_knots = !plot.show_knots;
                    plot.refresh_knots();
                }
            }
            PlotToggle::Comb => crate::dialogs::comb_toggle(self, ui, names),
            PlotToggle::Extrema => crate::dialogs::extrema_toggle(self, ui, names),
            PlotToggle::Deviation => crate::dialogs::deviation_toggle(self, ui, names),
        }
    }

    /// The largest-deviation tolerance the profile judges against: the
    /// deviation's reference, its pencil or alert, the tolerance line, the
    /// key and the worst point all take this one. With a fit shown it is
    /// the shown run's own (none where the run had no largest-deviation
    /// tolerance), so the next fit's settings never judge it; before the
    /// first fit and while fitting it follows the settings, drawn from the
    /// data as soon as the goal is a largest deviation.
    pub(crate) fn profile_tolerance(&mut self) -> Option<f64> {
        let positive = |t: &f64| t.is_finite() && *t > 0.0;
        if self.fit_failed().is_some() {
            return None;
        }
        if !self.fitting() && self.ensure_report_panel() {
            let run = self.reported_run().map(|(_, r)| r);
            let report = self.fit.as_ref().and_then(|f| f.report.as_ref())?;
            return self.tolerance_of(report, run.as_ref()).filter(|(_, m)| *m == ToleranceMetric::MaxDeviation).map(|(t, _)| t).filter(positive);
        }
        let s = &self.settings;
        let goal = s.tolerance_mode() && s.tolerance_metric == ToleranceMetric::MaxDeviation;
        Some(s.tolerance).filter(|t| goal && positive(t))
    }

    /// What the profile shows of the shown run beside its curve: the
    /// junctions' chips, the worst point and the points selected in the
    /// Points tab.
    fn profile_facts(&mut self, tolerance: Option<f64>) -> ProfileFacts {
        let mut facts = ProfileFacts { decimals: self.airfoil.as_ref().map_or(4, |a| a.precision.clamp(0, 16) as usize), ..Default::default() };
        let points = self.airfoil.as_ref().map_or(0, |a| a.coordinates.len());
        // The rows selected in the Points tab: a line a point, under a
        // title line a section of control points.
        if let Some(((a, _), (c, _))) = self.explorer.point_selection {
            let lines = a.min(c)..=a.max(c);
            if self.point_kind == 0 {
                facts.selected_points = lines.filter(|&i| i < points).collect();
            } else if let Some(fit) = &self.fit {
                let mut line = 0;
                for section in &fit.section_control_points {
                    line += 1;
                    for q in section {
                        if lines.contains(&line) {
                            facts.selected_controls.push(*q);
                        }
                        line += 1;
                    }
                }
            }
        }
        // While a fit runs its junctions are those it is fitted with.
        if let Some(running) = self.running.as_ref().filter(|_| self.fitting()) {
            let junctions = running.junctions();
            for (k, (label, corner)) in junctions.iter().enumerate() {
                let text = if *corner { format!("{label}, corner") } else { label.clone() };
                let at = self.junction_place(junctions.len() + 1, k).unwrap_or_else(|| (k + 1).to_string());
                facts.junctions.push(crate::plots::JunctionChip { text, tip: format!("Junction {at}, fitted {label}"), caution: false });
            }
            return facts;
        }
        if self.fitting() || self.fit_failed().is_some() || !self.ensure_report_panel() {
            return facts;
        }
        let run = self.reported_run().map(|(_, r)| r);
        let Some(fit) = &self.fit else { return facts };
        let Some(report) = fit.report.as_ref() else { return facts };
        // The junctions: their fitted continuity, a corner said so, and
        // a jump that contradicts it.
        for j in self.junction_facts(fit, run.as_ref()) {
            let Some(label) = &j.fitted else { break };
            let text = if j.corner { format!("{label}, corner") } else { label.clone() };
            let measured = j.measured.map(|r| format!(": gap {}, angle {}, Δκ {}, Δ dκ/ds {}", r[1], r[2], r[3], r[4])).unwrap_or_default();
            let mut tip = format!("Junction {}, fitted {label}{measured}", j.at);
            if let Some(caution) = &j.caution {
                tip = format!("{caution}\n{tip}");
            }
            facts.junctions.push(crate::plots::JunctionChip { text, tip, caution: j.caution.is_some() });
        }
        // The worst point: always on a miss, else with the deviation.
        if let Some(i) = report.worst_point.filter(|&i| i < points) {
            // The profile's one tolerance (see `profile_tolerance`).
            let beyond = tolerance.is_some_and(|t| report.max_deviation > t);
            let md = number(report.max_deviation, ".2e");
            let callout = match tolerance {
                Some(t) => {
                    // Two figures, and whole numbers from 10 on.
                    let ratio = report.max_deviation / t;
                    let times = if ratio < 10.0 { number(ratio, ".2g") } else { format!("{ratio:.0}") };
                    format!("Max deviation {md}, {times} times the tolerance")
                }
                None => format!("Max deviation {md}"),
            };
            // Z marks it while the profile is still zoomed by it (an
            // autoscale since gives the view back to the user).
            let zoomed_to = self.worst_zoom.is_some() && !self.main_plot.view.follow;
            if beyond || self.main_plot.deviation_on || zoomed_to {
                facts.worst = Some(WorstPoint { index: i, beyond, callout });
            }
        }
        facts
    }

    /// The shown run's worst point, where it has one.
    pub(crate) fn worst_point(&mut self) -> Option<usize> {
        if self.fitting() || self.fit_failed().is_some() || !self.ensure_report_panel() {
            return None;
        }
        let points = self.airfoil.as_ref().map_or(0, |a| a.coordinates.len());
        self.fit.as_ref()?.report.as_ref()?.worst_point.filter(|&i| i < points)
    }

    /// Z: the profile zooms to the shown run's worst point (its width a
    /// twentieth of the autoscaled one) and the trace to the stations
    /// inside the profile's new view; a second Z puts both back.
    pub(crate) fn zoom_to_worst(&mut self) {
        // Autoscaled since, the views are the user's again: Z zooms anew.
        if let Some((profile, trace)) = self.worst_zoom.take().filter(|_| !self.main_plot.view.follow) {
            self.main_plot.put_back(profile);
            self.trace.put_back(trace, self.zoom_ms);
            return;
        }
        self.go_to_worst();
    }

    /// The profile zoomed to the worst point, and the trace to the stations
    /// inside its view; the views before the first such zoom are kept for
    /// Z to put back. With no worst point the status line says why.
    pub(crate) fn go_to_worst(&mut self) {
        let Some(i) = self.worst_point() else {
            let why = if self.airfoil.is_none() {
                "There is no worst point: open an airfoil (Ctrl+O) and fit it"
            } else if self.fitting() {
                "The worst point shows when the fit is done"
            } else if self.fit_failed().is_some() {
                "The fit failed, so there is no worst point"
            } else {
                "There is no worst point to zoom to: fit the airfoil first"
            };
            self.set_status(why);
            return;
        };
        // Zoomed there already by Z: the views to go back to stay.
        let back = match self.worst_zoom.filter(|_| !self.main_plot.view.follow) {
            Some(back) => back,
            None => (self.main_plot.view_back(), self.trace.view_back()),
        };
        let Some(bounds) = self.main_plot.zoom_on(i, size::WORST_ZOOM) else { return };
        let inside = self.main_plot.data_in(&bounds);
        self.trace.zoom_to_points(&inside, self.zoom_ms);
        self.worst_zoom = Some(back);
    }

    /// Selects data point `i` in the Points tab, as a click on the profile
    /// does: the whole row, scrolled into view; the report column shows the
    /// tab where it stands beside the profile.
    pub(crate) fn pick_point(&mut self, i: usize, column: bool) {
        self.set_point_kind(0);
        // The data's table, so the selection is of it.
        let _ = self.point_table(1);
        self.explorer.point_selection = Some(((i, 0), (i, 2)));
        self.explorer.points_scroll_to = Some(i);
        // The table has the keys, as after a click in it: Ctrl+C copies
        // the point picked.
        self.explorer.points_have_keys = true;
        if column {
            self.set_report_tab(1);
        }
    }

    /// The empty window's invitation, centred on the sheet: "Start with an
    /// airfoil", the three ways to start with their keys, the drop line and
    /// up to five recent files, which the keys 1 to 5 open while no field
    /// has the keys.
    fn invitation(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        ui.painter().rect_filled(rect, 0.0, p.sheet);
        let mut recent: Vec<String> = self.store.recent_files().into_iter().take(RECENT_SHOWN).collect();
        let width = size::INVITATION_WIDTH.min(rect.width() - 2.0 * size::INSET).max(0.0);
        let lines = 24.0 + size::INSET + 3.0 * (size::CONTROL_HEIGHT + size::CONTROL_GAP) + size::INSET + typeface::BASE_LINE;
        // As many recent files as have room, whole (and their keys).
        let head = size::WIDE_GAP + typeface::BASE_LINE + size::CONTROL_GAP;
        let room = rect.height() - 2.0 * size::INSET - lines - head;
        recent.truncate((room / size::ROW_HEIGHT).floor().max(0.0) as usize);
        let list = if recent.is_empty() { 0.0 } else { head + recent.len() as f32 * size::ROW_HEIGHT };
        let height = lines + list;
        let top = (rect.center().y - height / 2.0).max(rect.top() + size::INSET);
        let block = Rect::from_min_size(egui::pos2(rect.center().x - width / 2.0, top), egui::vec2(width, height));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(block).layout(Layout::top_down(Align::Min)));
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        ui.label(RichText::new(INVITATION).size(typeface::DISPLAY).color(p.ink));
        ui.add_space(size::INSET - size::CONTROL_GAP);
        if widgets::key_button(&mut ui, &p, "Open an airfoil or a project", "Ctrl+O", width).clicked() {
            self.on_open_airfoil();
        }
        if widgets::key_button(&mut ui, &p, "Paste coordinates", "Ctrl+V", width).clicked() {
            self.on_paste();
        }
        if widgets::key_button(&mut ui, &p, "New NACA airfoil", "Ctrl+N", width).clicked() {
            self.on_new_naca();
        }
        ui.add_space(size::INSET - size::CONTROL_GAP);
        ui.label(RichText::new("Or drop .dat files, a folder or a .splineairfoil file here.").color(p.pencil));
        if recent.is_empty() {
            return;
        }
        ui.add_space(size::WIDE_GAP - size::CONTROL_GAP);
        widgets::caption(&mut ui, &p, "Recent files");
        let keys = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5];
        // Not behind a dialog, which in the browser is drawn inside this
        // window and does not clear its input.
        let free = !self.typing(ui.ctx()) && !self.modal_open();
        for (k, file) in recent.iter().enumerate() {
            let shown = crate::store::shown_path(file);
            let path = std::path::Path::new(shown);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| shown.to_string());
            let folder = path.parent().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            let (row, response) = ui.allocate_exact_size(egui::vec2(width, size::ROW_HEIGHT), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(row, egui::CornerRadius::same(size::CONTROL_RADIUS), p.hover);
            }
            // With the keys, a border in the edge grey, as a field's.
            if response.has_focus() {
                ui.painter().add(crate::widgets::focus_border(&p, row, egui::CornerRadius::same(size::CONTROL_RADIUS)));
            }
            let font = egui::FontId::proportional(typeface::BASE);
            let middle = row.center().y;
            let key = format!("{}", k + 1);
            ui.painter().text(egui::pos2(row.left() + size::CONTROL_GAP, middle), egui::Align2::LEFT_CENTER, &key, font.clone(), p.pencil);
            let at = row.left() + size::WIDE_GAP + size::CONTROL_GAP;
            let galley = ui.painter().layout_no_wrap(name.clone(), font.clone(), p.ink);
            let name_width = galley.size().x;
            ui.painter().galley(egui::pos2(at, middle - galley.size().y / 2.0), galley, p.ink);
            let room = row.right() - (at + name_width + size::LABEL_GAP);
            if room > 0.0 && !folder.is_empty() {
                let mut job = egui::text::LayoutJob::simple_singleline(folder, font, p.pencil);
                job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                let galley = ui.painter().layout_job(job);
                ui.painter().galley(egui::pos2(at + name_width + size::LABEL_GAP, middle - galley.size().y / 2.0), galley, p.pencil);
            }
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
            let response = response.on_hover_text(shown).on_hover_cursor(egui::CursorIcon::PointingHand);
            let pressed = free && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, keys[k]));
            if response.clicked() || pressed {
                self.open_path(std::path::Path::new(file));
                return;
            }
        }
    }
}
