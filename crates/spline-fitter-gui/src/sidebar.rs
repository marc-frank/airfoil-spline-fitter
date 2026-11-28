//! The sidebar: data, method, curve and advanced settings, and the run bar.

use eframe::egui::{self, Align, Layout, RichText, Ui};
use spline_fitter::bspline_varpro::KnotPlacement;
use spline_fitter::formatting::{format_duration, format_error, number};
use spline_fitter::geometry::{corners, find_leading_edge_index, split_into_sections, Corner};
use spline_fitter::models::{OptimizerType, Parameterization, ToleranceMetric};
use spline_fitter::Vec2;

use crate::app::App;
use crate::settings::{Change, IntSweep};
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets::{self, caption, form_row, muted, Field, IntOptions};

/// A section's margins; the bottom one holds the rule below it (Qt draws
/// a border inside the margin).
const SECTION_MARGIN: egui::Margin = egui::Margin { left: 12, right: 12, top: 10, bottom: 11 };

/// A section of the sidebar: caption, content, bottom rule.
fn section(ui: &mut Ui, p: &Palette, title: &str, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new().inner_margin(SECTION_MARGIN).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = size::GAP;
        let caption = caption(ui, p, title);
        // The caption takes a line of its own, a group's space above the content.
        ui.add_space(size::CAPTION_LINE - caption.rect.height() + size::GROUP - size::GAP);
        content(ui);
    });
    widgets::rule(ui, p);
}

/// The field width beside a form label.
fn field_width(ui: &Ui) -> f32 {
    (ui.available_width() - size::LABEL_WIDTH - size::GROUP).max(size::FIELD_MIN_WIDTH)
}

/// Where the junctions of `sections` sections sit on a corner of the
/// outline, as the points show them: the text beside the Corners check
/// box, and what it says on hover. Empty without any corner. Read from the
/// points alone, no fit.
fn corners_found(coords: &[Vec2], sections: usize) -> (String, String) {
    let found = corners(coords);
    let junctions = split_into_sections(coords, sections).map(|s| s.1).unwrap_or_default();
    let le = find_leading_edge_index(coords).unwrap_or(0);
    let places = |corners: &[&Corner]| {
        let mut places: Vec<String> = vec![];
        for c in corners {
            let place = if c.index == le { "the leading edge".to_string() } else { format!("x {}", number(coords[c.index].x, ".3f")) };
            if !places.contains(&place) {
                places.push(place);
            }
        }
        match places.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => places.concat(),
        }
    };
    let (clear, sparse): (Vec<&Corner>, Vec<&Corner>) = found.iter().partition(|c| !c.sparse);
    let joined: Vec<&Corner> = clear.iter().copied().filter(|c| junctions.contains(&c.index)).collect();
    if !joined.is_empty() {
        return (format!("At {}", places(&joined)), "A junction sits on a point where the points bend sharply, far more than beside it.".into());
    }
    if sparse.iter().any(|c| junctions.contains(&c.index)) {
        return (
            "Unclear, sparse points".into(),
            "The points bend sharply at a junction, but they are more than 1 % of
the chord apart there, and the sides do not meet at the point: too
few to tell a corner from a tight bend. Not joined with G0."
                .into(),
        );
    }
    if clear.is_empty() {
        return (String::new(), String::new());
    }
    (
        "No junction on a corner".into(),
        format!("The points have a corner at {}, where the Sections setting places
no junction: it is fitted like the rest of its side.", places(&clear)),
    )
}

/// The Corners row: whether a junction that sits on a corner of the data
/// is joined with G0, and where the open airfoil has such junctions with
/// the Sections setting.
fn corners_row(ui: &mut Ui, p: &Palette, s: &mut crate::settings::Settings, airfoil: Option<&spline_fitter::geometry::AirfoilData>) {
    let sections = s.sections.value.value.max(1) as usize;
    let (found, found_tip) = airfoil.map_or((String::new(), String::new()), |a| corners_found(&a.coordinates, sections));
    let tip = "Join the sections with G0 (C0 with parametric continuity) at a junction
that sits on a corner of the data, whatever Continuity is set for it:
one smooth curve squeezes a corner into a curvature spike. With two
sections that is a sharp nose. The Sections setting alone places the
junctions; a corner without a junction on it is fitted like the rest
of its side. The run has the continuity it was fitted with.
Off: every junction has the Continuity set.";
    widgets::check_row(ui, p, "Corners", true, |ui| {
        ui.spacing_mut().item_spacing.x = size::GROUP;
        widgets::checkbox(ui, p, &mut s.corners, "Join with G0").on_hover_text(tip);
        if !found.is_empty() {
            // A long list is cut short; the hover text has all of it.
            let hover = format!("{found}
{found_tip}");
            ui.add(egui::Label::new(RichText::new(found).color(p.text_2)).truncate()).on_hover_text(hover);
        }
    });
}

/// An integer spin box with its sweep toggle and end box.
fn sweep_field(ui: &mut Ui, p: &Palette, id: &str, sweep: &mut IntSweep, width: f32, tooltip: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = size::TIGHT;
        let toggle_w = size::CONTROL_HEIGHT + size::TIGHT;
        let boxes = if sweep.active { 2.0 } else { 1.0 };
        let each = ((width - toggle_w - (boxes - 1.0) * size::TIGHT) / boxes).max(48.0);
        let v = &mut sweep.value;
        widgets::int_field(ui, p, (id, "value"), &mut v.value, (v.min, v.max), Field::new(each, tooltip), IntOptions::default());
        let mut active = sweep.active;
        if widgets::sweep_toggle(ui, p, &mut active, sweep.allowed) {
            sweep.toggle(active);
        }
        if sweep.active {
            let e = &mut sweep.end;
            widgets::int_field(ui, p, (id, "end"), &mut e.value, (e.min, e.max), Field::new(each, ""), IntOptions::default());
        }
    });
}

impl App {
    pub fn sidebar(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let frame = egui::Frame::new().fill(p.panel);
        let mut panel = egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(self.store.float("panels/sidebar_width", f64::from(size::SIDEBAR_WIDTH + size::SPLITTER)) as f32)
            .min_size(size::SIDEBAR_MIN_WIDTH)
            .frame(frame);
        if std::mem::take(&mut self.reset_sidebar) {
            panel = panel.exact_size(size::SIDEBAR_WIDTH + size::SPLITTER);
        }
        let shown = panel.show(ui, |ui| {
            let bar = egui::Panel::bottom("run_bar")
                .frame(egui::Frame::new().fill(p.window).inner_margin(egui::Margin::same(12)))
                .show(ui, |ui| self.run_bar(ui));
            let top = bar.response.rect;
            ui.painter().hline(top.x_range(), top.top(), egui::Stroke::new(1.0, p.rule));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // Sections and their rules follow without gaps.
                ui.spacing_mut().item_spacing.y = 0.0;
                self.data_card(ui);
                let fitting = self.fitting();
                ui.add_enabled_ui(!fitting, |ui| {
                    self.method_section(ui);
                    self.curve_section(ui);
                });
                self.advanced_section(ui);
            });
        });
        let rect = shown.response.rect;
        self.sidebar_rect = rect;
        self.remember_width(ui.ctx(), "panels/sidebar_width", rect.width());
        // Double-clicking the edge puts the default width back.
        if widgets::edge_double_clicked(ui.ctx(), rect, rect.right()) {
            self.reset_sidebar = true;
            ui.ctx().request_repaint();
        }
    }

    /// The hidden sidebar: a rail with the button that shows it, as the
    /// explorer's.
    pub fn sidebar_rail(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        egui::Panel::left("sidebar_rail")
            .resizable(false)
            .exact_size(size::CONTROL_HEIGHT + 8.0)
            .frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin { left: 4, right: 4, top: 10, bottom: 12 }))
            .show(ui, |ui| {
                if widgets::flat_icon_button(ui, &p, Glyph::ChevronRight, "Show the sidebar (Ctrl+B)").clicked() {
                    self.set_sidebar_visible(true);
                }
            });
    }

    fn data_card(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let fitting = self.fitting();
        // The hide button sits on the caption line, at the right, as the
        // explorer's does, without moving the section's content.
        let top = ui.max_rect();
        let line = egui::Rect::from_min_size(
            egui::pos2(top.right() - SECTION_MARGIN.right as f32 - size::CONTROL_HEIGHT, top.top() + SECTION_MARGIN.top as f32),
            egui::vec2(size::CONTROL_HEIGHT, size::CAPTION_LINE),
        );
        let button = egui::Rect::from_center_size(line.center(), egui::vec2(size::CONTROL_HEIGHT, size::CONTROL_HEIGHT));
        let mut place = ui.new_child(egui::UiBuilder::new().max_rect(button));
        if widgets::flat_icon_button(&mut place, &p, Glyph::ChevronLeft, "Hide the sidebar (Ctrl+B)").clicked() {
            self.set_sidebar_visible(false);
        }
        section(ui, &p, "Data", |ui| {
            ui.horizontal(|ui| {
                let (name, detail) = match &self.airfoil {
                    Some(a) => (a.display_name().to_string(), format!("{} points, {} decimals", a.coordinates.len(), a.precision)),
                    None => ("No airfoil loaded".to_string(), "Open a .dat file or a project".to_string()),
                };
                // The tooltip: what the file says of its airfoil in its first
                // line, and where the file is.
                let source = self.airfoil_source();
                let said = self.airfoil.as_ref().and_then(|a| a.description());
                let tip = [said.unwrap_or(""), crate::store::shown_path(&source)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("
");
                // A project of several airfoils lists them, to show another.
                let ids: Vec<String> = self.projects.airfoils().iter().map(|a| a.id.clone()).collect();
                let several = ids.len() > 1;
                let mut chosen = None;
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 80.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if several {
                        let names: Vec<&str> = self.projects.airfoils().iter().map(|a| a.data.display_name()).collect();
                        let shown = ids.iter().position(|id| self.projects.of_current(id)).unwrap_or(0);
                        let mut at = shown;
                        let width = ui.available_width();
                        ui.add_enabled_ui(!fitting, |ui| widgets::combo(ui, &p, "airfoil", &mut at, &names, width, "The airfoils of the project"));
                        if at != shown {
                            chosen = Some(ids[at].clone());
                        }
                        ui.add_space(size::TIGHT);
                        let m = muted(ui, &p, detail);
                        if !tip.is_empty() {
                            m.on_hover_text(&tip);
                        }
                        return;
                    }
                    let r = ui.add(
                        egui::Label::new(RichText::new(name).font(crate::fonts::semibold_id(typeface::BASE)).color(p.text)).truncate(),
                    );
                    let m = muted(ui, &p, detail);
                    if !tip.is_empty() {
                        r.on_hover_text(&tip);
                        m.on_hover_text(&tip);
                    }
                });
                if let Some(id) = chosen {
                    self.switch_airfoil(&id);
                }
                // Centered on the two lines of text as Qt centers it: their
                // 16 and 15 px, the rest halved and rounded down; beside the
                // list of airfoils, level with it.
                let row = ui.max_rect();
                let width = widgets::push_button_width(ui, "Open...");
                let drop = if several { 0.0 } else { ((16.0 + 15.0 - size::CONTROL_HEIGHT) / 2.0_f32).floor() };
                let rect = egui::Rect::from_min_size(
                    egui::pos2(row.right() - width, row.top() + drop),
                    egui::vec2(width, size::CONTROL_HEIGHT),
                );
                let mut place = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                if widgets::push_button(&mut place, &p, !fitting, "Open...").on_hover_text("Open an airfoil coordinate file (Ctrl+O)").clicked() {
                    self.on_open_airfoil();
                }
            });
        });
    }

    fn method_section(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        section(ui, &p, "Method", |ui| {
            let s = &mut self.settings;
            let width = field_width(ui);
            form_row(ui, &p, "Optimizer", true, "", |ui| {
                widgets::segmented(
                    ui,
                    &p,
                    &mut s.optimizer,
                    &[
                        (OptimizerType::VarPro, "VarPro LM", OptimizerType::VarPro.tooltip()),
                        (OptimizerType::DirectLsq, "Direct LSQ", OptimizerType::DirectLsq.tooltip()),
                    ],
                    width,
                );
            });
            let view = s.view(false);
            if view.varpro {
                form_row(ui, &p, "Goal", true, "", |ui| {
                    widgets::segmented(
                        ui,
                        &p,
                        &mut s.tolerance_goal,
                        &[
                            (false, "Fixed count", "Fit the given number of control points per section."),
                            (true, "Tolerance", "Find the fewest control points that keep\nevery data point within the tolerance."),
                        ],
                        width,
                    );
                });
                form_row(ui, &p, "Target", view.tolerance_mode, "", |ui| {
                    ui.add_enabled_ui(view.tolerance_mode, |ui| {
                        widgets::segmented(
                            ui,
                            &p,
                            &mut s.tolerance_metric,
                            &[
                                (
                                    ToleranceMetric::MaxDeviation,
                                    ToleranceMetric::MaxDeviation.name(),
                                    "Every data point within the tolerance of the curve.",
                                ),
                                (
                                    ToleranceMetric::RmsDeviation,
                                    ToleranceMetric::RmsDeviation.name(),
                                    "The root mean square of the points' distances to the\ncurve within the tolerance: single points may lie farther.",
                                ),
                            ],
                            width,
                        );
                    });
                });
                // Named for what it limits.
                let tolerance_tip = match s.tolerance_metric {
                    ToleranceMetric::MaxDeviation => "Maximum orthogonal distance of any data point to the curve.",
                    ToleranceMetric::RmsDeviation => "Root mean square of the orthogonal distances of the data points to the curve.",
                };
                let tolerance_label = s.tolerance_metric.name();
                form_row(ui, &p, tolerance_label, view.tolerance_mode, "", |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = size::GAP;
                        let auto_w = widgets::checkbox_width(ui, "Auto");
                        ui.add_enabled_ui(view.tolerance_mode && !s.auto_tolerance, |ui| {
                            widgets::scientific_field(
                                ui,
                                &p,
                                "tolerance",
                                &mut s.tolerance,
                                (1e-9, f64::INFINITY),
                                1e-6,
                                Field::new(width - auto_w - size::GAP, tolerance_tip),
                            );
                        });
                        ui.add_enabled_ui(view.tolerance_mode, |ui| {
                            widgets::checkbox(ui, &p, &mut s.auto_tolerance, "Auto").on_hover_text(
                                "Derive the tolerance from the decimal precision of the file and\nthe estimated noise of the points.",
                            );
                        });
                    });
                });
                form_row(ui, &p, "Knots", true, "", |ui| {
                    widgets::segmented(
                        ui,
                        &p,
                        &mut s.knot_placement,
                        &[
                            (KnotPlacement::Uniform, "Uniform", "Knots stay evenly spaced in the curve parameter."),
                            (KnotPlacement::Free, "Free", "Knots move to where they reduce the error most."),
                        ],
                        width,
                    );
                });
                let view = s.view(false);
                form_row(ui, &p, "Knot spacing", view.free_knots, "", |ui| {
                    ui.add_enabled_ui(view.knot_gap_enabled, |ui| knot_gap_field(ui, &p, &mut s.knot_gap, width));
                });
            } else {
                form_row(ui, &p, "Parameterization", true, "", |ui| {
                    widgets::segmented(ui, &p, &mut s.parameterization, &[
                        (Parameterization::Centripetal, "Centripetal", "Space the data parameters by the square root of the point distances.\nFollows tight curvature, such as the leading edge, more closely."),
                        (Parameterization::ArcLength, "Arc length", "Space the data parameters by the distance along the data."),
                    ], width);
                });
            }
            if view.varpro {
                widgets::check_row(ui, &p, "Grow points", true, |ui| {
                    widgets::checkbox(ui, &p, &mut s.grow, "Add where the fit is worst").on_hover_text(
                        "On: start from the fewest control points and add them where the\nfit is worst, refitting after each step. A tolerance search starts\nfrom the fewest.\nOff: start from the Control points setting (Curve). A tolerance search\nstarts there and goes up or down one at a time to meet it; each of\nits fits is the run of its count alone.",
                    );
                });
            }
        });
    }

    fn curve_section(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        section(ui, &p, "Curve", |ui| {
            let s = &mut self.settings;
            let view = s.view(false);
            let width = field_width(ui);
            form_row(ui, &p, "Degree", true, "", |ui| {
                sweep_field(
                    ui,
                    &p,
                    "degree",
                    &mut s.degree,
                    width,
                    "Polynomial degree of B-spline basis functions.\nTypical: 3 (cubic), 4, or 5 (quintic).",
                );
            });
            let count_label = if view.tolerance_mode { "Start count" } else { "Control points" };
            form_row(ui, &p, count_label, view.count_used, "", |ui| {
                ui.add_enabled_ui(view.count_used, |ui| {
                    sweep_field(
                        ui,
                        &p,
                        "count",
                        &mut s.control_points,
                        width,
                        "Control points per section.\nMore = more flexibility but more variables.",
                    );
                });
            });
            form_row(ui, &p, "Sections", true, "", |ui| {
                sweep_field(ui, &p, "sections", &mut s.sections, width, "Number of sections, each its own spline, joined at junctions.\n2 (default) splits upper and lower surface at the leading edge.");
            });
            let letter = s.continuity_letter();
            let labels: Vec<String> = (0..4).map(|i| format!("{letter}{i}")).collect();
            let tips = [
                "Position matches across junctions",
                "Tangent matches across junctions",
                "Curvature matches across junctions",
                "Curvature rate matches across junctions",
            ];
            form_row(ui, &p, "Continuity", view.has_junctions, "", |ui| {
                ui.add_enabled_ui(view.has_junctions, |ui| {
                    let items: Vec<(usize, &str, &str)> = (0..4).map(|i| (i, labels[i].as_str(), tips[i])).collect();
                    widgets::segmented(ui, &p, &mut s.continuity, &items, width);
                });
            });
            corners_row(ui, &p, s, self.airfoil.as_ref());
            if view.varpro {
                form_row(ui, &p, "Type", view.has_junctions, "", |ui| {
                    ui.add_enabled_ui(view.has_junctions, |ui| {
                        let tip = "Geometric: tangent direction, curvature and curvature rate match\nacross the junction (what CAD calls G1/G2/G3).\nParametric: the derivative vectors themselves match (C1/C2/C3),\nwhich is stricter and needs more control points.\nOnly VarPro LM supports geometric continuity; other optimizers\nalways use parametric.";
                        widgets::segmented(ui, &p, &mut s.geometric, &[(true, "Geometric", tip), (false, "Parametric", tip)], width);
                    });
                });
            }
        });
    }

    fn advanced_section(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let (badge, badge_tip) = self.baseline.badge(&self.settings);
        let fitting = self.fitting();
        egui::Frame::new().inner_margin(SECTION_MARGIN).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = size::GAP;
            widgets::collapsible_header(ui, &p, "Advanced", &mut self.advanced_open, &badge, &badge_tip);
            if !self.advanced_open {
                return;
            }
            ui.add_space(size::GROUP - size::GAP);
            ui.add_enabled_ui(!fitting, |ui| {
                let s = &mut self.settings;
                let view = s.view(false);
                let width = field_width(ui);
                if view.varpro {
                    let response = form_row(ui, &p, "Per junction", view.has_junctions, "", |ui| {
                        ui.add_enabled_ui(view.has_junctions, |ui| {
                            widgets::text_field(ui, &p, "per_junction", &mut s.per_junction, width, "G2, C1  (blank = same everywhere)", 0)
                                .on_hover_text("Continuity of each junction in order, overriding the Continuity\nsetting. One entry per junction (sections - 1), each G0-G3 or C0-C3.\nVarPro LM only.")
                        })
                        .inner
                    });
                    if response.lost_focus() {
                        s.keep_curve_valid(Change::Other);
                    }
                    form_row(ui, &p, "Smoothing", view.smoothing_enabled, "", |ui| {
                        ui.add_enabled_ui(view.smoothing_enabled, |ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = size::TIGHT;
                                    let sm = &mut s.smoothing;
                                    let boxes = if sm.active { 2.0 } else { 1.0 };
                                    let each = ((width - size::CONTROL_HEIGHT - size::TIGHT * boxes) / boxes).max(56.0);
                                    widgets::scientific_field(ui, &p, "smoothing", &mut sm.value, (0.0, f64::INFINITY), 1e-3, Field::new(each, "Bending energy weight for VarPro LM (0 turns it off; default 0.001)."));
                                    let mut active = sm.active;
                                    if widgets::sweep_toggle(ui, &p, &mut active, true) {
                                        sm.toggle(active);
                                    }
                                    if sm.active {
                                        widgets::scientific_field(ui, &p, "smoothing_end", &mut sm.end, (0.0, f64::INFINITY), 1e-3, Field::new(each, ""));
                                    }
                                });
                                if s.smoothing.active {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Step").color(p.text_2));
                                        let sm = &mut s.smoothing;
                                        let min = sm.single_step / 1000.0;
                                        widgets::scientific_field(ui, &p, "smoothing_step", &mut sm.step, (min, f64::INFINITY), 1e-3, Field::new((width - 40.0).max(60.0), "Distance between the swept values"));
                                    });
                                }
                            });
                        });
                    });
                }
                widgets::check_row(ui, &p, "Junctions", view.has_junctions, |ui| {
                    ui.add_enabled_ui(view.has_junctions, |ui| {
                        widgets::checkbox(ui, &p, &mut s.optimize_junctions, "Optimize positions").on_hover_text("Optimize the position of every junction, instead of keeping the\nsection split points fixed. The split points are where the junctions\nstart; the data is fitted by the whole curve, so points move between\nsections with them.");
                    });
                });
            });
        });
        widgets::rule(ui, &p);
    }

    /// Stops the running fit (or the one about to start).
    pub fn on_cancel(&mut self) {
        if let Some(r) = &self.running {
            r.cancel();
            self.set_status("Cancelling... please wait");
        } else if self.preparing.take().is_some() {
            // Not started yet: nothing to wait for.
            self.set_status("Cancelled");
        }
    }

    /// The run bar: the result of the fit on screen (its readouts and the
    /// exports), and under it the Fit spline button, which so stays at the
    /// bar's end, where it is without a fit too.
    fn run_bar(&mut self, ui: &mut Ui) {
        // As wide as the bar, whatever the result above it rounds to.
        let width = ui.available_width();
        if let Some(fit) = self.fit.clone().filter(|_| !self.fitting()) {
            self.result_box(ui, &fit);
            ui.add_space(size::PAD - ui.spacing().item_spacing.y);
        }
        if self.fitting() {
            // Cancel takes the Fit button's place.
            if ui.add_sized([width, size::CONTROL_HEIGHT], egui::Button::new("Cancel")).on_hover_text("Stop the fit (Esc)").clicked() {
                self.on_cancel();
            }
        } else if widgets::primary_button(ui, "Fit spline", width).on_hover_text("Fit the spline (Ctrl+Enter)").clicked() {
            self.on_fit();
        }
    }

    /// The readouts of a fit and the buttons that save it.
    fn result_box(&mut self, ui: &mut Ui, fit: &spline_fitter::models::FitResult) {
        let p = self.palette.clone();
        let width = ui.available_width();
        // The value a tolerance limited (else the largest deviation).
        let (error_caption, error_value) = match &fit.report {
            Some(r) if r.tolerance.is_some() => (r.tolerance_metric.name(), number(r.target(), ".2e")),
            Some(r) => ("Max deviation", number(r.max_deviation, ".2e")),
            None => ("RMS error", format_error(fit.final_error)),
        };
        // A tolerance the fit missed shows in the status colour: the search
        // stopped short, and the readout says so at a glance.
        let (error_color, error_tip) = match fit.report.as_ref().and_then(|r| r.tolerance.filter(|t| *t > 0.0).map(|t| (r, t))) {
            Some((r, t)) if r.within_tolerance() == Some(false) => (p.warn, format!("Above the tolerance {}", number(t, ".2e"))),
            Some((_, t)) => (p.text, format!("Within the tolerance {}", number(t, ".2e"))),
            None => (p.text, String::new()),
        };
        let counts = fit.section_counts();
        let count_text = count_text(&counts);
        let count_tip = if counts.len() > 1 {
            format!("{} per section", counts.iter().map(usize::to_string).collect::<Vec<_>>().join(", "))
        } else {
            String::new()
        };
        // Three readouts in equal columns, a caption above each value.
        let column = (width - 2.0 * size::GROUP) / 3.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = size::GROUP;
            let readouts = [
                (error_caption, error_value, error_tip, error_color),
                ("Control points", count_text, count_tip, p.text),
                ("Time", format_duration(fit.elapsed_seconds), String::new(), p.text),
            ];
            for (caption, value, tip, color) in readouts {
                ui.allocate_ui_with_layout(egui::vec2(column, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(column);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    muted(ui, &p, caption);
                    let r = ui.label(RichText::new(value).monospace().size(typeface::READOUT).color(color));
                    ui.add_space((size::READOUT_LINE - r.rect.height()).max(0.0));
                    if !tip.is_empty() {
                        r.on_hover_text(tip);
                    }
                });
            }
        });
        ui.add_space(size::PAD - ui.spacing().item_spacing.y);
        // The exports share the row in equal widths.
        let each = (width - 2.0 * size::GAP) / 3.0;
        ui.horizontal(|ui| {
            let exports: [Export; 3] = [
                ("Save .dat", "Save fitted airfoil coordinates (.dat)", App::on_save_airfoil),
                ("Save spline", "Save spline control points and knots (.spline.dat)", App::on_save_spline),
                ("Export CAD", "Export the exact B-spline curves as STEP, IGES or DXF", App::on_export_cad),
            ];
            for (text, tip, action) in exports {
                if ui.add_sized([each, size::CONTROL_HEIGHT], egui::Button::new(text)).on_hover_text(tip).clicked() {
                    action(self);
                }
            }
        });
    }
}

/// A run bar export: its text, tooltip and action.
type Export = (&'static str, &'static str, fn(&mut App));

/// The Knot spacing field: three decimals, 0 to 0.5 in steps of 0.01.
fn knot_gap_field(ui: &mut Ui, p: &Palette, value: &mut f64, width: f32) {
    let format = |v: f64| spline_fitter::formatting::number(v, ".3f");
    let parse = |t: &str| widgets::parse_scientific(t).map(|v| (v * 1000.0).round() / 1000.0);
    let step = |v: f64, k: i32| ((v + 0.01 * k as f64) * 1000.0).round() / 1000.0;
    let fmt = widgets::NumberFormat { format: &format, parse: &parse, step: &step };
    let tooltip = "Smallest spacing of free knots, as a fraction of a section.\nCloser knots follow the data more tightly but can bend the\ncurve sharply between the points, and fits take longer.";
    widgets::number_field(ui, p, "knot_gap", value, (0.0, 0.5), Field::new(width, tooltip), &fmt);
}

/// Control points per section as one readout: "25", "2 × 10" for equal
/// sections, else the curve's count, each junction point once (as the
/// status text and the runs plot count them).
pub(crate) fn count_text(counts: &[usize]) -> String {
    match counts {
        [one] => one.to_string(),
        [first, ..] if counts.iter().all(|c| c == first) => format!("{} × {first}", counts.len()),
        _ => (counts.iter().sum::<usize>() + 1 - counts.len()).to_string(),
    }
}
