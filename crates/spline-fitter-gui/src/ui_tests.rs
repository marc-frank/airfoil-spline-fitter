//! The window driven headlessly: the reference session of the
//! specification (section 21, item 17), with screenshots on request.

use std::time::Duration;

use eframe::egui;
use egui_kittest::Harness;
use spline_fitter::models::{OptimizerType, ToleranceMetric};

use crate::app::App;

fn harness() -> Harness<'static, App> {
    Harness::builder().with_size([1500.0, 950.0]).wgpu().build_eframe(|cc| {
        let app = App::new(cc);
        spline_fitter::formatting::set_decimal_point('.');
        app
    })
}

/// Runs frames until the running fit (or sweep) ends.
fn finish(h: &mut Harness<'static, App>) {
    for _ in 0..3000 {
        h.step();
        if !h.state().fitting() {
            h.run_steps(3);
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the fit did not end");
}

/// Saves a screenshot when `SPLINE_FITTER_SHOTS` names a folder.
fn shot(h: &mut Harness<'static, App>, name: &str) {
    if let Some(dir) = std::env::var_os("SPLINE_FITTER_SHOTS") {
        let image = h.render().expect("the window renders");
        std::fs::create_dir_all(&dir).unwrap();
        image.save(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
}

#[test]
fn reference_session() {
    let mut h = harness();
    h.run_steps(3);
    {
        let app = h.state();
        assert_eq!(app.status, "Ready");
        let s = &app.settings;
        assert_eq!(s.optimizer, OptimizerType::VarPro);
        assert!(!s.tolerance_goal && s.auto_tolerance && s.geometric);
        assert_eq!((s.degree.value.value, s.control_points.value.value, s.sections.value.value, s.continuity), (5, 25, 2, 3));
    }
    shot(&mut h, "1_start");

    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    assert_eq!(h.state().status, "Created: naca2412 (161 points, 2 sections: [81, 81])");
    assert_eq!(h.state().settings.tolerance, 1e-6);
    shot(&mut h, "2_naca");

    h.state_mut().on_fit();
    // What is about to be fitted shows first; the fit starts a frame later.
    assert_eq!(h.state().status, "Preparing 25 control points, degree 5, G3 continuity...");
    assert!(h.state().fitting());
    h.step();
    assert_eq!(h.state().status, "Starting VarPro LM...");
    // While it fits, the settings are disabled (as Python draws them).
    h.step();
    shot(&mut h, "2a_fitting");
    finish(&mut h);
    {
        let app = h.state();
        assert!(app.status.starts_with("Completed (VarPro LM): 31 evaluations in "), "{}", app.status);
        assert!(app.status.ends_with(" | RMS error 8.978e-07 | max deviation 4.59e-06, RMS 8.98e-07, 49 control points"), "{}", app.status);
        assert_eq!(app.projects.label(), "Unsaved project*\n1 airfoil, 1 optimization run");
        assert_eq!(app.fit.as_ref().unwrap().section_counts(), vec![25, 25]);
    }
    h.state_mut().main_plot.comb_on = true;
    h.state_mut().main_plot.refresh_comb();
    h.run_steps(3);
    shot(&mut h, "3_varpro_fit");

    {
        let app = h.state_mut();
        app.settings.optimizer = OptimizerType::DirectLsq;
        app.settings.continuity = 2;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let app = h.state();
        assert!(app.status.starts_with("Completed (Direct LSQ): 1 evaluation in "), "{}", app.status);
        assert!(app.status.ends_with(" | RMS error 1.897e-05 | max deviation 4.72e-05, RMS 8.81e-06, 49 control points"), "{}", app.status);
        assert_eq!(app.projects.runs().len(), 2);
    }
    shot(&mut h, "4_direct_lsq");

    // One undo step returns the optimizer and the continuity.
    let current = h.state().settings.values();
    h.state_mut().history.commit(&current);
    h.state_mut().undo();
    h.run_steps(2);
    assert_eq!(h.state().settings.optimizer, OptimizerType::VarPro);
    assert_eq!(h.state().settings.continuity, 3);

    // A sweep of the control points 25..26.
    {
        let app = h.state_mut();
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(26);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let app = h.state();
        assert!(app.status.starts_with("Sweep complete: 2 fits in "), "{}", app.status);
        assert!(app.status.ends_with(" | Best: Control points 25, RMS deviation 8.978e-07"), "{}", app.status);
        assert!(!app.settings.control_points.active);
        assert_eq!(app.settings.control_points.value.value, 25);
    }
    shot(&mut h, "5_sweep");

    // A run selected in the explorer, then Advanced open.
    let first = h.state().projects.runs()[0].run_id.clone();
    h.state_mut().select_run(&first);
    h.run_steps(3);
    shot(&mut h, "8_selected");
    h.state_mut().advanced_open = true;
    h.run_steps(3);
    shot(&mut h, "9_advanced");
    h.state_mut().explorer.pivot = true;
    h.run_steps(3);
    shot(&mut h, "10_pivot");
}

/// The empty window says how to start: the main plot names the ways to
/// load an airfoil, the run table what it will hold.
#[test]
fn the_empty_window_says_how_to_start() {
    let mut h = harness();
    h.run_steps(3);
    shot(&mut h, "1e_empty_hints");
    assert!(crate::plots::EMPTY_PLOT_HINT.contains("Ctrl+O") && crate::plots::EMPTY_PLOT_HINT.contains("Ctrl+N"));
    assert!(h.state().projects.runs().is_empty());
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().projects.runs().len(), 1, "the table's hint gives way to the run");
}

#[test]
fn light_theme_and_dialogs() {
    let mut h = harness();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(30));
    h.state_mut().new_naca_airfoil("0012", 61, false);
    h.run_steps(3);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 2e-6;
        // From the fewest control points, one more a fit: a run each.
        let fewest = spline_fitter::models::SplineConfig::default().minimum_control_points();
        app.settings.control_points.value.set(fewest);
        app.settings.sections.value.set(3);
        app.advanced_open = true;
    }
    h.run_steps(3);
    shot(&mut h, "6a_light_settings");
    // The section count runs the rules only; the next fit splits.
    assert_eq!(h.state().status, "Created: naca0012 (121 points, 2 sections: [61, 61])");
    assert_eq!(h.state().airfoil.as_ref().unwrap().num_sections(), 2);
    h.state_mut().settings.sections.value.set(2);
    h.run_steps(3);
    h.state_mut().on_fit();
    // While the search runs, the runs plot follows its refits: control
    // points against the largest deviation, the latest marked, with the
    // tolerance line.
    let mut live = 0;
    for _ in 0..3000 {
        h.step();
        if !h.state().fitting() {
            break;
        }
        let c = &h.state().comparison;
        if c.y_label == "Max deviation" {
            assert_eq!((c.x_label.as_str(), c.tolerance, c.marked.len()), ("Control points", Some(2e-6), 1));
            assert!(c.labels.is_empty(), "nothing to click while it runs");
            if c.points.len() > live {
                live = c.points.len();
                if live == 2 {
                    shot(&mut h, "6l_live_refits");
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(3);
    assert!(live >= 2, "the refits were drawn as they finished ({live})");
    {
        let app = h.state();
        assert!(app.status.starts_with("Completed (VarPro LM): "), "{}", app.status);
        // At its end the plot shows the project's runs again.
        assert_eq!(app.comparison.y_label, "RMS deviation");
        // The search is a folder; each of its fits a fixed-count run of its
        // own count, the same in both sections, told apart by it.
        let file = app.projects.file.as_ref().unwrap();
        assert_eq!(file.searches.len(), 1);
        let search = &file.searches[0];
        assert_eq!((search.number, search.optimization_config.tolerance), (1, Some(2e-6)));
        let runs = app.projects.runs();
        assert!(runs.iter().all(|r| r.search.as_deref() == Some(search.search_id.as_str())));
        assert!(runs.iter().all(|r| r.optimization_config.tolerance.is_none()));
        let counts: Vec<usize> = runs.iter().map(|r| r.spline_config.num_control_points).collect();
        assert!(runs.iter().all(|r| r.result.section_counts() == vec![r.spline_config.num_control_points; 2]), "{counts:?}");
        assert!(counts.windows(2).all(|w| w[1] == w[0] + 1), "one more a fit: {counts:?}");
        let result = app.projects.search_result(search).unwrap();
        assert_eq!(result.result.section_counts(), app.fit.as_ref().unwrap().section_counts());
        assert_eq!(search.control_points, result.spline_config.num_control_points);
        // Each run keeps only its own evaluations.
        assert!(runs.iter().all(|r| !r.loss_history.is_empty()));
        let own: usize = runs.iter().map(|r| r.loss_history.len()).sum();
        assert_eq!(own, search.evaluations);
        // In the table the search is one row, closed.
        let rows = app.visible_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1[0].1, "Search 1");
    }
    // Open, its runs follow it.
    let search_id = h.state().projects.searches()[0].search_id.clone();
    h.state_mut().toggle_search(&search_id, true);
    h.run_steps(2);
    assert_eq!(h.state().visible_rows().len(), 1 + h.state().projects.runs().len());
    h.state_mut().main_plot.deviation_on = true;
    h.state_mut().main_plot.show_knots = true;
    h.state_mut().main_plot.refresh_knots();
    h.state_mut().main_plot.refresh_deviation();
    h.run_steps(3);
    shot(&mut h, "6_light_tolerance");
    // Along control points every fit of the search is a point, at its count
    // per section.
    {
        let app = h.state();
        let mut xs: Vec<f64> = app.comparison.points.iter().map(|p| p[0]).collect();
        let mut fitted: Vec<f64> = app.projects.runs().iter().map(|r| r.spline_config.num_control_points as f64).collect();
        xs.sort_by(f64::total_cmp);
        fitted.sort_by(f64::total_cmp);
        assert_eq!(xs, fitted);
        assert!(xs.first() != xs.last(), "{xs:?}");
        // Plotted by their RMS deviation: no tolerance line.
        assert_eq!(app.comparison.tolerance, None);
        // Each point names its run.
        assert_eq!(app.comparison.labels.len(), app.comparison.points.len());
        assert!(app.comparison.labels.iter().all(|l| l.starts_with("Run ") && l.contains(" control points, RMS deviation ")), "{:?}", app.comparison.labels);
    }
    // The search's tolerance is a line in the plot of their largest deviations.
    {
        let app = h.state_mut();
        app.explorer.y_column = crate::runs::COLUMNS.iter().position(|c| c.name == "Max deviation").unwrap();
        app.explorer.forget_points();
        app.refresh_comparison();
        assert_eq!(app.comparison.tolerance, Some(2e-6));
        app.explorer.y_column = crate::runs::RMS_DEVIATION_COLUMN;
        app.explorer.forget_points();
        app.refresh_comparison();
    }
    // A click on a point selects its run and shows that fit.
    {
        let app = h.state_mut();
        let last = app.comparison.points.len() - 1;
        let point = app.comparison.points[last];
        app.click_plotted_run(last);
        let id = app.projects.selected.iter().next().unwrap().clone();
        assert_eq!(app.projects.selected.len(), 1);
        assert_eq!(app.projects.shown_run.as_deref(), Some(id.as_str()));
        assert_eq!(app.comparison.marked, vec![point]);
        let run = app.projects.run(&id).unwrap();
        assert_eq!(run.spline_config.num_control_points as f64, point[0]);
        assert!(app.comparison.labels[last].starts_with(&format!("Run {}: ", run.number)));
    }
    // Double-clicking a run of the search sets the sidebar to that fixed-count
    // run; the search's own row, to the tolerance search it was.
    {
        let app = h.state_mut();
        let run = app.projects.runs()[0].clone();
        app.load_settings(&run.run_id);
        let s = &app.settings;
        assert!(!s.tolerance_mode() && s.control_points.value.value == run.spline_config.num_control_points);
        app.load_settings(&crate::explorer::search_row(&search_id));
        let s = &app.settings;
        assert!(s.tolerance_mode() && !s.auto_tolerance && s.tolerance == 2e-6);
        // Its start count, the fewest, is the sidebar's again.
        let fewest = spline_fitter::models::SplineConfig::default().minimum_control_points();
        assert_eq!(s.control_points.value.value, fewest);
        assert!(app.status.starts_with(&format!("Applied the settings of search 1 (tolerance 2.00e-06, from {fewest} control points")), "{}", app.status);
    }
    h.run_steps(3);
    // The report shows in the bottom block, beside the plots.
    h.state_mut().on_report();
    h.run_steps(4);
    shot(&mut h, "6r_report");
    assert_eq!(h.state().bottom_view, 1);
    assert!(h.state().report_panel.as_ref().is_some_and(|r| r.title == "naca0012"));
    assert!(!h.state().modal_open(), "no window of its own");
    h.state_mut().set_bottom_view(2);
    h.run_steps(4);
    shot(&mut h, "6s_shape");
    assert!(h.state().report_panel.as_ref().is_some_and(|r| r.shape.is_some()));
    h.state_mut().set_bottom_view(0);
    h.run_steps(2);
    h.state_mut().on_export_cad();
    h.run_steps(3);
    shot(&mut h, "7_cad_dialog");
    h.state_mut().dialog = None;

    // A fit splits the airfoil for its section count.
    {
        let app = h.state_mut();
        app.settings.optimizer = OptimizerType::DirectLsq;
        app.settings.sections.value.set(3);
    }
    h.run_steps(3);
    h.state_mut().on_fit();
    finish(&mut h);
    assert!(h.state().status.starts_with("Completed (Direct LSQ): 1 evaluation in "), "{}", h.state().status);
    assert_eq!(h.state().airfoil.as_ref().unwrap().num_sections(), 3);
}

/// Every dialog, for screenshots (the dialogs are windows of their own;
/// under test they show inside the main window).
#[test]
fn dialogs() {
    use crate::dialogs::Dialog;
    let mut h = harness();
    h.state_mut().dialog = Some(Dialog::naca(&h.state().store));
    h.run_steps(3);
    shot(&mut h, "d_naca");
    h.state_mut().dialog = None;
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.state_mut().on_fit();
    finish(&mut h);
    shot(&mut h, "d_base");
    for (name, dialog) in [
        ("d_points", Dialog::points_per_side(81)),
        ("d_cad", Dialog::cad(&h.state().store)),
        ("d_theme", Dialog::theme(h.state())),
        ("d_motion", Dialog::motion(h.state())),
        ("d_batch", Dialog::batch()),
    ] {
        h.state_mut().dialog = Some(dialog);
        h.run_steps(3);
        shot(&mut h, name);
        h.state_mut().dialog = None;
    }
    h.state_mut().on_report();
    h.run_steps(4);
    shot(&mut h, "d_report");
    assert_eq!(h.state().bottom_view, 1);
}

/// Clicks at a point of the window.
fn click_at(h: &mut Harness<'static, App>, x: f32, y: f32) {
    let pos = egui::pos2(x, y);
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
        h.run_steps(1);
    }
    h.run_steps(2);
}

/// The File menu, a column's filter drop-down and the comb settings.
#[test]
fn popups() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.state_mut().on_fit();
    finish(&mut h);
    click_at(&mut h, 18.0, 12.0);
    shot(&mut h, "p_file_menu");
    h.input_mut().events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    });
    h.run_steps(3);
    h.state_mut().open_column_popup(5, egui::Rect::from_min_max(egui::pos2(1290.0, 140.0), egui::pos2(1406.0, 165.0)));
    h.run_steps(3);
    shot(&mut h, "p_column_popup");
    h.state_mut().explorer.close_popup();
    h.run_steps(3);
    egui_kittest::kittest::Queryable::get_by_label(&h, "Curvature comb settings").click();
    h.run_steps(3);
    shot(&mut h, "p_comb_panel");
}

/// The comb's settings choose what the comb shows: another quantity is
/// taken from the list and the comb drawn anew, with the settings open.
#[test]
fn the_comb_settings_choose_the_quantity() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.state_mut().on_fit();
    finish(&mut h);
    h.get_by_label("Curvature comb").click();
    h.run_steps(2);
    assert!(h.state().main_plot.comb_on);
    egui_kittest::kittest::Queryable::get_by_label(&h, "Curvature comb settings").click();
    h.run_steps(3);
    let open = |h: &Harness<'static, App>| crate::dialogs::settings_open(&h.ctx, "comb_settings");
    assert!(open(&h));
    for (i, quantity) in crate::overlays::QUANTITIES.iter().enumerate().skip(1).chain([(0, &crate::overlays::QUANTITIES[0])]) {
        h.get_by_role_and_label(Role::ComboBox, "Quantity").click();
        h.run_steps(3);
        h.get_all_by_label(*quantity).last().unwrap().click();
        h.run_steps(3);
        assert_eq!(h.state().main_plot.comb.quantity, i, "{quantity}");
        assert!(open(&h), "the settings stay open for the next choice");
    }
    shot(&mut h, "p_comb_quantity");
}

/// Both plots under the main one choose their x axis at the right end of
/// their header: the convergence plot's after its log scale, the runs
/// plot's after its y axis.
#[test]
fn the_x_axis_choice_is_at_the_right() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(3);
    let combo = |name: &str| h.get_by_role_and_label(Role::ComboBox, name).rect();
    let (log, x) = (combo("Log scale"), combo("X axis"));
    assert!(log.right() < x.left(), "{log:?} {x:?}");
    // The runs plot's header, below: its y axis and then its x axis, which
    // ends the header where the convergence plot's does.
    let below: Vec<egui::Rect> =
        h.get_all_by_role(Role::ComboBox).map(|n| n.rect()).filter(|r| r.top() > x.bottom() && r.left() >= log.left() - 200.0 && r.right() <= x.right() + 0.5).collect();
    assert_eq!(below.len(), 2, "{below:?}");
    let runs_x = below.iter().map(|r| r.right()).fold(0.0, f32::max);
    assert!((runs_x - x.right()).abs() < 0.5, "{runs_x} {}", x.right());
}

/// The filter glyph of a column header stands in a shaded box while the
/// pointer is over it and while its drop-down is open; the column's name
/// beside it does not shade it.
#[test]
fn a_header_s_filter_glyph_shades_under_the_pointer() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().on_fit();
    finish(&mut h);
    let (column, section) = h.state().explorer.sections[2];
    let hover = |h: &mut Harness<'static, App>, x: f32| {
        h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(x, section.center().y)));
        h.run_steps(2);
        h.state().explorer.shaded
    };
    assert_eq!(hover(&mut h, section.left() + 12.0), None, "over the name");
    let (shaded, button) = hover(&mut h, section.right() - 9.0).expect("over the glyph");
    assert_eq!(shaded, column);
    // The box is the part of the section a click opens the drop-down from.
    assert!(section.contains_rect(button) && (button.right() - section.right()).abs() < 0.5 && (button.width() - 18.0).abs() < 0.5, "{button:?} in {section:?}");
    shot(&mut h, "x_header_glyph_hover");
    assert_eq!(hover(&mut h, section.right() - 30.0), None, "back over the name");
    // Open, the box stays while the pointer is elsewhere.
    click_at(&mut h, section.right() - 9.0, section.center().y);
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(700.0, 300.0)));
    h.run_steps(2);
    assert_eq!(h.state().explorer.shaded.map(|(c, _)| c), Some(column));
    h.state_mut().explorer.close_popup();
    h.run_steps(2);
    assert_eq!(h.state().explorer.shaded, None);
}

/// The Curve and Control polygon toggles show and hide the fitted curve
/// and its control polygon; the curve's settings set how many points it is
/// drawn through. The toggles stand in the order of what they show and
/// take a second row where the plot is too narrow for one.
#[test]
fn the_curve_and_its_polygon_can_be_hidden() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let plot = &h.state().main_plot;
        assert!(plot.show_curve && plot.show_polygon, "both show unless hidden");
        assert_eq!((plot.curve_density, plot.curve_points()), (1000, 2 * 1000));
    }
    // In the order of what they show, none beyond the plot's width.
    let texts = ["Curve", "Control polygon", "Knots", "Curvature comb", "Curvature points", "Deviation"];
    let rects: Vec<egui::Rect> = texts.iter().map(|t| h.get_by_label(t).rect()).collect();
    let (left, right) = (h.state().sidebar_rect.right(), h.state().explorer.table_rect.left());
    for (text, r) in texts.iter().zip(&rects) {
        assert!(r.left() > left && r.right() < right, "{text}: {r:?} in {left}..{right}");
    }
    for pair in rects.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        assert!((b.top() == a.top() && b.left() > a.right()) || b.top() > a.bottom(), "{a:?} then {b:?}");
    }
    assert!(rects[5].top() > rects[0].bottom(), "two rows in a window this narrow");
    shot(&mut h, "t_plot_toggles");

    h.get_by_label("Curve").click();
    h.run_steps(2);
    assert!(!h.state().main_plot.show_curve);
    assert_eq!(h.state().main_plot.curve_points(), 0);
    h.get_by_label("Control polygon").click();
    h.run_steps(2);
    assert!(!h.state().main_plot.show_polygon);
    shot(&mut h, "t_plot_data_alone");
    // Kept for the next session.
    let store = &h.state().store;
    assert_eq!((store.bool("display/curve", true), store.bool("display/polygon", true)), (false, false));
    // Another fit while hidden draws no curve; shown again, it is there.
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().main_plot.curve_points(), 0);
    h.get_by_label("Curve").click();
    h.get_by_label("Control polygon").click();
    h.run_steps(2);
    assert!(h.state().main_plot.show_polygon);
    assert_eq!(h.state().main_plot.curve_points(), 2 * 1000);

    // The density: a step up the 1, 2, 5 ladder from the field's arrow keys.
    h.get_by_label("Curve settings").click();
    h.run_steps(3);
    assert!(crate::dialogs::settings_open(&h.ctx, "curve_settings"));
    shot(&mut h, "t_curve_settings");
    {
        let plot = &mut h.state_mut().main_plot;
        plot.curve_density = 50;
        plot.refresh_curve();
    }
    h.run_steps(2);
    assert_eq!(h.state().main_plot.curve_points(), 2 * 50);
    assert_eq!(h.state().store.int("display/curve_density", 0), 50);
    // The next session starts with it.
    h.state_mut().main_plot.curve_density = 1000;
    h.state_mut().load_display();
    assert_eq!(h.state().main_plot.curve_density, 50);
}

/// The version of this copy stands at the right end of the menu bar,
/// always, in the quiet grey; a click on it checks for a newer release
/// as Help > Check for updates does.
#[test]
fn the_version_stands_at_the_right_end_of_the_menu_bar() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(3);
    let text = format!("v{}", spline_fitter::VERSION);
    let (version, help) = (h.get_by_label(&text).rect(), h.get_by_label("Help").rect());
    assert!(version.right() > 1500.0 - 12.0 && version.left() > help.right(), "{version:?}");
    assert!((version.center().y - help.center().y).abs() < 1.0, "{version:?} {help:?}");
    assert!(!h.state().updates.asked && h.state().dialog.is_none());
    shot(&mut h, "u_version");
    h.get_by_label(&text).click();
    h.run_steps(3);
    assert!(h.state().updates.asked, "the answer will be said");
    assert_eq!(h.state().status, "Checking for updates...");
    // It is there with an airfoil, a fit and a project too.
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.get_by_label(&text).rect(), version);
}

/// A newer release is offered at the right end of the menu bar; its
/// button opens a window with what changed and the download of the file
/// for this copy of the app. Under test nothing is asked of the network.
#[test]
fn a_newer_release_is_offered_in_the_menu_bar() {
    use crate::dialogs::Dialog;
    use crate::update::{Kind, Release, ReleaseFile};
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(3);
    assert!(h.state().updates.latest.is_none() && h.state().updates.on_start);
    assert!(h.query_by_label_contains("Update to").is_none(), "nothing to offer");

    let notes = "The second release.\n\n## Which file\n\n| Your computer | File |\n| --- | --- |\n| Windows | `windows-x64.msi` to install it |\n\n## Changes\n\n- **Corners are joined with G0.** A junction on a corner.\n- Sections can be Bézier curves.";
    let file = ReleaseFile {
        name: "airfoil-spline-fitter-9.9.9-windows-x64.msi".into(),
        url: "https://github.com/marc-frank/airfoil-spline-fitter/releases/download/v9.9.9/airfoil-spline-fitter-9.9.9-windows-x64.msi".into(),
        size: 4_700_000,
        kind: Kind::Msi,
    };
    let release = Release { version: "9.9.9".into(), notes: notes.into(), file: Some(file) };
    h.state_mut().updates.latest = Some(release.clone());
    h.run_steps(3);
    // At the right end of the bar, left of the version, on the line of the menus.
    let (button, help) = (h.get_by_label("Update to 9.9.9").rect(), h.get_by_label("Help").rect());
    let version = h.get_by_label(format!("v{}", spline_fitter::VERSION).as_str()).rect();
    assert!(button.right() <= version.left() && version.left() - button.right() < 12.0 && button.left() > help.right(), "{button:?} {version:?}");
    assert!((button.center().y - help.center().y).abs() < 1.0, "{button:?} {help:?}");
    shot(&mut h, "u_menu_bar");

    h.get_by_label("Update to 9.9.9").click();
    h.run_steps(3);
    assert!(matches!(h.state().dialog, Some(Dialog::Update(_))));
    let said = format!("Airfoil Spline Fitter 9.9.9 is available. This is {}.", spline_fitter::VERSION);
    assert!(h.query_by_label(&said).is_some());
    // The notes as a document: paragraphs, a table, list items.
    for text in ["The second release.", "Your computer", "Sections can be Bézier curves."] {
        assert!(h.query_by_label_contains(text).is_some(), "{text}");
    }
    // An installer is downloaded and run.
    assert!(h.query_by_label("Download and install").is_some());
    shot(&mut h, "u_update_dark");
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), None);
    h.run_steps(2);
    shot(&mut h, "u_update_light");
    h.get_by_label("Later").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert!(h.query_by_label("Update to 9.9.9").is_some(), "still offered");

    // A release without a file for this copy sends to its page.
    h.state_mut().updates.latest = Some(Release { file: None, ..release });
    h.get_by_label("Update to 9.9.9").click();
    h.run_steps(3);
    assert!(h.query_by_label("Open the release page").is_some());
    h.get_by_label("Later").click();
    h.run_steps(3);

    // Help > Check when the app starts is kept between sessions.
    h.state_mut().set_update_check(false);
    assert!(!h.state().store.bool("updates/on_start", true));
    h.state_mut().set_update_check(true);
    assert!(h.state().store.bool("updates/on_start", false));
}

/// A project file whose run does not hold curves of its degree (a damaged
/// or edited file) fails to load and says which run; shown, such a run
/// would end the app. Any run counts, not the last alone.
#[test]
fn a_run_that_is_no_curve_fails_to_load() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    for count in [10, 12] {
        h.state_mut().settings.control_points.value.set(count);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    let dir = tempfile::tempdir().unwrap();
    let whole = dir.path().join("whole.asfproj");
    let mut project = h.state().projects.file.clone().unwrap();
    spline_fitter::project::save_project(&mut project, &whole).unwrap();
    let text = std::fs::read_to_string(&whole).unwrap();
    let damaged = |name: &str, edit: &dyn Fn(&mut serde_json::Value)| {
        let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
        edit(&mut json);
        let path = dir.path().join(name);
        std::fs::write(&path, json.to_string()).unwrap();
        let mut h = harness();
        h.state_mut().open_project(&path);
        h.run_steps(3);
        assert!(h.state().projects.file.is_none(), "{name}: not opened");
        h.state().status.clone()
    };
    // The first run a point short: its knots are for one more.
    let short = damaged("short.asfproj", &|json| {
        json["optimization_runs"][0]["section_control_points"][0].as_array_mut().unwrap().pop();
    });
    assert!(short.starts_with("Failed to load project: Run 1: section 1 is no curve of degree 5"), "{short}");
    // A knot vector missing.
    let fewer = damaged("fewer.asfproj", &|json| {
        json["optimization_runs"][1]["result"]["section_knots"].as_array_mut().unwrap().pop();
    });
    assert_eq!(fewer, "Failed to load project: Run 2: it has 2 sections of control points but not as many knot vectors");
    // No knots, and too few control points for the degree.
    let few = damaged("few.asfproj", &|json| {
        json["optimization_runs"][1]["result"]["section_knots"] = serde_json::Value::Null;
        json["optimization_runs"][1]["section_control_points"][0].as_array_mut().unwrap().truncate(3);
    });
    assert!(few.starts_with("Failed to load project: Run 2: "), "{few}");
    // The file as saved opens.
    let mut sound = harness();
    assert!(sound.state_mut().open_project(&whole));
    sound.run_steps(3);
    assert_eq!(sound.state().projects.runs().len(), 2);
}

/// Cancel ends a sweep also when it comes as a fit has just ended: the
/// fit is kept, and the next combination does not start.
#[test]
fn cancel_at_the_end_of_a_fit_ends_the_sweep() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.control_points.value.set(10);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(13);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    // The first fit starts with the next frame and ends on its own thread,
    // while no frame looks at it; then Cancel, before the window sees its end.
    h.run_steps(2);
    std::thread::sleep(Duration::from_secs(4));
    h.state().running.as_ref().expect("the sweep runs").cancel();
    finish(&mut h);
    let app = h.state();
    assert_eq!(app.projects.runs().len(), 1, "the fit that had ended is kept, no other started");
    assert!(app.status.starts_with("Sweep cancelled"), "{}", app.status);
}

/// A dialog is modal also where it is drawn inside the main window (the
/// browser, and here): shortcuts and dropped files do not reach the window
/// behind it, and a project read behind a fit does not take its place.
#[test]
fn nothing_happens_behind_a_dialog() {
    use crate::dialogs::Dialog;
    /// A file dropped on the window, by its path.
    #[derive(Debug)]
    struct Dropped(std::path::PathBuf);
    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let points = spline_fitter::bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(41);
    let lines: String = points.iter().map(|p| format!("{:.6} {:.6}\n", p.x, p.y)).collect();
    let dropped = dir.path().join("dropped.dat");
    std::fs::write(&dropped, format!("NACA 0012\n{lines}")).unwrap();

    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    let theme = Dialog::theme(h.state());
    h.state_mut().dialog = Some(theme);
    h.run_steps(3);
    // A shortcut: Ctrl+B would hide the sidebar, Ctrl+N open another dialog.
    key(&mut h, egui::Key::B, egui::Modifiers::COMMAND);
    key(&mut h, egui::Key::N, egui::Modifiers::COMMAND);
    assert!(h.state().sidebar_visible);
    assert!(matches!(h.state().dialog, Some(Dialog::Theme { .. })));
    // A file dropped on the window.
    h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(dropped.clone())));
    h.run_steps(3);
    assert_eq!(h.state().projects.airfoils().len(), 1, "the dropped file is not opened");
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "NACA 2412");
    // Closed, the window takes them again.
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().dialog.is_none());
    h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(dropped)));
    h.run_steps(3);
    assert_eq!(h.state().projects.airfoils().len(), 2);
    key(&mut h, egui::Key::B, egui::Modifiers::COMMAND);
    assert!(!h.state().sidebar_visible);

    // A project read while a fit was started behind its dialog does not
    // open: the fit's run belongs to the project that is open.
    h.state_mut().on_fit();
    finish(&mut h);
    let saved = dir.path().join("other.asfproj");
    let mut project = h.state().projects.file.clone().unwrap();
    spline_fitter::project::save_project(&mut project, &saved).unwrap();
    let mut behind = harness();
    behind.state_mut().new_naca_airfoil("4415", 41, true);
    behind.run_steps(2);
    behind.state_mut().file_slice = Duration::ZERO;
    // The fit draws every step, so it takes more frames than the reading
    // and still runs when the file is read, however busy the machine is.
    behind.state_mut().live_mode = crate::job::LiveMode::Detailed;
    assert!(behind.state_mut().open_project(&saved));
    assert!(matches!(behind.state().dialog, Some(Dialog::Opening(_))));
    behind.state_mut().on_fit();
    for _ in 0..200 {
        if behind.state().dialog.is_none() {
            break;
        }
        behind.step();
    }
    assert_eq!(behind.state().status, "Cancel the running fit to open a file");
    finish(&mut behind);
    let app = behind.state();
    assert_eq!(app.projects.airfoils().iter().map(|a| a.data.name.clone()).collect::<Vec<_>>(), ["NACA 4415"]);
    assert_eq!(app.projects.runs().len(), 1);
    assert_eq!(app.projects.airfoil_name(&app.projects.runs()[0].airfoil), "naca4415");
}

/// The headers of the two plots under the main one keep their choices
/// clear of their caption: where a plot is too narrow for both in one row,
/// as in a window of a 1366 wide screen, the choices take a row of their own.
#[test]
fn plot_headers_do_not_overlap_when_narrow() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    for width in [1500.0, 1366.0, 1280.0] {
        let mut h = harness();
        h.set_size(egui::vec2(width, 800.0));
        h.run_steps(4);
        let combos: Vec<egui::Rect> = ["Log scale", "X axis"].iter().map(|name| h.get_by_role_and_label(Role::ComboBox, name).rect()).collect();
        let tabs: Vec<egui::Rect> = ["Convergence", "Report", "Shape"].iter().map(|name| h.get_by_label(name).rect()).collect();
        for tab in &tabs {
            for combo in &combos {
                assert!(!tab.expand(2.0).intersects(*combo), "{width}: {tab:?} under {combo:?}");
            }
        }
        // The runs plot's two choices stay inside its block.
        let left = tabs[0].left();
        let runs: Vec<egui::Rect> = h.get_all_by_role(Role::ComboBox).map(|n| n.rect()).filter(|r| r.top() > combos[1].bottom() && r.right() <= combos[1].right() + 0.5 && r.left() >= left - 1.0).collect();
        assert_eq!(runs.len(), 2, "{width}: {runs:?}");
        // Within the plot's width, beside each other.
        assert!(runs[0].right() <= runs[1].left() || runs[1].right() <= runs[0].left(), "{width}: {runs:?}");
        for combo in &runs {
            assert!(combo.left() >= left - 1.0, "{width}: {combo:?} left of the plot");
        }
        if width == 1366.0 {
            shot(&mut h, "n_narrow_headers");
        }
    }
}

/// After a sweep the best fit is on screen, and it is the run that is
/// shown: what is saved of it takes that run's settings, not those of the
/// last step.
#[test]
fn a_sweep_ends_on_its_best_run() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        // More smoothing fits worse: the first step is the best.
        let smoothing = &mut h.state_mut().settings.smoothing;
        smoothing.value = 0.001;
        smoothing.toggle(true);
        smoothing.end = 0.5;
        smoothing.step = 0.249;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let app = h.state();
    assert!(app.status.starts_with("Sweep complete: 3 fits"), "{}", app.status);
    let runs = app.projects.runs();
    let deviations: Vec<f64> = runs.iter().map(|r| r.result.rms_deviation()).collect();
    assert!(deviations[0] < deviations[1] && deviations[1] < deviations[2], "{deviations:?}");
    let shown = app.projects.shown().expect("a run is shown");
    assert_eq!(shown.run_id, runs[0].run_id, "the best run, not the last step");
    assert_eq!(app.fit.as_ref(), Some(&shown.result));
    assert_eq!(shown.optimization_config.smoothing_weight, 0.001);
}

/// Kept comb settings outside what their fields take (a settings file of
/// another version, or edited) are brought inside when they are read.
#[test]
fn kept_comb_settings_are_within_their_fields() {
    let mut h = harness();
    for (density, height, want) in [(7, 0.5, (7, 0.5)), (1, -3.0, (5, 0.0)), (100_000, 1e9, (2000, 1000.0))] {
        let store = &mut h.state_mut().store;
        store.set_int("display/comb_density", density);
        store.set_float("display/comb_height", height);
        h.state_mut().load_display();
        let comb = h.state().main_plot.comb;
        assert_eq!((comb.density, comb.height), want);
    }
}

/// The New NACA airfoil dialog takes at most as many points a side as a
/// fitted airfoil is saved with, also from a kept setting.
#[test]
fn naca_points_have_an_end() {
    use crate::dialogs::Dialog;
    let mut h = harness();
    h.state_mut().store.set_int("naca_points", 999_999_999);
    let dialog = Dialog::naca(&h.state().store);
    assert!(matches!(dialog, Dialog::Naca { per_side: 100_000, .. }));
}

/// A click on the filter glyph opens the column's drop-down, and a click on
/// the glyph of the open drop-down closes it; another column's glyph opens
/// that column's.
#[test]
fn a_filter_glyph_closes_its_open_drop_down() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().on_fit();
    finish(&mut h);
    let glyph = |h: &Harness<'static, App>, k: usize| {
        let (_, section) = h.state().explorer.sections[k];
        egui::pos2(section.right() - 9.0, section.center().y)
    };
    let open = |h: &Harness<'static, App>| h.state().explorer.shaded.map(|(column, _)| column);
    let (first, second) = (h.state().explorer.sections[1].0, h.state().explorer.sections[2].0);
    let at = glyph(&h, 1);
    click_at(&mut h, at.x, at.y);
    // Away from the glyph, so that only an open drop-down shades it.
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(700.0, 300.0)));
    h.run_steps(2);
    assert_eq!(open(&h), Some(first));
    click_at(&mut h, at.x, at.y);
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(700.0, 300.0)));
    h.run_steps(2);
    assert_eq!(open(&h), None, "the second click closes it");
    // And a third opens it again; then another column's glyph opens that one.
    click_at(&mut h, at.x, at.y);
    let other = glyph(&h, 2);
    click_at(&mut h, other.x, other.y);
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(700.0, 300.0)));
    h.run_steps(2);
    assert_eq!(open(&h), Some(second));
}

/// A save the browser finishes in its own time: the project is saved, and
/// what waited for the save goes on, only if nothing changed since the text
/// that was written was made.
#[test]
fn a_save_finished_later_is_of_the_project_as_it_was() {
    use crate::actions::SavedLater;
    let made = || {
        let mut h = harness();
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
        assert!(h.state().projects.modified);
        h
    };
    let went_on: Box<dyn FnOnce(&mut App)> = Box::new(|app| app.set_status("Went on"));
    // Nothing changed: saved, and the action that waited goes on.
    let mut h = made();
    let stamp = h.state().projects.stamp;
    h.state_mut().saved_later = Some(SavedLater { stamp, then: Some(went_on) });
    h.state_mut().project_saved("fsa/1/saved.asfproj".into());
    assert!(!h.state().projects.modified && h.state().saved_later.is_none());
    assert_eq!(h.state().status, "Went on");
    assert_eq!(h.state().projects.path.as_deref(), Some(std::path::Path::new("fsa/1/saved.asfproj")));
    // A fit ended while the browser wrote: its run is not in the file, the
    // project stays unsaved and nothing goes on.
    let mut h = made();
    let stamp = h.state().projects.stamp;
    h.state_mut().saved_later = Some(SavedLater { stamp, then: Some(Box::new(|app| app.set_status("Went on"))) });
    h.state_mut().settings.control_points.value.set(12);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().project_saved("fsa/1/saved.asfproj".into());
    assert!(h.state().projects.modified, "the second run is not saved");
    assert_ne!(h.state().status, "Went on");
}

/// What the mistakes window's preview shows for `parsed`: of the whole
/// file first, then zoomed to each mistake in turn. Checks, for every
/// mistake, that the points it removes are in view with other points of the
/// outline around them, zoomed in where the mistake is small; and gives the
/// range shown of the whole file.
#[cfg(test)]
fn zoom_to_every_mistake(h: &mut Harness<'static, App>, parsed: spline_fitter::io::ParsedAirfoil, name: &str) -> egui_plot::PlotBounds {
    use crate::dialogs::{Dialog, ReadReport};
    let points = parsed.read_points.clone();
    let all = crate::plots::bounds_of(points.iter().map(|q| [q.x, q.y])).unwrap();
    let span = all.width().max(all.height());
    let list = parsed.cleanup.findings.clone();
    assert!(!list.is_empty(), "{name}: a file with mistakes");
    h.state_mut().dialog = Some(Dialog::ReadReport(ReadReport::new(parsed, name, name, name, "", "Opened", |p| p)));
    h.run_steps(2);
    let shown = |h: &Harness<'static, App>| match &h.state().dialog {
        Some(Dialog::ReadReport(r)) => r.view.shown.expect("a frame was drawn"),
        _ => panic!("the mistakes window"),
    };
    let toggle = |h: &mut Harness<'static, App>, i: usize| {
        if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
            r.toggle_selected(i);
        }
        h.run_steps(2);
    };
    let inside = |b: &egui_plot::PlotBounds, q: &spline_fitter::Vec2| q.x >= b.min()[0] && q.x <= b.max()[0] && q.y >= b.min()[1] && q.y <= b.max()[1];
    let whole = shown(h);
    assert!(points.iter().all(|q| inside(&whole, q)), "{name}: the whole file is in view");
    for (i, f) in list.iter().enumerate() {
        toggle(h, i);
        let zoomed = shown(h);
        let missing = f.removes.iter().filter(|&&k| !inside(&zoomed, &points[k])).count();
        assert_eq!(missing, 0, "{name} mistake {i} ({:?}): {missing} of its {} points are not in view", f.mistake, f.removes.len());
        let around = (0..points.len()).filter(|k| !f.removes.contains(k) && inside(&zoomed, &points[*k])).count();
        assert!(around > 0, "{name} mistake {i} ({:?}): no other point in view", f.mistake);
        // Zoomed in, where the mistake and the points beside it are close.
        let (first, last) = (f.removes[0], *f.removes.last().unwrap());
        let beside = first.checked_sub(1).into_iter().chain((last + 1 < points.len()).then_some(last + 1));
        let reach = beside.map(|k| (points[k] - points[first]).norm()).fold(0.0, f64::max);
        if f.removes.len() <= 3 && reach < 0.1 * span {
            assert!(zoomed.width() < 0.5 * span, "{name} mistake {i} ({:?}): shown {} wide of {span}", f.mistake, zoomed.width());
        }
        // Again: the whole file.
        toggle(h, i);
        let back = shown(h);
        assert!(points.iter().all(|q| inside(&back, q)), "{name} mistake {i}: back to the whole file");
    }
    h.state_mut().dialog = None;
    whole
}

/// The preview of the mistakes window draws the points as the file has
/// them (not scaled to a unit chord, moved or turned, as the loaded airfoil
/// is), and a click on a mistake zooms to it: the mistake is in view with
/// the outline around it, whatever the mistake and wherever the file's
/// airfoil lies.
#[test]
fn the_mistakes_preview_is_of_the_file_and_zooms_to_each_mistake() {
    use spline_fitter::io::{parse_airfoil_text, Mistake};
    let naca = spline_fitter::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
    // As files have them: a unit chord; a chord of 250 moved off the origin;
    // that turned by 12 degrees; and a small one far off.
    let (sin, cos) = 12f64.to_radians().sin_cos();
    type Place = Box<dyn Fn(f64, f64) -> (f64, f64)>;
    let places: Vec<(&str, Place)> = vec![
        ("unit", Box::new(|x, y| (x, y))),
        ("scaled and moved", Box::new(|x, y| (250.0 * x + 40.0, 250.0 * y - 15.0))),
        ("turned", Box::new(move |x, y| (250.0 * (x * cos - y * sin) + 40.0, 250.0 * (x * sin + y * cos) - 15.0))),
        ("small and far", Box::new(|x, y| (0.02 * x + 7.0, 0.02 * y + 3.0))),
    ];
    let le = naca.len() / 2;
    type Edit = Box<dyn Fn(&mut Vec<(f64, f64)>)>;
    let mistakes: Vec<(&str, Edit, fn(&Mistake) -> bool)> = vec![
        ("the leading edge twice", Box::new(move |v| v.insert(le, v[le])), |m| matches!(m, Mistake::Repeated { .. })),
        ("a point three times", Box::new(|v| { let q = v[8]; v.splice(8..8, [q, q]); }), |m| matches!(m, Mistake::Repeated { .. })),
        // At an end of the file its neighbours all lie to one side of it.
        ("the first point twice", Box::new(|v| v.insert(0, v[0])), |m| matches!(m, Mistake::Repeated { .. })),
        ("the last point twice", Box::new(|v| { let q = v[v.len() - 1]; v.push(q); }), |m| matches!(m, Mistake::Repeated { .. })),
        // In a file that starts at the nose, the points after it run down
        // and back from it: it stands at the corner of what the zoom takes in.
        ("the nose twice, the file starting there", Box::new(move |v| { v.rotate_left(le); v.insert(0, v[0]); }), |m| matches!(m, Mistake::Repeated { .. })),
        ("a mistyped point", Box::new(move |v| { let (a, b) = (v[le - 6], v[le + 6]); v[12] = (a.0 + (b.0 - a.0) * 0.5, b.1 + (b.1 - a.1) * 0.6); }), |m| *m == Mistake::Spike),
        ("a stray point after the trailing edge", Box::new(move |v| { let q = v[le]; v.push(q); }), |m| *m == Mistake::AfterTrailingEdge),
        ("the outline twice", Box::new(|v| { let again = v.clone(); v.extend(again); }), |m| matches!(m, Mistake::RepeatedOutline { .. })),
        ("several at once", Box::new(move |v| { v.insert(le, v[le]); let q = v[4]; v.insert(4, q); let stray = v[le + 1]; v.push(stray); }), |m| matches!(m, Mistake::Repeated { .. })),
    ];
    let mut h = harness();
    h.run_steps(2);
    for (place, to_file) in &places {
        for (what, edit, expected) in &mistakes {
            let mut points: Vec<(f64, f64)> = naca.iter().map(|q| to_file(q.x, q.y)).collect();
            edit(&mut points);
            let text: String = std::iter::once("made up\n".to_string()).chain(points.iter().map(|(x, y)| format!("{x:.6} {y:.6}\n"))).collect();
            let parsed = parse_airfoil_text(&text, Some("made_up")).unwrap();
            let name = format!("{what}, {place}");
            assert!(parsed.cleanup.findings.iter().any(|f| expected(&f.mistake)), "{name}: {:?}", parsed.cleanup.findings.iter().map(|f| f.mistake).collect::<Vec<_>>());
            // The points drawn and listed are the file's own.
            let file: Vec<(f64, f64)> = points.iter().map(|(x, y)| (format!("{x:.6}").parse().unwrap(), format!("{y:.6}").parse().unwrap())).collect();
            assert_eq!(parsed.read_points.iter().map(|q| (q.x, q.y)).collect::<Vec<_>>(), file, "{name}");
            for f in &parsed.cleanup.findings {
                assert_eq!((f.point.x, f.point.y), file[f.index], "{name}: the mistake's place as the file has it");
            }
            let whole = zoom_to_every_mistake(&mut h, parsed, &name);
            // In the file's coordinates: the range shown is where the file's
            // airfoil is, not a unit chord at the origin.
            let (x, y) = to_file(0.5, 0.0);
            assert!(whole.min()[0] < x && x < whole.max()[0] && whole.min()[1] < y && y < whole.max()[1], "{name}: {whole:?}");
        }
    }
    shot(&mut h, "m_mistakes_done");
}

/// The same for every file of a folder of airfoils that holds mistakes:
/// `SPLINE_FITTER_LIBRARY=<folder> cargo test -- --ignored every_mistake_of_a_library`.
#[test]
#[ignore = "reads a folder of airfoil files"]
fn the_zoom_shows_every_mistake_of_a_library() {
    let Some(dir) = std::env::var_os("SPLINE_FITTER_LIBRARY") else { panic!("SPLINE_FITTER_LIBRARY names no folder") };
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "dat")).collect();
    names.sort();
    let mut h = harness();
    h.run_steps(2);
    let (mut files, mut mistakes) = (0, 0);
    for path in names {
        let Ok(Some(parsed)) = spline_fitter::io::parse_airfoil_file(&path) else { continue };
        if parsed.cleanup.findings.is_empty() {
            continue;
        }
        files += 1;
        mistakes += parsed.cleanup.findings.len();
        zoom_to_every_mistake(&mut h, parsed, &path.file_name().unwrap().to_string_lossy());
    }
    println!("{files} files with mistakes, {mistakes} mistakes: each in view when zoomed to");
    assert!(files > 0);
}

/// The explorer has three tables behind tabs: the runs, the coordinates of
/// the airfoil on screen, and the control points of the fit on screen, a
/// table a section. The tables of points list them as text that can be
/// copied; the tab is kept between sessions.
#[test]
fn the_explorer_has_tables_of_the_points() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(3);
    assert_eq!(h.state().explorer.tab, 0);
    // The tabs stand under the project's line, left of each other.
    let tab = |h: &Harness<'static, App>, name: &str| {
        let panel = h.state().explorer.table_rect;
        h.get_all_by_label(name).map(|n| n.rect()).find(|r| r.left() >= panel.left() - 1.0 && r.bottom() < panel.top()).unwrap()
    };
    let (runs, coordinates, control) = (tab(&h, "Runs"), tab(&h, "Coordinates"), tab(&h, "Control points"));
    assert!(runs.right() < coordinates.left() && coordinates.right() < control.left(), "{runs:?} {coordinates:?} {control:?}");
    assert!((runs.center().y - control.center().y).abs() < 0.5);

    // Nothing loaded: each table says what will be there, and has no rows to copy.
    for (index, hint) in [(1, "Open or create an airfoil to see its coordinates"), (2, "Fit the airfoil to see the control points of its curve")] {
        let table = h.state_mut().point_table(index);
        assert_eq!((table.len(), table.hint, table.about.as_str()), (0, hint, ""));
    }
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    // A click on the tab shows the airfoil's coordinates, as it is loaded.
    // (The project's line has grown by the airfoil: the tabs stand lower.)
    let at = tab(&h, "Coordinates").center();
    click_at(&mut h, at.x, at.y);
    assert_eq!(h.state().explorer.tab, 1);
    let table = h.state_mut().point_table(1);
    let airfoil = h.state().airfoil.clone().unwrap();
    assert_eq!(table.heads, ["Point", "x", "y"]);
    assert_eq!((table.tables.len(), table.len()), (1, airfoil.coordinates.len()));
    let (title, rows) = &table.tables[0];
    assert_eq!((title, table.about.as_str()), (&None, "naca2412: 81 points"));
    // A value that is nothing at the decimals shown has no sign.
    assert_eq!(rows[0], ["1", "1.000000", "0.000000"]);
    let nose = airfoil.coordinates.len() / 2;
    assert_eq!(rows[nose], [(nose + 1).to_string(), "0.000000".into(), "0.000000".into()]);
    for (row, q) in rows.iter().zip(&airfoil.coordinates) {
        assert_eq!((row[1].parse::<f64>().unwrap(), row[2].parse::<f64>().unwrap()), (q.x, q.y), "the numbers of the airfoil");
    }
    // The rows in view are drawn, right under the band of heads.
    let first = h.get_by_label(rows[0].join(" ").as_str()).rect();
    let second = h.get_by_label(rows[1].join(" ").as_str()).rect();
    let table_top = h.state().explorer.table_rect.top();
    assert!((first.top() - table_top - 29.0).abs() < 1.0, "{first:?} in a table from {table_top}");
    assert!((second.top() - first.bottom()).abs() < 0.5);
    assert!(h.query_by_label("Filter all columns").is_none() && h.query_by_label("Load settings").is_none(), "what is the runs' is with the runs");
    shot(&mut h, "e_coordinates");
    // As text: the heads, then a line a point, tab separated.
    let text = table.text();
    assert!(text.starts_with("Point\tx\ty\n1\t1.000000\t0.000000\n2\t"), "{}", &text[..60]);
    assert_eq!(text.lines().count(), 82);

    // The control points: none before a fit, then those of the fit on
    // screen, a table a section under its title.
    h.state_mut().set_explorer_tab(2);
    h.run_steps(2);
    assert_eq!(h.state_mut().point_table(2).len(), 0);
    h.state_mut().settings.control_points.value.set(10);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let table = h.state_mut().point_table(2);
    let fit = h.state().fit.clone().unwrap();
    assert_eq!(table.heads, ["Point", "x", "y"], "no column says the section again in every row");
    assert_eq!(table.about, "naca2412: degree 5, 2 × 10 control points");
    assert_eq!(table.tables.iter().map(|(title, rows)| (title.as_deref(), rows.len())).collect::<Vec<_>>(), [(Some("Section 1"), 10), (Some("Section 2"), 10)]);
    let (upper, lower) = (&table.tables[0].1, &table.tables[1].1);
    assert_eq!(upper[0], ["1", "1.000000000000", "0.000000000000"]);
    assert_eq!((upper[9][0].as_str(), lower[0][0].as_str()), ("10", "1"), "each section counts its own points");
    // A junction's point ends one section and begins the next.
    assert_eq!(upper[9][1..], lower[0][1..]);
    for (rows, points) in [upper, lower].into_iter().zip(&fit.section_control_points) {
        for (row, q) in rows.iter().zip(points) {
            assert!((row[1].parse::<f64>().unwrap() - q.x).abs() < 1e-12 && (row[2].parse::<f64>().unwrap() - q.y).abs() < 1e-12);
        }
    }
    // Drawn: the first title, its rows, then the second title and its rows.
    let (one, two) = (h.get_by_label("Section 1").rect(), h.get_by_label("Section 2").rect());
    let last_of_one = h.get_by_label(upper[9].join(" ").as_str()).rect();
    let first_of_two = h.get_by_label(lower[0].join(" ").as_str()).rect();
    assert!(one.bottom() <= last_of_one.top() && last_of_one.bottom() <= two.top() + 0.5 && two.bottom() <= first_of_two.top() + 0.5);
    // Copy is a glyph at the right end of the header row, over the table
    // it copies: not a worded button under it, and the table reaches down
    // to the panel's end.
    let (copy, panel, about) = (h.get_by_label("Copy").rect(), h.state().explorer.table_rect, h.get_by_label(table.about.as_str()).rect());
    assert!(copy.bottom() <= panel.top() + 0.5 && panel.top() - copy.bottom() < 8.0, "{copy:?} over {panel:?}");
    assert!((copy.right() - panel.right()).abs() < 1.0 && (copy.width() - 26.0).abs() < 0.5 && (copy.height() - 26.0).abs() < 0.5, "{copy:?}");
    assert!((about.center().y - copy.center().y).abs() < 1.5 && (about.left() - panel.left()).abs() < 1.0 && about.right() < copy.left(), "{about:?} {copy:?}");
    let status = h.get_by_label_contains("Completed").rect();
    assert!(status.top() - panel.bottom() < 24.0 && status.top() > panel.bottom(), "{panel:?} down to the status line at {status:?}");
    shot(&mut h, "e_control_points");
    // A click copies the table, and the glyph says so for a moment.
    h.get_by_label("Copy").click();
    h.step();
    let copied: Vec<String> = h
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(copied, [table.text()]);
    h.step();
    assert!(h.query_by_label("Copied").is_some() && h.query_by_label("Copy").is_none());
    assert_eq!(h.state().status, "Copied 20 control points");
    shot(&mut h, "e_copied");
    h.run_steps(12);
    assert!(h.query_by_label("Copy").is_some() && h.query_by_label("Copied").is_none(), "the glyph again");
    // As text: a table after the other, each under its title.
    let text = table.text();
    assert!(text.starts_with("Section 1\nPoint\tx\ty\n1\t1.000000000000\t0.000000000000\n"), "{}", &text[..70]);
    assert!(text.contains("\n\nSection 2\nPoint\tx\ty\n1\t"));
    assert_eq!(text.lines().count(), 2 * (2 + 10) + 1);
    // Another fit, another table.
    h.state_mut().settings.control_points.value.set(8);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state_mut().point_table(2).len(), 16);

    // The tab is kept, and the runs are where they were.
    assert_eq!(h.state().store.int("explorer/tab", 0), 2);
    h.state_mut().set_explorer_tab(0);
    h.run_steps(2);
    assert!(h.query_by_label("Load settings").is_some());
    assert_eq!(h.state().projects.runs().len(), 2);
}

/// Stepping through the runs with the arrow keys, or by clicking them,
/// leaves the table where it is scrolled to sideways: the run that becomes
/// current is brought into view along the runs only. Pivoted, where the
/// runs lie side by side, it is the settings that stay put.
#[test]
fn stepping_through_the_runs_does_not_move_the_table_sideways() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.control_points.value.set(8);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(40);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert!(h.state().projects.runs().len() > 30, "more runs than the table shows at once");
    let cell = h.query_all_by_label("1").map(|n| n.rect()).rfind(|r| r.min.x > 700.0 && r.min.x < 1010.0).expect("run 1 in the Run column");
    click_at(&mut h, cell.center().x, cell.center().y);
    // At several places sideways, also ones between whole pixels and
    // between two columns.
    for offset in [0.0, 37.0, 151.3, 260.5, 333.7] {
        h.state_mut().explorer.scroll_across_to(offset);
        h.run_steps(3);
        let across = h.state().explorer.scrolled_across;
        assert!((across - offset).abs() < 1.0, "scrolled to {offset}: {across}");
        let mut down = h.state().explorer.scrolled;
        for step in 0..40 {
            let back = step >= 28;
            key(&mut h, if back { egui::Key::ArrowUp } else { egui::Key::ArrowDown }, egui::Modifiers::NONE);
            h.run_steps(3);
            assert_eq!(h.state().explorer.scrolled_across, across, "step {step} at {offset}: the table moved sideways");
            down = down.max(h.state().explorer.scrolled);
        }
        assert!(down > 0.0, "the runs below came into view");
        key(&mut h, egui::Key::Home, egui::Modifiers::NONE);
        h.run_steps(3);
        assert_eq!(h.state().explorer.scrolled_across, across);
    }
    // Pivoted: the runs lie side by side, and the settings stay where they are.
    h.state_mut().explorer.pivot = true;
    h.run_steps(3);
    let settings = h.state().explorer.scrolled_across;
    let mut along = 0.0f32;
    for step in 0..30 {
        key(&mut h, egui::Key::ArrowRight, egui::Modifiers::NONE);
        h.run_steps(3);
        assert_eq!(h.state().explorer.scrolled_across, settings, "step {step}, pivoted: the settings moved");
        along = along.max(h.state().explorer.scrolled);
    }
    assert!(along > 0.0, "the runs further on came into view");
}

/// Values are copied out of the explorer's tables: a click selects a cell
/// of a table of points and a Shift-click a block of them, Ctrl+A all, and
/// Ctrl+C puts what is selected on the clipboard, tab separated. In the run
/// table Ctrl+C copies the selected runs under the heads of their columns.
#[test]
fn values_are_copied_from_the_tables() {
    use egui_kittest::kittest::Queryable;
    let copied = |h: &mut Harness<'static, App>| {
        h.input_mut().events.push(egui::Event::Copy);
        h.step();
        let texts: Vec<String> = h
            .output()
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .collect();
        h.run_steps(2);
        texts
    };
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    for count in [10, 12] {
        h.state_mut().settings.control_points.value.set(count);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
    }

    // The coordinates: a cell, then a block from it.
    h.state_mut().set_explorer_tab(1);
    h.run_steps(3);
    let table = h.state_mut().point_table(1);
    let rows = table.tables[0].1.clone();
    let row = |h: &Harness<'static, App>, k: usize| h.get_by_label(rows[k].join(" ").as_str()).rect();
    // Where the columns stand: the heads end where their numbers do.
    let left = h.state().explorer.table_rect.left();
    let (x_of_x, x_of_y) = (left + 90.0, left + 160.0);
    assert!(copied(&mut h).is_empty(), "nothing is selected yet");
    let third = row(&h, 2);
    click_at(&mut h, x_of_x, third.center().y);
    assert_eq!(copied(&mut h), [rows[2][1].clone()], "the x of the third point");
    assert_eq!(h.state().status, "Copied 1 value");
    let fifth = row(&h, 4);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    click_at(&mut h, x_of_y, fifth.center().y);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(1);
    let block = (2..=4).map(|k| format!("{}\t{}", rows[k][1], rows[k][2])).collect::<Vec<_>>().join("\n");
    assert_eq!(copied(&mut h), [block]);
    assert_eq!(h.state().status, "Copied 6 values");
    shot(&mut h, "e_cells_selected");
    // Beside the columns: the whole row.
    let right = h.state().explorer.table_rect.right() - 30.0;
    click_at(&mut h, right, third.center().y);
    assert_eq!(copied(&mut h), [rows[2].join("\t")]);
    // Ctrl+A: every cell.
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    let all = copied(&mut h);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].lines().count(), rows.len());
    assert_eq!(all[0].lines().next(), Some(rows[0].join("\t").as_str()));
    // A click elsewhere takes the keys from the table: Ctrl+C is not its.
    click_at(&mut h, 700.0, 300.0);
    assert!(copied(&mut h).is_empty());

    // The control points: a block across the two sections' tables leaves
    // the title between them out.
    h.state_mut().set_explorer_tab(2);
    h.run_steps(3);
    let table = h.state_mut().point_table(2);
    assert!(h.state().explorer.point_selection.is_none(), "other points, nothing selected");
    let (upper, lower) = (table.tables[0].1.clone(), table.tables[1].1.clone());
    let last = h.get_by_label(upper[upper.len() - 1].join(" ").as_str()).rect();
    let first = h.get_by_label(lower[0].join(" ").as_str()).rect();
    click_at(&mut h, left + 40.0, last.center().y);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    click_at(&mut h, right, first.center().y);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(1);
    assert_eq!(copied(&mut h), [format!("{}\n{}", upper[upper.len() - 1].join("\t"), lower[0].join("\t"))]);

    // The runs: the selected ones, under the heads of their columns.
    h.state_mut().set_explorer_tab(0);
    h.run_steps(3);
    let cell = h.query_all_by_label("1").map(|n| n.rect()).rfind(|r| r.min.x > 700.0 && r.min.x < 1010.0).expect("run 1 in the Run column");
    click_at(&mut h, cell.center().x, cell.center().y);
    let one = copied(&mut h);
    assert_eq!(one.len(), 1);
    let lines: Vec<&str> = one[0].lines().collect();
    assert_eq!(lines.len(), 2, "the heads and the run");
    assert!(lines[0].starts_with("Run\tAirfoil\tOptimizer\t") && lines[1].starts_with("1\tnaca2412\tVarPro LM\t"), "{lines:?}");
    assert_eq!(lines[0].split('\t').count(), lines[1].split('\t').count());
    assert_eq!(h.state().status, "Copied 1 run");
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::SHIFT);
    let two = copied(&mut h);
    assert_eq!(two[0].lines().count(), 3);
    assert_eq!(h.state().status, "Copied 2 runs");

    // A value of the info box, a readout and the status line are texts
    // that can be selected (a double-click takes a word) and copied.
    click_at(&mut h, cell.center().x, cell.center().y);
    let word = |h: &mut Harness<'static, App>, at: egui::Pos2| {
        double_click_at(h, at.x, at.y);
        h.run_steps(2);
        let texts = copied(h);
        // The click after leaves the selection.
        click_at(h, 700.0, 300.0);
        texts
    };
    let in_info = h.get_all_by_label("VarPro LM").map(|n| n.rect()).max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
    assert!(in_info.top() > h.state().explorer.table_rect.bottom(), "the info box's value, under the table");
    assert_eq!(word(&mut h, in_info.left_center() + egui::vec2(8.0, 0.0)), ["VarPro"]);
    // The readout of the result (in the side bar, at the left) and the
    // same value in the info box.
    let mut counts: Vec<egui::Rect> = h.get_all_by_label("2 × 10").map(|n| n.rect()).collect();
    counts.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert_eq!(counts.len(), 2, "{counts:?}");
    for at in counts {
        assert_eq!(word(&mut h, at.right_center() - egui::vec2(6.0, 0.0)), ["10"]);
    }
    let status = h.get_by_label("Copied 2 runs").rect();
    assert_eq!(word(&mut h, status.left_center() + egui::vec2(8.0, 0.0)), ["Copied"]);

    // The report's values, those of its table of junctions too.
    h.state_mut().on_report();
    h.run_steps(4);
    let junction = h.state().report_panel.as_ref().unwrap().report.junction_rows()[0].clone();
    // The table is under the rows: wheel the report down to it.
    let heading = h.get_all_by_label("Junctions").map(|n| n.rect()).next().expect("the table's heading");
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(heading.left() + 40.0, 740.0)));
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -40.0),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    let angle = h.get_all_by_label(junction[2].as_str()).map(|n| n.rect()).next().expect("the junction's tangent angle");
    assert!(angle.bottom() < 800.0, "in view: {angle:?}");
    let part = word(&mut h, angle.left_center() + egui::vec2(4.0, 0.0));
    assert!(part.len() == 1 && !part[0].is_empty() && junction[2].starts_with(part[0].as_str()), "{part:?} of {}", junction[2]);

    // The mistakes of a file: Ctrl+C copies the row shown in the preview.
    let mut points: Vec<(f64, f64)> = spline_fitter::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41).iter().map(|q| (q.x, q.y)).collect();
    points.insert(8, points[8]);
    let text: String = std::iter::once("made up\n".to_string()).chain(points.iter().map(|(x, y)| format!("{x:.6} {y:.6}\n"))).collect();
    let parsed = spline_fitter::io::parse_airfoil_text(&text, Some("made_up")).unwrap();
    let finding = parsed.cleanup.findings[0].clone();
    h.state_mut().dialog = Some(crate::dialogs::Dialog::ReadReport(crate::dialogs::ReadReport::new(parsed, "made_up", "made_up", "made_up", "", "Opened", |p| p)));
    h.run_steps(2);
    assert!(copied(&mut h).is_empty(), "no row is selected yet");
    if let Some(crate::dialogs::Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.toggle_selected(0);
    }
    h.run_steps(2);
    let row = copied(&mut h);
    assert_eq!(row.len(), 1);
    let cells: Vec<&str> = row[0].split('\t').collect();
    assert_eq!(cells.len(), 4, "{row:?}");
    assert_eq!((cells[0], cells[1].parse::<f64>().unwrap(), cells[2].parse::<f64>().unwrap()), (finding.line.unwrap().to_string().as_str(), finding.point.x, finding.point.y));
    assert_eq!(cells[3], finding.description());
}

/// The side bar's Open offers every kind of file the app opens (an
/// airfoil's coordinates, a project), and each kind opens by the way that
/// button takes; another kind of file is refused by name.
#[test]
fn the_side_bars_open_takes_every_file_the_app_opens() {
    use egui_kittest::kittest::Queryable;
    assert_eq!(crate::actions::OPENABLE, ["dat", "asfproj"]);
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness();
    h.run_steps(2);
    // Under the name of what is loaded the side bar says what Open takes.
    assert!(h.query_by_label("Open a .dat file or a project").is_some() && h.query_by_label("Open...").is_some());

    // An airfoil's coordinates.
    let naca = spline_fitter::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
    let text: String = std::iter::once("made up\n".to_string()).chain(naca.iter().map(|q| format!("{:.6} {:.6}\n", q.x, q.y))).collect();
    let dat = dir.path().join("made_up.dat");
    std::fs::write(&dat, text).unwrap();
    h.state_mut().open_path(&dat);
    h.run_steps(3);
    assert_eq!(h.state().airfoil.as_ref().unwrap().display_name(), "made_up");
    h.state_mut().on_fit();
    finish(&mut h);

    // A project: the one of this airfoil and its run, opened in a new window.
    let project_path = dir.path().join("made_up.asfproj");
    let mut project = h.state().projects.file.clone().unwrap();
    spline_fitter::project::save_project(&mut project, &project_path).unwrap();
    let mut again = harness();
    again.run_steps(2);
    again.state_mut().open_path(&project_path);
    finish(&mut again);
    assert_eq!(again.state().projects.runs().len(), 1);
    assert_eq!(again.state().airfoil.as_ref().unwrap().display_name(), "made_up");

    // Every kind offered opens; what is not offered is refused.
    for ext in crate::actions::OPENABLE {
        let path = dir.path().join(format!("made_up.{ext}"));
        assert!(path.is_file(), "{ext}: one of the two above");
    }
    let other = dir.path().join("made_up.txt");
    std::fs::write(&other, "1 0\n0 0\n1 0\n").unwrap();
    again.state_mut().open_path(&other);
    again.run_steps(2);
    assert_eq!(again.state().status, "Unsupported file type: .txt");
}

/// Presses a key with modifiers.
/// Alt and a menu's underlined letter opens the menu; an entry's letter
/// chooses it, a submenu's opens the submenu (Qt's access keys).
#[test]
fn menus_answer_their_access_keys() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(2);
    key(&mut h, egui::Key::V, egui::Modifiers::ALT);
    h.run_steps(2);
    shot(&mut h, "p_view_by_key");
    assert!(h.query_by_label("Theme...").is_some(), "Alt+V opens the View menu");
    key(&mut h, egui::Key::T, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(matches!(h.state().dialog, Some(Dialog::Theme { .. })), "T chooses Theme...");
    assert!(h.query_by_label("Theme...").is_none(), "the menu closed");
    h.state_mut().dialog = None;
    h.state_mut().store.set_recent_files(&["C:/airfoils/naca0012.dat".into()]);
    h.run_steps(2);
    key(&mut h, egui::Key::F, egui::Modifiers::ALT);
    h.run_steps(2);
    key(&mut h, egui::Key::R, egui::Modifiers::NONE);
    h.run_steps(4);
    shot(&mut h, "p_recent_by_key");
    assert!(h.query_by_label("1 naca0012.dat").is_some(), "R opens Open recent");
}

fn key(h: &mut Harness<'static, App>, key: egui::Key, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
    }
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(1);
}

/// Double-clicks at a point (both clicks in one frame: the harness renders
/// each frame, slower than a double-click allows).
fn double_click_at(h: &mut Harness<'static, App>, x: f32, y: f32) {
    let pos = egui::pos2(x, y);
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false, true, false] {
        h.input_mut().events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
    }
    h.run_steps(1);
}

/// Drags the pointer from one point to another.
fn drag(h: &mut Harness<'static, App>, from: egui::Pos2, to: egui::Pos2) {
    let button =
        |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.push(egui::Event::PointerMoved(from));
    h.run_steps(1);
    h.input_mut().events.push(button(from, true));
    h.run_steps(1);
    for k in 1..=5 {
        h.input_mut().events.push(egui::Event::PointerMoved(from + (to - from) * (k as f32 / 5.0)));
        h.run_steps(1);
    }
    h.input_mut().events.push(button(to, false));
    h.run_steps(2);
}

/// Undo groups, Ctrl+Z in a settings field, and double-clicking a panel's
/// edge (specification 19.2, 19.8).
#[test]
fn settings_and_panels_behave_as_in_python() {
    let mut h = harness();
    h.run_steps(3);
    // Applying a run right after an edit: the edit is a step of its own.
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().on_fit();
    finish(&mut h);
    let run = h.state().projects.runs()[0].clone();
    h.state_mut().settings.degree.value.set(4);
    h.run_steps(1);
    h.state_mut().apply_run_settings(&run);
    h.run_steps(2);
    assert_eq!(h.state().settings.degree.value.value, 5);
    h.state_mut().undo();
    h.run_steps(1);
    assert_eq!(h.state().settings.degree.value.value, 4, "the run's settings are one step");
    h.state_mut().undo();
    h.run_steps(1);
    assert_eq!(h.state().settings.degree.value.value, 5, "the edit is another");

    // Ctrl+Z with a settings field focused undoes the setting.
    h.state_mut().settings.control_points.value.set(30);
    h.run_steps(2);
    let current = h.state().settings.values();
    h.state_mut().history.commit(&current);
    click_at(&mut h, 200.0, 397.0);
    assert!(h.ctx.memory(|m| m.focused()).is_some(), "the control points field has the focus");
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().settings.control_points.value.value, 25);

    // Dragging the sidebar wider, then double-clicking its edge.
    let edge = h.state().sidebar_rect.right();
    drag(&mut h, egui::pos2(edge, 600.0), egui::pos2(edge + 80.0, 600.0));
    let wide = h.state().sidebar_rect.width();
    assert!(wide > crate::theme::size::SIDEBAR_WIDTH + 40.0, "{wide}");
    h.run_steps(2);
    // Kept for the next session once the mouse lets go.
    assert_eq!(h.state().store.float("panels/sidebar_width", 0.0) as f32, wide);
    let edge = h.state().sidebar_rect.right();
    double_click_at(&mut h, edge, 600.0);
    h.run_steps(4);
    let default = crate::theme::size::SIDEBAR_WIDTH + crate::theme::size::SPLITTER;
    assert_eq!(h.state().sidebar_rect.width(), default);
    assert_eq!(h.state().store.float("panels/sidebar_width", 0.0) as f32, default);

    // The comb settings stay open while the plot is used.
    egui_kittest::kittest::Queryable::get_by_label(&h, "Curvature comb settings").click();
    h.run_steps(3);
    let open = |h: &Harness<'static, App>| crate::dialogs::settings_open(&h.ctx, "comb_settings");
    assert!(open(&h));
    click_at(&mut h, 650.0, 300.0);
    assert!(open(&h), "a click in the plot leaves the comb settings open");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(!open(&h));
}

/// A second sweep shows the runs of the first beside its own (19.13).
#[test]
fn sweeps_show_the_whole_project_range() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    let sweep = |h: &mut Harness<'static, App>, from: usize, to: usize| {
        let app = h.state_mut();
        app.settings.control_points.value.set(from);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(to);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(h);
    };
    sweep(&mut h, 20, 21);
    sweep(&mut h, 24, 25);
    let xs: Vec<f64> = h.state().comparison.points.iter().map(|p| p[0]).collect();
    assert_eq!(xs, [20.0, 21.0, 24.0, 25.0]);

    // A click on a run gives the table the arrow keys, as in Qt.
    use egui_kittest::kittest::Queryable;
    let ppp = h.ctx.pixels_per_point();
    let cell = h.query_all_by_label("1").map(|n| n.rect()).rfind(|r| r.min.x > 700.0 * ppp && r.min.x < 1010.0 * ppp);
    let cell = cell.expect("run 1 in the Run column");
    click_at(&mut h, cell.center().x / ppp, cell.center().y / ppp);
    // In the order shown.
    let ids: Vec<String> = h.state().visible_rows().into_iter().map(|(id, _)| id).collect();
    let selected = |h: &Harness<'static, App>| h.state().projects.selected.iter().cloned().collect::<Vec<_>>();
    assert_eq!(selected(&h), [ids[0].clone()]);
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::NONE);
    assert_eq!(selected(&h), [ids[1].clone()]);
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::SHIFT);
    let mut two = vec![ids[1].clone(), ids[2].clone()];
    two.sort();
    assert_eq!(selected(&h), two);
    key(&mut h, egui::Key::End, egui::Modifiers::COMMAND);
    assert_eq!(selected(&h), two, "Ctrl moves without selecting");
    key(&mut h, egui::Key::Space, egui::Modifiers::COMMAND);
    assert_eq!(selected(&h).len(), 3);
    key(&mut h, egui::Key::ArrowUp, egui::Modifiers::NONE);
    assert_eq!(selected(&h), [ids[2].clone()]);
    // Pivoted, the runs are columns: Left and Right move.
    h.state_mut().explorer.pivot = true;
    h.run_steps(2);
    key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
    assert_eq!(selected(&h), [ids[1].clone()]);
    key(&mut h, egui::Key::Home, egui::Modifiers::NONE);
    assert_eq!(selected(&h), [ids[0].clone()]);
}

/// Zoomed into a few millionths, the plot draws as quickly as zoomed out:
/// the dashed control polygon is only cut into dashes where it is seen.
#[test]
fn deep_zoom_draws_quickly() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().settings.optimizer = OptimizerType::DirectLsq;
    h.state_mut().main_plot.deviation_on = true;
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let center = h.state().airfoil.as_ref().unwrap().coordinates[20];
    let bounds = egui_plot::PlotBounds::from_min_max([center.x - 2e-6, center.y - 1e-6], [center.x + 2e-6, center.y + 1e-6]);
    h.state_mut().main_plot.view.fit(Some(bounds));
    let start = std::time::Instant::now();
    h.run_steps(3);
    shot(&mut h, "z_deep_zoom");
    assert!(start.elapsed().as_secs_f64() < 2.0, "three frames took {:?}", start.elapsed());
}

/// A dialog gives its first control the focus with its text selected, so
/// typing replaces it; Enter presses the default button, Tab moves the
/// focus on and a focused push button becomes the default.
#[test]
fn dialogs_focus_their_first_control() {
    use crate::dialogs::Dialog;
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().dialog = Some(Dialog::naca(&h.state().store));
    h.run_steps(4);
    h.input_mut().events.push(egui::Event::Text("0012".into()));
    h.run_steps(2);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "Enter pressed Create");
    assert_eq!(h.state().airfoil.as_ref().map(|a| a.name.clone()), Some("NACA 0012".into()));
    // In Theme, Tab past the segments and the slider reaches Neutral, which
    // Enter then presses (Close is no longer the default).
    h.state_mut().dialog = Some(Dialog::theme(h.state()));
    h.run_steps(4);
    h.state_mut().temperature = 40;
    for _ in 0..4 {
        key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
    }
    shot(&mut h, "d_theme_neutral_focused");
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().temperature, 0, "Enter pressed the focused Neutral");
    assert!(h.state().dialog.is_some(), "and not Close");
}

#[test]
fn the_column_order_is_kept_by_name() {
    use crate::explorer::ExplorerState;
    let default = ExplorerState::default().column_names();
    assert!(default.starts_with("Run,Airfoil,Optimizer,Goal,"), "{default}");
    assert_eq!(ExplorerState::with_column_names("").column_names(), default);
    // Named columns in their order, unknown and repeated names skipped.
    let state = ExplorerState::with_column_names("Max deviation,Control points,Gone,Max deviation,Run");
    let names = state.column_names();
    let at = |name: &str| names.split(',').position(|n| n == name).unwrap();
    assert!(at("Max deviation") < at("Control points") && at("Control points") < at("Run"), "{names}");
    assert_eq!(names.split(',').count(), default.split(',').count());
    assert_eq!(ExplorerState::with_column_names(&names).column_names(), names);
    // An order stored before a column existed: the new column stands after
    // the one it usually follows, wherever that was moved to.
    let before = default.replace("Run,Airfoil,", "") + ",Run";
    let names = ExplorerState::with_column_names(&before).column_names();
    assert!(names.starts_with("Optimizer,Goal,") && names.ends_with(",Date,Run,Airfoil"), "{names}");
}

/// The run table pages with its scroll bar, and a click on a point of the
/// runs plot brings that run's row into view.
#[test]
fn the_run_table_pages_and_follows_the_runs_plot() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.optimizer = OptimizerType::DirectLsq;
        app.settings.control_points.value.set(10);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(45);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().refresh_comparison();
    h.run_steps(2);
    use egui_kittest::kittest::Queryable;
    let ppp = h.ctx.pixels_per_point();
    // A run's number in the Run column (the left of the box).
    let in_run_column = |h: &Harness<'static, App>, number: &str| h.query_all_by_label(number).any(|n| n.rect().min.x < 1010.0 * ppp);
    // The rows' scroll bar is at the box's edge: clicking its track below
    // the handle pages down to the last runs.
    let runs = h.state().projects.runs().len().to_string();
    assert!(!in_run_column(&h, &runs), "the last run is out of view");
    let track = h.state().explorer.table_rect;
    for _ in 0..3 {
        click_at(&mut h, track.right() - 6.0, track.bottom() - 40.0);
    }
    assert!(in_run_column(&h, &runs), "paged down to the last run");
    // The fewest control points, run 1, is now out of view; a click on its
    // point brings it back.
    assert!(!in_run_column(&h, "1"), "run 1 is out of view");
    assert_eq!(h.state().comparison.points[0][0], 10.0);
    h.state_mut().click_plotted_run(0);
    h.run_steps(3);
    assert!(in_run_column(&h, "1"), "run 1 brought into view");
}

/// A search that misses its tolerance says what stopped it, not that the
/// solver did not converge.
#[test]
fn a_missed_tolerance_is_not_a_solver_failure() {
    let mut h = harness();
    // Few points: the search reaches as many control points as they allow.
    h.state_mut().new_naca_airfoil("2412", 12, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-9;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let status = &h.state().status;
    assert!(status.starts_with("Completed (VarPro LM): "), "{status}");
    assert!(status.contains(" | Tolerance not reached: "), "{status}");
    assert!(status.contains(" control points are as many as the points of a section allow; the closest fit, "), "{status}");
    assert!(!status.contains("did not converge"), "{status}");
    // The readout's report knows the tolerance it missed (drawn in warn).
    let report = h.state().fit.as_ref().unwrap().report.clone().unwrap();
    assert!(report.tolerance == Some(1e-9) && report.max_deviation > 1e-9);
    shot(&mut h, "m_missed_tolerance");
}

/// The Curvature points toggle marks on the curve the extrema the fit
/// report counts and the inflections, and is kept with the other display
/// choices. A symmetric airfoil bends one way only; a strongly cambered
/// one inflects where its lower surface turns concave.
#[test]
fn the_curvature_points_are_marked() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert!(h.state().main_plot.extrema.is_empty(), "off by default");
    h.get_by_label("Curvature points").click();
    h.run_steps(3);
    let app = h.state();
    let count = app.fit.as_ref().unwrap().report.as_ref().unwrap().fairness.as_ref().unwrap().curvature_extrema;
    assert!(count > 0);
    assert_eq!(app.main_plot.extrema.len(), count);
    assert!(app.main_plot.inflections.is_empty(), "{:?}", app.main_plot.inflections);
    assert!(app.store.bool("display/extrema", false));

    // A fresh window: replacing the fitted airfoil would ask first.
    let mut h = harness();
    h.state_mut().main_plot.show_extrema = true;
    h.state_mut().new_naca_airfoil("6412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    // NACA 6412's lower surface turns concave near 20 % chord and stays so.
    let inflections = &h.state().main_plot.inflections;
    assert_eq!(inflections.len(), 1, "{inflections:?}");
    let (_, q) = inflections[0];
    assert!((q.x - 0.2).abs() < 0.03 && q.y < 0.0, "{q:?}");
    shot(&mut h, "x_curvature_points");
}

/// Zoomed with the wheel, a plot stops following its data; the autoscale
/// button in its lower left corner, or a double-click, shows the data again.
#[test]
fn plots_autoscale() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let centre = egui::pos2(880.0, 380.0);
    let zoom = |h: &mut Harness<'static, App>| {
        h.input_mut().events.push(egui::Event::PointerMoved(centre));
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 3.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(30);
    };
    zoom(&mut h);
    assert!(!h.state().main_plot.view.follow, "zoomed");
    shot(&mut h, "z_autoscale_button");
    // The button, in the plot's lower left corner.
    let button = h.state().main_plot.view.autoscale_at.expect("an autoscale button");
    click_at(&mut h, button.x, button.y);
    h.run_steps(2);
    assert!(h.state().main_plot.view.follow, "the button autoscales");
    // A double-click does the same.
    zoom(&mut h);
    assert!(!h.state().main_plot.view.follow);
    double_click_at(&mut h, centre.x, centre.y);
    h.run_steps(2);
    assert!(h.state().main_plot.view.follow, "a double-click autoscales");
}

/// The tolerance can limit the RMS deviation instead of the largest: the
/// sidebar names the field for it, and the search, its folder and the
/// readout follow.
#[test]
fn the_target_can_be_the_rms_deviation() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 2e-5;
    }
    h.run_steps(2);
    assert!(h.query_by_label("Max deviation").is_some());
    h.get_by_label("RMS deviation").click();
    h.run_steps(2);
    assert_eq!(h.state().settings.tolerance_metric, ToleranceMetric::RmsDeviation);
    shot(&mut h, "t_rms_target");
    h.state_mut().on_fit();
    finish(&mut h);
    let app = h.state();
    let search = &app.projects.searches()[0];
    assert_eq!(search.optimization_config.tolerance_metric, ToleranceMetric::RmsDeviation);
    assert!(search.met, "{}", search.message);
    let report = app.fit.as_ref().unwrap().report.clone().unwrap();
    assert!(report.tolerance_metric == ToleranceMetric::RmsDeviation && report.rms_deviation <= 2e-5);
    let rows = app.visible_rows();
    let target = crate::runs::COLUMNS.iter().position(|c| c.name == "Target").unwrap();
    assert_eq!(rows[0].1[target].1, "RMS deviation");
    // Kept with the other sidebar settings.
    assert_eq!(app.store.value("sidebar").unwrap()["tolerance_metric"], "rms_deviation");
}

/// Ctrl+Enter fits, with the value still being typed into a field; Esc
/// cancels the running fit.
#[test]
fn ctrl_enter_fits_with_the_typed_value_and_esc_cancels() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-4;
    }
    h.run_steps(2);
    // Into the Max deviation field (below Target), a new value typed and not yet committed.
    click_at(&mut h, 220.0, 240.0);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    h.input_mut().events.push(egui::Event::Text("1e-7".into()));
    h.run_steps(1);
    assert_eq!(h.state().settings.tolerance, 1e-4, "still being typed");
    key(&mut h, egui::Key::Enter, egui::Modifiers::COMMAND);
    assert!(h.state().fitting(), "{}", h.state().status);
    assert_eq!(h.state().settings.tolerance, 1e-7);
    let fitting_with = match &h.state().running {
        Some(crate::fitting::Running::Fit(job)) => job.options.tolerance,
        _ => None,
    };
    assert_eq!(fitting_with, Some(1e-7));
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    finish(&mut h);
    assert!(h.state().status.starts_with("Cancelled: "), "{}", h.state().status);
}

/// The wheel over a number field steps its value as the arrows do, without
/// focusing it first, one step per notch.
#[test]
fn the_wheel_steps_a_number_field() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-4;
    }
    h.run_steps(2);
    let wheel = |h: &mut Harness<'static, App>, notches: f32| {
        // Over the Max deviation field (below Target), not clicked.
        h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(220.0, 240.0)));
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, notches),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(2);
    };
    wheel(&mut h, 1.0);
    assert_eq!(h.state().settings.tolerance, 2e-4, "one notch up: one step of the 1-2-5 ladder");
    wheel(&mut h, -2.0);
    assert_eq!(h.state().settings.tolerance, 5e-5, "two notches down: two steps");
}

/// The sidebar hides to a rail and comes back, as the explorer does.
#[test]
fn the_sidebar_hides_to_a_rail() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    let shown = |h: &Harness<'static, App>| h.state().sidebar_visible && h.state().sidebar_rect.width() > 200.0;
    assert!(shown(&h));
    shot(&mut h, "s1_sidebar_shown");
    key(&mut h, egui::Key::B, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert!(!h.state().sidebar_visible && h.state().sidebar_rect == egui::Rect::NOTHING);
    shot(&mut h, "s2_sidebar_rail");
    // The rail's button, at the window's left edge under the menu bar.
    click_at(&mut h, 16.0, 46.0);
    h.run_steps(2);
    assert!(shown(&h), "the rail button shows it again");
    // Its own hide button, on the Data caption line at the right.
    let right = h.state().sidebar_rect.right();
    click_at(&mut h, right - 12.0 - 12.0, 46.0);
    h.run_steps(2);
    assert!(!h.state().sidebar_visible, "the Data caption's button hides it");
}

/// Pivot is an icon toggle at the right of the filter row, kept between
/// sessions as the theme is.
#[test]
fn pivot_is_an_icon_toggle_that_is_kept() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    assert!(!h.state().explorer.pivot);
    // The square button at the right end of the filter row, above the table.
    let table = h.state().explorer.table_rect;
    let (x, y) = (table.right() - 13.0, table.top() - 20.0);
    click_at(&mut h, x, y);
    h.run_steps(2);
    assert!(h.state().explorer.pivot);
    assert!(h.state().store.bool("explorer/pivot", false));
    click_at(&mut h, x, y);
    h.run_steps(2);
    assert!(!h.state().explorer.pivot && !h.state().store.bool("explorer/pivot", true));
}

/// Unsaved runs, replacing a file and deleting runs ask in the app's own
/// dialog, and its answer finishes the action that asked.
#[test]
fn questions_are_dialogs_of_the_app() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert!(h.state().projects.modified);
    // A new project would lose the unsaved run: asked first.
    h.state_mut().on_new_project();
    h.run_steps(3);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::Confirm(_))));
    shot(&mut h, "q_unsaved_runs");
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "NACA 2412", "nothing changed yet");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, "Cancelled: the project stays open");
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "NACA 2412");
    // Don't save goes on to the new project.
    h.state_mut().on_new_project();
    h.run_steps(3);
    h.get_by_label("Don't save").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, "New project");
    assert!(h.state().airfoil.is_none() && h.state().fit.is_none());
    assert!(h.state().projects.file.is_none(), "the old project is gone");
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "NACA 0012");
    // Deleting runs asks too; Delete deletes.
    h.state_mut().on_fit();
    finish(&mut h);
    let id = h.state().projects.runs()[0].run_id.clone();
    h.state_mut().select_run(&id);
    h.state_mut().confirm_delete_runs();
    h.run_steps(3);
    shot(&mut h, "q_delete_runs");
    assert_eq!(h.state().projects.runs().len(), 1, "asked first");
    // The dialog's button, drawn after the explorer's Delete button.
    h.get_all_by_label("Delete").last().unwrap().click();
    h.run_steps(3);
    assert!(h.state().projects.runs().is_empty());
    // Replacing a file: Enter answers Cancel, as Qt's question defaulted to No.
    h.state_mut().dialog = Some(crate::dialogs::Dialog::Confirm(crate::dialogs::Confirm {
        title: "Save project as".into(),
        message: "x.asfproj already exists. Replace it?".into(),
        accept: "Replace".into(),
        other: None,
        save_first: false,
        default_accept: false,
        cancelled: "Save cancelled.".into(),
        then: Box::new(|app: &mut App| app.set_status("Replaced")),
    }));
    h.run_steps(6);
    shot(&mut h, "q_replace");
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, "Save cancelled.");
}

/// The plot toggles, the live preview, the convergence axes and the runs
/// plot's columns are written when they change and read on the next start.
#[test]
fn display_choices_are_kept() {
    let mut h = harness();
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.main_plot.show_knots = true;
        app.main_plot.deviation_on = true;
        app.main_plot.deviation_scale = 20.0;
        app.live_mode = crate::job::LiveMode::Detailed;
        app.loss.log_mode = 3;
        app.explorer.y_column = crate::runs::COLUMNS.iter().position(|c| c.name == "Max deviation").unwrap();
    }
    h.run_steps(2);
    let store = &h.state().store;
    assert!(store.bool("display/knots", false) && store.bool("display/deviation", false));
    assert_eq!(store.float("display/deviation_scale", 0.0), 20.0);
    assert_eq!((store.int("display/live", 0), store.int("display/loss_log", 0)), (2, 3));
    assert_eq!(store.string("display/runs_y", ""), "Max deviation");
    // The next start reads them.
    {
        let app = h.state_mut();
        app.main_plot.show_knots = false;
        app.live_mode = crate::job::LiveMode::Minimal;
        app.explorer.y_column = 0;
        app.load_display();
        assert!(app.main_plot.show_knots && app.live_mode == crate::job::LiveMode::Detailed);
        assert_eq!(crate::runs::COLUMNS[app.explorer.y_column].name, "Max deviation");
    }
}

/// The sidebar settings are written to the settings file as they change
/// (without the sweeps) and read back at the next start.
#[test]
fn sidebar_settings_are_kept() {
    let mut h = harness();
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.smoothing.value = 1e-7;
        app.settings.control_points.value.set(6);
        app.settings.smoothing.toggle(true);
    }
    h.run_steps(2);
    let kept = h.state().store.value("sidebar").cloned().expect("written");
    assert_eq!(kept["smoothing"], 1e-7);
    assert_eq!((kept["tolerance_goal"].as_bool(), kept["control_points"].as_u64()), (Some(true), Some(6)));
    let defaults = crate::settings::Settings::default();
    let mut next = defaults.clone();
    next.restore(&crate::settings::Values::from_json(&kept, &defaults.values()));
    assert!(next.tolerance_mode() && next.smoothing.value == 1e-7 && next.control_points.value.value == 6);
    assert!(!next.sweeping());
}

/// A failure's status is drawn in the error colour until the next message.
#[test]
fn failures_show_in_the_status_bar_in_the_error_colour() {
    let mut h = harness();
    h.run_steps(2);
    // Saving with nothing to save is a plain message.
    h.state_mut().on_fit();
    h.run_steps(2);
    assert_eq!(h.state().status, "Load an airfoil first.");
    assert!(!h.state().status_failed);
    h.state_mut().open_path(std::path::Path::new("Z:/no/such/airfoil.dat"));
    h.run_steps(2);
    assert!(h.state().status.starts_with("File not found: "), "{}", h.state().status);
    assert!(h.state().status_failed);
    shot(&mut h, "f_failed_status");
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    assert!(!h.state().status_failed, "the next message is plain again");
}

/// The tolerance line comes from the data and the sidebar: it shows as soon
/// as the goal is a tolerance, before any fit, stays put while fitting, and
/// is the tolerance times the deviation scale out from every data point.
#[test]
fn the_tolerance_line_is_drawn_from_the_data() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    assert!(h.state().main_plot.tolerance_line.is_empty(), "no tolerance goal yet");
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-4;
    }
    h.run_steps(2);
    let before = h.state().main_plot.tolerance_line.clone();
    let data = h.state().airfoil.as_ref().unwrap().coordinates.clone();
    assert_eq!(before.len(), data.len());
    let scale = h.state().main_plot.deviation_scale;
    for (q, on_line) in data.iter().zip(&before) {
        assert!(((on_line - q).norm() - scale * 1e-4).abs() < 1e-12);
    }
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().main_plot.tolerance_line, before, "the fit does not move it");
    h.state_mut().settings.tolerance_goal = false;
    h.run_steps(2);
    assert!(h.state().main_plot.tolerance_line.is_empty());
}

/// Mistakes the reader finds in a file are shown before the airfoil loads,
/// with a check box each (all checked) and a preview: Load (Enter) makes
/// the checked corrections, Cancel (Escape) loads nothing.
#[test]
fn file_mistakes_are_reported_before_loading() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    // The leading edge written twice (line 8) and a stray `0 0` after the
    // closing trailing edge (line 14).
    let text = "t\n1 0\n0.75 0.03\n0.5 0.05\n0.25 0.055\n0.1 0.04\n0 0\n0 0\n0.1 -0.04\n0.25 -0.055\n0.5 -0.05\n0.75 -0.03\n1 0\n0 0\n";
    let lines = |h: &Harness<'static, App>| match &h.state().dialog {
        Some(Dialog::ReadReport(r)) => Some(r.findings().iter().map(|f| f.line).collect::<Vec<_>>()),
        _ => None,
    };
    let loaded = |h: &Harness<'static, App>| h.state().airfoil.as_ref().map(|a| a.coordinates.len());
    let mut h = harness();
    h.state_mut().paste_text(text);
    h.run_steps(4);
    assert_eq!(lines(&h), Some(vec![Some(8), Some(14)]));
    assert_eq!(loaded(&h), None, "nothing is loaded before the answer");
    shot(&mut h, "r_file_mistakes");
    // A row zooms the preview to its mistake, and back.
    if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.toggle_selected(1);
        assert!(!r.view.follow);
    }
    h.run_steps(4);
    shot(&mut h, "r_file_mistakes_zoomed");
    if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.toggle_selected(1);
        assert!(r.selected.is_none() && r.view.follow);
    }
    h.run_steps(2);
    // Enter: all corrections.
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(loaded(&h), Some(11));
    assert!(h.state().status.starts_with("Pasted corrected: t (11 points"), "{}", h.state().status);
    // One correction unchecked: the stray point stays.
    h.state_mut().paste_text(text);
    h.run_steps(4);
    if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.accept[1] = false;
    }
    h.run_steps(3);
    shot(&mut h, "r_file_mistakes_one");
    h.get_by_label("Load").click();
    h.run_steps(3);
    assert_eq!(loaded(&h), Some(12));
    assert!(h.state().status.starts_with("Pasted with 1 of 2 corrections: t (12 points"), "{}", h.state().status);
    // None checked: the points as read.
    h.state_mut().paste_text(text);
    h.run_steps(4);
    if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.accept = vec![false, false];
    }
    h.get_by_label("Load").click();
    h.run_steps(3);
    assert_eq!(loaded(&h), Some(13));
    assert!(h.state().status.starts_with("Pasted as read: t (13 points"), "{}", h.state().status);
    // Escape cancels: the airfoil stays as it was.
    h.state_mut().paste_text(text);
    h.run_steps(4);
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(loaded(&h), Some(13));
    assert_eq!(h.state().status, "Cancelled: the airfoil was not loaded");
    // A file without mistakes loads at once.
    h.state_mut().paste_text("t\n1 0\n0.5 0.05\n0 0\n0.5 -0.05\n1 0\n");
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(loaded(&h), Some(5));
}

/// Corners the points show are joined with G0 by the fit, whatever the
/// Sections and Continuity settings, which stay as they are; the Corners
/// row says where they are. Switched off, only the settings cut the
/// outline. A NACA outline has none.
#[test]
fn a_junction_on_a_corner_is_joined_with_g0() {
    use egui_kittest::kittest::Queryable;
    // How far the fitted curve turns at each junction, in degrees.
    fn breaks(app: &App) -> Vec<f64> {
        let sections = &app.fit.as_ref().unwrap().section_control_points;
        sections
            .windows(2)
            .map(|w| {
                let (u, v) = (w[0][w[0].len() - 1] - w[0][w[0].len() - 2], w[1][1] - w[1][0]);
                (u.x * v.y - u.y * v.x).atan2(u.dot(&v)).abs().to_degrees()
            })
            .collect()
    }
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    assert!(h.state().settings.corners, "joined unless switched off");
    const SHARP: &str = "At the leading edge";
    assert!(h.query_by_label(SHARP).is_none(), "a NACA nose is round");
    // A wedge: straight sides meeting at a point, finely sampled.
    let xs: Vec<f64> = (0..=200).map(|i| 1.0 - i as f64 * 0.005).collect();
    let half = |x: f64| 0.1 * x.min(1.0 - x) + 0.02 * x;
    let outline = |name: &str, lower: &dyn Fn(f64) -> f64| {
        let upper = xs.iter().map(|&x| format!("{x} {}\n", half(x)));
        let under = xs.iter().rev().skip(1).map(|&x| format!("{x} {}\n", lower(x)));
        format!("{name}\n{}", upper.chain(under).collect::<String>())
    };
    h.state_mut().paste_text(&outline("wedge", &|x| -half(x)));
    h.run_steps(3);
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "wedge");
    assert!(h.query_by_label(SHARP).is_some());
    shot(&mut h, "n_sharp_nose");
    // The Sections setting alone places the junctions: one section has
    // none to sit on the nose, and the row says so.
    h.state_mut().settings.sections.value.set(1);
    h.run_steps(3);
    assert!(h.query_by_label(SHARP).is_none() && h.query_by_label("No junction on a corner").is_some());
    h.state_mut().settings.sections.value.set(2);
    h.run_steps(3);
    assert!(h.query_by_label(SHARP).is_some());
    h.state_mut().settings.control_points.value.set(8);
    h.state_mut().on_fit();
    assert_eq!(h.state().status, "Preparing 8 control points, degree 5, G0 continuity...");
    finish(&mut h);
    {
        let app = h.state();
        let (s, a) = (&app.settings, app.airfoil.as_ref().unwrap());
        // The settings are the user's: two sections, G3 where they join smoothly.
        assert_eq!((s.sections.value.value, s.continuity, a.num_sections()), (2, 3, 2));
        assert!(a.seams[0].corner && breaks(app)[0] > 150.0, "{:?}", breaks(app));
        // The run has the continuity it was fitted with, and says that the
        // nose was looked at.
        let saved = &app.projects.runs()[0].spline_config;
        assert_eq!((saved.continuity.name(), saved.split_at_corners, saved.junction_continuity.len()), ("G0", true, 0));
    }
    shot(&mut h, "n_sharp_nose_fit");
    // Fitted again with the same settings: the run is replaced, not added.
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!((h.state().projects.runs().len(), h.state().settings.continuity), (1, 3));
    // Switched off: the nose is a junction of the settings, G3. (A smooth
    // curve round a point takes a minute to fit, so this one is stopped.)
    h.state_mut().settings.corners = false;
    h.run_steps(2);
    h.state_mut().on_fit();
    assert_eq!(h.state().status, "Preparing 8 control points, degree 5, G3 continuity...");
    h.run_steps(3);
    h.state_mut().on_cancel();
    finish(&mut h);
    {
        let a = h.state().airfoil.as_ref().unwrap();
        assert_eq!((a.num_sections(), a.seams[0].corner, a.split.corners), (2, false, false));
    }
    // A flap-like kink on the lower side, 3/4 of the chord back: a corner
    // the library finds, and not one an airfoil is cut at. Only the nose.
    h.state_mut().settings.corners = true;
    h.state_mut().paste_text(&outline("flapped", &|x| -half(x) - 0.5 * (x - 0.75).max(0.0)));
    h.run_steps(3);
    // It joins the wedge in the project; nothing is asked.
    assert!(h.state().dialog.is_none());
    let names: Vec<&str> = h.state().projects.airfoils().iter().map(|a| a.data.name.as_str()).collect();
    assert_eq!(names[names.len() - 2..], ["wedge", "flapped"]);
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "flapped");
    assert_eq!(spline_fitter::bspline_varpro::corners::clear_corners(&h.state().airfoil.as_ref().unwrap().coordinates).len(), 2);
    assert!(h.query_by_label(SHARP).is_some());
    shot(&mut h, "n_flap_corner");
    // (The curve has to round the kink: stopped, as the smooth nose.)
    h.state_mut().on_fit();
    assert_eq!(h.state().status, "Preparing 8 control points, degree 5, G0 continuity...");
    h.run_steps(3);
    h.state_mut().on_cancel();
    finish(&mut h);
    {
        let app = h.state();
        let a = app.airfoil.as_ref().unwrap();
        let at: Vec<f64> = a.junction_indices.iter().map(|&j| a.coordinates[j].x).collect();
        assert!(at.len() == 1 && at[0].abs() < 1e-9 && a.seams[0].corner, "{at:?}");
        assert_eq!((app.settings.sections.value.value, app.settings.continuity), (2, 3));
        let run = app.projects.runs().last().unwrap();
        assert!(run.spline_config.split_at_corners && run.result.cancelled);
        assert_eq!(run.control_points_per_section(), 8);
    }
    shot(&mut h, "n_flap_corner_fit");
    // The info box and the table say what each run's curve is: G0 where
    // it joined a sharp nose.
    let runs: Vec<(String, String)> = h.state().projects.runs().iter().map(|r| (h.state().projects.airfoil_name(&r.airfoil).to_string(), r.run_id.clone())).collect();
    let mut said = Vec::new();
    for (airfoil, id) in &runs {
        h.state_mut().projects.selected = [id.clone()].into();
        let info = h.state().info();
        let fact = |label: &str| info.pairs.iter().find(|(l, _)| l == label).map(|(_, v)| v.clone());
        said.push((airfoil.clone(), fact("Continuity"), fact("G0 at corners"), fact("Control points")));
    }
    let some = |text: &str| Some(text.to_string());
    assert_eq!(
        said,
        vec![
            ("wedge".to_string(), some("G0"), some("yes"), some("2 × 8")),
            // The fit with Corners switched off: its nose is G3.
            ("wedge".to_string(), some("G3"), some("no"), some("2 × 8")),
            ("flapped".to_string(), some("G0"), some("yes"), some("2 × 8")),
        ]
    );
    let continuity = crate::runs::COLUMNS.iter().position(|c| c.name == "Continuity").unwrap();
    let cells: Vec<String> = h.state().visible_rows().iter().map(|(_, cells)| cells[continuity].1.clone()).collect();
    assert_eq!(cells, ["G0", "G3", "G0"]);
    // Loading such a run's settings sets the sidebar to what it saved.
    let first = runs[0].1.clone();
    h.state_mut().load_settings(&first);
    h.run_steps(2);
    assert_eq!((h.state().settings.continuity, h.state().settings.corners), (0, true));
}

/// A project holds several airfoils: opening another adds it, every run
/// names its own, and the runs table and the sidebar's list switch between
/// them.
#[test]
fn a_project_holds_several_airfoils() {
    use crate::runs::COLUMNS;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    assert_eq!(h.state().projects.label(), "Unsaved project\n1 airfoil, 0 optimization runs");
    h.state_mut().settings.control_points.value.set(10);
    h.state_mut().on_fit();
    finish(&mut h);
    // A second airfoil joins the project, with nothing asked and no fit.
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    {
        let app = h.state();
        assert_eq!(app.projects.label(), "Unsaved project*\n2 airfoils, 1 optimization run");
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 0012");
        assert!(app.fit.is_none() && app.projects.shown_run.is_none());
        assert_eq!(app.projects.current, Some(app.projects.airfoils()[1].id.clone()));
    }
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().settings.control_points.value.set(12);
    h.state_mut().on_fit();
    finish(&mut h);
    let ids: Vec<String> = h.state().projects.airfoils().iter().map(|a| a.id.clone()).collect();
    {
        let app = h.state();
        // A run names the airfoil it fitted; the same settings on another
        // airfoil are a run of their own.
        let of: Vec<(usize, &str)> = app.projects.runs().iter().map(|r| (r.number, app.projects.airfoil_name(&r.airfoil))).collect();
        assert_eq!(of, vec![(1, "naca2412"), (2, "naca0012"), (3, "naca0012")]);
        let airfoil = COLUMNS.iter().position(|c| c.name == "Airfoil").unwrap();
        let cells: Vec<String> = app.visible_rows().iter().map(|(_, cells)| cells[airfoil].1.clone()).collect();
        assert_eq!(cells, vec!["naca2412", "naca0012", "naca0012"]);
    }
    shot(&mut h, "s_two_airfoils");
    // The Data section names the airfoil on screen; another is picked in
    // the table, by one of its runs.
    assert_eq!(h.state().airfoil.as_ref().unwrap().display_name(), "naca0012");
    assert_eq!(h.query_all_by_label("naca0012").count(), 4, "its two runs in the table, the Data section and the info box");
    // Selecting a run of the other airfoil shows that airfoil and the fit.
    let first = h.state().projects.runs()[0].run_id.clone();
    h.state_mut().select_run(&first);
    h.run_steps(3);
    {
        let app = h.state();
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 2412");
        assert_eq!(app.projects.current.as_deref(), Some(ids[0].as_str()));
        assert_eq!(app.projects.shown_run.as_deref(), Some(first.as_str()));
        assert_eq!(app.fit.as_ref().unwrap().section_counts(), vec![10, 10]);
    }
    // The list shows an airfoil with its latest fit.
    h.state_mut().switch_airfoil(&ids[1]);
    h.run_steps(3);
    assert_eq!(h.state().status, "Showing naca0012 (81 points), run 3");
    assert_eq!(h.state().fit.as_ref().unwrap().section_counts(), vec![12, 12]);
    // The same airfoil opened again is the one the project holds.
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    assert_eq!(h.state().projects.airfoils().len(), 2);
    assert_eq!(h.state().projects.current.as_deref(), Some(ids[0].as_str()));
    assert_eq!(h.state().projects.shown_run.as_deref(), Some(first.as_str()));
    // A fit of these settings replaces the run of this airfoil only.
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().projects.runs().len(), 4);

    // Saved and opened again: the airfoils, and each run on its own.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("two.asfproj");
    let mut project = h.state().projects.file.clone().unwrap();
    spline_fitter::project::save_project(&mut project, &path).unwrap();
    let mut again = harness();
    assert!(again.state_mut().open_project(&path));
    again.run_steps(3);
    {
        let app = again.state();
        assert_eq!(app.status, "Loaded project with 2 airfoils and 4 runs, showing VarPro LM");
        assert_eq!(app.projects.label(), "two.asfproj\n2 airfoils, 4 optimization runs");
        assert_eq!(app.projects.file.as_ref().unwrap().airfoil_runs(&ids[1]).count(), 2);
        // The table's first run is selected, as by a click on it: it shows
        // in the plots, on its airfoil, and in the info box.
        let runs = app.projects.runs();
        assert_eq!(app.projects.selected.iter().collect::<Vec<_>>(), [&runs[0].run_id]);
        assert_eq!(app.projects.shown_run.as_deref(), Some(runs[0].run_id.as_str()));
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 2412");
        assert_eq!(app.fit.as_ref().unwrap().section_counts(), runs[0].result.section_counts());
        let info = app.info();
        assert_eq!((info.airfoil.unwrap().0.as_str(), info.note, info.pairs[0].1.as_str()), ("naca2412", None, "VarPro LM"));
        // The sidebar has the settings of the last run, as the work was left.
        assert_eq!(app.settings.control_points.value.value as usize, runs[3].spline_config.num_control_points);
        assert_ne!(runs[0].spline_config.num_control_points, runs[3].spline_config.num_control_points);
    }
    // No list of the airfoils in the Data section: its name, as a label.
    assert_eq!(again.query_all_by_label("naca2412").count(), 4, "two runs in the table, the Data section and the info box");

    // Removing an airfoil takes its runs along; restoring brings both back.
    h.state_mut().switch_airfoil(&ids[1]);
    h.run_steps(3);
    // (The info box stays with the selected run, one of the other airfoil.)
    assert_eq!(h.state().info().airfoil.unwrap().0, "naca2412");
    assert_eq!(h.query_all_by_label("naca0012").count(), 3, "its two runs in the table, and the Data section");
    h.state_mut().confirm_remove_airfoil();
    h.run_steps(3);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::Confirm(_))), "it has runs: asked first");
    shot(&mut h, "s_remove_airfoil");
    h.get_by_label("Remove").click();
    h.run_steps(3);
    {
        let app = h.state();
        assert_eq!(app.status, "Removed naca0012 and its 2 runs from the project; Edit > Restore deleted runs brings them back");
        assert_eq!((app.projects.airfoils().len(), app.projects.runs().len()), (1, 2));
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 2412");
    }
    // The table shows the runs that are left, and the restored ones again.
    assert!(h.query_all_by_label("naca0012").next().is_none());
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(h.query_all_by_label("naca0012").count(), 4, "its two runs in the table, the Data section and the info box");
    {
        let app = h.state();
        assert_eq!(app.status, "Restored naca0012 and its 2 runs");
        assert_eq!(app.projects.airfoils().iter().map(|a| a.id.clone()).collect::<Vec<_>>(), ids);
        assert_eq!(app.projects.runs().iter().map(|r| r.number).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 0012");
    }
    // An airfoil without runs goes without a question.
    h.state_mut().new_naca_airfoil("4415", 41, true);
    h.run_steps(3);
    assert_eq!(h.state().projects.airfoils().len(), 3);
    h.state_mut().confirm_remove_airfoil();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().projects.airfoils().len(), 2);
    assert_eq!(h.state().status, "Removed naca4415 from the project; Edit > Restore deleted runs brings them back");
}

/// A batch keeps every fit in the project, each on its own airfoil, beside
/// the files it writes.
#[test]
fn a_batch_adds_its_fits_to_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let (source, target) = (dir.path().join("in"), dir.path().join("out"));
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&target).unwrap();
    for code in ["0012", "2412", "4415"] {
        let points = spline_fitter::bspline_varpro::airfoil::Naca4::new(code, true).unwrap().points(41);
        let lines: String = points.iter().map(|p| format!("{:.6} {:.6}\n", p.x, p.y)).collect();
        std::fs::write(source.join(format!("naca{code}.dat")), format!("NACA {code}\n{lines}")).unwrap();
    }
    let mut h = harness();
    h.state_mut().batch_source = source.to_string_lossy().into_owned();
    h.state_mut().batch_target = target.to_string_lossy().into_owned();
    h.state_mut().settings.control_points.value.set(10);
    h.run_steps(2);
    h.state_mut().start_batch();
    finish(&mut h);
    let ids: Vec<String> = h.state().projects.airfoils().iter().map(|a| a.id.clone()).collect();
    {
        let app = h.state();
        assert!(app.status.starts_with("Batch complete: 3 files in "), "{}", app.status);
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 3);
        assert_eq!(app.projects.label(), "Unsaved project*\n3 airfoils, 3 optimization runs");
        let of: Vec<&str> = app.projects.runs().iter().map(|r| app.projects.airfoil_name(&r.airfoil)).collect();
        assert_eq!(of, vec!["naca0012", "naca2412", "naca4415"]);
        assert!(app.projects.runs().iter().all(|r| !r.loss_history.is_empty() && r.result.report.is_some()));
        // No airfoil was on screen: the last one fitted shows, with its fit.
        // It is called by its file; the first line of the file says more.
        let shown = app.airfoil.as_ref().unwrap();
        assert_eq!((shown.display_name(), shown.description(), shown.name.as_str()), ("naca4415", Some("NACA 4415"), "NACA 4415"));
        assert_eq!(app.projects.shown_run.as_deref(), Some(app.projects.runs()[2].run_id.as_str()));
        assert_eq!(app.airfoil_source(), source.join("naca4415.dat").to_string_lossy());
    }
    // Again with these settings: the files are there, so nothing is fitted
    // or added.
    h.state_mut().start_batch();
    finish(&mut h);
    assert!(h.state().status.contains("Skipped 3 already in the target folder"), "{}", h.state().status);
    assert_eq!(h.state().projects.runs().len(), 3);
    // Other settings fit the same airfoils again: runs of the airfoils the
    // project holds, and the airfoil on screen stays.
    h.state_mut().switch_airfoil(&ids[0]);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-4;
    }
    h.run_steps(2);
    h.state_mut().start_batch();
    finish(&mut h);
    let app = h.state();
    assert!(app.status.starts_with("Batch complete: 3 files in "), "{}", app.status);
    assert_eq!(app.projects.airfoils().iter().map(|a| a.id.clone()).collect::<Vec<_>>(), ids);
    assert_eq!(app.projects.searches().iter().map(|s| s.airfoil.clone()).collect::<Vec<_>>(), ids);
    // Of each search the project keeps the fit it ended on, not the others
    // it went through: the folder holds that one run and says how many
    // fits the search took.
    for s in app.projects.searches() {
        let kept: Vec<&spline_fitter::project::OptimizationRun> = app.projects.runs().iter().filter(|r| r.search.as_deref() == Some(s.search_id.as_str())).collect();
        assert_eq!(kept.iter().map(|r| r.run_id.as_str()).collect::<Vec<_>>(), vec![s.result_run.as_str()]);
        assert_eq!(kept[0].airfoil, s.airfoil);
        assert!(s.met && s.fits > 1, "{} fits", s.fits);
        let fit = &kept[0].result;
        assert_eq!(fit.section_control_points[0].len(), s.control_points);
        assert_eq!(fit.report.as_ref().map(|r| r.max_deviation), Some(s.max_deviation));
        assert_eq!(kept[0].loss_history.len(), fit.num_evaluations);
    }
    assert_eq!(app.projects.label(), "Unsaved project*\n3 airfoils, 6 optimization runs, 3 tolerance searches");
    assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 0012");
    assert_eq!(app.projects.current.as_deref(), Some(ids[0].as_str()));
    // It shows the fit the batch made of it.
    let shown = app.projects.shown().unwrap();
    assert_eq!((shown.airfoil.as_str(), shown.search.as_deref()), (ids[0].as_str(), Some(app.projects.searches()[0].search_id.as_str())));
    assert_eq!(app.fit.as_ref(), Some(&shown.result));
}

/// The run table's box is as tall as its pivoted view needs, pivoted or
/// not; what the file of the airfoil on screen says of it stands under it,
/// and the buttons stand at the panel's end with the details above them.
#[test]
fn the_explorer_fits_its_table_and_has_one_info_box() {
    use egui_kittest::kittest::Queryable;
    let dir = tempfile::tempdir().unwrap();
    let said = "AS5045 (15%) | Ref: http://www.krnet.org/as504x/ [original link: http://amber.aae.uiuc.edu/~m-selig/]";
    let points = spline_fitter::bspline_varpro::airfoil::Naca4::new("2415", true).unwrap().points(41);
    let lines: String = points.iter().map(|p| format!("{:.6} {:.6}\n", p.x, p.y)).collect();
    let path = dir.path().join("as5045.dat");
    std::fs::write(&path, format!("{said}\n{lines}")).unwrap();
    // A window taller than the whole table.
    const HEIGHT: f32 = 1100.0;
    let mut h = Harness::builder().with_size([1500.0, HEIGHT]).wgpu().build_eframe(|cc| {
        let app = App::new(cc);
        spline_fitter::formatting::set_decimal_point('.');
        app
    });
    // No runs: the table says so beside its row names, not over them.
    h.state_mut().explorer.pivot = true;
    h.run_steps(3);
    shot(&mut h, "x_empty_pivoted");
    h.state_mut().explorer.pivot = false;
    h.run_steps(3);
    shot(&mut h, "x_empty_rows");
    h.state_mut().open_path(&path);
    h.run_steps(3);
    assert_eq!(h.state().airfoil.as_ref().unwrap().display_name(), "as5045");
    assert!(h.query_by_label(said).is_some(), "the first line of the file, in the info box");
    h.state_mut().on_fit();
    finish(&mut h);
    let table = |h: &Harness<'static, App>| h.state().explorer.table_rect;
    let lowest = |h: &Harness<'static, App>, label: &str| h.get_all_by_label(label).map(|n| n.rect()).max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
    let buttons = |h: &Harness<'static, App>| h.get_by_label("Load settings").rect();
    // The table's box ends where its pivoted rows do, well above the panel's end.
    let box_height = crate::explorer::table_box_height();
    assert_eq!(table(&h).height(), box_height);
    assert!(table(&h).bottom() < HEIGHT - 150.0, "{:?}", table(&h));
    // The buttons at the panel's end (its margin and the status bar below
    // them). Between the table and them, taking all the room, one box
    // without a border: at its top (a group's space under the table, flush
    // with it at the left) the airfoil's name, what its file says of it,
    // then what is selected.
    let end = buttons(&h).bottom();
    assert!((HEIGHT - 50.0..HEIGHT - 20.0).contains(&end), "{end}");
    let (name, description, none) = (lowest(&h, "as5045"), lowest(&h, said), lowest(&h, "Select a run to view details"));
    assert!((name.top() - table(&h).bottom() - 8.0).abs() < 1.0, "{name:?} under {:?}", table(&h));
    assert!(name.bottom() <= description.top() && description.bottom() < none.top());
    assert_eq!((name.left(), description.left()), (table(&h).left(), table(&h).left()));
    assert!(buttons(&h).top() - none.bottom() > 50.0, "its content at the top, room left below: {none:?}");
    {
        let info = h.state().info();
        assert_eq!(info.airfoil, Some(("as5045".to_string(), Some(said.to_string()))));
        assert_eq!(info.note.as_deref(), Some("Select a run to view details"));
        assert!(info.pairs.is_empty());
    }
    shot(&mut h, "x_table_rows");
    h.state_mut().explorer.pivot = true;
    h.run_steps(3);
    shot(&mut h, "x_table_pivoted");
    assert_eq!(table(&h).height(), box_height, "the box keeps its height when Pivot is switched");
    // A selected run: its facts in the same box, every one with its label
    // (the optimizer too) and the airfoil named once, as the title; nothing
    // moves.
    let id = h.state().projects.runs()[0].run_id.clone();
    h.state_mut().select_run(&id);
    h.run_steps(4);
    shot(&mut h, "x_table_selected");
    assert_eq!(buttons(&h).bottom(), end);
    assert!(h.query_by_label("Select a run to view details").is_none());
    assert_eq!((lowest(&h, "as5045"), lowest(&h, said)), (name, description));
    {
        let info = h.state().info();
        assert_eq!(info.airfoil, Some(("as5045".to_string(), Some(said.to_string()))));
        assert_eq!(info.note, None);
        let labels: Vec<&str> = info.pairs.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(labels[..5], ["Optimizer", "Degree", "Control points", "Continuity", "G0 at corners"]);
        assert_eq!(info.pairs[0].1, "VarPro LM");
        assert!(!labels.contains(&"Airfoil"));
        // A round nose: it was looked at and is no corner, so the
        // junction has the continuity of the settings. The sections and
        // their control points as the sidebar writes them; the deviations
        // of the report, not the solver's error beside them.
        assert_eq!(info.pairs[2..5], [("Control points".to_string(), "2 × 25".to_string()), ("Continuity".to_string(), "G3".to_string()), ("G0 at corners".to_string(), "yes".to_string())]);
        assert!(labels.contains(&"RMS deviation") && !labels.contains(&"RMS error") && !labels.contains(&"Corners"));
    }
    // An airfoil without a file has no description: its name, then the rest.
    let text: String = points.iter().map(|p| format!("{:.6} {:.6}\n", p.x, p.y)).collect();
    h.state_mut().paste_text(&text);
    h.run_steps(3);
    assert_eq!(h.state().airfoil.as_ref().unwrap().display_name(), "Pasted airfoil");
    // The box is about the selected run while there is one, and so names
    // that run's airfoil; without, the airfoil on screen.
    assert_eq!(h.state().info().airfoil.unwrap().0, "as5045");
    h.state_mut().projects.selected.clear();
    h.run_steps(3);
    assert!(h.query_by_label(said).is_none());
    assert_eq!(h.state().info().airfoil, Some(("Pasted airfoil".to_string(), None)));
    shot(&mut h, "x_table_pasted");
}

/// A project that takes long to read opens in a dialog that shows how far
/// the reading is and can cancel it; one read within a second opens at once.
#[test]
fn a_project_long_to_read_opens_behind_a_progress_bar() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(2);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.asfproj");
    let mut project = h.state().projects.file.clone().unwrap();
    spline_fitter::project::save_project(&mut project, &path).unwrap();
    const LOADED: &str = "Loaded project with 2 airfoils and 1 run, showing VarPro LM";

    // Read within the first slice of time: open at once, no dialog.
    let mut at_once = harness();
    assert!(at_once.state_mut().open_project(&path));
    assert!(at_once.state().dialog.is_none());
    assert_eq!(at_once.state().status, LOADED);

    // A frame that reads one step only: the project opens over many frames.
    let slow = || {
        let mut h = harness();
        h.state_mut().file_slice = std::time::Duration::ZERO;
        h
    };
    let share = |h: &Harness<'static, App>| match &h.state().dialog {
        Some(Dialog::Opening(opening)) => Some(opening.progress()),
        _ => None,
    };
    let mut reading = slow();
    assert!(reading.state_mut().open_project(&path));
    let mut last = share(&reading).expect("the dialog is open");
    assert!(last > 0.0 && last < 0.1, "{last}");
    assert!(reading.state().projects.file.is_none(), "nothing is open yet");
    let (mut frames, mut shown) = (0, 0);
    while reading.state().dialog.is_some() {
        reading.step();
        frames += 1;
        assert!(frames < 100, "the reading ends");
        let Some(now) = share(&reading) else { break };
        assert!(now > last, "frame {frames}: {now} after {last}");
        last = now;
        // A window inside the main one is laid out a frame before it shows.
        if frames >= 2 {
            assert!(reading.query_by_label("Reading long.asfproj").is_some(), "frame {frames}");
            assert!(reading.query_by_label("Cancel").is_some(), "frame {frames}");
        }
        // Part read: in dark, then in light.
        if now > 0.1 && shown < 2 {
            shot(&mut reading, ["o_reading_dark", "o_reading_light"][shown]);
            reading.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), None);
            shown += 1;
        }
    }
    // An item of the file's lists a frame: two airfoils and a run among them.
    assert!(frames >= 5, "{frames}");
    assert_eq!(reading.state().status, LOADED);
    assert_eq!(reading.state().projects.label(), "long.asfproj\n2 airfoils, 1 optimization run");
    assert_eq!(reading.state().airfoil.as_ref().unwrap().name, "NACA 2412");
    assert!(reading.state().fit.is_some());

    // Cancel gives the reading up: the window is as it was.
    let mut cancelled = slow();
    cancelled.state_mut().new_naca_airfoil("0012", 41, true);
    cancelled.run_steps(2);
    assert!(cancelled.state_mut().open_project(&path));
    cancelled.run_steps(2);
    cancelled.get_by_label("Cancel").click();
    cancelled.run_steps(3);
    assert!(cancelled.state().dialog.is_none());
    assert_eq!(cancelled.state().status, "Open cancelled.");
    assert_eq!(cancelled.state().projects.label(), "Unsaved project\n1 airfoil, 0 optimization runs");

    // Unsaved runs are asked about when the project is read, and the
    // project read then opens: it is not read a second time.
    h.state_mut().file_slice = std::time::Duration::ZERO;
    assert!(h.state().projects.modified);
    assert!(h.state_mut().open_project(&path));
    for _ in 0..100 {
        if !matches!(h.state().dialog, Some(Dialog::Opening(_))) {
            break;
        }
        h.step();
    }
    assert!(matches!(h.state().dialog, Some(Dialog::Confirm(_))));
    assert_eq!(h.state().projects.label(), "Unsaved project*\n2 airfoils, 1 optimization run");
    h.run_steps(3);
    h.get_by_label("Don't save").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, LOADED);
    assert_eq!(h.state().projects.label(), "long.asfproj\n2 airfoils, 1 optimization run");

    // A file that is no project says so when it is read, also in the dialog.
    let broken = dir.path().join("broken.asfproj");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&broken, &text[..text.len() - 40]).unwrap();
    let mut failing = slow();
    assert!(failing.state_mut().open_project(&broken));
    for _ in 0..100 {
        if failing.state().dialog.is_none() {
            break;
        }
        failing.step();
    }
    assert!(failing.state().status.starts_with("Failed to load project: The file is not a project file: EOF while parsing"), "{}", failing.state().status);
    assert!(failing.state().projects.file.is_none());
}

/// A project that takes long to write is saved in a dialog that shows how
/// far the writing is and can cancel it; one written within a second is
/// saved at once. The file is written when its text is whole, and is of the
/// project as it was when the saving began.
#[test]
fn a_project_long_to_write_is_saved_behind_a_progress_bar() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    let dir = tempfile::tempdir().unwrap();
    // Five airfoils and a run, not saved, with `name` as the project's file.
    // `slow`: a frame writes one step only, so the saving takes many frames.
    let made = |name: &str, slow: bool| {
        let mut h = harness();
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
        for code in ["0012", "4415", "0009", "2415"] {
            h.state_mut().new_naca_airfoil(code, 41, true);
            h.run_steps(2);
        }
        let path = dir.path().join(name);
        h.state_mut().projects.path = Some(path.clone());
        if slow {
            h.state_mut().file_slice = std::time::Duration::ZERO;
        }
        assert!(h.state().projects.modified);
        (h, path)
    };
    let saved = |path: &std::path::Path| format!("Saved: {}", path.display());
    let in_file = |path: &std::path::Path| spline_fitter::project::load_project(path).unwrap().project;
    let share = |h: &Harness<'static, App>| match &h.state().dialog {
        Some(Dialog::Saving(saving)) => Some(saving.progress()),
        _ => None,
    };
    let to_the_end = |h: &mut Harness<'static, App>| {
        for _ in 0..100 {
            if share(h).is_none() {
                break;
            }
            h.step();
        }
    };

    // Written within the first slice of time: saved at once, no dialog.
    let (mut at_once, path) = made("at_once.asfproj", false);
    at_once.state_mut().on_save_project();
    assert!(at_once.state().dialog.is_none());
    assert_eq!(at_once.state().status, saved(&path));
    assert!(!at_once.state().projects.modified);
    assert_eq!(&in_file(&path), at_once.state().projects.file.as_ref().unwrap());

    // A frame that writes one step only: the project is saved over many frames.
    let (mut writing, path) = made("long.asfproj", true);
    writing.state_mut().on_save_project();
    let mut last = share(&writing).expect("the dialog is open");
    assert_eq!(last, 0.0);
    let (mut frames, mut shown) = (0, 0);
    while writing.state().dialog.is_some() {
        assert!(!path.exists(), "the file is written at the end");
        assert!(writing.state().projects.modified);
        writing.step();
        frames += 1;
        assert!(frames < 100, "the writing ends");
        let Some(now) = share(&writing) else { break };
        assert!(now > last, "frame {frames}: {now} after {last}");
        last = now;
        // A window inside the main one is laid out a frame before it shows.
        if frames >= 2 {
            assert!(writing.query_by_label("Writing long.asfproj").is_some(), "frame {frames}");
            assert!(writing.query_by_label("Cancel").is_some(), "frame {frames}");
        }
        // Part written: in dark, then in light.
        if now > 0.3 && shown < 2 {
            shot(&mut writing, ["o_writing_dark", "o_writing_light"][shown]);
            writing.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), None);
            shown += 1;
        }
    }
    // An airfoil or a run a frame: five airfoils and a run.
    assert_eq!(frames, 6);
    assert_eq!(writing.state().status, saved(&path));
    assert!(!writing.state().projects.modified);
    assert_eq!(writing.state().projects.label(), "long.asfproj\n5 airfoils, 1 optimization run");
    assert_eq!(&in_file(&path), writing.state().projects.file.as_ref().unwrap());

    // Cancel gives the saving up: no file, and the runs are still unsaved.
    let (mut cancelled, path) = made("cancelled.asfproj", true);
    cancelled.state_mut().on_save_project();
    cancelled.run_steps(2);
    cancelled.get_by_label("Cancel").click();
    cancelled.run_steps(3);
    assert!(cancelled.state().dialog.is_none());
    assert_eq!(cancelled.state().status, "Save cancelled.");
    assert!(!path.exists());
    assert!(cancelled.state().projects.modified);
    // A file that is there stays as it was.
    std::fs::write(&path, "as it was").unwrap();
    cancelled.state_mut().on_save_project();
    cancelled.run_steps(2);
    cancelled.get_by_label("Cancel").click();
    cancelled.run_steps(3);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "as it was");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3, "no temporary file is left");

    // What is added while the project is written is not in the file, and
    // the project stays unsaved.
    let (mut changing, path) = made("changing.asfproj", true);
    changing.state_mut().on_save_project();
    changing.run_steps(2);
    assert!(share(&changing).is_some());
    changing.state_mut().new_naca_airfoil("6409", 41, true);
    to_the_end(&mut changing);
    assert_eq!(changing.state().status, saved(&path));
    assert_eq!((in_file(&path).airfoils.len(), changing.state().projects.airfoils().len()), (5, 6));
    assert!(changing.state().projects.modified);

    // Save, asked for unsaved runs: the action that asked goes on when the
    // project is saved.
    let (mut asked, path) = made("asked.asfproj", true);
    asked.state_mut().on_new_project();
    asked.run_steps(3);
    asked.get_by_label("Save").click();
    asked.run_steps(2);
    assert!(share(&asked).is_some(), "it is being saved");
    assert!(asked.state().projects.file.is_some(), "nothing went on yet");
    to_the_end(&mut asked);
    asked.run_steps(2);
    assert!(asked.state().dialog.is_none());
    assert_eq!(asked.state().status, "New project");
    assert!(asked.state().projects.file.is_none());
    assert_eq!((in_file(&path).airfoils.len(), in_file(&path).runs.len()), (5, 1));

    // A file that cannot be written over says so before anything is written.
    let (mut refused, path) = made("read_only.asfproj", true);
    std::fs::write(&path, "kept").unwrap();
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions.clone()).unwrap();
    refused.state_mut().on_save_project();
    assert!(refused.state().dialog.is_none());
    assert_eq!(refused.state().status, format!("Save failed: {} is read-only.", path.display()));
    assert!(refused.state().projects.modified);
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).unwrap();
}

/// The Fit spline button stays where it is: at the end of the run bar,
/// with the result of a fit above it, and Cancel in its place while a fit
/// runs.
#[test]
fn the_fit_button_stays_at_the_end_of_the_run_bar() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    let at = h.get_by_label("Fit spline").rect();
    // (To within the rounding of a layout.)
    let there = |rect: egui::Rect| (rect.min - at.min).length() < 0.01 && (rect.max - at.max).length() < 0.01;
    assert!(h.query_by_label("Save .dat").is_none());
    shot(&mut h, "r_before_fit");
    h.state_mut().on_fit();
    h.run_steps(2);
    if h.state().fitting() {
        assert!(there(h.get_by_label("Cancel").rect()), "{:?} {at:?}", h.get_by_label("Cancel").rect());
    }
    finish(&mut h);
    h.run_steps(2);
    let now = h.get_by_label("Fit spline").rect();
    assert!(there(now), "{} {} {} {} | {} {} {} {}", now.min.x, now.min.y, now.max.x, now.max.y, at.min.x, at.min.y, at.max.x, at.max.y);
    // The readouts, then the exports, then the button.
    // (The run bar's caption is the lowest of that text in the sidebar.)
    let captions = h.get_all_by_label("Max deviation").map(|n| n.rect()).filter(|r| r.right() < at.right());
    let readout = captions.max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
    let export = h.get_by_label("Save .dat").rect();
    assert!(readout.bottom() < export.top() && (at.top() - export.bottom() - 12.0).abs() < 1.0, "{readout:?} {export:?} {at:?}");
    shot(&mut h, "r_after_fit");
}

/// The pivoted table scrolls through its runs as the table of rows does:
/// with the wheel, sideways, a notch as far in points; a run to show comes
/// into view, and a click on a column selects its run. Only the columns in
/// view are laid out, so a project of thousands of runs draws as fast
/// pivoted as not.
#[test]
fn the_pivoted_table_scrolls_through_its_runs() {
    // A window tall enough to show every row (setting) of the pivot.
    let mut h = Harness::builder().with_size([1500.0, 1100.0]).wgpu().build_eframe(|cc| {
        let app = App::new(cc);
        spline_fitter::formatting::set_decimal_point('.');
        app
    });
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.optimizer = OptimizerType::DirectLsq;
        app.settings.control_points.value.set(10);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(29);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().refresh_comparison();
    h.state_mut().explorer.pivot = true;
    h.run_steps(4);
    let ids: Vec<String> = h.state().projects.runs().iter().map(|r| r.run_id.clone()).collect();
    assert_eq!((ids.len(), h.state().explorer.scrolled), (20, 0.0));
    let table = h.state().explorer.table_rect;
    assert_eq!(table.height(), crate::explorer::table_box_height(), "every row shows");
    let wheel = |h: &mut Harness<'static, App>, delta: egui::Vec2| {
        h.input_mut().events.push(egui::Event::PointerMoved(table.center()));
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta,
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(40);
        h.state().explorer.scrolled
    };
    // A click on the first column: the first run.
    let names = h.state().explorer.names.x;
    click_at(&mut h, table.left() + names + 10.0, table.center().y);
    let which = |h: &Harness<'static, App>| h.state().projects.selected.iter().map(|id| ids.iter().position(|x| x == id).unwrap()).collect::<Vec<_>>();
    assert_eq!(which(&h), [0]);
    // A notch of the wheel: 40 points sideways, where there is nothing to
    // scroll down to. The wheel tilted sideways does the same.
    let one = wheel(&mut h, egui::vec2(0.0, -1.0));
    assert!((one - 40.0).abs() < 1.0, "{one}");
    let two = wheel(&mut h, egui::vec2(-1.0, 0.0));
    assert!((two - 80.0).abs() < 1.0, "{two}");
    assert!((wheel(&mut h, egui::vec2(0.0, 2.0)) - 0.0).abs() < 1.0);
    shot(&mut h, "p_pivot_start");
    // The last run, out of view, comes into view when it is to show: the
    // table is at its end, and a click on the last column selects that run.
    // (The runs plot has them by control points: the last is the last run.)
    assert_eq!(h.state().comparison.points[19][0], 29.0);
    h.state_mut().click_plotted_run(19);
    h.run_steps(40);
    let end = h.state().explorer.scrolled;
    assert!(end > 400.0, "{end}");
    assert!((wheel(&mut h, egui::vec2(0.0, -3.0)) - end).abs() < 1.0, "at its end");
    click_at(&mut h, table.left() + names + 10.0, table.center().y);
    let shown = h.state().projects.selected.iter().next().unwrap().clone();
    assert!(ids[1..19].contains(&shown), "a run in between is at the left now");
    click_at(&mut h, table.right() - 20.0, table.center().y);
    assert_eq!(h.state().projects.selected.iter().collect::<Vec<_>>(), [&ids[19]]);
    shot(&mut h, "p_pivot_end");
    // Not pivoted, the runs are rows and the same notch scrolls them down
    // (here they all show: nothing moves).
    h.state_mut().explorer.pivot = false;
    h.run_steps(4);
    assert_eq!(wheel(&mut h, egui::vec2(0.0, -1.0)), 0.0);
}

/// The runs plot plots any column against any other, text columns by their
/// values as labels; along x also the runs sorted by their y value.
#[test]
fn the_runs_plot_plots_any_column_and_sorted() {
    use crate::runs::{XAxis, COLUMNS};
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    // A VarPro run, then a sweep of Direct LSQ runs.
    h.state_mut().settings.control_points.value.set(12);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let app = h.state_mut();
        app.settings.optimizer = OptimizerType::DirectLsq;
        app.settings.control_points.value.set(10);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(15);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().projects.runs().len(), 7);
    let column = |name: &str| COLUMNS.iter().position(|c| c.name == name).unwrap();
    let plot = |h: &mut Harness<'static, App>, x: XAxis, y: &str| {
        let app = h.state_mut();
        (app.explorer.x_axis, app.explorer.y_column) = (x, column(y));
        app.explorer.forget_points();
        app.refresh_comparison();
        h.run_steps(2);
    };
    // A column that is no result, up the y axis: whole numbers.
    plot(&mut h, XAxis::Column(column("Run")), "Degree");
    {
        let c = &h.state().comparison;
        assert_eq!((c.x_label.as_str(), c.y_label.as_str()), ("Run", "Degree"));
        assert_eq!(c.points, (1..=7).map(|run| [run as f64, 5.0]).collect::<Vec<_>>());
        assert!(c.ticks.is_none() && c.y_ticks.is_none());
        assert!(c.labels[0].ends_with(" control points, degree 5"), "{}", c.labels[0]);
    }
    // A column of text up the y axis: its values are the axis' labels.
    plot(&mut h, XAxis::Column(column("Control points")), "Optimizer");
    {
        let c = &h.state().comparison;
        let labels: Vec<(f64, &str)> = c.y_ticks.as_ref().unwrap().iter().map(|(at, l)| (*at, l.as_str())).collect();
        assert_eq!(labels, [(0.0, "Direct LSQ"), (1.0, "VarPro LM")]);
        // The six of the sweep at 0, the first run (12 control points) at 1.
        assert_eq!(c.points.iter().filter(|q| q[1] == 0.0).count(), 6);
        assert_eq!(c.points.iter().filter(|q| q[1] == 1.0).map(|q| q[0]).collect::<Vec<_>>(), [12.0]);
        assert!(!c.log_y && c.labels.iter().any(|l| l.ends_with(", optimizer VarPro LM")), "{:?}", c.labels);
    }
    shot(&mut h, "y_text_column");
    // Text along both axes.
    plot(&mut h, XAxis::Column(column("Optimizer")), "Converged");
    assert!(h.state().comparison.ticks.is_some() && h.state().comparison.y_ticks.is_some());
    // Sorted: the runs one after the other from the smallest y value, as
    // one line.
    plot(&mut h, XAxis::Sorted, "RMS deviation");
    {
        let app = h.state();
        let c = &app.comparison;
        assert_eq!((c.x_label.as_str(), c.y_label.as_str()), ("Runs sorted by RMS deviation", "RMS deviation"));
        assert_eq!(c.points.iter().map(|q| q[0]).collect::<Vec<_>>(), (1..=7).map(f64::from).collect::<Vec<_>>());
        assert!(c.points.windows(2).all(|w| w[0][1] <= w[1][1]), "{:?}", c.points);
        assert!(c.connected && c.log_y && !c.log_x && c.ticks.is_none());
        let mut values: Vec<f64> = app.projects.runs().iter().map(|r| r.result.rms_deviation()).collect();
        values.sort_by(f64::total_cmp);
        assert_eq!(c.points.iter().map(|q| q[1]).collect::<Vec<_>>(), values);
    }
    shot(&mut h, "y_sorted");
    // A click on its first point selects the run of the smallest value.
    h.state_mut().click_plotted_run(0);
    h.run_steps(2);
    {
        let app = h.state();
        let best = app.projects.runs().iter().min_by(|a, b| a.result.rms_deviation().total_cmp(&b.result.rms_deviation())).unwrap();
        assert_eq!(app.projects.selected.iter().collect::<Vec<_>>(), [&best.run_id]);
        assert_eq!(app.comparison.marked, [app.comparison.points[0]]);
    }
    // Sorted by a column of text: in the order of its labels.
    plot(&mut h, XAxis::Sorted, "Optimizer");
    assert_eq!(h.state().comparison.points.iter().map(|q| q[1]).collect::<Vec<_>>(), [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    assert_eq!(h.state().comparison.x_label, "Runs sorted by optimizer");
    // The choice is kept.
    plot(&mut h, XAxis::Sorted, "Time");
    assert_eq!(h.state().store.string("display/runs_x", ""), "Sorted");
    assert_eq!(h.state().store.string("display/runs_y", ""), "Time");
    {
        let app = h.state_mut();
        (app.explorer.x_axis, app.explorer.y_column) = (XAxis::Column(0), 0);
        app.load_display();
        assert_eq!((app.explorer.x_axis, COLUMNS[app.explorer.y_column].name), (XAxis::Sorted, "Time"));
    }
}

/// Sorting by a column (a click on its header) and filtering leave the
/// table where it is scrolled to: the columns stay in place.
#[test]
fn sorting_leaves_the_columns_in_place() {
    use crate::runs::COLUMNS;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.optimizer = OptimizerType::DirectLsq;
        app.settings.control_points.value.set(10);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(45);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    let table = h.state().explorer.table_rect;
    let wheel = |h: &mut Harness<'static, App>, delta: egui::Vec2| {
        h.input_mut().events.push(egui::Event::PointerMoved(table.center()));
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta,
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(40);
    };
    // Scrolled sideways to later columns and down the runs.
    wheel(&mut h, egui::vec2(-8.0, 0.0));
    wheel(&mut h, egui::vec2(0.0, -4.0));
    let at = (h.state().explorer.scrolled_across, h.state().explorer.scrolled);
    assert!((at.0 - 320.0).abs() < 1.0 && (at.1 - 160.0).abs() < 1.0, "{at:?}");
    // A click on a header in view sorts by its column.
    let (column, header) = h.state().explorer.sections.iter().copied().find(|(_, r)| table.contains(r.center()) && r.left() > table.left() + 60.0).unwrap();
    let sorted = |h: &Harness<'static, App>| h.state().explorer.sort;
    let before = sorted(&h);
    click_at(&mut h, header.left() + 12.0, header.center().y);
    h.run_steps(5);
    assert_ne!(sorted(&h), before);
    assert_eq!(sorted(&h).0, column, "{}", COLUMNS[column].name);
    assert_eq!((h.state().explorer.scrolled_across, h.state().explorer.scrolled), at, "the table stays where it was");
    let again = h.state().explorer.sections.iter().find(|(c, _)| *c == column).unwrap().1;
    assert_eq!(again, header, "the header that was clicked is still under the pointer");
    // A sort that puts the runs in another order (the header clicked may
    // hold one value for all of them): the last run first.
    let order = |h: &Harness<'static, App>| h.state().visible_rows().iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
    let was = order(&h);
    {
        let app = h.state_mut();
        app.explorer.sort = (0, false);
        app.explorer.forget_points();
        app.refresh_comparison();
    }
    h.run_steps(5);
    assert_eq!(order(&h), was.iter().rev().cloned().collect::<Vec<_>>());
    assert_eq!((h.state().explorer.scrolled_across, h.state().explorer.scrolled), at, "the table stays where it was");
    // The other way round, and filtered: still in place.
    click_at(&mut h, header.left() + 12.0, header.center().y);
    h.run_steps(5);
    assert_eq!((sorted(&h).0, h.state().explorer.scrolled_across), (column, at.0));
    h.state_mut().explorer.filters.text = "lsq".into();
    h.state_mut().explorer.forget_points();
    h.state_mut().refresh_comparison();
    h.run_steps(5);
    assert_eq!((h.state().explorer.scrolled_across, h.state().explorer.scrolled), at);
}

/// Another airfoil shows in the view the plot has: one after the other in
/// the same frame, zoomed in or not. An empty plot fits its first airfoil,
/// and autoscale fits the one on screen.
#[test]
fn the_plot_keeps_its_view_when_the_airfoil_changes() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    assert!(h.state().main_plot.view.fits_next(), "an empty plot fits its airfoil");
    h.run_steps(3);
    assert!(h.state().main_plot.view.follow && h.state().main_plot.view.autoscale_at.is_none());
    // Not zoomed: the next airfoil shows where the first did. The view is
    // held, and the autoscale button offers to fit it.
    h.state_mut().new_naca_airfoil("0012", 41, true);
    assert!(!h.state().main_plot.view.fits_next(), "not fitted to the new airfoil");
    h.run_steps(3);
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "NACA 0012");
    assert!(!h.state().main_plot.view.follow);
    let button = h.state().main_plot.view.autoscale_at.expect("the autoscale button");
    click_at(&mut h, button.x, button.y);
    h.run_steps(2);
    assert!(h.state().main_plot.view.follow, "autoscale fits the airfoil on screen");
    // Zoomed in: a run of another airfoil, selected in the table, shows in
    // the zoomed view.
    h.state_mut().on_fit();
    finish(&mut h);
    let first = h.state().projects.airfoils()[0].id.clone();
    h.state_mut().switch_airfoil(&first);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let button = h.state().main_plot.view.autoscale_at.expect("held after the airfoil changed");
    click_at(&mut h, button.x, button.y);
    h.run_steps(2);
    assert!(h.state().main_plot.view.follow);
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(880.0, 380.0)));
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 3.0),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    assert!(!h.state().main_plot.view.follow, "zoomed");
    let other = h.state().projects.runs()[0].run_id.clone();
    assert_ne!(h.state().projects.shown_run.as_deref(), Some(other.as_str()));
    h.state_mut().select_run(&other);
    assert!(!h.state().main_plot.view.fits_next());
    h.run_steps(3);
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "NACA 0012");
    assert!(!h.state().main_plot.view.follow && h.state().fit.is_some());
    // A new project: its first airfoil is fitted again.
    h.state_mut().discard_confirmed = true;
    h.state_mut().on_new_project();
    h.run_steps(2);
    h.state_mut().new_naca_airfoil("4412", 41, true);
    assert!(h.state().main_plot.view.fits_next() && h.state().main_plot.view.follow);
}

/// With Bezier on, every section is one Bezier curve: a fixed-count fit has
/// one control point more than its degree, and a tolerance search goes
/// through the degrees, each of its fits a run of its own degree.
#[test]
fn bezier_sections_are_fitted_and_searched() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(2);
    h.state_mut().settings.bezier = true;
    h.run_steps(2);
    assert_eq!((h.state().settings.degree.value.value, h.state().settings.control_points.value.value), (5, 6));
    shot(&mut h, "b_bezier_on");
    h.state_mut().settings.degree.value.set(8);
    h.run_steps(2);
    assert_eq!(h.state().settings.control_points.value.value, 9);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let app = h.state();
        let run = &app.projects.runs()[0];
        assert!(run.spline_config.bezier);
        assert_eq!((run.spline_config.degree, run.spline_config.num_control_points, run.result.degree), (8, 9, 8));
        assert_eq!(run.result.section_counts(), [9, 9]);
        // No knot inside a section.
        assert!(run.result.all_knots().iter().all(|k| k.len() == 18 && k[8] == 0.0 && k[9] == 1.0));
    }
    // A tolerance search from there: down and up through the degrees.
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-4;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(2);
    {
        let app = h.state();
        assert!(app.status.starts_with("Completed (VarPro LM): "), "{}", app.status);
        let file = app.projects.file.as_ref().unwrap();
        let search = &file.searches[0];
        assert!(search.met && search.spline_config.bezier, "{}", search.message);
        let fits: Vec<_> = app.projects.runs().iter().filter(|r| r.search.as_deref() == Some(search.search_id.as_str())).collect();
        assert!(fits.len() >= 2, "{}", fits.len());
        for run in &fits {
            let c = &run.spline_config;
            assert!(c.bezier && c.num_control_points == c.degree + 1 && run.result.degree == c.degree, "{c:?}");
            assert_eq!(run.result.section_counts(), [c.degree + 1; 2]);
        }
        // It ended on the lowest degree within the tolerance.
        let result = app.projects.search_result(search).unwrap();
        let within = |r: &&&spline_fitter::project::OptimizationRun| r.result.report.as_ref().unwrap().max_deviation <= 1e-4;
        assert_eq!(fits.iter().filter(within).map(|r| r.spline_config.degree).min(), Some(result.spline_config.degree));
        assert_eq!(app.fit.as_ref().unwrap().degree, result.spline_config.degree);
        assert_eq!(search.control_points, result.spline_config.degree + 1);
    }
    shot(&mut h, "b_bezier_search");
    // A run's settings bring the option back.
    h.state_mut().settings.bezier = false;
    h.run_steps(2);
    let first = h.state().projects.runs()[0].run_id.clone();
    h.state_mut().load_settings(&first);
    h.run_steps(2);
    assert!(h.state().settings.bezier);
    assert_eq!((h.state().settings.degree.value.value, h.state().settings.control_points.value.value), (8, 9));
}
