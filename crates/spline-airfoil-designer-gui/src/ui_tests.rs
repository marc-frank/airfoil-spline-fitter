//! The window driven headlessly: the reference session of the
//! specification (section 21, item 17), with screenshots on request.

use std::time::Duration;

use eframe::egui;
use egui_kittest::Harness;
use spline_airfoil_designer::models::{OptimizerType, ToleranceMetric};
use spline_airfoil_designer::project::ProjectFile;

use crate::app::App;
use crate::explorer::Row;

/// The window, whose numbers have the decimal point `.` under test
/// ([`crate::locale::decimal_point`]).
pub(crate) fn harness() -> Harness<'static, App> {
    Harness::builder().with_size([1500.0, 950.0]).wgpu_setup(wgpu_setup()).build_eframe(|cc| App::new(cc))
}

/// kittest's GPU setup (a software adapter) without what made the test
/// process end now and then: on Windows only Direct3D 12 (WARP), so no
/// OpenGL instance is started on the graphics driver for every window,
/// and no debug or validation layers.
pub(crate) fn wgpu_setup() -> egui_wgpu::WgpuSetup {
    let mut setup = egui_kittest::wgpu::default_wgpu_setup();
    if let egui_wgpu::WgpuSetup::CreateNew(create) = &mut setup {
        if cfg!(windows) {
            create.instance_descriptor.backends = egui_wgpu::wgpu::Backends::DX12;
        }
        create.instance_descriptor.flags = egui_wgpu::wgpu::InstanceFlags::empty();
    }
    setup
}

/// The control column of the settings row labelled `label`, as last drawn.
fn settings_control(h: &Harness<'static, App>, label: &str) -> egui::Rect {
    h.state().settings_rows.iter().find(|(l, _)| l == label).map(|(_, r)| r.control).unwrap_or_else(|| panic!("no settings row {label:?}"))
}

/// Runs frames until the running fit (or sweep) ends.
pub(crate) fn finish(h: &mut Harness<'static, App>) {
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

/// Writes a file of `project` as it is, as File > Save project writes it.
fn save_project(project: &ProjectFile, path: &std::path::Path) {
    std::fs::write(path, spline_airfoil_designer::project::v3::project_bytes(project).unwrap()).unwrap();
}

/// The project a file holds, read as File > Open project reads it.
fn read_project(path: &std::path::Path) -> ProjectFile {
    spline_airfoil_designer::project::v3::open(std::fs::read(path).unwrap()).unwrap().finish().unwrap().project
}

/// Saves a screenshot when `SPLINE_AIRFOIL_DESIGNER_SHOTS` names a folder.
fn shot(h: &mut Harness<'static, App>, name: &str) {
    if let Some(dir) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_SHOTS") {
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
        assert_eq!(app.status, "", "nothing said yet");
        let s = &app.settings;
        assert_eq!(s.optimizer, OptimizerType::VarPro);
        assert!(!s.tolerance_goal && s.auto_tolerance && s.geometric);
        assert_eq!((s.degree.value.value, s.control_points.value.value, s.sections.value.value, s.continuity), (5, 10, 2, 3));
    }
    shot(&mut h, "1_start");
    // The reference fits are of 25 control points a section (specification
    // 21, items 11 and 17).
    h.state_mut().settings.control_points.value.set(25);
    h.run_steps(2);

    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    assert_eq!(h.state().status, "Created naca2412: 161 points in 2 sections of 81");
    assert_eq!(h.state().settings.tolerance, 1e-6);
    shot(&mut h, "2_naca");

    h.state_mut().on_fit();
    // The status line announces the fit; it starts a frame later, and its
    // progress is the Fit area's.
    assert_eq!(h.state().status, "Fitting naca2412: 2 × 25 control points, degree 5, G3 continuity");
    assert!(h.state().fitting());
    h.step();
    assert_eq!(h.state().status, "Fitting naca2412: 2 × 25 control points, degree 5, G3 continuity");
    // While it fits, the settings are disabled (as Python draws them).
    h.step();
    shot(&mut h, "2a_fitting");
    finish(&mut h);
    {
        let app = h.state();
        // How it ended, in the action's own words.
        assert!(app.status.starts_with("Fitted naca2412: 2 × 25 control points, max deviation 4.51e-06, in "), "{}", app.status);
        assert_eq!(app.status_kind, crate::messages::Kind::Ordinary);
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
    // Direct LSQ joins the sections with C continuity.
    assert!(h.state().status.starts_with("Fitting ") && h.state().status.ends_with(" 25 control points, degree 5, C2 continuity"), "{}", h.state().status);
    finish(&mut h);
    {
        let app = h.state();
        assert!(app.status.starts_with("Fitted naca2412: 2 × 25 control points, max deviation 4.31e-05, in "), "{}", app.status);
        assert_eq!(app.projects.runs().len(), 2);
        // The table says so of its run, as of the VarPro run's G3.
        let per_junction = crate::runs::COLUMNS.iter().find(|c| c.name == "Per junction").unwrap();
        let said: Vec<String> = app.projects.runs().iter().map(|r| per_junction.text(&per_junction.cell(r, Default::default()))).collect();
        assert_eq!(said, ["G3", "C2"]);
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
        assert!(app.status.starts_with("Fitted 2 runs in "), "{}", app.status);
        assert!(app.status.ends_with(". Lowest RMS deviation 8.89e-07 at 25 control points, now in the fit settings."), "{}", app.status);
        assert!(!app.settings.control_points.active);
        assert_eq!(app.settings.control_points.value.value, 25);
    }
    shot(&mut h, "5_sweep");

    // A run selected in the explorer: the state line compares with it.
    let first = h.state().projects.runs()[0].number;
    h.state_mut().select_run(Row::Run(first));
    h.run_steps(3);
    shot(&mut h, "8_selected");
    h.state_mut().explorer.columns_view = true;
    h.run_steps(3);
    shot(&mut h, "10_columns");
}

/// The empty window says how to start: the invitation (section 11 of the
/// design) takes the place of the profile and its legend strip, "Start
/// with an airfoil" over the three ways with their keys, the drop line and
/// the recent files, which the keys 1 to 5 open; the run table says what
/// it will hold. The title row and the report column stay, the column's
/// tabs saying what they will hold.
#[test]
fn the_empty_window_says_how_to_start() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(3);
    shot(&mut h, "1e_empty_hints");
    let sheet = h.state().regions.profile;
    for text in [crate::sheet::INVITATION, "Open an airfoil or a project", "Paste coordinates", "New NACA airfoil", "Or drop .dat files, a folder or a .splineairfoil file here."] {
        let r = rects_of(&h, text);
        assert!(r.iter().any(|r| sheet.contains_rect(*r)), "{text} in the sheet");
    }
    let r = h.state().regions;
    assert!(r.legend == egui::Rect::NOTHING && r.report.is_some(), "{r:?}");
    assert!(h.state().projects.runs().is_empty());
    // The NACA button opens its dialog, as Ctrl+N does.
    h.get_by_label("New NACA airfoil").click();
    h.run_steps(2);
    assert!(h.state().dialog.is_some());
    h.state_mut().dialog = None;
    h.run_steps(1);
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
        let fewest = spline_airfoil_designer::models::SplineConfig::default().minimum_control_points();
        app.settings.control_points.value.set(fewest);
        app.settings.sections.value.set(3);
    }
    h.run_steps(3);
    shot(&mut h, "6a_light_settings");
    // The section count runs the rules only; the next fit splits. The
    // status line announces what the rules changed, nothing of a cut.
    assert_eq!(h.state().status, "Continuity: lowered to G2 for 6 control points");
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
        assert!(app.status.starts_with("Fitted ") && app.status.contains(", within "), "{}", app.status);
        // At its end the plot shows the project's runs again.
        assert_eq!(app.comparison.y_label, "RMS deviation");
        // The search is a folder; each of its fits a fixed-count run of its
        // own count, the same in both sections, told apart by it.
        let file = app.projects.file.as_ref().unwrap();
        assert_eq!(file.searches.len(), 1);
        let search = &file.searches[0];
        assert_eq!((search.number, search.optimization_config.tolerance), (1, Some(2e-6)));
        let runs = app.projects.runs();
        assert!(runs.iter().all(|r| r.search == Some(search.number)));
        assert!(runs.iter().all(|r| r.optimization_config.tolerance.is_none()));
        let counts: Vec<usize> = runs.iter().map(|r| r.spline_config.num_control_points).collect();
        assert!(runs.iter().all(|r| r.result.section_counts() == vec![r.spline_config.num_control_points; 2]), "{counts:?}");
        assert!(counts.windows(2).all(|w| w[1] == w[0] + 1), "one more a fit: {counts:?}");
        let result = app.projects.search_result(search).unwrap();
        assert_eq!(result.result.section_counts(), app.fit.as_ref().unwrap().section_counts());
        assert_eq!(search.outcome.control_points, result.spline_config.num_control_points);
        // Each run keeps only its own evaluations.
        assert!(runs.iter().all(|r| !r.loss_history.is_empty()));
        let own: usize = runs.iter().map(|r| r.loss_history.len()).sum();
        assert_eq!(own, search.outcome.evaluations);
        // In the table the search is one row, closed, in its airfoil's
        // folder.
        let rows = app.run_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(app.visible_rows().len(), 2);
        assert_eq!(rows[0].1[0].1, "Search 1");
    }
    // Open, its runs follow it.
    let search = h.state().projects.searches()[0].number;
    h.state_mut().toggle_search(search, true);
    h.run_steps(2);
    assert_eq!(h.state().run_rows().len(), 1 + h.state().projects.runs().len());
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
        let selected: Vec<Row> = app.projects.selected.iter().copied().collect();
        let [Row::Run(number)] = selected[..] else { panic!("one run selected: {selected:?}") };
        assert_eq!(app.projects.shown_run, Some(number));
        assert_eq!(app.comparison.marked, vec![point]);
        let run = app.projects.run(number).unwrap();
        assert_eq!(run.spline_config.num_control_points as f64, point[0]);
        assert!(app.comparison.labels.get(last).unwrap().starts_with(&format!("Run {}: ", run.number)));
    }
    // Double-clicking a run of the search sets the sidebar to that fixed-count
    // run; the search's own row, to the tolerance search it was.
    {
        let app = h.state_mut();
        let run = app.projects.runs()[0].clone();
        app.load_settings(Row::Run(run.number));
        let s = &app.settings;
        assert!(!s.tolerance_mode() && s.control_points.value.value == run.spline_config.num_control_points);
        app.load_settings(Row::Search(search));
        let s = &app.settings;
        assert!(s.tolerance_mode() && !s.auto_tolerance && s.tolerance == 2e-6);
        // Its start count, the fewest, is the sidebar's again.
        let fewest = spline_airfoil_designer::models::SplineConfig::default().minimum_control_points();
        assert_eq!(s.control_points.value.value, fewest);
        assert!(app.status.starts_with(&format!("Applied the settings of search 1 (tolerance 2.00e-06, from {fewest} control points")), "{}", app.status);
    }
    h.run_steps(3);
    // The report shows in the report column, beside the profile.
    h.state_mut().on_report();
    h.run_steps(4);
    shot(&mut h, "6r_report");
    assert!(h.state().report_column && h.state().report_tab == 0 && h.state().regions.report.is_some());
    assert!(h.state().report_panel.as_ref().is_some_and(|r| r.title == "naca0012"));
    assert!(!h.state().modal_open(), "no window of its own");
    // The shape is a group of the report, with its chart.
    h.state_mut().store.set_bool("report/open/Shape", true);
    h.run_steps(4);
    shot(&mut h, "6s_shape");
    assert!(h.state().report_panel.as_ref().is_some_and(|r| r.shape.is_some()));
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
    assert!(h.state().status.starts_with("Fitted naca0012: 3 × 6 control points, max deviation "), "{}", h.state().status);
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
        ("d_about", Dialog::about()),
    ] {
        h.state_mut().dialog = Some(dialog);
        h.run_steps(3);
        shot(&mut h, name);
        h.state_mut().dialog = None;
    }
    h.state_mut().on_report();
    h.run_steps(4);
    shot(&mut h, "d_report");
    assert!(h.state().regions.report.is_some() && h.state().report_tab == 0);
}

/// Where the nodes named `label` are (those with a place on screen).
fn rects_of(h: &Harness<'static, App>, label: &str) -> Vec<egui::Rect> {
    use egui_kittest::kittest::{NodeT, Queryable};
    h.query_all_by_label(label)
        .filter_map(|n| n.accesskit_node().bounding_box())
        .map(|b| egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
        .collect()
}

/// The settings column's Live preview: its three cells (Minimal, Moderate,
/// Detailed) as one rect.
fn live_preview(h: &Harness<'static, App>) -> egui::Rect {
    let side = h.state().sidebar_rect;
    crate::job::LiveMode::LABELS
        .iter()
        .map(|label| rects_of(h, label).into_iter().find(|r| side.contains(r.center())).unwrap_or_else(|| panic!("{label} in the settings column")))
        .reduce(|a, b| a.union(b))
        .unwrap()
}

/// Wheels the report column down, a little at a time, until the text
/// `label` is in view in `area`; where it is.
fn wheel_into_view(h: &mut Harness<'static, App>, area: egui::Rect, label: &str) -> egui::Rect {
    for _ in 0..40 {
        if let Some(r) = rects_of(h, label).into_iter().find(|r| area.contains_rect(*r)) {
            return r;
        }
        h.input_mut().events.push(egui::Event::PointerMoved(area.center()));
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -1.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(12);
    }
    panic!("{label} not in view in {area:?}");
}

/// The cell of the Run column of the log that reads `label`, in points.
fn run_cell(h: &Harness<'static, App>, label: &str) -> Option<egui::Rect> {
    use egui_kittest::kittest::Queryable;
    let ppp = h.ctx.pixels_per_point();
    let table = h.state().explorer.table_rect;
    h.query_all_by_label(label)
        .map(|n| egui::Rect::from_min_max((n.rect().min.to_vec2() / ppp).to_pos2(), (n.rect().max.to_vec2() / ppp).to_pos2()))
        .find(|r| table.contains(r.center()) && r.left() < table.left() + 80.0)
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
    // The strip is under the profile: the popover opens upward, over the
    // profile, its left edge on its arrow's.
    let popover = h.ctx.memory(|m| m.area_rect(egui::Id::unique("comb_settings"))).expect("the popover");
    let arrow = rects_of(&h, "Curvature comb settings").into_iter().find(|r| h.state().regions.legend.contains(r.center())).unwrap();
    assert!(popover.bottom() <= arrow.top() + 0.5 && h.state().regions.profile.contains(popover.center()), "{popover:?} over {arrow:?}");
    assert!((popover.left() - arrow.left()).abs() < 0.5, "{popover:?} {arrow:?}");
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

/// The runs chart (the log's Chart view) reads "Y axis, X axis" left to
/// right, the x axis at the right; the convergence chart's choices are
/// under it in the report's Solver group: X axis [Iterations | Time], then
/// Log scale. (Today's plot headers, moved by the Logbook frame.)
#[test]
fn the_x_axis_choice_is_at_the_right() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_log_view(2);
    h.run_steps(3);
    let combo = |h: &Harness<'static, App>, name: &str| h.get_by_role_and_label(Role::ComboBox, name).rect();
    let (y, x) = (combo(&h, "Y axis"), combo(&h, "X axis"));
    let log = h.state().regions.log.unwrap();
    assert!(log.contains_rect(y) && log.contains_rect(x) && y.right() < x.left(), "{y:?} {x:?}");
    shot(&mut h, "c_chart_view");
    // The convergence chart's choices, in the report column.
    let column = h.state().regions.report.unwrap();
    let log_scale = wheel_into_view(&mut h, column, "Both");
    let iterations = rects_of(&h, "Iterations").into_iter().find(|r| column.contains_rect(*r)).expect("Iterations over the Log scale choice");
    assert!(column.contains_rect(log_scale) && iterations.bottom() <= log_scale.top(), "{iterations:?} {log_scale:?}");
}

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
    // In the order of what they show, in the legend strip under the
    // profile, one row.
    let texts = ["Curve", "Control polygon", "Knots", "Curvature comb", "Curvature points", "Deviation"];
    let legend = h.state().regions.legend;
    let in_legend = |h: &Harness<'static, App>, t: &str| rects_of(h, t).into_iter().find(|r| legend.contains(r.center())).unwrap();
    let rects: Vec<egui::Rect> = texts.iter().map(|t| in_legend(&h, t)).collect();
    for (text, r) in texts.iter().zip(&rects) {
        assert!(legend.contains_rect(*r), "{text}: {r:?} in {legend:?}");
    }
    for pair in rects.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        assert!(b.top() == a.top() && b.left() > a.right(), "{a:?} then {b:?}");
    }
    shot(&mut h, "t_plot_toggles");

    let curve = in_legend(&h, "Curve").center();
    click_at(&mut h, curve.x, curve.y);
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
    click_at(&mut h, curve.x, curve.y);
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
    let text = format!("v{}", spline_airfoil_designer::VERSION);
    let (version, help) = (h.get_by_label(&text).rect(), h.get_by_label("Help").rect());
    assert!(version.right() > 1500.0 - 12.0 && version.left() > help.right(), "{version:?}");
    assert!((version.center().y - help.center().y).abs() < 1.0, "{version:?} {help:?}");
    assert!(!h.state().updates.asked && h.state().dialog.is_none());
    shot(&mut h, "u_version");
    h.get_by_label(&text).click();
    h.run_steps(3);
    assert!(h.state().updates.asked, "the answer will be said");
    assert_eq!(h.state().status, "Checking for updates");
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
        name: "SplineAirfoilDesigner-9.9.9-windows-x64.msi".into(),
        url: "https://github.com/marc-frank/SplineAirfoilDesigner/releases/download/v9.9.9/SplineAirfoilDesigner-9.9.9-windows-x64.msi".into(),
        size: 4_700_000,
        kind: Kind::Msi,
    };
    let release = Release { version: "9.9.9".into(), notes: notes.into(), file: Some(file) };
    h.state_mut().updates.latest = Some(release.clone());
    h.run_steps(3);
    // At the right end of the bar, left of the version, on the line of the menus.
    let (button, help) = (h.get_by_label("Update to 9.9.9").rect(), h.get_by_label("Help").rect());
    let version = h.get_by_label(format!("v{}", spline_airfoil_designer::VERSION).as_str()).rect();
    assert!(button.right() <= version.left() && version.left() - button.right() < 12.0 && button.left() > help.right(), "{button:?} {version:?}");
    assert!((button.center().y - help.center().y).abs() < 1.0, "{button:?} {help:?}");
    shot(&mut h, "u_menu_bar");

    h.get_by_label("Update to 9.9.9").click();
    h.run_steps(3);
    assert!(matches!(h.state().dialog, Some(Dialog::Update(_))));
    let said = format!("SplineAirfoilDesigner 9.9.9 is available. This is {}.", spline_airfoil_designer::VERSION);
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
    let project = h.state().projects.file.clone().unwrap();
    save_project(&project, &whole);
    let text = std::fs::read_to_string(&whole).unwrap();
    // A run's knots, written out: open uniform knots go without saying, and
    // a curve read without them has those of its control points.
    let knots = |k: usize| serde_json::json!(project.runs[k].result.section_knots);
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
        let curve = &mut json["airfoils"][0]["runs"][0]["curve"];
        curve["knots"] = knots(0);
        let points = curve["points"][0].as_array_mut().unwrap();
        points.truncate(points.len() - 2);
    });
    assert!(short.contains(": airfoil 1 (naca2412), run 1 curve: section 1 is no curve of degree 5"), "{short}");
    // A knot vector missing.
    let fewer = damaged("fewer.asfproj", &|json| {
        let curve = &mut json["airfoils"][0]["runs"][1]["curve"];
        curve["knots"] = knots(1);
        curve["knots"].as_array_mut().unwrap().pop();
    });
    assert_eq!(fewer, "Cannot open fewer.asfproj: airfoil 1 (naca2412), run 2 curve: it has 2 sections of control points but not as many knot vectors.");
    // No knots, and too few control points for the degree. Run 1 deleted:
    // the run is named by its number, not by its place in the file.
    let few = damaged("few.asfproj", &|json| {
        let runs = json["airfoils"][0]["runs"].as_array_mut().unwrap();
        let curve = &mut runs[1]["curve"];
        curve.as_object_mut().unwrap().remove("knots");
        curve["points"][0].as_array_mut().unwrap().truncate(6);
        runs.remove(0);
    });
    assert!(few.starts_with("Cannot open few.asfproj: airfoil 1 (naca2412), run 2 curve: section 1 is no curve of degree 5"), "{few}");
    // The file as saved opens.
    let mut sound = harness();
    assert!(sound.state_mut().open_project(&whole));
    sound.run_steps(3);
    assert_eq!(sound.state().projects.runs().len(), 2);
}

/// A saved report is shown as it was measured, at once: a measure it
/// holds is never taken again (a held count, here one less than the curve
/// has, stays). What it lacks (the inflections, a junction's size, the
/// shape, the worst point, as of a file written before they were kept)
/// is measured when it is shown, and the panel's report is the stored one
/// with those.
#[test]
fn a_saved_report_is_shown_as_saved_and_gets_what_it_lacks() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let report = |h: &Harness<'static, App>| h.state().fit.as_ref().unwrap().report.clone().unwrap();
    let measured = report(&h);
    assert!(!measured.lacks_curvature() && !measured.lacks_shape() && measured.worst_point.is_some());
    let app = h.state_mut();
    let stored = app.fit.as_mut().unwrap().report.as_mut().unwrap();
    let f = stored.fairness.as_mut().unwrap();
    f.curvature_extrema -= 1;
    f.inflections = None;
    f.junctions[0].size = None;
    (stored.shape, stored.shape_measured, stored.worst_point) = (None, false, None);
    app.report_panel = None;
    app.on_report();
    h.run_steps(3);
    let shown = &h.state().report_panel.as_ref().unwrap().report;
    let mut expected = measured.clone();
    expected.fairness.as_mut().unwrap().curvature_extrema -= 1;
    assert!(shown.same(&expected), "{shown:?}");
    assert_eq!(report(&h).fairness, expected.fairness);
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
    // Wait for the fit's thread to end, however busy the machine is.
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    loop {
        match h.state().running.as_ref().expect("the sweep runs") {
            crate::fitting::Running::Sweep(job, _) if job.finished() => break,
            crate::fitting::Running::Sweep(..) => {}
            _ => panic!("a sweep runs"),
        }
        assert!(std::time::Instant::now() < deadline, "the first fit of the sweep never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    h.state().running.as_ref().expect("the sweep runs").cancel();
    finish(&mut h);
    let app = h.state();
    assert_eq!(app.projects.runs().len(), 1, "the fit that had ended is kept, no other started");
    assert!(app.status.starts_with("Cancelled the sweep after 1 run in "), "{}", app.status);
}

/// Cancel stops a single fit at once; a job of several fits (a sweep, a
/// tolerance search) asks first, and goes on while it asks. Keep fitting
/// (also Esc, the default) leaves it running; Cancel sweep ends it.
#[test]
fn cancel_asks_before_ending_a_job_of_several_fits() {
    use crate::dialogs::Dialog;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let asking = |h: &Harness<'static, App>| matches!(h.state().dialog, Some(Dialog::CancelJob));
    let cancelled = |h: &Harness<'static, App>| h.state().running.as_ref().is_some_and(|r| r.live().cancelled());
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(2);
    h.state_mut().settings.control_points.value.set(60);
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    h.run_steps(2);
    // A single fit: Esc stops it, nothing is asked.
    h.state_mut().on_fit();
    h.run_steps(2);
    assert!(h.state().fitting());
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(!asking(&h), "a single fit is not asked about");
    finish(&mut h);
    assert!(h.state().status.starts_with("Cancelled "), "{}", h.state().status);

    // A sweep: Esc asks.
    {
        let s = &mut h.state_mut().settings;
        s.degree.value.set(3);
        s.degree.toggle(true);
        s.degree.end.set(9);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    h.run_steps(2);
    assert!(matches!(h.state().running, Some(crate::fitting::Running::Sweep(..))));
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(asking(&h), "Esc asks before a sweep is cancelled");
    assert!(!cancelled(&h), "the sweep goes on while it asks");
    assert!(h.query_by_label_contains("of 7 runs are fitted. Cancelling stops the sweep; the runs fitted so far are kept.").is_some());
    assert!(h.query_by_role_and_label(Role::Button, "Cancel sweep").is_some());
    shot(&mut h, "cancel_sweep_asked");
    // Esc on the question keeps fitting: a second Esc ends nothing.
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(!asking(&h) && h.state().fitting() && !cancelled(&h), "Esc keeps fitting");
    // Keep fitting, from the Fit area's Cancel.
    h.state_mut().on_cancel();
    h.run_steps(2);
    assert!(asking(&h));
    h.get_by_role_and_label(Role::Button, "Keep fitting").click();
    h.run_steps(2);
    assert!(!asking(&h) && h.state().fitting() && !cancelled(&h), "Keep fitting leaves it running");
    // Enter presses the default, Keep fitting.
    h.state_mut().on_cancel();
    h.run_steps(2);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(!asking(&h) && h.state().fitting() && !cancelled(&h), "Enter keeps fitting");
    // Cancel sweep ends it.
    h.state_mut().on_cancel();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Cancel sweep").click();
    h.run_steps(1);
    assert!(!asking(&h));
    finish(&mut h);
    assert!(h.state().status.starts_with("Cancelled the sweep"), "{}", h.state().status);

    // A tolerance search asks too.
    h.state_mut().settings.degree.toggle(false);
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = true;
        s.auto_tolerance = false;
        s.tolerance = 1e-12;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    h.run_steps(3);
    assert!(h.state().fitting());
    h.state_mut().on_cancel();
    h.run_steps(2);
    assert!(asking(&h) && !cancelled(&h));
    assert!(h.query_by_label_contains("The tolerance search has made ").is_some());
    h.get_by_role_and_label(Role::Button, "Cancel search").click();
    h.run_steps(1);
    finish(&mut h);
    assert!(!asking(&h));
}

/// A project of NACA airfoils, one per code (41 points a side), none
/// fitted, the last on screen; Fit spline set to 10 control points.
fn naca_airfoils(codes: &[&str]) -> (Harness<'static, App>, Vec<spline_airfoil_designer::project::AirfoilKey>) {
    let mut h = harness();
    for code in codes {
        h.state_mut().new_naca_airfoil(code, 41, true);
        h.run_steps(2);
    }
    h.state_mut().settings.control_points.value.set(10);
    h.run_steps(2);
    let ids = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    (h, ids)
}

/// Fitting several airfoils asks before Cancel ends it ("Cancel
/// fitting", counting the airfoils), and goes on while it asks; when it
/// ends meanwhile, the question closes. Cancel fitting ends it, the runs
/// fitted so far kept.
#[test]
fn fitting_several_airfoils_asks_before_it_is_cancelled() {
    use crate::dialogs::Dialog;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    for code in ["0012", "2412", "4415"] {
        h.state_mut().new_naca_airfoil(code, 81, true);
        h.run_steps(2);
    }
    h.state_mut().settings.control_points.value.set(10);
    h.run_steps(2);
    let ids: Vec<_> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    h.state_mut().fit_airfoils(false);
    assert!(matches!(h.state().running, Some(crate::fitting::Running::Airfoils(..))));
    h.state_mut().on_cancel();
    assert!(matches!(h.state().dialog, Some(Dialog::CancelJob)), "Cancel asks");
    h.run_steps(2);
    if h.state().fitting() {
        assert!(h.query_by_label_contains("of 3 airfoils are fitted. Cancelling stops the others; the runs fitted so far are kept.").is_some());
        assert!(h.query_by_role_and_label(Role::Button, "Cancel fitting").is_some());
        shot(&mut h, "cancel_fitting_asked");
    }
    // Not answered: the job goes on to its end, which closes the question.
    finish(&mut h);
    assert!(h.state().dialog.is_none(), "the job's end closes the question");
    assert!(h.state().status.starts_with("Fitted 3 airfoils in "), "{}", h.state().status);
    assert_eq!(h.state().projects.runs().len(), 3);

    // Answered: Cancel fitting stops the others. The busy button first
    // says what it stops.
    h.state_mut().settings.control_points.value.set(60);
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    h.run_steps(2);
    h.state_mut().fit_airfoils(false);
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Cancel").hover();
    h.run_steps(40);
    assert!(h.state().fitting(), "the first airfoil's fit takes longer");
    assert!(h.query_by_label("Stop fitting the airfoils (Esc)").is_some(), "the busy button's tooltip");
    shot(&mut h, "fit_all_busy");
    h.state_mut().on_cancel();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Cancel fitting").click();
    h.run_steps(1);
    finish(&mut h);
    let app = h.state();
    assert!(app.status.starts_with("Cancelled after ") && app.status.ends_with(" of 3 airfoils fitted"), "{}", app.status);
    // The fits so far are kept (the one it stopped too, as a sweep keeps
    // it), in the log's order; the others were not fitted.
    let added: Vec<_> = app.projects.runs()[3..].iter().map(|r| r.airfoil).collect();
    assert!((1..3).contains(&added.len()) && added == ids[..added.len()], "{added:?}");
}

/// A sweep fits every airfoil with its whole sweep: 3 airfoils × 12
/// combinations are 36 runs, counted so in the Fit area and the question.
#[test]
fn a_sweep_over_several_airfoils_counts_its_runs() {
    use egui_kittest::kittest::Queryable;
    let (mut h, ids) = naca_airfoils(&["0012", "2412", "4415"]);
    {
        let s = &mut h.state_mut().settings;
        s.control_points.toggle(true);
        s.control_points.end.set(21);
    }
    h.run_steps(2);
    h.state_mut().fit_airfoils(false);
    h.run_steps(2);
    let progress = h.state().running.as_ref().map(|r| r.progress());
    assert!(matches!(progress, Some(crate::fitting::Progress::Steps { of: 36, .. })), "{progress:?}");
    assert!(h.state().running.as_ref().unwrap().doing().starts_with("Fitting naca0012, the 1st of 3 airfoils: 10 control points."), "{}", h.state().running.as_ref().unwrap().doing());
    h.state_mut().on_cancel();
    h.run_steps(2);
    if h.state().fitting() {
        assert!(h.query_by_label_contains("of 36 runs are fitted. Cancelling stops the others; the runs fitted so far are kept.").is_some());
        shot(&mut h, "fit_all_sweep_asked");
    }
    h.state_mut().dialog = None;
    finish(&mut h);
    let app = h.state();
    assert!(app.status.starts_with("Fitted 3 airfoils in "), "{}", app.status);
    assert_eq!(app.projects.runs().len(), 36);
    for key in &ids {
        assert_eq!(app.projects.runs().iter().filter(|r| r.airfoil == *key).count(), 12);
    }
    // The airfoil on screen shows its best run of the twelve.
    let shown = app.projects.shown().unwrap();
    assert_eq!(shown.airfoil, ids[2]);
    let best = app.projects.runs().iter().filter(|r| r.airfoil == ids[2]).map(|r| r.result.rms_deviation()).fold(f64::INFINITY, f64::min);
    assert_eq!(shown.result.rms_deviation(), best);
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
    let points = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(41);
    let lines: String = points.iter().map(|p| format!("{:.6} {:.6}\n", p.x, p.y)).collect();
    let dropped = dir.path().join("dropped.dat");
    std::fs::write(&dropped, format!("NACA 0012\n{lines}")).unwrap();

    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().dialog = Some(Dialog::about());
    h.run_steps(3);
    // A shortcut: Ctrl+B would hide the sidebar, Ctrl+N open another dialog.
    key(&mut h, egui::Key::B, egui::Modifiers::COMMAND);
    key(&mut h, egui::Key::N, egui::Modifiers::COMMAND);
    assert!(h.state().sidebar_visible);
    assert!(matches!(h.state().dialog, Some(Dialog::About { .. })));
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
    load_offered(&mut h);
    assert_eq!(h.state().projects.airfoils().len(), 2);
    key(&mut h, egui::Key::B, egui::Modifiers::COMMAND);
    assert!(!h.state().sidebar_visible);

    // A project read while a fit was started behind its dialog does not
    // open: the fit's run belongs to the project that is open.
    h.state_mut().on_fit();
    finish(&mut h);
    let saved = dir.path().join("other.asfproj");
    save_project(h.state().projects.file.as_ref().unwrap(), &saved);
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
    assert_eq!(behind.state().status, "Cancel the fit first (Esc) to open a file");
    finish(&mut behind);
    let app = behind.state();
    assert_eq!(app.projects.airfoils().iter().map(|a| a.outline.name.clone()).collect::<Vec<_>>(), ["NACA 4415"]);
    assert_eq!(app.projects.runs().len(), 1);
    assert_eq!(app.projects.airfoil_name(app.projects.runs()[0].airfoil), "naca4415");

    // The empty window's recent files: the key 1 opens none behind a
    // dialog, though nothing in the dialog has the keys (as after a
    // click on its background).
    let mut empty = harness();
    empty.state_mut().store.set_recent_files(&["Z:/no/such/one.dat".to_string()]);
    empty.run_steps(3);
    empty.state_mut().dialog = Some(Dialog::about());
    empty.run_steps(3);
    empty.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    empty.run_steps(1);
    let status = empty.state().status.clone();
    key(&mut empty, egui::Key::Num1, egui::Modifiers::NONE);
    empty.run_steps(2);
    assert_eq!(empty.state().status, status, "no recent file opens behind the dialog");
    // Closed, the key opens it.
    empty.state_mut().dialog = None;
    empty.run_steps(2);
    key(&mut empty, egui::Key::Num1, egui::Modifiers::NONE);
    empty.run_steps(2);
    assert!(empty.state().status.contains("Z:/no/such/one.dat"), "{}", empty.state().status);
}

/// The log's top row keeps its parts apart at every window width: the
/// filter takes what the others leave, and keeps 240 for a comparison as
/// the project's name, then the view's segments, give way (Logbook
/// section 5: the name drops first, then the view becomes a dropdown),
/// down to 911 wide (1366 x 768 at 150 %).
/// (Today's plot headers are gone with the bottom blocks; this checks the
/// row that took their place.)
#[test]
fn plot_headers_do_not_overlap_when_narrow() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    for (width, named, segmented) in [(1500.0, true, true), (1366.0, true, true), (1280.0, true, true), (911.0, false, false), (880.0, false, false)] {
        let mut h = harness();
        h.set_size(egui::vec2(width, 800.0));
        h.run_steps(4);
        let log = h.state().regions.log.unwrap();
        let top = egui::Rect::from_min_size(log.min, egui::vec2(log.width(), 30.0));
        let in_top = |h: &Harness<'static, App>, name: &str| rects_of(h, name).into_iter().find(|r| top.contains(r.center()));
        assert_eq!(h.query_all_by_label("No project").any(|n| top.contains(n.rect().center())), named, "{width}: the name");
        let views: &[&str] = if segmented { &["Rows", "Columns", "Chart"] } else { &["Log view"] };
        let mut parts: Vec<egui::Rect> = ["Invert", "Delete", "Load settings", "Copy", "Hide the project explorer"]
            .iter()
            .chain(views)
            .map(|name| in_top(&h, name).unwrap_or_else(|| panic!("{width}: {name}")))
            .collect();
        assert_eq!(in_top(&h, "Columns").is_some(), segmented, "{width}: the view's segments");
        let filter = h.get_all_by_role(Role::TextInput).map(|n| n.rect()).find(|r| top.contains(r.center())).expect("the filter");
        // At the minimum window nothing more gives way: a few points less.
        let least = if width >= 911.0 { 240.0 } else { 220.0 };
        assert!(filter.width() >= least, "{width}: the filter is {} wide", filter.width());
        parts.push(filter);
        for (i, a) in parts.iter().enumerate() {
            assert!(top.contains_rect(*a), "{width}: {a:?} in {top:?}");
            for b in &parts[i + 1..] {
                assert!(!a.shrink(0.5).intersects(b.shrink(0.5)), "{width}: {a:?} over {b:?}");
            }
        }
        if width == 1366.0 {
            shot(&mut h, "n_narrow_headers");
        }
    }
}

#[test]
fn a_sweep_ends_on_its_best_run() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        // More smoothing fits worse: the first step is the best.
        let smoothing = &mut h.state_mut().settings.smoothing;
        smoothing.value = 5e-12;
        smoothing.toggle(true);
        smoothing.end = 2.5e-9;
        smoothing.step = 1.245e-9;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let app = h.state();
    assert!(app.status.starts_with("Fitted 3 runs in "), "{}", app.status);
    let runs = app.projects.runs();
    let deviations: Vec<f64> = runs.iter().map(|r| r.result.rms_deviation()).collect();
    assert!(deviations[0] < deviations[1] && deviations[1] < deviations[2], "{deviations:?}");
    let shown = app.projects.shown().expect("a run is shown");
    assert_eq!(shown.number, runs[0].number, "the best run, not the last step");
    assert_eq!(app.fit.as_ref(), Some(&shown.result));
    assert_eq!(shown.optimization_config.smoothing_weight, 5e-12);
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
    assert!(matches!(dialog, Dialog::Naca(crate::dialogs::Naca { per_side: 100_000, .. })));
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
    // Its file is of format 3 now: a later Save does not ask to convert it.
    let read_version = h.state().projects.file.as_ref().unwrap().read_version.clone();
    assert_eq!(read_version.as_deref(), Some(spline_airfoil_designer::project::v3::FORMAT_VERSION));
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

/// What the mistakes window's preview shows for `parsed` placed in
/// `frame`: of the whole file first, then zoomed to each mistake in turn.
/// Checks, for every mistake, that the points it removes are in view with
/// other points of the outline around them, zoomed in where the mistake is
/// small; and gives the range shown of the whole file. The points are
/// where they load, with every correction.
#[cfg(test)]
fn zoom_to_every_mistake(h: &mut Harness<'static, App>, parsed: spline_airfoil_designer::io::ParsedAirfoil, frame: spline_airfoil_designer::io::LoadFrame, name: &str) -> egui_plot::PlotBounds {
    use crate::dialogs::{Dialog, ReadReport};
    let placement = parsed.placement(&vec![true; parsed.cleanup.findings.len()], frame);
    let points: Vec<spline_airfoil_designer::Vec2> = parsed.read_points.iter().map(|&q| placement.apply(q)).collect();
    let all = crate::plots::bounds_of(points.iter().map(|q| [q.x, q.y])).unwrap();
    let span = all.width().max(all.height());
    let list = parsed.cleanup.findings.clone();
    assert!(!list.is_empty(), "{name}: a file with mistakes");
    h.state_mut().dialog = Some(Dialog::ReadReport(ReadReport::new(parsed, name, name, name, "", "Opened").in_frame(frame)));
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
    let inside = |b: &egui_plot::PlotBounds, q: &spline_airfoil_designer::Vec2| q.x >= b.min()[0] && q.x <= b.max()[0] && q.y >= b.min()[1] && q.y <= b.max()[1];
    let whole = shown(h);
    assert!(points.iter().all(|q| inside(&whole, q)), "{name}: the whole file is in view");
    for (i, f) in list.iter().enumerate() {
        toggle(h, i);
        let zoomed = shown(h);
        let missing = f.removes.iter().filter(|&&k| !inside(&zoomed, &points[k])).count();
        assert_eq!(missing, 0, "{name} mistake {i} ({:?}): {missing} of its {} points are not in view", f.mistake, f.removes.len());
        // Clear of the frame, also a point that sticks out of the outline:
        // the zoom adds a tenth of what it frames on each side, a twelfth
        // of the view at least.
        let (wide, tall) = (zoomed.width(), zoomed.height());
        let clear = |q: &spline_airfoil_designer::Vec2| {
            let (x, y) = (q.x - zoomed.min()[0], q.y - zoomed.min()[1]);
            x >= 0.08 * wide && wide - x >= 0.08 * wide && y >= 0.08 * tall && tall - y >= 0.08 * tall
        };
        assert!(f.removes.iter().all(|&k| clear(&points[k])), "{name} mistake {i} ({:?}): at the edge of {zoomed:?}", f.mistake);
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

/// The preview of the mistakes window draws the points where they load:
/// as the file has them by default (not scaled to a unit chord, moved or
/// turned), at unit chord and level with Normalize and Align; and a click
/// on a mistake zooms to it: the mistake is in view with the outline
/// around it, whatever the mistake and wherever the file's airfoil lies.
#[test]
fn the_mistakes_preview_shows_what_loads_and_zooms_to_each_mistake() {
    use spline_airfoil_designer::io::{parse_airfoil_text, LoadFrame, Mistake};
    let naca = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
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
        // One that sticks out of the lower side: the farthest of what the
        // zoom takes in.
        // Pushed a twentieth of the chord along the outward normal (to the
        // right of the way the points run).
        ("a point that sticks out", Box::new(move |v| {
            let (k, chord) = (le + 20, (v[0].0 - v[le].0).hypot(v[0].1 - v[le].1));
            let (dx, dy) = (v[k + 1].0 - v[k - 1].0, v[k + 1].1 - v[k - 1].1);
            let d = dx.hypot(dy);
            v[k] = (v[k].0 + 0.05 * chord * dy / d, v[k].1 - 0.05 * chord * dx / d);
        }), |m| *m == Mistake::Spike),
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
            let placed = LoadFrame { normalize: true, align: true };
            for frame in [LoadFrame::default(), placed] {
                let whole = zoom_to_every_mistake(&mut h, parsed.clone(), frame, &name);
                // By default in the file's coordinates: the range shown is
                // where the file's airfoil is, not a unit chord at the
                // origin; placed, it is the unit chord.
                let (x, y) = if frame == placed { (0.5, 0.0) } else { to_file(0.5, 0.0) };
                assert!(whole.min()[0] < x && x < whole.max()[0] && whole.min()[1] < y && y < whole.max()[1], "{name}, {frame:?}: {whole:?}");
                if frame == placed {
                    assert!(whole.width().max(whole.height()) < 2.0, "{name}: {whole:?}");
                }
            }
        }
    }
    shot(&mut h, "m_mistakes_done");
}

/// The same for every file of a folder of airfoils that holds mistakes:
/// `SPLINE_AIRFOIL_DESIGNER_AIRFOILS=<folder> cargo test -- --ignored every_mistake_of_a_library`.
/// (SPLINE_AIRFOIL_DESIGNER_LIBRARY names the library's project file, which the
/// tests of projects read.)
#[test]
#[ignore = "reads a folder of airfoil files"]
fn the_zoom_shows_every_mistake_of_a_library() {
    let Some(dir) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_AIRFOILS") else { panic!("SPLINE_AIRFOIL_DESIGNER_AIRFOILS names no folder") };
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "dat")).collect();
    names.sort();
    let mut h = harness();
    h.run_steps(2);
    let (mut files, mut mistakes) = (0, 0);
    for path in names {
        let Ok(Some(parsed)) = spline_airfoil_designer::io::parse_airfoil_file(&path) else { continue };
        if parsed.cleanup.findings.is_empty() {
            continue;
        }
        files += 1;
        mistakes += parsed.cleanup.findings.len();
        zoom_to_every_mistake(&mut h, parsed, spline_airfoil_designer::io::LoadFrame::default(), &path.file_name().unwrap().to_string_lossy());
    }
    println!("{files} files with mistakes, {mistakes} mistakes: each in view when zoomed to");
    assert!(files > 0);
}

/// The report column's Points tab has the tables of points: the
/// coordinates of the airfoil on screen, and the control points of the fit
/// on screen, a table a section, chosen by [Data | Control points]. They
/// list them as text that can be copied; the tab and the choice are kept
/// between sessions. (Today's explorer tabs Coordinates and Control points,
/// moved by the Logbook frame.)
#[test]
fn the_report_has_tables_of_the_points() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(3);
    assert_eq!(h.state().report_tab, 0);
    // The tabs stand in the report column's tab row, left of each other.
    let column = h.state().regions.report.expect("the report column at 1500 x 950");
    let tab = |h: &Harness<'static, App>, name: &str| {
        h.get_all_by_label(name).map(|n| n.rect()).find(|r| column.contains(r.center()) && r.bottom() <= column.top() + 30.5).unwrap()
    };
    let (report, points) = (tab(&h, "Report"), tab(&h, "Points"));
    assert!(report.right() < points.left() && (report.center().y - points.center().y).abs() < 0.5, "{report:?} {points:?}");
    let at = points.center();
    click_at(&mut h, at.x, at.y);
    assert_eq!(h.state().report_tab, 1);
    let choice = |h: &Harness<'static, App>, name: &str| h.get_all_by_label(name).map(|n| n.rect()).find(|r| column.contains(r.center())).unwrap();
    assert!(choice(&h, "Data").right() <= choice(&h, "Control points").left() + 1.0);

    // Nothing loaded: each table says what will be there, and has no rows to copy.
    for (index, hint) in [(1, "Open or create an airfoil to see its coordinates"), (2, "Fit the airfoil to see the control points of its curve")] {
        let table = h.state_mut().point_table(index);
        assert_eq!((table.len(), table.hint, table.about.as_str()), (0, hint, ""));
    }
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    // The tab shows the airfoil's coordinates, as it is loaded.
    assert_eq!(h.state().point_kind, 0);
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
    let table_top = h.state().explorer.points_rect.top();
    assert!((first.top() - table_top - 29.0).abs() < 1.0, "{first:?} in a table from {table_top}");
    assert!((second.top() - first.bottom()).abs() < 0.5);
    shot(&mut h, "e_coordinates");
    // As text: the heads, then a line a point, tab separated.
    let text = table.text();
    assert!(text.starts_with("Point\tx\ty\n1\t1.000000\t0.000000\n2\t"), "{}", &text[..60]);
    assert_eq!(text.lines().count(), 82);

    // The control points: none before a fit, then those of the fit on
    // screen, a table a section under its title.
    let at = choice(&h, "Control points").center();
    click_at(&mut h, at.x, at.y);
    assert_eq!(h.state().point_kind, 1);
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
    // Copy is a glyph at the top right of the column, in its tab row over
    // the table it copies: not a worded button under it, and the table
    // reaches down to the column's end.
    // (The log has a Copy of its own, for its runs.)
    let copy = h.get_all_by_label("Copy").map(|n| n.rect()).find(|r| column.contains(r.center())).unwrap();
    let (panel, about) = (h.state().explorer.points_rect, h.get_by_label(table.about.as_str()).rect());
    assert!(copy.bottom() <= column.top() + 30.5 && column.contains(copy.center()), "{copy:?} in the tab row of {column:?}");
    assert!((copy.width() - 26.0).abs() < 0.5 && (copy.height() - 26.0).abs() < 0.5, "{copy:?}");
    assert!(about.bottom() <= panel.top() + 0.5 && (about.left() - panel.left()).abs() < 1.0, "{about:?} over {panel:?}");
    assert!(column.bottom() - panel.bottom() < 16.0 && panel.bottom() < column.bottom(), "{panel:?} down to the column's end {column:?}");
    shot(&mut h, "e_control_points");
    // A click copies the table, and the glyph says so for a moment.
    h.get_all_by_label("Copy").find(|n| column.contains(n.rect().center())).unwrap().click();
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
    assert!(h.query_by_label("Copied").is_some() && !h.query_all_by_label("Copy").any(|n| column.contains(n.rect().center())));
    assert_eq!(h.state().status, "Copied 20 control points");
    shot(&mut h, "e_copied");
    h.run_steps(12);
    assert!(h.query_all_by_label("Copy").any(|n| column.contains(n.rect().center())) && h.query_by_label("Copied").is_none(), "the glyph again");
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

    // The tab and the choice are kept, and the runs are where they were.
    assert_eq!((h.state().store.int("report/tab", 0), h.state().store.int("report/points", 0)), (1, 1));
    h.state_mut().set_report_tab(0);
    h.run_steps(2);
    let log = h.state().regions.log.unwrap();
    assert!(rects_of(&h, "Load settings").iter().any(|r| log.contains(r.center())));
    assert_eq!(h.state().projects.runs().len(), 2);
}

/// Stepping through the runs with the arrow keys, or by clicking them,
/// leaves the table where it is scrolled to sideways: the run that becomes
/// current is brought into view along the runs only. In the Columns view,
/// where the runs lie side by side, it is the settings that stay put.
#[test]
fn stepping_through_the_runs_does_not_move_the_table_sideways() {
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
    // The log followed the sweep to its last run; back to the first.
    h.state_mut().explorer.scroll_to[1] = Some(0.0);
    h.run_steps(2);
    let cell = run_cell(&h, "1").expect("run 1 in the Run column");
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
    // In the Columns view the runs lie side by side, and the settings stay
    // where they are.
    h.state_mut().explorer.columns_view = true;
    h.run_steps(3);
    let settings = h.state().explorer.scrolled_across;
    let mut along = 0.0f32;
    for step in 0..30 {
        key(&mut h, egui::Key::ArrowRight, egui::Modifiers::NONE);
        h.run_steps(3);
        assert_eq!(h.state().explorer.scrolled_across, settings, "step {step}, in the Columns view: the settings moved");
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
    // Tall enough for both sections' control points in the report column.
    let mut h = harness_of(1500.0, 1200.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    for count in [10, 12] {
        h.state_mut().settings.control_points.value.set(count);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
    }

    // The coordinates, in the report's Points tab: a cell, then a block
    // from it.
    h.state_mut().set_report_tab(1);
    h.state_mut().set_point_kind(0);
    h.run_steps(3);
    let table = h.state_mut().point_table(1);
    let rows = table.tables[0].1.clone();
    let row = |h: &Harness<'static, App>, k: usize| h.get_by_label(rows[k].join(" ").as_str()).rect();
    // Where the columns stand: the heads end where their numbers do.
    let left = h.state().explorer.points_rect.left();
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
    let right = h.state().explorer.points_rect.right() - 30.0;
    click_at(&mut h, right, third.center().y);
    assert_eq!(copied(&mut h), [rows[2].join("\t")]);
    // Ctrl+A: every cell.
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    let all = copied(&mut h);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].lines().count(), rows.len());
    assert_eq!(all[0].lines().next(), Some(rows[0].join("\t").as_str()));
    // Blank plot space clears the shared data selection and takes the
    // keys from the table; a curve/point click now selects its own row.
    let blank = h.state().regions.profile.left_top() + egui::vec2(65.0, 20.0);
    click_at(&mut h, blank.x, blank.y);
    assert!(copied(&mut h).is_empty());

    // The control points: a block across the two sections' tables leaves
    // the title between them out.
    h.state_mut().set_point_kind(1);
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
    h.state_mut().set_report_tab(0);
    h.run_steps(3);
    let cell = run_cell(&h, "1").expect("run 1 in the Run column");
    click_at(&mut h, cell.center().x, cell.center().y);
    let one = copied(&mut h);
    assert_eq!(one.len(), 1);
    let lines: Vec<&str> = one[0].lines().collect();
    assert_eq!(lines.len(), 2, "the heads and the run");
    assert!(lines[0].starts_with("Run\tAirfoil\tMax deviation\tRMS deviation\t") && lines[1].starts_with("1\tnaca2412\t"), "{lines:?}");
    assert_eq!(lines[0].split('\t').count(), lines[1].split('\t').count());
    // The run's results under their heads, as the table writes them.
    {
        let run = h.state().projects.run(1).unwrap().clone();
        let cells = crate::runs::row(&run, h.state().projects.of_row(run.airfoil));
        let fields: Vec<&str> = lines[1].split('\t').collect();
        let column = |name: &str| crate::runs::column_named(name).unwrap();
        assert_eq!(fields[2], cells[column("Max deviation")].1, "{lines:?}");
        assert_eq!(fields[3], cells[column("RMS deviation")].1, "{lines:?}");
        assert!(!fields[2].is_empty() && fields[2] != fields[3]);
    }
    assert_eq!(h.state().status, "Copied 1 run");
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::SHIFT);
    let two = copied(&mut h);
    assert_eq!(two[0].lines().count(), 3);
    assert_eq!(h.state().status, "Copied 2 runs");

    // A value of the report and the status line are texts that can be
    // selected (a double-click takes a word) and copied. (The info box and
    // the readouts of today's sidebar are in the report column now.)
    h.state_mut().store.set_bool("report/open/Curve", true);
    click_at(&mut h, cell.center().x, cell.center().y);
    let word = |h: &mut Harness<'static, App>, at: egui::Pos2| {
        double_click_at(h, at.x, at.y);
        h.run_steps(2);
        let texts = copied(h);
        // The click after leaves the selection.
        let blank = h.state().regions.profile.left_top() + egui::vec2(65.0, 20.0);
        click_at(h, blank.x, blank.y);
        texts
    };
    let column = h.state().regions.report.unwrap();
    let in_info = h.get_all_by_label("VarPro LM").map(|n| n.rect()).find(|r| column.contains(r.center())).unwrap();
    assert_eq!(word(&mut h, in_info.left_center() + egui::vec2(8.0, 0.0)), ["VarPro"]);
    // The control points of the result in the report.
    let counts: Vec<egui::Rect> = h.get_all_by_label("2 × 10").map(|n| n.rect()).filter(|r| column.contains(r.center())).collect();
    assert_eq!(counts.len(), 1, "{counts:?}");
    for at in counts {
        assert_eq!(word(&mut h, at.right_center() - egui::vec2(6.0, 0.0)), ["10"]);
    }
    let status = h.get_by_label("Copied 2 runs").rect();
    assert_eq!(word(&mut h, status.left_center() + egui::vec2(8.0, 0.0)), ["Copied"]);

    // The report's values, those of its junctions too.
    h.state_mut().store.set_bool("report/open/Junctions", true);
    h.state_mut().on_report();
    h.run_steps(4);
    let junction = h.state().report_panel.as_ref().unwrap().report.junction_rows()[0].clone();
    // The group is under the others: wheel the report down to it.
    let column = h.state().regions.report.unwrap();
    let angle = wheel_into_view(&mut h, column, junction[2].as_str());
    let part = word(&mut h, angle.left_center() + egui::vec2(4.0, 0.0));
    assert!(part.len() == 1 && !part[0].is_empty() && junction[2].starts_with(part[0].as_str()), "{part:?} of {}", junction[2]);

    // The mistakes of a file: Ctrl+C copies the row shown in the preview.
    let mut points: Vec<(f64, f64)> = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41).iter().map(|q| (q.x, q.y)).collect();
    points.insert(8, points[8]);
    let text: String = std::iter::once("made up\n".to_string()).chain(points.iter().map(|(x, y)| format!("{x:.6} {y:.6}\n"))).collect();
    let parsed = spline_airfoil_designer::io::parse_airfoil_text(&text, Some("made_up")).unwrap();
    let finding = parsed.cleanup.findings[0].clone();
    h.state_mut().dialog = Some(crate::dialogs::Dialog::ReadReport(crate::dialogs::ReadReport::new(parsed, "made_up", "made_up", "made_up", "", "Opened")));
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

/// Paste belongs to a focused number field, and its selected text can be
/// copied through the framework's clipboard output.
#[test]
fn a_number_field_accepts_paste_and_copies_its_selected_value() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let field = settings_control(&h, "Control points");
    click_at(&mut h, field.left() + 30.0, field.center().y);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    h.input_mut().events.push(egui::Event::Paste("12".into()));
    h.run_steps(2);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    h.input_mut().events.push(egui::Event::Copy);
    h.step();
    assert!(h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(text) if text == "12")));
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().settings.control_points.value.value, 12);
    assert_eq!(h.state().projects.airfoils().len(), 1, "number paste is not Paste airfoil");
}

/// The side bar's Open offers every kind of file the app opens (an
/// airfoil's coordinates, a project of either extension), and each kind
/// opens by the way that button takes; another kind of file is refused by
/// name.
#[test]
fn the_side_bars_open_takes_every_file_the_app_opens() {
    use egui_kittest::kittest::Queryable;
    assert_eq!(crate::actions::OPENABLE, ["dat", "splineairfoil", "asfproj"]);
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness();
    h.run_steps(2);
    // Under the name of what is loaded the side bar says what Open takes.
    assert!(h.query_by_label("Open a .dat file or a project (Ctrl+O)").is_some() && h.query_by_label("Open...").is_some());

    // An airfoil's coordinates.
    let naca = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
    let text: String = std::iter::once("made up\n".to_string()).chain(naca.iter().map(|q| format!("{:.6} {:.6}\n", q.x, q.y))).collect();
    let dat = dir.path().join("made_up.dat");
    std::fs::write(&dat, text).unwrap();
    h.state_mut().open_path(&dat);
    load_offered(&mut h);
    assert_eq!(h.state().airfoil.as_ref().unwrap().display_name(), "made_up");
    h.state_mut().on_fit();
    finish(&mut h);

    // A project: the one of this airfoil and its run, opened in a new
    // window, under the extension projects are saved with and under the
    // one of the versions up to 0.2.1.
    let project_path = dir.path().join("made_up.splineairfoil");
    save_project(h.state().projects.file.as_ref().unwrap(), &project_path);
    std::fs::copy(&project_path, dir.path().join("made_up.asfproj")).unwrap();
    let mut again = harness();
    for ext in ["asfproj", "splineairfoil"] {
        again = harness();
        again.run_steps(2);
        let path = dir.path().join(format!("made_up.{ext}"));
        again.state_mut().open_path(&path);
        finish(&mut again);
        assert_eq!(again.state().projects.runs().len(), 1, "{ext}");
        assert_eq!(again.state().airfoil.as_ref().unwrap().display_name(), "made_up", "{ext}");
        assert_eq!(again.state().projects.path.as_deref(), Some(path.as_path()), "{ext}");
    }

    // Every kind offered opens; what is not offered is refused.
    for ext in crate::actions::OPENABLE {
        let path = dir.path().join(format!("made_up.{ext}"));
        assert!(path.is_file(), "{ext}: one of those above");
    }
    let other = dir.path().join("made_up.txt");
    std::fs::write(&other, "1 0\n0 0\n1 0\n").unwrap();
    again.state_mut().open_path(&other);
    again.run_steps(2);
    assert_eq!(again.state().status, "Cannot open .txt files. Open an airfoil (.dat) or a project (.splineairfoil).");
}

/// Projects are saved as .splineairfoil: Save project as proposes the
/// project's own name with it (a project without a file: its airfoil's
/// name, else "project"), and a name chosen without it gets it. A project
/// opened from an .asfproj file of an older version is saved by Save (Ctrl+S)
/// to that file, which the user chose, and no other file is made; its Save
/// as proposes the same name with .splineairfoil beside it. Files of either
/// extension open by every way in: a path, the browser's bytes, a pasted
/// path, several files at once.
#[test]
fn projects_save_as_splineairfoil_and_asfproj_files_still_open() {
    use crate::actions::with_project_extension;
    use std::path::{Path, PathBuf};
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness();
    h.run_steps(2);
    assert_eq!(h.state().save_as_proposal(), None, "no project");
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    assert_eq!(h.state().save_as_proposal(), Some((None, "naca2412.splineairfoil".to_string())));
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(2);
    assert_eq!(h.state().save_as_proposal(), Some((None, "project.splineairfoil".to_string())));

    // A name chosen without the extension gets it; one of a project, of
    // either extension and in any case, is taken as chosen.
    for (chosen, saved) in [
        ("C:/data/wings", "C:/data/wings.splineairfoil"),
        ("C:/data/wings.dat", "C:/data/wings.dat.splineairfoil"),
        ("C:/data/wings.splineairfoil", "C:/data/wings.splineairfoil"),
        ("C:/data/Wings.SPLINEAIRFOIL", "C:/data/Wings.SPLINEAIRFOIL"),
        ("C:/data/wings.asfproj", "C:/data/wings.asfproj"),
    ] {
        assert_eq!(with_project_extension(Path::new(chosen)), PathBuf::from(saved), "{chosen}");
    }

    // Saved as .splineairfoil, it opens again; so does the same file under
    // the old extension.
    let new = dir.path().join("library.splineairfoil");
    h.state_mut().projects.path = Some(new.clone());
    h.state_mut().on_save_project();
    h.run_steps(2);
    assert!(!h.state().projects.modified);
    assert_eq!(h.state().status, format!("Saved {}", new.display()));
    assert_eq!(h.state().save_as_proposal(), Some((Some(dir.path().to_path_buf()), "library.splineairfoil".to_string())));
    let old = dir.path().join("library.asfproj");
    std::fs::copy(&new, &old).unwrap();
    std::fs::remove_file(&new).unwrap();

    // Ctrl+S on the project opened from the .asfproj file writes that file.
    let mut opened = harness();
    opened.run_steps(2);
    opened.state_mut().open_path(&old);
    finish(&mut opened);
    assert_eq!(opened.state().projects.path.as_deref(), Some(old.as_path()));
    assert_eq!(opened.state().projects.airfoils().len(), 2);
    assert_eq!(opened.state().save_as_proposal(), Some((Some(dir.path().to_path_buf()), "library.splineairfoil".to_string())));
    opened.state_mut().new_naca_airfoil("4415", 41, true);
    opened.run_steps(2);
    assert!(opened.state().projects.modified);
    key(&mut opened, egui::Key::S, egui::Modifiers::COMMAND);
    opened.run_steps(2);
    assert!(!opened.state().projects.modified);
    assert_eq!(opened.state().status, format!("Saved {}", old.display()));
    assert_eq!(read_project(&old).airfoils.len(), 3);
    let mut names: Vec<String> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["library.asfproj"], "no second file");

    // Both extensions, in any case, by every way in.
    let bytes = std::fs::read(&old).unwrap();
    for name in ["library.asfproj", "library.splineairfoil", "LIBRARY.SplineAirfoil"] {
        let path = dir.path().join(name);
        if !path.exists() {
            std::fs::write(&path, &bytes).unwrap();
        }
        // The browser's bytes.
        let mut read = harness();
        read.run_steps(2);
        read.state_mut().open_bytes(name, &bytes, None);
        finish(&mut read);
        assert_eq!(read.state().projects.airfoils().len(), 3, "{name}: bytes");
        // A pasted path.
        let mut pasted = harness();
        pasted.run_steps(2);
        pasted.state_mut().paste_text(&format!("\"{}\"", path.display()));
        finish(&mut pasted);
        assert_eq!(pasted.state().projects.path.as_deref(), Some(path.as_path()), "{name}: pasted");
        // Among airfoils: the project opens alone.
        let mut many = harness();
        many.run_steps(2);
        many.state_mut().open_airfoil_paths(&[dir.path().join("e387.dat"), path.clone()]);
        finish(&mut many);
        assert_eq!(many.state().projects.path.as_deref(), Some(path.as_path()), "{name}: with an airfoil");
    }
}

/// Presses a key with modifiers.
/// Alt and a menu's underlined letter opens the menu; an entry's letter
/// chooses it, a submenu's opens the submenu (Qt's access keys).
#[test]
fn menus_answer_their_access_keys() {
    use crate::dialogs::Section;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(2);
    key(&mut h, egui::Key::V, egui::Modifiers::ALT);
    h.run_steps(2);
    shot(&mut h, "p_view_by_key");
    assert!(h.query_by_label("Theme...").is_some(), "Alt+V opens the View menu");
    key(&mut h, egui::Key::T, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().preferences.as_ref().is_some_and(|p| p.section == Section::Appearance), "T chooses Theme..., which opens Preferences");
    assert!(h.query_by_label("Theme...").is_none(), "the menu closed");
    h.state_mut().preferences = None;
    h.state_mut().store.set_recent_files(&["C:/airfoils/naca0012.dat".into()]);
    h.run_steps(2);
    key(&mut h, egui::Key::F, egui::Modifiers::ALT);
    h.run_steps(2);
    key(&mut h, egui::Key::R, egui::Modifiers::NONE);
    h.run_steps(4);
    shot(&mut h, "p_recent_by_key");
    assert!(h.query_by_label("1 naca0012.dat").is_some(), "R opens Open recent");
}

/// Loads the airfoil the load window offers, as Enter does: every airfoil
/// that is read (opened, dropped or pasted) waits in it.
fn load_offered(h: &mut Harness<'static, App>) {
    h.run_steps(2);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::ReadReport(_))), "the load window is open");
    key(h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "the load window loaded");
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
    let field = settings_control(&h, "Control points");
    click_at(&mut h, field.left() + 30.0, field.center().y);
    assert!(h.ctx.memory(|m| m.focused()).is_some(), "the control points field has the focus");
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().settings.control_points.value.value, 10);

    // Dragging the sidebar wider, then double-clicking its edge.
    let edge = h.state().sidebar_rect.right();
    drag(&mut h, egui::pos2(edge, 600.0), egui::pos2(edge + 80.0, 600.0));
    let wide = h.state().sidebar_rect.width();
    let least = crate::theme::SettingsGrid::of(&h.ctx).sidebar_min();
    assert!(wide > least + 40.0, "{wide}");
    h.run_steps(2);
    // Kept for the next session once the mouse lets go.
    assert_eq!(h.state().store.float("panels/sidebar_width", 0.0) as f32, wide);
    let edge = h.state().sidebar_rect.right();
    double_click_at(&mut h, edge, 600.0);
    h.run_steps(4);
    let default = least;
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
    let cell = run_cell(&h, "1").expect("run 1 in the Run column");
    click_at(&mut h, cell.center().x, cell.center().y);
    // In the order shown.
    let ids: Vec<Row> = h.state().run_rows().into_iter().map(|(id, _)| id).collect();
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
    // In the Columns view the runs are columns: Left and Right move.
    h.state_mut().explorer.columns_view = true;
    h.run_steps(2);
    key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
    assert_eq!(selected(&h), [ids[1].clone()]);
    key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
    assert_eq!(selected(&h), [ids[0].clone()]);
    // Home: the first column, the airfoil's folder.
    key(&mut h, egui::Key::Home, egui::Modifiers::NONE);
    assert_eq!(selected(&h), [Row::Airfoil(h.state().projects.airfoils()[0].key)]);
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
    // In Preferences (View > Theme...), Tab past the segmented choice (one
    // stop, its arrows move the choice) and the slider reaches Neutral,
    // which Enter then presses (Close is no longer the default).
    h.state_mut().set_theme(None, Some(40));
    h.state_mut().open_preferences(crate::dialogs::Section::Appearance);
    h.run_steps(4);
    for _ in 0..2 {
        key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
    }
    shot(&mut h, "d_theme_neutral_focused");
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().temperature, 0, "Enter pressed the focused Neutral");
    assert!(h.state().preferences.is_some(), "and not Close");
}

#[test]
fn the_column_order_is_kept_by_name() {
    use crate::explorer::ExplorerState;
    let default = ExplorerState::default().column_names();
    // Results first (Logbook section 7.4).
    assert!(default.starts_with("Run,Airfoil,Max deviation,RMS deviation,Tolerance,Control points,"), "{default}");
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
    assert!(names.starts_with("Max deviation,RMS deviation,") && names.ends_with(",Date,Run,Airfoil"), "{names}");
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
    // The log followed the sweep to its last run; back to the first.
    assert_eq!(h.state().explorer.follow.state, crate::log::Following::Off);
    h.state_mut().explorer.scroll_to[1] = Some(0.0);
    h.run_steps(2);
    // A run's number in the Run column (the left of the box).
    let in_run_column = |h: &Harness<'static, App>, number: &str| run_cell(h, number).is_some();
    // The rows' scroll bar is at the box's edge: clicking its track below
    // the handle pages down to the last runs.
    let runs = h.state().projects.runs().len().to_string();
    assert!(!in_run_column(&h, &runs), "the last run is out of view");
    assert!(in_run_column(&h, "1"), "the first is in view");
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
    // A problem, after the missed lamp; not a solver failure.
    assert!(status.starts_with("Fitted ") && status.contains(", missed 1e-09, in "), "{status}");
    assert_eq!(h.state().status_kind, crate::messages::Kind::Problem(crate::theme::Glyph::LampMissed));
    assert!(!status.contains("converge"), "{status}");
    // The readout's report knows the tolerance it missed (drawn in warn).
    let report = h.state().fit.as_ref().unwrap().report.clone().unwrap();
    assert!(report.tolerance == Some(1e-9) && report.max_deviation > 1e-9);
    shot(&mut h, "m_missed_tolerance");
    // With the deviation shown, the points beyond the tolerance are drawn as misses.
    h.state_mut().main_plot.deviation_on = true;
    h.state_mut().main_plot.refresh_deviation();
    h.run_steps(3);
    assert!(h.state().main_plot.misses() > 0);
    shot(&mut h, "m_missed_deviation");
    // At a fixed scale even the misses grow with zoom: there is no
    // screen-space cap, in either Fixed or Auto mode.
    h.state_mut().main_plot.deviation_auto = false;
    h.state_mut().main_plot.deviation_scale = 1e6;
    h.run_steps(2);
    let lengths = |h: &Harness<'static, App>| h.state().main_plot.drawn.deviation.as_ref().unwrap().beyond.iter()
        .flatten().map(|[a, b]| (b - a).norm()).collect::<Vec<_>>();
    let before = lengths(&h);
    h.state_mut().main_plot.deviation_scale = 2e6;
    h.run_steps(2);
    let after = lengths(&h);
    assert!(before.iter().zip(&after).all(|(a, b)| (b - 2.0 * a).abs() < 1e-8));
    let old_scale = h.state().main_plot.drawn.scale;
    let b = h.state().main_plot.view.shown.unwrap();
    h.state_mut().main_plot.put_back(Some(egui_plot::PlotBounds::from_min_max(
        [b.center().x - b.width() / 4.0, b.center().y - b.height() / 4.0],
        [b.center().x + b.width() / 4.0, b.center().y + b.height() / 4.0],
    )));
    h.run_steps(3);
    assert_eq!(lengths(&h), after, "zoom leaves fixed lengths in data units");
    assert!(h.state().main_plot.drawn.scale > old_scale * 1.9);
    h.state_mut().main_plot.deviation_auto = true;
    h.run_steps(2);
    let scale = h.state().main_plot.drawn.scale;
    let auto = lengths(&h);
    assert!(auto.iter().any(|length| length * scale > 42.0), "Auto does not cap extreme misses");
    let ratio = report.max_deviation / report.tolerance.unwrap();
    let longest = auto.iter().copied().fold(0.0, f64::max) * scale;
    assert!((longest - 14.0 * ratio).abs() < longest * 1e-8, "the largest miss uses the same automatic scale: {longest}");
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

/// A file listed clockwise looks as the same airfoil listed
/// counterclockwise in every curvature quantity: the data's own curvature
/// in the trace before a fit, then the comb of each quantity (each tooth on
/// the same side, its value the same, sign included), the curvature points
/// at the same places and the trace's readout at the same point; κ positive
/// where the outline is convex. Each side is named the same: the readout,
/// the trace's side names and the log's Worst point.
#[test]
fn curvature_looks_the_same_whichever_way_the_points_run() {
    use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
    use spline_airfoil_designer::Vec2;
    let points: Vec<Vec2> = Naca4::new("6412", true).unwrap().points(41).into_iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    let n = points.len();
    // The readout's value of the quantity at data point `i`, pinned.
    let readout = |h: &mut Harness<'static, App>, i: usize| {
        h.state_mut().probe.pin = Some((i, None));
        h.run_steps(3);
        let text = h.state().trace.drawn.readout.clone().expect("a readout");
        let value = text.rsplit(' ').next().unwrap().replace('\u{2212}', "-");
        value.parse::<f64>().unwrap_or_else(|_| panic!("{text}"))
    };
    let mut windows = vec![];
    for (coords, name) in [(points.clone(), "ccw"), (points.iter().rev().copied().collect(), "cw")] {
        let mut h = harness();
        assert!(h.state_mut().set_airfoil(coords, &format!("naca6412_{name}"), "NACA 6412", 6, "", "Created"));
        h.state_mut().settings.control_points.value.set(12);
        h.state_mut().trace.data_curvature = true;
        h.run_steps(3);
        shot(&mut h, &format!("o_data_{name}"));
        windows.push(h);
    }
    // Before a fit: the data's own curvature, the same at each point.
    for i in [5, 20, 38, 40, 42, 60] {
        let (a, b) = (readout(&mut windows[0], i), readout(&mut windows[1], n - 1 - i));
        assert_eq!(a, b, "point {i}");
    }
    assert!(readout(&mut windows[0], n / 2) > 0.0, "the nose is convex");
    for h in &mut windows {
        h.state_mut().probe.pin = None;
        h.state_mut().on_fit();
        finish(h);
        let plot = &mut h.state_mut().main_plot;
        (plot.comb_on, plot.show_extrema) = (true, true);
        plot.refresh_comb();
        plot.refresh_extrema();
        h.run_steps(3);
    }
    for (h, name) in windows.iter_mut().zip(["ccw", "cw"]) {
        shot(h, &format!("o_fitted_{name}"));
    }
    // The curvature points, at the same places.
    let places = |h: &Harness<'static, App>| {
        let plot = &h.state().main_plot;
        let mut extrema: Vec<Vec2> = plot.extrema.iter().map(|e| e.1).collect();
        extrema.sort_by(|a, b| a.x.total_cmp(&b.x));
        (extrema, plot.inflections.iter().map(|e| e.1).collect::<Vec<_>>())
    };
    let ((ea, ia), (eb, ib)) = (places(&windows[0]), places(&windows[1]));
    assert!(!ea.is_empty() && ea.len() == eb.len() && ia.len() == 1 && ib.len() == 1, "{ea:?} {eb:?} {ia:?} {ib:?}");
    for (a, b) in ea.iter().zip(&eb).chain(ia.iter().zip(&ib)) {
        assert!((a - b).norm() < 1e-6, "{a} against {b}");
    }
    for quantity in 0..4 {
        for h in &mut windows {
            h.state_mut().main_plot.comb.quantity = quantity;
            h.state_mut().main_plot.refresh_comb();
            h.run_steps(3);
        }
        // Each tooth where its counterpart is, of the same signed value:
        // section 0 of one is section 1 of the other, in reverse.
        let (a, b) = (windows[0].state().main_plot.comb_teeth.clone().unwrap(), windows[1].state().main_plot.comb_teeth.clone().unwrap());
        let largest = a.sections.iter().flatten().map(|t| t.value.abs()).fold(0.0, f64::max);
        for (k, l) in [(0, 1), (1, 0)] {
            assert_eq!(a.sections[k].len(), b.sections[l].len());
            for (s, t) in a.sections[k].iter().zip(b.sections[l].iter().rev()) {
                // The two fits agree to 1e-8 of the largest value.
                assert!((s.base - t.base).norm() < 1e-9 && (s.normal - t.normal).norm() < 1e-6, "{quantity}: {s:?} against {t:?}");
                assert!((s.value - t.value).abs() <= 1e-6 * largest, "{quantity}: {s:?} against {t:?}");
            }
        }
        if quantity == 0 {
            let nose = a.sections.iter().flatten().min_by(|s, t| s.base.norm().total_cmp(&t.base.norm())).unwrap();
            assert!(nose.value > 0.0 && nose.normal.x < -0.9, "convex, its comb outside: {nose:?}");
        }
        // The trace's readout at the same point.
        for i in [10, 30, 50, 70] {
            let (x, y) = (readout(&mut windows[0], i), readout(&mut windows[1], n - 1 - i));
            assert_eq!(x, y, "{quantity} at point {i}");
        }
    }
    // The same side named at the same point: the readout's whole line, the
    // trace's side names over the same stretch of the outline (the upper
    // side's first in one, last in the other), and the log's Worst point.
    let line = |h: &mut Harness<'static, App>, i: usize| {
        h.state_mut().probe.pin = Some((i, None));
        h.run_steps(3);
        h.state().trace.drawn.readout.clone().expect("a readout")
    };
    for i in [10, 30, 50, 70] {
        let (a, b) = (line(&mut windows[0], i), line(&mut windows[1], n - 1 - i));
        assert_eq!(a, b, "point {i}");
        assert!(a.contains(if i < n / 2 { "upper side" } else { "lower side" }), "{a}");
    }
    let names = |h: &Harness<'static, App>| h.state().trace.drawn.names.iter().map(|(r, name, _)| (r.center().x, name.clone())).collect::<Vec<_>>();
    let (a, b) = (names(&windows[0]), names(&windows[1]));
    let at = |names: &[(f32, String)], name: &str| names.iter().find(|n| n.1 == name).map(|n| n.0).unwrap();
    assert!(at(&a, "Upper side") < at(&a, "Lower side") && at(&b, "Upper side") > at(&b, "Lower side"), "{a:?} {b:?}");
    let worst = crate::runs::column_named("Worst point").unwrap();
    // The run's row, under its airfoil's.
    let cells: Vec<crate::runs::Cell> = windows.iter_mut().map(|h| h.state_mut().table().rows[1].1[worst].0.clone()).collect();
    assert!(matches!(&cells[0], crate::runs::Cell::Keyed(_, text) if text.ends_with(", lower") || text.ends_with(", upper")), "{cells:?}");
    assert_eq!(cells[0], cells[1]);
}

/// Zoomed with the wheel, a plot stops following its data; the autoscale
/// button in its lower left corner, or a double-click, shows the data again.
#[test]
fn plots_autoscale() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    // In the profile, over the trace under it.
    let centre = h.state().regions.profile.center();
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

#[cfg(windows)]
#[test]
fn logitech_wheel_is_optional_and_resets_with_motion() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().open_preferences(crate::dialogs::Section::Motion);
    h.run_steps(4);
    assert!(!h.state().wheel.lock().unwrap().enabled());
    h.get_by_label("Use high-resolution input").click();
    h.run_steps(3);
    assert!(h.state().wheel.lock().unwrap().enabled());
    assert!(crate::logitech::Wheel::new(&h.state().store).enabled());
    h.get_by_label("Default").click();
    h.run_steps(3);
    assert!(!h.state().wheel.lock().unwrap().enabled());
    assert!(!crate::logitech::Wheel::new(&h.state().store).enabled());
}

/// At one line per notch Chrome sends 100/3 pixels. The desktop receives
/// one native wheel unit instead. Both paths should stop at the same scale.
#[cfg(windows)]
#[test]
fn windows_wheel_matches_browser_zoom_after_the_glide() {
    for zoom_ms in [0, 650] {
        let mut h = Harness::builder().with_size([1500.0, 950.0]).with_step_dt(1.0 / 60.0)
            .wgpu_setup(wgpu_setup()).build_eframe(|cc| App::new(cc));
        h.state_mut().new_naca_airfoil("2412", 41, true);
        crate::windows_wheel::set_scroll_lines(&h.ctx, 1);
        h.state_mut().zoom_ms = zoom_ms;
        h.run_steps(3);
        let centre = h.state().regions.profile.center();
        h.input_mut().events.push(egui::Event::PointerMoved(centre));
        h.run_steps(1);
        for (focused, ticks) in [(true, -1.0), (true, 1.0), (false, -120.0), (true, 120.0)] {
            let before = h.state().main_plot.view.shown.unwrap().width();
            h.input_mut().focused = focused;
            h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().focused = Some(focused);
            h.input_mut().events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, ticks / 120.0),
                modifiers: Default::default(), phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            });
            h.run_steps(if zoom_ms == 0 { 2 } else { 50 });
            let factor = before / h.state().main_plot.view.shown.unwrap().width();
            let expected = 1.02f64.powf(f64::from(ticks) / 24.0);
            assert!((factor - expected).abs() < 1e-5, "ticks {ticks}, focus {focused}, glide {zoom_ms}: {factor}, expected {expected}");
            if ticks < 0.0 {
                assert!(h.state().main_plot.view.zoom_readout.is_some(), "even the smallest turn has a readout");
            }
        }
    }
}

/// A stream of wheel events must move the view before the stream ends.
#[test]
fn rapid_wheel_zoom_moves_on_every_frame() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let centre = h.state().regions.profile.center();
    h.input_mut().events.push(egui::Event::PointerMoved(centre));
    h.run_steps(1);
    h.state_mut().zoom_ms = 650;
    let mut width = h.state().main_plot.view.shown.unwrap().width();
    for _ in 0..15 {
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 3.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(1);
        let next = h.state().main_plot.view.shown.unwrap().width();
        assert!(next < width * 0.99, "a visible zoom during continuous input: {width} to {next}");
        width = next;
    }
}

/// The trace uses the same frame clock as the profile. A burst at an
/// off-centre station keeps that station under the pointer.
#[test]
fn trace_wheel_zoom_advances_during_a_burst() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    h.state_mut().zoom_ms = 650;
    let area = h.state().trace.drawn.channels[0].2;
    let at = area.left_center() + egui::vec2(area.width() / 4.0, 0.0);
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(1);
    let mut width = 1.0;
    for _ in 0..8 {
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, 0.5),
            modifiers: Default::default(), phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.step();
        let (lo, hi) = h.state().trace.drawn.view;
        assert!(hi - lo < width, "the trace moves on the input frame");
        width = hi - lo;
        assert!((lo + 0.25 * width - 0.25).abs() < 1e-6);
    }
    h.run_steps(60);
    let (lo, hi) = h.state().trace.drawn.view;
    assert!((hi - lo - 1.02f64.powi(-60)).abs() < 1e-6);
}

/// A new wheel glide must not spend the time before its wheel event.
/// Desktop input can arrive after a long reactive gap, focused or not;
/// fine wheel deltas must retain their fraction of a notch in either case.
#[test]
fn wheel_zoom_glides_after_idle_in_either_focus_state() {
    for focused in [true, false] {
        for notches in [1.0, 1.0 / 120.0] {
            let mut h = Harness::builder().with_size([1500.0, 950.0]).with_step_dt(1.0 / 60.0)
                .wgpu_setup(wgpu_setup()).build_eframe(|cc| App::new(cc));
            h.state_mut().new_naca_airfoil("2412", 41, true);
            h.run_steps(3);
            let centre = h.state().regions.profile.center();
            h.input_mut().events.push(egui::Event::PointerMoved(centre));
            h.run_steps(1);
            h.state_mut().zoom_ms = 650;
            let before = h.state().main_plot.view.shown.unwrap().width();
            // A pending repaint can make stable_dt include the whole gap.
            h.ctx.request_repaint();
            h.input_mut().time = Some(h.ctx.input(|i| i.time) + 1.0);
            h.input_mut().focused = focused;
            h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().focused = Some(focused);
            h.input_mut().events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, notches),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            });
            h.run_steps(1);
            let first = before / h.state().main_plot.view.shown.unwrap().width();
            let target = (1.02f64.ln() * 15.0 * f64::from(notches)).exp();
            assert!(first > 1.0 && first < 1.0 + (target - 1.0) * 0.2,
                "new glide starts partway, focused={focused}, notches={notches}: {first}, target {target}");
            // A delayed repaint during the glide also leaves intermediate
            // movement to show, rather than jumping to the target.
            h.input_mut().time = Some(h.ctx.input(|i| i.time) + 1.0);
            h.run_steps(1);
            let stalled = before / h.state().main_plot.view.shown.unwrap().width();
            assert!(stalled > first && stalled < target,
                "a stalled frame does not finish the glide: {first} to {stalled}, target {target}");
            h.input_mut().time = None;
            h.run_steps(60);
            let final_factor = before / h.state().main_plot.view.shown.unwrap().width();
            assert!((final_factor - target).abs() < 1e-5,
                "fractional wheel distance is preserved, focused={focused}: {final_factor}, target {target}");
        }
    }
}

/// Touch gestures zoom about the two fingers, even without mouse hover.
#[test]
fn a_two_finger_pinch_zooms_the_profile() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let centre = h.state().regions.profile.center();
    h.input_mut().events.push(egui::Event::PointerMoved(centre));
    h.run_steps(1);
    let before = h.state().main_plot.view.shown.unwrap();
    for (phase, spread) in [(egui::TouchPhase::Start, 30.0), (egui::TouchPhase::Move, 60.0)] {
        for id in 0..2 {
            h.input_mut().events.push(egui::Event::Touch {
                device_id: egui::TouchDeviceId(1), id: egui::TouchId(id), phase,
                pos: centre + egui::vec2(if id == 0 { -spread } else { spread }, 0.0), force: None,
            });
        }
        h.run_steps(1);
    }
    h.run_steps(1);
    let after = h.state().main_plot.view.shown.unwrap();
    assert!((before.width() / after.width() - 2.0).abs() < 0.01, "{before:?} to {after:?}");
    assert!(!h.state().main_plot.view.follow);
    for id in 0..2 {
        h.input_mut().events.push(egui::Event::Touch {
            device_id: egui::TouchDeviceId(1), id: egui::TouchId(id), phase: egui::TouchPhase::End,
            pos: centre, force: None,
        });
    }
    h.run_steps(2);
    // Trackpads and Safari can send Zoom events rather than Touch.
    h.input_mut().events.push(egui::Event::Zoom(0.5));
    h.run_steps(2);
    assert!((h.state().main_plot.view.shown.unwrap().width() / before.width() - 1.0).abs() < 0.01);
    let trace = h.state().trace.drawn.channels[0].2.center();
    h.input_mut().events.push(egui::Event::PointerMoved(trace));
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::Zoom(2.0));
    h.run_steps(2);
    let (a, b) = h.state().trace.view_back();
    assert!((b - a - 0.5).abs() < 0.01, "the trace also pinches: {a} to {b}");
    assert!((h.state().main_plot.view.shown.unwrap().width() / before.width() - 1.0).abs() < 0.01, "the profile stays put when pinching the trace");
}

#[test]
fn the_thumb_wheel_pans_the_profile_and_trace_without_affecting_zoom() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let at = h.state().regions.profile.center();
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(1);
    let wheel = |x, y| egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line, delta: egui::vec2(x, y),
        modifiers: Default::default(), phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    };
    let before = h.state().main_plot.view.shown.unwrap();
    h.input_mut().events.push(wheel(-1.0 / 120.0, 0.0));
    h.run_steps(2);
    let after = h.state().main_plot.view.shown.unwrap();
    assert!(after.min()[0] > before.min()[0]);
    assert!((after.width() - before.width()).abs() < 1e-6);
    h.input_mut().events.push(wheel(1.0 / 120.0, 0.0));
    h.run_steps(45);
    let back = h.state().main_plot.view.shown.unwrap();
    assert!((back.min()[0] - before.min()[0]).abs() < 1e-6);
    h.input_mut().events.push(wheel(-1.0, 1.0));
    h.run_steps(60);
    let zoomed = h.state().main_plot.view.shown.unwrap();
    assert!((before.width() / zoomed.width() - 1.02f64.powi(15)).abs() < 1e-5);

    // Focused and unfocused windows pan the exact same direction and distance.
    for focused in [true, false] {
        let start = h.state().main_plot.view.shown.unwrap();
        h.input_mut().focused = focused;
        h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().focused = Some(focused);
        h.input_mut().events.push(wheel(-1.0, 0.0));
        h.run_steps(45);
        let moved = h.state().main_plot.view.shown.unwrap();
        assert!(moved.min()[0] > start.min()[0], "focused={focused} pans right");
        h.input_mut().events.push(wheel(1.0, 0.0));
        h.run_steps(45);
        let returned = h.state().main_plot.view.shown.unwrap();
        assert!((returned.min()[0] - start.min()[0]).abs() < 1e-5, "focused={focused} returns to start");
    }
    h.input_mut().focused = true;
    h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().focused = Some(true);

    let trace = h.state().trace.drawn.channels[0].2.center();
    h.input_mut().events.push(egui::Event::PointerMoved(trace));
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::Zoom(2.0));
    h.run_steps(2);
    let (a, b) = h.state().trace.view_back();
    h.input_mut().events.push(wheel(-1.0 / 120.0, 0.0));
    h.run_steps(2);
    let (c, d) = h.state().trace.view_back();
    assert!(c > a && d > b && (d - c - (b - a)).abs() < 1e-6);
    h.input_mut().events.push(wheel(1.0, 1.0));
    h.run_steps(60);
    let (e, f) = h.state().trace.view_back();
    assert!((e + f) < (c + d));
    assert!(((d - c) / (f - e) - 1.02f64.powi(15)).abs() < 1e-5);
    assert_eq!(h.state().main_plot.view.shown.unwrap(), zoomed);
}

#[test]
fn the_pinned_run_and_airfoil_columns_scroll_the_log() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().settings.optimizer = OptimizerType::DirectLsq;
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    append_runs(&mut h, 100);
    h.run_steps(3);
    let table = h.state().explorer.table_rect;
    for (x, notches, count, lines) in [
        (table.left() + 40.0, -3.0, 1, 3),
        (table.left() + 130.0, -2.0 / 15.0, 1, 3),
        #[cfg(windows)]
        (table.left() + 40.0, -1.0, 1, 1),
        #[cfg(windows)]
        (table.left() + 130.0, -1.0 / 120.0, 60, 1),
    ] {
        #[cfg(windows)]
        crate::windows_wheel::set_scroll_lines(&h.ctx, lines);
        h.state_mut().explorer.scroll_to[1] = Some(0.0);
        h.run_steps(2);
        h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(x, table.center().y)));
        h.run_steps(1);
        for _ in 0..count {
            h.input_mut().events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, notches),
                modifiers: Default::default(), phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            h.run_steps(1);
        }
        h.run_steps(40);
        let expected = -notches * count as f32 * crate::widgets::LINE_SCROLL * lines as f32 / crate::widgets::BROWSER_NOTCH_LINES;
        let actual = h.state().explorer.scrolled;
        assert!((actual - expected).abs() < 1.0, "over the pinned column at {x}, scrolled {actual}, expected {expected}");
        assert_eq!(h.state().explorer.scrolled_across, 0.0);
    }
}

#[test]
fn the_thumb_wheel_scrolls_across_pinned_names_headers_and_cells() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().settings.optimizer = OptimizerType::DirectLsq;
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    append_runs(&mut h, 100);
    for columns in [false, true] {
        h.state_mut().explorer.columns_view = columns;
        h.run_steps(3);
        let table = h.state().explorer.table_rect;
        // The explorer tracks the runs first, whether they are rows or columns.
        let offsets = |app: &App| {
            let e = &app.explorer;
            if columns { (e.scrolled, e.scrolled_across) } else { (e.scrolled_across, e.scrolled) }
        };
        for (pos, notches, count, chars) in [
            (egui::pos2(table.left() + 40.0, table.center().y), -1.0, 1, 3),
            (egui::pos2(table.center().x, table.top() + 8.0), -1.0 / 6.0, 3, 3),
            (table.center(), -1.0 / 120.0, 60, 3),
            #[cfg(windows)]
            (egui::pos2(table.left() + 40.0, table.center().y), -1.0 / 120.0, 60, 1),
        ] {
            #[cfg(windows)]
            crate::windows_wheel::set_scroll_chars(&h.ctx, chars);
            h.state_mut().explorer.scroll_across_to(0.0);
            h.input_mut().events.push(egui::Event::PointerMoved(pos));
            h.run_steps(2);
            let down = offsets(h.state()).1;
            for _ in 0..count {
                h.input_mut().events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line, delta: egui::vec2(notches, 0.0),
                    modifiers: Default::default(), phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                });
                h.run_steps(1);
            }
            h.run_steps(40);
            let expected = -notches * count as f32 * crate::widgets::LINE_SCROLL * chars as f32 / crate::widgets::BROWSER_NOTCH_LINES;
            let (actual, after) = offsets(h.state());
            assert!((actual - expected).abs() < 1.0, "columns {columns} over {pos:?}, scrolled {actual}, expected {expected}");
            assert_eq!(after, down);
        }
    }
}

/// Embedded dialogs own touch input just as they own the mouse.
#[test]
fn a_pinch_over_a_dialog_leaves_the_plots_alone() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    h.state_mut().dialog = Some(crate::dialogs::Dialog::naca(&h.state().store));
    h.run_steps(4);
    let before = h.state().main_plot.view.shown.unwrap();
    let trace_before = h.state().trace.view_back();
    for centre in [h.state().regions.profile.center(), h.state().trace.drawn.channels[0].2.center()] {
        h.input_mut().events.push(egui::Event::PointerMoved(centre));
        h.run_steps(1);
        for (phase, spread) in [(egui::TouchPhase::Start, 30.0), (egui::TouchPhase::Move, 60.0)] {
            for id in 0..2 {
                h.input_mut().events.push(egui::Event::Touch {
                    device_id: egui::TouchDeviceId(1), id: egui::TouchId(id), phase,
                    pos: centre + egui::vec2(if id == 0 { -spread } else { spread }, 0.0), force: None,
                });
            }
            h.run_steps(1);
        }
        h.run_steps(2);
        assert_eq!(h.state().main_plot.view.shown.unwrap(), before, "the modal owns the pinch over the profile");
        assert_eq!(h.state().trace.view_back(), trace_before, "the modal owns the pinch over the trace");
        for id in 0..2 {
            h.input_mut().events.push(egui::Event::Touch {
                device_id: egui::TouchDeviceId(1), id: egui::TouchId(id), phase: egui::TouchPhase::End,
                pos: centre, force: None,
            });
        }
        h.run_steps(2);
    }
    assert!(h.state().dialog.is_some());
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
    assert!(search.outcome.met, "{}", search.outcome.message);
    let report = app.fit.as_ref().unwrap().report.clone().unwrap();
    assert!(report.tolerance_metric == ToleranceMetric::RmsDeviation && report.rms_deviation <= 2e-5);
    let rows = app.run_rows();
    let target = crate::runs::COLUMNS.iter().position(|c| c.name == "Target").unwrap();
    assert_eq!(rows[0].1[target].1, "RMS deviation");
    // Kept with the other sidebar settings.
    assert_eq!(app.store.value("sidebar").unwrap()["tolerance_metric"], "rms_deviation");
}

/// Ctrl+Enter fits, with the value still being typed into a field; Esc
/// cancels the running fit (a search, after asking).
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
    let field = settings_control(&h, "Max deviation");
    click_at(&mut h, field.left() + 30.0, field.center().y);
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
    // A tolerance search makes several fits: Esc asks first.
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::CancelJob)));
    egui_kittest::kittest::Queryable::get_by_role_and_label(&h, egui::accesskit::Role::Button, "Cancel search").click();
    finish(&mut h);
    assert!(h.state().status.starts_with("Cancelled ") && h.state().status.contains(" after "), "{}", h.state().status);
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
    #[cfg(windows)]
    crate::windows_wheel::set_scroll_lines(&h.ctx, 1);
    let wheel = |h: &mut Harness<'static, App>, notches: f32| {
        // Over the Max deviation field (below Target), not clicked.
        let field = settings_control(h, "Max deviation");
        h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(field.left() + 30.0, field.center().y)));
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
    wheel(&mut h, 2.0 / 15.0);
    assert_eq!(h.state().settings.tolerance, 5e-5, "a partial step stays in the field");
    wheel(&mut h, 13.0 / 15.0);
    assert_eq!(h.state().settings.tolerance, 1e-4, "the fractions complete one step");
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
    // Its own hide button, in the trailing slot of the top row.
    let right = h.state().sidebar_rect.right();
    click_at(&mut h, right - 12.0 - 12.0, 46.0);
    h.run_steps(2);
    assert!(!h.state().sidebar_visible, "the top row's button hides it");
}

/// The log's view, [Rows | Columns | Chart] in its top row, is kept
/// between sessions as the theme is. (The old Pivot icon toggle became
/// this choice, Logbook section 13 items 4 and 16, and Pivot was renamed
/// Columns: a choice kept under the old name's key is still read, and the
/// next choice replaces that key.)
#[test]
fn the_log_view_is_kept() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    assert!(!h.state().explorer.columns_view);
    assert!(h.query_by_label("Pivot").is_none(), "the view is named Columns");
    h.get_by_label("Columns").click();
    h.run_steps(2);
    assert!(h.state().explorer.columns_view && !h.state().explorer.chart);
    assert!(h.state().store.bool("explorer/columns_view", false));
    h.get_by_label("Chart").click();
    h.run_steps(2);
    assert!(!h.state().explorer.columns_view && h.state().explorer.chart && h.state().store.bool("explorer/chart", false));
    h.get_by_label("Rows").click();
    h.run_steps(2);
    assert!(!h.state().explorer.columns_view && !h.state().store.bool("explorer/columns_view", true) && !h.state().store.bool("explorer/chart", true));
    // A choice stored under the old name is read, and goes with the next.
    let mut store = crate::store::Store::open();
    assert!(!crate::log::kept_columns_view(&store));
    store.set_bool("explorer/pivot", true);
    assert!(crate::log::kept_columns_view(&store), "the old key is read");
    store.set_bool("explorer/columns_view", false);
    assert!(!crate::log::kept_columns_view(&store), "the new key wins");
    h.state_mut().store.set_bool("explorer/pivot", true);
    h.state_mut().set_log_view(1);
    assert!(h.state().store.value("explorer/pivot").is_none(), "the old key goes");
    assert!(h.state().store.bool("explorer/columns_view", false));
}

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
    assert!(h.query_by_label("Save the changes to the project? Changes that are not saved are lost.").is_some());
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
    let number = h.state().projects.runs()[0].number;
    h.state_mut().select_run(Row::Run(number));
    h.state_mut().confirm_delete_runs();
    h.run_steps(3);
    shot(&mut h, "q_delete_runs");
    assert_eq!(h.state().projects.runs().len(), 1, "asked first");
    // The dialog's button names what it deletes.
    h.get_by_label("Delete 1 run").click();
    h.run_steps(3);
    assert!(h.state().projects.runs().is_empty());
    // Replacing a file: Enter answers Cancel, as Qt's question defaulted to No.
    h.state_mut().dialog = Some(crate::dialogs::Dialog::Confirm(crate::dialogs::Confirm {
        title: "Save project as".into(),
        message: "x.asfproj already exists. Replace it?".into(),
        accept: "Replace x.asfproj".into(),
        destructive: true,
        other: None,
        other_destructive: false,
        otherwise: None,
        named: None,
        save_first: false,
        default: crate::dialogs::Choice::Cancel,
        cancelled: "Save cancelled".into(),
        then: Box::new(|app: &mut App| app.set_status("Replaced")),
    }));
    h.run_steps(6);
    shot(&mut h, "q_replace");
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, "Save cancelled");
    // A question whose other button does something of its own (Save as...,
    // before a file of an older format is converted) does that, not the
    // action.
    h.state_mut().dialog = Some(crate::dialogs::Dialog::Confirm(crate::dialogs::Confirm {
        title: "Save project".into(),
        message: "x.asfproj was saved by an older version.".into(),
        accept: "Convert x.asfproj".into(),
        destructive: true,
        other: Some("Elsewhere".into()),
        other_destructive: false,
        otherwise: Some(Box::new(|app: &mut App| app.set_status("Saved elsewhere"))),
        named: None,
        save_first: false,
        default: crate::dialogs::Choice::Accept,
        cancelled: "Save cancelled".into(),
        then: Box::new(|app: &mut App| app.set_status("Converted")),
    }));
    h.run_steps(3);
    h.get_by_label("Elsewhere").click();
    h.run_steps(2);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, "Saved elsewhere");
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
    assert_eq!(kept["bending_weight"], 1e-7);
    assert_eq!((kept["tolerance_goal"].as_bool(), kept["control_points"].as_u64()), (Some(true), Some(6)));
    let defaults = crate::settings::Settings::default();
    let mut next = defaults.clone();
    next.restore(&crate::settings::Values::from_json(&kept, &defaults.values()));
    assert!(next.tolerance_mode() && next.smoothing.value == 1e-7 && next.control_points.value.value == 6);
    assert!(!next.sweeping());
}

/// The status line says a message of its kind until the next: an
/// ordinary one in pencil, an error after the alert cross; the message
/// log keeps them, newest first, counts the errors not seen yet, and
/// lists only the errors on request.
#[test]
fn messages_show_in_the_status_line_and_the_message_log() {
    use crate::messages::Kind;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(2);
    // Fitting with nothing to fit is a plain message.
    h.state_mut().on_fit();
    h.run_steps(2);
    assert_eq!(h.state().status, "Open an airfoil to fit it (Ctrl+O)");
    assert_eq!(h.state().status_kind, Kind::Ordinary);
    h.state_mut().open_path(std::path::Path::new("Z:/no/such/airfoil.dat"));
    h.run_steps(2);
    assert_eq!(
        h.state().status,
        "Not found: Z:/no/such/airfoil.dat. It may have been moved or renamed; open it from its new place (Ctrl+O)."
    );
    assert_eq!(h.state().status_kind, Kind::Error);
    assert_eq!(h.state().messages.unseen_errors(), 1);
    // The same error again is one line and one error not seen.
    h.state_mut().open_path(std::path::Path::new("Z:/no/such/airfoil.dat"));
    h.run_steps(2);
    assert_eq!(h.state().messages.unseen_errors(), 1);
    shot(&mut h, "f_failed_status");
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    assert_eq!(h.state().status_kind, Kind::Ordinary, "the next message is plain again");
    // The log: the icon names the errors not seen; opened, they are seen.
    h.get_by_label("Messages").click();
    h.run_steps(2);
    assert!(h.state().messages.open);
    assert_eq!(h.state().messages.unseen_errors(), 0);
    h.get_by_label_contains("Not found: Z:/no/such/airfoil.dat");
    h.get_by_label_contains("Open an airfoil to fit it");
    h.get_by_label("Errors only").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("Open an airfoil to fit it").is_none(), "only the errors are listed");
    h.get_by_label_contains("Not found: Z:/no/such/airfoil.dat");
    shot(&mut h, "f_message_log");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().messages.open, "Esc closes the log");
    // While a job runs, Esc closes the log first; the next Esc cancels.
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-9;
    }
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    h.step();
    assert!(h.state().fitting());
    h.get_by_label("Messages").click();
    h.step();
    assert!(h.state().messages.open);
    h.key_press(egui::Key::Escape);
    h.step();
    let still = h.state().running.as_ref().is_some_and(|r| !r.live().cancelled());
    if !h.state().fitting() {
        return eprintln!("the fit ended before the Esc");
    }
    assert!(!h.state().messages.open && still, "Esc closed the log and left the fit running");
    // A menu open: Esc closes it, and the fit runs on.
    key(&mut h, egui::Key::I, egui::Modifiers::ALT);
    h.step();
    assert!(egui::Popup::is_any_open(&h.ctx));
    h.key_press(egui::Key::Escape);
    h.step();
    let still = h.state().running.as_ref().is_some_and(|r| !r.live().cancelled());
    if !h.state().fitting() {
        return eprintln!("the fit ended before the Esc");
    }
    assert!(!egui::Popup::is_any_open(&h.ctx) && still, "Esc closed the menu and left the fit running");
    // The next Esc cancels it: a search asks first.
    h.key_press(egui::Key::Escape);
    h.step();
    if !h.state().fitting() {
        return eprintln!("the fit ended before the Esc");
    }
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::CancelJob)), "the next Esc asks to cancel the search");
    h.step();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Cancel search").click();
    h.step();
    assert!(h.state().running.as_ref().is_none_or(|r| r.live().cancelled()), "Cancel search cancels it");
    finish(&mut h);
}

/// The tolerance line comes from the data and the sidebar: it shows as soon
/// as the goal is a tolerance, before any fit, stays put while fitting, and
/// is the tolerance times the deviation scale out from every data point.
/// Once a fit is shown it is the shown run's: another goal chosen for the
/// next fit leaves it, a fit without a tolerance takes it away.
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
    assert!(h.state().main_plot.tolerance_line.is_empty(), "Deviation off hides the tolerance line");
    h.state_mut().main_plot.deviation_on = true;
    h.run_steps(2);
    let before = h.state().main_plot.tolerance_line.clone();
    let data = h.state().airfoil.as_ref().unwrap().coordinates.clone();
    assert_eq!(before.len(), data.len());
    // At the automatic scale the tolerance is 14 points on screen.
    let on_screen = h.state().main_plot.drawn.scale;
    for (q, on_line) in data.iter().zip(&before) {
        assert!(((on_line - q).norm() * on_screen - 14.0).abs() < 1e-6);
    }
    assert!(h.state().main_plot.drawn.key.iter().any(|k| k == "Deviation against the tolerance: the phantom line is 0.0001"), "{:?}", h.state().main_plot.drawn.key);
    // At the fixed scale it is the tolerance times the scale.
    h.state_mut().main_plot.deviation_auto = false;
    h.run_steps(2);
    let scale = h.state().main_plot.deviation_scale;
    for (q, on_line) in data.iter().zip(&h.state().main_plot.tolerance_line) {
        assert!(((on_line - q).norm() - scale * 1e-4).abs() < 1e-12);
    }
    assert!(h.state().main_plot.drawn.key.contains(&"Deviation 100 times its size".to_string()));
    h.state_mut().main_plot.deviation_on = false;
    h.run_steps(2);
    assert!(h.state().main_plot.tolerance_line.is_empty());
    h.state_mut().main_plot.deviation_on = true;
    h.run_steps(2);
    let before = h.state().main_plot.tolerance_line.clone();
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().main_plot.tolerance_line, before, "the fit does not move it");
    h.state_mut().settings.tolerance_goal = false;
    h.run_steps(2);
    assert_eq!(h.state().main_plot.tolerance_line, before, "the next fit's goal leaves the shown run's line");
    h.state_mut().on_fit();
    finish(&mut h);
    assert!(h.state().main_plot.tolerance_line.is_empty(), "a fit without a tolerance has none");
}

/// Mistakes the reader finds in a file are shown before the airfoil loads,
/// with a check box each (all checked) and a preview: Load corrected
/// (Enter) makes the checked corrections, Cancel (Escape) loads nothing. A
/// file without mistakes waits in the same window, with Load.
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
    assert!(h.state().status.starts_with("Pasted t with all 2 corrections: 11 points"), "{}", h.state().status);
    // One correction unchecked: the stray point stays.
    h.state_mut().paste_text(text);
    h.run_steps(4);
    if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.accept[1] = false;
    }
    h.run_steps(3);
    shot(&mut h, "r_file_mistakes_one");
    h.get_by_label("Load corrected").click();
    h.run_steps(3);
    assert_eq!(loaded(&h), Some(12));
    assert!(h.state().status.starts_with("Pasted t with 1 of 2 corrections: 12 points"), "{}", h.state().status);
    // Load as read: none of the corrections.
    h.state_mut().paste_text(text);
    h.run_steps(4);
    h.get_by_label("Load as read").click();
    h.run_steps(3);
    assert_eq!(loaded(&h), Some(13));
    assert!(h.state().status.starts_with("Pasted t as read: 13 points"), "{}", h.state().status);
    // Escape cancels: the airfoil stays as it was.
    h.state_mut().paste_text(text);
    h.run_steps(4);
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(loaded(&h), Some(13));
    assert_eq!(h.state().status, "Cancelled: the airfoil was not loaded");
    // A file without mistakes waits in the window too, without a table:
    // Load (Enter) loads it.
    h.state_mut().paste_text("t\n1 0\n0.5 0.05\n0 0\n0.5 -0.05\n1 0\n");
    h.run_steps(3);
    assert_eq!(lines(&h), Some(vec![]));
    assert!(h.query_by_label("Load corrected").is_none() && h.query_by_label("Load").is_some());
    load_offered(&mut h);
    assert_eq!(loaded(&h), Some(5));
    assert!(h.state().status.starts_with("Pasted t: 5 points"), "{}", h.state().status);
}

/// An airfoil file of NACA 2412 as a drawing has it: `chord` long, turned
/// `degrees` about its leading edge and moved to `at`, with `decimals`.
#[cfg(test)]
fn drawn_naca(chord: f64, degrees: f64, at: (f64, f64), decimals: usize) -> String {
    let naca = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
    drawn("drawn", &naca, chord, degrees, at, decimals)
}

/// An airfoil file `name` of the outline `points` at unit chord as a
/// drawing has it: `chord` long, turned `degrees` about its leading edge
/// and moved to `at`, with `decimals`.
#[cfg(test)]
fn drawn(name: &str, points: &[spline_airfoil_designer::Vec2], chord: f64, degrees: f64, at: (f64, f64), decimals: usize) -> String {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let line = |x: f64, y: f64| format!("{:.decimals$} {:.decimals$}\n", chord * (x * cos - y * sin) + at.0, chord * (x * sin + y * cos) + at.1);
    std::iter::once(format!("{name}\n")).chain(points.iter().map(|q| line(q.x, q.y))).collect()
}

/// The load window's state, open.
#[cfg(test)]
fn load_window<'a>(h: &'a Harness<'static, App>) -> &'a crate::dialogs::ReadReport {
    match &h.state().dialog {
        Some(crate::dialogs::Dialog::ReadReport(r)) => r,
        _ => panic!("the load window is not open"),
    }
}

/// A file without mistakes waits in the load window too, with no table:
/// what was read, the preview, the two boxes (off), Load and Cancel. Cancel
/// (Escape) loads nothing; Load loads the airfoil where the file has it, in
/// its units (millimetres here), with its decimals, and the profile says
/// x and y, not x/c.
#[test]
fn a_clean_file_waits_in_the_load_window_and_loads_where_the_file_has_it() {
    use egui_kittest::kittest::Queryable;
    let dir = tempfile::tempdir().unwrap();
    let text = drawn_naca(250.0, 0.0, (40.0, -15.0), 3);
    let path = dir.path().join("mm.dat");
    std::fs::write(&path, &text).unwrap();
    let file = spline_airfoil_designer::io::parse_airfoil_text(&text, None).unwrap().read_points;
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().open_path(&path);
    h.run_steps(3);
    let r = load_window(&h);
    assert_eq!((r.title(), r.has_mistakes(), r.frame), ("Open airfoil", false, spline_airfoil_designer::io::LoadFrame::default()));
    assert_eq!(r.loads(), &file[..], "the preview's points are the file's");
    assert!(h.state().airfoil.is_none(), "nothing is loaded before the answer");
    assert!(h.query_by_label_contains(&format!("mm.dat holds {} points, written with 3 decimals.", file.len())).is_some());
    assert!(h.query_by_label_contains("The chord is 250 long and level.").is_some());
    assert!(h.query_by_label("Load corrected").is_none() && h.query_by_label("Load as read").is_none() && h.query_by_label("Load").is_some());
    assert!(h.query_by_label("Normalize to unit chord").is_some() && h.query_by_label("Align the chord with the x axis").is_some());
    shot(&mut h, "r_load_window");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none() && h.state().airfoil.is_none());
    assert_eq!(h.state().status, "Cancelled: the airfoil was not loaded");
    h.state_mut().open_path(&path);
    load_offered(&mut h);
    let a = h.state().airfoil.as_ref().unwrap();
    assert_eq!(a.coordinates, file, "loaded where the file has it");
    assert_eq!(a.precision, 3);
    assert!(h.state().status.starts_with("Loaded mm: "), "{}", h.state().status);
    assert!(!h.state().main_plot.axes_in_chords(), "the axes say x and y");
    // The profile shows the millimetre airfoil, after none.
    let shown = h.state().main_plot.view.shown.unwrap();
    assert!(shown.min()[0] < 40.0 && shown.max()[0] > 290.0, "{shown:?}");
    h.run_steps(3);
    shot(&mut h, "r_loaded_millimetres");
    // The profile's left gutter, which the trace shares, widens to labels
    // such as 3000.05 (a small airfoil far from the origin), so they are
    // not cut.
    let least = crate::theme::size::PROFILE_GUTTER[0];
    assert_eq!(h.state().main_plot.left_gutter(), least, "-40 fits the least gutter");
    h.state_mut().paste_text(&drawn_naca(0.2, 0.0, (3000.0, 3000.0), 5));
    load_offered(&mut h);
    h.run_steps(3);
    let shown = h.state().main_plot.view.shown.unwrap();
    assert!(shown.min()[1] < 3000.0 && shown.max()[1] > 3000.0, "refitted to the airfoil far off: {shown:?}");
    assert!(!h.state().store.bool("load/normalize", false), "Enter loads, the boxes as they were");
    assert!(h.state().main_plot.left_gutter() > least, "{}", h.state().main_plot.left_gutter());
    shot(&mut h, "r_loaded_far_off");
}

/// Normalize and Align place the airfoil in the preview as it loads: the
/// preview follows each box, Normalize gives a unit chord (still turned
/// here), Align with it a chord from (0, 0) to (1, 0); what loads is what
/// the preview showed, with the decimals scaled, and the axes say x/c.
#[test]
fn normalize_and_align_place_the_airfoil_as_the_preview_shows() {
    use egui_kittest::kittest::Queryable;
    use spline_airfoil_designer::geometry::{Chord, ChordFrame};
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().paste_text(&drawn_naca(250.0, 12.0, (40.0, -15.0), 3));
    h.run_steps(3);
    let shown = |h: &Harness<'static, App>| load_window(h).view.shown.unwrap();
    let chord = |h: &Harness<'static, App>| Chord::of(load_window(h).loads()).unwrap();
    let c = chord(&h);
    assert!((c.length() - 250.0).abs() < 0.5 && (c.direction().y - 12f64.to_radians().sin()).abs() < 1e-3, "{c:?}");
    assert!(shown(&h).width() > 250.0, "{:?}", shown(&h));
    assert_eq!(load_window(&h).title(), "Paste airfoil");
    h.get_by_label("Normalize to unit chord").click();
    h.run_steps(3);
    let c = chord(&h);
    assert!(c.leading.norm() < 1e-12, "{c:?}");
    assert!((c.length() - 1.0).abs() < 1e-12 && (c.direction().y - 12f64.to_radians().sin()).abs() < 1e-3, "{c:?}");
    assert!(!ChordFrame::at_unit_chord(load_window(&h).loads()), "turned: not level");
    let b = shown(&h);
    assert!(b.width() < 2.0 && b.min()[0] < 0.0 && b.max()[0] > 0.9, "the preview shows the unit chord: {b:?}");
    assert!(h.query_by_label_contains("The chord is 1 long and turned 12.0 degrees.").is_some());
    h.get_by_label("Align the chord with the x axis").click();
    h.run_steps(3);
    let c = chord(&h);
    assert!(c.leading.norm() < 1e-12, "{c:?}");
    assert!((c.trailing - spline_airfoil_designer::Vec2::new(1.0, 0.0)).norm() < 1e-12, "{c:?}");
    assert!(ChordFrame::at_unit_chord(load_window(&h).loads()));
    let b = shown(&h);
    assert!(b.min()[0] < 0.0 && b.max()[0] > 1.0 && b.width() < 2.0, "{b:?}");
    shot(&mut h, "r_load_window_placed");
    let loads = load_window(&h).loads().to_vec();
    load_offered(&mut h);
    let a = h.state().airfoil.as_ref().unwrap();
    assert_eq!(a.coordinates, loads, "what loads is what the preview showed");
    // 3 decimals of millimetres, 250 to the chord: 5 of the chord.
    assert_eq!(a.precision, 5);
    assert!(h.state().main_plot.axes_in_chords());
    assert!(h.state().status.starts_with("Pasted drawn normalized and aligned: "), "{}", h.state().status);
}

/// Align alone turns a tilted outline about its leading edge until the
/// chord is level, in the file's units and with its decimals.
#[test]
fn align_levels_a_tilted_outline_in_its_units() {
    use egui_kittest::kittest::Queryable;
    use spline_airfoil_designer::geometry::Chord;
    let text = drawn_naca(250.0, -7.0, (40.0, -15.0), 3);
    let read = Chord::of(&spline_airfoil_designer::io::parse_airfoil_text(&text, None).unwrap().read_points).unwrap();
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().paste_text(&text);
    h.run_steps(3);
    h.get_by_label("Align the chord with the x axis").click();
    h.run_steps(3);
    assert!(h.query_by_label_contains("The chord is 250 long and level.").is_some());
    load_offered(&mut h);
    let a = h.state().airfoil.as_ref().unwrap();
    let c = Chord::of(&a.coordinates).unwrap();
    assert!((c.leading - read.leading).norm() < 1e-9, "turned about the leading edge: {c:?} {read:?}");
    assert!((c.length() - read.length()).abs() < 1e-9 && c.direction().y.abs() < 1e-12, "{c:?}");
    assert_eq!(a.precision, 3);
    assert!(!h.state().main_plot.axes_in_chords(), "level, but not at unit chord");
}

/// The boxes keep the user's last choice, off at first: written when an
/// airfoil loads (not when the window is cancelled) and read by the next
/// load window.
#[test]
fn the_load_windows_boxes_are_remembered() {
    use egui_kittest::kittest::Queryable;
    let text = drawn_naca(1.0, 0.0, (0.0, 0.0), 6);
    let mut h = harness();
    h.run_steps(2);
    let frame = |h: &Harness<'static, App>| load_window(h).frame;
    let stored = |h: &Harness<'static, App>| (h.state().store.bool("load/normalize", false), h.state().store.bool("load/align", false));
    h.state_mut().paste_text(&text);
    h.run_steps(3);
    assert_eq!(frame(&h), spline_airfoil_designer::io::LoadFrame::default(), "off at first");
    h.get_by_label("Normalize to unit chord").click();
    h.run_steps(2);
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(stored(&h), (false, false), "cancelled: not kept");
    h.state_mut().paste_text(&text);
    h.run_steps(3);
    assert!(!frame(&h).normalize);
    h.get_by_label("Align the chord with the x axis").click();
    h.run_steps(2);
    load_offered(&mut h);
    assert_eq!(stored(&h), (false, true));
    h.state_mut().paste_text(&text);
    h.run_steps(3);
    assert_eq!(frame(&h), spline_airfoil_designer::io::LoadFrame { normalize: false, align: true }, "the last choice");
    let checked = egui_kittest::kittest::NodeT::accesskit_node(&h.get_by_label("Align the chord with the x axis")).toggled();
    assert_eq!(checked, Some(egui::accesskit::Toggled::True), "drawn checked");
}

/// A box changed while the preview shows a mistake keeps it on the mistake,
/// where the mistake now lies; clicked again, the whole airfoil shows.
#[test]
fn a_box_changed_keeps_the_preview_on_the_mistake_shown() {
    use egui_kittest::kittest::Queryable;
    let mut text = drawn_naca(250.0, 12.0, (40.0, -15.0), 3);
    // The tenth point twice.
    let tenth = text.lines().nth(10).unwrap().to_string();
    text = text.replacen(&format!("{tenth}\n"), &format!("{tenth}\n{tenth}\n"), 1);
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().paste_text(&text);
    h.run_steps(3);
    assert_eq!(load_window(&h).findings().len(), 1);
    let mistake = |h: &Harness<'static, App>| {
        let r = load_window(h);
        r.placed_points()[r.findings()[0].removes[0]]
    };
    let inside = |b: &egui_plot::PlotBounds, q: spline_airfoil_designer::Vec2| q.x >= b.min()[0] && q.x <= b.max()[0] && q.y >= b.min()[1] && q.y <= b.max()[1];
    if let Some(crate::dialogs::Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.toggle_selected(0);
    }
    h.run_steps(3);
    let b = load_window(&h).view.shown.unwrap();
    assert!(inside(&b, mistake(&h)) && b.width() < 0.5 * 250.0, "{b:?}");
    h.get_by_label("Normalize to unit chord").click();
    h.run_steps(3);
    let b = load_window(&h).view.shown.unwrap();
    assert!(inside(&b, mistake(&h)) && b.width() < 0.5, "zoomed to the mistake where it lies now: {b:?} {:?}", mistake(&h));
    assert_eq!(load_window(&h).selected, Some(0));
    if let Some(crate::dialogs::Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.toggle_selected(0);
    }
    h.run_steps(3);
    let b = load_window(&h).view.shown.unwrap();
    assert!(b.min()[0] < 0.0 && b.max()[0] > 0.9 && b.width() < 2.0, "the whole airfoil: {b:?}");
}

/// The load window for several files, open.
#[cfg(test)]
fn load_many_window<'a>(h: &'a Harness<'static, App>) -> &'a crate::dialogs::LoadMany {
    match &h.state().dialog {
        Some(crate::dialogs::Dialog::LoadMany(m)) => m,
        _ => panic!("the load window for several files is not open"),
    }
}

/// A folder of airfoil files for the load window: a.dat clean, b.dat with
/// its tenth point written twice (one mistake), c.dat without coordinates,
/// and beside them a spline file and a text file, which are not airfoils.
#[cfg(test)]
fn airfoil_folder() -> (tempfile::TempDir, [std::path::PathBuf; 3]) {
    let dir = tempfile::tempdir().unwrap();
    let naca = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
    let a = drawn("a", &naca, 1.0, 0.0, (0.0, 0.0), 6);
    let mut b = drawn("b", &naca, 250.0, 12.0, (40.0, -15.0), 3);
    let tenth = b.lines().nth(10).unwrap().to_string();
    b = b.replacen(&format!("{tenth}\n"), &format!("{tenth}\n{tenth}\n"), 1);
    let paths = ["a.dat", "b.dat", "c.dat"].map(|n| dir.path().join(n));
    std::fs::write(&paths[0], a).unwrap();
    std::fs::write(&paths[1], b).unwrap();
    std::fs::write(&paths[2], "c\nno numbers here\n").unwrap();
    std::fs::write(dir.path().join("a.spline.dat"), "a spline").unwrap();
    std::fs::write(dir.path().join("notes.txt"), "notes").unwrap();
    (dir, paths)
}

/// Several files open in one load window, titled Open airfoils: the list
/// of them at its left by name (points, the count of mistakes), the file
/// selected in it as the window shows one file, with its own mistakes and
/// checks, a file that cannot be read listed with why; the boxes place them
/// all. Load 2 airfoils loads the two that were read, each with its own
/// corrections, shows the first and says how many could not be read.
#[test]
fn several_files_wait_in_one_load_window() {
    use egui_kittest::kittest::Queryable;
    let (_dir, [a, b, c]) = airfoil_folder();
    let mut h = harness();
    h.run_steps(2);
    // Chosen in another order: listed by name.
    h.state_mut().open_airfoil_paths(&[c.clone(), a.clone(), b.clone()]);
    h.run_steps(4);
    let many = load_many_window(&h);
    let names: Vec<String> = many.files.iter().map(|f| f.as_ref().map_or_else(|u| u.source.clone(), |r| r.source.clone())).collect();
    assert_eq!(names, ["a.dat", "b.dat", "c.dat"]);
    assert_eq!((many.selected, many.readable(), many.load_label()), (0, 2, "Load 2 airfoils".to_string()));
    assert_eq!(many.files[1].as_ref().map(|r| r.findings().len()).ok(), Some(1));
    let reason = many.files[2].as_ref().err().map(|u| u.reason.clone());
    assert_eq!(reason.as_deref(), Some("No coordinates in c.dat: the file needs x y pairs, one point per line."));
    assert!(h.state().airfoil.is_none(), "nothing is loaded before the answer");
    assert!(h.query_by_label("Open airfoils").is_some(), "the title");
    for name in ["a.dat", "b.dat", "c.dat"] {
        assert!(h.query_by_role_and_label(egui::accesskit::Role::ListItem, name).is_some(), "{name} is listed");
    }
    let read = |path: &std::path::Path| spline_airfoil_designer::io::parse_airfoil_text(&std::fs::read_to_string(path).unwrap(), None).unwrap().read_points.len();
    let (a_points, b_points) = (read(&a), read(&b));
    assert!(h.query_by_label_contains(&format!("a.dat holds {a_points} points, written with 6 decimals.")).is_some(), "the first file is shown");
    assert!(h.query_by_label("Load 2 airfoils").is_some() && h.query_by_label("Cancel").is_some());
    assert!(h.query_by_label("Load corrected").is_none() && h.query_by_label("Load as read").is_none());
    let first = h.get_by_role_and_label(egui::accesskit::Role::ListItem, "a.dat");
    assert!(egui_kittest::kittest::NodeT::accesskit_node(&first).is_focused(), "the list has the keys");
    shot(&mut h, "s_load_many");

    // b.dat selected: its mistake with its check box; cleared, it stays so.
    h.get_by_role_and_label(egui::accesskit::Role::ListItem, "b.dat").click();
    h.run_steps(3);
    assert_eq!(load_many_window(&h).selected, 1);
    assert!(h.query_by_label_contains("b.dat has 1 mistake that would make the fitted curve loop or turn back.").is_some());
    shot(&mut h, "s_load_many_mistakes");
    if let Some(crate::dialogs::Dialog::LoadMany(m)) = &mut h.state_mut().dialog {
        m.report_mut().unwrap().accept[0] = false;
    }
    h.run_steps(2);
    // c.dat: why it is not loaded, and the boxes that place the others.
    h.get_by_role_and_label(egui::accesskit::Role::ListItem, "c.dat").click();
    h.run_steps(3);
    assert!(h.query_by_label_contains("No coordinates in c.dat: the file needs x y pairs, one point per line. It is not loaded; the other files are.").is_some());
    assert!(h.query_by_label("Normalize to unit chord").is_some());
    shot(&mut h, "s_load_many_unread");
    // Up moves the selection while the list has the keys; b keeps its checks.
    key(&mut h, egui::Key::ArrowUp, egui::Modifiers::NONE);
    h.run_steps(2);
    let many = load_many_window(&h);
    assert_eq!(many.selected, 1, "Up selects b.dat");
    assert_eq!(many.report().unwrap().accept, [false], "b.dat keeps its own checks");
    // Normalize places every file.
    h.get_by_label("Normalize to unit chord").click();
    h.run_steps(3);
    assert!(load_many_window(&h).frame.normalize);
    let b_loads = load_many_window(&h).report().unwrap().loads().to_vec();
    assert!((spline_airfoil_designer::geometry::Chord::of(&b_loads).unwrap().length() - 1.0).abs() < 1e-9, "b.dat at unit chord");
    h.get_by_label("Load 2 airfoils").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, "Loaded 2 airfoils, normalized | 1 could not be read");
    let airfoils = h.state().projects.airfoils();
    assert_eq!(airfoils.len(), 2);
    assert_eq!(airfoils[1].outline.coordinates, b_loads, "b.dat as read (its mistake left in), normalized");
    assert_eq!(airfoils[1].outline.coordinates.len(), b_points);
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "a", "the first is shown");
    assert!(h.state().store.bool("load/normalize", false), "the box is kept");
    assert!(h.state().messages.shown(true).any(|m| m.text.starts_with("No coordinates in c.dat")), "the message log says why");
    let keys: Vec<_> = airfoils.iter().map(|a| a.key).collect();
    assert!(keys.iter().all(|k| h.state().explorer.open_airfoils.contains(k)), "each airfoil's folder opens");
    assert_eq!(h.state().store.recent_files().first().map(|f| f.ends_with("a.dat")), Some(true), "the first tops the recent files");
    shot(&mut h, "s_load_many_loaded");
}

/// File > Open folder of airfoils takes every airfoil file of the folder,
/// by name (not spline files, not other files); Cancel loads none, and an
/// airfoil the project holds already is not added again. A folder without
/// airfoils says so; one with a single airfoil opens it as one file.
#[test]
fn a_folder_of_airfoils_opens_in_the_load_window() {
    use egui_kittest::kittest::Queryable;
    let (dir, _) = airfoil_folder();
    let mut h = harness();
    h.run_steps(2);
    // The File menu has it under Open airfoil.
    key(&mut h, egui::Key::F, egui::Modifiers::ALT);
    h.run_steps(2);
    let (open, folder) = (h.get_by_label("Open airfoil...").rect(), h.get_by_label("Open folder of airfoils...").rect());
    assert!(folder.top() > open.top() && (folder.left() - open.left()).abs() < 1.0, "{open:?} {folder:?}");
    shot(&mut h, "s_file_menu");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    h.state_mut().open_airfoil_paths(&[dir.path().to_path_buf()]);
    h.run_steps(3);
    let names: Vec<String> = load_many_window(&h).files.iter().map(|f| f.as_ref().map_or_else(|u| u.source.clone(), |r| r.source.clone())).collect();
    assert_eq!(names, ["a.dat", "b.dat", "c.dat"]);
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none() && h.state().projects.airfoils().is_empty());
    assert_eq!(h.state().status, "Cancelled: the airfoils were not loaded");
    // Enter loads (the list has the keys); a second time adds nothing.
    for _ in 0..2 {
        h.state_mut().open_airfoil_paths(&[dir.path().to_path_buf()]);
        h.run_steps(3);
        key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
        h.run_steps(3);
        assert!(h.state().dialog.is_none());
        assert_eq!(h.state().projects.airfoils().len(), 2);
        assert_eq!(h.state().status, "Loaded 2 airfoils | 1 could not be read");
    }
    // No airfoils in a folder; one alone opens as one file.
    let empty = tempfile::tempdir().unwrap();
    std::fs::write(empty.path().join("notes.txt"), "notes").unwrap();
    let name = crate::actions::file_name(empty.path());
    h.state_mut().open_airfoil_paths(&[empty.path().to_path_buf()]);
    h.run_steps(2);
    assert_eq!(h.state().status, format!("No airfoils in {name}: the folder holds no .dat files."));
    std::fs::copy(dir.path().join("a.dat"), empty.path().join("a.dat")).unwrap();
    h.state_mut().open_airfoil_paths(&[empty.path().to_path_buf()]);
    h.run_steps(3);
    assert_eq!(load_window(&h).title(), "Open airfoil");
}

/// Files the browser read together (its picker, a folder, a drop) wait in
/// the same window: a file of another type is listed as not read, a
/// project among them opens alone, a folder without airfoils says so, and
/// so do several (a drop is never ignored silently); a folder that could
/// not be read says so as the desktop does.
#[test]
fn files_read_together_wait_in_one_load_window() {
    use crate::actions::ReadFile;
    let (_dir, [a, b, _]) = airfoil_folder();
    let file = |name: &str, bytes: Vec<u8>| ReadFile { name: name.into(), bytes: Ok(bytes), path: None, folder: false };
    let unread_folder = |name: &str| ReadFile { name: name.into(), bytes: Err("Access is denied".into()), path: None, folder: true };
    let mut h = harness();
    h.run_steps(2);
    let mut files = vec![file("a.dat", std::fs::read(&a).unwrap()), file("b.dat", std::fs::read(&b).unwrap()), file("notes.txt", b"notes".to_vec())];
    files.push(unread_folder("uiuc"));
    h.state_mut().open_read_files(files, &["uiuc".into()]);
    h.run_steps(3);
    let many = load_many_window(&h);
    assert_eq!(many.readable(), 2);
    let reasons: Vec<&str> = many.files.iter().filter_map(|f| f.as_ref().err()).map(|u| u.reason.as_str()).collect();
    assert_eq!(reasons, ["Cannot open notes.txt: it is not an airfoil file (.dat).", "Cannot read the folder uiuc: access is denied"]);
    h.state_mut().dialog = None;
    h.state_mut().open_read_files(vec![], &["uiuc".into()]);
    h.run_steps(2);
    assert_eq!(h.state().status, "No airfoils in uiuc: the folder holds no .dat files.");
    h.state_mut().open_read_files(vec![], &["uiuc".into(), "selig".into()]);
    h.run_steps(2);
    assert_eq!(h.state().status, "No airfoils in the 2 folders: they hold no .dat files.");
    h.state_mut().open_read_files(vec![unread_folder("uiuc")], &["uiuc".into()]);
    h.run_steps(2);
    assert_eq!(h.state().status, "Cannot read the folder uiuc: access is denied");
    // One file alone: the window for one file.
    h.state_mut().open_read_files(vec![file("a.dat", std::fs::read(&a).unwrap())], &[]);
    h.run_steps(3);
    assert_eq!(load_window(&h).title(), "Open airfoil");
}

/// A folder of `n` airfoil files (NACA 2412 drawn at chords 1 to `n`,
/// a.dat on), and a text file beside them, which is listed as not read.
#[cfg(test)]
fn many_airfoils(n: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let naca = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
    for i in 0..n {
        let name = format!("a{i:03}");
        std::fs::write(dir.path().join(format!("{name}.dat")), drawn(&name, &naca, 1.0 + i as f64, 0.0, (0.0, 0.0), 5)).unwrap();
    }
    dir
}

/// Airfoil files that take long to read are read behind a progress bar,
/// as a project is opened (the dialog "Opening airfoils": "Reading 25
/// files", the bar, what Cancel leaves, Cancel); read within a second
/// they go to the load window at once. The window is drawn meanwhile: the
/// browser reads them a slice of time a frame, the desktop's threads read
/// them while the frames go on. Read, the dialog turns into the load
/// window with every file in its place; Cancel (or Esc) loads none.
#[test]
fn airfoils_long_to_read_are_read_behind_a_progress_bar() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    let dir = many_airfoils(24);
    std::fs::write(dir.path().join("notes.dat"), "notes\nno numbers\n").unwrap();
    let names: Vec<String> = (0..24).map(|i| format!("a{i:03}.dat")).chain(["notes.dat".to_string()]).collect();
    // A frame reads one file, on the window's thread (as the browser does).
    let slow = || {
        let mut h = harness();
        h.state_mut().work_threads = 0;
        h.state_mut().file_slice = std::time::Duration::ZERO;
        h.run_steps(2);
        h
    };
    let share = |h: &Harness<'static, App>| match &h.state().dialog {
        Some(Dialog::ReadingAirfoils(reading)) => Some(reading.progress()),
        _ => None,
    };
    let listed = |h: &Harness<'static, App>| match &h.state().dialog {
        Some(Dialog::LoadMany(m)) => m.files.iter().map(|f| f.as_ref().map_or_else(|u| u.source.clone(), |r| r.source.clone())).collect::<Vec<_>>(),
        _ => panic!("the load window for several files is not open"),
    };

    // Read within the first slice: the load window at once.
    let mut at_once = harness();
    at_once.state_mut().open_airfoil_paths(&[dir.path().to_path_buf()]);
    assert_eq!(listed(&at_once), names);

    let mut h = slow();
    h.state_mut().open_airfoil_paths(&[dir.path().to_path_buf()]);
    let mut last = share(&h).expect("the dialog is open");
    assert_eq!(last, 1.0 / 25.0, "one file read");
    assert_eq!(h.state().status, "Opening 25 files", "the status line says what goes on");
    let mut frames = 0;
    while share(&h).is_some() {
        h.step();
        frames += 1;
        assert!(frames < 100, "the reading ends");
        let Some(now) = share(&h) else { break };
        assert!(now > last, "frame {frames}: {now} after {last}");
        last = now;
        // A window inside the main one is laid out a frame before it shows.
        if frames >= 2 {
            assert!(h.query_by_label("Opening airfoils").is_some(), "frame {frames}");
            assert!(h.query_by_label("Reading 25 files").is_some(), "frame {frames}");
            assert!(h.query_by_label("Cancel leaves the project as it was.").is_some(), "frame {frames}");
            assert!(h.query_by_label("Cancel").is_some(), "frame {frames}");
        }
        if frames == 6 {
            shot(&mut h, "l_reading_airfoils");
        }
    }
    // A file a frame, the first as the reading began.
    assert_eq!(frames, 24);
    assert_eq!(listed(&h), names);
    let reason = match &h.state().dialog {
        Some(Dialog::LoadMany(m)) => m.files[24].as_ref().err().map(|u| u.reason.clone()),
        _ => None,
    };
    assert_eq!(reason.as_deref(), Some("No coordinates in notes.dat: the file needs x y pairs, one point per line."));
    h.run_steps(3);
    assert!(h.query_by_label("Load 24 airfoils").is_some(), "the load window shows");
    shot(&mut h, "l_reading_airfoils_read");
    h.get_by_label("Load 24 airfoils").click();
    h.run_steps(3);
    assert_eq!(h.state().status, "Loaded 24 airfoils | 1 could not be read");
    let airfoils = h.state().projects.airfoils();
    assert_eq!(airfoils.len(), 24);
    assert_eq!(airfoils[23].outline.name, "a023");
    assert_eq!(airfoils[23].outline.precision, 5);

    // Cancel gives the reading up: the project is as it was.
    let mut cancelled = slow();
    cancelled.state_mut().new_naca_airfoil("0012", 41, true);
    cancelled.run_steps(2);
    cancelled.state_mut().open_airfoil_paths(&[dir.path().to_path_buf()]);
    cancelled.run_steps(2);
    assert!(share(&cancelled).is_some_and(|s| s < 1.0));
    cancelled.get_by_label("Cancel").click();
    cancelled.run_steps(3);
    assert!(cancelled.state().dialog.is_none());
    assert_eq!(cancelled.state().status, "Cancelled: the airfoils were not loaded");
    assert_eq!(cancelled.state().projects.label(), "Unsaved project*\n1 airfoil, 0 optimization runs");
    // So does Esc.
    cancelled.state_mut().open_airfoil_paths(&[dir.path().to_path_buf()]);
    cancelled.run_steps(2);
    key(&mut cancelled, egui::Key::Escape, egui::Modifiers::NONE);
    cancelled.run_steps(2);
    assert!(cancelled.state().dialog.is_none());
    assert_eq!(cancelled.state().status, "Cancelled: the airfoils were not loaded");

    // Files the browser read: the same.
    let mut read = slow();
    let files = names.iter().map(|n| crate::actions::ReadFile { name: n.clone(), bytes: Ok(std::fs::read(dir.path().join(n)).unwrap()), path: None, folder: false }).collect();
    read.state_mut().open_read_files(files, &[]);
    assert!(share(&read).is_some());
    for _ in 0..100 {
        if share(&read).is_none() {
            break;
        }
        read.step();
    }
    assert_eq!(listed(&read), names);

    // Threads of their own (the desktop): the frames go on while they
    // read, and every file is in its place.
    let mut threads = harness();
    threads.state_mut().file_slice = std::time::Duration::ZERO;
    threads.run_steps(2);
    assert!(threads.state().work_threads >= 1);
    threads.state_mut().open_airfoil_paths(&[dir.path().to_path_buf()]);
    let start = std::time::Instant::now();
    while share(&threads).is_some() {
        threads.step();
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "the reading ends");
    }
    assert_eq!(listed(&threads), names);
    let points = |h: &Harness<'static, App>| match &h.state().dialog {
        Some(Dialog::LoadMany(m)) => m.files.iter().filter_map(|f| f.as_ref().ok()).map(|r| r.loads().to_vec()).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    assert_eq!(points(&threads), points(&at_once), "read as on one thread");
}

/// Dropping several airfoil files, or a folder, opens them in the load
/// window for several files.
#[test]
fn dropping_several_files_or_a_folder_opens_them_together() {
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
    let (dir, [a, b, _]) = airfoil_folder();
    let mut h = harness();
    h.run_steps(2);
    for path in [a, b] {
        h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(path)));
    }
    h.run_steps(3);
    assert_eq!(load_many_window(&h).files.len(), 2);
    h.state_mut().dialog = None;
    h.run_steps(2);
    h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(dir.path().to_path_buf())));
    h.run_steps(3);
    assert_eq!(load_many_window(&h).files.len(), 3);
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
    load_offered(&mut h);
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
    assert!(h.state().status.starts_with("Fitting ") && h.state().status.ends_with(" 8 control points, degree 5, G0 continuity"), "{}", h.state().status);
    finish(&mut h);
    {
        let app = h.state();
        let (s, a) = (&app.settings, app.airfoil.as_ref().unwrap());
        // The settings are the user's: two sections, G3 where they join smoothly.
        assert_eq!((s.sections.value.value, s.continuity, a.num_sections()), (2, 3, 2));
        assert!(a.seams[0].corner && breaks(app)[0] > 150.0, "{:?}", breaks(app));
        // The run keeps its settings as they were set, and says that the
        // nose was looked at; its curve is G0 there.
        let run = &app.projects.runs()[0];
        let set = &run.spline_config;
        assert_eq!((set.continuity.name(), set.split_at_corners, set.junction_continuity.len()), ("G3", true, 0));
        assert_eq!(run.fitted_continuity(), ["G0"]);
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
    assert!(h.state().status.starts_with("Fitting ") && h.state().status.ends_with(" 8 control points, degree 5, G3 continuity"), "{}", h.state().status);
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
    load_offered(&mut h);
    // It joins the wedge in the project; nothing is asked.
    assert!(h.state().dialog.is_none());
    let names: Vec<&str> = h.state().projects.airfoils().iter().map(|a| a.outline.name.as_str()).collect();
    assert_eq!(names[names.len() - 2..], ["wedge", "flapped"]);
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "flapped");
    assert_eq!(spline_airfoil_designer::bspline_varpro::corners::clear_corners(&h.state().airfoil.as_ref().unwrap().coordinates, None).len(), 2);
    assert!(h.query_by_label(SHARP).is_some());
    shot(&mut h, "n_flap_corner");
    // (The curve has to round the kink: stopped, as the smooth nose.)
    h.state_mut().on_fit();
    assert!(h.state().status.starts_with("Fitting ") && h.state().status.ends_with(" 8 control points, degree 5, G0 continuity"), "{}", h.state().status);
    h.run_steps(3);
    h.state_mut().on_cancel();
    finish(&mut h);
    {
        let app = h.state();
        let a = app.airfoil.as_ref().unwrap();
        let at: Vec<f64> = (0..a.junctions.len()).map(|k| a.junction_point(k).unwrap().x).collect();
        assert!(at.len() == 1 && at[0].abs() < 1e-9 && a.seams[0].corner, "{at:?}");
        assert_eq!((app.settings.sections.value.value, app.settings.continuity), (2, 3));
        let run = app.projects.runs().last().unwrap();
        assert!(run.spline_config.split_at_corners && run.result.cancelled);
        assert_eq!(run.control_points_per_section(), 8);
    }
    shot(&mut h, "n_flap_corner_fit");
    // The info box and the table's Per junction say what each run's curve
    // is: G0 where it joined a sharp nose.
    let runs: Vec<(String, u32)> = h.state().projects.runs().iter().map(|r| (h.state().projects.airfoil_name(r.airfoil).to_string(), r.number)).collect();
    let mut said = Vec::new();
    for (airfoil, number) in &runs {
        h.state_mut().projects.selected = [Row::Run(*number)].into();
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
    let cells = |h: &Harness<'static, App>, name: &str| -> Vec<String> {
        let column = crate::runs::COLUMNS.iter().position(|c| c.name == name).unwrap();
        h.state().run_rows().iter().map(|(_, cells)| cells[column].1.clone()).collect()
    };
    // The flapped airfoil's run first: its folder, of fewer runs, sorts
    // first by the Run column.
    assert_eq!(cells(&h, "Per junction"), ["G0", "G0", "G3"]);
    // Its Continuity column, what was set.
    assert_eq!(cells(&h, "Continuity"), ["G3", "G3", "G3"]);
    // Loading such a run's settings sets the sidebar to what was set: G3,
    // corners looked for.
    h.state_mut().settings.continuity = 1;
    h.state_mut().load_settings(Row::Run(runs[0].1));
    h.run_steps(2);
    assert_eq!((h.state().settings.continuity, h.state().settings.corners), (3, true));
}

/// Where a run's sections have different control-point counts (both
/// sections of a sharp nose end at its corner, and each takes of the count
/// what its points determine), whatever shows its control points says each
/// section's, "13, 12": the status line, the plan line, the info box, the
/// report, the control points' table, the run table and the runs plot's
/// labels. Sections alike keep "2 × 8" (the run table: "8", beside its
/// Sections). The run table sorts the column by the total of the sections;
/// the runs plot and a condition take the most of any section.
#[test]
fn control_points_that_differ_read_per_section() {
    use crate::runs::CONTROL_POINTS_COLUMN;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    // A sharp nose, 14 points over it and 13 under it (the nose one of
    // both): the upper section takes 13 control points at most, the lower 12.
    let half = |x: f64| 0.2 * x * (1.0 - x);
    let upper = (0..14).map(|i| 1.0 - i as f64 / 13.0).map(|x| format!("{x} {}\n", half(x)));
    let lower = (1..13).map(|j| j as f64 / 12.0).map(|x| format!("{x} {}\n", -half(x)));
    h.state_mut().paste_text(&format!("diamond\n{}", upper.chain(lower).collect::<String>()));
    load_offered(&mut h);
    {
        let a = h.state().airfoil.as_ref().unwrap();
        assert_eq!((a.name.as_str(), a.num_sections(), a.seams[0].corner), ("diamond", 2, true));
    }
    let fit = |h: &mut Harness<'static, App>, count: usize| {
        h.state_mut().settings.control_points.value.set(count);
        h.run_steps(2);
        h.state_mut().on_fit();
        let announced = h.state().status.clone();
        finish(h);
        announced
    };
    // The announcement says what each section gets, as the fit does.
    assert_eq!(fit(&mut h, 25), "Fitting diamond: 13, 12 control points, degree 5, G0 continuity");
    {
        let app = h.state();
        assert_eq!(app.fit.as_ref().unwrap().section_counts(), [13, 12]);
        assert!(app.status.starts_with("Fitted diamond: 13, 12 control points, max deviation "), "{}", app.status);
    }
    shot(&mut h, "counts_per_section");
    let differ = h.state().projects.runs()[0].number;
    let info = |h: &Harness<'static, App>| h.state().info().pairs.iter().find(|(l, _)| l == "Control points").map(|(_, v)| v.clone());
    h.state_mut().projects.selected = [Row::Run(differ)].into();
    h.run_steps(3);
    assert_eq!(info(&h).as_deref(), Some("13, 12"));
    assert_eq!(h.state_mut().report_what().as_deref(), Some("A fixed-count fit of 13, 12 control points."));
    assert_eq!(h.state_mut().point_table(2).about, "diamond: degree 5, 13, 12 control points");
    // The report's Control points, with the chain's count under it.
    h.state_mut().store.set_bool("report/open/Curve", true);
    h.run_steps(3);
    let column = h.state().regions.report.unwrap();
    assert_eq!(h.get_all_by_label("13, 12").filter(|n| column.contains(n.rect().center())).count(), 1, "the report's Control points");
    assert!(h.query_by_label("24 in the chain").is_some());
    shot(&mut h, "counts_per_section_report");
    // Two runs of sections alike.
    fit(&mut h, 12);
    fit(&mut h, 8);
    let alike = h.state().projects.runs().last().unwrap().number;
    h.state_mut().projects.selected = [Row::Run(alike)].into();
    h.run_steps(3);
    assert_eq!(info(&h).as_deref(), Some("2 × 8"));
    // The run table: each section's where they differ, sorted by the total
    // of the sections (16, 24, 25).
    {
        let app = h.state_mut();
        app.explorer.sort = (CONTROL_POINTS_COLUMN, true);
        app.explorer.x_axis = crate::runs::XAxis::Column(CONTROL_POINTS_COLUMN);
        app.explorer.forget_points();
        app.refresh_comparison();
    }
    h.run_steps(3);
    let cells: Vec<String> = h.state().run_rows().iter().map(|(_, cells)| cells[CONTROL_POINTS_COLUMN].1.clone()).collect();
    assert_eq!(cells, ["8", "12", "13, 12"]);
    shot(&mut h, "counts_per_section_table");
    // The runs plot: at the most of any section, labelled with each's.
    {
        let c = &h.state().comparison;
        let mut xs: Vec<f64> = c.points.iter().map(|p| p[0]).collect();
        xs.sort_by(f64::total_cmp);
        assert_eq!(xs, [8.0, 12.0, 13.0]);
        assert!(c.labels.iter().any(|l| l.starts_with(&format!("Run {differ}: 13, 12 control points, "))), "{:?}", c.labels);
        assert!(c.labels.iter().any(|l| l.starts_with(&format!("Run {alike}: 2 × 8 control points, "))), "{:?}", c.labels);
    }
    h.get_by_label("Chart").click();
    h.run_steps(3);
    shot(&mut h, "counts_per_section_chart");
    h.get_by_label("Rows").click();
    h.run_steps(3);
    // A condition on the column compares the most of any section.
    {
        let app = h.state_mut();
        app.explorer.filters.excluded.insert(CONTROL_POINTS_COLUMN, Default::default());
        app.explorer.filters.said.insert(CONTROL_POINTS_COLUMN, "<=12".into());
        app.explorer.forget_points();
        app.refresh_comparison();
    }
    h.run_steps(3);
    let cells: Vec<String> = h.state().run_rows().iter().map(|(_, cells)| cells[CONTROL_POINTS_COLUMN].1.clone()).collect();
    assert_eq!(cells, ["8", "12"]);
}

/// A sweep shows the runs of its settings beside its own, their continuity
/// compared as fitted, as a refit that replaces a run compares it: at a
/// sharp nose of two sections, a run whose settings say G2 is G0 there, as
/// the fits of a G3 sweep are, and is one of the sweep's series.
#[test]
fn a_sweep_compares_the_continuity_as_fitted() {
    let mut h = harness();
    // A wedge: straight sides meeting at a point.
    let xs: Vec<f64> = (0..=200).map(|i| 1.0 - i as f64 * 0.005).collect();
    let half = |x: f64| 0.1 * x.min(1.0 - x) + 0.02 * x;
    let upper = xs.iter().map(|&x| format!("{x} {}\n", half(x)));
    let lower = xs.iter().rev().skip(1).map(|&x| format!("{x} {}\n", -half(x)));
    h.state_mut().paste_text(&format!("wedge\n{}", upper.chain(lower).collect::<String>()));
    load_offered(&mut h);
    {
        let s = &mut h.state_mut().settings;
        s.sections.value.set(2);
        s.continuity = 2;
        s.control_points.value.set(8);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let run = &h.state().projects.runs()[0];
        assert_eq!((run.spline_config.continuity.name(), run.fitted_continuity()), ("G2", vec!["G0".to_string()]));
    }
    // G3 over 9 and 10 control points.
    {
        let app = h.state_mut();
        app.settings.continuity = 3;
        app.settings.control_points.value.set(9);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(10);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().projects.runs().len(), 3);
    let xs: Vec<f64> = h.state().comparison.points.iter().map(|p| p[0]).collect();
    assert_eq!(xs, [8.0, 9.0, 10.0]);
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
    // An airfoil added is a change to the project.
    assert_eq!(h.state().projects.label(), "Unsaved project*\n1 airfoil, 0 optimization runs");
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
        assert_eq!(app.projects.current, Some(app.projects.airfoils()[1].key));
    }
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().settings.control_points.value.set(12);
    h.state_mut().on_fit();
    finish(&mut h);
    let ids: Vec<spline_airfoil_designer::project::AirfoilKey> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    {
        let app = h.state();
        // A run names the airfoil it fitted; the same settings on another
        // airfoil are a run of their own.
        let of: Vec<(u32, &str)> = app.projects.runs().iter().map(|r| (r.number, app.projects.airfoil_name(r.airfoil))).collect();
        assert_eq!(of, vec![(1, "naca2412"), (2, "naca0012"), (3, "naca0012")]);
        let airfoil = COLUMNS.iter().position(|c| c.name == "Airfoil").unwrap();
        let cells: Vec<String> = app.run_rows().iter().map(|(_, cells)| cells[airfoil].1.clone()).collect();
        assert_eq!(cells, vec!["naca2412", "naca0012", "naca0012"]);
    }
    shot(&mut h, "s_two_airfoils");
    // The Data section names the airfoil on screen; another is picked in
    // the table, by one of its runs.
    assert_eq!(h.state().airfoil.as_ref().unwrap().display_name(), "naca0012");
    assert_eq!(h.query_all_by_label("naca0012").count(), 5, "its folder and two runs in the table, the Data section and the info box");
    // Selecting a run of the other airfoil shows that airfoil and the fit.
    let first = h.state().projects.runs()[0].number;
    h.state_mut().select_run(Row::Run(first));
    h.run_steps(3);
    {
        let app = h.state();
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 2412");
        assert_eq!(app.projects.current, Some(ids[0]));
        assert_eq!(app.projects.shown_run, Some(first));
        assert_eq!(app.fit.as_ref().unwrap().section_counts(), vec![10, 10]);
    }
    // The list shows an airfoil with its latest fit.
    h.state_mut().switch_airfoil(ids[1]);
    h.run_steps(3);
    assert_eq!(h.state().status, "Showing naca0012 (81 points), run 3");
    assert_eq!(h.state().fit.as_ref().unwrap().section_counts(), vec![12, 12]);
    // The same airfoil opened again is the one the project holds.
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    assert_eq!(h.state().projects.airfoils().len(), 2);
    assert_eq!(h.state().projects.current, Some(ids[0]));
    assert_eq!(h.state().projects.shown_run, Some(first));
    // A fit of these settings replaces the run of this airfoil only.
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().projects.runs().len(), 4);

    // Saved and opened again: the airfoils, and each run on its own.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("two.asfproj");
    save_project(h.state().projects.file.as_ref().unwrap(), &path);
    let mut again = harness();
    assert!(again.state_mut().open_project(&path));
    again.run_steps(3);
    {
        let app = again.state();
        assert_eq!(app.status, "Opened two.asfproj with 2 airfoils and 4 runs");
        assert_eq!(app.projects.label(), "two.asfproj\n2 airfoils, 4 optimization runs");
        assert_eq!(app.projects.file.as_ref().unwrap().runs_of(ids[1]).count(), 2);
        // The table's first row is selected, as by a click on it: 2412's
        // folder (two runs each, in the order of the project), its best
        // run shown in the plots, on its airfoil, and in the info box; the
        // folder opens to it, 0012's stays closed.
        let runs = app.projects.runs();
        let best = app.projects.best_run_of(ids[0]).unwrap().clone();
        assert_eq!(app.projects.selected.iter().collect::<Vec<_>>(), [&Row::Airfoil(ids[0])]);
        assert_eq!(app.projects.shown_run, Some(best.number));
        assert_eq!(app.explorer.open_airfoils.iter().copied().collect::<Vec<_>>(), [ids[0]]);
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 2412");
        assert_eq!(app.fit.as_ref().unwrap().section_counts(), best.result.section_counts());
        let info = app.info();
        assert_eq!((info.airfoil.unwrap().0.as_str(), info.note, info.pairs[0].1.as_str()), ("naca2412", None, "VarPro LM"));
        // The sidebar has the settings of the last run, as the work was left.
        assert_eq!(app.settings.control_points.value.value as usize, runs[3].spline_config.num_control_points);
        assert_ne!(runs[0].spline_config.num_control_points, runs[3].spline_config.num_control_points);
    }
    // No list of the airfoils in the Data section: its name, as a label.
    assert_eq!(again.query_all_by_label("naca2412").count(), 5, "its folder and two runs in the table, the Data section and the sheet's title");

    // Removing an airfoil takes its runs along; restoring brings both back.
    h.state_mut().switch_airfoil(ids[1]);
    h.run_steps(3);
    // (The info box stays with the selected run, one of the other airfoil.)
    assert_eq!(h.state().info().airfoil.unwrap().0, "naca2412");
    assert_eq!(h.query_all_by_label("naca0012").count(), 5, "its folder and two runs in the table, the Data section and the sheet's title");
    h.state_mut().confirm_remove_airfoil();
    h.run_steps(3);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::Confirm(_))), "it has runs: asked first");
    shot(&mut h, "s_remove_airfoil");
    h.get_by_label("Remove naca0012").click();
    h.run_steps(3);
    {
        let app = h.state();
        assert_eq!(app.status, "Removed naca0012 and its 2 runs from the project. Edit > Restore deleted runs brings them back.");
        assert_eq!((app.projects.airfoils().len(), app.projects.runs().len()), (1, 2));
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 2412");
    }
    // The table shows the runs that are left, and the restored ones again.
    assert!(h.query_all_by_label("naca0012").next().is_none());
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(h.query_all_by_label("naca0012").count(), 5, "its folder and two runs in the table, the Data section and the info box");
    {
        let app = h.state();
        assert_eq!(app.status, "Restored naca0012 and its 2 runs");
        assert_eq!(app.projects.airfoils().iter().map(|a| a.key).collect::<Vec<_>>(), ids);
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
    assert_eq!(h.state().status, "Removed naca4415 from the project. Edit > Restore deleted runs brings them back.");
}

/// NACA 0012 without its nose point: two sections meet at a point
/// inserted on the axis between the two points beside the nose.
fn naca0012_without_nose(h: &mut Harness<'static, App>) {
    use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
    let mut points: Vec<spline_airfoil_designer::Vec2> = Naca4::new("0012", true).unwrap().points(81).into_iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    points.remove(80);
    assert!(h.state_mut().set_airfoil(points, "naca0012_no_nose", "NACA 0012 without its nose point", 6, "", "Created"));
    h.state_mut().settings.sections.value.set(2);
    h.state_mut().settings.control_points.value.set(10);
    h.run_steps(2);
}

/// A run's junctions stand where its own cut put them, an inserted one
/// too: the profile's ticks and chips, the trace's lines and the
/// report's places, also after settings or a sweep cut the outline
/// otherwise.
#[test]
fn a_run_draws_its_junctions_on_its_own_cut() {
    use egui_kittest::kittest::Queryable;
    use spline_airfoil_designer::geometry::Place;
    let mut h = harness();
    naca0012_without_nose(&mut h);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().store.set_bool("report/open/Junctions", true);
    h.run_steps(3);
    let run = h.state().projects.runs()[0].clone();
    let cut = run.cut.clone().expect("the run keeps its cut");
    let Place::Inserted { point, .. } = cut.junctions[0] else { panic!("{:?}", cut.junctions) };
    // The tick on the curve, at the inserted point.
    let fit = h.state().fit.clone().unwrap();
    let end = fit.curves()[0].point(1.0);
    assert!((end - point).norm() < 1e-9, "{end:?} {point:?}");
    let chips = h.state().main_plot.drawn.chips.clone();
    assert_eq!(chips.len(), 1);
    assert!(chips[0].2.starts_with("Junction at the nose, fitted G"), "{}", chips[0].2);
    let column = h.state().regions.report.unwrap();
    assert!(h.query_all_by_label_contains("Junction at the nose, fitted G").any(|n| column.x_range().contains(n.rect().center().x)));
    // The trace's line at the junction, its chip saying it.
    assert_eq!(h.state().trace.drawn.junctions.len(), 1);
    // Settings that would cut the outline otherwise change nothing of the
    // run shown.
    h.state_mut().settings.sections.value.set(4);
    h.run_steps(3);
    assert_eq!(h.state().airfoil.as_ref().unwrap().cut(), cut);
    assert!(h.state().main_plot.drawn.chips[0].2.starts_with("Junction at the nose"));
    // A sweep of the section count shows its best on that run's own cut.
    {
        let s = &mut h.state_mut().settings;
        s.sections.value.set(2);
        s.sections.toggle(true);
        s.sections.end.set(4);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    let shown = h.state().projects.shown_run.and_then(|n| h.state().projects.run(n)).cloned().unwrap();
    assert_eq!(h.state().airfoil.as_ref().unwrap().cut(), shown.cut.clone().unwrap());
    let sections = shown.result.section_counts().len();
    let chips = &h.state().main_plot.drawn.chips;
    assert_eq!(chips.len(), sections - 1);
    assert!(chips.iter().all(|c| c.2.starts_with("Junction at ")), "{chips:?}");
}

/// NACA 2412 in two sections fitted G2, its report's Junctions group open.
fn naca2412_fitted_g2(h: &mut Harness<'static, App>) {
    h.state_mut().new_naca_airfoil("2412", 61, true);
    h.run_steps(2);
    {
        let s = &mut h.state_mut().settings;
        s.sections.value.set(2);
        s.continuity = 2;
        s.control_points.value.set(10);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(h);
    h.state_mut().store.set_bool("report/open/Junctions", true);
    h.state_mut().store.set_bool("report/open/Curve", true);
    h.run_steps(3);
}

/// A junction's chips on the profile and the trace, and the report's
/// junction block and Continuity row, say the continuity the run was
/// fitted with, whatever the settings say since.
#[test]
fn the_junctions_say_the_continuity_fitted() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    naca2412_fitted_g2(&mut h);
    h.state_mut().settings.continuity = 3;
    h.run_steps(3);
    let chips: Vec<(String, bool)> = h.state().main_plot.drawn.chips.iter().map(|c| (c.1.clone(), c.3)).collect();
    assert_eq!(chips, [("G2".to_string(), false)]);
    assert_eq!(h.state().trace.drawn.junctions.iter().map(|j| (j.1.clone(), j.2)).collect::<Vec<_>>(), chips);
    let column = h.state().regions.report.unwrap();
    assert!(h.query_all_by_label("Junction at the nose, fitted G2").any(|n| column.x_range().contains(n.rect().center().x)));
    // The Curve group's Continuity row, down the column (it scrolls).
    let rows: Vec<egui::Rect> = h.query_all_by_label("G2").map(|n| n.rect()).filter(|r| column.x_range().contains(r.center().x)).collect();
    assert!(!rows.is_empty(), "the Curve group's Continuity");
}

/// A junction fitted G2 whose curvature jumps past what the solver
/// settles: its chips on the profile and the trace get an alert border
/// and say what was found, and its report block heads with the
/// hollow-triangle lamp.
#[test]
fn a_jump_against_the_continuity_fitted_is_cautioned() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    naca2412_fitted_g2(&mut h);
    assert!(h.state().main_plot.drawn.chips.iter().all(|c| !c.3) && h.query_by_label_contains("but the curvature jumps").is_none());
    // The third control point from the junction moved off the curve: the
    // ends keep their place and tangent, the curvature jumps.
    {
        let fit = h.state_mut().fit.as_mut().unwrap();
        let section = &mut fit.section_control_points[0];
        let n = section.len();
        section[n - 3].y += 2e-3;
        // The report was of the curve before: measured again.
        fit.report = None;
    }
    h.run_steps(3);
    let jump = h.state().fit.as_ref().unwrap().report.as_ref().unwrap().fairness.as_ref().unwrap().junctions[0].curvature_jump;
    assert!(jump > 0.01, "{jump}");
    let said = format!("Fitted G2, but the curvature jumps by {} here.", spline_airfoil_designer::formatting::number(jump, ".2e"));
    let chip = h.state().main_plot.drawn.chips[0].clone();
    assert!(chip.3, "an alert border");
    assert!(chip.2.starts_with(&said) && chip.2.contains("
Junction at the nose, fitted G2: gap "), "{}", chip.2);
    assert_eq!(h.state().trace.drawn.junctions.iter().map(|j| j.2).collect::<Vec<_>>(), [true]);
    let column = h.state().regions.report.unwrap();
    let head = h.query_all_by_label("Junction at the nose, fitted G2").find(|n| column.x_range().contains(n.rect().center().x)).expect("the junction's block");
    assert_eq!(egui_kittest::kittest::NodeT::accesskit_node(&head).description(), Some(said.clone()));
    // The jump in the readout's own form, as the measures say it.
    let measured = h.state().fit.as_ref().unwrap().report.as_ref().unwrap().junction_rows()[0][3].clone();
    assert!(said.contains(&format!("jumps by {measured} here")), "{said} against {measured}");
    // The Junctions group closed keeps the caution in its head: its
    // values say it, and so does its tooltip.
    h.state_mut().store.set_bool("report/open/Junctions", false);
    h.run_steps(3);
    let group = h.query_all_by_label("Junctions").find(|n| column.x_range().contains(n.rect().center().x)).expect("the Junctions head");
    assert_eq!(egui_kittest::kittest::NodeT::accesskit_node(&group).description(), Some(said));
}

/// Phase 10 review: the caution is measured against the size of what
/// jumps. At a sharp nose fitted G3, where κ is 2e3 and dκ/ds 2e5, a
/// jump in dκ/ds of 1e-2 (a twenty-millionth of it, which the fixed
/// measure of 1e-4 cautioned, as it did four G3 noses of the airfoil
/// library) is no caution; a jump of a thousandth of it is.
#[test]
fn a_jump_at_a_sharp_nose_is_judged_by_its_size() {
    let mut h = harness();
    // NACA 4402, 2 % thick: in two sections at its nose, fitted G3.
    h.state_mut().new_naca_airfoil("4402", 161, true);
    h.run_steps(2);
    {
        let s = &mut h.state_mut().settings;
        s.sections.value.set(2);
        s.continuity = 3;
        s.control_points.value.set(14);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    let measures = |h: &Harness<'static, App>| {
        let fit = h.state().fit.clone().unwrap();
        let run = h.state().projects.shown().cloned();
        let facts = h.state().junction_facts(&fit, run.as_ref());
        let m = fit.report.as_ref().unwrap().fairness.as_ref().unwrap().junctions[0];
        let size = spline_airfoil_designer::analysis::junction_sizes(&fit.curves(), 1.0)[0];
        // The log's Junction caution column says the same, from the
        // measures the run stores.
        let mut stored = run.unwrap();
        stored.result = fit.clone();
        let of = h.state().projects.of_row(stored.airfoil);
        let column = &crate::runs::COLUMNS[crate::runs::column_named("Junction caution").unwrap()];
        assert_eq!(column.cell(&stored, of), crate::runs::Cell::Bool(facts[0].caution.is_some()));
        (facts[0].fitted.clone(), facts[0].caution.clone(), m.curvature_slope_jump, size)
    };
    let (fitted, caution, _, size) = measures(&h);
    assert_eq!(fitted.as_deref(), Some("G3"));
    assert!(size.curvature > 1e3 && size.curvature_slope > 1e5, "{size:?}");
    assert_eq!(caution, None);
    // The fourth control point from the nose moved: dκ/ds jumps there, by
    // as much as the move (κ keeps).
    let nudge = |h: &mut Harness<'static, App>, by: f64| {
        let fit = h.state_mut().fit.as_mut().unwrap();
        // The report was of the curve before: measured again.
        fit.report = None;
        let section = &mut fit.section_control_points[0];
        let n = section.len();
        section[n - 4].y += by;
        h.run_steps(3);
    };
    nudge(&mut h, 1e-9);
    let per = measures(&h).2 / 1e-9;
    nudge(&mut h, 1e-2 / per - 1e-9);
    let (_, caution, jump, size) = measures(&h);
    assert!(jump > 1e-3 && jump < 1e-1, "{jump}");
    assert_eq!(caution, None, "a jump of {jump} in {}", size.curvature_slope);
    nudge(&mut h, 1e-3 * size.curvature_slope / per);
    let (_, caution, jump, _) = measures(&h);
    let said = format!("Fitted G3, but the slope of the curvature, dκ/ds, jumps by {} here.", spline_airfoil_designer::formatting::number(jump, ".2e"));
    assert_eq!(caution, Some(said));
}

/// A project of three airfoils, two fitted (2412 twice, 0012 once) and
/// 4415 not, every airfoil's folder closed.
fn three_airfoils() -> (Harness<'static, App>, Vec<spline_airfoil_designer::project::AirfoilKey>) {
    let mut h = harness();
    let ids = three_airfoils_in(&mut h);
    (h, ids)
}

/// [`three_airfoils`] in the window of `h`.
fn three_airfoils_in(h: &mut Harness<'static, App>) -> Vec<spline_airfoil_designer::project::AirfoilKey> {
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    for cp in [8, 12] {
        h.state_mut().settings.control_points.value.set(cp);
        h.state_mut().on_fit();
        finish(h);
    }
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(h);
    h.state_mut().new_naca_airfoil("4415", 41, true);
    h.run_steps(2);
    let ids: Vec<spline_airfoil_designer::project::AirfoilKey> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    // Each airfoil created in the session opened, so its fits showed.
    assert!(ids.iter().all(|k| h.state().explorer.open_airfoils.contains(k)));
    h.state_mut().explorer.open_airfoils.clear();
    h.run_steps(3);
    ids
}

/// The library, every airfoil closed: the overview ruler ticks the
/// airfoils with a run inside that needs attention.
/// `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<copy of airfoil_library.asfproj>
/// SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder> cargo test -- --ignored the_library_closed`.
#[test]
#[ignore]
fn the_library_closed() {
    let (mut h, _dir) = library_harness();
    // Every library run converged: one in a thousand is marked otherwise
    // here (in the window only), so that some need attention.
    {
        let app = h.state_mut();
        assert!(app.table().attention.is_empty(), "the library needs no attention");
        let file = app.projects.file.as_mut().unwrap();
        for run in file.runs.iter_mut().step_by(1000) {
            std::sync::Arc::make_mut(run).result.converged = false;
        }
        app.projects.touch();
    }
    h.state_mut().explorer.open_airfoils.clear();
    h.run_steps(6);
    let table = h.state_mut().table();
    assert!(!table.attention.is_empty(), "ticks with the airfoils closed");
    assert!(table.attention.iter().all(|&i| matches!(table.order[i], Row::Airfoil(_))));
    shot(&mut h, "p10_library_grouped_1500");
}

/// Phase 10's screenshots, at 1500 x 950 in light and dark, 1366 x 768 and
/// 911 x 512: the airfoils' rows (an airfoil not fitted, a row open to its
/// runs, the shown run's bar, a closed row whose run inside needs
/// attention), a run cut at a junction inserted at the nose (the tick, the
/// trace's line and the report's place), and a junction whose curvature
/// jumps against its fitted G2 (the chip's alert border and tooltip, the
/// report block's lamp, the closed Junctions group's head).
#[test]
fn phase_10_shots() {
    use egui_kittest::kittest::Queryable;
    for (w, ht, dark) in [(1500.0, 950.0, false), (1500.0, 950.0, true), (1366.0, 768.0, false), (911.0, 512.0, false)] {
        let tag = format!("{}_{}", w as u32, if dark { "dark" } else { "light" });
        let start = || {
            let mut h = harness_of(w, ht);
            let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
            h.state_mut().set_theme(Some(mode), Some(0));
            h.state_mut().set_motion(0, 0);
            h.run_steps(2);
            h
        };
        // The airfoils' rows, 2412 open to its runs, its best run shown.
        let mut h = start();
        let ids = three_airfoils_in(&mut h);
        h.state_mut().toggle_airfoil(ids[0], true);
        h.state_mut().select_run(Row::Airfoil(ids[0]));
        h.run_steps(4);
        assert!(h.query_by_label("not fitted").is_some());
        shot(&mut h, &format!("p10_group_{tag}"));
        // Closed: the bar on the airfoil's row.
        h.state_mut().toggle_airfoil(ids[0], false);
        h.run_steps(3);
        shot(&mut h, &format!("p10_group_closed_{tag}"));
        // A run inside it not converged: the ruler ticks the closed row.
        {
            let best = h.state().projects.best_run_of(ids[0]).unwrap().number;
            let app = h.state_mut();
            let file = app.projects.file.as_mut().unwrap();
            for run in file.runs.iter_mut().filter(|r| r.airfoil == ids[0] && r.number != best) {
                std::sync::Arc::make_mut(run).result.converged = false;
            }
            app.projects.touch();
        }
        h.run_steps(3);
        shot(&mut h, &format!("p10_group_attention_{tag}"));
        if w == 1500.0 && !dark {
            key(&mut h, egui::Key::R, egui::Modifiers::ALT);
            h.run_steps(2);
            shot(&mut h, "p10_runs_menu");
            h.key_press(egui::Key::Escape);
            h.run_steps(2);
        }
        // A junction inserted at the nose.
        let mut h = start();
        naca0012_without_nose(&mut h);
        h.state_mut().on_fit();
        finish(&mut h);
        for (group, open) in [("Deviation", false), ("Junctions", true), ("Solver", false)] {
            h.state_mut().store.set_bool(&format!("report/open/{group}"), open);
        }
        h.run_steps(4);
        shot(&mut h, &format!("p10_inserted_{tag}"));
        // A junction cautioned, its chip's tooltip showing.
        let mut h = start();
        naca2412_fitted_g2(&mut h);
        {
            let fit = h.state_mut().fit.as_mut().unwrap();
            let section = &mut fit.section_control_points[0];
            let n = section.len();
            section[n - 3].y += 2e-3;
            // The report was of the curve before: measured again.
            fit.report = None;
        }
        for (group, open) in [("Deviation", false), ("Junctions", true), ("Solver", false)] {
            h.state_mut().store.set_bool(&format!("report/open/{group}"), open);
        }
        h.run_steps(4);
        assert!(h.state().main_plot.drawn.chips.first().is_some_and(|c| c.3), "cautioned");
        shot(&mut h, &format!("p10_caution_{tag}"));
        if let Some(chip) = h.state().main_plot.drawn.chips.first().map(|c| c.0) {
            h.input_mut().events.push(egui::Event::PointerMoved(chip.center()));
            h.run_steps(40);
            shot(&mut h, &format!("p10_caution_tip_{tag}"));
        }
        // The Junctions group closed: the caution in its head.
        h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(1.0, 1.0)));
        h.state_mut().store.set_bool("report/open/Junctions", false);
        h.run_steps(4);
        shot(&mut h, &format!("p10_caution_closed_{tag}"));
    }
}

/// Airfoils are folders: a row an airfoil with its run count, name and
/// best run's Max deviation and Control points; an airfoil not fitted
/// reads so and shows its points when selected; a row opens to its runs
/// (Right, Left, the chevron), in the Rows and the Columns views (there a
/// column, Down and Up); the Chart shows runs. No setting turns it off.
#[test]
fn airfoils_are_folders_of_their_runs() {
    use crate::runs::{AIRFOIL_COLUMN, CONTROL_POINTS_COLUMN, MAX_DEVIATION_COLUMN, RUN_COLUMN};
    use egui_kittest::kittest::Queryable;
    let (mut h, ids) = three_airfoils();
    assert!(h.state().store.value("explorer/group").is_none(), "no setting");
    let table = h.state_mut().table();
    assert!(table.grouped);
    // Sorted by the Run column, as their run counts: 4415 none, 0012 one,
    // 2412 two.
    assert_eq!(table.order, ids.iter().rev().map(|k| Row::Airfoil(*k)).collect::<Vec<_>>(), "closed, one row an airfoil");
    let cell = |row: usize, c: usize| table.rows[2 - row].1[c].1.clone();
    assert_eq!((cell(0, RUN_COLUMN), cell(1, RUN_COLUMN), cell(2, RUN_COLUMN)), ("2 runs".into(), "1 run".into(), "not fitted".into()));
    assert_eq!(cell(0, AIRFOIL_COLUMN), "naca2412");
    // The best run's numbers: the one closest to the points.
    let best = h.state().projects.best_run_of(ids[0]).unwrap().clone();
    assert_eq!(best.spline_config.num_control_points, 12);
    let runs = h.state().projects.runs().to_vec();
    assert!(runs.iter().filter(|r| r.airfoil == ids[0]).all(|r| r.result.report.as_ref().unwrap().max_deviation >= best.result.report.as_ref().unwrap().max_deviation));
    let best_cells = crate::runs::row(&best, h.state().projects.of_row(best.airfoil));
    assert_eq!(cell(0, MAX_DEVIATION_COLUMN), best_cells[MAX_DEVIATION_COLUMN].1);
    assert_eq!(cell(0, CONTROL_POINTS_COLUMN), best_cells[CONTROL_POINTS_COLUMN].1);
    // Every other cell is blank, and so is every cell of 4415 but its name.
    assert!((0..crate::runs::COLUMNS.len()).filter(|c| ![RUN_COLUMN, AIRFOIL_COLUMN, MAX_DEVIATION_COLUMN, CONTROL_POINTS_COLUMN].contains(c)).all(|c| cell(0, c).is_empty()));
    assert!((0..crate::runs::COLUMNS.len()).filter(|c| ![RUN_COLUMN, AIRFOIL_COLUMN].contains(c)).all(|c| cell(2, c).is_empty()));
    assert!(h.query_by_label("3 airfoils, 3 runs").is_some(), "the count");
    // Selecting an airfoil's row shows its best run.
    h.state_mut().select_run(Row::Airfoil(ids[0]));
    h.run_steps(3);
    assert_eq!(h.state().projects.shown_run, Some(best.number));
    assert_eq!(h.state().projects.current, Some(ids[0]));
    // The bar stands on the airfoil's row while its runs are hidden.
    let table = h.state_mut().table();
    assert_eq!(h.state().shown_place(&table), Some(2));
    // Selecting the airfoil not fitted shows its points.
    h.state_mut().select_run(Row::Airfoil(ids[2]));
    h.run_steps(3);
    assert_eq!(h.state().projects.current, Some(ids[2]));
    assert_eq!(h.state().projects.shown_run, None);
    assert!(h.state().status.starts_with("Showing naca4415 ") && h.state().status.ends_with("not fitted yet"), "{}", h.state().status);
    // Right opens a row to its runs, indented; Left on a run goes up, and
    // again closes.
    h.state_mut().select_run(Row::Airfoil(ids[0]));
    h.run_steps(2);
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(1);
    key(&mut h, egui::Key::ArrowRight, egui::Modifiers::NONE);
    h.run_steps(2);
    let table = h.state_mut().table();
    let of_2412: Vec<Row> = runs.iter().filter(|r| r.airfoil == ids[0]).map(|r| Row::Run(r.number)).collect();
    assert_eq!(table.order.len(), 5);
    assert_eq!(table.order[2], Row::Airfoil(ids[0]));
    assert!(of_2412.iter().all(|r| table.order[3..5].contains(r)), "its runs below it");
    // The shown run's own row has the bar now.
    assert_eq!(h.state().shown_place(&table), table.places.get(&Row::Run(best.number)).copied());
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(matches!(h.state().explorer.current, Some(Row::Run(_))));
    key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().explorer.current, Some(Row::Airfoil(ids[0])), "Left goes up to the airfoil");
    key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state_mut().table().order.len(), 3, "and closes it");
    // The chevron opens it too.
    let chevron = rects_of(&h, "Show the runs of this airfoil (Right)").into_iter().max_by(|a, b| a.top().total_cmp(&b.top())).expect("2412's chevron, the lowest");
    click_at(&mut h, chevron.center().x, chevron.center().y);
    assert_eq!(h.state_mut().table().order.len(), 5);
    // A filter shows an airfoil with a run that passes, or without runs,
    // by its name.
    h.state_mut().explorer.filters.text = "4415".into();
    h.run_steps(2);
    assert_eq!(h.state_mut().table().order, vec![Row::Airfoil(ids[2])]);
    assert!(h.query_by_label("1 of 3 airfoils, 3 runs").is_some());
    h.state_mut().explorer.filters.text = "nothing-matches-this".into();
    h.run_steps(2);
    assert!(h.query_by_label(crate::log::NO_AIRFOIL_MATCH_HINT).is_some());
    h.state_mut().clear_filters();
    h.run_steps(2);
    // The Columns view: a column an airfoil, 2412's runs after it while
    // open; its chevron in the head closes it, Down opens it again.
    h.state_mut().set_log_view(1);
    h.run_steps(2);
    let table = h.state_mut().table();
    assert!(table.grouped);
    assert_eq!(table.order.len(), 5, "three airfoils, 2412 open to its two runs");
    shot(&mut h, "airfoil_folders_columns");
    let chevron = rects_of(&h, "Hide the runs of this airfoil (Up)");
    assert_eq!(chevron.len(), 1, "2412's, open");
    click_at(&mut h, chevron[0].center().x, chevron[0].center().y);
    assert_eq!(h.state_mut().table().order.len(), 3, "closed");
    assert_eq!(h.state().explorer.current, Some(Row::Airfoil(ids[0])));
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(1);
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state_mut().table().order.len(), 5, "Down opens it");
    // The Chart shows runs.
    h.state_mut().set_log_view(2);
    h.run_steps(2);
    assert!(!h.state_mut().table().grouped);
    assert!(h.state_mut().table().order.iter().all(|r| matches!(r, Row::Run(_))));
    // Runs has no item that would turn the folders off.
    h.state_mut().set_log_view(0);
    key(&mut h, egui::Key::R, egui::Modifiers::ALT);
    h.run_steps(2);
    assert!(h.query_by_label("Only differences").is_some(), "the Runs menu is open");
    assert!(h.query_by_label("Group by airfoil").is_none());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
}

/// Delete on an airfoil's row asks; Remove there removes the airfoil and
/// its runs; Restore brings them back.
#[test]
fn deleting_an_airfoil_row_removes_the_airfoil() {
    use egui_kittest::kittest::Queryable;
    let (mut h, ids) = three_airfoils();
    h.state_mut().select_run(Row::Airfoil(ids[1]));
    h.run_steps(2);
    h.state_mut().confirm_delete_runs();
    h.run_steps(2);
    h.get_by_label("Remove naca0012").click();
    h.run_steps(3);
    {
        let app = h.state();
        assert_eq!(app.status, "Removed naca0012 and its run from the project. Edit > Restore deleted runs brings them back.");
        assert_eq!((app.projects.airfoils().len(), app.projects.runs().len()), (2, 2));
    }
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(h.state().projects.airfoils().len(), 3);
}

/// Phase 10 review: Delete on airfoil rows says what goes as it goes. One
/// airfoil's remove button has its name; several are "Remove 2 airfoils";
/// runs of other airfoils selected, and the fits of a search selected, are
/// counted apart, in the question and the status.
#[test]
fn removing_airfoils_says_what_else_goes() {
    use egui_kittest::kittest::Queryable;
    let (mut h, ids) = three_airfoils();
    let of_2412: Vec<u32> = h.state().projects.runs().iter().filter(|r| r.airfoil == ids[0]).map(|r| r.number).collect();
    h.state_mut().projects.selected = [Row::Airfoil(ids[1]), Row::Run(of_2412[0])].into_iter().collect();
    h.state_mut().confirm_delete_runs();
    h.run_steps(2);
    let Some(crate::dialogs::Dialog::Confirm(c)) = &h.state().dialog else { panic!("asked") };
    assert_eq!(c.title, "Delete runs or airfoil");
    assert_eq!(
        c.message,
        "Delete the run of naca0012 and keep the airfoil, or remove naca0012 from the project with its runs? 1 other run goes either way. Edit > Restore deleted runs brings them back."
    );
    assert_eq!((c.accept.as_str(), c.other.as_deref()), ("Delete 2 runs", Some("Remove naca0012")));
    h.get_by_label("Remove naca0012").click();
    h.run_steps(3);
    assert_eq!(h.state().status, "Removed naca0012 and its run, and 1 other run, from the project. Edit > Restore deleted runs brings them back.");
    assert_eq!(h.state().projects.runs().len(), 1);
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    // Several: their runs, counted together.
    h.state_mut().projects.selected = [Row::Airfoil(ids[0]), Row::Airfoil(ids[1])].into_iter().collect();
    h.state_mut().confirm_delete_runs();
    h.run_steps(2);
    let Some(crate::dialogs::Dialog::Confirm(c)) = &h.state().dialog else { panic!("asked") };
    assert_eq!((c.title.as_str(), c.accept.as_str(), c.other.as_deref()), ("Delete runs or airfoils", "Delete 3 runs", Some("Remove 2 airfoils")));
    assert_eq!(
        c.message,
        "Delete the 3 runs of the 2 airfoils and keep the airfoils, or remove the 2 airfoils from the project with their runs? Edit > Restore deleted runs brings them back."
    );
    h.get_by_label("Remove 2 airfoils").click();
    h.run_steps(3);
    assert_eq!(h.state().status, "Removed 2 airfoils and their 3 runs from the project. Edit > Restore deleted runs brings them back.");
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    // The words for the rest, and a long name on the button gives way.
    let removal = crate::explorer::Removal { airfoils: vec![ids[0]], own_runs: 2, other_runs: 3, other_searches: 1 };
    assert_eq!(removal.words("e387"), "e387 and its 2 runs, and 3 other runs and 1 tolerance search,");
    assert_eq!(crate::dialogs::button_object("2032c-il-aft-long-name", "airfoil"), "airfoil");
}

/// Deletes what is selected as the keys do: Delete, then Enter on the
/// question (its default).
fn delete_and_enter(h: &mut Harness<'static, App>) {
    key(h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::Confirm(_))), "Delete asks first");
    key(h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "Enter answered");
}

/// The user: "When deleting a run, don't delete the airfoil." A closed
/// airfoil folder selected shows its best run in the plots, as the first
/// row of an opened project is: Delete and Enter delete its runs and keep
/// the airfoil.
#[test]
fn delete_and_enter_on_a_closed_airfoil_folder_keep_the_airfoil() {
    let (mut h, ids) = three_airfoils();
    h.state_mut().select_run(Row::Airfoil(ids[0]));
    h.run_steps(2);
    assert!(h.state().projects.shown_run.is_some(), "it shows its best run");
    delete_and_enter(&mut h);
    let app = h.state();
    assert_eq!(app.projects.airfoils().len(), 3, "the airfoil stays");
    assert!(app.projects.runs().iter().all(|r| r.airfoil != ids[0]), "its runs went");
    assert_eq!(app.projects.runs().len(), 1, "the other airfoil's run stays");
}

/// A Shift range from a run to a run of the next airfoil passes over the
/// open folder's row between them: it selects the runs listed, not the
/// airfoil (with every run of it, listed in the range or not).
#[test]
fn a_range_of_runs_across_an_open_airfoil_folder_keeps_the_airfoil() {
    let (mut h, ids) = three_airfoils();
    for key in [ids[0], ids[1]] {
        h.state_mut().toggle_airfoil(key, true);
    }
    h.run_steps(2);
    let order = h.state_mut().table().order.clone();
    // An airfoil's row with a run of the other airfoil above it.
    let at = (1..order.len()).find(|&i| matches!(order[i], Row::Airfoil(_)) && matches!(order[i - 1], Row::Run(_))).expect("a folder after a run");
    let (from, to) = (order[at - 1], order[at + 1]);
    assert!(matches!(to, Row::Run(_)), "the folder is open");
    h.state_mut().click_run(from, &order, egui::Modifiers::NONE);
    h.state_mut().click_run(to, &order, egui::Modifiers::SHIFT);
    h.run_steps(2);
    assert_eq!(h.state().projects.selected.iter().copied().collect::<Vec<_>>(), {
        let mut both = vec![from, to];
        both.sort();
        both
    });
    delete_and_enter(&mut h);
    let app = h.state();
    assert_eq!(app.projects.airfoils().len(), 3, "the airfoils stay");
    assert_eq!(app.projects.runs().len(), 1, "the two runs selected went");
}

/// Ctrl+A selects every row, the airfoils' too: Delete and Enter delete
/// every run and keep every airfoil. The airfoils' rows stay selected;
/// Delete and Enter again keep them too: the question that only removes
/// airfoils has Cancel for its default.
#[test]
fn select_all_and_delete_keep_the_airfoils() {
    let (mut h, _) = three_airfoils();
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(1);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert!(h.state().projects.selected.iter().any(|r| matches!(r, Row::Airfoil(_))), "the airfoils' rows are selected");
    delete_and_enter(&mut h);
    {
        let app = h.state();
        assert_eq!(app.projects.airfoils().len(), 3, "the airfoils stay");
        assert!(app.projects.runs().is_empty(), "every run went");
        assert!(app.projects.selected.iter().all(|r| matches!(r, Row::Airfoil(_))) && app.projects.selected.len() == 3, "the airfoils' rows stay selected");
    }
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(1);
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(matches!(&h.state().dialog, Some(crate::dialogs::Dialog::Confirm(c)) if c.title == "Remove airfoils" && c.default == crate::dialogs::Choice::Cancel));
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "Enter answered");
    assert_eq!(h.state().projects.airfoils().len(), 3, "Delete and Enter again keep the airfoils");
}

/// An airfoil whose last run is deleted stays, with its points: listed
/// (not fitted), selectable, saved; Restore gives the run back.
#[test]
fn an_airfoil_keeps_its_place_when_its_last_run_goes() {
    use egui_kittest::kittest::Queryable;
    let (mut h, ids) = three_airfoils();
    let run = h.state().projects.runs().iter().find(|r| r.airfoil == ids[1]).unwrap().number;
    h.state_mut().toggle_airfoil(ids[1], true);
    h.state_mut().select_run(Row::Run(run));
    h.run_steps(2);
    delete_and_enter(&mut h);
    let points = {
        let app = h.state();
        assert_eq!(app.projects.airfoils().len(), 3, "the airfoil stays");
        assert!(app.projects.run(run).is_none());
        app.projects.file.as_ref().unwrap().airfoil(ids[1]).unwrap().outline.coordinates.len()
    };
    assert!(points > 0, "with its points");
    let table = h.state_mut().table();
    let at = table.places[&Row::Airfoil(ids[1])];
    assert_eq!(table.rows[at].1[crate::runs::RUN_COLUMN].1, "not fitted");
    assert!(h.query_all_by_label("naca0012").next().is_some(), "listed");
    h.state_mut().select_run(Row::Airfoil(ids[1]));
    h.run_steps(2);
    assert_eq!(h.state().airfoil.as_ref().unwrap().name, "NACA 0012", "selected, it comes on screen");
    assert!(h.state().fit.is_none(), "not fitted");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kept.splineairfoil");
    save_project(h.state().projects.file.as_ref().unwrap(), &path);
    assert_eq!(read_project(&path).airfoils.len(), 3, "saved");
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert!(h.state().projects.run(run).is_some());
    assert_eq!(h.state().status, "Restored 1 run");
}

/// The Columns view: a run selected in an open airfoil's column is the
/// run alone; Delete and Enter keep the airfoil.
#[test]
fn deleting_a_run_in_the_columns_view_keeps_the_airfoil() {
    let (mut h, ids) = three_airfoils();
    h.state_mut().set_log_view(1);
    h.state_mut().toggle_airfoil(ids[0], true);
    h.run_steps(2);
    let order = h.state_mut().table().order.clone();
    let run = *order.iter().find(|r| matches!(r, Row::Run(_))).unwrap();
    h.state_mut().click_run(run, &order, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().projects.selected.iter().copied().collect::<Vec<_>>(), [run]);
    delete_and_enter(&mut h);
    assert_eq!(h.state().projects.airfoils().len(), 3);
    assert_eq!(h.state().projects.runs().len(), 2);
    // Up goes from a run to its airfoil's column, which Delete and Enter
    // empty of runs, keeping the airfoil.
    let order = h.state_mut().table().order.clone();
    let run = *order.iter().find(|r| matches!(r, Row::Run(_))).unwrap();
    h.state_mut().click_run(run, &order, egui::Modifiers::NONE);
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(1);
    key(&mut h, egui::Key::ArrowUp, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().projects.selected.iter().copied().collect::<Vec<_>>(), [Row::Airfoil(ids[0])]);
    delete_and_enter(&mut h);
    assert_eq!(h.state().projects.airfoils().len(), 3, "the airfoil stays");
    assert_eq!(h.state().projects.runs().len(), 1);
}

/// The user: "When deleting an airfoil, ask if delete all runs or the
/// airfoil." Delete on an airfoil's row asks which: Delete 1 run (the
/// default) keeps the airfoil, Remove naca0012 removes it with its runs;
/// Esc leaves both. Restore gives back exactly what went either way.
#[test]
fn deleting_an_airfoil_asks_whether_to_keep_it() {
    use crate::dialogs::{Choice, Dialog};
    use egui_kittest::kittest::Queryable;
    let (mut h, ids) = three_airfoils();
    let runs = |h: &Harness<'static, App>| h.state().projects.runs().iter().map(|r| r.number).collect::<Vec<_>>();
    let keys = |h: &Harness<'static, App>| h.state().projects.airfoils().iter().map(|a| a.key).collect::<Vec<_>>();
    let all = runs(&h);
    let own = h.state().projects.runs().iter().find(|r| r.airfoil == ids[1]).unwrap().number;
    h.state_mut().select_run(Row::Airfoil(ids[1]));
    h.run_steps(2);
    let ask = |h: &mut Harness<'static, App>| {
        key(h, egui::Key::Delete, egui::Modifiers::NONE);
        h.run_steps(2);
    };
    ask(&mut h);
    {
        let Some(Dialog::Confirm(c)) = &h.state().dialog else { panic!("asked") };
        assert_eq!(c.title, "Delete runs or airfoil");
        assert_eq!(
            c.message,
            "Delete the run of naca0012 and keep the airfoil, or remove naca0012 from the project with its runs? Edit > Restore deleted runs brings them back."
        );
        assert_eq!((c.accept.as_str(), c.other.as_deref(), c.default), ("Delete 1 run", Some("Remove naca0012"), Choice::Accept));
        assert!(c.destructive && c.other_destructive);
    }
    shot(&mut h, "delete_runs_or_airfoil");
    // Esc: nothing goes.
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().dialog.is_none());
    assert_eq!((keys(&h), runs(&h)), (ids.clone(), all.clone()));
    // Delete 1 run: the airfoil stays, on screen, not fitted, selected.
    ask(&mut h);
    h.get_by_label("Delete 1 run").click();
    h.run_steps(3);
    {
        let app = h.state();
        assert_eq!(app.status, "Deleted 1 run. Edit > Restore deleted runs brings them back.");
        assert!(app.projects.run(own).is_none());
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 0012");
        assert!(app.fit.is_none() && app.projects.shown_run.is_none());
        assert_eq!(app.projects.selected.iter().copied().collect::<Vec<_>>(), [Row::Airfoil(ids[1])]);
    }
    assert_eq!(keys(&h), ids);
    // Not fitted now: no runs to delete, only the airfoil to remove.
    ask(&mut h);
    {
        let Some(Dialog::Confirm(c)) = &h.state().dialog else { panic!("asked") };
        assert_eq!((c.title.as_str(), c.accept.as_str(), c.other.as_deref()), ("Remove airfoil", "Remove naca0012", None));
        assert_eq!(c.message, "Remove naca0012 from the project? Edit > Restore deleted runs brings them back.");
        assert_eq!(c.default, Choice::Cancel, "Delete and Enter never remove an airfoil");
    }
    // Enter: Cancel, the default; the airfoil stays.
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().dialog.is_none());
    assert_eq!(keys(&h), ids);
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(h.state().status, "Restored 1 run");
    assert_eq!((keys(&h), runs(&h)), (ids.clone(), all.clone()), "the run, and no second airfoil");
    // Remove naca0012: it goes with its run.
    h.state_mut().select_run(Row::Airfoil(ids[1]));
    h.run_steps(2);
    ask(&mut h);
    h.get_by_label("Remove naca0012").click();
    h.run_steps(3);
    assert_eq!(h.state().status, "Removed naca0012 and its run from the project. Edit > Restore deleted runs brings them back.");
    assert_eq!(keys(&h), [ids[0], ids[2]]);
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!((keys(&h), runs(&h)), (ids.clone(), all.clone()));
    // Several airfoils: one question for all of them.
    h.state_mut().projects.selected = ids.iter().map(|&k| Row::Airfoil(k)).collect();
    ask(&mut h);
    {
        let Some(Dialog::Confirm(c)) = &h.state().dialog else { panic!("asked") };
        assert_eq!((c.title.as_str(), c.accept.as_str(), c.other.as_deref()), ("Delete runs or airfoils", "Delete 3 runs", Some("Remove 3 airfoils")));
    }
    h.get_by_label("Delete 3 runs").click();
    h.run_steps(3);
    assert_eq!(h.state().status, "Deleted 3 runs. Edit > Restore deleted runs brings them back.");
    assert_eq!((keys(&h), runs(&h)), (ids.clone(), vec![]));
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(h.state().status, "Restored 3 runs");
    assert_eq!((keys(&h), runs(&h)), (ids.clone(), all.clone()));
}

/// Edit > Remove airfoil from project asks too, Remove the default (what
/// the command names), Delete 2 runs keeping the airfoil.
#[test]
fn remove_airfoil_from_project_can_keep_the_airfoil() {
    use crate::dialogs::{Choice, Dialog};
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let (mut h, ids) = three_airfoils();
    h.state_mut().switch_airfoil(ids[0]);
    h.run_steps(2);
    h.state_mut().confirm_remove_airfoil();
    h.run_steps(2);
    {
        let Some(Dialog::Confirm(c)) = &h.state().dialog else { panic!("asked") };
        assert_eq!(c.title, "Remove airfoil");
        assert_eq!(
            c.message,
            "Remove naca2412 and its 2 runs from the project, or delete its 2 runs and keep the airfoil? Edit > Restore deleted runs brings them back."
        );
        assert_eq!((c.accept.as_str(), c.other.as_deref(), c.default), ("Remove naca2412", Some("Delete 2 runs"), Choice::Accept));
    }
    shot(&mut h, "remove_airfoil_or_runs");
    // Its buttons fit the width of a question, the buttons of Delete's
    // question (the sentence says what goes with the airfoil).
    let room = crate::theme::size::DIALOG_CONFIRM - 2.0 * crate::theme::size::INSET;
    let row = h.get_by_label("Remove naca2412").rect().union(h.get_by_label("Cancel").rect());
    assert!(row.width() <= room + 0.5, "the buttons take {} of {room}", row.width());
    h.get_by_label("Delete 2 runs").click();
    h.run_steps(3);
    {
        let app = h.state();
        assert_eq!(app.status, "Deleted 2 runs. Edit > Restore deleted runs brings them back.");
        assert_eq!(app.projects.airfoils().len(), 3);
        assert!(app.projects.runs().iter().all(|r| r.airfoil != ids[0]));
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 2412", "it stays on screen");
    }
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(h.state().status, "Restored 2 runs");
    assert_eq!(h.state().projects.runs().len(), 3);
    // A name of 16 characters fits on a button of two, not beside
    // "Delete 2 runs" and Cancel: its noun stands in for it there.
    {
        let file = h.state_mut().projects.file.as_mut().unwrap();
        let at = file.airfoils.iter().position(|a| a.key == ids[0]).unwrap();
        std::sync::Arc::make_mut(&mut file.airfoils[at]).outline.filename = "e387_smoothed_v2".into();
    }
    h.state_mut().confirm_remove_airfoil();
    h.run_steps(2);
    assert!(matches!(&h.state().dialog, Some(Dialog::Confirm(c)) if c.accept == "Remove e387_smoothed_v2"));
    assert!(h.query_by_label("Remove e387_smoothed_v2").is_none());
    let row = h.get_by_role_and_label(Role::Button, "Remove airfoil").rect().union(h.get_by_label("Cancel").rect());
    assert!(row.width() <= room + 0.5, "the buttons take {} of {room}", row.width());
    shot(&mut h, "remove_airfoil_long_name");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    // Enter: the default, Remove.
    h.state_mut().confirm_remove_airfoil();
    h.run_steps(2);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(h.state().status, "Removed e387_smoothed_v2 and its 2 runs from the project. Edit > Restore deleted runs brings them back.");
    assert_eq!(h.state().projects.airfoils().len(), 2);
}

/// Phase 10 review: the Chart, which shows runs, leaves no airfoil's row
/// selected: it becomes its best run's, so Delete asks about runs, not
/// about an airfoil out of sight. The Columns view keeps it.
#[test]
fn the_chart_selects_the_run_an_airfoil_showed() {
    let (mut h, ids) = three_airfoils();
    let best = h.state().projects.best_run_of(ids[0]).unwrap().number;
    h.state_mut().select_run(Row::Airfoil(ids[0]));
    h.run_steps(2);
    h.state_mut().set_log_view(1);
    h.run_steps(2);
    assert_eq!(h.state().projects.selected.iter().copied().collect::<Vec<_>>(), [Row::Airfoil(ids[0])], "the Columns view lists it");
    h.state_mut().set_log_view(2);
    h.run_steps(2);
    let app = h.state();
    assert_eq!(app.projects.selected.iter().copied().collect::<Vec<_>>(), [Row::Run(best)]);
    assert!(!matches!(app.explorer.current, Some(Row::Airfoil(_))) && !matches!(app.explorer.anchor, Some(Row::Airfoil(_))));
    h.state_mut().confirm_delete_runs();
    let Some(crate::dialogs::Dialog::Confirm(c)) = &h.state().dialog else { panic!("asked") };
    assert_eq!(c.title, "Delete run");
    h.state_mut().dialog = None;
    // An airfoil not fitted has no run: its row leaves the selection.
    h.state_mut().set_log_view(0);
    h.state_mut().select_run(Row::Airfoil(ids[2]));
    h.state_mut().set_log_view(2);
    assert!(h.state().projects.selected.is_empty());
}

/// Phase 10 review: with the airfoils closed, the overview ruler ticks an
/// airfoil whose rows inside need attention, once, where F8 stops; an
/// open one is ticked by its rows.
#[test]
fn a_closed_airfoil_is_ticked_for_the_runs_inside() {
    let (mut h, ids) = three_airfoils();
    // 2412's run that is not its best did not converge.
    let best = h.state().projects.best_run_of(ids[0]).unwrap().number;
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        for run in file.runs.iter_mut().filter(|r| r.airfoil == ids[0] && r.number != best) {
            std::sync::Arc::make_mut(run).result.converged = false;
        }
        app.projects.touch();
    }
    h.run_steps(2);
    let table = h.state_mut().table();
    let at = table.places[&Row::Airfoil(ids[0])];
    assert_eq!(table.lamps[at], None, "the row wears its best run's lamp");
    assert_eq!(table.attention, vec![at], "ticked for the run inside");
    assert_eq!(table.walk.len(), 1);
    // Open, the run's own row is ticked.
    h.state_mut().toggle_airfoil(ids[0], true);
    let table = h.state_mut().table();
    let run = h.state().projects.runs().iter().find(|r| r.airfoil == ids[0] && r.number != best).unwrap().number;
    assert_eq!(table.attention, vec![table.places[&Row::Run(run)]]);
}

/// Phase 10 review: the rows' words follow the rows. Copying airfoil rows
/// says "Copied 2 airfoils"; a click on an airfoil's row while a fit runs
/// says the airfoil cannot be shown; the row menu's Load settings is not
/// offered on an airfoil not fitted.
#[test]
fn airfoil_rows_are_said_as_airfoils() {
    use egui_kittest::kittest::Queryable;
    let (mut h, ids) = three_airfoils();
    h.state_mut().projects.selected = [Row::Airfoil(ids[0]), Row::Airfoil(ids[1])].into_iter().collect();
    let table = h.state_mut().table();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().copy_selected_runs(&ctx, &table));
    assert_eq!(h.state().status, "Copied 2 airfoils");
    // While fitting.
    h.state_mut().select_run(Row::Airfoil(ids[1]));
    h.run_steps(2);
    h.state_mut().on_fit();
    h.state_mut().select_run(Row::Airfoil(ids[0]));
    assert_eq!(h.state().status, "Cancel the fit (Esc) to show another airfoil");
    finish(&mut h);
    // The row menu on 4415, not fitted.
    let cell = run_cell(&h, "not fitted").expect("4415's row");
    let pos = cell.center();
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(2);
    let load = h.query_all_by_label("Load settings").find(|n| n.rect().center().y > 0.0).expect("the menu's Load settings");
    assert!(egui_kittest::kittest::NodeT::accesskit_node(&load).is_disabled());
}

/// Phase 10 review: an airfoil not fitted is filtered by its name alone,
/// the words of the text and the Airfoil column's filter, whose popup
/// lists it; a condition on another column (of values it has none of)
/// leaves it shown, as leaving out that column's values does.
#[test]
fn an_airfoil_not_fitted_is_filtered_by_its_name() {
    use crate::runs::{AIRFOIL_COLUMN, MAX_DEVIATION_COLUMN};
    let (mut h, ids) = three_airfoils();
    let listed = |h: &mut Harness<'static, App>| h.state_mut().table().order.contains(&Row::Airfoil(ids[2]));
    {
        let f = &mut h.state_mut().explorer.filters;
        f.excluded.insert(MAX_DEVIATION_COLUMN, Default::default());
        f.said.insert(MAX_DEVIATION_COLUMN, ">2e-06".into());
    }
    assert!(listed(&mut h), "a condition on Max deviation leaves it");
    h.state_mut().clear_filters();
    let values: Vec<String> = h.state().column_values(AIRFOIL_COLUMN).into_iter().map(|v| v.text).collect();
    assert!(values.contains(&"naca4415".to_string()), "{values:?}");
    h.state_mut().explorer.filters.excluded.insert(AIRFOIL_COLUMN, ["naca4415".to_string()].into_iter().collect());
    assert!(!listed(&mut h), "left out by the Airfoil column");
    h.state_mut().explorer.filters.invert = true;
    assert!(listed(&mut h), "and inverted, kept");
    h.state_mut().clear_filters();
    h.state_mut().explorer.filters.text = "2412".into();
    assert!(!listed(&mut h), "the words of the text");
}

/// Phase 10 review: the airfoils open are of one project: another
/// project, or a new one, starts with them closed.
#[test]
fn another_project_starts_with_its_rows_closed() {
    let (mut h, ids) = three_airfoils();
    h.state_mut().toggle_airfoil(ids[0], true);
    h.state_mut().toggle_search(7, true);
    h.state_mut().reset_project();
    assert!(h.state().explorer.open_airfoils.is_empty() && h.state().explorer.expanded.is_empty());
}

/// Phase 10 review: new runs inside a closed row (an airfoil's)
/// are counted by the round button at that row, and said so (in the
/// Columns view, to the right).
#[test]
fn new_runs_inside_closed_airfoils_are_counted() {
    use std::collections::BTreeMap;
    let unseen: BTreeMap<Row, usize> = [(Row::Run(9), 1), (Row::Run(10), 1)].into_iter().collect();
    assert_eq!(crate::log::new_runs_text(&unseen, false), "2 new runs below. Ctrl+End shows them");
    assert_eq!(crate::log::new_runs_text(&unseen, true), "2 new runs to the right. Ctrl+End shows them");
    let key = spline_airfoil_designer::project::AirfoilKey(1);
    let unseen: BTreeMap<Row, usize> = [(Row::Airfoil(key), 12)].into_iter().collect();
    assert_eq!(crate::log::new_runs_text(&unseen, false), "12 new runs below, in 1 airfoil. Ctrl+End shows them");
    let unseen: BTreeMap<Row, usize> = [(Row::Airfoil(key), 12), (Row::Run(9), 1), (Row::Search(3), 2)].into_iter().collect();
    assert_eq!(crate::log::new_runs_text(&unseen, false), "15 new runs below, 14 of them in 1 airfoil and 1 search. Ctrl+End shows them");
    // In the window: every airfoil closed, a batch's runs.
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().explorer.open_airfoils.clear();
    h.run_steps(3);
    let rows = h.state_mut().table().order.clone();
    assert!(rows.iter().all(|r| matches!(r, Row::Airfoil(_))));
    let airfoil = h.state().projects.runs()[0].airfoil;
    append_runs(&mut h, 3);
    // Counted as the rows are made, before a frame finds them in view.
    let _ = h.state_mut().table();
    let unseen: Vec<(Row, usize)> = h.state().explorer.unseen.iter().map(|(r, n)| (*r, *n)).collect();
    assert_eq!(unseen, [(Row::Airfoil(airfoil), 3)]);
}

/// An airfoil that cannot be fitted lands in the message log in its name,
/// and the others are fitted; the end counts it and says where it is.
#[test]
fn fitting_several_airfoils_lists_its_failures_in_the_message_log() {
    let (mut h, ids) = naca_airfoils(&["2412"]);
    // Three points: too few for six sections (set with 2412 on screen,
    // which has room for them).
    h.state_mut().new_naca_airfoil("0012", 2, true);
    h.run_steps(2);
    h.state_mut().switch_airfoil(ids[0]);
    h.state_mut().settings.sections.value.set(6);
    h.run_steps(2);
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    let app = h.state();
    assert!(app.status.starts_with("Fitted 1 airfoil in "), "{}", app.status);
    assert!(app.status.ends_with(" (1 failed). The message log lists them."), "{}", app.status);
    assert_eq!(app.status_kind, crate::messages::Kind::Error);
    let errors: Vec<&str> = app.messages.shown(true).map(|m| m.text.as_str()).collect();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[1].starts_with("naca0012 has 3 points, too few for 6 sections."), "{errors:?}");
    assert_eq!(app.messages.unseen_errors(), 1, "the failure, not the end that counts it");
    assert_eq!(app.projects.runs().len(), 1);
    // The steps' "[1/2] Fitting ..." stay out of the log: a long job's
    // would push its failures out of the kept messages.
    assert!(app.messages.shown(false).all(|m| !m.text.contains("] Fitting ")), "{:?}", app.messages.shown(false).map(|m| &m.text).collect::<Vec<_>>());
}

/// Fit the selected airfoils with one selected counts it in the singular:
/// its menu item, the Cancel question and the Fit area's line.
#[test]
fn fitting_the_one_selected_airfoil_counts_it_in_the_singular() {
    let (mut h, ids) = naca_airfoils(&["2412", "0012"]);
    h.state_mut().projects.selected = [Row::Airfoil(ids[0])].into_iter().collect();
    h.run_steps(2);
    assert_eq!(h.state().fit_selected_label(), "Fit the 1 &selected airfoil");
    h.state_mut().fit_airfoils(true);
    let question = h.state().running.as_ref().and_then(|r| r.cancel_question()).map(|(_, text)| text);
    assert_eq!(question.as_deref(), Some("0 of 1 airfoil is fitted. Cancelling stops the others; the runs fitted so far are kept."));
    finish(&mut h);
    // With a sweep it keeps running long enough to read the Fit area.
    {
        let s = &mut h.state_mut().settings;
        s.control_points.toggle(true);
        s.control_points.end.set(21);
    }
    h.run_steps(2);
    h.state_mut().fit_airfoils(true);
    h.run_steps(2);
    let doing = h.state().running.as_ref().unwrap().doing();
    assert!(doing.starts_with("Fitting naca2412: 10 control points."), "{doing}");
    finish(&mut h);
}

/// Fit all adds a run to every airfoil, as Fit spline would on screen,
/// and the airfoil on screen shows its new run. Fit the selected airfoils
/// fits those the log's selection is of; a tolerance search adds a search
/// to each, which keeps every fit it went through.
#[test]
fn fit_all_adds_a_run_to_every_airfoil() {
    let (mut h, ids) = naca_airfoils(&["2412", "0012", "4415"]);
    h.state_mut().fit_airfoils(false);
    h.run_steps(2);
    assert!(h.state().status.starts_with("[1/3] Fitting naca2412..."), "{}", h.state().status);
    shot(&mut h, "fit_all_running");
    finish(&mut h);
    {
        let app = h.state();
        assert!(app.status.starts_with("Fitted 3 airfoils in "), "{}", app.status);
        assert_eq!(app.projects.label(), "Unsaved project*\n3 airfoils, 3 optimization runs");
        let mut of: Vec<_> = app.projects.runs().iter().map(|r| r.airfoil).collect();
        of.sort();
        let mut all = ids.clone();
        all.sort();
        assert_eq!(of, all, "a run of each");
        assert!(app.projects.runs().iter().all(|r| !r.loss_history.is_empty() && r.result.report.is_some() && r.cut.is_some()));
        // The airfoil on screen stays, with its new run.
        assert_eq!(app.projects.current, Some(ids[2]));
        let shown = app.projects.shown().unwrap();
        assert_eq!(shown.airfoil, ids[2]);
        assert_eq!(app.fit.as_ref(), Some(&shown.result));
        assert_eq!(app.airfoil.as_ref().unwrap().name, "NACA 4415");
    }
    shot(&mut h, "fit_all_done");
    // The selection: a run of the first and the folder of the second.
    {
        let app = h.state_mut();
        let first = app.projects.runs().iter().find(|r| r.airfoil == ids[0]).unwrap().number;
        app.projects.selected = [Row::Run(first), Row::Airfoil(ids[1])].into_iter().collect();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-4;
    }
    h.run_steps(2);
    assert_eq!(h.state().fit_selected_label(), "Fit the 2 &selected airfoils");
    h.state_mut().fit_airfoils(true);
    finish(&mut h);
    let app = h.state();
    assert!(app.status.starts_with("Fitted 2 airfoils in "), "{}", app.status);
    assert_eq!(app.projects.searches().iter().map(|s| s.airfoil).collect::<Vec<_>>(), &ids[..2]);
    for s in app.projects.searches() {
        let kept = app.projects.runs().iter().filter(|r| r.search == Some(s.number)).count();
        assert!(s.outcome.met && kept == s.outcome.fits && kept > 1, "{kept} of {} fits", s.outcome.fits);
    }
    // The airfoil on screen was not fitted: it shows as it did.
    assert_eq!(app.projects.current, Some(ids[2]));
    assert_eq!(app.projects.shown().unwrap().airfoil, ids[2]);
}

/// The run table fills the log, in Columns or Rows, under the log's top row
/// with Load settings at its right; what the file of the airfoil says of
/// it heads the report, with the facts of the shown run. (Today's
/// explorer info box, moved into the report column by the Logbook frame.)
#[test]
fn the_log_fills_its_band_and_the_report_has_the_info() {
    use egui_kittest::kittest::Queryable;
    let dir = tempfile::tempdir().unwrap();
    let said = "AS5045 (15%) | Ref: http://www.krnet.org/as504x/ [original link: http://amber.aae.uiuc.edu/~m-selig/]";
    let points = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2415", true).unwrap().points(41);
    let lines: String = points.iter().map(|p| format!("{:.6} {:.6}\n", p.x, p.y)).collect();
    let path = dir.path().join("as5045.dat");
    std::fs::write(&path, format!("{said}\n{lines}")).unwrap();
    let mut h = harness();
    // No runs: the table says so beside its row names, not over them.
    h.state_mut().explorer.columns_view = true;
    h.run_steps(3);
    shot(&mut h, "x_empty_columns");
    h.state_mut().explorer.columns_view = false;
    h.run_steps(3);
    shot(&mut h, "x_empty_rows");
    h.state_mut().open_path(&path);
    load_offered(&mut h);
    assert_eq!(h.state().airfoil.as_ref().unwrap().display_name(), "as5045");
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    let table = |h: &Harness<'static, App>| h.state().explorer.table_rect;
    let log = h.state().regions.log.unwrap();
    // The table from under the top row to the log's end.
    assert_eq!(table(&h).bottom(), log.bottom());
    assert!((table(&h).top() - log.top() - 30.0).abs() < 0.5, "{:?} in {log:?}", table(&h));
    let load = rects_of(&h, "Load settings").into_iter().find(|r| log.contains(r.center())).unwrap();
    assert!(load.bottom() <= table(&h).top() && load.top() >= log.top() && load.right() > log.right() - 120.0, "{load:?}");
    shot(&mut h, "x_table_rows");
    h.state_mut().explorer.columns_view = true;
    h.run_steps(3);
    shot(&mut h, "x_table_columns");
    assert_eq!(table(&h).bottom(), log.bottom(), "the table keeps its place when Columns is switched on");
    // The report heads with the run, the airfoil and the file's first line
    // (as the settings column's Airfoil block does).
    let column = h.state().regions.report.unwrap();
    let side = h.state().sidebar_rect;
    let description = rects_of(&h, said);
    assert!(description.iter().any(|r| column.contains(r.center())), "{description:?} in {column:?}");
    assert!(description.iter().any(|r| side.contains(r.center())), "{description:?} in {side:?}");
    let number = h.state().projects.runs()[0].number;
    h.state_mut().select_run(Row::Run(number));
    h.run_steps(4);
    shot(&mut h, "x_table_selected");
    assert!(h.query_by_label(&format!("Run {number}")).is_some());
    {
        let info = h.state().info();
        assert_eq!(info.airfoil, Some(("as5045".to_string(), Some(said.to_string()))));
        assert_eq!(info.note, None);
        let labels: Vec<&str> = info.pairs.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(labels[..5], ["Optimizer", "Degree", "Control points", "Continuity", "G0 at corners"]);
        assert_eq!(info.pairs[0].1, "VarPro LM");
        assert!(!labels.contains(&"Airfoil"));
        assert_eq!(info.pairs[2..5], [("Control points".to_string(), "2 × 10".to_string()), ("Continuity".to_string(), "G3".to_string()), ("G0 at corners".to_string(), "yes".to_string())]);
        assert!(labels.contains(&"RMS deviation") && !labels.contains(&"RMS error") && !labels.contains(&"Corners"));
    }
    // An airfoil without a file has no description.
    let text: String = points.iter().map(|p| format!("{:.6} {:.6}\n", p.x, p.y)).collect();
    h.state_mut().paste_text(&text);
    load_offered(&mut h);
    assert_eq!(h.state().airfoil.as_ref().unwrap().display_name(), "Pasted airfoil");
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
    save_project(h.state().projects.file.as_ref().unwrap(), &path);
    const LOADED: &str = "Opened long.asfproj with 2 airfoils and 1 run";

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
    assert_eq!(reading.state().status, "Opening long.asfproj");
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
    // A unit of the file a frame: the head's six members after the version,
    // each airfoil's four (name, file, decimals, points) and the one run,
    // the first of them read as the reading began; then the file's end.
    assert_eq!(frames, 15);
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
    assert_eq!(cancelled.state().status, "Open cancelled");
    assert_eq!(cancelled.state().projects.label(), "Unsaved project*\n1 airfoil, 0 optimization runs");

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
    assert!(failing.state().status.contains(": the file is not a project file: EOF while parsing"), "{}", failing.state().status);
    assert!(failing.state().projects.file.is_none());
}

/// A project that takes long to write is saved in a dialog that shows how
/// far the writing is and can cancel it; one written within a second is
/// saved at once. The file is written when it is whole, and is of the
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
    let saved = |path: &std::path::Path| format!("Saved {}", path.display());
    let in_file = |path: &std::path::Path| read_project(path);
    // The project as its file keeps it: saved, it is of the format written,
    // as read from its file.
    let kept = |h: &Harness<'static, App>| h.state().projects.file.clone().unwrap();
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
    // The temporary files beside the projects: the file being written.
    let temporary = || {
        let names = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
        names.filter(|n| n.starts_with('.') && n.ends_with(".tmp")).collect::<Vec<_>>()
    };

    // Written within the first slice of time: saved at once, no dialog.
    let (mut at_once, path) = made("at_once.asfproj", false);
    assert_eq!(at_once.state().projects.file.as_ref().unwrap().read_version, None, "made in the session");
    at_once.state_mut().on_save_project();
    assert!(at_once.state().dialog.is_none());
    assert_eq!(at_once.state().status, saved(&path));
    assert!(!at_once.state().projects.modified);
    assert_eq!(kept(&at_once).read_version.as_deref(), Some(spline_airfoil_designer::project::v3::FORMAT_VERSION));
    assert_eq!(in_file(&path), kept(&at_once));

    // A frame that writes one step only: the project is saved over many frames.
    let (mut writing, path) = made("long.asfproj", true);
    writing.state_mut().on_save_project();
    // The head is written with the first slice.
    let mut last = share(&writing).expect("the dialog is open");
    assert!(last > 0.0 && last < 0.1, "{last}");
    assert_eq!(writing.state().status, "Saving long.asfproj");
    let (mut frames, mut shown) = (0, 0);
    while writing.state().dialog.is_some() {
        assert!(!path.exists(), "the file is in place at the end");
        // It is written beside, from the start.
        let temporary = temporary();
        assert!(temporary.len() == 1 && temporary[0].starts_with(".long.asfproj."), "{temporary:?}");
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
    // A unit a frame: five airfoils, a run, and the file's end.
    assert_eq!(frames, 7);
    assert_eq!(writing.state().status, saved(&path));
    assert!(!writing.state().projects.modified);
    assert_eq!(writing.state().projects.label(), "long.asfproj\n5 airfoils, 1 optimization run");
    assert_eq!(in_file(&path), kept(&writing));
    assert!(temporary().is_empty());

    // Cancel gives the saving up: no file, nothing written beside it, and
    // the runs are still unsaved.
    let (mut cancelled, path) = made("cancelled.asfproj", true);
    cancelled.state_mut().on_save_project();
    cancelled.run_steps(2);
    assert_eq!(temporary().len(), 1);
    cancelled.get_by_label("Cancel").click();
    cancelled.run_steps(3);
    assert!(cancelled.state().dialog.is_none());
    assert_eq!(cancelled.state().status, "Save cancelled");
    assert!(!path.exists());
    assert!(temporary().is_empty());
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
    asked.get_by_label("Save asked.asfproj").click();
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
    assert_eq!(refused.state().status, format!("Could not save read_only.asfproj: {} is read-only. The file on disk is unchanged.", path.display()));
    assert!(refused.state().projects.modified);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "kept");
    assert!(temporary().is_empty());
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).unwrap();
}

/// A project of an older version opens at once, its runs' curvature
/// measures, junction sizes and shapes not measured: their columns are
/// blank. They are measured in the background and fill the columns, which
/// then sort and filter as any other; the project is not unsaved by them,
/// and a save keeps them, so the next opening measures nothing.
#[test]
fn an_older_project_s_measures_are_taken_in_the_background() {
    use crate::runs::Cell;
    const PYTHON: &[u8] = include_bytes!("../../spline-airfoil-designer/tests/fixtures/python.asfproj");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("python.asfproj");
    std::fs::write(&path, PYTHON).unwrap();
    let mut h = harness();
    assert!(h.state_mut().open_project(&path));
    let named = ["Curvature extrema", "Inflections", "Max curvature", "Roughness", "Junction gap", "Junction Δκ", "Junction caution", "Worst point"]
        .map(|name| crate::runs::column_named(name).unwrap_or_else(|| panic!("{name}")));
    let cells = |h: &mut Harness<'static, App>| -> Vec<Vec<Cell>> {
        // The runs' rows (the airfoil's folder has no measures of its own).
        let table = h.state_mut().table();
        table.rows.iter().filter(|(row, _)| !matches!(row, Row::Airfoil(_))).map(|(_, cells)| named.iter().map(|&c| cells[c].0.clone()).collect()).collect()
    };
    // The runs lack measures; the measuring begins after the first frames.
    assert!(h.state().measuring.as_ref().is_some_and(|m| !m.begun()), "the runs lack measures");
    let before = cells(&mut h);
    assert_eq!(before.len(), 2);
    assert!(before.iter().all(|row| row.iter().all(|c| *c == Cell::Blank)), "{before:?}");
    // Measured, they show.
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while h.state().measuring.is_some() {
        assert!(std::time::Instant::now() < deadline, "measured in time");
        std::thread::sleep(Duration::from_millis(20));
        h.run_steps(1);
    }
    h.run_steps(2);
    let after = cells(&mut h);
    assert!(after.iter().all(|row| row.iter().all(|c| *c != Cell::Blank)), "{after:?}");
    assert!(after.iter().all(|row| matches!(row[6], Cell::Bool(_)) && matches!(row[7], Cell::Keyed(..))), "{after:?}");
    assert!(!h.state().projects.modified, "measures do not make the project unsaved");
    // Each run's report has every measure, as a fit of this version has.
    for run in h.state().projects.runs() {
        let report = run.result.report.as_ref().unwrap();
        assert!(!report.lacks_curvature() && !report.lacks_shape(), "run {}", run.number);
    }
    // Sorted by roughness, down, and filtered by it.
    let roughness = named[3];
    let value = |row: &[Cell]| match row[3] {
        Cell::Float(v) => v,
        ref c => panic!("{c:?}"),
    };
    let (low, high) = (value(&after[0]).min(value(&after[1])), value(&after[0]).max(value(&after[1])));
    assert!(low < high, "two roughnesses");
    h.state_mut().explorer.sort = (roughness, false);
    h.run_steps(2);
    let sorted: Vec<f64> = cells(&mut h).iter().map(|row| value(row)).collect();
    assert_eq!(sorted, [high, low]);
    // A condition is the filter, as the column's popup sets it.
    let filters = &mut h.state_mut().explorer.filters;
    filters.said.insert(roughness, format!("<{}", (low + high) / 2.0));
    filters.excluded.insert(roughness, Default::default());
    h.run_steps(2);
    assert_eq!(h.state_mut().table().passed, 1);
    let filters = &mut h.state_mut().explorer.filters;
    (filters.said, filters.excluded) = Default::default();
    h.run_steps(2);
    // Saved, the file keeps them: opened again, nothing is measured.
    h.state_mut().on_save_project();
    h.run_steps(3);
    if let Some(crate::dialogs::Dialog::Confirm(_)) = &h.state().dialog {
        use egui_kittest::kittest::Queryable;
        h.get_by_label("Convert python.asfproj").click();
        h.run_steps(3);
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"curvature_slope\":[") && text.contains("\"worst_point\":") && text.contains("\"shape\":{"));
    let mut again = harness();
    assert!(again.state_mut().open_project(&path));
    again.run_steps(2);
    assert!(again.state().measuring.is_none(), "nothing to measure");
    assert_eq!(cells(&mut again), after);
}

/// A run of an older project deleted before the background measuring came
/// to it, and restored once the measuring has ended, has its measures:
/// the measuring gave them to it where it waited to be restored.
#[test]
fn a_run_deleted_while_measured_is_restored_with_its_measures() {
    const PYTHON: &[u8] = include_bytes!("../../spline-airfoil-designer/tests/fixtures/python.asfproj");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("python.asfproj");
    std::fs::write(&path, PYTHON).unwrap();
    let mut h = harness();
    assert!(h.state_mut().open_project(&path));
    assert!(h.state().measuring.as_ref().is_some_and(|m| !m.begun()), "the runs lack measures");
    let number = h.state().projects.runs()[0].number;
    h.state_mut().projects.selected = [Row::Run(number)].into();
    h.state_mut().delete_selected_runs();
    assert!(h.state().projects.run(number).is_none(), "deleted");
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while h.state().measuring.is_some() {
        assert!(std::time::Instant::now() < deadline, "measured in time");
        std::thread::sleep(Duration::from_millis(20));
        h.run_steps(1);
    }
    h.state_mut().restore_deleted_runs();
    h.run_steps(2);
    let report = h.state().projects.run(number).expect("restored").result.report.clone().unwrap();
    assert!(!report.lacks_curvature() && !report.lacks_shape(), "{report:?}");
    let roughness = crate::runs::column_named("Roughness").unwrap();
    let table = h.state_mut().table();
    let cell = &table.rows.iter().find(|(row, _)| *row == Row::Run(number)).expect("its row").1[roughness].0;
    assert!(matches!(cell, crate::runs::Cell::Float(_)), "{cell:?}");
}

/// Saving over a file of format 1 or 2 asks first: format 3 is what
/// versions before 0.3 cannot open. Cancel leaves the file as it was;
/// Convert saves the project to it, and a later Save does not ask again.
/// Asked between Save and the action that asked to save first, the action
/// goes on once the file is converted.
#[test]
fn saving_over_an_older_file_asks_first() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    const PYTHON: &[u8] = include_bytes!("../../spline-airfoil-designer/tests/fixtures/python.asfproj");
    const ASKED: &str =
        "python.asfproj was saved by an older version. Saving converts it to format 3, which versions before 0.3 cannot open.";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("python.asfproj");
    std::fs::write(&path, PYTHON).unwrap();
    let opened = || {
        let mut h = harness();
        assert!(h.state_mut().open_project(&path));
        h.run_steps(2);
        h
    };
    let asked = |h: &Harness<'static, App>| matches!(&h.state().dialog, Some(Dialog::Confirm(c)) if c.message == ASKED);
    let saved = format!("Saved {}", path.display());
    let mut h = opened();
    assert_eq!(h.state().projects.file.as_ref().unwrap().read_version.as_deref(), Some("1.0.0"));
    h.state_mut().on_save_project();
    h.run_steps(3);
    assert!(asked(&h));
    assert!(h.query_by_label(ASKED).is_some() && h.query_by_label("Save as...").is_some());
    shot(&mut h, "q_convert");
    // Cancel: nothing is written.
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, "Save cancelled");
    assert_eq!(std::fs::read(&path).unwrap(), PYTHON);
    // Convert: the file is of format 3.
    h.state_mut().on_save_project();
    h.run_steps(3);
    h.get_by_label("Convert python.asfproj").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, saved);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("{\"format_version\":3,"), "{}", &text[..80]);
    assert_eq!(read_project(&path).runs.len(), h.state().projects.runs().len());
    // Asked once: the next Save saves at once.
    h.state_mut().set_status("");
    h.state_mut().on_save_project();
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, saved);

    // Saving first, before a new project: the question comes between, and
    // Convert goes on to the new project.
    std::fs::write(&path, PYTHON).unwrap();
    let mut h = opened();
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(2);
    assert!(h.state().projects.modified);
    h.state_mut().on_new_project();
    h.run_steps(3);
    assert!(h.query_by_label("Save the changes to python.asfproj? Changes that are not saved are lost.").is_some());
    h.get_by_label("Save python.asfproj").click();
    h.run_steps(3);
    assert!(asked(&h));
    assert!(h.state().projects.file.is_some(), "nothing went on yet");
    h.get_by_label("Convert python.asfproj").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, "New project");
    assert!(h.state().projects.file.is_none());
    assert_eq!(read_project(&path).airfoils.len(), 2, "the airfoil added is in the file");
}

/// The user's airfoil library opens in the window and is saved as File >
/// Save project saves it: asked first, as it is of an older format, then
/// converted, in steps behind the progress bar (a frame writes 5 ms of it,
/// so that the bar shows on any machine; at the usual 100 ms a fast one
/// writes the whole file in the first slice). The file saved is the
/// project the window holds. The file SPLINE_AIRFOIL_DESIGNER_LIBRARY names is only
/// read: a copy of it in a temporary folder is opened and saved over.
/// The times are printed.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn a_real_project_opens_and_is_saved_in_the_window() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    use std::time::Instant;
    let Some(source) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_LIBRARY") else { panic!("SPLINE_AIRFOIL_DESIGNER_LIBRARY names no project file") };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(std::path::Path::new(&source).file_name().unwrap());
    std::fs::copy(&source, &path).unwrap();
    let mut h = harness();
    h.run_steps(2);

    let started = Instant::now();
    assert!(h.state_mut().open_project(&path));
    let mut frames = 0;
    while matches!(h.state().dialog, Some(Dialog::Opening(_))) {
        h.step();
        frames += 1;
        assert!(frames < 10_000, "the reading ends");
    }
    let opened_at = started.elapsed();
    assert!(h.state().status.starts_with("Opened "), "{}", h.state().status);
    let opened = h.state().projects.file.clone().unwrap();
    let version = opened.read_version.clone().unwrap();
    assert!(version.starts_with("1.") || version.starts_with("2."), "{version}");
    println!(
        "{}: format {version}, {} airfoils, {} runs, {} searches, opened in {opened_at:.2?} ({frames} frames)",
        path.display(),
        opened.airfoils.len(),
        opened.runs.len(),
        opened.searches.len()
    );
    h.run_steps(2);

    // Save asks before it converts the file.
    h.state_mut().on_save_project();
    h.run_steps(3);
    let asked = matches!(&h.state().dialog, Some(Dialog::Confirm(c)) if c.message.ends_with("Saving converts it to format 3, which versions before 0.3 cannot open."));
    assert!(asked, "the question before converting");
    h.state_mut().file_slice = std::time::Duration::from_millis(5);
    let started = Instant::now();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    h.get_by_label(&format!("Convert {}", crate::dialogs::button_object(&name, "project"))).click();
    let (mut frames, mut shown) = (0, false);
    loop {
        h.step();
        frames += 1;
        assert!(frames < 10_000, "the writing ends");
        shown |= matches!(h.state().dialog, Some(Dialog::Saving(_)));
        if h.state().dialog.is_none() {
            break;
        }
    }
    let saved_at = started.elapsed();
    assert!(shown, "the progress bar of the saving");
    assert_eq!(h.state().status, format!("Saved {}", path.display()));
    assert!(!h.state().projects.modified);
    let kept = h.state().projects.file.clone().unwrap();
    assert_eq!(kept.read_version.as_deref(), Some(spline_airfoil_designer::project::v3::FORMAT_VERSION));
    let size = std::fs::metadata(&path).unwrap().len();
    println!("  saved as format 3 in {saved_at:.2?} ({frames} frames): {:.1} MB", size as f64 / 1e6);
    let started = Instant::now();
    let again = read_project(&path);
    println!("  read again in {:.2?}", started.elapsed());
    assert_eq!(again, kept, "the file is the project the window holds");
    assert_eq!((again.runs.len(), again.searches.len()), (opened.runs.len(), opened.searches.len()));
}

/// The Fit spline button stays where it is: the settings column's last
/// control, under Live preview, and Cancel in its place while a fit runs.
/// (The readouts and the three export buttons above it left the column:
/// the readouts are the report's, the exports the sheet's Export icon,
/// Logbook section 13 item 9.)
#[test]
fn the_fit_button_stays_at_the_end_of_the_run_bar() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    // The whole split button: Fit spline and its chevron, whose place
    // Cancel takes whole while a fit runs.
    let at = fit_spline_rect(&h);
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
    let now = fit_spline_rect(&h);
    assert!(there(now), "{} {} {} {} | {} {} {} {}", now.min.x, now.min.y, now.max.x, now.max.y, at.min.x, at.min.y, at.max.x, at.max.y);
    let live = live_preview(&h);
    assert!(live.bottom() < at.top() && at.top() - live.bottom() <= 8.0, "{live:?} over {at:?}");
    // The exports are the Export icon's menu in the sheet's title row.
    h.get_by_label("Export").click();
    h.run_steps(2);
    for item in ["Export CAD (STEP, IGES, DXF)...", "Save spline (.spline.dat)...", "Save fitted airfoil (.dat)..."] {
        assert!(h.query_by_label(item).is_some(), "{item}");
    }
    shot(&mut h, "r_after_fit");
}

/// The Columns view's table scrolls through its runs as the table of rows does:
/// with the wheel, sideways, a notch as far in points; a run to show comes
/// into view, and a click on a column selects its run. Only the columns in
/// view are laid out, so a project of thousands of runs draws as fast
/// in Columns as in Rows.
#[test]
fn the_columns_view_scrolls_through_its_runs() {
    // A window tall enough to show every row (setting) of the Columns view, and
    // narrow enough that the runs do not all fit across.
    let mut h = Harness::builder().with_size([1000.0, 1500.0]).wgpu_setup(wgpu_setup()).build_eframe(|cc| App::new(cc));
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
    h.state_mut().explorer.columns_view = true;
    // The log dragged tall enough for every row of the Columns view.
    h.state_mut().log_height = Some(1150.0);
    h.run_steps(4);
    let ids: Vec<Row> = h.state().projects.runs().iter().map(|r| Row::Run(r.number)).collect();
    assert_eq!((ids.len(), h.state().explorer.scrolled), (20, 0.0));
    let table = h.state().explorer.table_rect;
    let rows = crate::runs::COLUMNS.len() as f32 * crate::theme::size::ROW_HEIGHT + crate::theme::size::SCROLL_BAR;
    assert!(table.height() >= rows, "every row shows: {table:?}");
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
    // A click on the first column: the airfoil's folder, its runs after it.
    let names = h.state().explorer.names.x;
    click_at(&mut h, table.left() + names + 10.0, table.center().y);
    let folder = Row::Airfoil(h.state().projects.airfoils()[0].key);
    assert_eq!(h.state().projects.selected.iter().collect::<Vec<_>>(), [&folder]);
    // A notch of the wheel: 40 points sideways, where there is nothing to
    // scroll down to. The wheel tilted sideways does the same.
    let one = wheel(&mut h, egui::vec2(0.0, -1.0));
    assert!((one - 40.0).abs() < 1.0, "{one}");
    let two = wheel(&mut h, egui::vec2(-1.0, 0.0));
    assert!((two - 80.0).abs() < 1.0, "{two}");
    assert!((wheel(&mut h, egui::vec2(0.0, 2.0)) - 0.0).abs() < 1.0);
    shot(&mut h, "p_columns_start");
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
    shot(&mut h, "p_columns_end");
    // In Rows, the runs are rows and the same notch scrolls them down
    // (here they all show: nothing moves).
    h.state_mut().explorer.columns_view = false;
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
        assert!(c.labels.get(0).unwrap().ends_with(" control points, degree 5"), "{}", c.labels.get(0).unwrap());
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
        assert_eq!(app.projects.selected.iter().collect::<Vec<_>>(), [&Row::Run(best.number)]);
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
    // The log followed the sweep to its last run; back to the first.
    h.state_mut().explorer.scroll_to[1] = Some(0.0);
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
    let order = |h: &Harness<'static, App>| h.state().run_rows().iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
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
    let first = h.state().projects.airfoils()[0].key;
    h.state_mut().switch_airfoil(first);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let button = h.state().main_plot.view.autoscale_at.expect("held after the airfoil changed");
    click_at(&mut h, button.x, button.y);
    h.run_steps(2);
    assert!(h.state().main_plot.view.follow);
    let centre = h.state().regions.profile.center();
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
    assert!(!h.state().main_plot.view.follow, "zoomed");
    let other = h.state().projects.runs()[0].number;
    assert_ne!(h.state().projects.shown_run, Some(other));
    h.state_mut().select_run(Row::Run(other));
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
        assert!(app.status.starts_with("Fitted ") && app.status.contains(", within "), "{}", app.status);
        let file = app.projects.file.as_ref().unwrap();
        let search = &file.searches[0];
        assert!(search.outcome.met && search.spline_config.bezier, "{}", search.outcome.message);
        let fits: Vec<&spline_airfoil_designer::project::Run> = app.projects.runs().iter().map(|r| &**r).filter(|r| r.search == Some(search.number)).collect();
        assert!(fits.len() >= 2, "{}", fits.len());
        for run in &fits {
            let c = &run.spline_config;
            assert!(c.bezier && c.num_control_points == c.degree + 1 && run.result.degree == c.degree, "{c:?}");
            assert_eq!(run.result.section_counts(), [c.degree + 1; 2]);
        }
        // It ended on the lowest degree within the tolerance.
        let result = app.projects.search_result(search).unwrap();
        let within = |r: &&&spline_airfoil_designer::project::Run| r.result.report.as_ref().unwrap().max_deviation <= 1e-4;
        assert_eq!(fits.iter().filter(within).map(|r| r.spline_config.degree).min(), Some(result.spline_config.degree));
        assert_eq!(app.fit.as_ref().unwrap().degree, result.spline_config.degree);
        assert_eq!(search.outcome.control_points, result.spline_config.degree + 1);
    }
    shot(&mut h, "b_bezier_search");
    // A run's settings bring the option back.
    h.state_mut().settings.bezier = false;
    h.run_steps(2);
    let first = h.state().projects.runs()[0].number;
    h.state_mut().load_settings(Row::Run(first));
    h.run_steps(2);
    assert!(h.state().settings.bezier);
    assert_eq!((h.state().settings.degree.value.value, h.state().settings.control_points.value.value), (8, 9));
}

/// A run is drawn on the sections it was fitted on, whatever the Sections
/// setting is now: on its own cut, or, for a run of an older file whose cut
/// is not known, on the cut its own settings make.
#[test]
fn a_run_of_another_section_count_draws_on_its_own_sections() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().settings.control_points.value.set(10);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().settings.sections.value.set(3);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().airfoil.as_ref().unwrap().num_sections(), 3);
    let (first, second) = (h.state().projects.runs()[0].number, h.state().projects.runs()[1].number);
    let shown = |h: &Harness<'static, App>| {
        let app = h.state();
        (app.airfoil.as_ref().unwrap().num_sections(), app.fit.as_ref().unwrap().section_counts().len())
    };
    // The first run, of two sections, on its own two; the sidebar keeps
    // its three.
    h.state_mut().select_run(Row::Run(first));
    h.run_steps(3);
    assert_eq!(shown(&h), (2, 2));
    {
        let app = h.state();
        assert_eq!(Some(app.airfoil.as_ref().unwrap().cut()), app.projects.runs()[0].cut.clone());
        assert_eq!(app.settings.sections.value.value, 3, "showing a run leaves the sidebar as it is");
    }
    // Its report is made for the sections it shows on.
    h.state_mut().fit.as_mut().unwrap().report = None;
    assert!(h.state_mut().ensure_report_panel());
    assert_eq!(h.state().fit.as_ref().unwrap().report.as_ref().unwrap().section_max_deviation.len(), 2);
    h.state_mut().select_run(Row::Run(second));
    h.run_steps(3);
    assert_eq!(shown(&h), (3, 3));
    // A run whose cut is not known, of two sections where the sidebar has
    // three: cut as its own settings cut the outline.
    let run = std::sync::Arc::make_mut(&mut h.state_mut().projects.file.as_mut().unwrap().runs[0]);
    run.cut = None;
    h.state_mut().select_run(Row::Run(first));
    h.run_steps(3);
    assert_eq!(shown(&h), (2, 2));
    // The info box says what its settings give its one junction.
    let info = h.state().info();
    assert_eq!(info.pairs.iter().find(|(label, _)| label == "Continuity").map(|(_, v)| v.as_str()), Some("G3"));
}

/// A run whose report has no worst point and no inflection count, as every
/// run of a format 1 or 2 file, gets both when it is shown, as its fit
/// measured them, also while the sidebar cuts the airfoil otherwise.
#[test]
fn a_shown_run_of_an_older_file_gets_its_worst_point_and_inflections() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().settings.control_points.value.set(10);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let run = h.state().projects.runs()[0].number;
    let full = h.state().projects.runs()[0].result.report.clone().unwrap();
    assert!(full.worst_point.is_some() && full.fairness.as_ref().unwrap().inflections.is_some());
    {
        let file = h.state_mut().projects.file.as_mut().unwrap();
        let report = std::sync::Arc::make_mut(&mut file.runs[0]).result.report.as_mut().unwrap();
        report.worst_point = None;
        report.fairness.as_mut().unwrap().inflections = None;
    }
    h.state_mut().settings.sections.value.set(3);
    h.run_steps(2);
    h.state_mut().select_run(Row::Run(run));
    h.run_steps(3);
    assert!(h.state_mut().ensure_report_panel());
    let shown = &h.state().report_panel.as_ref().unwrap().report;
    assert_eq!((shown.worst_point, shown.fairness.as_ref().unwrap().inflections), (full.worst_point, full.fairness.unwrap().inflections));
}

/// Deleting the fit a search ended on keeps the search, which then shows
/// its last fit; Restore gives it back the fit it ended on. Deleting every
/// fit of a search takes the search along.
#[test]
fn deleting_the_fit_a_search_ended_on_keeps_the_search() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 2e-5;
        let fewest = spline_airfoil_designer::models::SplineConfig::default().minimum_control_points();
        app.settings.control_points.value.set(fewest);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let (search, ended_on) = {
        let s = &h.state().projects.searches()[0];
        (s.number, s.ended_on.expect("it ended on a fit"))
    };
    let fits = |h: &Harness<'static, App>| h.state().projects.runs().iter().filter(|r| r.search == Some(search)).map(|r| r.number).collect::<Vec<_>>();
    let all = fits(&h);
    assert!(all.len() >= 2 && all.contains(&ended_on), "{all:?}, ended on {ended_on}");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("search.asfproj");
    // The fit it ended on deleted: the search stays, and shows its last fit.
    h.state_mut().toggle_search(search, true);
    h.state_mut().select_run(Row::Run(ended_on));
    h.state_mut().delete_selected_runs();
    h.run_steps(2);
    let last = *all.iter().filter(|&&f| f != ended_on).max().unwrap();
    {
        let app = h.state();
        let s = app.projects.search(search).expect("the search stays");
        assert_eq!(s.ended_on, None);
        assert_eq!(fits(&h).len(), all.len() - 1);
        assert_eq!(app.projects.run_of_row(Row::Search(search)).map(|r| r.number), Some(last));
        assert!(app.projects.modified);
    }
    // So it is saved.
    save_project(h.state().projects.file.as_ref().unwrap(), &path);
    assert_eq!(read_project(&path).search(search).unwrap().ended_on, None);
    // Restored: the fit is back in its place, and the search ends on it.
    h.state_mut().restore_deleted_runs();
    h.run_steps(2);
    {
        let app = h.state();
        assert_eq!(fits(&h), all);
        assert_eq!(app.projects.search(search).unwrap().ended_on, Some(ended_on));
        assert_eq!(app.projects.run_of_row(Row::Search(search)).map(|r| r.number), Some(ended_on));
        assert_eq!(app.projects.selected.iter().copied().collect::<Vec<_>>(), [Row::Run(ended_on)]);
    }
    save_project(h.state().projects.file.as_ref().unwrap(), &path);
    assert_eq!(read_project(&path).search(search).unwrap().ended_on, Some(ended_on));
    // Every fit deleted: the search goes with them, and comes back with them.
    h.state_mut().projects.selected = all.iter().map(|&f| Row::Run(f)).collect();
    h.state_mut().delete_selected_runs();
    h.run_steps(2);
    assert!(h.state().projects.searches().is_empty() && h.state().projects.runs().is_empty());
    h.state_mut().restore_deleted_runs();
    h.run_steps(2);
    {
        let app = h.state();
        assert_eq!((fits(&h), app.projects.search(search).and_then(|s| s.ended_on)), (all.clone(), Some(ended_on)));
        assert_eq!(app.projects.selected.iter().copied().collect::<Vec<_>>(), [Row::Search(search)]);
    }
    // Its row selected, Delete counts what goes as the status does after:
    // its fits, and the search.
    let k = all.len();
    h.state_mut().confirm_delete_runs();
    h.run_steps(2);
    {
        let Some(crate::dialogs::Dialog::Confirm(c)) = &h.state().dialog else { panic!("asked") };
        assert_eq!(c.title, "Delete runs");
        assert_eq!(c.message, format!("Delete {k} runs and 1 tolerance search from the project? Edit > Restore deleted runs brings them back."));
        assert_eq!(c.accept, format!("Delete {k} runs"));
    }
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(h.state().status, format!("Deleted {k} runs and 1 tolerance search. Edit > Restore deleted runs brings them back."));
    assert!(h.state().projects.searches().is_empty() && h.state().projects.runs().is_empty());
}

/// The number of a run or a search is never given again: not after it is
/// deleted, also not after the project is saved and opened again. A fit of
/// a run's airfoil, cut and settings takes that run's place and number.
#[test]
fn numbers_are_not_given_again_after_reopening() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    for count in [10, 11] {
        h.state_mut().settings.control_points.value.set(count);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-4;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    // The last run and the search deleted, then saved and opened again.
    let last = h.state().projects.runs().iter().filter(|r| r.search.is_none()).map(|r| r.number).max().unwrap();
    assert_eq!(last, 2);
    h.state_mut().projects.selected = [Row::Run(last), Row::Search(1)].into();
    h.state_mut().delete_selected_runs();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("numbers.asfproj");
    save_project(h.state().projects.file.as_ref().unwrap(), &path);
    let (next_run, next_search) = {
        let file = h.state().projects.file.as_ref().unwrap();
        (file.next_run, file.next_search)
    };
    assert!(next_run > 3 && next_search == 2, "{next_run} {next_search}");
    let mut again = harness();
    assert!(again.state_mut().open_project(&path));
    again.run_steps(2);
    let numbers = |h: &Harness<'static, App>| h.state().projects.runs().iter().map(|r| r.number).collect::<Vec<_>>();
    assert_eq!(numbers(&again), [1]);
    let file = again.state().projects.file.as_ref().unwrap();
    assert_eq!((file.next_run, file.next_search), (next_run, next_search));
    // Fitted with the settings of run 1 (the sidebar has them): run 1 again.
    let before = again.state().projects.runs()[0].timestamp.clone();
    again.state_mut().on_fit();
    finish(&mut again);
    assert_eq!(numbers(&again), [1]);
    assert_ne!(again.state().projects.runs()[0].timestamp, before, "fitted anew");
    // Other settings: a new run, of the next number.
    again.state_mut().settings.control_points.value.set(11);
    again.run_steps(2);
    again.state_mut().on_fit();
    finish(&mut again);
    assert_eq!(numbers(&again), [1, next_run]);
    // And a search, of the next search number.
    {
        let app = again.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-4;
    }
    again.run_steps(2);
    again.state_mut().on_fit();
    finish(&mut again);
    assert_eq!(again.state().projects.searches().iter().map(|s| s.number).collect::<Vec<_>>(), [next_search]);
    assert!(again.state().projects.runs().iter().filter(|r| r.search.is_some()).all(|r| r.number > next_run));
}

/// An airfoil added to the project is a change to save, as one removed is;
/// opened again, an airfoil the project holds is none.
#[test]
fn adding_an_airfoil_marks_the_project_modified() {
    use egui_kittest::kittest::Queryable;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("airfoils.asfproj");
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    assert!(h.state().projects.modified, "an airfoil added");
    h.state_mut().projects.path = Some(path.clone());
    h.state_mut().on_save_project();
    h.run_steps(2);
    assert!(!h.state().projects.modified);
    assert_eq!(read_project(&path).airfoils.len(), 1);
    // The same airfoil again: the one the project holds.
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    assert_eq!(h.state().projects.label(), "airfoils.asfproj\n1 airfoil, 0 optimization runs");
    // Another: a change.
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(2);
    assert_eq!(h.state().projects.label(), "airfoils.asfproj*\n2 airfoils, 0 optimization runs");
    // Asked about before the project is closed.
    h.state_mut().on_new_project();
    h.run_steps(3);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::Confirm(_))));
    h.get_by_label("Save airfoils.asfproj").click();
    h.run_steps(3);
    assert_eq!(h.state().status, "New project");
    assert_eq!(read_project(&path).airfoils.len(), 2);
    // Removed from a saved project: a change too.
    let mut again = harness();
    assert!(again.state_mut().open_project(&path));
    again.run_steps(2);
    assert!(!again.state().projects.modified);
    again.state_mut().confirm_remove_airfoil();
    again.run_steps(2);
    assert_eq!(again.state().projects.label(), "airfoils.asfproj*\n1 airfoil, 0 optimization runs");
}

/// Fit all adds each airfoil's run with the cut it was fitted on: the
/// run fitted before keeps its own, each shows on its own sections, and
/// both are saved so.
#[test]
fn fit_all_keeps_each_runs_cut() {
    let dir = tempfile::tempdir().unwrap();
    // 2412 on screen, fitted in two sections.
    let (mut h, ids) = naca_airfoils(&["0012", "2412"]);
    h.state_mut().on_fit();
    finish(&mut h);
    // Fit all in three sections.
    h.state_mut().settings.sections.value.set(3);
    h.run_steps(2);
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    let cuts: Vec<usize> = {
        let app = h.state();
        assert!(app.status.starts_with("Fitted 2 airfoils in "), "{}", app.status);
        let runs: Vec<_> = app.projects.runs().iter().filter(|r| r.airfoil == ids[1]).collect();
        assert_eq!(runs.iter().map(|r| r.result.section_counts().len()).collect::<Vec<_>>(), [2, 3]);
        let other: Vec<_> = app.projects.runs().iter().filter(|r| r.airfoil == ids[0]).collect();
        assert_eq!(other.iter().map(|r| r.result.section_counts().len()).collect::<Vec<_>>(), [3]);
        // The new fit is on screen, on its three sections.
        assert_eq!(app.projects.shown_run, Some(runs[1].number));
        assert_eq!(Some(app.airfoil.as_ref().unwrap().cut()), runs[1].cut.clone());
        runs.iter().map(|r| r.cut.as_ref().unwrap().junctions.len()).collect()
    };
    assert_eq!(cuts, [1, 2]);
    let first = h.state().projects.runs()[0].number;
    h.state_mut().select_run(Row::Run(first));
    h.run_steps(3);
    {
        let app = h.state();
        assert_eq!(Some(app.airfoil.as_ref().unwrap().cut()), app.projects.runs()[0].cut.clone());
        assert_eq!(app.fit.as_ref().unwrap().section_counts().len(), 2);
    }
    // Saved, each run keeps its cut.
    let path = dir.path().join("airfoils.asfproj");
    save_project(h.state().projects.file.as_ref().unwrap(), &path);
    let read = read_project(&path);
    let kept: Vec<_> = h.state().projects.runs().iter().map(|r| r.cut.clone()).collect();
    assert_eq!(read.runs.iter().map(|r| r.cut.clone()).collect::<Vec<_>>(), kept);
}

/// Fit spline is a split button: the chevron at its right, as tall, makes
/// the two one control as wide as the column's others; it opens Fit all
/// and Fit the selected airfoils, each saying why it is not available, as
/// the Fit menu's items do.
#[test]
fn fit_spline_is_a_split_button_with_the_fits_of_several_airfoils() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};
    let more = crate::sidebar::FIT_MORE;
    let mut h = harness();
    h.run_steps(3);
    // No project: the chevron is not available either.
    assert!(h.get_by_label(more).accesskit_node().is_disabled());
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let size = crate::theme::size::CONTROL_HEIGHT;
    let (fit, chevron) = (h.get_by_role_and_label(Role::Button, "Fit spline").rect(), h.get_by_label(more).rect());
    assert!((fit.height() - size).abs() < 0.5 && (chevron.height() - size).abs() < 0.5, "{fit:?} {chevron:?}");
    assert!((chevron.width() - size).abs() < 0.5 && (chevron.left() - fit.right()).abs() < 0.5 && chevron.top() == fit.top(), "{fit:?} {chevron:?}");
    // From the labels' edge to the controls': as wide as Fit spline was.
    let (live, row) = (live_preview(&h), h.state().settings_rows.iter().find(|(l, _)| l == "Live preview").map(|(_, r)| r.label).unwrap());
    assert!((fit.left() - row.left()).abs() < 0.5 && (chevron.right() - live.right()).abs() < 0.5, "{fit:?} {chevron:?} {row:?} {live:?}");
    assert!(!h.get_by_label(more).accesskit_node().is_disabled());
    shot(&mut h, "fit_split_button");
    // One airfoil: both items say why not, in the chevron's menu and in
    // the Fit menu.
    let item = |h: &Harness<'static, App>, label: &str| h.query_all_by_label(label).map(|n| n.accesskit_node().is_disabled()).collect::<Vec<_>>();
    h.get_by_label(more).click();
    h.run_steps(3);
    assert_eq!(item(&h, "Fit all airfoils"), [true]);
    assert_eq!(item(&h, "Fit the selected airfoils"), [true]);
    h.get_by_label("Fit all airfoils").hover();
    h.run_steps(40);
    assert!(h.query_by_label("The project holds one airfoil").is_some(), "the reason in its tooltip");
    shot(&mut h, "fit_split_menu_one_airfoil");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // Three airfoils, nothing selected.
    for code in ["0012", "4415"] {
        h.state_mut().new_naca_airfoil(code, 41, true);
        h.run_steps(2);
    }
    h.state_mut().projects.selected.clear();
    h.run_steps(2);
    h.get_by_label(more).click();
    h.run_steps(3);
    assert_eq!(item(&h, "Fit all 3 airfoils"), [false]);
    assert_eq!(item(&h, "Fit the selected airfoils"), [true]);
    h.get_by_label("Fit the selected airfoils").hover();
    h.run_steps(40);
    assert!(h.query_by_label("Select runs or airfoils in the log first").is_some());
    shot(&mut h, "fit_split_menu");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // Two airfoils selected, in the Fit menu.
    let keys: Vec<_> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    h.state_mut().projects.selected = [Row::Airfoil(keys[0]), Row::Airfoil(keys[2])].into_iter().collect();
    h.run_steps(2);
    key(&mut h, egui::Key::I, egui::Modifiers::ALT);
    h.run_steps(3);
    assert_eq!(item(&h, "Fit all 3 airfoils"), [false]);
    assert_eq!(item(&h, "Fit the 2 selected airfoils"), [false]);
    shot(&mut h, "fit_menu_airfoils");
    // Its access key starts the job; while it runs neither is available.
    key(&mut h, egui::Key::S, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(matches!(h.state().running, Some(crate::fitting::Running::Airfoils(..))), "Fit the selected airfoils started");
    assert_eq!(h.state().fit_all_why_not(), Some(crate::app::BUSY));
    assert_eq!(h.state().fit_selected_why_not(), Some(crate::app::BUSY));
    key(&mut h, egui::Key::I, egui::Modifiers::ALT);
    h.run_steps(3);
    assert_eq!(item(&h, "Fit all 3 airfoils"), [true]);
    h.key_press(egui::Key::Escape);
    finish(&mut h);
    assert!(h.state().status.starts_with("Fitted 2 airfoils in "), "{}", h.state().status);
    // Without a project the items say so.
    let h = harness();
    assert_eq!(h.state().fit_all_why_not(), Some(crate::app::NO_PROJECT));
    assert_eq!(h.state().fit_selected_why_not(), Some(crate::app::NO_PROJECT));
}

/// Logbook's one control height: every button, field, dropdown and icon
/// button in the window is 26 tall, in both modes with every settings
/// section open; the menu bar's titles fill its bar. A checkbox (its box
/// and text) stands in a 26-tall row. Every button and checkbox has a name
/// a screen reader can say, icon buttons too, and every kind of control
/// checked is found.
#[test]
fn every_control_is_control_height() {
    use crate::theme::{size, ThemeMode};
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    let controls = [Role::Button, Role::TextInput, Role::CheckBox];
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        h.state_mut().set_theme(Some(mode), None);
        h.run_steps(3);
        let mut seen = 0;
        for role in controls {
            let nodes: Vec<_> = h.query_all_by_role(role).collect();
            assert!(!nodes.is_empty(), "no {role:?} in the window");
            for node in nodes {
                let (rect, name) = (node.rect(), node.accesskit_node().label().unwrap_or_default());
                assert!(!name.trim().is_empty() || role == Role::TextInput, "a {role:?} at {rect:?} has no name");
                let height = if rect.top() < size::MENU_BAR_HEIGHT { size::MENU_BAR_HEIGHT - 1.0 } else { size::CONTROL_HEIGHT };
                if role == Role::CheckBox {
                    assert!(rect.height() >= size::CHECK_BOX && rect.height() <= size::CONTROL_HEIGHT, "{name:?} at {rect:?}");
                } else {
                    assert_eq!(rect.height(), height, "{role:?} {name:?} at {rect:?}");
                }
                seen += 1;
            }
        }
        assert!(seen > 40, "only {seen} controls");
    }
}

/// A choice that cannot be used keeps its own look at full strength: the
/// chosen cell in the edge grey (its label in the sheet colour, readable),
/// not egui's half-faded one. Target is not available with a fixed count.
#[test]
fn a_choice_not_available_stays_readable() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(3);
    assert!(!h.state().settings.tolerance_mode());
    for mode in [crate::theme::ThemeMode::Light, crate::theme::ThemeMode::Dark] {
        h.state_mut().set_theme(Some(mode), None);
        h.run_steps(3);
        let rect = h.get_by_role_and_label(Role::Button, "Max deviation").rect();
        let image = h.render().expect("the window renders");
        let ppp = h.ctx.pixels_per_point();
        let at = |x: f32, y: f32| *image.get_pixel((x * ppp) as u32, (y * ppp) as u32);
        let edge = h.state().palette.edge;
        let pixel = at(rect.left() + 4.0, rect.center().y);
        assert_eq!([pixel[0], pixel[1], pixel[2]], [edge.r(), edge.g(), edge.b()], "{mode:?}");
    }
}

/// Help > About shows the licence of the typeface the app carries, so a
/// copy of the app alone carries it too.
#[test]
fn the_font_licence_is_shown() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().dialog = Some(crate::dialogs::Dialog::about());
    h.run_steps(3);
    assert!(h.query_by_label_contains("Copyright 2012 The B612 Project Authors").is_none(), "the licence is folded");
    h.get_by_label("Show the licence").click();
    // A window inside the main one takes a few frames to grow to its text.
    h.run_steps(10);
    assert!(h.query_by_label_contains("Copyright 2012 The B612 Project Authors").is_some());
    assert!(h.query_by_label_contains("SIL Open Font License, Version 1.1").is_some());
    shot(&mut h, "h_licences");
}

/// A window of `width` x `height`.
fn harness_of(width: f32, height: f32) -> Harness<'static, App> {
    Harness::builder().with_size([width, height]).wgpu_setup(wgpu_setup()).build_eframe(|cc| App::new(cc))
}

/// The frame follows the window (Logbook, section 5): the report column
/// stands beside the profile where it leaves the profile 640 wide (a window
/// of 1262 and more: 342 + 280 + 640, its 1-point rule its own), 320 wide
/// from 1440 and 280 below; narrower, its tabs fold into the sheet's title
/// row. The log takes about 48 % of the body in whole rows of 22. Down to
/// the minimum window every region has room.
#[test]
fn the_frame_follows_the_window() {
    // (window, report column width or folded, log height, sheet height)
    let cases: [([f32; 2], Option<f32>, f32, f32); 6] = [
        ([1500.0, 950.0], Some(320.0), 424.0, 471.0),
        ([1366.0, 768.0], Some(280.0), 336.0, 377.0),
        ([1262.0, 768.0], Some(280.0), 336.0, 377.0),
        ([1261.0, 768.0], None, 336.0, 377.0),
        ([911.0, 512.0], None, 204.0, 253.0),
        ([880.0, 420.0], None, 160.0, 205.0),
    ];
    for ([w, ht], column, log, sheet) in cases {
        let mut h = harness_of(w, ht);
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.run_steps(4);
        let r = h.state().regions;
        assert_eq!(r.report.map(|c| c.width()), column, "the report column at {w} x {ht}");
        assert_eq!(r.log.map(|l| l.height()), Some(log), "the log at {w} x {ht}");
        assert_eq!(r.sheet.height(), sheet, "the sheet at {w} x {ht}");
        assert_eq!(r.title.height(), 30.0);
        assert_eq!(r.legend.height(), 30.0);
        assert!(r.profile.height() > 100.0 && r.profile.width() >= if column.is_some() { 640.0 } else { 500.0 }, "{:?} at {w}", r.profile);
        // The profile and the column share the sheet's width, the rule in the column.
        if let Some(c) = r.report {
            assert_eq!(r.profile.width() + c.width(), r.sheet.width(), "at {w}");
        }
        // Folded, Report and Points are tabs of the title row.
        let tabs = rects_of(&h, "Report").into_iter().filter(|t| r.title.contains(t.center())).count();
        assert_eq!(tabs, usize::from(column.is_none()), "the folded tabs at {w}");
        // The status line at the bottom, the log right above it.
        let content = h.ctx.content_rect();
        assert_eq!(r.log.unwrap().bottom(), content.bottom() - 26.0);
        assert_eq!(r.body.top(), 28.0);
    }
    // The minimum window is 880 x 420.
    assert_eq!(crate::theme::size::MIN_WINDOW, [880.0, 420.0]);
    assert!(include_str!("main.rs").contains(".with_min_inner_size(theme::size::MIN_WINDOW)"));
}

/// Folded, the title row's tabs show the report in the sheet, and the
/// verdict stands in the title row in its short form.
#[test]
fn a_folded_report_is_a_tab_of_the_sheet() {
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut h = harness_of(911.0, 512.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    let r = h.state().regions;
    assert!(r.report.is_none());
    assert!(h.query_all_by_label_contains("Max deviation").filter_map(|n| n.accesskit_node().bounding_box()).any(|b| r.title.contains(egui::pos2(b.x0 as f32 + 1.0, b.y0 as f32 + 1.0))), "the short verdict in the title row");
    let tab = rects_of(&h, "Report").into_iter().find(|t| r.title.contains(t.center())).unwrap();
    click_at(&mut h, tab.center().x, tab.center().y);
    h.run_steps(2);
    assert_eq!((h.state().sheet_tab, h.state().report_tab), (1, 0));
    assert!(h.query_by_label("Deviation").is_some(), "the report's groups in the sheet");
    shot(&mut h, "f_folded_report");
    // View > Fit report picks the tab too.
    h.state_mut().set_sheet_tab(0);
    h.state_mut().on_report();
    h.run_steps(2);
    assert_eq!(h.state().sheet_tab, 1);
}

/// After a fit the convergence chart is in the report, in the Solver group,
/// open by default: scrolling the Report tab to its end shows it, with no
/// click. In a folded window it is in the same place on the sheet's Report
/// tab.
#[test]
fn the_convergence_chart_stays_in_the_report_after_a_fit() {
    for (w, ht) in [(1500.0, 950.0), (911.0, 512.0)] {
        let mut h = harness_of(w, ht);
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
        h.state_mut().on_report();
        h.run_steps(3);
        assert!(h.state().group_open("Solver"), "Solver is open by default");
        assert!(!h.state().loss.is_empty(), "the history of the fit");
        // Wheel the report down until the whole chart is in view.
        let r = h.state().regions;
        let area = r.report.unwrap_or(egui::Rect::from_min_max(egui::pos2(r.sheet.left(), r.title.bottom()), r.sheet.max));
        let mut seen = egui::Rect::NOTHING;
        // The chart is as tall as it measures.
        let whole = h.state().loss.view.drawn.outer.expect("the chart is drawn").height();
        for _ in 0..40 {
            seen = h.state().convergence_seen.unwrap_or(egui::Rect::NOTHING);
            if seen.height() >= whole - 0.5 {
                break;
            }
            h.input_mut().events.push(egui::Event::PointerMoved(area.center()));
            h.run_steps(1);
            h.input_mut().events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -1.0),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            h.run_steps(12);
        }
        assert!(seen.height() >= whole - 0.5 && area.contains_rect(seen), "{seen:?} in {area:?} at {w}");
        // Scrolling the report past the chart did not zoom it: it still
        // follows its data. A turn of the wheel on it scrolls the report.
        assert!(h.state().loss.view.follow, "the chart was zoomed as it passed under the pointer at {w}");
        let wheel = |h: &mut Harness<'static, App>, at: egui::Pos2, modifiers: egui::Modifiers| {
            h.input_mut().events.push(egui::Event::PointerMoved(at));
            h.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
            h.run_steps(1);
            h.input_mut().events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                modifiers,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            h.run_steps(12);
            h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
            h.run_steps(1);
        };
        wheel(&mut h, seen.center(), egui::Modifiers::NONE);
        assert!(h.state().loss.view.follow, "the plain wheel is the report's at {w}");
        // Ctrl+wheel zooms the chart.
        let chart = h.state().convergence_seen.unwrap();
        wheel(&mut h, chart.center(), egui::Modifiers::COMMAND);
        assert!(!h.state().loss.view.follow, "Ctrl+wheel zooms the chart at {w}");
        shot(&mut h, &format!("f_convergence_{w}"));
    }
}

/// The report's header (the run's title, its sub-lines, what it is and its
/// verdict) is the first part of the report, not a pinned header: wheeled
/// down, it moves up with the groups by the same amount and scrolls out of
/// the column.
#[test]
fn the_run_title_scrolls_away_with_the_report() {
    for (w, ht) in [(1500.0, 950.0), (1366.0, 768.0)] {
        let mut h = harness_of(w, ht);
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
        h.state_mut().on_report();
        h.run_steps(3);
        let column = h.state().regions.report.expect("the report column");
        let content_top = column.top() + crate::theme::size::BAR_HEIGHT;
        let in_column = |h: &Harness<'static, App>, label: &str| {
            rects_of(h, label).into_iter().find(|r| column.x_range().contains(r.center().x)).unwrap_or_else(|| panic!("{label} in the report at {w}"))
        };
        let (title, group) = (in_column(&h, "Run 1"), in_column(&h, "Deviation"));
        assert!(title.top() >= content_top && title.bottom() <= group.top(), "{title:?} over {group:?} at {w}");
        // A few turns of the wheel: the title moves with the groups.
        for _ in 0..3 {
            h.input_mut().events.push(egui::Event::PointerMoved(column.center()));
            h.run_steps(1);
            h.input_mut().events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -1.0),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            h.run_steps(12);
        }
        let (moved_title, moved_group) = (in_column(&h, "Run 1"), in_column(&h, "Deviation"));
        let (by_title, by_group) = (title.top() - moved_title.top(), group.top() - moved_group.top());
        assert!(by_group > 1.0, "the report scrolled at {w}: {group:?} to {moved_group:?}");
        assert!((by_title - by_group).abs() < 0.5, "the title moved {by_title}, the groups {by_group} at {w}");
        // Scrolled to the convergence chart, the title has left the column.
        let _ = wheel_into_view(&mut h, column, "Both");
        let gone = in_column(&h, "Run 1");
        assert!(gone.bottom() <= content_top + 0.5, "{gone:?} above {content_top} at {w}");
        shot(&mut h, &format!("f_report_scrolled_{w}"));
    }
}

/// The report's charts are as tall as their content needs: each shows its
/// turned y title whole inside the chart, a plot area with room for three
/// major ticks, tick labels that do not overlap, and the shape chart's key
/// in the band above its plot area, off the data. In the column and in a
/// folded window's Report tab, on a linear and a log axis.
#[test]
fn the_report_charts_show_their_axis_titles_and_labels_whole() {
    use crate::plots::ChartDrawn;
    let check = |d: &ChartDrawn, name: &str, w: f32| {
        let (outer, frame) = (d.outer.unwrap_or_else(|| panic!("{name} drawn at {w}")), d.frame.unwrap());
        let title = d.y_title.unwrap_or_else(|| panic!("{name}'s y title at {w}"));
        assert!(outer.contains_rect(title), "{name}'s y title {title:?} cut by its chart {outer:?} at {w}");
        assert!(title.height() <= frame.height() + 0.5, "{name}'s y title {title:?} longer than its plot area {frame:?} at {w}");
        assert!(frame.height() >= 2.0 * crate::theme::size::PROFILE_TICK_MIN - 0.5, "{name}'s plot area {frame:?} at {w}");
        assert!(!d.y_labels.is_empty() && !d.x_labels.is_empty(), "{name} has tick labels at {w}");
        let overlap = |a: &egui::Rect, b: &egui::Rect| a.intersect(*b).is_positive();
        for labels in [&d.y_labels, &d.x_labels] {
            for (i, a) in labels.iter().enumerate() {
                assert!(outer.contains_rect(*a), "{name}'s tick label {a:?} cut at {w}");
                assert!(labels[i + 1..].iter().all(|b| !overlap(a, b)), "{name}'s tick labels overlap at {w}: {labels:?}");
            }
        }
        for k in &d.key {
            assert!(outer.contains_rect(*k) && k.bottom() <= frame.top() + 0.5, "{name}'s key {k:?} off the plot area {frame:?} at {w}");
        }
    };
    for (w, ht) in [(1500.0, 950.0), (1366.0, 768.0), (911.0, 512.0)] {
        let mut h = harness_of(w, ht);
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
        h.state_mut().on_report();
        h.state_mut().store.set_bool("report/open/Shape", true);
        h.run_steps(4);
        for log_mode in [0, 2] {
            h.state_mut().loss.log_mode = log_mode;
            h.state_mut().loss.view.autoscale();
            h.run_steps(4);
            check(&h.state().loss.view.drawn, &format!("the convergence chart ({log_mode})"), w);
        }
        let shape = &h.state().report_panel.as_ref().expect("the report's panel").view.drawn;
        check(shape, "the shape chart", w);
        assert_eq!(shape.key.len(), 2, "Thickness and Camber in the key at {w}");
        // Wheel the report down until the shape chart is in view, then the
        // convergence chart, for the screenshots.
        let r = h.state().regions;
        let area = r.report.unwrap_or(egui::Rect::from_min_max(egui::pos2(r.sheet.left(), r.title.bottom()), r.sheet.max));
        let shape_outer = |h: &Harness<'static, App>| h.state().report_panel.as_ref().and_then(|panel| panel.view.drawn.outer);
        let loss_outer = |h: &Harness<'static, App>| h.state().loss.view.drawn.outer;
        for (chart, name) in [(&shape_outer as &dyn Fn(&Harness<'static, App>) -> Option<egui::Rect>, "charts"), (&loss_outer, "convergence")] {
            for _ in 0..40 {
                if chart(&h).is_some_and(|o| o.bottom() <= area.bottom()) {
                    break;
                }
                h.input_mut().events.push(egui::Event::PointerMoved(area.center()));
                h.run_steps(1);
                h.input_mut().events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -1.0),
                    modifiers: Default::default(),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                });
                h.run_steps(12);
            }
            shot(&mut h, &format!("f_report_{name}_{w}"));
        }
    }
}

/// Fit spline, its chevron part too: the split button's whole rect.
fn fit_spline_rect(h: &Harness<'static, App>) -> egui::Rect {
    use egui_kittest::kittest::Queryable;
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Fit spline").rect().union(h.get_by_label(crate::sidebar::FIT_MORE).rect())
}

/// Fit spline is the settings column's last control, with Live preview
/// directly above it, every control ending on one right edge.
#[test]
fn fit_spline_is_the_last_control_under_live_preview() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    // While the form scrolls (911 x 512) its scroll bar stays in the
    // column's inset: the form's widest controls still end where Live
    // preview and Fit spline do.
    for (w, ht) in [(1500.0, 950.0), (911.0, 512.0)] {
        let mut h = harness_of(w, ht);
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.run_steps(3);
        let side = h.state().sidebar_rect;
        let fit = fit_spline_rect(&h);
        let live = live_preview(&h);
        assert!((fit.right() - live.right()).abs() < 0.5, "one right edge at {w}: {fit:?} {live:?}");
        let form = side.with_min_y(side.top() + crate::theme::size::BAR_HEIGHT).with_max_y(live.top() - 30.0);
        // (Sweep icons stand in the trailing slot, right of that edge.)
        let right = [Role::ComboBox, Role::TextInput, Role::Button, Role::RadioButton]
            .into_iter()
            .flat_map(|role| h.query_all_by_role(role).map(|n| n.rect()).collect::<Vec<_>>())
            .filter(|r| form.contains(r.center()) && r.right() <= live.right() + 0.5)
            .map(|r| r.right())
            .fold(0.0, f32::max);
        assert!((right - live.right()).abs() < 0.5, "the form's controls end at {right}, Live preview at {} at {w}", live.right());
    }
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let side = h.state().sidebar_rect;
    let fit = fit_spline_rect(&h);
    let live = live_preview(&h);
    assert!(side.contains_rect(fit) && side.contains_rect(live));
    assert!((fit.top() - live.bottom() - crate::theme::size::LABEL_GAP).abs() <= crate::theme::size::LABEL_GAP, "{live:?} right above {fit:?}");
    assert!((fit.right() - live.right()).abs() < 0.5, "one right edge: {fit:?} {live:?}");
    // Nothing that takes a click below it in the column.
    let below = [Role::Button, Role::ComboBox, Role::CheckBox, Role::TextInput]
        .into_iter()
        .flat_map(|role| h.query_all_by_role(role).map(|n| n.rect()).collect::<Vec<_>>())
        .filter(|r| side.contains(r.center()) && r.top() > fit.top())
        .count();
    assert_eq!(below, 0, "Fit spline is the last control");
    // The readouts and exports left the column: Export is the sheet's icon.
    assert!(h.query_by_label("Save .dat").is_none());
    let export = h.get_by_label("Export").rect();
    assert!(h.state().regions.title.contains(export.center()));
}

/// Every control of the settings column starts on the control column's
/// left edge, and every field, sweep pair, choice, continuity matrix and
/// dropdown ends on its right edge, at the column's least width and at its
/// widest; checkboxes start there and the junction chain stays inside.
/// Only sweep icons stand in the trailing slot.
#[test]
fn every_settings_control_ends_on_one_right_edge() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};
    // Tall enough for the whole column, none of it scrolled away.
    let mut h = harness_of(1500.0, 1400.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    for wide in [false, true] {
        if wide {
            let edge = h.state().sidebar_rect.right();
            drag(&mut h, egui::pos2(edge, 600.0), egui::pos2(edge + 200.0, 600.0));
            h.run_steps(3);
        }
        let width = h.state().sidebar_rect.width();
        let least = crate::theme::SettingsGrid::of(&h.ctx).sidebar_min();
        assert_eq!(width, if wide { crate::theme::size::SIDEBAR_MAX_WIDTH } else { least });
        for setup in ["sweeps", "search"] {
            {
                let s = &mut h.state_mut().settings;
                s.stop_sweeps();
                s.tolerance_goal = setup == "search";
                s.auto_tolerance = false;
                s.knot_placement = spline_airfoil_designer::bspline_varpro::KnotPlacement::Free;
                if setup == "sweeps" {
                    s.degree.toggle(true);
                    s.smoothing.toggle(true);
                }
            }
            h.run_steps(3);
            let side = h.state().sidebar_rect;
            let rows = h.state().settings_rows.clone();
            let labels: Vec<&str> = rows.iter().map(|(l, _)| l.as_str()).collect();
            assert!(labels.contains(&"Continuity") && labels.contains(&"Per junction") && labels.contains(&"Live preview"), "{labels:?}");
            // A number field's text ends where the step strip inside its
            // frame begins: the field is both.
            let whole = |role: Role, r: egui::Rect| if role == Role::TextInput { r.with_max_x(r.right() + crate::theme::size::STEP_STRIP) } else { r };
            let nodes: Vec<(Role, String, egui::Rect)> = [Role::Button, Role::TextInput, Role::ComboBox, Role::CheckBox]
                .into_iter()
                .flat_map(|role| h.query_all_by_role(role).map(|n| (role, n.accesskit_node().label().unwrap_or_default(), whole(role, n.rect()))).collect::<Vec<_>>())
                .filter(|(_, _, r)| side.contains(r.center()))
                .collect();
            for (label, row) in &rows {
                let at = format!("{label:?} ({setup}) at {width}");
                let inside: Vec<&(Role, String, egui::Rect)> =
                    nodes.iter().filter(|(_, _, r)| row.control.y_range().contains(r.center().y) && r.center().x > row.control.left() - 1.0).collect();
                let (slot, control): (Vec<_>, Vec<_>) = inside.into_iter().partition(|(_, _, r)| r.center().x > row.control.right());
                for (_, name, r) in &slot {
                    assert!(row.slot.contains(r.center()) && name.starts_with("Sweep a range"), "{name:?} in the slot of {at}: {r:?}");
                }
                assert!(!control.is_empty(), "no control in {at}");
                for (_, name, r) in &control {
                    assert!(r.left() >= row.control.left() - 0.5 && r.right() <= row.control.right() + 0.5, "{name:?} leaves the control column of {at}: {r:?} {:?}", row.control);
                }
                // The chain's chips stand between its section lines, which
                // span the column.
                if label == "Per junction" {
                    continue;
                }
                let left = control.iter().map(|(_, _, r)| r.left()).fold(f32::INFINITY, f32::min);
                assert!((left - row.control.left()).abs() < 0.5, "{at} starts at {left}, not {}", row.control.left());
                if control.iter().any(|(role, _, _)| *role != Role::CheckBox) {
                    let right = control.iter().map(|(_, _, r)| r.right()).fold(0.0, f32::max);
                    assert!((right - row.control.right()).abs() < 0.5, "{at} ends at {right}, not {}", row.control.right());
                }
            }
            // One right edge for the whole column.
            let rights: Vec<f32> = rows.iter().map(|(_, r)| r.control.right()).collect();
            assert!(rights.iter().all(|r| (r - rights[0]).abs() < 0.5), "{rights:?}");
        }
    }
}

/// The settings column in its states, for screenshots to put beside the
/// design's mockups: each goal, each optimizer, free knots, a sweep of the
/// degree, a column differing from the shown run, a running search with
/// its busy Cancel, a missed tolerance, and the column folded to its rail,
/// at 1500 x 950 light and dark, 1366 x 768 and 911 x 512.
#[test]
fn the_settings_column_in_its_states() {
    use egui_kittest::kittest::Queryable;
    for (w, ht, dark) in [(1500.0, 950.0, false), (1500.0, 950.0, true), (1366.0, 768.0, false), (911.0, 512.0, false)] {
        let size = format!("{}_{}_{}", if dark { "dark" } else { "light" }, w, ht);
        let mut h = harness_of(w, ht);
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.run_steps(3);
        assert!(h.query_by_label("Fit spline").is_some());
        shot(&mut h, &format!("column_{size}_empty"));
        h.state_mut().new_naca_airfoil("2412", 81, true);
        h.run_steps(3);
        shot(&mut h, &format!("column_{size}_fixed_count"));
        h.state_mut().on_fit();
        finish(&mut h);
        h.state_mut().settings.degree.value.set(4);
        h.state_mut().settings.smoothing.value = 0.01;
        h.run_steps(3);
        assert!(h.query_by_label("Differs from run 1 in degree and smoothing").is_some(), "the state line");
        shot(&mut h, &format!("column_{size}_differs"));
        h.state_mut().settings.degree.value.set(5);
        h.state_mut().settings.smoothing.value = 5e-12;
        h.state_mut().settings.tolerance_goal = true;
        h.run_steps(3);
        shot(&mut h, &format!("column_{size}_tolerance"));
        h.state_mut().settings.optimizer = spline_airfoil_designer::models::OptimizerType::DirectLsq;
        h.run_steps(3);
        shot(&mut h, &format!("column_{size}_direct_lsq"));
        {
            let s = &mut h.state_mut().settings;
            s.optimizer = spline_airfoil_designer::models::OptimizerType::VarPro;
            s.tolerance_goal = false;
            s.knot_placement = spline_airfoil_designer::bspline_varpro::KnotPlacement::Free;
            s.set_junction(0, Some("G2"));
        }
        h.run_steps(3);
        shot(&mut h, &format!("column_{size}_free_knots"));
        {
            let s = &mut h.state_mut().settings;
            s.knot_placement = spline_airfoil_designer::bspline_varpro::KnotPlacement::Uniform;
            s.per_junction.clear();
            s.degree.toggle(true);
        }
        h.run_steps(3);
        assert!(h.query_by_label_contains(" fits: 2 × 10 control points, degree 5 to ").is_some(), "the plan line of the sweep");
        // The fields sweep the degree: they differ from the run in it.
        assert!(h.query_by_label("Differs from run 1 in degree").is_some(), "a sweep differs from the run");
        shot(&mut h, &format!("column_{size}_degree_sweep"));
        h.state_mut().settings.stop_sweeps();
        // Goal, Curve and Solver closed: their heads say their values.
        let head = |h: &Harness<'static, App>, title: &str| rects_of(h, title).into_iter().find(|r| h.state().sidebar_rect.contains(r.center())).unwrap();
        for section in ["Goal", "Curve", "Solver"] {
            let r = head(&h, section);
            click_at(&mut h, r.center().x, r.center().y);
        }
        h.run_steps(2);
        assert!(!h.state().store.bool("settings/open/Curve", true));
        shot(&mut h, &format!("column_{size}_closed"));
        for section in ["Goal", "Curve", "Solver"] {
            h.state_mut().store.set_bool(&format!("settings/open/{section}"), true);
        }
        // A tolerance search running: Cancel in Fit spline's place.
        {
            let s = &mut h.state_mut().settings;
            s.tolerance_goal = true;
            s.auto_tolerance = false;
            s.tolerance = 1e-5;
            s.control_points.value.set(12);
        }
        h.run_steps(2);
        h.state_mut().on_fit();
        let mut seen = false;
        for _ in 0..3000 {
            h.step();
            if !h.state().fitting() {
                break;
            }
            if !seen && h.state().running.is_some() && h.query_by_label("Cancel").is_some() {
                seen = true;
                h.run_steps(1);
                shot(&mut h, &format!("column_{size}_running"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(seen, "Cancel stood in Fit spline's place");
        h.run_steps(3);
        // A search that misses its tolerance.
        h.state_mut().new_naca_airfoil("2412", 12, true);
        h.state_mut().settings.tolerance = 1e-9;
        h.state_mut().settings.control_points.value.set(6);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
        shot(&mut h, &format!("column_{size}_missed"));
        h.state_mut().set_sidebar_visible(false);
        h.run_steps(3);
        shot(&mut h, &format!("column_{size}_rail"));
    }
}

/// After a tolerance search the fields hold the search's settings, and the
/// state line compares them with the search the shown run belongs to,
/// whichever row is selected: "Same as search 1", no ticks.
#[test]
fn the_state_line_compares_with_the_search_shown() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = true;
        s.auto_tolerance = false;
        s.tolerance = 1e-4;
        s.control_points.value.set(6);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let shown = h.state().projects.shown().cloned().expect("the search shows the fit it ended on");
    assert_eq!(shown.search, Some(1));
    assert!(h.state().projects.selected.is_empty() || h.state().projects.selected.contains(&Row::Search(1)));
    assert!(h.query_by_label("Same as search 1").is_some(), "the state line after a search");
    // A field changed: the tick names the search.
    h.state_mut().settings.tolerance = 2e-4;
    h.run_steps(2);
    assert!(h.query_by_label("Differs from search 1 in max deviation").is_some());
}

/// Load settings gives the run's per-junction continuity as it was, also
/// an entry equal to the Continuity the fields had before.
#[test]
fn load_settings_keeps_the_runs_junctions() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().settings.sections.value.set(3);
    h.run_steps(2);
    h.state_mut().settings.set_junction(1, Some("G2"));
    h.run_steps(2);
    assert_eq!(h.state().settings.per_junction, "G3, G2");
    h.state_mut().on_fit();
    finish(&mut h);
    let number = h.state().projects.shown().unwrap().number;
    h.state_mut().settings.continuity = 2;
    h.run_steps(2);
    h.state_mut().settings.sections.value.set(2);
    h.run_steps(2);
    h.state_mut().load_settings(Row::Run(number));
    h.run_steps(2);
    let s = &h.state().settings;
    assert_eq!((s.per_junction.as_str(), s.continuity_spec().as_str(), s.sections.value.value), ("G3, G2", "G3", 3));
    assert!(h.query_by_label(&format!("Same as run {number}")).is_some());
}

/// Saves the settings column's head row and state line when
/// `SPLINE_AIRFOIL_DESIGNER_SHOTS` names a folder.
fn head_shot(h: &mut Harness<'static, App>, name: &str) {
    if let Some(dir) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_SHOTS") {
        let image = h.render().expect("the window renders");
        let ppp = h.ctx.pixels_per_point();
        let side = h.state().sidebar_rect;
        let height = crate::theme::size::BAR_HEIGHT + 64.0;
        let px = |v: f32| (v * ppp).round() as u32;
        let head = image::imageops::crop_imm(&image, px(side.left()), px(side.top()), px(side.width()), px(height)).to_image();
        std::fs::create_dir_all(&dir).unwrap();
        head.save(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
}

/// Restore default settings, an icon just left of Load settings in the
/// settings head and an item of the Fit menu, sets every fit setting to
/// the value the window starts with (a sweep turned off, Auto checked
/// again) as one undo step; it dims where the fields hold the defaults and
/// while a fit runs, each with its reason. The head row keeps its order at
/// the column's least width: the name, then the two icons ending on the
/// control column's edge, the hide chevron in the slot.
#[test]
fn restore_default_settings_sets_every_field_back() {
    use egui_kittest::kittest::{NodeT, Queryable};
    use spline_airfoil_designer::bspline_varpro::KnotPlacement;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    // What the fields show: a sweep turned off keeps its last range for
    // the session (Logbook 7.1), which no field shows.
    let shown = |s: &crate::settings::Settings| {
        let mut s = s.clone();
        s.stop_sweeps();
        (s.degree.last_end, s.control_points.last_end, s.sections.last_end, s.smoothing.last_range) = (None, None, None, None);
        let fresh = crate::settings::Settings::default();
        (s.degree.end.value, s.control_points.end.value, s.sections.end.value) = (fresh.degree.end.value, fresh.control_points.end.value, fresh.sections.end.value);
        (s.smoothing.end, s.smoothing.step) = (fresh.smoothing.end, fresh.smoothing.step);
        s.values()
    };
    let defaults = shown(&h.state().settings);
    let derived = h.state().settings.tolerance;
    let disabled = |h: &Harness<'static, App>| h.get_by_label("Restore default settings").accesskit_node().is_disabled();
    // At the defaults it dims and says why.
    assert_eq!(h.state().restore_defaults_why_not(), Some(crate::app::AT_DEFAULTS));
    assert!(disabled(&h));
    h.get_by_label("Restore default settings").hover();
    h.run_steps(40);
    assert!(h.query_by_label(crate::app::AT_DEFAULTS).is_some(), "the reason in its tooltip");
    head_shot(&mut h, "restore_defaults_disabled_tooltip");
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(900.0, 500.0)));
    h.run_steps(3);
    head_shot(&mut h, "restore_defaults_disabled");

    // The head row at the column's least width.
    let least = crate::theme::SettingsGrid::of(&h.ctx).sidebar_min();
    assert_eq!(h.state().sidebar_rect.width(), least);
    let rect = |h: &Harness<'static, App>, label: &str| rects_of(h, label).into_iter().find(|r| h.state().sidebar_rect.contains(r.center())).unwrap_or_else(|| panic!("no {label:?}"));
    let (restore, load, hide) = (rect(&h, "Restore default settings"), rect(&h, "Load settings"), rect(&h, "Hide the sidebar"));
    let control = settings_control(&h, "Degree");
    assert!((load.right() - control.right()).abs() < 0.5, "Load settings ends on the control column's edge: {load:?} {control:?}");
    assert!(restore.right() < load.left() && (restore.size() - load.size()).length() < 0.5, "{restore:?} {load:?}");
    assert!((restore.center().y - load.center().y).abs() < 0.5 && hide.left() > load.right());
    let name = h.ctx.fonts_mut(|f| f.layout_no_wrap("Fit settings".into(), crate::fonts::bold_id(crate::theme::typeface::BASE), egui::Color32::WHITE).size().x);
    let name_right = h.state().sidebar_rect.left() + crate::theme::size::INSET + name;
    assert!(restore.left() > name_right + crate::theme::size::LABEL_GAP, "the name is not overlapped: {name_right} {restore:?}");

    // Several fields changed: a tolerance search with a typed tolerance,
    // a sweep, the curve and the solver.
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = true;
        s.auto_tolerance = false;
        s.tolerance = 3e-6;
        s.tolerance_metric = ToleranceMetric::RmsDeviation;
    }
    h.run_steps(2);
    {
        let s = &mut h.state_mut().settings;
        s.degree.value.set(4);
        s.sections.value.set(3);
        s.continuity = 2;
        s.corners = false;
        s.knot_placement = KnotPlacement::Free;
        s.optimize_junctions = true;
        s.smoothing.value = 1e-9;
        s.smoothing.toggle(true);
    }
    h.run_steps(2);
    let changed = h.state().settings.values();
    assert_ne!(shown(&h.state().settings), defaults);
    assert!(h.state().settings.sweeping());
    assert_eq!(h.state().restore_defaults_why_not(), None);
    assert!(!disabled(&h));
    h.get_by_label("Restore default settings").hover();
    h.run_steps(40);
    assert!(h.query_by_label(crate::app::RESTORE_DEFAULTS_TIP).is_some(), "what it does in its tooltip");
    head_shot(&mut h, "restore_defaults_enabled_tooltip");
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(900.0, 500.0)));
    h.run_steps(3);
    head_shot(&mut h, "restore_defaults_enabled");

    // The icon restores every field, Auto's tolerance derived again.
    h.get_by_label("Restore default settings").click();
    h.run_steps(2);
    assert_eq!(shown(&h.state().settings), defaults);
    assert!(!h.state().settings.sweeping() && h.state().settings.auto_tolerance);
    assert_eq!(h.state().settings.tolerance, derived);
    assert_eq!(h.state().status, "Restored the default settings.");
    assert!(disabled(&h), "it has nothing more to do");

    // Ctrl+Z brings the changed values back in one step.
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().settings.values(), changed);

    // Its access key R is free in the Fit menu and in its Live preview
    // submenu: Alt+I, P, D still chooses Detailed while restoring is
    // available, and restores nothing.
    h.state_mut().live_mode = crate::job::LiveMode::Minimal;
    h.run_steps(2);
    key(&mut h, egui::Key::I, egui::Modifiers::ALT);
    h.run_steps(2);
    key(&mut h, egui::Key::P, egui::Modifiers::NONE);
    h.run_steps(3);
    key(&mut h, egui::Key::D, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(h.state().live_mode, crate::job::LiveMode::Detailed);
    assert_eq!(h.state().settings.values(), changed, "the submenu's D restores nothing");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);

    // Fit > Restore default settings does the same.
    key(&mut h, egui::Key::I, egui::Modifiers::ALT);
    h.run_steps(2);
    assert!(h.query_all_by_label("Restore default settings").any(|n| !n.accesskit_node().is_disabled()), "the Fit menu's item is available");
    key(&mut h, egui::Key::R, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(shown(&h.state().settings), defaults);
    assert!(!h.state().settings.sweeping() && h.state().settings.tolerance == derived);
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().settings.values(), changed);

    // While a fit runs, neither is available, with the busy reason.
    {
        let s = &mut h.state_mut().settings;
        s.stop_sweeps();
        s.tolerance = 1e-12;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    h.run_steps(3);
    assert!(h.state().fitting());
    assert_eq!(h.state().restore_defaults_why_not(), Some(crate::app::BUSY));
    assert!(disabled(&h));
    h.get_by_label("Restore default settings").hover();
    h.run_steps(40);
    assert!(h.query_by_label(crate::app::BUSY).is_some(), "the busy reason in its tooltip");
    let fitted = h.state().settings.values();
    h.state_mut().restore_default_settings();
    assert_eq!(h.state().settings.values(), fitted, "nothing restored while fitting");
    key(&mut h, egui::Key::I, egui::Modifiers::ALT);
    h.run_steps(2);
    assert!(h.state().fitting());
    assert!(h.query_all_by_label("Restore default settings").all(|n| n.accesskit_node().is_disabled()));
    h.state_mut().cancel_now();
    finish(&mut h);
}

/// A junction popover closes when a fit starts: nothing in the settings
/// column is edited while a fit runs.
#[test]
fn the_junction_popover_closes_while_fitting() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = true;
        s.auto_tolerance = false;
        s.tolerance = 1e-12;
    }
    h.run_steps(3);
    h.get_by_label("Junction at the nose").click();
    h.run_steps(2);
    assert!(h.query_by_label("Same as Continuity (G3)").is_some(), "the popover is open");
    h.state_mut().on_fit();
    h.run_steps(3);
    assert!(h.state().fitting());
    assert!(h.query_by_label("Same as Continuity (G3)").is_none(), "the popover closed");
    h.state_mut().cancel_now();
    finish(&mut h);
    assert_eq!(h.state().settings.per_junction, "");
    // It stays closed after the fit.
    h.run_steps(2);
    assert!(h.query_by_label("Same as Continuity (G3)").is_none());
}

/// A junction on a corner of the data, with Corners checked, shows the G0
/// the fit gives it, in pencil, saying why; unchecked, its own continuity.
#[test]
fn a_junction_on_a_corner_shows_g0() {
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut h = harness();
    // A wedge: straight sides meeting at a point.
    let xs: Vec<f64> = (0..=200).map(|i| 1.0 - i as f64 * 0.005).collect();
    let half = |x: f64| 0.1 * x.min(1.0 - x) + 0.02 * x;
    let upper = xs.iter().map(|&x| format!("{x} {}\n", half(x)));
    let lower = xs.iter().rev().skip(1).map(|&x| format!("{x} {}\n", -half(x)));
    h.state_mut().paste_text(&format!("wedge\n{}", upper.chain(lower).collect::<String>()));
    load_offered(&mut h);
    assert!(h.state().settings.corners);
    let tip = |h: &Harness<'static, App>| h.get_by_label("Junction at the nose").accesskit_node().description().unwrap_or_default().to_string();
    assert!(tip(&h).starts_with("Junction at the nose: G0, on a corner of the data (Corners)"), "{}", tip(&h));
    shot(&mut h, "corner_chip");
    h.state_mut().settings.corners = false;
    h.run_steps(3);
    assert_eq!(tip(&h), "Junction at the nose: G3, as Continuity");
}

/// A chain of thousands of junctions (no airfoil, so the section count has
/// no bound) draws as quickly as one of a few: only the chips that fit are
/// laid out.
#[test]
fn a_long_junction_chain_draws_quickly() {
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().settings.sections.value.set(20000);
    h.run_steps(3);
    assert_eq!(h.state().settings.sections.value.value, 20000);
    let mut fastest = f64::INFINITY;
    for _ in 0..3 {
        let start = std::time::Instant::now();
        h.step();
        fastest = fastest.min(start.elapsed().as_secs_f64());
    }
    assert!(fastest < 0.1, "a frame took {fastest} s");
}

/// A segmented choice and the continuity matrix are one Tab stop each,
/// with the ring around the whole; the arrows move the choice (the matrix
/// in two dimensions).
#[test]
fn choices_move_with_the_arrows() {
    let p = crate::theme::Palette::new(true, 0);
    let matrix = egui::Id::unique("matrix");
    let mut h = Harness::new_ui_state(
        move |ui, state: &mut ((usize, bool), bool)| {
            if let Some(picked) = crate::widgets::continuity_matrix(ui, &p, matrix, state.0, [true, true], 200.0, &|_, _| String::new()) {
                state.0 = picked;
            }
            crate::widgets::segmented(ui, &p, &mut state.1, &[(false, "Fixed count", ""), (true, "Tolerance", "")], 200.0);
        },
        ((3, true), false),
    );
    h.run();
    let press = |h: &mut Harness<'_, ((usize, bool), bool)>, key: egui::Key| {
        h.key_press(key);
        h.run();
    };
    press(&mut h, egui::Key::Tab);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(matrix.with("group")), "the matrix is the first stop");
    press(&mut h, egui::Key::ArrowLeft);
    press(&mut h, egui::Key::ArrowDown);
    assert_eq!(h.state().0, (2, false));
    press(&mut h, egui::Key::ArrowDown);
    press(&mut h, egui::Key::ArrowRight);
    press(&mut h, egui::Key::ArrowRight);
    assert_eq!(h.state().0, (3, false), "no cell past the last");
    press(&mut h, egui::Key::Tab);
    press(&mut h, egui::Key::ArrowRight);
    assert_eq!(h.state(), &((3, false), true), "the segmented choice is the next stop");
    press(&mut h, egui::Key::Tab);
    assert_eq!(h.state(), &((3, false), true));
}

/// Every control shows the keys as a field does: a 1-point border of its
/// own that it does not show without them, in the edge grey (in ink where
/// its border is the edge grey already), on its edge and inside it; a chip
/// whose border is ink already (it overrides Continuity) is raised as under
/// the pointer. A part that takes the keys of its own (a number field's
/// chevron, the × of a clearable field or a token) shows its own border.
/// No ring is drawn, and nothing beside the control changes.
#[test]
fn every_control_shows_the_keys_as_a_field_does() {
    use crate::theme::Glyph;
    use crate::widgets as w;
    let p = crate::theme::Palette::new(false, 0);
    let (edge, ink, raised) = (p.edge, p.ink, p.raised);
    let mut h = Harness::builder().with_size([400.0, 1200.0]).with_accessibility_check(false).with_theme(egui::Theme::Light).with_context_setup(|ctx| {
        crate::fonts::install(ctx);
        crate::theme::install(ctx, 0);
    }).build_ui_state(
        move |ui, state: &mut (bool, bool, usize, i32, String)| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            // The caption tabs stand in a bar row of their own.
            ui.allocate_ui_with_layout(egui::vec2(300.0, crate::theme::size::BAR_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(crate::theme::size::INSET);
                let mut tab = 0;
                w::caption_tabs(ui, &p, &mut tab, &["Report", "Points"]);
            });
            w::split_primary_button(ui, &p, "Fit spline", "Ctrl+Enter", 200.0, true, "More", true, w::MenuPlace::below(0.0), |_, _| {});
            w::busy_button(ui, &p, 200.0, "2 of 4", Some(0.5), false);
            w::push_button(ui, &p, true, "Reset");
            w::key_button(ui, &p, "Open airfoil", "Ctrl+O", 200.0);
            w::checkbox(ui, &p, &mut state.0, "Unchecked");
            w::checkbox(ui, &p, &mut state.1, "Checked");
            w::segmented(ui, &p, &mut state.2, &[(0, "One", ""), (1, "Two", "")], 200.0);
            let matrix = egui::Id::unique("matrix");
            w::continuity_matrix(ui, &p, matrix, (2, true), [true, true], 200.0, &|_, _| String::new());
            w::icon_button(ui, &p, Glyph::Sweep, false, "Sweep");
            w::flat_icon_button(ui, &p, Glyph::Copy, "Flat");
            w::named_icon_button(ui, &p, Glyph::Copy, true, "Named", "Named");
            w::copy_button(ui, &p, true, "Copy");
            w::named_icon_toggle(ui, &p, Glyph::Filter, false, "Invert", "Invert");
            w::token(ui, &p, "deviation", false, "");
            w::legend_toggle(ui, &p, "Curve", true, true, "", w::control_radius(), |_, _, _| {});
            w::legend_arrow(ui, &p, true, false, "Curve options", w::control_radius(), |_| true);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(60.0, 26.0), egui::Sense::hover());
            w::chip(ui, &p, rect, egui::Id::unique("chip"), "G2", Default::default(), "Chip", "");
            let (rect, _) = ui.allocate_exact_size(egui::vec2(60.0, 26.0), egui::Sense::hover());
            w::chip(ui, &p, rect, egui::Id::unique("chip2"), "G3", w::ChipLook { overridden: true, derived: false }, "Overridden", "");
            let (rect, _) = ui.allocate_exact_size(egui::vec2(300.0, 30.0), egui::Sense::hover());
            let mut open = true;
            w::section_head(ui, &p, rect, "Knots", &mut open, 120.0, ("", ""));
            w::named_combo(ui, &p, "combo", "Combo", &mut state.2, &["One", "Two"], 120.0, "");
            w::text_field(ui, &p, "text", &mut state.4, 120.0, "", 0);
            let mut count = 3;
            w::int_field(ui, &p, "count", &mut count, (1, 9), w::Field::new(120.0, ""), w::IntOptions { suffix: "", zero: None, step: 1 });
            let mut words = "words".to_string();
            w::clearable_field(ui, &p, "words", &mut words, 120.0, "");
            w::token(ui, &p, "removable", true, "");
            w::temperature_slider(ui, &p, &mut state.3, 200.0);
        },
        (false, true, 0, 0, String::new()),
    );
    h.run();
    let strokes = |h: &Harness<'_, (bool, bool, usize, i32, String)>| {
        fn walk(shape: &egui::Shape, out: &mut Vec<(egui::Rect, f32, egui::Color32)>) {
            match shape {
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
                egui::Shape::Rect(r) if r.stroke.width > 0.0 => out.push((r.rect, r.stroke.width, r.stroke.color)),
                // A fill, as a stroke of no width.
                egui::Shape::Rect(r) if r.fill.a() > 0 => out.push((r.rect, 0.0, r.fill)),
                egui::Shape::Circle(c) if c.stroke.width > 0.0 => {
                    out.push((egui::Rect::from_center_size(c.center, egui::Vec2::splat(2.0 * c.radius)), c.stroke.width, c.stroke.color))
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        h.output().shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    };
    let before = strokes(&h);
    let mut seen = Vec::new();
    for _ in 0..40 {
        h.key_press(egui::Key::Tab);
        h.run();
        let Some(id) = h.ctx.memory(|m| m.focused()) else { break };
        if seen.contains(&id) {
            break;
        }
        seen.push(id);
        let at = h.ctx.read_response(id).unwrap().rect;
        let now = strokes(&h);
        let thick: Vec<_> = now.iter().filter(|s| s.1 >= crate::theme::Line::Thick.width()).collect();
        assert!(thick.is_empty(), "a ring at {at:?}: {thick:?}");
        let on = |r: egui::Rect| at.expand(0.5).contains_rect(r) || (r.expand(0.5).contains_rect(at) && r.height() <= crate::theme::size::CONTROL_HEIGHT + 0.5);
        let shown: Vec<_> = now.iter().filter(|s| !before.contains(s)).collect();
        let border = shown.iter().any(|(r, width, color)| *width == 1.0 && (*color == edge || *color == ink) && on(*r));
        let raised = shown.iter().any(|(r, width, color)| *width == 0.0 && *color == raised && on(*r))
            && before.iter().any(|(r, width, color)| *width == 1.5 && *color == ink && on(*r));
        assert!(border || raised, "the control at {at:?} shows no border of its own with the keys: {shown:?}");
        assert!(shown.iter().all(|(r, ..)| on(*r)), "the control at {at:?} draws beside itself: {shown:?}");
    }
    // 24 controls, and the parts that are Tab stops of their own: the split
    // button's chevron, a number field's two chevrons, a clearable field's
    // × and a token's ×.
    assert_eq!(seen.len(), 32, "every control and part is a Tab stop");
}

/// The rule between the sheet and the log is dragged: the log follows the
/// pointer and keeps its height for the next session; a double-click puts
/// the default back. Hidden, the log gives the sheet the whole body and the
/// status line has the button that shows it again.
#[test]
fn the_rule_between_sheet_and_log_is_dragged() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let rule = h.state().regions.rule.unwrap();
    let log = h.state().regions.log.unwrap().height();
    assert_eq!((rule.height(), log), (1.0, 424.0));
    let x = rule.center().x;
    drag(&mut h, egui::pos2(x, rule.center().y), egui::pos2(x, rule.center().y - 100.0));
    h.run_steps(2);
    let dragged = h.state().regions.log.unwrap().height();
    assert!((dragged - (log + 100.0)).abs() <= 1.0, "{dragged}");
    assert!((h.state().store.float("panels/log_height", 0.0) as f32 - dragged).abs() <= 1.0);
    shot(&mut h, "f_rule_dragged");
    let rule = h.state().regions.rule.unwrap();
    double_click_at(&mut h, x, rule.center().y);
    h.run_steps(3);
    assert_eq!(h.state().regions.log.unwrap().height(), log, "the default again");
    // Dragged down past the window's edge, the log keeps its least height,
    // and that is what is remembered.
    let rule = h.state().regions.rule.unwrap();
    drag(&mut h, egui::pos2(x, rule.center().y), egui::pos2(x, 2000.0));
    h.run_steps(2);
    let least = crate::theme::size::LOG_FIXED + crate::theme::size::ROW_HEIGHT;
    assert_eq!(h.state().regions.log.unwrap().height(), least);
    assert_eq!(h.state().store.float("panels/log_height", 0.0) as f32, least, "kept as the least, not past the window");
    let rule = h.state().regions.rule.unwrap();
    double_click_at(&mut h, x, rule.center().y);
    h.run_steps(3);
    // Dragged up past the sheet's minimum, the sheet folds to its title row.
    let rule = h.state().regions.rule.unwrap();
    drag(&mut h, egui::pos2(x, rule.center().y), egui::pos2(x, 60.0));
    h.run_steps(2);
    assert_eq!(h.state().regions.sheet.height(), 30.0);
    let y = h.state().regions.rule.unwrap().center().y;
    double_click_at(&mut h, x, y);
    h.run_steps(3);
    // Hidden and shown again.
    h.get_by_label("Hide the project explorer").click();
    h.run_steps(2);
    assert!(h.state().regions.log.is_none() && h.state().regions.sheet.height() == h.state().regions.body.height());
    h.get_by_label("Show the project explorer").click();
    h.run_steps(2);
    assert_eq!(h.state().regions.log.unwrap().height(), log);
}

/// A report column dragged wide narrows in a smaller window before it
/// folds: it folds only where the default width does not fit either.
#[test]
fn a_wide_report_column_narrows_before_it_folds() {
    let mut h = harness_of(1500.0, 950.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().report_width = Some(480.0);
    h.run_steps(3);
    assert_eq!(h.state().regions.report.map(|c| c.width()), Some(480.0));
    // 1366: a sheet of 1024 leaves 384 beside a profile of 640.
    h.set_size(egui::vec2(1366.0, 768.0));
    h.run_steps(3);
    let r = h.state().regions;
    assert_eq!(r.report.map(|c| c.width()), Some(r.sheet.width() - 640.0));
    assert_eq!(r.profile.width(), 640.0);
    // Below 1262 it folds, as the default would.
    h.set_size(egui::vec2(1261.0, 768.0));
    h.run_steps(3);
    assert!(h.state().regions.report.is_none());
    // A column narrowed to 240 shows where 240 leaves the profile 640.
    h.state_mut().report_width = Some(240.0);
    h.run_steps(3);
    assert_eq!(h.state().regions.report.map(|c| c.width()), Some(240.0));
}

/// The folded title row keeps its tabs whole and clear of the Export icon,
/// whatever the airfoil is called: the run drops first, then the verdict
/// keeps its lamp and first word, then the name is cut short (section 7.2).
#[test]
fn the_folded_title_row_drops_by_priority() {
    use egui_kittest::kittest::Queryable;
    for (w, ht) in [(911.0, 512.0), (880.0, 420.0)] {
        let mut h = harness_of(w, ht);
        // Few points: the search ends on as many control points as they
        // allow, and misses its tolerance.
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
        h.state_mut().airfoil.as_mut().unwrap().filename = "naca4415_modified_smoothed_v2_final_for_the_wind_tunnel".into();
        h.run_steps(4);
        assert_eq!(h.state().verdict().and_then(|v| v.lamp), Some(crate::theme::Glyph::LampMissed));
        let r = h.state().regions;
        assert!(r.report.is_none(), "folded at {w}");
        let export = h.get_by_label("Export").rect();
        for tab in crate::sheet::SHEET_TABS {
            let t = rects_of(&h, tab).into_iter().find(|t| (t.center().y - r.title.center().y).abs() < 15.0).unwrap_or_else(|| panic!("{tab} at {w}"));
            assert!(r.title.contains_rect(t), "{tab} {t:?} in the title row {:?} at {w}", r.title);
            assert!(t.right() <= export.left(), "{tab} {t:?} clear of Export {export:?} at {w}");
        }
        // The verdict keeps at least its lamp and first word; the run made room.
        assert!(h.query_by_label("Missed").is_some() || h.query_by_label_contains("Missed 1e-09").is_some(), "at {w}");
        assert!(h.query_by_label_contains("of search 1").is_none(), "the run dropped first at {w}");
        shot(&mut h, &format!("f_title_drops_{w}"));
        // Its tabs work: Points shows the tables.
        let points = rects_of(&h, "Points").into_iter().find(|t| r.title.contains_rect(*t)).unwrap();
        click_at(&mut h, points.center().x, points.center().y);
        h.run_steps(2);
        assert_eq!(h.state().sheet_tab, 2);
    }
}

/// Where the toggles' names do not all fit, every toggle of the legend
/// strip shows its swatch alone (never a mix, never a second row), so the
/// strip never scrolls: down to the minimum window every toggle and every
/// arrow stands in it, named for a screen reader and in its tooltip, and
/// the Deviation popover opens; the trace's chevron stands after the last
/// arrow. Where they fit (1366), every name shows.
#[test]
fn every_toggle_of_a_narrow_legend_strip_is_reachable() {
    let names = ["Curve", "Control polygon", "Knots", "Curvature comb", "Curvature points", "Deviation"];
    let arrows = ["Curve settings", "Curvature comb settings", "Deviation settings"];
    for (w, ht, swatches_only) in [(1366.0, 768.0, false), (911.0, 512.0, true), (880.0, 420.0, true)] {
        let mut h = harness_of(w, ht);
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.run_steps(3);
        let strip = h.state().regions.legend;
        let mut rects = Vec::new();
        for name in names.iter().chain(&arrows) {
            let r = rects_of(&h, name).into_iter().find(|r| strip.contains(r.center()));
            let r = r.unwrap_or_else(|| panic!("{name} in the strip at {w}"));
            assert!(strip.contains_rect(r), "{name}: {r:?} in {strip:?} at {w}");
            rects.push(r);
        }
        // All names or none: a swatch alone is 32 wide.
        let toggles = &rects[..names.len()];
        let alone = toggles.iter().filter(|r| r.width() <= 33.0).count();
        assert_eq!(alone, if swatches_only { names.len() } else { 0 }, "at {w}: {toggles:?}");
        for pair in toggles.windows(2) {
            assert!(pair[1].left() > pair[0].right() && pair[1].top() == pair[0].top(), "one row at {w}");
        }
        // The trace's chevron at the right end, after the last arrow.
        let chevron = rects_of(&h, crate::sheet::HIDE_TRACE).into_iter().find(|r| strip.contains(r.center()));
        let chevron = chevron.unwrap_or_else(|| panic!("the trace's chevron in the strip at {w}"));
        assert!(strip.contains_rect(chevron) && chevron.left() > rects[names.len() + 2].right(), "{chevron:?} at {w}");
        let at = rects[names.len() + 2];
        click_at(&mut h, at.center().x, at.center().y);
        h.run_steps(3);
        assert!(crate::dialogs::settings_open(&h.ctx, "deviation_settings"), "the Deviation popover opens at {w}");
        // Upward, over the profile, where the window has room above.
        let popover = h.ctx.memory(|m| m.area_rect(egui::Id::unique("deviation_settings"))).expect("the popover");
        if popover.height() <= strip.top() {
            assert!(popover.bottom() <= at.top() + 0.5, "the popover {popover:?} opens above its arrow {at:?} at {w}");
        }
        shot(&mut h, &format!("f_legend_{w}"));
    }
}

/// View > Fit report (Ctrl+R) shows the report column, or picks the folded
/// sheet's Report tab; without a fit too, where the report says how to make
/// one. Where the column shows, the folded sheet keeps the profile, so a
/// narrower window still shows the profile.
#[test]
fn fit_report_shows_the_column_or_the_tab() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness_of(911.0, 512.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    key(&mut h, egui::Key::R, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().sheet_tab, 1, "no fit, folded: the Report tab");
    assert!(h.query_by_label_contains("The report of the shown fit appears here").is_some());
    h.state_mut().set_sheet_tab(0);
    h.set_size(egui::vec2(1500.0, 950.0));
    h.run_steps(3);
    h.state_mut().on_fit();
    finish(&mut h);
    key(&mut h, egui::Key::R, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert!(h.state().regions.report.is_some());
    assert_eq!(h.state().sheet_tab, 0, "the column shows: the folded sheet keeps the profile");
    h.set_size(egui::vec2(911.0, 512.0));
    h.run_steps(3);
    assert!(h.state().regions.report.is_none() && h.state().regions.profile.height() > 100.0, "the profile at 911");
}

/// The keys act on the selected runs in every view of the log: Delete asks
/// to delete them and Ctrl+C copies them, in the Chart view too, where the
/// runs table is not drawn.
#[test]
fn the_run_keys_work_in_every_log_view() {
    use crate::dialogs::Dialog;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    let cell = run_cell(&h, "1").expect("run 1 in the Run column");
    click_at(&mut h, cell.center().x, cell.center().y);
    h.run_steps(2);
    assert_eq!(h.state().projects.selected.len(), 1);
    // The log keeps the keys from view to view: Ctrl+C copies the run.
    for view in [0, 1, 2] {
        h.state_mut().set_log_view(view);
        h.run_steps(3);
        h.input_mut().events.push(egui::Event::Copy);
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
        h.run_steps(2);
        assert!(copied.iter().any(|t| t.starts_with("Run\t") && t.lines().count() == 2), "Ctrl+C in view {view}: {copied:?}");
    }
    // Delete asks first (its dialog then has the keys).
    for view in [0, 1, 2] {
        h.state_mut().set_log_view(view);
        h.run_steps(3);
        key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
        h.run_steps(2);
        assert!(matches!(h.state().dialog, Some(Dialog::Confirm(_))), "Delete in view {view}");
        h.state_mut().dialog = None;
        h.run_steps(2);
    }
}

/// The report's Deviation group: the tolerance "2e-06, met" from the
/// deviation itself (a cancelled fit's last step may meet it), and the
/// rounding of the data marked when the tolerance is below it. An older
/// project's run shown again gets its worst point measured, so the verdict
/// says where it is.
#[test]
fn the_report_says_what_the_tolerance_and_rounding_mean() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().on_report();
    h.run_steps(3);
    let floor = h.state().fit.as_ref().unwrap().report.as_ref().unwrap().precision_floor.unwrap();
    let decimals = h.state().airfoil.as_ref().unwrap().precision;
    let rounding = format!("{}, {decimals} decimals", spline_airfoil_designer::formatting::format_error(floor));
    assert!(h.query_by_label(&rounding).is_some(), "{rounding}");
    // A tolerance below the rounding.
    let below = floor / 10.0;
    h.state_mut().fit.as_mut().unwrap().report.as_mut().unwrap().tolerance = Some(below);
    h.run_steps(3);
    let short = spline_airfoil_designer::formatting::number(below, ".3g");
    assert!(h.query_by_label(&format!("the tolerance {short} is below it")).is_some(), "the rounding is marked");
    assert!(h.query_by_label(&format!("{short}, not met")).is_some());
    // Cancelled, but within its tolerance: met.
    {
        let fit = h.state_mut().fit.as_mut().unwrap();
        fit.cancelled = true;
        fit.report.as_mut().unwrap().tolerance = Some(0.1);
    }
    h.run_steps(3);
    assert_eq!(h.state().verdict().map(|v| v.short), Some("Cancelled".to_string()));
    assert!(h.query_by_label("0.1, met").is_some());
    // A report stored before the worst point was measured.
    {
        let fit = h.state_mut().fit.as_mut().unwrap();
        fit.cancelled = false;
        let report = fit.report.as_mut().unwrap();
        report.tolerance = None;
        report.worst_point = None;
    }
    h.run_steps(3);
    let full = h.state().verdict().unwrap().full;
    assert!(full.contains(" at x ") || full.contains(" at the nose"), "{full}");
    // The junctions say where they are.
    h.state_mut().store.set_bool("report/open/Junctions", true);
    h.run_steps(3);
    let column = h.state().regions.report.unwrap();
    let said: Vec<egui::Rect> = h.query_all_by_label_contains("Junction at the nose").map(|n| n.rect()).collect();
    assert!(said.iter().any(|r| column.x_range().contains(r.center().x)), "{said:?}");
    // The settings column's chip of the junction says where it is too.
    assert!(said.iter().any(|r| h.state().sidebar_rect.contains(r.center())), "{said:?}");
}

/// In a page narrower than the report's label column (the browser has no
/// least window) the report still draws.
#[test]
fn a_very_narrow_page_draws_the_report() {
    let mut h = harness_of(300.0, 200.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_sheet_tab(1);
    h.run_steps(3);
    assert_eq!(h.state().sheet_tab, 1);
}

/// The window at the sizes of the design, for screenshots to put beside its
/// mockups: a fitted airfoil with a finished tolerance search, a running
/// fit and the empty window, at 1500 x 950 light and dark, 1366 x 768 and
/// 911 x 512.
#[test]
fn the_frame_at_the_design_sizes() {
    for (w, ht, dark) in [(1500.0, 950.0, false), (1500.0, 950.0, true), (1366.0, 768.0, false), (911.0, 512.0, false)] {
        let name = format!("{}_{}_{}", if dark { "dark" } else { "light" }, w, ht);
        let mut h = harness_of(w, ht);
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.run_steps(3);
        shot(&mut h, &format!("frame_{name}_empty"));
        h.state_mut().new_naca_airfoil("2412", 81, true);
        h.run_steps(2);
        {
            let app = h.state_mut();
            app.settings.tolerance_goal = true;
            app.settings.auto_tolerance = false;
            app.settings.tolerance = 1e-5;
            app.settings.control_points.value.set(12);
        }
        h.run_steps(2);
        h.state_mut().on_fit();
        for _ in 0..6 {
            h.step();
            std::thread::sleep(Duration::from_millis(30));
        }
        if h.state().fitting() {
            h.run_steps(2);
            shot(&mut h, &format!("frame_{name}_running"));
        }
        finish(&mut h);
        h.run_steps(4);
        assert!(h.state().projects.searches().len() == 1);
        shot(&mut h, &format!("frame_{name}_fitted"));
    }
}

/// The library project, opened from a copy in a temporary folder, at
/// 1500 x 950: `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<project> cargo test -- --ignored
/// the_frame_with_a_library`.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn the_frame_with_a_library() {
    use crate::dialogs::Dialog;
    let Some(source) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_LIBRARY") else { panic!("SPLINE_AIRFOIL_DESIGNER_LIBRARY names no project file") };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(std::path::Path::new(&source).file_name().unwrap());
    std::fs::copy(&source, &path).unwrap();
    let mut h = harness();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.run_steps(2);
    assert!(h.state_mut().open_project(&path));
    let mut frames = 0;
    while matches!(h.state().dialog, Some(Dialog::Opening(_))) {
        h.step();
        frames += 1;
        assert!(frames < 10_000, "the reading ends");
    }
    h.run_steps(4);
    if let Some((row, _)) = h.state_mut().first_row() {
        h.state_mut().select_run(row);
    }
    h.run_steps(6);
    shot(&mut h, "frame_library_1500");
}

/// The library opened from a temporary copy, its first row shown.
fn library_harness() -> (Harness<'static, App>, tempfile::TempDir) {
    use crate::dialogs::Dialog;
    let Some(source) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_LIBRARY") else { panic!("SPLINE_AIRFOIL_DESIGNER_LIBRARY names no project file") };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(std::path::Path::new(&source).file_name().unwrap());
    std::fs::copy(&source, &path).unwrap();
    let mut h = harness();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.run_steps(2);
    assert!(h.state_mut().open_project(&path));
    let mut frames = 0;
    while matches!(h.state().dialog, Some(Dialog::Opening(_))) {
        h.step();
        frames += 1;
        assert!(frames < 10_000, "the reading ends");
    }
    h.run_steps(4);
    if let Some((row, _)) = h.state_mut().first_row() {
        h.state_mut().select_run(row);
    }
    h.run_steps(6);
    (h, dir)
}

/// The library opened (an import of format 2, whose runs lack the curvature
/// measures and shapes) and measured in the background: what the opening,
/// the measuring and the frames that take its measures cost, and how fast
/// a run's report shows, before and after. The fairness and junction
/// columns moved next to the airfoil, shot before and after, sorted by
/// roughness. `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<project> SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder>
/// cargo test --release -- --ignored the_library_is_measured_in_the_background --nocapture`.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn the_library_is_measured_in_the_background() {
    use crate::dialogs::Dialog;
    let Some(source) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_LIBRARY") else { panic!("SPLINE_AIRFOIL_DESIGNER_LIBRARY names no project file") };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(std::path::Path::new(&source).file_name().unwrap());
    std::fs::copy(&source, &path).unwrap();
    let mut h = harness_of(1500.0, 950.0);
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.run_steps(2);
    let opened = std::time::Instant::now();
    assert!(h.state_mut().open_project(&path));
    while matches!(h.state().dialog, Some(Dialog::Opening(_))) {
        h.step();
    }
    let read_at = opened.elapsed();
    h.step();
    let first_frame = opened.elapsed();
    println!("Opened in {read_at:.2?}, its first frame drawn at {first_frame:.2?}");
    // The new columns after the airfoil's.
    let names = ["Run", "Airfoil", "Roughness", "Max curvature", "Curvature extrema", "Inflections", "Junction caution", "Junction Δκ", "Worst point", "Max deviation"];
    let front: Vec<usize> = names.iter().map(|n| crate::runs::column_named(n).unwrap()).collect();
    let mut order = front.clone();
    order.extend(crate::runs::default_order().into_iter().filter(|c| !front.contains(c)));
    h.state_mut().explorer.order = order;
    h.state_mut().explorer.sort = (crate::runs::column_named("Roughness").unwrap(), false);
    h.run_steps(3);
    shot(&mut h, "measures_library_before");
    // A report shown before its run is measured measures what it lacks.
    let report_time = |h: &mut Harness<'static, App>, row: Row| {
        h.state_mut().select_run(row);
        let t = std::time::Instant::now();
        h.step();
        t.elapsed()
    };
    let first = h.state_mut().first_row().unwrap().0;
    println!("A run's report shown before measuring: {:.1?}", report_time(&mut h, first));
    let mut slow = Vec::new();
    while h.state().measuring.is_some() {
        let t = std::time::Instant::now();
        h.step();
        let frame = t.elapsed();
        if frame > std::time::Duration::from_millis(30) {
            slow.push((opened.elapsed().as_secs_f32(), frame.as_secs_f32() * 1000.0));
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    println!("Measured at {:.1?} from the opening; frames over 30 ms (at s, ms): {slow:.1?}", opened.elapsed());
    assert!(h.state().projects.runs().iter().all(|r| r.result.report.as_ref().is_none_or(|r| !r.lacks_curvature() && !r.lacks_shape())));
    assert!(!h.state().projects.modified);
    h.run_steps(3);
    // What the log costs to make again, every measure in it.
    for _ in 0..3 {
        h.state_mut().projects.touch();
        let t = std::time::Instant::now();
        h.step();
        println!("The log made again in {:.2?}", t.elapsed());
    }
    let first = h.state_mut().first_row().unwrap().0;
    let second = h.state().projects.runs()[1].number;
    println!("A run's report shown after: {:.1?}", report_time(&mut h, Row::Run(second)));
    h.state_mut().select_run(first);
    h.run_steps(4);
    shot(&mut h, "measures_library_after");
    // Saved with every measure, and opened again: what the opening and the
    // first frame cost now.
    let saved = dir.path().join("measured.asfproj");
    std::fs::write(&saved, spline_airfoil_designer::project::v3::project_bytes(h.state().projects.file.as_ref().unwrap()).unwrap()).unwrap();
    drop(h);
    for _ in 0..2 {
        let mut again = harness_of(1500.0, 950.0);
        again.run_steps(2);
        let opened = std::time::Instant::now();
        assert!(again.state_mut().open_project(&saved));
        while matches!(again.state().dialog, Some(Dialog::Opening(_))) {
            again.step();
        }
        let read_at = opened.elapsed();
        again.step();
        println!("Saved measured ({:.1} MB), opened again in {read_at:.2?}, its first frame at {:.2?}", std::fs::metadata(&saved).unwrap().len() as f64 / 1e6, opened.elapsed());
        assert!(again.state().measuring.is_none());
    }
}

/// What a step through the library costs: holding Down in the log, and a
/// filter typed in the Columns view. `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<project> cargo test
/// --release -- --ignored stepping_through_the_library --nocapture`.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn stepping_through_the_library() {
    let (mut h, _dir) = library_harness();
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(2);
    let mut idle = Vec::new();
    for _ in 0..10 {
        let t = std::time::Instant::now();
        h.step();
        idle.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("Idle frames: {idle:.1?} ms");
    let mut steps = Vec::new();
    for _ in 0..30 {
        h.key_press(egui::Key::ArrowDown);
        let t = std::time::Instant::now();
        h.step();
        steps.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    steps.sort_by(f64::total_cmp);
    println!("Down: median {:.1} ms, max {:.1} ms", steps[steps.len() / 2], steps[steps.len() - 1]);
    // Held: the key repeating, as the keyboard sends it.
    let mut held = Vec::new();
    for _ in 0..50 {
        h.input_mut().events.push(egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: true, modifiers: egui::Modifiers::NONE });
        let t = std::time::Instant::now();
        h.step();
        held.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    held.sort_by(f64::total_cmp);
    println!("Held Down: median {:.1} ms, p90 {:.1} ms, max {:.1} ms", held[held.len() / 2], held[held.len() * 9 / 10], held[held.len() - 1]);
    let app = h.state_mut();
    let row = app.table().order[40];
    let order = app.table().order.clone();
    let t = std::time::Instant::now();
    app.click_run(row, &order, egui::Modifiers::NONE);
    println!("click_run: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    h.state_mut().set_log_view(1);
    h.run_steps(3);
    let mut typed = Vec::new();
    for c in ["n", "a", "c"] {
        h.state_mut().explorer.filters.text.push_str(c);
        let t = std::time::Instant::now();
        h.step();
        typed.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("A filter keystroke in the Columns view: {typed:.1?} ms");
}

/// A fitted NACA 2412 in a window of `w` x `ht` (dark or not), with a
/// largest-deviation tolerance it meets and every layer of the profile on.
fn every_layer(w: f32, ht: f32, dark: bool) -> Harness<'static, App> {
    let mut h = harness_of(w, ht);
    let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
    h.state_mut().set_theme(Some(mode), Some(0));
    h.state_mut().new_naca_airfoil("2412", 61, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 2e-5;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let plot = &mut h.state_mut().main_plot;
        plot.show_knots = true;
        plot.comb_on = true;
        plot.show_extrema = true;
        plot.deviation_on = true;
        plot.refresh_knots();
        plot.refresh_comb();
        plot.refresh_extrema();
        plot.refresh_deviation();
    }
    h.run_steps(3);
    h
}

/// The profile draws every layer of section 7.2: the chord line, the comb
/// (compressed, at the automatic scale), the deviation against the
/// tolerance with its phantom line, the junction at the nose with its chip,
/// the worst point's target and the key naming both scales; the legend
/// strip shows the swatches with their names where they fit, the swatches
/// alone where not. In light and dark, at the design's sizes.
#[test]
fn the_profile_draws_every_layer() {
    for (w, ht, dark, names) in [(1500.0, 950.0, false, true), (1500.0, 950.0, true, true), (1366.0, 768.0, false, true), (911.0, 512.0, false, false)] {
        let mut h = every_layer(w, ht, dark);
        let theme = if dark { "dark" } else { "light" };
        shot(&mut h, &format!("p4_layers_{w}_{theme}"));
        let plot = &h.state().main_plot;
        let drawn = &plot.drawn;
        assert_eq!(drawn.chips.iter().map(|c| c.1.as_str()).collect::<Vec<_>>(), ["G3"], "the junction at the nose");
        assert!(drawn.chips[0].2.starts_with("Junction at the nose, fitted G3: gap "), "{}", drawn.chips[0].2);
        let profile = h.state().regions.profile;
        assert!(profile.contains_rect(drawn.chips[0].0));
        assert_eq!(drawn.key[0], "Comb compressed, automatic scale");
        assert!(drawn.key[1].starts_with("Deviation against the tolerance: the phantom line is 2e-05"), "{:?}", drawn.key);
        assert!(drawn.worst.is_some() && drawn.callout.is_none(), "within the tolerance the callout waits for the pointer");
        assert!(!drawn.dots, "61 points a side stand apart as rings");
        // The key keeps off the callout and inside the profile.
        assert!(profile.contains_rect(drawn.key_rect.unwrap()));
        let strip = h.state().regions.legend;
        let comb = rects_of(&h, "Curvature comb").into_iter().find(|r| strip.contains(r.center())).unwrap();
        assert_eq!(comb.width() <= 33.0, !names, "names at {w}");
    }
}

/// On a miss the worst point shows with every layer off, in alert, with its
/// callout: "Max deviation 8.24e-06, 4.1 times the tolerance". Off, the
/// knots and the curvature points are not drawn, though still measured:
/// beside the target only what is never a toggle's (the chord, the data,
/// the junctions) and what is on (the curve and the
/// control polygon).
#[test]
fn a_miss_shows_its_worst_point() {
    let mut h = every_layer(1500.0, 950.0, false);
    {
        let app = h.state_mut();
        let plot = &mut app.main_plot;
        // Switched off as a click on their toggles does, the knots and the
        // extrema left as measured.
        (plot.comb_on, plot.deviation_on, plot.show_knots, plot.show_extrema) = (false, false, false, false);
        let report = app.fit.as_mut().unwrap().report.as_mut().unwrap();
        report.tolerance = Some(1e-6);
    }
    h.run_steps(3);
    let drawn = &h.state().main_plot.drawn;
    let (rect, text) = drawn.callout.clone().expect("the callout of a miss");
    assert!(text.starts_with("Max deviation ") && text.ends_with(" times the tolerance"), "{text}");
    assert!(h.state().regions.profile.contains_rect(rect));
    assert!(drawn.key_rect.is_none_or(|k| !k.intersects(rect)), "the key never covers the callout");
    assert_eq!(drawn.layers, ["chord", "polygon", "data", "curve", "junctions", "worst point"]);
    shot(&mut h, "p4_miss");
}

/// The deviation, the tolerance line, the key and the worst point judge
/// the shown run against one tolerance, its own: the next fit's tolerance
/// typed in the settings column, or another goal chosen, changes none of
/// them. A run whose own tolerance its deviation exceeds is a miss in all
/// of them at once.
#[test]
fn the_profile_judges_the_shown_run_by_its_own_tolerance() {
    let mut h = every_layer(1500.0, 950.0, false);
    let largest = h.state().fit.as_ref().unwrap().report.as_ref().unwrap().max_deviation;
    assert!(largest > 1e-5 && largest < 2e-5, "{largest}");
    let check = |h: &Harness<'static, App>, tolerance: &str, missed: bool, what: &str| {
        let plot = &h.state().main_plot;
        let drawn = &plot.drawn;
        assert_eq!(plot.misses() > 0, missed, "{what}: the whiskers");
        assert!(drawn.key[1].ends_with(&format!("the phantom line is {tolerance}")), "{what}: {:?}", drawn.key);
        assert!(drawn.layers.contains(&"tolerance line"), "{what}");
        assert_eq!(drawn.callout.is_some(), missed, "{what}: the worst point");
    };
    // The next fit's tolerance, typed without fitting, below this run's
    // deviation.
    h.state_mut().settings.tolerance = 1e-5;
    h.run_steps(3);
    check(&h, "2e-05", false, "the next fit's tolerance");
    // A fixed count for the next fit.
    h.state_mut().settings.tolerance_goal = false;
    h.run_steps(3);
    check(&h, "2e-05", false, "the next fit's goal");
    // The run's own tolerance below its deviation: a miss everywhere.
    h.state_mut().fit.as_mut().unwrap().report.as_mut().unwrap().tolerance = Some(1e-5);
    h.run_steps(3);
    check(&h, "1e-05", true, "the run's own tolerance");
}

/// Without a curve the legend's toggles are disabled (nothing to draw on);
/// their arrows still open the settings. With a fit they work.
#[test]
fn the_legend_toggles_wait_for_a_curve() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let strip = h.state().regions.legend;
    let knots = rects_of(&h, "Knots").into_iter().find(|r| strip.contains(r.center())).unwrap();
    click_at(&mut h, knots.center().x, knots.center().y);
    assert!(!h.state().main_plot.show_knots, "no fit: Knots is disabled");
    let arrow = rects_of(&h, "Curvature comb settings").into_iter().find(|r| strip.contains(r.center())).unwrap();
    click_at(&mut h, arrow.center().x, arrow.center().y);
    assert!(crate::dialogs::settings_open(&h.ctx, "comb_settings"), "the arrow is live");
    click_at(&mut h, arrow.center().x, arrow.center().y);
    shot(&mut h, "p4_legend_no_fit");
    h.state_mut().on_fit();
    finish(&mut h);
    click_at(&mut h, knots.center().x, knots.center().y);
    assert!(h.state().main_plot.show_knots, "with a fit Knots works");
}

/// A click on the profile (which picks a point there) gives it its keys
/// without taking the window's: Delete still asks to delete the selected
/// run, and Ctrl+Z still undoes.
#[test]
fn a_click_on_the_profile_leaves_the_window_keys() {
    use crate::dialogs::Dialog;
    let mut h = every_layer(1500.0, 950.0, false);
    let first = h.state().projects.runs()[0].number;
    h.state_mut().select_run(Row::Run(first));
    h.run_steps(3);
    assert_eq!(h.state().projects.selected.len(), 1);
    let profile = h.state().regions.profile;
    let id = h.state().main_plot.drawn.id.unwrap();
    click_at(&mut h, profile.center().x, profile.top() + 30.0);
    assert!(h.ctx.memory(|m| m.has_focus(id)), "a click gives the profile its keys");
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(matches!(h.state().dialog, Some(Dialog::Confirm(_))), "Delete after a click on the profile");
    h.state_mut().dialog = None;
    h.run_steps(2);
    h.state_mut().settings.control_points.value.set(30);
    h.run_steps(2);
    let current = h.state().settings.values();
    h.state_mut().history.commit(&current);
    click_at(&mut h, profile.center().x, profile.top() + 30.0);
    assert!(h.ctx.memory(|m| m.has_focus(id)));
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().settings.control_points.value.value, 10, "Ctrl+Z after a click on the profile");
}

/// Within 6 points of a data point the pointer reads it out ("Point 37: x
/// 0.5702, y -0.0294. Deviation 8.24e-06, outside the curve", with the
/// file's decimals); a click selects its row in the Points tab, which the
/// report column then shows, and the profile rings it. Selected control
/// points get squares.
#[test]
fn a_point_is_read_and_picked_on_the_profile() {
    let mut h = every_layer(1500.0, 950.0, false);
    {
        let plot = &mut h.state_mut().main_plot;
        (plot.comb_on, plot.deviation_on) = (false, false);
    }
    h.run_steps(2);
    let at = h.state().main_plot.data_on_screen()[30];
    h.input_mut().events.push(egui::Event::PointerMoved(at + egui::vec2(2.0, 1.0)));
    h.run_steps(40);
    let hover = h.state().main_plot.drawn.hover.clone().expect("the readout");
    assert!(hover.starts_with("Point 31: x ") && hover.contains(". Deviation ") && hover.ends_with(" the curve"), "{hover}");
    // On one line, however long.
    let readout = rects_of(&h, &hover);
    assert!(!readout.is_empty() && readout.iter().all(|r| r.height() < 2.0 * crate::theme::typeface::BASE_LINE - 1.0), "{readout:?}");
    shot(&mut h, "p4_hover");
    click_at(&mut h, at.x + 2.0, at.y + 1.0);
    h.run_steps(3);
    let app = h.state();
    assert_eq!((app.point_kind, app.report_tab), (0, 1), "the data, in the Points tab");
    assert_eq!(app.explorer.point_selection, Some(((30, 0), (30, 2))));
    shot(&mut h, "p4_picked");
    // A point near nothing reads nothing; near the curve, a ring marks it.
    let profile = h.state().regions.profile;
    h.input_mut().events.push(egui::Event::PointerMoved(profile.left_top() + egui::vec2(60.0, 12.0)));
    h.run_steps(2);
    assert!(h.state().main_plot.drawn.hover.is_none());
}

/// The readout of a point of an airfoil in millimetres (a chord of 250,
/// turned and moved) names its deviation in chords, as the report, the
/// worst point's callout and the trace do: its distance from the curve over
/// 250, never more than the fit's largest.
#[test]
fn a_point_of_a_millimetre_airfoil_reads_its_deviation_in_chords() {
    let mut h = harness_of(1500.0, 950.0);
    h.run_steps(2);
    h.state_mut().paste_text(&drawn_naca(250.0, 12.0, (40.0, -15.0), 3));
    load_offered(&mut h);
    {
        let app = h.state_mut();
        (app.settings.tolerance_goal, app.settings.auto_tolerance, app.settings.tolerance) = (true, false, 1e-5);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let plot = &mut h.state_mut().main_plot;
        (plot.comb_on, plot.deviation_on) = (false, false);
    }
    h.run_steps(2);
    let points = h.state().airfoil.as_ref().unwrap().coordinates.clone();
    let chord = spline_airfoil_designer::geometry::Chord::of(&points).unwrap().length();
    assert!((chord - 250.0).abs() < 0.5, "{chord}");
    let fit = h.state().fit.clone().unwrap();
    let largest = fit.report.as_ref().unwrap().max_deviation;
    let i = 30;
    let expected = spline_airfoil_designer::analysis::foot_points(&points, &fit.curves()).distance[i].abs() / chord;
    let at = h.state().main_plot.data_on_screen()[i];
    h.input_mut().events.push(egui::Event::PointerMoved(at + egui::vec2(2.0, 1.0)));
    h.run_steps(40);
    let hover = h.state().main_plot.drawn.hover.clone().expect("the readout");
    assert!(hover.starts_with("Point 31: x "), "{hover}");
    let said: f64 = hover.split(". Deviation ").nth(1).and_then(|s| s.split(',').next()).and_then(|s| s.parse().ok()).expect(&hover);
    assert!((said - expected).abs() <= 5e-3 * expected && said <= 1.01 * largest, "{hover}: {expected:e} per chord, largest {largest:e}");
}

/// The texts the last frame painted (those that are no widget's label).
fn painted_texts(h: &Harness<'static, App>) -> Vec<String> {
    fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &h.output().shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// An airfoil drawn in millimetres, turned and moved (NACA 2412, a chord of
/// 250 turned 12 degrees, at (40, -15), 3 decimals) and loaded where the
/// file has it says every length per chord and every place along the chord
/// as x/c, as the same airfoil at unit chord and level does: Auto's
/// tolerance (one unit of the last decimal, 0.001 over the chord) and its
/// note; the tolerance line, drawn in millimetres and said in chords; the
/// junctions' places in the settings column, the report and the profile's
/// chips; the worst point's place in the verdict, the run table and the
/// trace; the data's rounding in the report and the trace; and a corner's
/// place under Corners. Save fitted airfoil writes millimetres, where the
/// airfoil was loaded, with the decimals that resolve a millionth of the
/// chord (4); Export CAD's Scale is the chord exported, and its note says
/// what that multiplies the coordinates by.
#[test]
fn a_millimetre_turned_airfoil_says_its_lengths_and_places_in_chords() {
    use egui_kittest::kittest::{NodeT, Queryable};
    use spline_airfoil_designer::analysis::{rounding_of_decimals, ToleranceSource};
    use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
    use spline_airfoil_designer::bspline_varpro::export::{self, Units};
    use spline_airfoil_designer::formatting::number;
    use spline_airfoil_designer::geometry::{split_into_sections, Chord, ChordFrame};
    use spline_airfoil_designer::Vec2;
    let (length, degrees, at) = (250.0, 12.0, (40.0, -15.0));
    let unit = Naca4::new("2412", true).unwrap().points(41);
    // Where a point of the drawing lies along the chord of the outline
    // `of` at unit chord, level: the drawing undone.
    let (sin, cos) = f64::to_radians(degrees).sin_cos();
    let x_of = |of: &[Vec2], q: Vec2| {
        let d = (q - Vec2::new(at.0, at.1)) / length;
        ChordFrame::of(of).along(Vec2::new(d.x * cos + d.y * sin, d.y * cos - d.x * sin))
    };
    // The x/c of a place said "x 0.570", after `after`.
    let said_x = |text: &str, after: &str| -> f64 {
        let x = text.split(after).nth(1).and_then(|s| s.split([',', ' ', ';']).next());
        x.and_then(|s| s.parse().ok()).unwrap_or_else(|| panic!("no place after {after:?} in {text:?}"))
    };
    // A place said to three decimals where the airfoil at unit chord has it.
    let near = |said: f64, of: &[Vec2], q: Vec2, what: &str| {
        let x = x_of(of, q);
        assert!((said - x).abs() <= 6e-4 && (0.0..=1.0).contains(&said), "{what}: x {said}, where the airfoil at unit chord has {x}");
    };
    let mut h = harness_of(1500.0, 950.0);
    h.run_steps(2);
    {
        let s = &mut h.state_mut().settings;
        (s.tolerance_goal, s.auto_tolerance, s.tolerance_metric) = (true, true, ToleranceMetric::MaxDeviation);
    }
    h.state_mut().paste_text(&drawn("drawn", &unit, length, degrees, at, 3));
    load_offered(&mut h);
    h.run_steps(2);
    let points = h.state().airfoil.as_ref().unwrap().coordinates.clone();
    let chord = Chord::of(&points).unwrap().length();
    assert!((chord - length).abs() < 0.5 && h.state().airfoil.as_ref().unwrap().precision == 3, "{chord}");
    assert!(!h.state().main_plot.axes_in_chords(), "where the file has it");
    // Auto: one unit of the file's last decimal, 0.001 mm, in chords.
    let t = h.state().settings.tolerance;
    assert_eq!(h.state().tolerance_source, Some(ToleranceSource::Decimals));
    assert!((t * chord - 1e-3).abs() < 1e-15, "{t}");
    let texts = painted_texts(&h);
    assert!(texts.contains(&number(t, ".3g")), "Auto's value {} in {texts:?}", number(t, ".3g"));
    assert!(h.query_by_label("One unit of the file's last decimal").is_some());
    // The tolerance line: drawn in millimetres, said in chords.
    h.state_mut().main_plot.deviation_on = true;
    h.run_steps(2);
    let lines = h.state().main_plot.drawn.key.clone();
    assert!(lines.contains(&format!("Deviation against the tolerance: the phantom line is {}", number(t, "g"))), "{lines:?}");
    h.state_mut().main_plot.deviation_auto = false;
    h.run_steps(2);
    let scale = h.state().main_plot.deviation_scale;
    assert_eq!(h.state().main_plot.tolerance_line.len(), points.len());
    for (q, on_line) in points.iter().zip(&h.state().main_plot.tolerance_line) {
        assert!(((on_line - q).norm() - scale * 1e-3).abs() < 1e-9, "{} out, not {} mm", (on_line - q).norm(), scale * 1e-3);
    }
    h.state_mut().main_plot.deviation_auto = true;
    // Four sections: the junctions in the settings column, by x/c.
    h.state_mut().settings.sections.value.set(4);
    h.run_steps(3);
    let cut = split_into_sections(&points, 4).unwrap().1;
    let mut chips: Vec<(f32, String)> = h.query_all_by_label_contains("Junction at ").map(|n| (n.rect().left(), n.accesskit_node().label().unwrap_or_default().to_string())).collect();
    chips.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(chips.len(), 3, "{chips:?}");
    for (((_, chip), place), side) in chips.iter().zip(&cut).zip(["upper side", "nose", "lower side"]) {
        if side == "nose" {
            assert_eq!(chip, "Junction at the nose");
        } else {
            assert!(chip.ends_with(side), "{chip}");
            near(said_x(chip, "at x "), &unit, place.point(&points), chip);
        }
    }
    // A fit of the count set.
    h.state_mut().settings.tolerance_goal = false;
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    shot(&mut h, "mm_turned_fitted");
    let fit = h.state().fit.clone().unwrap();
    let report = fit.report.clone().unwrap();
    let worst = report.worst_point.unwrap();
    // 3 decimals of millimetres round the data by this, in chords.
    let rounding = rounding_of_decimals(3) / chord;
    assert!((report.precision_floor.unwrap() - rounding).abs() <= 1e-9 * rounding, "{:?}", report.precision_floor);
    // The worst point: the verdict, the run table and the trace.
    let verdict = h.state().verdict().unwrap().full;
    near(said_x(&verdict, "at x "), &unit, points[worst], &verdict);
    assert!(verdict.ends_with(&format!("; the points are rounded to {}.", number(rounding, ".2e"))), "{verdict}");
    let column = crate::runs::column_named("Worst point").unwrap();
    // The run's row, under its airfoil's.
    let cell = h.state_mut().table().rows[1].1[column].0.clone();
    let crate::runs::Cell::Keyed(x, text) = &cell else { panic!("{cell:?}") };
    assert!((x - x_of(&unit, points[worst])).abs() < 1e-4 && text.starts_with(&format!("{}, ", number(*x, ".3f"))), "{cell:?}");
    let side = if verdict.contains("upper side") { "upper" } else { "lower" };
    assert!(text.ends_with(side), "{text} against {verdict}");
    let trace = h.state().trace.drawn.clone();
    let tag = trace.worst.clone().expect("the worst stem's tag");
    near(said_x(&tag, "at x "), &unit, points[worst], &tag);
    // The data's rounding in the trace's legend.
    let said = format!("Data rounding {}", number(rounding, ".1e"));
    assert!(trace.legend.iter().chain(&trace.legend_dropped).any(|l| *l == said), "{said} in {:?} {:?}", trace.legend, trace.legend_dropped);
    // A run that keeps no rounding (of an older project) shows the same,
    // the sheet's own from the airfoil's decimals.
    h.state_mut().fit.as_mut().unwrap().report.as_mut().unwrap().precision_floor = None;
    h.run_steps(3);
    let trace = h.state().trace.drawn.clone();
    assert!(trace.legend.iter().chain(&trace.legend_dropped).any(|l| *l == said), "{said} in {:?} {:?}", trace.legend, trace.legend_dropped);
    // The junctions in the report and on the profile's chips.
    let airfoil = h.state().airfoil.clone().unwrap();
    let facts = h.state().junction_facts(&fit, None);
    let profile_chips = h.state().main_plot.drawn.chips.clone();
    assert_eq!((facts.len(), profile_chips.len()), (3, 3), "{profile_chips:?}");
    for (k, (fact, (_, _, tip, _))) in facts.iter().zip(&profile_chips).enumerate() {
        assert!(tip.starts_with(&format!("Junction {}, fitted ", fact.at)), "{tip} against {}", fact.at);
        if k == 1 {
            assert_eq!(fact.at, "at the nose");
        } else {
            near(said_x(&fact.at, "at x "), &unit, airfoil.junction_point(k).unwrap(), &fact.at);
        }
    }
    // Save fitted airfoil: millimetres where the airfoil was loaded, to 4
    // decimals, those that resolve a millionth of the chord.
    let text = crate::actions::fitted_airfoil_text(&fit, &airfoil, 41).unwrap();
    for row in text.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        assert!(row.split_whitespace().all(|v| v.split('.').nth(1).map(str::len) == Some(4)), "{row}");
    }
    let saved = Chord::of(&spline_airfoil_designer::io::parse_airfoil_text(&text, None).unwrap().read_points).unwrap();
    let loaded = Chord::of(&points).unwrap();
    // The trailing edge where it was; the leading edge, the point farthest
    // from it, is another point of the nose, within half a millimetre.
    let moved = ((saved.trailing - loaded.trailing).norm(), (saved.leading - loaded.leading).norm());
    assert!((saved.length() - chord).abs() < 0.05 && moved.0 < 0.05 && moved.1 < 0.5, "{saved:?} against {loaded:?}");
    // Export CAD: Scale is the chord exported, 1 mm here, whatever the
    // file's units; the note says what that multiplies.
    let choice = crate::dialogs::CadChoice { format: 2, units: "mm", scale: 1.0, merge: false, close_te: false };
    let path = std::path::Path::new("drawn.dxf");
    let shrunk: Vec<_> = fit
        .curves()
        .into_iter()
        .map(|mut c| {
            c.control_points.iter_mut().for_each(|q| *q *= 1.0 / chord);
            c
        })
        .collect();
    assert_eq!(crate::actions::cad_text(&fit, &airfoil, &choice, path).unwrap(), export::text(path, &shrunk, 1.0, Units::Millimetre).unwrap());
    h.state_mut().on_export_cad();
    h.run_steps(3);
    assert_eq!(number(1.0 / chord, ".4g"), "0.004");
    assert!(h.query_by_label("The coordinates are multiplied by 0.004").is_some());
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    // Corners: a flap's kink on the lower side, 3/4 of the chord back, of
    // a round-nosed outline (NACA 0012's thickness, 61 points a side
    // spaced closer to the ends, one on the kink), cut at the nose only.
    let xs: Vec<f64> = (0..=240).map(|i| (1.0 - (std::f64::consts::PI * f64::from(i) / 240.0).cos()) / 2.0).collect();
    let kink = xs[160];
    let half = |x: f64| 0.6 * (0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4));
    let upper = xs.iter().rev().map(|&x| Vec2::new(x, half(x)));
    let lower = xs.iter().skip(1).map(|&x| Vec2::new(x, -half(x) - 0.5 * (x - kink).max(0.0)));
    let flapped: Vec<Vec2> = upper.chain(lower).collect();
    h.state_mut().settings.sections.value.set(2);
    h.state_mut().paste_text(&drawn("flapped", &flapped, length, degrees, at, 3));
    load_offered(&mut h);
    h.run_steps(3);
    let points = h.state().airfoil.as_ref().unwrap().coordinates.clone();
    h.get_by_label("No junction on a corner").hover();
    h.run_steps(40);
    shot(&mut h, "mm_turned_corner");
    let tip = painted_texts(&h).into_iter().find(|t| t.starts_with("The points have a corner at ")).expect("the note's tooltip");
    near(said_x(&tip, "corner at x "), &flapped, points[241 + 159], &tip);
}

/// A cancelled run's curve is drawn long-dashed, as a running fit's step
/// is: not a finished result.
#[test]
fn a_cancelled_run_is_drawn_dashed() {
    let mut h = every_layer(1500.0, 950.0, false);
    assert!(!h.state().main_plot.provisional());
    {
        let app = h.state_mut();
        let plot = &mut app.main_plot;
        (plot.comb_on, plot.deviation_on, plot.show_knots, plot.show_extrema) = (false, false, false, false);
        app.fit.as_mut().unwrap().cancelled = true;
        app.show_current_fit();
    }
    h.run_steps(3);
    assert!(h.state().main_plot.provisional());
    shot(&mut h, "p4_cancelled");
}

/// A running fit draws its live curve long-dashed; the zoomed profile shows
/// the autoscale icon at its lower left and keeps its ticks 1, 2, 5 apart.
#[test]
fn the_profile_while_fitting_and_zoomed() {
    let mut h = harness();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.state_mut().new_naca_airfoil("4415", 400, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-7;
        app.live_mode = crate::job::LiveMode::Detailed;
    }
    h.state_mut().on_fit();
    let mut seen = false;
    for _ in 0..400 {
        h.step();
        std::thread::sleep(Duration::from_millis(10));
        if h.state().fitting() && h.state().main_plot.provisional() {
            seen = true;
            break;
        }
    }
    shot(&mut h, "p4_running");
    assert!(seen, "the live curve shows while fitting");
    h.state_mut().cancel_now();
    finish(&mut h);
    shot(&mut h, "p4_cancelled_run");
    // Zoomed with the wheel about the nose.
    let profile = h.state().regions.profile;
    let nose = h.state().main_plot.data_on_screen().iter().copied().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    h.input_mut().events.push(egui::Event::PointerMoved(nose));
    h.run_steps(1);
    for _ in 0..6 {
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 1.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(2);
    }
    h.run_steps(60);
    assert!(!h.state().main_plot.view.follow);
    assert!(profile.contains(h.state().main_plot.view.autoscale_at.unwrap()));
    shot(&mut h, "p4_zoomed");
}

/// The empty window at the design's sizes, light and dark, with recent
/// files to offer.
#[test]
fn the_empty_window_at_the_design_sizes() {
    for (w, ht, dark) in [(1500.0, 950.0, false), (1500.0, 950.0, true), (1366.0, 768.0, false), (911.0, 512.0, false)] {
        let mut h = harness_of(w, ht);
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.state_mut().store.set_recent_files(&["C:/airfoils/naca2412.dat".to_string(), "C:/airfoils/library/wings.asfproj".to_string()]);
        h.run_steps(3);
        let theme = if dark { "dark" } else { "light" };
        shot(&mut h, &format!("p4_empty_{w}_{theme}"));
        // One invitation: the report column, where it shows, names no
        // second action.
        {
            use egui_kittest::kittest::Queryable;
            assert!(h.query_by_label_contains("Ctrl+Enter) or pick a run").is_none(), "at {w}");
            assert_eq!(h.query_by_label_contains("The report of the shown fit appears here").is_some(), h.state().regions.report.is_some(), "at {w}");
        }
        // As many as have room, whole: none at 911 x 512, where the sheet
        // is 220 tall.
        let sheet = h.state().regions.profile;
        for text in ["naca2412.dat", "wings.asfproj"] {
            let shown = rects_of(&h, text);
            assert!(shown.iter().all(|r| sheet.contains_rect(*r)), "{text} whole at {w}");
            assert_eq!(shown.is_empty(), w < 1000.0, "{text} at {w}");
        }
    }
}

/// The profile takes the keys with F6 or a click (a 2-point ink line
/// along its top says so): arrows pan, + and - zoom about the centre, 0
/// autoscales.
#[test]
fn the_profile_has_keys() {
    let mut h = every_layer(1500.0, 950.0, false);
    key(&mut h, egui::Key::F6, egui::Modifiers::NONE);
    let id = h.state().main_plot.drawn.id.unwrap();
    assert!(h.ctx.memory(|m| m.has_focus(id)), "F6 gives the profile the keys");
    let before = h.state().main_plot.view.shown.unwrap();
    key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
    h.run_steps(2);
    let panned = h.state().main_plot.view.shown.unwrap();
    assert!(panned.min()[0] < before.min()[0] && !h.state().main_plot.view.follow, "{before:?} -> {panned:?}");
    shot(&mut h, "p4_profile_keys");
    key(&mut h, egui::Key::Plus, egui::Modifiers::NONE);
    h.run_steps(60);
    let zoomed = h.state().main_plot.view.shown.unwrap();
    assert!(zoomed.width() < panned.width() * 0.8, "{panned:?} -> {zoomed:?}");
    key(&mut h, egui::Key::Num0, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().main_plot.view.follow);
    let back = h.state().main_plot.view.shown.unwrap();
    assert!((back.width() - before.width()).abs() < 1e-9 * before.width().abs().max(1.0), "{before:?} -> {back:?}");
}

/// A NACA 2412 of `per_side` points a side in a window of `w` x `ht` (dark
/// or not), fitted with a largest-deviation tolerance of 2e-05, which its
/// search meets.
fn traced(w: f32, ht: f32, dark: bool, per_side: usize) -> Harness<'static, App> {
    let mut h = harness_of(w, ht);
    let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
    h.state_mut().set_theme(Some(mode), Some(0));
    h.state_mut().new_naca_airfoil("2412", per_side, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 2e-5;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    h
}

/// Runs frames, a little apart, until a running fit's step is on the
/// profile and the trace has drawn it; whether one came before the fit
/// ended.
fn until_a_live_step(h: &mut Harness<'static, App>) -> bool {
    for _ in 0..2000 {
        h.step();
        let app = h.state();
        if !app.fitting() {
            return false;
        }
        if app.main_plot.has_curve() && app.trace.drawn.stems + app.trace.drawn.bands > 0 {
            h.run_steps(1);
            return h.state().fitting();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// The trace (section 6) stands under the legend strip, exactly as wide as
/// the profile, its plot areas on the profile's gutters (44 and 8): two
/// channels of 64 at 1500 x 950 with a profile of 253, of 52 at 1366 x 768
/// with 183, of 48 in a maximized 1366 x 768 window (a sheet of 342). At
/// 911 x 512 one channel and its axis row do not fit under the profile,
/// so it is a tab of the title row.
#[test]
fn the_trace_sits_under_the_profile() {
    for (w, ht, channel, profile) in [(1500.0, 950.0, 64.0, 253.0), (1366.0, 768.0, 52.0, 183.0), (1366.0, 689.0, 48.0, 156.0)] {
        let mut h = harness_of(w, ht);
        h.state_mut().new_naca_airfoil("2412", 61, true);
        h.run_steps(3);
        let r = h.state().regions;
        let trace = r.trace.unwrap_or_else(|| panic!("the trace fits at {w} x {ht}"));
        assert!(!r.trace_tab);
        assert_eq!(trace.top(), r.legend.bottom(), "under the legend strip at {w} x {ht}");
        assert_eq!((trace.left(), trace.right(), trace.bottom()), (r.profile.left(), r.profile.right(), r.sheet.bottom()));
        assert_eq!((trace.height(), r.profile.height()), (2.0 * channel + 30.0, profile), "at {w} x {ht}");
        let d = &h.state().trace.drawn;
        assert_eq!(d.channels.iter().map(|c| c.0).collect::<Vec<_>>(), crate::trace::Channel::ALL);
        for (_, title, area) in &d.channels {
            assert_eq!((area.left(), area.right()), (trace.left() + 44.0, trace.right() - 8.0));
            assert_eq!((title.height(), title.height() + area.height()), (16.0, channel));
        }
        assert_eq!(d.axis.unwrap().height(), 30.0);
    }
    let mut h = harness_of(911.0, 512.0);
    h.state_mut().new_naca_airfoil("2412", 61, true);
    h.run_steps(3);
    let r = h.state().regions;
    assert!(r.trace.is_none() && r.trace_tab, "a tab at 911 x 512");
}

/// A fitted run: a stem a data point (a band a pixel column where they
/// crowd), inside the corridor of its tolerance, the data's rounding band,
/// the worst stem's tag; the curvature line in the sections' colours with
/// the junction's chip and its curvature points; the station axis's
/// labels kept 14 apart, the nose labelled 0, and the three side names.
#[test]
fn the_trace_draws_a_fit() {
    let mut h = traced(1500.0, 950.0, false, 61);
    {
        let plot = &mut h.state_mut().main_plot;
        plot.show_extrema = true;
        plot.refresh_extrema();
    }
    h.run_steps(3);
    shot(&mut h, "t_fitted");
    let points = h.state().airfoil.as_ref().unwrap().coordinates.len();
    let d = h.state().trace.drawn.clone();
    assert_eq!(d.titles, ["Deviation", "Curvature (κ)"]);
    assert!(d.messages.is_empty(), "{:?}", d.messages);
    assert!(d.stems > 0 && d.stems <= points, "{} stems of {points}", d.stems);
    assert_eq!(d.beyond, 0, "the search met its tolerance");
    assert_eq!(d.corridor.len(), 2);
    let (_, _, area) = d.channels[0];
    assert!(d.corridor.iter().all(|y| area.y_range().contains(*y)));
    // The key names the tolerance, or gave way to the worst tag (detail
    // plots 1.5) and the title's tooltip names it.
    let key: Vec<&String> = d.legend.iter().chain(&d.legend_dropped).collect();
    assert_eq!(key.iter().find(|l| l.starts_with("Tolerance")).map(|l| l.as_str()), Some("Tolerance 2e-05"), "{key:?}");
    assert!(d.worst.as_ref().is_some_and(|w| w.contains(" at x ")), "{:?}", d.worst);
    // The tag stands in the title line, clear of the title and the legend.
    let (_, title, _) = d.channels[0];
    let tag = d.worst_tag.unwrap();
    assert!(title.contains(tag.center()) && tag.left() > title.left() + 44.0 + 40.0, "{tag:?} in {title:?}");
    assert!(tag.x_range().contains(d.worst_stem.unwrap()), "the tag over its stem: {tag:?}, {:?}", d.worst_stem);
    assert!(d.curvature_points > 200 && !d.dashed);
    assert!(d.extrema > 0, "the curvature points, with their layer on");
    assert_eq!(d.data_dots, 0, "the data's own curvature is an option after a fit");
    assert_eq!(d.junctions.iter().map(|j| j.1.as_str()).collect::<Vec<_>>(), ["G3"]);
    let labels: Vec<&str> = d.labels.iter().map(|l| l.1.as_str()).collect();
    for want in ["1", "0", "0.4"] {
        assert!(labels.contains(&want), "{want} in {labels:?}");
    }
    assert!(d.labels.windows(2).all(|w| w[1].0 - w[0].0 >= 14.0), "{:?}", d.labels);
    assert_eq!(d.names.iter().map(|n| n.1.as_str()).collect::<Vec<_>>(), crate::trace::SIDE_NAMES);
    assert!(d.names.iter().all(|n| !n.2), "whole outline: every name in pencil");
    assert!(d.whole.is_none());
    // The nose is stretched: about a third of the width between the 0.05
    // ticks, against some 3 % of the arc.
    let nose = d.names[1].0;
    let share = nose.center().x - area.left();
    assert!(share > 0.3 * area.width() && share < 0.7 * area.width());
    // The data's own curvature, from the Curvature points popover.
    h.state_mut().trace.data_curvature = true;
    h.run_steps(2);
    assert!(h.state().trace.drawn.data_dots > points / 2);
    shot(&mut h, "t_fitted_data_curvature");
    // The curvature channel's title chooses the quantity, the comb's.
    let (_, title, _) = h.state().trace.drawn.channels[1];
    // Its chevron a drop-down's (`Glyph::drop_down`): the menu opens
    // below, down closed, up open.
    assert_eq!(chevron_points_up(&h, title), Some(false), "closed: down, the way the menu opens");
    click_at(&mut h, title.left() + 44.0 + 30.0, title.center().y);
    h.run_steps(2);
    let item = rects_of(&h, crate::overlays::QUANTITIES[1]).into_iter().next().expect("the quantities' menu");
    assert!(item.top() >= title.bottom() - 0.5, "the menu {item:?} under the title {title:?}");
    assert_eq!(chevron_points_up(&h, title), Some(true), "open: up, back toward the title");
    assert!(h.state().probe.pinned().is_none(), "the click opens the menu, it pins nothing");
    shot(&mut h, "t_quantity_menu");
    click_at(&mut h, item.center().x, item.center().y);
    h.run_steps(3);
    assert_eq!(h.state().main_plot.comb.quantity, 1);
    let d = h.state().trace.drawn.clone();
    assert_eq!((d.titles[1].as_str(), d.quantity), (crate::overlays::QUANTITIES[1], 1));
    assert!(d.curvature_points > 200);
}

/// Hover: an ink hairline through both channels at the nearest data
/// point, its readout, and the profile rings the same point. A click pins
/// it, Esc lets go. The side names zoom to their stretch (the one in view
/// in ink, "Whole outline" at the right end), so do the keys 0 to 3 once
/// F6 gave the trace the keys, the wheel zooms, a drag pans, a
/// double-click returns, and the context menu shows the place on the
/// profile.
#[test]
fn the_trace_follows_the_pointer() {
    let mut h = traced(1500.0, 950.0, false, 61);
    h.state_mut().set_motion(0, 0);
    h.run_steps(2);
    let d = h.state().trace.drawn.clone();
    let (_, _, area) = d.channels[0];
    let at = egui::pos2(area.left() + 0.2 * area.width(), area.center().y);
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(2);
    let d = h.state().trace.drawn.clone();
    let readout = d.readout.clone().expect("a readout");
    assert!(d.hairline.is_some_and(|x| (x - at.x).abs() < 20.0), "{:?}", d.hairline);
    assert!(readout.starts_with("x ") && readout.contains(", upper side: deviation ") && readout.contains("; κ "), "{readout}");
    // The deviation as every readout gives it: ".2e".
    let deviation = readout.split("deviation ").nth(1).and_then(|r| r.split(';').next()).unwrap().trim_start_matches('+');
    let mantissa = deviation.split('e').next().unwrap();
    assert!(mantissa.split('.').nth(1).is_some_and(|d| d.len() == 2), "{readout}");
    assert!(h.state().main_plot.drawn.probe.is_some(), "the profile rings the point");
    shot(&mut h, "t_hover");
    // A click pins the hairline. The keys step the pinned point with the
    // pointer still over the trace, and the hairline, its readout and the
    // profile's ring go with it, not with the pointer.
    click_at(&mut h, at.x, at.y);
    let pinned = h.state().probe.pinned().expect("pinned");
    let x = h.state().trace.drawn.hairline.unwrap();
    for _ in 0..3 {
        key(&mut h, egui::Key::ArrowRight, egui::Modifiers::NONE);
    }
    h.run_steps(1);
    let d = h.state().trace.drawn.clone();
    let stepped = h.state().probe.pinned().unwrap();
    assert_ne!(stepped, pinned);
    assert!(d.hairline.is_some_and(|q| q > x), "{x} -> {:?}", d.hairline);
    assert_ne!(d.readout.as_deref(), Some(readout.as_str()), "the readout is the pinned point's");
    let ring = h.state().main_plot.drawn.probe;
    h.input_mut().events.push(egui::Event::PointerMoved(at + egui::vec2(-30.0, 3.0)));
    h.run_steps(2);
    assert_eq!(h.state().trace.drawn.hairline, d.hairline, "pinned, the hairline stays as the pointer moves");
    assert_eq!(h.state().main_plot.drawn.probe, ring);
    // It stays when the pointer leaves.
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(area.center().x, 900.0)));
    h.run_steps(2);
    assert!(h.state().trace.drawn.hairline.is_some(), "pinned");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(h.state().probe.pinned().is_none() && h.state().trace.drawn.hairline.is_none(), "Esc lets go");
    // The side names are the presets.
    let nose = d.names[1].0;
    click_at(&mut h, nose.center().x, nose.center().y);
    h.run_steps(2);
    let d = h.state().trace.drawn.clone();
    assert!(d.view.0 > 0.2 && d.view.1 < 0.8, "{:?}", d.view);
    assert_eq!(d.names.iter().filter(|n| n.2).map(|n| n.1.as_str()).collect::<Vec<_>>(), ["Nose"], "{:?}", d.names);
    let whole = d.whole.expect("Whole outline while zoomed");
    assert!(d.labels.iter().any(|l| l.1 == "0.05"), "{:?}", d.labels);
    shot(&mut h, "t_nose");
    click_at(&mut h, whole.center().x, whole.center().y);
    h.run_steps(2);
    assert_eq!(h.state().trace.drawn.view, (0.0, 1.0));
    // F6 twice: the profile, then the trace; 1 the upper side, 0 back.
    click_at(&mut h, area.center().x, 900.0);
    key(&mut h, egui::Key::F6, egui::Modifiers::NONE);
    key(&mut h, egui::Key::F6, egui::Modifiers::NONE);
    let id = h.state().trace.drawn.id.unwrap();
    assert!(h.ctx.memory(|m| m.has_focus(id)), "F6 again gives the trace the keys");
    key(&mut h, egui::Key::Num1, egui::Modifiers::NONE);
    h.run_steps(1);
    let upper = h.state().trace.drawn.view;
    assert!(upper.0 == 0.0 && upper.1 < 0.5, "{upper:?}");
    key(&mut h, egui::Key::Num0, egui::Modifiers::NONE);
    h.run_steps(1);
    assert_eq!(h.state().trace.drawn.view, (0.0, 1.0));
    // Home and Right pin the first data point and the next.
    key(&mut h, egui::Key::Home, egui::Modifiers::NONE);
    key(&mut h, egui::Key::ArrowRight, egui::Modifiers::NONE);
    assert!(h.state().probe.pinned().is_some());
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    // The wheel zooms about the pointer; a drag pans; a double-click
    // returns to the whole outline.
    h.input_mut().events.push(egui::Event::PointerMoved(area.center()));
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 3.0),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(2);
    let zoomed = h.state().trace.drawn.view;
    assert!(zoomed.1 - zoomed.0 < 0.5, "{zoomed:?}");
    drag(&mut h, area.center(), area.center() + egui::vec2(100.0, 0.0));
    let panned = h.state().trace.drawn.view;
    assert!(panned.0 < zoomed.0, "{zoomed:?} -> {panned:?}");
    double_click_at(&mut h, area.center().x, area.center().y);
    h.run_steps(2);
    assert_eq!(h.state().trace.drawn.view, (0.0, 1.0));
    // The context menu: the profile zooms to a tenth of the chord there.
    let before = h.state().main_plot.view.shown.unwrap();
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(1);
    let item = rects_of(&h, crate::trace::SHOW_ON_PROFILE).into_iter().next().expect("the context menu");
    shot(&mut h, "t_context_menu");
    click_at(&mut h, item.center().x, item.center().y);
    h.run_steps(3);
    let shown = h.state().main_plot.view.shown.unwrap();
    assert!(!h.state().main_plot.view.follow && shown.width() < 0.15 * before.width(), "{before:?} -> {shown:?}");
}

/// Esc lets go of a pinned probe only while nothing else is open: a
/// column's drop-down in the log closes first, and the pin stays. A pin
/// stays when the trace is no longer drawn: the profile still rings it.
#[test]
fn the_trace_leaves_esc_to_a_popup() {
    let mut h = traced(1500.0, 950.0, false, 61);
    let (_, _, area) = h.state().trace.drawn.channels[0];
    click_at(&mut h, area.left() + 0.3 * area.width(), area.center().y);
    assert!(h.state().probe.pinned().is_some());
    let log = h.state().regions.log.unwrap();
    h.state_mut().open_column_popup(5, egui::Rect::from_min_size(log.min + egui::vec2(200.0, 40.0), egui::vec2(116.0, 25.0)));
    h.run_steps(3);
    assert!(h.state().explorer.popup_open());
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(1);
    assert!(!h.state().explorer.popup_open(), "Esc closes the drop-down");
    assert!(h.state().probe.pinned().is_some(), "and leaves the pin");
    // Hidden in View > Trace, the trace is gone and the pin stays.
    h.state_mut().trace.set(crate::trace::Channel::Deviation, false);
    h.state_mut().trace.set(crate::trace::Channel::Curvature, false);
    h.run_steps(2);
    assert!(h.state().trace.drawn.id.is_none(), "the trace is not drawn");
    assert!(h.state().probe.pinned().is_some() && h.state().main_plot.drawn.probe.is_some(), "the profile rings the pinned probe");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(h.state().probe.pinned().is_none() && h.state().main_plot.drawn.probe.is_none(), "Esc lets go");
}

/// The browser has no least window: on a page narrower than the settings
/// column and the trace's gutters the trace is not drawn, and the wheel
/// over its place does nothing (f32::clamp of an empty range panicked).
#[test]
fn a_very_narrow_page_draws_no_trace() {
    let mut h = harness_of(380.0, 900.0);
    h.state_mut().new_naca_airfoil("2412", 61, true);
    h.run_steps(3);
    let place = h.state().regions.trace.expect("the trace's place");
    assert!(place.width() < 52.0, "{place:?}");
    assert!(h.state().trace.drawn.id.is_none(), "not drawn");
    for at in [place.center(), egui::pos2(place.center().x, place.bottom() - 10.0)] {
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 3.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(2);
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
            h.run_steps(1);
        }
    }
    assert_eq!(h.state().trace.drawn.view, (0.0, 0.0), "nothing drawn, nothing zoomed");
}

/// The trace's side names stand at fixed places of the outline: "Upper
/// side" and "Lower side" where their side passes x/c 0.5, "Nose" on the
/// "0" tick, before a fit, frame after frame while one runs and with the
/// fit shown, on a NACA 2412 and a thick, more cambered 4424.
/// Zoomed, a name stays as near its place as the part of its stretch in
/// view holds it, left of Whole outline.
#[test]
fn the_traces_side_names_stand_at_mid_chord_and_the_nose() {
    use spline_airfoil_designer::geometry::{leading_edge, ChordFrame, Place};
    // Where x/c 0.5 is on screen on each side (upper, lower): between the
    // two data points nearest the nose that straddle it, by the hairline
    // at each of them, pinned.
    let mid_chord = |h: &mut Harness<'static, App>| {
        let data = h.state().airfoil.as_ref().unwrap().coordinates.clone();
        let frame = ChordFrame::of(&data);
        let x: Vec<f64> = data.iter().map(|q| frame.along(*q)).collect();
        let Ok(Place::Point(le)) = leading_edge(&data) else { panic!("a nose point") };
        let straddle = |j: usize| (x[j] - 0.5) * (x[j + 1] - 0.5) <= 0.0;
        let upper = (0..le).rev().find(|&j| straddle(j)).unwrap();
        let lower = (le..data.len() - 1).find(|&j| straddle(j)).unwrap();
        let mut at = |i: usize| {
            h.state_mut().probe.pin = Some((i, None));
            h.run_steps(3);
            h.state().trace.drawn.hairline.expect("the pinned hairline")
        };
        let mut between = |j: usize| {
            let t = ((x[j] - 0.5) / (x[j] - x[j + 1])) as f32;
            let (a, b) = (at(j), at(j + 1));
            a + t * (b - a)
        };
        let places = (between(upper), between(lower));
        h.state_mut().probe.pin = None;
        h.run_steps(3);
        places
    };
    // The names' centres (upper, nose, lower), each on its anchor, the
    // nose's on the "0" tick.
    let names = |h: &Harness<'static, App>, when: &str| {
        let d = &h.state().trace.drawn;
        assert_eq!(d.names.iter().map(|n| n.1.as_str()).collect::<Vec<_>>(), crate::trace::SIDE_NAMES, "{when}");
        let centres: Vec<f32> = d.names.iter().map(|n| n.0.center().x).collect();
        for (c, a) in centres.iter().zip(&d.anchors) {
            assert!((c - a).abs() < 0.5, "{when}: a name at {c}, its anchor at {a}");
        }
        let zero = d.labels.iter().find(|(_, t)| t == "0").map(|l| l.0).expect("a 0 tick");
        assert!((centres[1] - zero).abs() < 1.0, "{when}: Nose at {}, 0 at {zero}", centres[1]);
        (centres[0], centres[1], centres[2])
    };
    for (code, per_side) in [("2412", 81), ("4424", 81)] {
        let mut h = harness_of(1500.0, 950.0);
        h.state_mut().new_naca_airfoil(code, per_side, true);
        h.run_steps(3);
        // Before a fit, on the data's own outline.
        let (upper, _, lower) = names(&h, &format!("{code} before a fit"));
        let (u, l) = mid_chord(&mut h);
        assert!((upper - u).abs() < 1.0 && (lower - l).abs() < 1.0, "{code} before a fit: {upper} {lower}, x/c 0.5 at {u} {l}");
        shot(&mut h, &format!("side_names_{code}_data"));
        // While the fit runs (a tolerance search, many steps), each live
        // step: the names stay put. From 25 control points a section, whose
        // steps all follow the outline closely: a step of far fewer (from
        // 10, the default) is a curve of other lengths, whose x/c 0.5 is
        // at another station.
        {
            let app = h.state_mut();
            app.settings.tolerance_goal = true;
            app.settings.auto_tolerance = false;
            app.settings.tolerance = 1e-6;
            app.settings.control_points.value.set(25);
        }
        h.run_steps(2);
        h.state_mut().on_fit();
        if until_a_live_step(&mut h) {
            let mut seen = vec![names(&h, &format!("{code} fitting"))];
            shot(&mut h, &format!("side_names_{code}_fitting"));
            let mut generation = h.state().main_plot.generation();
            for _ in 0..400 {
                h.step();
                if !h.state().fitting() {
                    break;
                }
                if h.state().main_plot.generation() != generation && h.state().trace.drawn.names.len() == 3 {
                    generation = h.state().main_plot.generation();
                    seen.push(names(&h, &format!("{code} fitting")));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(seen.len() >= 2, "{code}: steps of the search seen: {seen:?}");
            for w in seen.windows(2) {
                let ((a0, a1, a2), (b0, b1, b2)) = (w[0], w[1]);
                assert!((a0 - b0).abs() < 1.0 && (a1 - b1).abs() < 1.0 && (a2 - b2).abs() < 1.0, "{code}: the names moved from {:?} to {:?}", w[0], w[1]);
            }
        }
        finish(&mut h);
        h.run_steps(3);
        // The fit shown.
        let (upper, _, lower) = names(&h, &format!("{code} fitted"));
        let (u, l) = mid_chord(&mut h);
        assert!((upper - u).abs() < 1.0 && (lower - l).abs() < 1.0, "{code} fitted: {upper} {lower}, x/c 0.5 at {u} {l}");
        shot(&mut h, &format!("side_names_{code}_fitted"));
        // Zoomed into the upper side's first stretch, its x/c 0.5 out of
        // view to the right: the name as far right as Whole outline leaves.
        h.state_mut().set_motion(0, 0);
        let (_, _, area) = h.state().trace.drawn.channels[0];
        let at = egui::pos2(area.left() + 4.0, area.center().y);
        for _ in 0..3 {
            h.input_mut().events.push(egui::Event::PointerMoved(at));
            h.run_steps(1);
            h.input_mut().events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 3.0),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            h.run_steps(3);
        }
        h.run_steps(3);
        let d = h.state().trace.drawn.clone();
        let whole = d.whole.expect("zoomed");
        let k = d.names.iter().position(|n| n.1 == "Upper side").expect("Upper side in view");
        let (text, anchor) = (d.names[k].0, d.anchors[k]);
        assert!(anchor > area.right(), "{code}: x/c 0.5 out of view, at {anchor}");
        assert!(text.left() >= area.left() && text.right() < whole.left(), "{code}: {text:?} inside, before {whole:?}");
        assert!(whole.left() - text.right() <= crate::theme::size::LABEL_GAP + 0.5, "{code}: as near its anchor as fits: {text:?} {whole:?}");
        shot(&mut h, &format!("side_names_{code}_zoomed"));
    }
}

/// A file listed clockwise has its side names at x/c 0.5 of their own
/// sides too ("Lower side" then on the left), "Nose" on the 0 tick; and
/// zooming in and out about the axis, at each step every name drawn stays
/// inside the axis, apart from the others and left of Whole outline.
#[test]
fn a_clockwise_outlines_side_names_stand_at_mid_chord_and_stay_in_view_as_it_zooms() {
    use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
    use spline_airfoil_designer::Vec2;
    let points: Vec<Vec2> = Naca4::new("4424", true).unwrap().points(81).into_iter().rev().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    let mut h = harness_of(1500.0, 950.0);
    assert!(h.state_mut().set_airfoil(points.clone(), "naca4424_cw", "NACA 4424", 6, "", "Created"));
    h.run_steps(3);
    // The data points either side of x/c 0.5 on each side, nearest the
    // nose: the lower side's (y < 0) first, then the upper side's.
    let data = h.state().airfoil.as_ref().unwrap().coordinates.clone();
    assert_eq!(data, points, "kept in the file's order");
    let frame = spline_airfoil_designer::geometry::ChordFrame::of(&data);
    let xc: Vec<f64> = data.iter().map(|q| frame.along(*q)).collect();
    let Ok(spline_airfoil_designer::geometry::Place::Point(le)) = spline_airfoil_designer::geometry::leading_edge(&data) else { panic!("a nose point") };
    let straddle = |j: usize| (xc[j] - 0.5) * (xc[j + 1] - 0.5) <= 0.0;
    let first = (0..le).rev().find(|&j| straddle(j)).unwrap();
    let second = (le..points.len() - 1).find(|&j| straddle(j)).unwrap();
    let at = |h: &mut Harness<'static, App>, j: usize| {
        let mut x = |i: usize| {
            h.state_mut().probe.pin = Some((i, None));
            h.run_steps(3);
            h.state().trace.drawn.hairline.expect("the pinned hairline")
        };
        let t = ((xc[j] - 0.5) / (xc[j] - xc[j + 1])) as f32;
        let (a, b) = (x(j), x(j + 1));
        a + t * (b - a)
    };
    let (first_x, second_x) = (at(&mut h, first), at(&mut h, second));
    h.state_mut().probe.pin = None;
    h.run_steps(3);
    assert!(points[first].y < 0.0 && points[second].y > 0.0, "listed clockwise: the lower side first");
    let d = h.state().trace.drawn.clone();
    let centre = |name: &str| d.names.iter().find(|n| n.1 == name).map(|n| n.0.center().x).unwrap_or_else(|| panic!("{name} drawn"));
    let zero = d.labels.iter().find(|(_, t)| t == "0").map(|l| l.0).expect("a 0 tick");
    assert!((centre("Lower side") - first_x).abs() < 1.0, "Lower side at {}, x/c 0.5 at {first_x}", centre("Lower side"));
    assert!((centre("Upper side") - second_x).abs() < 1.0, "Upper side at {}, x/c 0.5 at {second_x}", centre("Upper side"));
    assert!((centre("Nose") - zero).abs() < 1.0, "Nose at {}, 0 at {zero}", centre("Nose"));
    shot(&mut h, "side_names_4424_cw");
    // Zoomed in and out about several places of the axis.
    h.state_mut().set_motion(0, 0);
    let (_, _, area) = h.state().trace.drawn.channels[0];
    let mut zoomed_names = 0;
    for share in [0.02, 0.3, 0.5, 0.55, 0.8, 0.98] {
        let at = egui::pos2(area.left() + share * area.width(), area.center().y);
        for delta in [2.0, 2.0, 2.0, 2.0, 2.0, -3.0, -3.0, -3.0, -3.0] {
            h.input_mut().events.push(egui::Event::PointerMoved(at));
            h.run_steps(1);
            h.input_mut().events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, delta),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            h.run_steps(2);
            let d = &h.state().trace.drawn;
            let mut texts: Vec<egui::Rect> = d.names.iter().map(|n| n.0).collect();
            texts.sort_by(|a, b| a.left().total_cmp(&b.left()));
            for t in &texts {
                assert!(t.left() >= area.left() - 0.5 && t.right() <= area.right() + 0.5, "at {share}: {t:?} inside {area:?}");
                if let Some(w) = d.whole {
                    assert!(t.right() < w.left(), "at {share}: {t:?} left of {w:?}");
                    zoomed_names += 1;
                }
            }
            for pair in texts.windows(2) {
                assert!(pair[0].right() <= pair[1].left() + 0.5, "at {share}: the names apart, {pair:?}");
            }
        }
    }
    assert!(zoomed_names > 10, "names seen zoomed: {zoomed_names}");
}

/// The trace's states: before a fit the deviation channel holds its one
/// line and the curvature channel the data's own curvature; a cancelled
/// run's curvature is long-dashed under "Deviation of the last step"; a
/// failed fit leaves one line in each channel (and the verdict "Failed").
#[test]
fn the_trace_states() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    let d = h.state().trace.drawn.clone();
    assert_eq!(d.messages, [crate::trace::NOT_FITTED]);
    assert!(d.data_dots > 100 && d.curvature_points == 0 && d.junctions.is_empty());
    assert_eq!(d.names.len(), 3, "the data's own side names");
    shot(&mut h, "t_not_fitted");
    // Whatever the comb's quantity, before a fit the channel shows (and
    // says) the data's own curvature, the one quantity there is.
    h.state_mut().main_plot.comb.quantity = 1;
    h.run_steps(2);
    let d = h.state().trace.drawn.clone();
    assert_eq!((d.titles[1].as_str(), d.quantity), ("Curvature (κ)", 0));
    assert!(d.data_dots > 100);
    h.state_mut().main_plot.comb.quantity = 0;
    // Cancelled after a step.
    h.state_mut().on_fit();
    assert!(until_a_live_step(&mut h), "a step shows before the fit ends");
    h.state_mut().on_cancel();
    finish(&mut h);
    h.run_steps(3);
    if h.state().fit.as_ref().is_some_and(|f| f.cancelled) {
        let d = h.state().trace.drawn.clone();
        assert_eq!(d.titles[0], "Deviation of the last step");
        assert!(d.dashed && d.stems + d.bands > 0);
        shot(&mut h, "t_cancelled");
    }
    // Failed.
    h.state_mut().fail("The fit failed: section 1 has 4 points, too few for its end conditions");
    h.state_mut().show_failure("section 1 has 4 points, too few for its end conditions".into());
    h.run_steps(3);
    let d = h.state().trace.drawn.clone();
    assert_eq!(d.messages, [crate::trace::FAILED, crate::trace::FAILED]);
    assert!(d.stems == 0 && d.curvature_points == 0);
    assert_eq!(h.state().verdict().map(|v| v.short), Some("Failed".to_string()));
    assert!(h.query_all_by_label_contains("The fit failed: section 1 has 4 points").next().is_some());
    // No run is shown: nothing exports or saves the one shown before, the
    // state line compares with nothing, the log marks none.
    assert!(h.state().fit.is_none() && h.state().projects.shown_run.is_none());
    assert!(h.query_by_label("No run shown").is_some());
    // The hairline says only where it is.
    let (_, _, area) = d.channels[0];
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(area.left() + 0.2 * area.width(), area.center().y)));
    h.run_steps(2);
    let readout = h.state().trace.drawn.readout.clone().expect("a readout");
    assert!(readout.ends_with("upper side"), "{readout}");
    shot(&mut h, "t_failed");
    // Another fit ends the failure.
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    assert!(h.state().fit_failed().is_none() && h.state().trace.drawn.messages.is_empty());
}

/// While a fit runs the trace is live: each step's stems, the curvature
/// line long-dashed, no worst tag until the end. A fixed count has no
/// corridor; a tolerance search keeps its corridor where it is while the
/// refits replace the stems; a sweep draws each fit's steps.
#[test]
fn the_trace_is_live_while_fitting() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    // A fixed count.
    h.state_mut().on_fit();
    assert!(until_a_live_step(&mut h), "a step of the fixed count");
    let d = h.state().trace.drawn.clone();
    assert!(d.dashed && d.corridor.is_empty() && d.worst.is_none(), "{d:?}");
    // The junction keeps its chip while the fit runs: the continuity it
    // is fitted with.
    assert_eq!(d.junctions.iter().map(|j| j.1.as_str()).collect::<Vec<_>>(), ["G3"]);
    shot(&mut h, "t_live_fixed");
    finish(&mut h);
    h.run_steps(2);
    assert!(h.state().trace.drawn.worst.is_some() && !h.state().trace.drawn.dashed);
    // A tolerance search: the corridor stays.
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-6;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    assert!(until_a_live_step(&mut h), "a step of the search");
    let first = h.state().trace.drawn.clone();
    assert_eq!(first.corridor.len(), 2);
    assert!(first.legend.iter().any(|l| l == "Tolerance 1e-06"), "{:?}", first.legend);
    // A step needs nothing of the user: no alert while the search runs,
    // however far its early refits stand beyond the corridor.
    assert_eq!(first.beyond, 0);
    let generation = h.state().main_plot.generation();
    for _ in 0..400 {
        h.step();
        if !h.state().fitting() || h.state().main_plot.generation() > generation + 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    if h.state().fitting() {
        assert_eq!(h.state().trace.drawn.corridor, first.corridor, "the corridor stays where it is");
    }
    shot(&mut h, "t_live_search");
    finish(&mut h);
    // A sweep of the control points.
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = false;
        app.settings.control_points.value.set(20);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(22);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    assert!(until_a_live_step(&mut h), "a step of the sweep");
    assert!(h.state().trace.drawn.dashed);
    shot(&mut h, "t_live_sweep");
    finish(&mut h);
}

/// The trace keeps up with a fit without slowing it: in the Detailed live
/// mode (where the solver waits for each step to be drawn) its stems follow
/// every step, from the step's own foot points, while the outline's shape
/// (the stations, the curvature's reference, the axis) is measured at most
/// ten times a second.
#[test]
fn the_trace_keeps_up_with_a_detailed_fit() {
    let mut h = harness();
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    let shapes = h.state().trace.shapes;
    let start = std::time::Instant::now();
    h.state_mut().on_fit();
    let mut steps = 0;
    let mut generation = h.state().main_plot.generation();
    while h.state().fitting() && start.elapsed() < Duration::from_secs(60) {
        h.step();
        let app = h.state();
        if app.fitting() && app.main_plot.has_curve() && app.main_plot.generation() != generation {
            generation = app.main_plot.generation();
            steps += 1;
            assert_eq!(app.trace.drawn.generation, generation, "the stems are of the step on the profile");
        }
    }
    let elapsed = start.elapsed().as_millis() as usize;
    let measured = h.state().trace.shapes - shapes;
    finish(&mut h);
    assert!(steps > 5, "{steps} steps");
    assert!(measured <= elapsed / 100 + 3, "{measured} shapes in {elapsed} ms of {steps} steps");
}

/// Where the trace does not fit under the profile it is the title row's
/// Trace tab, after Profile, so it is one click away; there it takes the
/// sheet. Hiding the log gives the sheet room for it under the profile
/// again, and the tab goes.
#[test]
fn a_trace_that_does_not_fit_is_a_tab() {
    let mut h = traced(911.0, 512.0, false, 61);
    let r = h.state().regions;
    assert!(r.trace.is_none() && r.trace_tab);
    let tabs: Vec<f32> = crate::sheet::SHEET_TABS
        .iter()
        .map(|t| rects_of(&h, t).into_iter().find(|q| r.title.contains_rect(*q)).unwrap_or_else(|| panic!("{t} in the title row")).left())
        .collect();
    assert!(tabs.windows(2).all(|w| w[0] < w[1]), "Profile, Trace, Report, Points: {tabs:?}");
    let trace = rects_of(&h, "Trace").into_iter().find(|q| r.title.contains_rect(*q)).unwrap();
    click_at(&mut h, trace.center().x, trace.center().y);
    h.run_steps(2);
    assert_eq!(h.state().sheet_tab, crate::sheet::TAB_TRACE);
    let r = h.state().regions;
    let shown = r.trace.expect("the Trace tab shows the trace");
    assert_eq!(shown.top(), r.title.bottom());
    let d = h.state().trace.drawn.clone();
    assert_eq!(d.channels.len(), 2);
    assert!(d.stems + d.bands > 0 && d.worst.is_some());
    shot(&mut h, "t_tab_911");
    // F6 gives the trace the keys here, where it is the only plot drawn.
    key(&mut h, egui::Key::F6, egui::Modifiers::NONE);
    let id = h.state().trace.drawn.id.unwrap();
    assert!(h.ctx.memory(|m| m.has_focus(id)), "F6 in the Trace tab");
    key(&mut h, egui::Key::End, egui::Modifiers::NONE);
    assert!(h.state().probe.pinned().is_some(), "its keys work");
    // "Show this place on the profile" turns the sheet to the profile.
    let (_, _, area) = d.channels[0];
    let at = area.center();
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(1);
    let item = rects_of(&h, crate::trace::SHOW_ON_PROFILE).into_iter().next().expect("the context menu");
    click_at(&mut h, item.center().x, item.center().y);
    h.run_steps(3);
    assert_eq!(h.state().sheet_tab, crate::sheet::TAB_PROFILE, "the profile shows the place");
    assert!(!h.state().main_plot.view.follow);
    assert!(h.state().probe.pinned().is_some(), "the pin stays where the trace is not drawn");
    assert!(h.state().main_plot.drawn.probe.is_some(), "and the profile rings it");
    h.state_mut().set_sheet_tab(crate::sheet::TAB_TRACE);
    h.run_steps(2);
    // The log hidden: a sheet of 458, the trace under the profile.
    h.state_mut().set_explorer_visible(false);
    h.run_steps(3);
    let r = h.state().regions;
    assert!(!r.trace_tab && r.trace.is_some_and(|t| t.top() == r.legend.bottom()));
    assert_eq!(h.state().sheet_tab, crate::sheet::TAB_PROFILE);
    assert_eq!(r.profile.height(), r.sheet.height() - 60.0 - 158.0, "two channels of 64");
    shot(&mut h, "t_911_no_log");
}

/// View > Trace chooses the channels. One alone takes the trace; with
/// neither, the trace is gone and the log takes its rows (23 at 1500 x
/// 950). A sheet too short for both keeps the one chosen last.
#[test]
fn view_trace_chooses_the_channels() {
    use crate::trace::Channel;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 61, true);
    h.run_steps(3);
    let log = h.state().regions.log.unwrap().height();
    // Alt+V, A opens Trace, D turns Deviation off.
    key(&mut h, egui::Key::V, egui::Modifiers::ALT);
    key(&mut h, egui::Key::A, egui::Modifiers::NONE);
    h.run_steps(3);
    shot(&mut h, "t_view_trace_menu");
    key(&mut h, egui::Key::D, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(!h.state().trace.deviation && h.state().trace.curvature);
    assert_eq!(h.state().trace.drawn.channels.iter().map(|c| c.0).collect::<Vec<_>>(), [Channel::Curvature]);
    assert_eq!(h.state().regions.trace.unwrap().height(), 64.0 + 30.0);
    h.state_mut().trace.set(Channel::Curvature, false);
    h.run_steps(3);
    let r = h.state().regions;
    assert!(r.trace.is_none() && !r.trace_tab);
    let rows = (r.log.unwrap().height() - crate::theme::size::LOG_FIXED) / crate::theme::size::ROW_HEIGHT;
    assert_eq!((log, rows), (424.0, 23.0));
    // Both again, the curvature chosen last, in a sheet of 300: it alone.
    h.state_mut().trace.set(Channel::Deviation, true);
    h.state_mut().trace.set(Channel::Curvature, true);
    let body = h.state().regions.body;
    h.state_mut().log_height = Some(body.height() - 300.0 - 1.0);
    h.run_steps(3);
    assert_eq!(h.state().regions.sheet.height(), 300.0);
    assert_eq!(h.state().trace.drawn.channels.iter().map(|c| c.0).collect::<Vec<_>>(), [Channel::Curvature]);
    shot(&mut h, "t_one_channel");
}

/// The rule above the trace sets each channel's height (Logbook, section
/// 6): dragged, the channels share the room down to the axis row and the
/// profile gives it, the log keeps its height, and the height is
/// remembered; a double-click gives the steps back. It is kept within 48
/// and what leaves the sheet its minimum, and a channel turned off leaves
/// the other at the user's height.
#[test]
fn the_trace_rule_is_dragged() {
    use crate::theme::size;
    use crate::trace::Channel;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 61, true);
    h.run_steps(3);
    let r = h.state().regions;
    let (trace, log, profile) = (r.trace.unwrap(), r.log.unwrap().height(), r.profile.height());
    assert_eq!(trace.height(), 2.0 * 64.0 + 30.0);
    let rule = r.trace_rule.expect("a rule above the trace");
    assert_eq!((rule.top(), rule.height(), rule.x_range()), (trace.top(), 1.0, trace.x_range()));
    let channel = |h: &Harness<'static, App>| {
        let d = &h.state().trace.drawn;
        let hs: Vec<f32> = d.channels.iter().map(|(_, title, area)| area.bottom() - title.top()).collect();
        assert!(hs.windows(2).all(|w| w[0] == w[1]), "{hs:?}");
        hs[0]
    };
    // Up by 60: each channel takes half the room down to the axis row.
    let x = rule.center().x;
    let to = rule.center().y - 60.0;
    drag(&mut h, egui::pos2(x, rule.center().y), egui::pos2(x, to));
    h.run_steps(2);
    let want = ((r.sheet.bottom() - to - size::TRACE_AXIS) / 2.0).floor();
    let r = h.state().regions;
    assert_eq!(channel(&h), want);
    assert_eq!(r.trace.unwrap().height(), 2.0 * want + 30.0);
    assert_eq!(r.profile.height(), profile - 2.0 * (want - 64.0), "the profile gives the room");
    assert_eq!(r.log.unwrap().height(), log, "the log keeps its height");
    assert_eq!(h.state().store.float("panels/trace_height", 0.0) as f32, want);
    assert_eq!(r.trace_rule.unwrap().top(), r.trace.unwrap().top());
    shot(&mut h, "t_rule_dragged");
    // A double-click: the steps again.
    let y = r.trace_rule.unwrap().center().y;
    double_click_at(&mut h, x, y);
    h.run_steps(3);
    assert_eq!((channel(&h), h.state().regions.profile.height()), (64.0, profile));
    assert_eq!(h.state().store.float("panels/trace_height", 0.0), -1.0);
    // Down past the window's edge: kept as the least, 48.
    let y = h.state().regions.trace_rule.unwrap().center().y;
    drag(&mut h, egui::pos2(x, y), egui::pos2(x, 2000.0));
    h.run_steps(2);
    assert_eq!(channel(&h), 48.0);
    assert_eq!(h.state().store.float("panels/trace_height", 0.0) as f32, 48.0);
    // Up past the top: the sheet keeps its minimum (the title row, the
    // legend strip and a profile).
    let y = h.state().regions.trace_rule.unwrap().center().y;
    drag(&mut h, egui::pos2(x, y), egui::pos2(x, 0.0));
    h.run_steps(2);
    let r = h.state().regions;
    let most = crate::trace::channel_range(r.sheet.height(), 2).1;
    assert_eq!(channel(&h), most);
    assert!(r.sheet.height() - r.trace.unwrap().height() >= size::SHEET_MIN_HEIGHT, "{r:?}");
    assert!(r.profile.height() >= size::SHEET_MIN_HEIGHT - 2.0 * size::BAR_HEIGHT);
    assert_eq!(r.log.unwrap().height(), log);
    // Back to 100 by hand; with the deviation off, the curvature alone at 100.
    h.state_mut().trace_height = Some(100.0);
    h.state_mut().trace.set(Channel::Deviation, false);
    h.run_steps(3);
    assert_eq!(h.state().trace.drawn.channels.iter().map(|c| c.0).collect::<Vec<_>>(), [Channel::Curvature]);
    assert_eq!(channel(&h), 100.0);
}

/// The chevron at the right end of the legend strip folds the trace and
/// unfolds it again ("Hide the trace", "Show the trace"): folded, it is
/// neither drawn nor a tab and the profile takes its room, the log keeps
/// its height, View > Trace keeps its channels and F6 skips it; it is
/// remembered. A channel turned on in View > Trace unfolds it. With no
/// channel on there is no chevron.
#[test]
fn the_trace_folds_and_unfolds() {
    use crate::trace::Channel;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 61, true);
    h.run_steps(3);
    let r = h.state().regions;
    let (trace, log, profile) = (r.trace.unwrap().height(), r.log.unwrap().height(), r.profile.height());
    let chevron = h.get_by_label(crate::sheet::HIDE_TRACE).rect();
    assert!(r.legend.contains_rect(chevron), "{chevron:?} in the strip {:?}", r.legend);
    let arrow = rects_of(&h, "Deviation settings").into_iter().find(|q| r.legend.contains(q.center())).unwrap();
    assert!(chevron.left() > arrow.right(), "after the last arrow");
    h.get_by_label(crate::sheet::HIDE_TRACE).click();
    h.run_steps(3);
    let r = h.state().regions;
    assert!(r.trace.is_none() && !r.trace_tab && r.trace_rule.is_none());
    assert_eq!(r.legend.bottom(), r.sheet.bottom());
    assert_eq!(r.profile.height(), profile + trace, "the profile takes the trace's room");
    assert_eq!(r.log.unwrap().height(), log, "the log keeps its height");
    assert!(h.state().trace_folded && h.state().store.bool("panels/trace_folded", false));
    assert!(h.state().trace.drawn.id.is_none(), "F6 and Z skip it");
    assert!(h.state().trace.deviation && h.state().trace.curvature, "View > Trace keeps its channels");
    shot(&mut h, "t_folded");
    h.get_by_label(crate::sheet::SHOW_TRACE).click();
    h.run_steps(3);
    let r = h.state().regions;
    assert_eq!((r.trace.unwrap().height(), r.profile.height(), r.log.unwrap().height()), (trace, profile, log));
    shot(&mut h, "t_unfolded");
    assert!(!h.state().store.bool("panels/trace_folded", true));
    // Folded, a channel turned on in View > Trace unfolds it.
    h.state_mut().trace.set(Channel::Curvature, false);
    h.get_by_label(crate::sheet::HIDE_TRACE).click();
    h.run_steps(2);
    key(&mut h, egui::Key::V, egui::Modifiers::ALT);
    key(&mut h, egui::Key::A, egui::Modifiers::NONE);
    h.run_steps(2);
    key(&mut h, egui::Key::C, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().trace.curvature && !h.state().trace_folded);
    assert_eq!(h.state().regions.trace.map(|t| t.height()), Some(trace));
    // With no channel on there is nothing to fold.
    h.state_mut().trace.set(Channel::Deviation, false);
    h.state_mut().trace.set(Channel::Curvature, false);
    h.run_steps(2);
    assert!(h.query_by_label(crate::sheet::HIDE_TRACE).is_none() && h.query_by_label(crate::sheet::SHOW_TRACE).is_none());
    // At 911 x 512, where the trace is a tab, folded it is not.
    let mut h = harness_of(911.0, 512.0);
    h.state_mut().new_naca_airfoil("2412", 61, true);
    h.run_steps(3);
    assert!(h.state().regions.trace_tab);
    h.get_by_label(crate::sheet::HIDE_TRACE).click();
    h.run_steps(3);
    let r = h.state().regions;
    assert!(!r.trace_tab && r.trace.is_none());
    assert!(rects_of(&h, "Trace").into_iter().all(|q| !r.title.contains_rect(q)), "no Trace tab");
    shot(&mut h, "t_folded_911");
}

/// The trace at the design's sizes, light and dark: before a fit, while a
/// fixed count and a search run, fitted, cancelled and failed; at 911 x
/// 512 in its tab.
#[test]
fn the_trace_at_the_design_sizes() {
    for (w, ht, dark) in [(1500.0, 950.0, false), (1500.0, 950.0, true), (1366.0, 768.0, false), (911.0, 512.0, false)] {
        let name = format!("{}_{w}", if dark { "dark" } else { "light" });
        let mut h = harness_of(w, ht);
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.state_mut().new_naca_airfoil("2412", 81, true);
        h.run_steps(3);
        let tab = |h: &mut Harness<'static, App>| {
            if h.state().regions.trace_tab {
                h.state_mut().set_sheet_tab(crate::sheet::TAB_TRACE);
                h.run_steps(2);
            }
        };
        tab(&mut h);
        shot(&mut h, &format!("d_{name}_1_not_fitted"));
        h.state_mut().on_fit();
        if until_a_live_step(&mut h) {
            tab(&mut h);
            shot(&mut h, &format!("d_{name}_2_fixed_running"));
        }
        finish(&mut h);
        {
            let app = h.state_mut();
            app.settings.tolerance_goal = true;
            app.settings.auto_tolerance = false;
            app.settings.tolerance = 2e-6;
        }
        h.run_steps(2);
        h.state_mut().on_fit();
        if until_a_live_step(&mut h) {
            tab(&mut h);
            shot(&mut h, &format!("d_{name}_3_search_running"));
        }
        finish(&mut h);
        h.run_steps(3);
        tab(&mut h);
        shot(&mut h, &format!("d_{name}_4_fitted"));
        {
            let app = h.state_mut();
            app.settings.tolerance_goal = false;
            app.settings.control_points.value.set(20);
            app.settings.control_points.toggle(true);
            app.settings.control_points.end.set(21);
        }
        h.run_steps(2);
        h.state_mut().on_fit();
        if until_a_live_step(&mut h) {
            tab(&mut h);
            shot(&mut h, &format!("d_{name}_5_sweep_running"));
        }
        finish(&mut h);
        h.state_mut().settings.control_points.toggle(false);
        h.run_steps(2);
        h.state_mut().on_fit();
        if until_a_live_step(&mut h) {
            h.state_mut().on_cancel();
        }
        finish(&mut h);
        h.run_steps(3);
        tab(&mut h);
        shot(&mut h, &format!("d_{name}_6_cancelled"));
        h.state_mut().fail("The fit failed: section 1 has 4 points, too few for its end conditions");
        h.state_mut().show_failure("section 1 has 4 points, too few for its end conditions".into());
        h.run_steps(3);
        tab(&mut h);
        shot(&mut h, &format!("d_{name}_7_failed"));
    }
}

/// A small project for the log: two airfoils, fits of a few control-point
/// counts, a tolerance search, and runs that need the user (a tolerance
/// missed, a fit cancelled, one that did not converge).
fn small_project(w: f32, ht: f32) -> Harness<'static, App> {
    let mut h = harness_of(w, ht);
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    for code in ["0012", "2412"] {
        h.state_mut().new_naca_airfoil(code, 61, true);
        h.run_steps(2);
        for count in [8, 10, 12] {
            h.state_mut().settings.control_points.value.set(count);
            h.run_steps(1);
            h.state_mut().on_fit();
            finish(&mut h);
        }
    }
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 5e-6;
        app.settings.control_points.value.set(10);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        let first = (*file.runs[0]).clone();
        let mut add = |change: &dyn Fn(&mut spline_airfoil_designer::project::Run)| {
            let mut run = first.clone();
            run.number = file.next_run;
            file.next_run += 1;
            change(&mut run);
            file.runs.push(std::sync::Arc::new(run));
        };
        add(&|r| r.optimization_config.tolerance = Some(1e-9));
        add(&|r| r.result.cancelled = true);
        add(&|r| r.result.converged = false);
        app.projects.touch();
        app.refresh_comparison();
    }
    h.run_steps(3);
    h
}

/// The log of section 7.4 in its views and states, at the design sizes:
/// `SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder>` saves each.
#[test]
fn the_log_in_its_views_and_states() {
    use egui_kittest::kittest::Queryable;
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().select_run(Row::Run(5));
    h.run_steps(3);
    for (name, w, ht, dark) in [("1500", 1500.0, 950.0, false), ("1500_dark", 1500.0, 950.0, true), ("1366", 1366.0, 768.0, false), ("911", 911.0, 512.0, false)] {
        h.set_size(egui::vec2(w, ht));
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        for (view, what) in [(0, "rows"), (1, "columns"), (2, "chart")] {
            h.state_mut().set_log_view(view);
            h.run_steps(4);
            shot(&mut h, &format!("log_{what}_{name}"));
        }
    }
    h.set_size(egui::vec2(1500.0, 950.0));
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.state_mut().set_log_view(0);
    h.run_steps(3);
    // The chart joins only a series (runs that differ in the control
    // points alone) and a search's fits; the runs that need the user are
    // the exceptions, the shown run is ringed.
    {
        let c = &h.state().comparison;
        assert_eq!(c.series.len(), 3, "naca0012's runs, naca2412's, the search's fits: {:?}", c.series);
        assert_eq!(c.exceptions.len(), 2, "the missed run and the one that did not converge");
        assert!(c.series.iter().all(|s| s.windows(2).all(|w| c.points[w[0]][0] <= c.points[w[1]][0])), "along x");
        let shown = h.state().projects.run(5).unwrap().spline_config.num_control_points as f64;
        assert_eq!(c.shown.map(|q| q[0]), Some(shown));
        assert!(!c.connected);
    }
    // The rows: results first, the gutter's lamps, the search closed.
    let table = h.state_mut().table();
    assert_eq!(table.order.len(), 2 + 6 + 3 + 1, "the airfoils' folders, open, the runs of their own, the search's one row");
    let heads: Vec<usize> = h.state().explorer.sections.iter().map(|(c, _)| *c).take(4).collect();
    let names: Vec<&str> = heads.iter().map(|&c| crate::runs::COLUMNS[c].name).collect();
    assert_eq!(names, ["Run", "Airfoil", "Max deviation", "RMS deviation"]);
    assert!(h.query_by_label("Search 1").is_some());
    // Opened, its fits follow it, indented.
    let search = h.state().projects.searches()[0].number;
    h.state_mut().toggle_search(search, true);
    h.run_steps(3);
    shot(&mut h, "log_search_open");
    let fits = h.state().projects.runs().iter().filter(|r| r.search == Some(search)).count();
    assert_eq!(h.state_mut().table().order.len(), 12 + fits);
    // Filtered: a column's filter and a comparison as tokens, and Not.
    {
        let app = h.state_mut();
        let column = crate::runs::column_named("Control points").unwrap();
        app.explorer.filters.excluded.insert(column, ["8".to_string()].into());
        app.explorer.filters.comparisons = crate::runs::parse_filter(">1e-6");
        app.explorer.filters.invert = true;
        app.explorer.forget_points();
        app.refresh_comparison();
    }
    h.run_steps(3);
    shot(&mut h, "log_filtered_not");
    for token in ["Not", "Control points: not 8", "RMS deviation > 1e-06"] {
        assert!(h.query_by_label(token).is_some(), "the token {token}");
    }
    h.get_by_label("Remove Not").click();
    h.run_steps(3);
    assert!(!h.state().explorer.filters.invert);
    shot(&mut h, "log_filtered");
    // The column popup, under its head.
    let column = crate::runs::column_named("Max deviation").unwrap();
    let head = h.state().explorer.sections.iter().find(|(c, _)| *c == column).unwrap().1;
    h.state_mut().open_column_popup(column, head);
    h.run_steps(3);
    shot(&mut h, "log_popup");
    for part in ["Sort ascending", "Sort descending", "Clear filter", "Keep matching", "Add matching", "All values"] {
        assert!(h.query_by_label(part).is_some(), "the popup's {part}");
    }
    h.state_mut().explorer.close_popup();
    // Filters that hide every run: the sentence and Clear all filters.
    h.state_mut().explorer.filters.text = "nothing-matches-this".into();
    h.run_steps(3);
    shot(&mut h, "log_empty_filtered");
    assert!(h.query_by_label(crate::log::NO_AIRFOIL_MATCH_HINT).is_some());
    h.get_by_label("Clear all filters").click();
    h.run_steps(3);
    assert!(!h.state().explorer.filters.is_set() && !h.state().explorer.filters.invert);
    h.state_mut().set_log_view(2);
    h.state_mut().explorer.filters.text = "nothing-matches-this".into();
    h.state_mut().explorer.forget_points();
    h.state_mut().refresh_comparison();
    h.run_steps(3);
    shot(&mut h, "log_chart_empty_filtered");
    h.state_mut().set_log_view(0);
}

/// The log's empty states: no project, and an airfoil without runs.
#[test]
fn the_log_says_what_will_be_there() {
    use egui_kittest::kittest::Queryable;
    for (w, ht) in [(1500.0, 950.0), (911.0, 512.0)] {
        let mut h = harness_of(w, ht);
        h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
        h.run_steps(3);
        shot(&mut h, &format!("log_empty_no_project_{w}"));
        assert!(h.query_by_label(crate::log::NO_PROJECT_HINT).is_some());
        h.state_mut().new_naca_airfoil("2412", 61, true);
        h.run_steps(3);
        shot(&mut h, &format!("log_empty_no_runs_{w}"));
        assert!(h.query_by_label("Fit naca2412 (Ctrl+Enter) and its run appears here.").is_some());
        h.state_mut().set_log_view(2);
        h.run_steps(3);
        shot(&mut h, &format!("log_empty_chart_{w}"));
    }
}

/// The log's keys (Logbook section 7.4, Keys) and its tokens: R and C
/// choose the view, P pivots between Rows and Columns; Ctrl+F reaches the
/// filter, whose bare comparison becomes a token on Enter, which returns
/// to the log; Backspace at the
/// field's start takes the last token back; Ctrl+A selects every row and
/// Enter loads the one selected run's settings. The columns' menu hides
/// them (kept) and puts them back in the first order.
#[test]
fn the_log_has_its_keys_tokens_and_columns() {
    use egui_kittest::kittest::Queryable;
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().select_run(Row::Run(5));
    h.run_steps(3);
    let log_has_keys = |h: &Harness<'static, App>| h.ctx.memory(|m| m.has_focus(crate::log::table_focus()));
    assert!(log_has_keys(&h), "the log holds the keys by default");
    // P pivots the table, Rows to Columns and back; from the Chart it
    // gives Columns.
    let views = [(egui::Key::P, true, false), (egui::Key::P, false, false), (egui::Key::C, false, true), (egui::Key::P, true, false), (egui::Key::R, false, false)];
    for (k, columns_view, chart) in views {
        key(&mut h, k, egui::Modifiers::NONE);
        h.run_steps(2);
        assert_eq!((h.state().explorer.columns_view, h.state().explorer.chart), (columns_view, chart), "{k:?}");
        assert_eq!(h.state().store.bool("explorer/columns_view", false), columns_view);
    }
    // Ctrl+F, a comparison and a word, Enter: the comparison is a token,
    // and the Enter is the field's (it loads no run's settings).
    h.state_mut().settings.control_points.value.set(30);
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert!(!log_has_keys(&h), "the filter has them");
    h.input_mut().events.push(egui::Event::Text(">1e-6 varpro".into()));
    h.run_steps(2);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    {
        let filters = &h.state().explorer.filters;
        assert_eq!((filters.text.as_str(), filters.comparisons.len()), ("varpro", 1));
    }
    assert!(log_has_keys(&h), "Enter returns to the log");
    assert_eq!(h.state().settings.control_points.value.value, 30, "the settings stay: {}", h.state().status);
    assert!(h.query_by_label("RMS deviation > 1e-06").is_some());
    let table = h.state_mut().table();
    let count = format!("{} of 2 airfoils, 25 runs", table.airfoils_shown);
    assert!(table.passed < table.total && h.query_by_label(&count).is_some(), "{count}");
    // / comes back to the field (and types no /); Esc empties it, then
    // returns; at its start Backspace removes the token.
    key(&mut h, egui::Key::Slash, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().explorer.filters.text, "varpro");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().explorer.filters.text, "");
    assert!(!log_has_keys(&h), "the field keeps the keys");
    key(&mut h, egui::Key::Backspace, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().explorer.filters.comparisons.is_empty(), "the token went");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(log_has_keys(&h), "from an empty field Esc returns to the log");
    // Ctrl+A: every row; Enter loads the shown run's settings.
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().projects.selected.len(), h.state_mut().table().order.len());
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().status.starts_with("Applied the settings of run 5 "), "{}", h.state().status);
    h.state_mut().select_run(Row::Run(2));
    h.run_steps(2);
    h.state_mut().settings.control_points.value.set(30);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(h.state().settings.control_points.value.value, 10, "run 2's settings");
    // Columns: hidden (and kept), the Run column never; the first order.
    let tolerance = crate::runs::column_named("Tolerance").unwrap();
    h.state_mut().set_column_hidden(tolerance, true);
    h.state_mut().set_column_hidden(crate::runs::RUN_COLUMN, true);
    h.run_steps(2);
    let shown: Vec<usize> = h.state().explorer.sections.iter().map(|(c, _)| *c).collect();
    assert!(!shown.contains(&tolerance) && shown.first() == Some(&crate::runs::RUN_COLUMN), "{shown:?}");
    assert_eq!(h.state().store.string("explorer/hidden", ""), "Tolerance");
    h.state_mut().explorer.order.reverse();
    h.state_mut().reset_column_order();
    assert_eq!(h.state().explorer.order, crate::runs::default_order());
    // The Columns view's Only differences hides the rows that agree (Degree).
    h.state_mut().set_log_view(1);
    h.run_steps(2);
    let degree = crate::runs::column_named("Degree").unwrap();
    assert!(h.state().explorer.sections.iter().any(|(c, _)| *c == degree));
    h.get_by_label("Only differences").click();
    h.run_steps(3);
    assert!(h.state().explorer.only_differences && h.state().store.bool("explorer/only_differences", false));
    assert!(!h.state().explorer.sections.iter().any(|(c, _)| *c == degree), "every run has degree 5");
}

/// Copies of run 1 appended to the project as new runs (as a job of
/// several fits that finishes appends its runs).
fn append_runs(h: &mut Harness<'static, App>, count: usize) {
    let app = h.state_mut();
    let file = app.projects.file.as_mut().unwrap();
    let first = (*file.runs[0]).clone();
    for _ in 0..count {
        let mut run = first.clone();
        run.number = file.next_run;
        file.next_run += 1;
        file.runs.push(std::sync::Arc::new(run));
    }
    app.projects.touch();
    app.explorer.forget_points();
    app.refresh_comparison();
}

/// A column's condition is its filter (Logbook section 7.4, the column
/// popup): typed straight after the popup opens (the field has the keys),
/// kept with Enter, it says itself in its token and rules out every run it
/// does not match, those another filter hid when it was set and those
/// added since.
#[test]
fn a_column_condition_is_the_filter() {
    use egui_kittest::kittest::Queryable;
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().explorer.filters.text = "0012".into();
    h.run_steps(3);
    let column = crate::runs::column_named("Max deviation").unwrap();
    let head = h.state().explorer.sections.iter().find(|(c, _)| *c == column).unwrap().1;
    h.state_mut().open_column_popup(column, head);
    h.run_steps(3);
    h.input_mut().events.push(egui::Event::Text("<1e-12".into()));
    h.run_steps(2);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().explorer.popup.is_none());
    assert_eq!(h.state().explorer.filters.said.get(&column).map(String::as_str), Some("<1e-12"));
    assert!(h.query_by_label("Max deviation < 1e-12").is_some(), "the token says the condition");
    // The naca2412 runs the text hid when it was set are ruled out too.
    h.state_mut().explorer.filters.text.clear();
    h.run_steps(3);
    assert_eq!(h.state_mut().table().passed, 0);
    assert!(h.query_by_label(crate::log::NO_AIRFOIL_MATCH_HINT).is_some(), "no airfoil's folder holds a run that passes");
    // And so is a run added later.
    append_runs(&mut h, 1);
    h.run_steps(3);
    assert_eq!(h.state_mut().table().passed, 0);
}

/// The keys go where Logbook sections 7.4 and 8.2 say: Esc returns them
/// to the log from a settings field; a token with the keys goes with
/// Backspace or Delete (and deletes no run); a head with the keys shows a
/// ring, sorts with Enter and opens its popup with Alt+Down.
#[test]
fn the_log_takes_the_keys_back_and_gives_them_to_tokens_and_heads() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().select_run(Row::Run(5));
    h.run_steps(3);
    let log_has_keys = |h: &Harness<'static, App>| h.ctx.memory(|m| m.has_focus(crate::log::table_focus()));
    assert!(log_has_keys(&h));
    // A settings field takes them; Esc gives them back.
    let body = h.state().regions.body;
    let field = h.get_all_by_role(Role::TextInput).map(|n| n.rect()).find(|r| r.right() <= body.left()).expect("a settings field");
    click_at(&mut h, field.center().x, field.center().y);
    h.run_steps(2);
    assert!(!log_has_keys(&h), "the field has them");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(log_has_keys(&h), "Esc returns them to the log");
    // A token with the keys: Delete removes it, and no run.
    h.state_mut().explorer.filters.comparisons = crate::runs::parse_filter(">1e-6");
    h.run_steps(3);
    let runs = h.state().projects.runs().len();
    h.get_by_label("RMS deviation > 1e-06").focus();
    h.run_steps(2);
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().explorer.filters.comparisons.is_empty(), "the token went");
    assert!(h.state().dialog.is_none() && h.state().projects.runs().len() == runs, "no run deleted");
    // Backspace too.
    h.state_mut().explorer.filters.comparisons = crate::runs::parse_filter("<1");
    h.run_steps(3);
    h.get_by_label("RMS deviation < 1").focus();
    h.run_steps(2);
    key(&mut h, egui::Key::Backspace, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().explorer.filters.comparisons.is_empty());
    // A head with the keys: Enter sorts, Alt+Down opens its popup.
    let column = crate::runs::column_named("Max deviation").unwrap();
    h.ctx.memory_mut(|m| m.request_focus(crate::log::head_id(column)));
    h.run_steps(2);
    assert!(h.ctx.memory(|m| m.has_focus(crate::log::head_id(column))), "the head keeps the keys");
    shot(&mut h, "log_head_focused");
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().explorer.sort, (column, true));
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::ALT);
    h.run_steps(2);
    assert_eq!(h.state().explorer.popup.as_ref().map(|p| p.column), Some(column));
}

/// Runs appended below the rows in view are counted by the round button at
/// the middle of the rows' foot (the owner's request of 2026-12-10, in place
/// of a ribbon across it), its tooltip and name saying how many, and the
/// view keeps its place (as it did,
/// the_run_table_pages_and_follows_the_runs_plot); scrolled to, they leave
/// the count; a click on the button, or Ctrl+End, shows them.
#[test]
fn new_runs_below_are_counted_by_the_round_button() {
    use egui_kittest::kittest::Queryable;
    let mut h = small_project(1500.0, 950.0);
    let button = |h: &Harness<'static, App>| {
        let n = h.state().explorer.unseen.len();
        h.query_by_label(&format!("{n} new runs below. Ctrl+End shows them")).map(|node| node.rect())
    };
    assert!(h.state().explorer.unseen.is_empty() && button(&h).is_none() && follow_button(&h).is_none());
    append_runs(&mut h, 30);
    h.run_steps(3);
    assert_eq!(h.state().explorer.scrolled, 0.0, "the view keeps its place");
    let below = h.state().explorer.unseen.len();
    assert!(below > 0 && below < 30, "{below}: those in view are seen");
    let at = button(&h).expect("the round button");
    let rows = h.state().explorer.table_rect;
    assert_eq!(at.width(), crate::theme::size::CONTROL_HEIGHT);
    assert!((at.center().x - rows.center().x).abs() <= crate::theme::size::RULER / 2.0 + 1.0, "{at:?} at the middle of {rows:?}");
    assert!(at.bottom() < rows.bottom() && at.bottom() > rows.bottom() - 2.0 * crate::theme::size::CONTROL_HEIGHT, "{at:?} at the foot of {rows:?}");
    shot(&mut h, "log_new_runs_below");
    // Scrolled down a little: fewer below.
    h.state_mut().explorer.scroll_to[1] = Some(5.0 * 22.0);
    h.run_steps(3);
    assert_eq!(h.state().explorer.unseen.len(), below - 5);
    // A click on the button: the end, and nothing below.
    let at = button(&h).unwrap();
    click_at(&mut h, at.center().x, at.center().y);
    h.run_steps(3);
    assert!(h.state().explorer.unseen.is_empty() && button(&h).is_none() && follow_button(&h).is_none());
    let rows = h.state_mut().table().order.len() as f32;
    let end = h.state().explorer.scrolled;
    assert!(end > 5.0 * 22.0 && end + h.state().explorer.table_rect.height() >= rows * 22.0, "{end}");
    // Ctrl+End too.
    h.state_mut().explorer.scroll_to[1] = Some(0.0);
    h.run_steps(3);
    append_runs(&mut h, 3);
    h.run_steps(3);
    assert_eq!(h.state().explorer.unseen.len(), 3);
    key(&mut h, egui::Key::End, egui::Modifiers::COMMAND);
    h.run_steps(4);
    assert!(h.state().explorer.unseen.is_empty(), "{:?}", h.state().explorer.unseen);
    // A log two rows tall, too short for the inset: the button stays,
    // nearer the foot, inside the rows.
    h.state_mut().log_height = Some(crate::theme::size::LOG_FIXED + 2.0 * crate::theme::size::ROW_HEIGHT);
    h.state_mut().explorer.scroll_to[1] = Some(0.0);
    h.run_steps(3);
    append_runs(&mut h, 3);
    h.run_steps(3);
    // The rows: under the head, over the scroll bar along the bottom.
    let mut rows = h.state().explorer.table_rect;
    (rows.min.y, rows.max.y) = (rows.top() + crate::theme::size::HEAD_HEIGHT, rows.bottom() - crate::theme::size::SCROLL_BAR);
    assert!(rows.height() < crate::theme::size::CONTROL_HEIGHT + 2.0 * crate::theme::size::INSET, "{rows:?}");
    let at = button(&h).expect("the round button in a short log");
    assert!(rows.contains_rect(at), "{at:?} inside {rows:?}");
    shot(&mut h, "log_new_runs_below_short");
}

/// Runs a batch adds one after another, as a sweep or Fit all adds them
/// (`add_run` says each to the log's `Follow`), a frame or two apart.
fn batch_adds(h: &mut Harness<'static, App>, count: usize) {
    for _ in 0..count {
        append_runs(h, 1);
        let number = h.state().projects.runs().last().unwrap().number;
        h.state_mut().explorer.follow.added(number);
        h.run_steps(2);
    }
}

/// The round button that brings a batch's newest run (or the new runs past
/// the view's end) back, where it is: named by its tooltip, which counts
/// the new runs where there are any.
fn follow_button(h: &Harness<'static, App>) -> Option<egui::Rect> {
    let explorer = &h.state().explorer;
    let new_runs = crate::log::new_runs_text(&explorer.unseen, explorer.columns_view);
    rects_of(h, &new_runs).into_iter().chain(rects_of(h, crate::log::FOLLOW_TIP)).next()
}

/// Scrolls the rows (or in the Columns view, the runs sideways) to `offset`,
/// as the scroll bar does.
fn scroll_runs(h: &mut Harness<'static, App>, offset: f32) {
    let axis = if h.state().explorer.columns_view { 0 } else { 1 };
    h.state_mut().explorer.scroll_to[axis] = Some(offset);
    h.run_steps(3);
}

/// While a batch adds runs the log follows them, as a chat follows its
/// answer (Logbook section 7.4, While fitting): each new run's row comes
/// into view as it is added; a scroll away from it stops that and the view
/// stays where the user put it, and a round button at the middle of the
/// rows' foot counts what comes below; the button, or a scroll back to the end,
/// follows again. The batch over, new runs leave the view where it is.
#[test]
fn the_log_follows_a_batchs_runs() {
    use crate::log::Following;
    let mut h = small_project(1500.0, 950.0);
    let state = |h: &Harness<'static, App>| h.state().explorer.follow.state;
    h.state_mut().explorer.follow.start();
    h.run_steps(2);
    assert_eq!(state(&h), Following::On);
    assert!(follow_button(&h).is_none());
    // Each run in view as it comes, past the rows the view holds, and the
    // round button not up for it, not even for the frame before the view
    // reaches it.
    for _ in 0..30 {
        append_runs(&mut h, 1);
        let number = h.state().projects.runs().last().unwrap().number;
        h.state_mut().explorer.follow.added(number);
        for _ in 0..2 {
            h.run_steps(1);
            assert!(follow_button(&h).is_none(), "the button up for run {number}");
        }
        assert!(h.state().explorer.follow.newest_shown, "run {:?} out of view", h.state().explorer.follow.newest);
        assert!(h.state().explorer.unseen.is_empty(), "{:?}", h.state().explorer.unseen);
    }
    assert!(h.state().explorer.scrolled > 0.0, "the rows scrolled to follow");
    let newest = h.state().explorer.follow.newest.unwrap().to_string();
    let (cell, table) = (run_cell(&h, &newest).expect("the newest run's row"), h.state().explorer.table_rect);
    assert!(cell.bottom() <= table.bottom(), "{cell:?} in {table:?}");
    let followed = h.state().explorer.scrolled;
    shot(&mut h, "log_follows_a_batch");
    // Scrolled away (the wheel, here the scroll bar): the view stays.
    scroll_runs(&mut h, 3.0 * 22.0);
    assert_eq!(state(&h), Following::Away);
    batch_adds(&mut h, 3);
    assert_eq!(h.state().explorer.scrolled, 3.0 * 22.0, "the view stays where the user put it");
    assert!(!h.state().explorer.follow.newest_shown);
    assert_eq!(h.state().explorer.unseen.values().sum::<usize>(), 3, "the button counts them");
    assert!(rects_of(&h, "3 new runs below. Ctrl+End shows them").len() == 1, "its tooltip and name count them");
    let button = follow_button(&h).expect("the round button");
    let rows = h.state().explorer.table_rect;
    assert!(button.bottom() < rows.bottom() && (button.center().x - rows.center().x).abs() <= crate::theme::size::RULER / 2.0 + 1.0, "{button:?} at the middle of the foot of {rows:?}");
    assert_eq!(button.width(), crate::theme::size::CONTROL_HEIGHT);
    shot(&mut h, "log_scrolled_away_from_a_batch");
    // The button: the newest in view again, followed, and the keys with
    // the log.
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(2);
    assert_eq!(state(&h), Following::On);
    assert!(h.state().explorer.follow.newest_shown && follow_button(&h).is_none());
    let end = h.state().explorer.scrolled;
    assert_eq!(end, followed + 3.0 * 22.0, "the end, three rows on");
    assert!(h.ctx.memory(|m| m.has_focus(crate::log::table_focus())));
    // Away again, then back to the end by hand: followed again.
    scroll_runs(&mut h, 0.0);
    assert_eq!(state(&h), Following::Away);
    scroll_runs(&mut h, end);
    assert_eq!(state(&h), Following::On, "the end holds the newest run");
    batch_adds(&mut h, 2);
    assert!(h.state().explorer.follow.newest_shown);
    // With the keys: Shift+Tab from the rows reaches the button (the
    // Tab stop before them), Enter presses it.
    scroll_runs(&mut h, 0.0);
    batch_adds(&mut h, 1);
    let button = follow_button(&h).expect("the round button");
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(2);
    key(&mut h, egui::Key::Tab, egui::Modifiers::SHIFT);
    h.run_steps(1);
    assert!(focused(&h).is_some_and(|(_, r)| r.contains(button.center()) && r.width() <= button.width() + 1.0), "{:?}", focused(&h));
    shot(&mut h, "log_follow_button_with_the_keys");
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(state(&h), Following::On);
    assert!(h.state().explorer.follow.newest_shown);
    // The batch ends with its last run in view; after it the view keeps its
    // place.
    batch_adds(&mut h, 1);
    h.state_mut().explorer.follow.end();
    h.run_steps(2);
    assert_eq!(state(&h), Following::Off);
    let at = h.state().explorer.scrolled;
    append_runs(&mut h, 3);
    h.run_steps(3);
    assert_eq!(h.state().explorer.scrolled, at, "no batch: the view keeps its place");
    // The button counts them still, and shows them without following.
    assert!(rects_of(&h, crate::log::FOLLOW_TIP).is_empty());
    let button = follow_button(&h).expect("the round button, for the new runs below");
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(3);
    assert_eq!(state(&h), Following::Off);
    assert!(h.state().explorer.scrolled > at && h.state().explorer.unseen.is_empty() && follow_button(&h).is_none());
}

/// The log follows the row a batch's run lands on, wherever the sort puts
/// it: at the top in descending order of Run, and the button's arrow points
/// up to it; beside the run it repeats, sorted by its deviation.
#[test]
fn the_log_follows_a_batch_where_the_sort_puts_its_runs() {
    use crate::log::Following;
    let mut h = small_project(1500.0, 950.0);
    append_runs(&mut h, 40);
    h.run_steps(2);
    // Newest first: following keeps the top in view.
    h.state_mut().explorer.sort = (crate::runs::RUN_COLUMN, false);
    h.run_steps(2);
    scroll_runs(&mut h, 20.0 * 22.0);
    let end = h.state().explorer.scrolled;
    assert_eq!(end, 20.0 * 22.0);
    h.state_mut().explorer.follow.start();
    batch_adds(&mut h, 1);
    assert_eq!(h.state().explorer.scrolled, 0.0, "the newest run's row is the first");
    assert!(h.state().explorer.follow.newest_shown);
    scroll_runs(&mut h, end);
    assert_eq!(h.state().explorer.follow.state, Following::Away);
    batch_adds(&mut h, 2);
    assert_eq!(h.state().explorer.scrolled, end);
    let button = follow_button(&h).expect("the round button");
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(2);
    assert_eq!((h.state().explorer.follow.state, h.state().explorer.scrolled), (Following::On, 0.0));
    h.state_mut().explorer.follow.end();
    h.run_steps(2);
    // Sorted by max deviation, down: each new run lands beside the one it
    // repeats, in its airfoil's folder before the runs closer to the
    // points, and its row is brought into view there.
    let column = crate::runs::column_named("Max deviation").unwrap();
    h.state_mut().explorer.sort = (column, false);
    h.run_steps(2);
    scroll_runs(&mut h, 0.0);
    h.state_mut().explorer.follow.start();
    batch_adds(&mut h, 1);
    let newest = h.state().explorer.follow.newest.unwrap();
    let place = h.state_mut().table().places[&Row::Run(newest)];
    assert!(place > 0 && place + 1 < h.state_mut().table().order.len(), "{place}: not at an end");
    assert!(h.state().explorer.follow.newest_shown);
    h.state_mut().explorer.follow.end();
}

/// In the Columns view the batch's runs are new columns, followed sideways
/// to the last; scrolled away, the round button at the middle of the right
/// edge (its arrow pointing right, counting the new runs to the right)
/// brings the newest back.
#[test]
fn the_columns_view_follows_a_batchs_runs() {
    use crate::log::Following;
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().set_log_view(1);
    h.run_steps(3);
    h.state_mut().explorer.follow.start();
    batch_adds(&mut h, 30);
    assert!(h.state().explorer.follow.newest_shown);
    let followed = h.state().explorer.scrolled;
    assert!(followed > 0.0, "the runs scrolled sideways to follow");
    shot(&mut h, "columns_view_follows_a_batch");
    scroll_runs(&mut h, 0.0);
    assert_eq!(h.state().explorer.follow.state, Following::Away);
    batch_adds(&mut h, 2);
    assert_eq!(h.state().explorer.scrolled, 0.0);
    assert!(rects_of(&h, "2 new runs to the right. Ctrl+End shows them").len() == 1, "the button counts them");
    let button = follow_button(&h).expect("the round button");
    let runs = h.state().explorer.table_rect;
    assert_eq!(button.width(), crate::theme::size::CONTROL_HEIGHT);
    assert!(button.right() < runs.right() && button.right() > runs.right() - 2.0 * crate::theme::size::CONTROL_HEIGHT, "{button:?} at the right edge of {runs:?}");
    shot(&mut h, "columns_view_scrolled_away_from_a_batch");
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(2);
    assert_eq!(h.state().explorer.follow.state, Following::On);
    assert!(h.state().explorer.follow.newest_shown && h.state().explorer.scrolled > followed);
    assert!(h.state().explorer.unseen.is_empty() && follow_button(&h).is_none());
    batch_adds(&mut h, 1);
    assert!(h.state().explorer.follow.newest_shown);
    h.state_mut().explorer.follow.end();
}

/// The chart follows a batch's runs by its range, which takes in each new
/// point; zoomed or panned by the user it stays so while the batch adds
/// points, until autoscale. Without a batch a new run fits it again (as it
/// did).
#[test]
fn the_chart_keeps_a_moved_view_while_a_batch_adds_runs() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().set_log_view(2);
    h.run_steps(3);
    h.state_mut().explorer.follow.start();
    batch_adds(&mut h, 2);
    assert!(h.state().comparison.view.follow, "the range follows the points");
    // The user's view (as a wheel zoom leaves it).
    h.state_mut().comparison.view.hold(None);
    h.run_steps(2);
    let shown = h.state().comparison.view.shown;
    let points = h.state().comparison.points.len();
    // A run far above the others.
    let mut run = (*h.state().projects.runs()[0]).clone();
    if let Some(report) = run.result.report.as_mut() {
        report.rms_deviation = 1e-2;
    }
    run.result.rms_error = 1e-2;
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        run.number = file.next_run;
        file.next_run += 1;
        file.runs.push(std::sync::Arc::new(run));
        app.projects.touch();
        app.explorer.forget_points();
        app.refresh_comparison();
    }
    h.run_steps(3);
    assert_eq!(h.state().comparison.points.len(), points + 1);
    assert!(!h.state().comparison.view.follow, "the user's view stays");
    assert_eq!(h.state().comparison.view.shown, shown);
    // Autoscale: every point again, followed.
    h.state_mut().comparison.view.autoscale();
    h.run_steps(3);
    assert!(h.state().comparison.view.follow);
    assert_ne!(h.state().comparison.view.shown, shown);
    // No batch: a moved view is fitted to the points again as before.
    h.state_mut().explorer.follow.end();
    h.run_steps(2);
    h.state_mut().comparison.view.hold(None);
    append_runs(&mut h, 1);
    h.run_steps(2);
    assert!(h.state().comparison.view.follow);
}

/// A real Fit all: the log follows from its start to its end, and in the
/// Chart view each run is plotted as it comes rather than at the end.
#[test]
fn fit_all_is_followed_from_start_to_end() {
    use crate::log::Following;
    let (mut h, _) = naca_airfoils(&["0012", "2412", "4415"]);
    h.state_mut().set_log_view(2);
    h.run_steps(2);
    h.state_mut().fit_airfoils(false);
    assert_eq!(h.state().explorer.follow.state, Following::On);
    let mut plotted_while_running = 0;
    for _ in 0..3000 {
        h.step();
        if !h.state().fitting() {
            break;
        }
        assert_eq!(h.state().explorer.follow.state, Following::On);
        if h.state().projects.runs().len() >= 1 {
            plotted_while_running = plotted_while_running.max(h.state().comparison.points.len());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(3);
    assert_eq!(h.state().projects.runs().len(), 3);
    assert!(plotted_while_running >= 1, "the chart plots the runs as they come");
    assert_eq!(h.state().explorer.follow.state, Following::Off, "followed to its end");
    assert_eq!(h.state().explorer.follow.newest, Some(h.state().projects.runs()[2].number));
}

/// The overview ruler's ticks are worked out into the track's points: a
/// selection of every row of a library is one tick, not 12,407; ticks
/// that do not touch stay apart.
#[test]
fn ruler_ticks_merge_where_they_touch() {
    use crate::widgets::{ruler_marks, RulerTick};
    let marks = ruler_marks(12_407, 300.0, (0..12_407).map(|i| (i, RulerTick::Selected)));
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].rows, 0..=12_406);
    let marks = ruler_marks(12_407, 300.0, (0..12_407).step_by(7).map(|i| (i, RulerTick::Attention)).chain([(5000, RulerTick::Shown)]));
    assert!(marks.len() <= 2, "{} marks", marks.len());
    let marks = ruler_marks(100, 300.0, [(10, RulerTick::Attention), (90, RulerTick::Attention), (50, RulerTick::Selected)]);
    assert_eq!(marks.len(), 3);
}

/// The runs' cells are measured once: in the Columns view or the rows, a
/// filter typed or Only differences measures nothing again.
#[test]
fn the_columns_view_measures_each_run_once() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().set_log_view(1);
    h.run_steps(3);
    let all = h.state_mut().table().order.len();
    assert_eq!(h.state().explorer.measured.len(), all);
    let cells = |h: &mut Harness<'static, App>| h.state_mut().table().cells_measured();
    let first = cells(&mut h).expect("measured");
    h.state_mut().explorer.only_differences = true;
    h.run_steps(3);
    assert!(std::rc::Rc::ptr_eq(&first, &cells(&mut h).unwrap()), "Only differences measures nothing");
    h.state_mut().explorer.filters.text = "0012".into();
    h.run_steps(3);
    assert!(h.state_mut().table().order.len() < all);
    assert_eq!(h.state().explorer.measured.len(), all, "a filter measures no run again");
}

/// A run added makes and measures its own row alone: every other row keeps
/// the cells and widths it had, but its airfoil's, whose run count and best
/// run it sums up. A run changed (put anew in its place, as
/// `Arc::make_mut` does while the log holds it) has its cells made again.
#[test]
fn a_run_added_makes_its_own_row_alone() {
    use crate::explorer::Row;
    let mut h = small_project(1500.0, 950.0);
    h.run_steps(3);
    let cells_of = |h: &mut Harness<'static, App>| -> std::collections::HashMap<Row, crate::log::Cells> {
        h.state_mut().table().rows.iter().map(|(row, cells)| (*row, cells.clone())).collect()
    };
    let before = cells_of(&mut h);
    let measured = h.state().explorer.measured.len();
    append_runs(&mut h, 1);
    h.run_steps(3);
    let after = cells_of(&mut h);
    assert_eq!(after.len(), before.len() + 1);
    let folder = Row::Airfoil(h.state().projects.runs().last().unwrap().airfoil);
    for (row, cells) in &before {
        assert_eq!(std::rc::Rc::ptr_eq(cells, &after[row]), *row != folder, "{row:?}");
    }
    assert_eq!(h.state().explorer.measured.len(), measured + 1, "the new row alone is measured, and its airfoil's again");
    // A run changed in place of its own: its row says what it is now.
    let (row, column) = (Row::Run(h.state().projects.runs()[0].number), crate::runs::MAX_DEVIATION_COLUMN);
    let old = after[&row][column].1.clone();
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        let report = std::sync::Arc::make_mut(&mut file.runs[0]).result.report.as_mut().unwrap();
        report.max_deviation *= 3.0;
        app.projects.touch();
    }
    h.run_steps(3);
    let changed = cells_of(&mut h);
    assert_ne!(changed[&row][column].1, old, "the changed run's cells are made again");
    let other = Row::Run(h.state().projects.runs()[1].number);
    assert!(std::rc::Rc::ptr_eq(&after[&other], &changed[&other]), "the others keep theirs");
}

/// The chart's ink ring is on the run shown now; without a project its
/// empty sentence is the log's, not an invitation to fit.
#[test]
fn the_chart_rings_the_shown_run_and_says_what_is_there() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness_of(1500.0, 950.0);
    h.state_mut().set_log_view(2);
    h.run_steps(3);
    assert!(h.query_by_label(crate::log::NO_PROJECT_HINT).is_some());
    assert!(h.query_by_label(crate::log::CHART_EMPTY_HINT).is_none());
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().select_run(Row::Run(5));
    h.state_mut().set_log_view(2);
    h.run_steps(3);
    assert!(h.state().comparison.shown.is_some());
    h.state_mut().show_failure("x".into());
    h.run_steps(3);
    assert_eq!(h.state().projects.shown_run, None);
    assert_eq!(h.state().comparison.shown, None, "no ring on a run no longer shown");
}

/// The log of the library project, opened from a copy in a temporary
/// folder, in its three views at 1500 x 950: `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<project>
/// cargo test -- --ignored the_log_with_a_library`.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn the_log_with_a_library() {
    use crate::dialogs::Dialog;
    let Some(source) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_LIBRARY") else { panic!("SPLINE_AIRFOIL_DESIGNER_LIBRARY names no project file") };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(std::path::Path::new(&source).file_name().unwrap());
    std::fs::copy(&source, &path).unwrap();
    let mut h = harness();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.run_steps(2);
    assert!(h.state_mut().open_project(&path));
    let mut frames = 0;
    while matches!(h.state().dialog, Some(Dialog::Opening(_))) {
        h.step();
        frames += 1;
        assert!(frames < 10_000, "the reading ends");
    }
    h.run_steps(4);
    if let Some((row, _)) = h.state_mut().first_row() {
        h.state_mut().select_run(row);
    }
    for (view, what) in [(0, "rows"), (1, "columns"), (2, "chart")] {
        h.state_mut().set_log_view(view);
        let started = web_time::Instant::now();
        h.run_steps(6);
        eprintln!("{what}: 6 frames in {:?}", started.elapsed());
        shot(&mut h, &format!("log_library_{what}_1500"));
    }
    // In the Columns view, a filter typed and Only differences measure no run again.
    h.state_mut().set_log_view(1);
    h.run_steps(2);
    for (what, change) in [("a filter typed", 0), ("only differences", 1)] {
        match change {
            0 => h.state_mut().explorer.filters.text = "naca".into(),
            _ => h.state_mut().explorer.only_differences = true,
        }
        let started = web_time::Instant::now();
        h.run_steps(6);
        eprintln!("columns, {what}: 6 frames in {:?}", started.elapsed());
    }
    h.state_mut().explorer.only_differences = false;
    h.state_mut().set_log_view(0);
    h.run_steps(4);
    shot(&mut h, "log_library_filtered_1500");
    // Every run selected: the ruler's ticks are worked out once.
    h.state_mut().explorer.filters.text.clear();
    h.run_steps(2);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    h.run_steps(2);
    let started = web_time::Instant::now();
    h.run_steps(60);
    eprintln!("rows, every run selected: 60 frames in {:?}", started.elapsed());
}

/// The menus (Logbook 7.6): File, Edit, Fit, Runs, View and Help, each
/// opened by its access key; Undo and Redo name their step, Restore its
/// count; an item not available says why in its tooltip; the shortcuts
/// stand at one right edge, at least 32 from the longest text.
#[test]
fn the_menus_name_their_steps_and_say_why_not() {
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    // A step of the settings, settled.
    h.state_mut().settings.control_points.value.set(30);
    h.run_steps(2);
    let values = h.state().settings.values();
    h.state_mut().history.commit(&values);
    h.run_steps(2);
    let menus = [("file", egui::Key::F), ("edit", egui::Key::E), ("fit", egui::Key::I), ("runs", egui::Key::R), ("view", egui::Key::V), ("help", egui::Key::H)];
    for (name, letter) in menus {
        key(&mut h, letter, egui::Modifiers::ALT);
        h.run_steps(2);
        shot(&mut h, &format!("m_{name}_menu"));
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
    }
    key(&mut h, egui::Key::E, egui::Modifiers::ALT);
    h.run_steps(2);
    assert!(h.query_by_label("Undo control points 10 to 30").is_some(), "Undo names its step");
    assert!(h.query_by_label("Restore deleted runs").is_some());
    // Not available: the reason is the tooltip.
    let copy = h.get_by_label("Copy selected runs");
    assert!(copy.accesskit_node().is_disabled());
    copy.hover();
    // Past the tooltip's delay.
    h.run_steps(40);
    assert!(h.query_by_label_contains("Select runs in the log first").is_some(), "the tooltip says why");
    shot(&mut h, "m_edit_menu_why");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // Undone, Redo names it.
    h.state_mut().undo();
    h.run_steps(2);
    key(&mut h, egui::Key::E, egui::Modifiers::ALT);
    h.run_steps(2);
    assert!(h.query_by_label("Redo control points 10 to 30").is_some(), "Redo names its step");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // Fit > Fit spline fits; the Fit menu while it runs.
    key(&mut h, egui::Key::I, egui::Modifiers::ALT);
    h.run_steps(2);
    key(&mut h, egui::Key::F, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().fitting(), "Fit > Fit spline started the fit");
    key(&mut h, egui::Key::I, egui::Modifiers::ALT);
    h.run_steps(2);
    shot(&mut h, "m_fit_menu_fitting");
    assert!(h.get_by_label("Fit spline").accesskit_node().is_disabled());
    assert!(h.query_all_by_label("Cancel").all(|n| !n.accesskit_node().is_disabled()));
    key(&mut h, egui::Key::C, egui::Modifiers::NONE);
    finish(&mut h);
    assert!(!h.state().fitting());
    // Load settings loads what Enter in the log loads: the shown run's,
    // with no run selected.
    h.state_mut().projects.selected.clear();
    h.run_steps(2);
    assert!(h.state().projects.shown_run.is_some());
    key(&mut h, egui::Key::I, egui::Modifiers::ALT);
    h.run_steps(2);
    assert!(h.query_all_by_label("Load settings").any(|n| !n.accesskit_node().is_disabled()), "Fit > Load settings is available");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
}

/// A run that needs the user says so in the report, under the verdict,
/// with what to do next as buttons: a missed tolerance shows its worst
/// point and offers the next round tolerance the fit meets. With the
/// report column folded the notice floats over the profile.
#[test]
fn a_notice_says_what_to_do_next() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 12, true);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-9;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let notices = h.state().notices();
    let texts: Vec<&str> = notices.iter().map(|n| n.text.as_str()).collect();
    let missed = notices.iter().find(|n| n.text.starts_with("Search 1 did not reach 1e-09. The fit it ended on, ")).unwrap_or_else(|| panic!("{texts:?}"));
    let labels: Vec<&str> = missed.actions.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels[0], "Show the point", "{labels:?}");
    let use_label = labels.iter().find(|l| l.starts_with("Use ") && l.ends_with(" as the tolerance")).unwrap_or_else(|| panic!("{labels:?}")).to_string();
    let Some((_, crate::report::NoticeAction::UseTolerance(next))) = missed.actions.iter().find(|(l, _)| *l == use_label).cloned() else { panic!() };
    let reached = h.state().fit.as_ref().unwrap().report.as_ref().unwrap().max_deviation;
    assert!(next >= reached && next < 2.5 * reached, "the next round tolerance the fit meets: {next} for {reached}");
    assert!(h.state().regions.notice.is_none(), "the column shows it, nothing floats");
    shot(&mut h, "n_notice_report");
    // Show the point: the worst point picked in the data's table.
    h.get_by_label("Show the point").click();
    h.run_steps(3);
    let worst = h.state().fit.as_ref().unwrap().report.as_ref().unwrap().worst_point.unwrap();
    assert_eq!(h.state().explorer.point_selection, Some(((worst, 0), (worst, 2))));
    // Use ... as the tolerance: the shown run's settings with it, as one
    // undo step, whatever the settings are now.
    {
        let s = &mut h.state_mut().settings;
        s.optimizer = OptimizerType::DirectLsq;
        s.control_points.value.set(30);
    }
    h.run_steps(2);
    h.get_by_label(&use_label).click();
    h.run_steps(3);
    {
        let s = &h.state().settings;
        assert_eq!((s.tolerance, s.auto_tolerance), (next, false));
        assert!(s.optimizer == OptimizerType::VarPro && s.tolerance_mode(), "the search's settings: a tolerance search again");
        assert_eq!(s.control_points.value.value, 10, "from the search's start count");
    }
    assert!(h.state().status.starts_with("The tolerance is "), "{}", h.state().status);
    h.state_mut().undo();
    h.run_steps(2);
    assert_eq!(h.state().settings.tolerance, 1e-9);
    assert_eq!((h.state().settings.optimizer, h.state().settings.control_points.value.value), (OptimizerType::DirectLsq, 30));
    h.state_mut().undo();
    h.run_steps(2);
    // The column folded: the notice floats over the profile, at most 520
    // wide, and the airfoil shown whole keeps clear of it (the view Show
    // the point zoomed to is the user's until autoscale).
    h.state_mut().main_plot.view.autoscale();
    h.state_mut().set_report_column(false);
    h.run_steps(3);
    let floating = h.state().regions.notice.expect("a floating notice");
    assert!(floating.width() <= crate::theme::size::NOTICE_MAX_WIDTH + 0.5, "{floating:?}");
    let profile = h.state().regions.profile;
    assert!(profile.contains_rect(floating), "over the profile: {floating:?} in {profile:?}");
    clear_of_the_notice(&h, "1500 x 950");
    // The first notice floats: here the rounding, which the miss follows from.
    assert!(texts[0].starts_with("The tolerance 1e-09 is below the rounding of the file's 6 decimals"), "{texts:?}");
    assert!(h.query_by_label("Use Auto tolerance").is_some());
    shot(&mut h, "n_notice_floating");
    h.get_by_label("Use Auto tolerance").click();
    h.run_steps(3);
    assert!(h.state().settings.auto_tolerance && h.state().settings.tolerance_goal);
    h.state_mut().set_report_column(true);
    h.run_steps(2);
}

/// After a fit of an airfoil at unit chord whose curve's chord does not
/// run from (0, 0) to (1, 0) (a cambered section, 6 decimals), the report
/// offers Normalize and align to curve for that run alone, saying what is
/// off in the owner's words; points in their own units (millimetres,
/// turned) are offered nothing. The button transforms the shown run on
/// its own curve's chord: its curve's nose is shown at (0, 0) and its
/// trailing edge at (1, 0) to 1e-12, its data with it, so its deviations
/// in chords hold to 1e-12; the airfoil's stored points and the other run
/// stay as they were, the transform saves and reads back, the status line
/// and the message log say what was done, the notice is gone and the
/// report says the run is shown transformed. Revert shows the run exactly
/// as fitted again, and the notice is back.
#[test]
fn normalize_and_align_transforms_the_shown_run_alone() {
    use crate::report::{NoticeAction, NORMALIZE_AND_ALIGN, NORMALIZE_AND_ALIGN_TIP, REVERT, SHOWN_TRANSFORMED};
    use egui_kittest::kittest::Queryable;
    use spline_airfoil_designer::geometry::Chord;
    use spline_airfoil_designer::Vec2;
    let offered = |app: &App| app.notices().into_iter().find(|n| n.actions.iter().any(|(_, a)| *a == NoticeAction::NormalizeAndAlign));
    let fit = |h: &mut Harness<'static, App>, count: usize| {
        h.state_mut().settings.control_points.value.set(count);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(h);
    };
    let mut h = harness();
    let unit = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("4415", true).unwrap().points(41);
    // In millimetres and turned: the numbers would only say the outline is
    // not normalized.
    let (sin, cos) = 0.1f64.sin_cos();
    let mm: Vec<Vec2> = unit
        .iter()
        .map(|q| Vec2::new(30.0, 8.0) + 250.0 * Vec2::new(cos * q.x - sin * q.y, sin * q.x + cos * q.y))
        .map(|p| p.map(|v| (v * 1e3).round_ties_even() / 1e3))
        .collect();
    assert!(h.state_mut().set_airfoil(mm, "naca4415_mm", "NACA 4415", 3, "", "Created"));
    fit(&mut h, 12);
    assert!(offered(h.state()).is_none(), "{:?}", h.state().notices());
    // At unit chord by its farthest point, 6 decimals.
    let placed = Chord::of(&unit).unwrap();
    let data: Vec<Vec2> = unit.iter().map(|&q| placed.place(q).map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    assert!(h.state_mut().set_airfoil(data.clone(), "naca4415", "NACA 4415", 6, "", "Created"));
    // Two runs of the airfoil; the second is shown.
    fit(&mut h, 10);
    fit(&mut h, 12);
    assert_eq!(h.state().projects.shown_run, Some(3));
    let other = h.state().projects.run(2).unwrap().clone();
    let stored = h.state().projects.run(3).unwrap().clone();
    let fitted = h.state().fit.clone().unwrap();
    assert_eq!(fitted, stored.result);
    let chord = Chord::of_curves(&fitted.curves()).unwrap();
    let notice = offered(h.state()).unwrap_or_else(|| panic!("{:?}", h.state().notices()));
    assert_eq!(Some(notice.text.clone()), crate::report::chord_off(&chord, 5e-7));
    assert!(notice.text.starts_with("On the fitted curve, the nose is ") && notice.text.ends_with(". This moves this run only."), "{}", notice.text);
    assert_eq!(notice.actions, [(NORMALIZE_AND_ALIGN.to_string(), NoticeAction::NormalizeAndAlign)]);
    assert_eq!(NoticeAction::NormalizeAndAlign.tooltip(), Some(NORMALIZE_AND_ALIGN_TIP));
    assert!(h.query_by_label(SHOWN_TRANSFORMED).is_none());
    shot(&mut h, "normalize_and_align_notice");
    h.get_by_label(NORMALIZE_AND_ALIGN).click();
    h.run_steps(3);
    let app = h.state();
    let run = app.projects.run(3).unwrap().clone();
    assert_eq!(run.transform, Some(chord));
    assert_eq!(run.result, stored.result, "the curve is stored as fitted");
    let shown = app.fit.clone().unwrap();
    let on = Chord::of_curves(&shown.curves()).unwrap();
    assert!(on.leading.norm() < 1e-12 && (on.trailing - Vec2::new(1.0, 0.0)).norm() < 1e-12, "{on:?}");
    // The data with the curve, by the one map.
    let airfoil = app.airfoil.as_ref().unwrap();
    assert!(airfoil.coordinates.iter().zip(&data).all(|(p, q)| *p == chord.place(*q)), "the points with the curve");
    assert_eq!(airfoil.precision, 6);
    let before = fitted.report.clone().unwrap();
    let again = spline_airfoil_designer::analysis::fit_report(&airfoil.sections, &shown, Some(airfoil.precision), None);
    assert!((again.max_deviation - before.max_deviation).abs() < 1e-12, "{} {}", again.max_deviation, before.max_deviation);
    assert!((again.rms_deviation - before.rms_deviation).abs() < 1e-12);
    // The airfoil's points and the other run as they were.
    let file = app.projects.file.as_ref().unwrap();
    assert_eq!(file.airfoils[1].outline.coordinates, data);
    assert_eq!(file.run(2).unwrap(), &other);
    assert!(app.projects.modified);
    // Saved and read back, with the transform.
    let bytes = spline_airfoil_designer::project::v3::project_bytes(file).unwrap();
    let spline_airfoil_designer::project::v3::Opened::Format3(reader) = spline_airfoil_designer::project::v3::open(bytes).unwrap() else { panic!("format 3") };
    let read = reader.finish().unwrap().project;
    assert_eq!(read.run(3).unwrap().transform, Some(chord));
    assert_eq!(read.run(2).unwrap().transform, None);
    // Said, and the notice gone; the report says how the run is shown.
    assert!(offered(app).is_none(), "{:?}", app.notices());
    assert_eq!(app.status.as_str(), "Run 3 normalized and aligned to its fitted curve.");
    let said = crate::report::transformed_words(3, &chord);
    assert!(said.starts_with("Run 3 normalized and aligned to its fitted curve (nose "), "{said}");
    assert!(app.messages.text(false).contains(&said));
    assert!(h.query_by_label(SHOWN_TRANSFORMED).is_some());
    // The profile and the trace draw the points as the run shows them.
    assert_eq!(app.main_plot.data(), airfoil.coordinates.as_slice());
    shot(&mut h, "normalize_and_align_applied");
    // The other run shows the points as they are stored, and this one
    // shows them transformed again.
    h.state_mut().show_run(&other);
    h.run_steps(2);
    assert_eq!(h.state().main_plot.data(), data.as_slice());
    assert_eq!(h.state().fit.as_ref(), Some(&other.result));
    let second = h.state().projects.run(3).unwrap().clone();
    h.state_mut().show_run(&second);
    h.run_steps(2);
    assert_eq!(h.state().fit.as_ref().map(|f| &f.section_control_points), Some(&shown.section_control_points));
    assert_eq!(h.state().main_plot.data().first(), Some(&chord.place(data[0])));
    // A fit with a transformed run on screen is of the points as stored,
    // and its run is not transformed.
    fit(&mut h, 14);
    let app = h.state();
    let fourth = app.projects.run(4).unwrap();
    assert_eq!((fourth.transform, fourth.airfoil), (None, other.airfoil));
    assert_eq!(app.projects.file.as_ref().unwrap().airfoils.len(), 2);
    assert_eq!(app.main_plot.data(), data.as_slice());
    assert_eq!(app.airfoil.as_ref().unwrap().precision, 6);
    h.state_mut().show_run(&second);
    h.run_steps(3);
    h.get_by_label(REVERT).click();
    h.run_steps(3);
    let app = h.state();
    assert_eq!(app.projects.run(3).unwrap(), &stored, "the run as it was");
    assert_eq!(app.fit.as_ref(), Some(&stored.result));
    assert_eq!(app.airfoil.as_ref().unwrap().coordinates, data);
    assert_eq!(app.status.as_str(), "Run 3 reverted to the airfoil's points as they are.");
    assert!(offered(app).is_some());
    assert!(h.query_by_label(SHOWN_TRANSFORMED).is_none());
}

/// The floating notice covers none of the airfoil: its points and curve
/// are below it, and the plot's key is out of its way.
fn clear_of_the_notice(h: &Harness<'static, App>, at: &str) {
    let notice = h.state().regions.notice.unwrap_or_else(|| panic!("a floating notice at {at}"));
    let drawn = &h.state().main_plot.drawn;
    let marks: Vec<egui::Pos2> = drawn.data.iter().chain(drawn.curve.iter().flatten()).copied().filter(|q| q.is_finite()).collect();
    assert!(!marks.is_empty(), "the airfoil is drawn at {at}");
    let top = marks.iter().map(|q| q.y).fold(f32::INFINITY, f32::min);
    assert!(top > notice.bottom(), "the airfoil's top {top} is below the notice's bottom {} at {at}", notice.bottom());
    assert!(drawn.key_rect.is_none_or(|k| !k.intersects(notice)), "the key {:?} clear of the notice {notice:?} at {at}", drawn.key_rect);
}

/// A fit cancelled before it ended says so, with [Fit again], which fits
/// its settings again.
#[test]
fn a_cancelled_fit_offers_to_fit_again() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-9;
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    for _ in 0..3000 {
        h.step();
        if h.state().running.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    h.state_mut().cancel_now();
    finish(&mut h);
    let notices = h.state().notices();
    if !h.state().fit.as_ref().is_some_and(|f| f.cancelled) {
        return eprintln!("the fit ended before the cancel");
    }
    assert_eq!(notices.len(), 1, "{:?}", notices.iter().map(|n| &n.text).collect::<Vec<_>>());
    assert_eq!(notices[0].text, "Fit again runs these settings from the start.");
    let what = h.state_mut().report_what().unwrap_or_default();
    assert!(what.ends_with("was cancelled on this fit."), "{what}");
    shot(&mut h, "n_notice_cancelled");
    h.state_mut().settings.tolerance = 1e-3;
    h.run_steps(2);
    h.get_by_label("Fit again").click();
    h.run_steps(2);
    assert_eq!(h.state().settings.tolerance, 1e-9, "the cancelled run's settings");
    assert!(h.state().fitting(), "and fitting them");
    h.state_mut().cancel_now();
    finish(&mut h);
}

/// What the rules change beyond the user's edit is said under the field
/// it changed, until the next edit, and in the message log; undo takes
/// back the edit and the adjustment as one step.
#[test]
fn an_adjustment_is_noted_under_its_field() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    assert_eq!(h.state().settings.continuity, 3);
    h.state_mut().settings.degree.value.set(2);
    h.run_steps(3);
    assert_eq!(h.state().settings.continuity, 2);
    assert!(h.query_by_label("Lowered to G2 for degree 2").is_some(), "the note under Continuity");
    assert_eq!(h.state().status, "Continuity: lowered to G2 for degree 2", "announced, wherever the field is scrolled");
    assert!(h.state().messages.text(false).contains("Continuity: lowered to G2 for degree 2"), "{}", h.state().messages.text(false));
    shot(&mut h, "n_adjustment_note");
    // The next edit takes it away.
    h.state_mut().settings.smoothing.value = 0.01;
    h.run_steps(3);
    assert!(h.query_by_label("Lowered to G2 for degree 2").is_none());
    // Undo: the degree and the continuity back together.
    h.state_mut().settings.smoothing.value = 5e-12;
    h.run_steps(2);
    h.state_mut().settings.degree.value.set(3);
    h.state_mut().settings.continuity = 3;
    h.run_steps(2);
    let current = h.state().settings.values();
    h.state_mut().history.commit(&current);
    h.state_mut().settings.continuity = 4;
    h.run_steps(2);
    assert_eq!(h.state().settings.degree.value.value, 4);
    assert!(h.query_by_label("Raised to 4 for G4").is_some(), "the degree raised");
    let current = h.state().settings.values();
    h.state_mut().history.commit(&current);
    h.state_mut().undo();
    h.run_steps(2);
    assert_eq!((h.state().settings.degree.value.value, h.state().settings.continuity), (3, 3));
    assert!(h.query_by_label("Raised to 4 for G4").is_none(), "undone, no note");
}

/// Phase 7 of the Logbook in its states, for screenshots to put beside the
/// design's mockups: the status line with an ordinary message, a problem
/// (a missed tolerance), an error and a message cut short; the message
/// log with Errors only; every menu; a notice in the report column and
/// floating over the profile; an adjustment note; at 1500 x 950 light
/// and dark, 1366 x 768 and 911 x 512.
#[test]
fn the_status_line_menus_and_notices_in_their_states() {
    use egui_kittest::kittest::Queryable;
    for (w, ht, dark) in [(1500.0, 950.0, false), (1500.0, 950.0, true), (1366.0, 768.0, false), (911.0, 512.0, false)] {
        let size = format!("{}_{}_{}", if dark { "dark" } else { "light" }, w, ht);
        let mut h = harness_of(w, ht);
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.state_mut().new_naca_airfoil("2412", 81, true);
        h.run_steps(3);
        h.state_mut().on_fit();
        finish(&mut h);
        assert_eq!(h.state().status_kind, crate::messages::Kind::Ordinary);
        shot(&mut h, &format!("p7_{size}_ordinary"));
        // An adjustment note under Continuity.
        h.state_mut().settings.degree.value.set(2);
        h.run_steps(3);
        assert!(h.query_by_label("Lowered to G2 for degree 2").is_some());
        shot(&mut h, &format!("p7_{size}_adjustment"));
        h.state_mut().undo();
        h.run_steps(2);
        let long = "Fitted naca2412: 2 × 25 control points, max deviation 4.51e-06, within 1e-05, in 32 ms. ".repeat(4);
        h.state_mut().set_status(long.trim_end());
        h.run_steps(3);
        shot(&mut h, &format!("p7_{size}_long"));
        h.state_mut().open_path(std::path::Path::new("Z:/no/such/airfoil.dat"));
        h.run_steps(3);
        assert_eq!(h.state().status_kind, crate::messages::Kind::Error);
        shot(&mut h, &format!("p7_{size}_error"));
        // Every menu, each with items not available.
        let menus = [("file", egui::Key::F), ("edit", egui::Key::E), ("fit", egui::Key::I), ("runs", egui::Key::R), ("view", egui::Key::V), ("help", egui::Key::H)];
        for (name, letter) in menus {
            key(&mut h, letter, egui::Modifiers::ALT);
            h.run_steps(2);
            shot(&mut h, &format!("p7_{size}_menu_{name}"));
            if name == "view" {
                // Where the window is too narrow for the report column, the
                // item says so rather than claiming a column not shown.
                use egui_kittest::kittest::NodeT;
                let fits = h.state().regions.column_fits;
                assert_eq!(h.get_by_label("Report column").accesskit_node().is_disabled(), !fits, "at {size}");
            }
            h.key_press(egui::Key::Escape);
            h.run_steps(2);
        }
        // A missed tolerance: a problem in the status line, its notice in
        // the report column.
        h.state_mut().new_naca_airfoil("2412", 12, true);
        {
            let s = &mut h.state_mut().settings;
            s.tolerance_goal = true;
            s.auto_tolerance = false;
            s.tolerance = 1e-9;
        }
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
        assert!(matches!(h.state().status_kind, crate::messages::Kind::Problem(_)));
        shot(&mut h, &format!("p7_{size}_missed"));
        // The message log, all and errors only.
        h.get_by_label("Messages").click();
        h.run_steps(3);
        shot(&mut h, &format!("p7_{size}_log"));
        h.get_by_label("Errors only").click();
        h.run_steps(3);
        shot(&mut h, &format!("p7_{size}_log_errors"));
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        // The report column folded: the notice floats over the profile.
        h.state_mut().set_report_column(false);
        h.run_steps(3);
        clear_of_the_notice(&h, &size);
        shot(&mut h, &format!("p7_{size}_floating"));
        h.state_mut().set_report_column(true);
        h.run_steps(2);
    }
}

/// F1 opens Keyboard shortcuts, which finds a key by its action or the
/// key itself, and leaves the window live; F1 again closes it.
#[test]
fn f1_lists_the_keys() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(2);
    key(&mut h, egui::Key::F1, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().shortcuts.is_some());
    assert!(h.query_by_label("Fit report: Ctrl+R").is_some());
    h.input_mut().events.push(egui::Event::Text("explorer".into()));
    h.run_steps(3);
    assert!(h.query_by_label("Show or hide the project explorer: Ctrl+Shift+E").is_some());
    assert!(h.query_by_label("Fit report: Ctrl+R").is_none(), "the filter leaves it out");
    // The window behind takes its keys.
    key(&mut h, egui::Key::B, egui::Modifiers::COMMAND);
    assert!(!h.state().sidebar_visible);
    // Esc in its field closes it, as F1 does.
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().shortcuts.is_none());
    key(&mut h, egui::Key::F1, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().shortcuts.is_some());
    key(&mut h, egui::Key::F1, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().shortcuts.is_none());
}

/// Keyboard shortcuts opens at the top of its list, and an action too long
/// for its row wraps there instead of running into its key.
#[test]
fn the_shortcuts_list_opens_at_its_top_and_wraps_a_long_action() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(2);
    key(&mut h, egui::Key::F1, egui::Modifiers::NONE);
    h.run_steps(4);
    let row = |h: &Harness<'static, App>, label: &str| h.query_by_label(label).map(|n| n.rect()).expect(label);
    // The first row stands just under the title and the filter.
    // (The window carries its title as its name.)
    let window = h.query_all_by_label("Keyboard shortcuts").map(|n| n.rect()).max_by(|a, b| a.height().total_cmp(&b.height())).expect("the window");
    let first = row(&h, "Open an airfoil or a project: Ctrl+O");
    assert!(first.top() > window.top() && first.top() - window.top() < 130.0, "the list opens at its top: {first:?} in {window:?}");
    let long = row(&h, "Once no menu is open and no fit runs: let go of the pinned probe, else stop comparing runs, else give the keys back to the log: Esc");
    let one = row(&h, "Keyboard shortcuts: F1");
    assert!(long.height() > one.height() + 5.0, "the long action wraps onto a second line ({} against {})", long.height(), one.height());
}

/// The widget that has the keys, and where it is.
fn focused(h: &Harness<'static, App>) -> Option<(egui::Id, egui::Rect)> {
    let id = h.ctx.memory(|m| m.focused())?;
    Some((id, h.ctx.read_response(id)?.rect))
}

/// The rectangles the last frame stroked: where, how thick, in what colour.
fn strokes(h: &Harness<'static, App>) -> Vec<(egui::Rect, f32, egui::Color32)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(egui::Rect, f32, egui::Color32)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            egui::Shape::Rect(r) if r.stroke.width > 0.0 => out.push((r.rect, r.stroke.width, r.stroke.color)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &h.output().shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// The condition field has the keys as its column popup opens: it shows
/// them by its caret and its edge border, with no ring, so nothing covers
/// the example under it. Tabbing on through the popup, every control shows
/// the keys the same way: a 1-point border of its own, in the edge grey
/// (in ink where its border is the edge grey already), on its edge and
/// inside it; no ring is drawn anywhere.
#[test]
fn the_focus_is_shown_as_a_fields() {
    use egui_kittest::kittest::Queryable;
    let mut h = small_project(1500.0, 950.0);
    let (edge, ink) = (h.state().palette.edge, h.state().palette.ink);
    let column = crate::runs::column_named("Max deviation").unwrap();
    let head = h.state().explorer.sections.iter().find(|(c, _)| *c == column).unwrap().1;
    h.state_mut().open_column_popup(column, head);
    h.run_steps(3);
    let (condition, field) = focused(&h).expect("the condition has the keys");
    let popup = h.ctx.read_response(condition).unwrap().layer_id;
    let hint = h.get_by_label("for example >1e-5, <=12, =5 or !=3").rect();
    shot(&mut h, "f_focus_condition");
    let no_ring = |h: &Harness<'static, App>| {
        let thick: Vec<_> = strokes(h).into_iter().filter(|s| s.1 >= crate::theme::Line::Thick.width()).collect();
        assert!(thick.is_empty(), "rings drawn: {thick:?}");
    };
    no_ring(&h);
    let own = |h: &Harness<'static, App>, at: egui::Rect| {
        // On the control: inside it (a check box's box), or round it no
        // taller than a control (a field's frame round its text).
        let on = |r: egui::Rect| at.expand(0.5).contains_rect(r) || (r.expand(0.5).contains_rect(at) && r.height() <= crate::theme::size::CONTROL_HEIGHT + 0.5);
        strokes(h).into_iter().any(|(r, width, color)| width == 1.0 && (color == edge || color == ink) && on(r))
    };
    assert!(own(&h, field), "the field's edge border");
    assert!(!field.intersects(hint), "the example under the field stays clear");
    let mut stops = 0;
    for _ in 0..12 {
        key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
        // As far as the keys stay in the popup.
        let Some((id, at)) = focused(&h).filter(|(id, _)| h.ctx.read_response(*id).is_some_and(|r| r.layer_id == popup)) else { break };
        no_ring(&h);
        assert!(own(&h, at), "the control at {at:?} ({id:?}) shows the keys by a border of its own");
        stops += 1;
    }
    assert!(stops > 2, "the popup's controls take the keys in turn");
}

/// Preferences and Keyboard shortcuts leave the main window live, and take
/// only the keys meant for them: Enter in the main window, or in a dialog
/// over them, does not close them; Esc in them while a fit runs closes
/// them and leaves the fit running; F1 does nothing while a field is typed
/// in, brings Keyboard shortcuts the keys from the main window, and closes
/// it from inside it.
#[test]
fn windows_beside_the_main_window_take_only_their_own_keys() {
    use crate::dialogs::{Dialog, Section};
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(2);
    let commit_a_field = |h: &mut Harness<'static, App>| {
        let field = settings_control(h, "Control points");
        click_at(h, field.left() + 30.0, field.center().y);
        assert!(h.state().typing(&h.ctx), "the field has the keys");
        key(h, egui::Key::Enter, egui::Modifiers::NONE);
        // Enter again, with nothing focused: the log's Load settings.
        key(h, egui::Key::Enter, egui::Modifiers::NONE);
    };
    h.state_mut().open_preferences(Section::Appearance);
    h.run_steps(4);
    commit_a_field(&mut h);
    assert!(h.state().preferences.is_some(), "Enter in the main window left Preferences open");
    h.state_mut().preferences = None;
    h.state_mut().toggle_shortcuts();
    h.run_steps(4);
    commit_a_field(&mut h);
    assert!(h.state().shortcuts.is_some(), "Enter in the main window left Keyboard shortcuts open");
    h.state_mut().shortcuts = None;
    h.run_steps(2);

    // F1 while a field is typed in is the field's: nothing opens.
    let field = settings_control(&h, "Control points");
    click_at(&mut h, field.left() + 30.0, field.center().y);
    key(&mut h, egui::Key::F1, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().shortcuts.is_none(), "F1 fired while typing");
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    // From the main window F1 opens it, and again, open, gives it the keys
    // back; in it, F1 closes it.
    key(&mut h, egui::Key::F1, egui::Modifiers::NONE);
    h.run_steps(4);
    let filter = focused(&h).expect("the filter has the keys");
    click_at(&mut h, field.left() + 30.0, field.center().y);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    assert!(focused(&h).is_none_or(|(id, _)| id != filter.0));
    key(&mut h, egui::Key::F1, egui::Modifiers::NONE);
    h.run_steps(4);
    assert!(h.state().shortcuts.is_some(), "F1 from the main window does not close it");
    assert_eq!(focused(&h).map(|(id, _)| id), Some(filter.0), "the filter has the keys again");
    key(&mut h, egui::Key::F1, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().shortcuts.is_none(), "F1 in it closes it");

    // Enter in a dialog over Preferences is the dialog's.
    h.state_mut().open_preferences(Section::Appearance);
    h.run_steps(4);
    h.state_mut().dialog = Some(Dialog::naca(&h.state().store));
    h.run_steps(4);
    h.input_mut().events.push(egui::Event::Text("0012".into()));
    h.run_steps(2);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "Enter pressed Create");
    assert!(h.state().preferences.is_some(), "and left Preferences open");

    // Opened again at its other section, the section's first control takes
    // the keys.
    h.state_mut().open_preferences(Section::Appearance);
    h.run_steps(4);
    let mode = focused(&h).expect("Mode has the keys");
    h.state_mut().open_preferences(Section::Motion);
    h.run_steps(4);
    let scrolling = focused(&h).expect("a control has the keys");
    // The first row under the Motion head, whose reset icon is "Default".
    let head = h.get_by_label("Default").rect();
    let under = scrolling.1.top() - head.bottom();
    assert!(scrolling.0 != mode.0 && (0.0..10.0).contains(&under), "Scrolling has the keys: {scrolling:?} under {head:?}");
    // In it, Enter presses Close (its default).
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().preferences.is_none(), "Enter in it pressed Close");

    // Esc in Preferences while a sweep runs closes Preferences; the sweep
    // runs on, and Esc in the main window then cancels it.
    h.state_mut().new_naca_airfoil("2412", 201, true);
    {
        let app = h.state_mut();
        app.settings.control_points.value.set(10);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(60);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    h.state_mut().open_preferences(Section::Appearance);
    h.run_steps(4);
    assert!(h.state().fitting(), "the sweep runs");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(1);
    assert!(h.state().preferences.is_none(), "Esc closed Preferences");
    assert!(h.state().fitting(), "and left the sweep running");
    // Esc in the main window asks; Cancel sweep cancels it.
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::CancelJob)), "Esc asks before the sweep is cancelled");
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Cancel sweep").click();
    h.run_steps(1);
    finish(&mut h);
    assert!(h.state().status.contains("ancel"), "{}", h.state().status);
}

/// A dialog is placed once, as it opens: while its content changes its top
/// stays, so the field typed in and the buttons stay under the caret and
/// the pointer (New NACA airfoil as digits are typed).
#[test]
fn a_dialog_stays_where_it_opened() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().store.set_string("naca_code", "2412");
    h.state_mut().dialog = Some(Dialog::naca(&h.state().store));
    h.run_steps(6);
    let place = |h: &Harness<'static, App>| (h.get_by_label("Closed").rect(), h.get_by_label("Open").rect(), h.get_by_label("Cancel").rect());
    let opened = place(&h);
    for code in ["", "2", "2012", "0412", "0000", "2412"] {
        if let Some(Dialog::Naca(naca)) = h.state_mut().dialog.as_mut() {
            naca.code = code.into();
        }
        h.run_steps(3);
        assert_eq!(place(&h), opened, "with {code:?}");
    }
}

/// New NACA airfoil's sentence takes two lines at most, for every code, so
/// the room it keeps holds it.
#[test]
fn the_naca_sentence_fits_two_lines() {
    use crate::theme::{size, typeface};
    let h = harness();
    let width = size::DIALOG_NARROW - 2.0 * size::INSET;
    let font = egui::FontId::proportional(typeface::READING);
    let lines = |text: String| h.ctx.fonts_mut(|f| f.layout(text, font.clone(), egui::Color32::WHITE, width).rows.len());
    for k in 0..10_000 {
        let said = crate::dialogs::decode(&format!("{k:04}"));
        assert!(lines(said.clone()) <= 2, "{said}");
    }
    assert!(lines(crate::dialogs::decode("24")) <= 2);
}

/// The temperature slider has the keys' ring and its keys: Left and Right
/// step 5, Page Up and Page Down 25, Home and End go to the ends, 0 back to
/// neutral.
#[test]
fn the_temperature_slider_takes_its_keys() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().set_theme(None, Some(0));
    h.state_mut().open_preferences(crate::dialogs::Section::Appearance);
    h.run_steps(4);
    // Mode has the keys; Tab gives them to the slider.
    key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
    for (k, readout) in [
        (egui::Key::ArrowRight, "Warm 5"),
        (egui::Key::PageUp, "Warm 30"),
        (egui::Key::ArrowLeft, "Warm 25"),
        (egui::Key::End, "Warm 100"),
        (egui::Key::PageDown, "Warm 75"),
        (egui::Key::Home, "Cool 100"),
        (egui::Key::Num0, "Neutral"),
    ] {
        key(&mut h, k, egui::Modifiers::NONE);
        // Neutral is also the reset icon's name.
        let at_least = if readout == "Neutral" { 2 } else { 1 };
        assert!(h.query_all_by_label(readout).count() >= at_least, "{k:?} gives {readout}");
    }
    key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
    shot(&mut h, "p8_slider_focused");
    std::thread::sleep(Duration::from_millis(80));
    h.run_steps(2);
    assert_eq!(h.state().temperature, -5, "applied");
    assert!(h.state().preferences.is_some(), "the arrows did not move the keys out");
}

/// Every dialog in its states (Logbook section 7.7), as screenshots into
/// SPLINE_AIRFOIL_DESIGNER_SHOTS named `p8_{prefix}_{state}`; `only` picks states.
fn dialog_states(width: f32, height: f32, mode: crate::theme::ThemeMode, prefix: &str, only: Option<&[&str]>) {
    use crate::dialogs::{Confirm, Dialog, Section};
    use crate::update::{Failure, Kind, Release, ReleaseFile, UpdateDialog};
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness_of(width, height);
    h.state_mut().set_theme(Some(mode), Some(0));
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(2);
    for n in [20, 25, 30] {
        h.state_mut().settings.control_points.value.set(n);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().new_naca_airfoil("0012", 81, true);
    h.run_steps(2);
    let project = dir.path().join("library.asfproj");
    save_project(h.state().projects.file.as_ref().unwrap(), &project);
    let notes = "The second release.\n\n## Changes\n\n- **Corners are joined with G0.** A junction on a corner.\n- Sections can be Bézier curves.\n- The log keeps every run of a session.";
    let release = Release {
        version: "9.9.9".into(),
        notes: notes.into(),
        file: Some(ReleaseFile { name: "SplineAirfoilDesigner-9.9.9-windows-x64.msi".into(), url: "https://example.invalid/9.9.9.msi".into(), size: 4_700_000, kind: Kind::Msi }),
    };
    let mistakes = "e387 typed by hand\n1 0\n0.75 0.03\n0.5 0.05\n0.25 0.055\n0.1 0.04\n0 0\n0 0\n0.1 -0.04\n0.25 -0.055\n0.5 -0.05\n0.75 -0.03\n1 0\n0 0\n";
    type Setup = Box<dyn Fn(&mut Harness<'static, App>)>;
    let states: Vec<(&str, Setup)> = vec![
        ("naca_typed", Box::new(|h| h.state_mut().dialog = Some(Dialog::naca(&h.state().store)))),
        (
            "naca_empty",
            Box::new(|h| {
                h.state_mut().store.set_string("naca_code", "");
                h.state_mut().dialog = Some(Dialog::naca(&h.state().store));
            }),
        ),
        (
            "naca_2012",
            Box::new(|h| {
                h.state_mut().store.set_string("naca_code", "2012");
                h.state_mut().dialog = Some(Dialog::naca(&h.state().store));
            }),
        ),
        ("export_cad", Box::new(|h| h.state_mut().dialog = Some(Dialog::cad(&h.state().store)))),
        ("save_dat", Box::new(|h| h.state_mut().dialog = Some(Dialog::points_per_side(81)))),
        ("preferences", Box::new(|h| h.state_mut().open_preferences(Section::Appearance))),
        (
            "delete_runs",
            Box::new(|h| {
                let numbers: Vec<_> = h.state().projects.runs().iter().map(|r| r.number).collect();
                h.state_mut().projects.selected = numbers.into_iter().map(Row::Run).collect();
                h.state_mut().confirm_delete_runs();
            }),
        ),
        (
            "remove_airfoil",
            Box::new(|h| {
                let first = h.state().projects.runs()[0].number;
                h.state_mut().select_run(Row::Run(first));
                h.run_steps(2);
                h.state_mut().confirm_remove_airfoil();
            }),
        ),
        (
            "replace_file",
            Box::new(|h| {
                h.state_mut().dialog = Some(Dialog::Confirm(Confirm {
                    title: "Save project as".into(),
                    message: "library.asfproj already exists. Replace it?".into(),
                    accept: "Replace library.asfproj".into(),
                    destructive: true,
                    other: None,
                    other_destructive: false,
                    otherwise: None,
                    named: None,
                    save_first: false,
                    default: crate::dialogs::Choice::Cancel,
                    cancelled: "Save cancelled".into(),
                    then: Box::new(|_| {}),
                }))
            }),
        ),
        (
            "unsaved_changes",
            Box::new(move |h| {
                h.state_mut().projects.path = Some(project.clone());
                h.state_mut().projects.modified = true;
                h.state_mut().confirm_discard("New project cancelled", |_| {});
            }),
        ),
        ("mistakes", Box::new(move |h| h.state_mut().open_bytes("e387_typed.dat", mistakes.as_bytes(), None))),
        ("load", Box::new(|h| h.state_mut().open_bytes("drawn.dat", drawn_naca(250.0, 3.0, (40.0, -15.0), 3).as_bytes(), None))),
        (
            "load_placed",
            Box::new(|h| {
                h.state_mut().store.set_bool("load/normalize", true);
                h.state_mut().store.set_bool("load/align", true);
                h.state_mut().open_bytes("drawn.dat", drawn_naca(250.0, 3.0, (40.0, -15.0), 3).as_bytes(), None);
            }),
        ),
        (
            "opening",
            Box::new(|h| {
                let saved = h.state().projects.path.clone().unwrap();
                h.state_mut().file_slice = Duration::ZERO;
                h.state_mut().discard_confirmed = true;
                assert!(h.state_mut().open_project(&saved));
            }),
        ),
        (
            "saving",
            Box::new(|h| {
                h.state_mut().file_slice = Duration::ZERO;
                h.state_mut().on_save_project();
            }),
        ),
        ("update", Box::new(move |h| h.state_mut().dialog = Some(Dialog::Update(UpdateDialog { release: release.clone(), download: None, failed: None })))),
        (
            "update_failed",
            Box::new({
                let release = h.state().updates.latest.clone();
                move |h| {
                    let release = release.clone().unwrap_or_else(|| Release { version: "9.9.9".into(), notes: "The second release.".into(), file: None });
                    let failed = Failure::Download("The download failed: the connection was reset. Try again, or download it from the release page.".into());
                    h.state_mut().dialog = Some(Dialog::Update(UpdateDialog { release, download: None, failed: Some(failed) }));
                }
            }),
        ),
        ("about", Box::new(|h| h.state_mut().dialog = Some(Dialog::about()))),
        ("about_licence", Box::new(|h| h.state_mut().dialog = Some(Dialog::About { licence: true }))),
        ("shortcuts", Box::new(|h| h.state_mut().toggle_shortcuts())),
    ];
    for (name, setup) in states {
        if only.is_some_and(|only| !only.contains(&name)) {
            continue;
        }
        setup(&mut h);
        // A small project is written in a few frames: shown on its way.
        h.run_steps(if name == "saving" { 2 } else { 6 });
        shot(&mut h, &format!("p8_{prefix}_{name}"));
        let app = h.state_mut();
        app.file_slice = Duration::from_millis(10);
        (app.dialog, app.preferences, app.shortcuts) = (None, None, None);
        h.run_steps(2);
    }
}

/// The dialogs open in every state, dark, in the reference window.
#[test]
fn every_dialog_in_its_states() {
    dialog_states(1500.0, 950.0, crate::theme::ThemeMode::Dark, "1500_dark", None);
}

/// The dialogs light, and in the smaller windows: the largest ones at the
/// least window.
#[test]
#[ignore = "screenshots only: run with SPLINE_AIRFOIL_DESIGNER_SHOTS"]
fn every_dialog_light_and_small() {
    use crate::theme::ThemeMode;
    dialog_states(1500.0, 950.0, ThemeMode::Light, "1500_light", None);
    dialog_states(1366.0, 768.0, ThemeMode::Dark, "1366_dark", None);
    let largest = ["export_cad", "preferences", "mistakes", "load", "update", "update_failed", "about_licence", "shortcuts", "naca_typed"];
    dialog_states(911.0, 512.0, ThemeMode::Light, "911_light", Some(&largest));
}

/// A dialog over a real project (a copy of the one SPLINE_AIRFOIL_DESIGNER_LIBRARY
/// names): Preferences beside the log, at the reference window.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn a_dialog_over_a_library() {
    let (mut h, _dir) = library_harness();
    h.state_mut().open_preferences(crate::dialogs::Section::Appearance);
    h.run_steps(6);
    shot(&mut h, "p8_library_preferences");
}

/// The lamp of the log's current row: whether it asks for the user.
fn current_needs_attention(h: &Harness<'static, App>) -> bool {
    let app = h.state();
    let lamp = match app.explorer.current {
        Some(Row::Run(n)) => app.projects.run(n).and_then(crate::runs::run_attention),
        Some(Row::Search(s)) => app.projects.search(s).and_then(crate::runs::search_attention),
        Some(Row::Airfoil(_)) | None => None,
    };
    lamp.is_some_and(|a| a.alert())
}

/// Phase 9: F8 and Shift+F8 walk the rows that need attention, wrapping,
/// from anywhere; Z zooms the profile and the trace to the shown run's
/// worst point, and a second Z puts both back.
#[test]
fn f8_walks_the_runs_that_need_attention_and_z_zooms_to_the_worst_point() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    assert!(!current_needs_attention(&h));
    let mut seen = vec![];
    for _ in 0..3 {
        key(&mut h, egui::Key::F8, egui::Modifiers::NONE);
        h.run_steps(2);
        assert!(current_needs_attention(&h), "F8 lands on a row with an alert lamp");
        seen.push(h.state().explorer.current.unwrap());
    }
    assert_eq!(h.state().projects.selected.len(), 1, "the row is selected");
    let distinct: std::collections::BTreeSet<Row> = seen.iter().copied().collect();
    assert_eq!(distinct.len(), 2, "the missed run and the one that did not converge: {seen:?}");
    assert_eq!(seen[2], seen[0], "the walk wraps");
    key(&mut h, egui::Key::F8, egui::Modifiers::SHIFT);
    h.run_steps(2);
    assert_eq!(h.state().explorer.current, Some(seen[1]), "Shift+F8 goes back");
    key(&mut h, egui::Key::F8, egui::Modifiers::SHIFT);
    h.run_steps(2);
    assert_eq!(h.state().explorer.current, Some(seen[0]));
    // The missed run, with the status line.
    let missed = seen.iter().copied().find(|r| matches!(r, Row::Run(n) if h.state().projects.run(*n).is_some_and(|r| crate::runs::run_attention(r) == Some(crate::runs::Attention::Missed)))).unwrap();
    while h.state().explorer.current != Some(missed) {
        key(&mut h, egui::Key::F8, egui::Modifiers::NONE);
    }
    h.run_steps(4);
    let Row::Run(n) = missed else { unreachable!() };
    assert!(h.state().status.starts_with(&format!("Run {n} missed its tolerance: ")) && h.state().status.ends_with(" of 2 that need attention"), "{}", h.state().status);
    // A problem's message: the lamp of the row F8 went to.
    assert_eq!(h.state().status_kind, crate::messages::Kind::Problem(crate::theme::Glyph::LampMissed));
    // The count's ", 1 missed" is a text button that does what F8 does.
    let other = seen.iter().copied().find(|r| *r != missed).unwrap();
    let clause = rects_of(&h, "1 missed").into_iter().next().expect("the count's missed clause");
    click_at(&mut h, clause.center().x, clause.center().y);
    assert_eq!(h.state().explorer.current, Some(other), "the click went to the next run that needs attention");
    key(&mut h, egui::Key::F8, egui::Modifiers::SHIFT);
    h.run_steps(2);
    assert_eq!(h.state().explorer.current, Some(missed));
    for (name, w, ht, dark) in [("1500", 1500.0, 950.0, false), ("1500_dark", 1500.0, 950.0, true), ("1366", 1366.0, 768.0, false)] {
        h.set_size(egui::vec2(w, ht));
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.run_steps(4);
        shot(&mut h, &format!("p9_f8_{name}"));
    }
    h.set_size(egui::vec2(1500.0, 950.0));
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    // No glides: each frame shows where the view ends.
    h.state_mut().zoom_ms = 0;
    h.run_steps(4);
    // Z: the profile a twentieth as wide, on the worst point; the trace on
    // the stations inside it.
    let before = h.state().main_plot.view.shown.unwrap();
    let followed = h.state().main_plot.view.follow;
    assert!(!h.state().trace.zoomed());
    key(&mut h, egui::Key::Z, egui::Modifiers::NONE);
    h.run_steps(6);
    let after = h.state().main_plot.view.shown.unwrap();
    let ratio = before.width() / after.width();
    assert!((15.0..=25.0).contains(&ratio), "about 20 times: {ratio}");
    let worst = h.state_mut().worst_point().unwrap();
    let q = h.state().main_plot.data()[worst];
    let centre = [(after.min()[0] + after.max()[0]) / 2.0, (after.min()[1] + after.max()[1]) / 2.0];
    assert!((centre[0] - q.x).abs() < after.width() * 0.05 && (centre[1] - q.y).abs() < after.height() * 0.05, "centred on the worst point");
    assert!(h.state().trace.zoomed(), "the trace follows");
    let (lo, hi) = h.state().trace.drawn.view;
    assert!(hi - lo < 0.1, "the stations in the profile's view: {lo}..{hi}");
    assert!(h.state().main_plot.drawn.worst.is_some(), "the worst point is marked while zoomed to it");
    let readout = h.state().main_plot.view.zoom_readout.clone().expect("the zoom readout beside the autoscale icon");
    assert!(readout.starts_with("Zoomed ") && readout.ends_with(" times") && !readout.contains("out"), "{readout}");
    for (name, w, ht, dark) in [("1500", 1500.0, 950.0, false), ("1500_dark", 1500.0, 950.0, true), ("1366", 1366.0, 768.0, false)] {
        h.set_size(egui::vec2(w, ht));
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.run_steps(6);
        shot(&mut h, &format!("p9_z_{name}"));
    }
    h.set_size(egui::vec2(1500.0, 950.0));
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.run_steps(4);
    // Panned away, a triangle at the edge points to it.
    h.state_mut().main_plot.view.follow = false;
    let away = egui_plot::PlotBounds::from_min_max([after.min()[0] + 3.0 * after.width(), after.min()[1]], [after.max()[0] + 3.0 * after.width(), after.max()[1]]);
    h.state_mut().main_plot.put_back(Some(away));
    h.run_steps(4);
    assert!(h.state().main_plot.drawn.worst_away.is_some(), "the triangle points to the worst point");
    shot(&mut h, "p9_z_away_1500");
    // Again: both back.
    key(&mut h, egui::Key::Z, egui::Modifiers::NONE);
    h.run_steps(6);
    assert_eq!(h.state().main_plot.view.follow, followed, "the profile as before");
    assert!(!h.state().trace.zoomed(), "the trace whole again");
    let back = h.state().main_plot.view.shown.unwrap();
    assert!((back.width() - before.width()).abs() < before.width() * 1e-3, "{back:?} {before:?}");
    assert!((back.min()[0] - before.min()[0]).abs() < before.width() * 1e-3);
}

/// F8 with no row that needs attention says so.
#[test]
fn f8_with_no_run_that_needs_attention_says_so() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    key(&mut h, egui::Key::F8, egui::Modifiers::NONE);
    assert_eq!(h.state().status, crate::log::NO_ATTENTION);
}

/// Moves the pointer to `at` and lets a frame see it.
fn hover_at(h: &mut Harness<'static, App>, at: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(2);
}

/// Phase 9: the selected runs of the shown run's airfoil are compared
/// with it: phantom curves on the profile and lines in the trace (at most
/// three, the nearest in the log), the title row and the report naming
/// them, the hover linked both ways with the log, Stop comparing.
#[test]
fn selected_runs_of_the_airfoil_are_compared_with_the_shown_one() {
    use egui_kittest::kittest::Queryable;
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().zoom_ms = 0;
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    let order = h.state_mut().table().order.clone();
    for n in [2, 3, 24] {
        h.state_mut().click_run(Row::Run(n), &order, egui::Modifiers::COMMAND);
    }
    // One of another airfoil: not compared.
    h.state_mut().click_run(Row::Run(4), &order, egui::Modifiers::COMMAND);
    h.run_steps(4);
    assert_eq!(h.state().projects.shown_run, Some(1), "the shown run stays");
    {
        let c = &h.state().comparing;
        let rows: Vec<Row> = c.rows.iter().map(|(r, _)| *r).collect();
        assert_eq!(rows, [Row::Run(2), Row::Run(3), Row::Run(24)]);
        assert_eq!((c.total, c.other_airfoils), (3, 1));
        assert_eq!(c.title_words().unwrap().0, ", compared with run 2, run 3 and run 24");
    }
    let plot = &h.state().main_plot;
    assert!(plot.drawn.layers.contains(&"compared runs"), "{:?}", plot.drawn.layers);
    let layers = &plot.drawn.layers;
    assert!(layers.iter().position(|l| *l == "compared runs") < layers.iter().position(|l| *l == "curve"), "under the shown curve");
    assert_eq!(plot.drawn.compared_labels.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["run 2", "run 3", "run 24, cancelled"], "a cancelled run says so");
    assert_eq!(h.state().trace.drawn.compared_lines, 6, "a deviation and a curvature line each");
    assert!(h.query_by_label("run 1, compared with run 2, run 3 and run 24").is_some(), "the title row");
    // The report stays the shown run's, under a line that names the
    // selection and the runs compared with it.
    let line = "5 runs selected; the plots compare run 1 with run 2, run 3 and run 24; 1 of another airfoil is not drawn";
    assert_eq!(h.state_mut().report_head(), (Some(line.to_string()), "Run 1".to_string()));
    assert!(h.query_by_label(line).is_some(), "drawn over the run");
    assert!(h.state().verdict().is_some(), "with its verdict");
    // The trace's labels stand inside their channels, clear of the next
    // channel's title line.
    {
        let trace = &h.state().trace.drawn;
        assert_eq!(trace.compared_labels.len(), 6, "{:?}", trace.compared_labels);
        for label in &trace.compared_labels {
            let inside = trace.channels.iter().any(|(_, _, area)| area.shrink2(egui::vec2(0.0, crate::theme::size::CONTROL_GAP - 0.5)).contains_rect(*label));
            assert!(inside, "{label:?} in {:?}", trace.channels);
        }
    }
    for (name, w, ht, dark) in [("1500", 1500.0, 950.0, false), ("1500_dark", 1500.0, 950.0, true), ("1366", 1366.0, 768.0, false), ("911", 911.0, 512.0, false)] {
        h.set_size(egui::vec2(w, ht));
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.run_steps(5);
        shot(&mut h, &format!("p9_compare_{name}"));
    }
    // Narrow, the title row says how many (or, narrower, drops the run).
    assert!(h.query_by_label("run 1, compared with run 2, run 3 and run 24").is_none());
    h.set_size(egui::vec2(1500.0, 950.0));
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.run_steps(4);
    // Past three: the nearest three, and the key says so.
    h.state_mut().click_run(Row::Run(25), &order, egui::Modifiers::COMMAND);
    h.run_steps(4);
    {
        let c = &h.state().comparing;
        assert_eq!(c.rows.iter().map(|(r, _)| *r).collect::<Vec<_>>(), [Row::Run(2), Row::Run(3), Row::Run(24)], "the three nearest run 1");
        assert_eq!(c.title_words().unwrap().0, ", compared with 3 of 4 selected runs");
    }
    assert!(h.state().main_plot.drawn.key.contains(&"3 of 4 selected runs drawn".to_string()), "{:?}", h.state().main_plot.drawn.key);
    assert_eq!(
        h.state_mut().report_head().0.unwrap(),
        "6 runs selected; the plots compare run 1 with run 2, run 3 and run 24, the nearest 3 of 4 in the log; 1 of another airfoil is not drawn"
    );
    shot(&mut h, "p9_compare_cap_1500");
    // The log's row under the pointer draws its run's lines in ink.
    let log = h.state().regions.log.unwrap();
    let cell = rects_of(&h, "24").into_iter().filter(|r| log.contains_rect(*r)).min_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
    hover_at(&mut h, cell.center());
    h.run_steps(2);
    assert_eq!(h.state().main_plot.compared_ink, Some(2), "run 24's lines in ink");
    shot(&mut h, "p9_compare_log_hover_1500");
    // A compared run under the pointer on the profile: its tooltip, its
    // row's hover fill; a click shows it, the selection unchanged. Here
    // the compared lines run within a point of the shown curve, which has
    // the pointer there; a label is its run's.
    let spot = h.state().main_plot.drawn.compared_labels[1].0.center();
    hover_at(&mut h, spot);
    let k = h.state().main_plot.drawn.compared_hover.expect("a compared line under the pointer");
    let row = h.state().comparing.rows[k].0;
    assert_eq!(h.state().explorer.hovered_on_plot, Some(row));
    shot(&mut h, "p9_compare_profile_hover_1500");
    let selected = h.state().projects.selected.clone();
    h.input_mut().events.push(egui::Event::PointerButton { pos: spot, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
    h.input_mut().events.push(egui::Event::PointerButton { pos: spot, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
    h.run_steps(4);
    let Row::Run(number) = row else { unreachable!() };
    assert_eq!(h.state().projects.shown_run, Some(number), "the clicked run is shown");
    assert_eq!(h.state().projects.selected, selected, "the selection stays");
    assert_eq!(h.state().comparing.total, 4, "the run shown before is compared now");
    let (line, title) = h.state_mut().report_head();
    assert_eq!(title, format!("Run {number}"), "the report follows the shown run");
    assert!(line.unwrap().starts_with(&format!("6 runs selected; the plots compare run {number} with ")));
    // Stop comparing: Esc selects the shown run alone.
    hover_at(&mut h, egui::pos2(5.0, 5.0));
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(h.state().projects.selected.len(), 1);
    assert!(!h.state().comparing.any());
    assert!(h.state().main_plot.compared.is_empty() && h.state().trace.drawn.compared_lines == 0);
    assert_eq!(h.state_mut().report_head().0, None, "one run selected: its title names it");
}

/// With several rows selected the report stays the shown run's, under a
/// line naming the selection and what the plots draw of it, for every
/// kind of row and wherever the shown run stands.
#[test]
fn the_report_of_several_rows_selected_names_them_over_the_shown_run() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().zoom_ms = 0;
    let head = |h: &mut Harness<'static, App>| {
        h.run_steps(3);
        h.state_mut().report_head()
    };
    let order = |h: &mut Harness<'static, App>| h.state_mut().table().order.clone();
    // The shown run not among the selection: it is said.
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    let rows = order(&mut h);
    for n in [2, 3, 1] {
        h.state_mut().click_run(Row::Run(n), &rows, egui::Modifiers::COMMAND);
    }
    assert_eq!(
        head(&mut h),
        (Some("2 runs selected; the plots compare run 1 (not selected) with run 2 and run 3".into()), "Run 1".into())
    );
    shot(&mut h, "p9_report_not_selected_1500");
    // Only runs of another airfoil beside the shown one: it alone is drawn.
    h.state_mut().select_run(Row::Run(1));
    h.state_mut().click_run(Row::Run(4), &rows, egui::Modifiers::COMMAND);
    assert_eq!(head(&mut h).0.unwrap(), "2 runs selected; the plots show run 1 alone; 1 of another airfoil is not drawn");
    h.state_mut().click_run(Row::Run(5), &rows, egui::Modifiers::COMMAND);
    assert_eq!(head(&mut h).0.unwrap(), "3 runs selected; the plots show run 1 alone; 2 of other airfoils are not drawn");
    // A search and a run: the search shows the fit it ended on, and is
    // named as the title row names it where it is compared.
    let search = h.state().projects.searches()[0].number;
    let ended_on = {
        let p = &h.state().projects;
        p.search_result(p.search(search).unwrap()).unwrap().number
    };
    h.state_mut().select_run(Row::Search(search));
    h.run_steps(3);
    assert_eq!(h.state().projects.shown_run, Some(ended_on));
    h.state_mut().click_run(Row::Run(4), &rows, egui::Modifiers::COMMAND);
    assert_eq!(
        head(&mut h),
        (Some(format!("1 run and 1 search selected; the plots compare run {ended_on} with run 4")), format!("Run {ended_on}"))
    );
    // A search's runs: another of its fits selected too.
    h.state_mut().toggle_search(search, true);
    h.run_steps(2);
    let rows = order(&mut h);
    let fit = h.state().projects.file.as_ref().unwrap().fits_of(search).map(|r| r.number).find(|&n| n != ended_on).unwrap();
    h.state_mut().click_run(Row::Run(fit), &rows, egui::Modifiers::COMMAND);
    let line = head(&mut h).0.unwrap();
    assert!(line.starts_with(&format!("2 runs and 1 search selected; the plots compare run {ended_on} with ")), "{line}");
    assert!(line.contains(&format!("run {fit}")) && line.contains("run 4"), "{line}");
    shot(&mut h, "p9_report_search_1500");
    // That fit shown: the search's row holds it, and the search is compared
    // through the fit it ended on.
    h.state_mut().select_run(Row::Run(fit));
    h.run_steps(2);
    h.state_mut().click_run(Row::Search(search), &rows, egui::Modifiers::COMMAND);
    h.state_mut().click_run(Row::Run(4), &rows, egui::Modifiers::COMMAND);
    assert_eq!(
        head(&mut h),
        (Some(format!("2 runs and 1 search selected; the plots compare run {fit} with run 4 and search {search}")), format!("Run {fit}"))
    );
    h.state_mut().toggle_search(search, false);
    h.run_steps(2);
    // Airfoils' rows stand for their airfoils: none is compared.
    let rows = order(&mut h);
    let airfoils: Vec<Row> = rows.iter().copied().filter(|r| matches!(r, Row::Airfoil(_))).collect();
    assert_eq!(airfoils.len(), 2);
    h.state_mut().select_run(airfoils[0]);
    h.run_steps(2);
    h.state_mut().click_run(airfoils[1], &rows, egui::Modifiers::COMMAND);
    let shown = h.state().projects.shown_run.unwrap();
    assert_eq!(head(&mut h), (Some(format!("2 airfoils selected; the plots show run {shown} alone")), format!("Run {shown}")));
    h.run_steps(3);
    // While a fit runs: the fit, compared with the selected runs of its
    // airfoil.
    let rows = order(&mut h);
    h.state_mut().select_run(Row::Run(1));
    for n in [2, 3] {
        h.state_mut().click_run(Row::Run(n), &rows, egui::Modifiers::COMMAND);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    assert!(h.state().fitting());
    assert_eq!(
        head(&mut h),
        (Some("3 runs selected; the plots compare the fit with run 1, run 2 and run 3".into()), "Fitting".into())
    );
    h.state_mut().on_cancel();
    finish(&mut h);
    // None shown: a failed fit draws the selected runs alone.
    h.state_mut().select_run(Row::Run(1));
    for n in [2, 3] {
        h.state_mut().click_run(Row::Run(n), &rows, egui::Modifiers::COMMAND);
    }
    h.state_mut().show_failure("section 1 has 4 points, too few for its end conditions".into());
    let (line, title) = head(&mut h);
    assert_eq!(line.unwrap(), "3 runs selected; the plots compare run 1, run 2 and run 3");
    assert!(title.is_empty() && h.state().verdict().is_some_and(|v| v.short == "Failed"), "the failure's verdict under it");
    shot(&mut h, "p9_report_failed_1500");
}

/// Presses the primary button at `from` with `modifiers`, drags to `to`
/// in `steps`, and leaves the button down.
fn drag_to(h: &mut Harness<'static, App>, from: egui::Pos2, to: egui::Pos2, modifiers: egui::Modifiers, steps: usize) {
    h.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
    h.input_mut().events.push(egui::Event::PointerMoved(from));
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers });
    h.run_steps(1);
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        h.input_mut().events.push(egui::Event::PointerMoved(from + (to - from) * t));
        h.run_steps(1);
    }
}

/// Lets go of the primary button at `at`.
fn release_at(h: &mut Harness<'static, App>, at: egui::Pos2, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers });
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(2);
}

/// Phase 9: Shift-drag in the Chart view selects the runs inside a box
/// (Ctrl too adds them), without panning the chart.
#[test]
fn shift_drag_in_the_chart_selects_the_runs_in_a_box() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().select_run(Row::Run(1));
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    let points = h.state().comparison.drawn_points.clone();
    assert!(points.len() >= 6, "{points:?}");
    // A box round the points left of the middle of their spread.
    let (lo, hi) = points.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), (_, q)| (l.min(q.x), r.max(q.x)));
    let middle = (lo + hi) / 2.0;
    let top = points.iter().map(|(_, q)| q.y).fold(f32::INFINITY, f32::min) - 6.0;
    let bottom = points.iter().map(|(_, q)| q.y).fold(f32::NEG_INFINITY, f32::max) + 6.0;
    let inside: Vec<usize> = points.iter().filter(|(_, q)| q.x < middle).map(|(i, _)| *i).collect();
    assert!(!inside.is_empty() && inside.len() < points.len());
    let shown = h.state().comparison.view.shown;
    let (from, to) = (egui::pos2(lo - 6.0, top), egui::pos2(middle, bottom));
    drag_to(&mut h, from, to, egui::Modifiers::SHIFT, 6);
    assert!(h.state().comparison.drawn_box.is_some(), "the box while dragging");
    for (name, w, ht, dark) in [("1500", 1500.0, 950.0, false), ("1500_dark", 1500.0, 950.0, true)] {
        h.set_size(egui::vec2(w, ht));
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.run_steps(1);
        shot(&mut h, &format!("p9_box_drag_{name}"));
    }
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    release_at(&mut h, to, egui::Modifiers::SHIFT);
    assert_eq!(h.state().comparison.view.shown, shown, "the chart did not pan");
    assert!(h.state().comparison.view.follow, "a box is no move of the view: the chart still follows its runs");
    let numbers: std::collections::BTreeSet<u32> = inside.iter().map(|&i| h.state().explorer.points.as_ref().unwrap()[i].0).collect();
    // A closed search's fits by its row.
    let table = h.state_mut().table();
    let rows: std::collections::BTreeSet<Row> = numbers
        .iter()
        .map(|&n| if table.places.contains_key(&Row::Run(n)) { Row::Run(n) } else { Row::Search(h.state().projects.run(n).unwrap().search.unwrap()) })
        .collect();
    assert_eq!(h.state().projects.selected, rows, "the runs inside the box");
    assert_eq!(h.state().status, format!("Selected {}", crate::log::rows_words(&rows)));
    h.run_steps(3);
    shot(&mut h, "p9_box_after_1500");
    for size in [(1366.0, 768.0)] {
        h.set_size(egui::vec2(size.0, size.1));
        h.run_steps(4);
        shot(&mut h, "p9_box_after_1366");
    }
    h.set_size(egui::vec2(1500.0, 950.0));
    h.run_steps(4);
    // Ctrl+Shift adds the rest.
    let points = h.state().comparison.drawn_points.clone();
    let (lo, hi) = points.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), (_, q)| (l.min(q.x), r.max(q.x)));
    let top = points.iter().map(|(_, q)| q.y).fold(f32::INFINITY, f32::min) - 6.0;
    let bottom = points.iter().map(|(_, q)| q.y).fold(f32::NEG_INFINITY, f32::max) + 6.0;
    let add = egui::Modifiers::SHIFT | egui::Modifiers::COMMAND;
    drag_to(&mut h, egui::pos2((lo + hi) / 2.0, top), egui::pos2(hi + 6.0, bottom), add, 4);
    release_at(&mut h, egui::pos2(hi + 6.0, bottom), add);
    let all: std::collections::BTreeSet<Row> = h.state_mut().table().order.iter().copied().collect();
    assert_eq!(h.state().projects.selected, all, "all of them now");
}

/// Phase 9: while a sweep is on, the Chart view follows it on its own axes
/// and shows its plan before Fit: a ring on a dashed baseline at each value
/// along x that it fits, a cross at each it only leaves out. As the fits
/// finish the rings fill, the best so far is ringed in ink, and the plan
/// line says the lowest RMS deviation so far. When the sweep ends the
/// chart returns to the user's columns.
#[test]
fn the_chart_shows_the_sweep_plan() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let s = &mut h.state_mut().settings;
        s.degree.value.set(3);
        s.degree.toggle(true);
        s.degree.end.set(9);
        s.control_points.value.set(6);
        s.control_points.toggle(true);
        s.control_points.end.set(8);
    }
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    let expected = |app: &App| {
        let axes = crate::settings::sweep_axes(&app.settings);
        let (c, o) = (app.settings.spline_config().unwrap(), app.settings.optimization_config().unwrap());
        let (fits, left) = crate::settings::sweep_fits(&c, &o, &axes);
        let degree = |combo: &crate::settings::Combination| combo.iter().find(|(a, _)| *a == crate::settings::Axis::Degree).unwrap().1.as_f64();
        let mut planned: Vec<f64> = fits.iter().map(degree).collect();
        planned.dedup();
        let mut left: Vec<f64> = left.iter().map(degree).filter(|x| !planned.contains(x)).collect();
        left.dedup();
        (planned, left, fits.len())
    };
    {
        let app = h.state();
        let plan = app.comparison.plan.clone().expect("the chart shows the sweep's plan");
        let (planned, left, _) = expected(app);
        assert_eq!(plan.planned, planned.iter().map(|&x| (x, false)).collect::<Vec<_>>(), "a ring at each degree fitted, none done");
        assert_eq!(plan.left_out, left, "a cross at each degree only left out");
        assert!(!plan.left_out.is_empty(), "this sweep leaves the highest degrees out");
        assert_eq!(plan.best, None);
        assert_eq!((app.comparison.x_label.as_str(), app.comparison.y_label.as_str()), ("Degree", "RMS deviation"));
        assert!(app.comparison.points.is_empty(), "no run of these settings yet");
    }
    assert!(h.query_by_label(": the sweep").is_some(), "the sentence says the chart follows the sweep");
    for (name, w, ht, dark) in [("1500", 1500.0, 950.0, false), ("1500_dark", 1500.0, 950.0, true), ("1366", 1366.0, 768.0, false)] {
        h.set_size(egui::vec2(w, ht));
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.run_steps(3);
        shot(&mut h, &format!("p9_plan_before_{name}"));
    }
    h.set_size(egui::vec2(1500.0, 950.0));
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.run_steps(2);
    // Part-way: the first degrees done.
    h.state_mut().on_fit();
    let deadline = std::time::Instant::now() + Duration::from_secs(300);
    loop {
        h.step();
        let app = h.state();
        let done = app.comparison.plan.as_ref().map_or(0, |plan| plan.planned.iter().filter(|q| q.1).count());
        if done >= 2 && app.running.is_some() {
            break;
        }
        assert!(app.fitting(), "the sweep ended before two degrees were done");
        assert!(std::time::Instant::now() < deadline, "the sweep never got two degrees done");
        std::thread::sleep(Duration::from_millis(5));
    }
    {
        let app = h.state();
        let plan = app.comparison.plan.clone().unwrap();
        let lowest = app.running.as_ref().unwrap().lowest_so_far().expect("fits have finished");
        let best = plan.best.expect("the best so far is ringed");
        assert_eq!(best[1], lowest);
        assert!(app.comparison.points.iter().any(|q| *q == best), "the best is one of the sweep's points");
        let line = app.plan_line();
        let fits = expected(app).2;
        assert!(line.starts_with("Fitting the ") && line.contains(&format!(" of {fits}: degree ")), "{line}");
        assert!(line.ends_with(&format!(" control points. Lowest RMS deviation so far {}.", spline_airfoil_designer::formatting::number(lowest, ".2e"))), "{line}");
    }
    h.run_steps(1);
    shot(&mut h, "p9_plan_partway_1500");
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Dark), Some(0));
    h.run_steps(1);
    shot(&mut h, "p9_plan_partway_1500_dark");
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    finish(&mut h);
    h.run_steps(2);
    // The sweep put its best in the settings and stopped: the chart is the
    // user's columns again.
    let app = h.state();
    assert!(!app.settings.sweeping());
    assert!(app.comparison.plan.is_none(), "the plan went with the sweep");
    assert_eq!(app.comparison.x_label, crate::runs::COLUMNS[match app.explorer.x_axis {
        crate::runs::XAxis::Column(c) => c,
        crate::runs::XAxis::Sorted => unreachable!("the default chart is along a column"),
    }].name);
}

/// Phase 9: the probe is one place shared by the profile, the trace and
/// the Points table. The pointer on the profile's curve moves the trace's
/// hairline and gives the point's row in the Points table the hover fill;
/// the pointer on a row moves both. A click on the curve pins it (an ink
/// ring round the ring, a triangle on the trace's station axis, the row
/// brought into view) until the next click or Esc, and a pinned probe
/// stays at its station while another run is shown.
#[test]
fn the_probe_is_linked_across_the_profile_the_trace_and_the_points() {
    let mut h = traced(1500.0, 950.0, false, 61);
    h.state_mut().set_motion(0, 0);
    h.state_mut().set_report_tab(1);
    h.state_mut().set_point_kind(0);
    h.run_steps(3);
    // The pointer on the curve, a third along its first section.
    let curve = h.state().main_plot.drawn.curve[0].clone();
    let at = curve[curve.len() / 3];
    h.input_mut().events.push(egui::Event::PointerMoved(at + egui::vec2(0.0, 2.0)));
    h.run_steps(3);
    let i = h.state().probe.hover.expect("the curve under the pointer moves the probe");
    assert_eq!(h.state().main_plot.drawn.probe_hover, Some(i));
    assert!(h.state().main_plot.drawn.probe.is_some(), "the profile rings it");
    assert!(h.state().trace.drawn.hairline.is_some(), "the trace's hairline stands there");
    assert!(h.state().trace.drawn.readout.is_some());
    assert_eq!(h.state().explorer.points_probe, Some(i), "its row has the hover fill");
    // The worst tag stands over its stem: the legend gives way to it.
    let (tag, stem) = (h.state().trace.drawn.worst_tag.expect("the worst tag"), h.state().trace.drawn.worst_stem.unwrap());
    assert!(tag.x_range().contains(stem), "the tag {tag:?} over its stem at {stem}");
    shot(&mut h, "p9_probe_hover_1500");
    // The pointer on a row of the Points table moves both.
    let table = h.state_mut().point_table(1);
    let rows = &table.tables[0].1;
    let row = (0..rows.len()).find(|&k| k != i && !rects_of(&h, &rows[k].join(" ")).is_empty()).expect("a row in view");
    let cell = rects_of(&h, &rows[row].join(" "))[0];
    h.input_mut().events.push(egui::Event::PointerMoved(cell.center()));
    h.run_steps(3);
    assert_eq!(h.state().probe.hover, Some(row), "the row under the pointer");
    let ring = h.state().main_plot.drawn.probe.expect("the profile rings the row's point");
    let off = h.state().main_plot.drawn.data[row].distance(ring);
    assert!(off < 6.0, "the ring is at the row's point, {off} away");
    let hairline = h.state().trace.drawn.hairline.expect("the trace's hairline at the row's point");
    // A click on the curve pins it; the pointer leaving, it stays.
    h.input_mut().events.push(egui::Event::PointerMoved(at + egui::vec2(0.0, 2.0)));
    h.run_steps(2);
    click_at(&mut h, at.x, at.y + 2.0);
    h.run_steps(2);
    let pinned = h.state().probe.pinned().expect("a click on the curve pins the probe");
    assert_eq!(pinned, i);
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(5.0, 500.0)));
    h.run_steps(3);
    assert_eq!(h.state().probe.pinned(), Some(i), "it stays as the pointer leaves");
    assert!(h.state().main_plot.probe_pinned && h.state().main_plot.drawn.probe.is_some(), "the profile rings it twice");
    assert!(h.state().trace.drawn.pin.is_some(), "a triangle on the station axis");
    assert_ne!(h.state().trace.drawn.hairline, Some(hairline));
    assert_eq!(h.state().explorer.points_probe, Some(i));
    for (name, w, ht, dark) in [("1500", 1500.0, 950.0, false), ("1500_dark", 1500.0, 950.0, true), ("1366", 1366.0, 768.0, false)] {
        h.set_size(egui::vec2(w, ht));
        let mode = if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
        h.state_mut().set_theme(Some(mode), Some(0));
        h.run_steps(3);
        shot(&mut h, &format!("p9_probe_pinned_{name}"));
    }
    h.set_size(egui::vec2(1500.0, 950.0));
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.run_steps(2);
    // Another run shown: the pin stays at its station, on the same point
    // of the same airfoil.
    let station = h.state().probe.pin.and_then(|p| p.1).expect("its station, once the trace measured it");
    let search = h.state().projects.searches()[0].number;
    h.state_mut().toggle_search(search, true);
    let shown = h.state().projects.shown_run;
    let other = h.state().projects.runs().iter().map(|r| r.number).find(|n| Some(*n) != shown).expect("another run");
    h.state_mut().select_run(Row::Run(other));
    h.run_steps(4);
    assert_eq!(h.state().projects.shown_run, Some(other));
    assert_eq!(h.state().probe.pin, Some((i, Some(station))), "the pin stays at its station");
    assert!(h.state().trace.drawn.hairline.is_some() && h.state().main_plot.drawn.probe.is_some());
    shot(&mut h, "p9_probe_other_run_1500");
    // Esc lets go.
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().probe.pinned().is_none());
    assert!(h.state().main_plot.drawn.probe.is_none() && h.state().trace.drawn.hairline.is_none());
}

#[test]
fn a_pin_survives_a_sparser_outline() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    let at = h.state().main_plot.drawn.data[120];
    click_at(&mut h, at.x, at.y);
    let (_, Some(station)) = h.state().probe.pin.unwrap() else { panic!("no station") };
    h.state_mut().new_naca_airfoil("0012", 21, true);
    h.run_steps(4);
    let app = h.state();
    let i = (0..app.main_plot.data_len()).min_by(|&a, &b| {
        let distance = |j| (app.trace.station_of(j, &app.main_plot).unwrap() - station).abs();
        distance(a).total_cmp(&distance(b))
    }).unwrap();
    assert_eq!(app.probe.pin, Some((i, Some(station))));
    assert_eq!(app.explorer.point_selection, Some(((i, 0), (i, 2))));
    assert_eq!(app.explorer.points_probe, Some(i));
    h.state_mut().set_trace_folded(true);
    h.state_mut().new_naca_airfoil("4412", 11, true);
    h.run_steps(3);
    let app = h.state();
    assert!(app.regions.trace.is_none());
    let j = app.probe.pinned().expect("the hidden trace keeps the same station");
    assert_eq!(app.probe.pin, Some((j, Some(station))));
    assert!(j < app.main_plot.data_len());
    assert_eq!(app.explorer.point_selection, Some(((j, 0), (j, 2))));
}

#[test]
fn a_point_picked_with_the_report_folded_can_be_copied() {
    let mut h = harness_of(1100.0, 950.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    assert!(h.state().regions.report.is_none());
    let at = h.state().main_plot.drawn.data[25];
    click_at(&mut h, at.x, at.y);
    let row = h.state_mut().point_table(1).tables[0].1[25].join("\t");
    h.input_mut().events.push(egui::Event::Copy);
    h.step();
    assert!(h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == &row)));
}

/// Touch releases also remove the pointer in the same frame.
#[test]
fn a_tap_selects_a_point_without_hover() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let tap = |h: &mut Harness<'static, App>, pos| {
        for pressed in [true, false] {
            let events = &mut h.input_mut().events;
            events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            if !pressed { events.push(egui::Event::PointerGone); }
            events.push(egui::Event::Touch {
                device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), pos, force: None,
                phase: if pressed { egui::TouchPhase::Start } else { egui::TouchPhase::End },
            });
            h.step();
        }
        h.run_steps(2);
    };
    let at = h.state().main_plot.drawn.data[25];
    tap(&mut h, at);
    assert_eq!(h.state().probe.pinned(), Some(25));
    let area = h.state().trace.drawn.channels[0].2;
    let station = h.state().trace.station_of(35, &h.state().main_plot).unwrap();
    tap(&mut h, area.left_center() + egui::vec2(area.width() * station as f32, 0.0));
    assert_eq!(h.state().probe.pinned(), Some(35));
    let blank = h.state().regions.profile.left_top() + egui::vec2(65.0, 20.0);
    tap(&mut h, blank);
    assert!(h.state().probe.pinned().is_none() && h.state().explorer.point_selection.is_none());
}

/// A point chosen in any of the three views is one selection everywhere;
/// another point replaces it, and blank space or Escape clears it.
#[test]
fn point_selection_goes_between_all_three_views() {
    let mut h = traced(1500.0, 950.0, false, 41);
    h.state_mut().set_motion(0, 0);
    h.state_mut().set_report_tab(1);
    h.state_mut().set_point_kind(0);
    h.run_steps(3);
    let check = |h: &Harness<'static, App>, i: usize| {
        assert_eq!(h.state().probe.pinned(), Some(i));
        assert!(h.state().main_plot.probe_pinned && h.state().main_plot.drawn.probe.is_some());
        assert!(h.state().trace.drawn.pin.is_some() && h.state().trace.drawn.hairline.is_some());
        assert_eq!(h.state().explorer.points_probe, Some(i));
        let ((a, _), (b, _)) = h.state().explorer.point_selection.expect("the corresponding row selected");
        assert_eq!((a, b), (i, i));
        assert_eq!(h.state().trace.drawn.selected_stations.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [i]);
    };
    // Data point in the profile: the case that previously selected only
    // the table, leaving no shared trace pin.
    let at = h.state().main_plot.drawn.data[25];
    click_at(&mut h, at.x, at.y);
    h.run_steps(3);
    check(&h, 25);
    // A trace station replaces the selection, and reveals its table row.
    let area = h.state().trace.drawn.channels[0].2;
    let station = h.state().trace.station_of(35, &h.state().main_plot).unwrap();
    let x = area.left() + station as f32 * area.width();
    click_at(&mut h, x, area.center().y);
    h.run_steps(3);
    check(&h, 35);
    let table = h.state_mut().point_table(1);
    let rows = &table.tables[0].1;
    let cell = rects_of(&h, &rows[35].join(" "))[0];
    assert!(h.state().explorer.points_rect.contains(cell.center()), "the row is revealed");
    // A different table row replaces it without expanding a cell into
    // a whole-row copy selection.
    let i = (0..rows.len()).find(|&i| i != 35 && !rects_of(&h, &rows[i].join(" ")).is_empty()).unwrap();
    let cell = rects_of(&h, &rows[i].join(" "))[0];
    click_at(&mut h, cell.left() + 10.0, cell.center().y);
    h.run_steps(3);
    check(&h, i);
    assert_eq!(h.state().explorer.point_selection, Some(((i, 0), (i, 0))));
    // Choosing another cell of the same data row retains the point and
    // copies that cell, rather than toggling away its fresh selection.
    let y = h.state().explorer.points_rect.left() + 160.0;
    click_at(&mut h, y, cell.center().y);
    h.run_steps(3);
    check(&h, i);
    assert_eq!(h.state().explorer.point_selection, Some(((i, 2), (i, 2))));
    h.input_mut().events.push(egui::Event::Copy);
    h.run_steps(1);
    assert!(h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(text) if text == &rows[i][2])));
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().probe.pinned().is_none() && h.state().explorer.point_selection.is_none(), "Escape from the table clears the shared point");
    click_at(&mut h, y, cell.center().y);
    h.run_steps(3);
    check(&h, i);
    // Blank profile space clears both the pin and table selection.
    let blank = h.state().regions.profile.left_top() + egui::vec2(65.0, 20.0);
    click_at(&mut h, blank.x, blank.y);
    h.run_steps(3);
    assert!(h.state().probe.pinned().is_none() && h.state().explorer.point_selection.is_none());
    // The trace's empty gutter also clears a point chosen in the profile.
    let at = h.state().main_plot.drawn.data[25];
    click_at(&mut h, at.x, at.y);
    let blank = h.state().regions.trace.unwrap().left_center() + egui::vec2(5.0, 0.0);
    click_at(&mut h, blank.x, blank.y);
    h.run_steps(3);
    assert!(h.state().probe.pinned().is_none() && h.state().explorer.point_selection.is_none());
    assert!(h.state().main_plot.drawn.probe.is_none() && h.state().trace.drawn.hairline.is_none());
    // Re-selecting the same point keeps it in every view. Blank space
    // and Escape provide the same clearing action everywhere.
    let at = h.state().main_plot.drawn.data[25];
    click_at(&mut h, at.x, at.y);
    h.run_steps(2);
    check(&h, 25);
    click_at(&mut h, at.x, at.y);
    h.run_steps(3);
    check(&h, 25);
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().probe.pinned().is_none() && h.state().explorer.point_selection.is_none());
}

#[test]
fn selected_data_ranges_reach_the_trace_and_control_rows_stay_distinct() {
    let mut h = traced(1500.0, 1200.0, false, 8);
    h.state_mut().set_report_tab(1);
    h.state_mut().set_point_kind(0);
    h.run_steps(3);
    let table = h.state_mut().point_table(1);
    let rows = table.tables[0].1.clone();
    let row = |h: &Harness<'static, App>, i: usize| rects_of(h, &rows[i].join(" "))[0];
    let a = row(&h, 2);
    click_at(&mut h, a.left() + 10.0, a.center().y);
    let b = row(&h, 4);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    click_at(&mut h, b.left() + 10.0, b.center().y);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(3);
    assert_eq!(h.state().explorer.point_selection, Some(((2, 0), (4, 0))));
    assert_eq!(h.state().probe.pinned(), Some(4));
    assert_eq!(h.state().trace.drawn.selected_stations.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [2, 3, 4]);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().trace.drawn.selected_stations.iter().map(|(i, _)| *i).collect::<Vec<_>>(), (0..rows.len()).collect::<Vec<_>>(), "keyboard selection reaches the trace too");
    // Blank table space below the last data row clears the same state.
    let blank = h.state().explorer.points_rect.right_bottom() - egui::vec2(15.0, 15.0);
    click_at(&mut h, blank.x, blank.y);
    h.run_steps(3);
    assert!(h.state().explorer.point_selection.is_none() && h.state().probe.pinned().is_none());
    // A control row still selects a control point; its row index is never
    // used as a station of the data.
    click_at(&mut h, a.left() + 10.0, a.center().y);
    h.run_steps(3);
    assert_eq!(h.state().probe.pinned(), Some(2));
    h.state_mut().set_point_kind(1);
    h.run_steps(3);
    // The table's empty header space can clear a data pin even while the
    // table is showing control points.
    let blank = h.state().explorer.points_rect.right_top() + egui::vec2(-15.0, crate::theme::size::ROW_HEIGHT / 2.0);
    click_at(&mut h, blank.x, blank.y);
    h.run_steps(3);
    assert!(h.state().probe.pinned().is_none() && h.state().explorer.point_selection.is_none());
    let controls = h.state_mut().point_table(2);
    let label = controls.tables[0].1[1].join(" ");
    let cell = rects_of(&h, &label)[0];
    click_at(&mut h, cell.left() + 10.0, cell.center().y);
    h.run_steps(3);
    assert!(h.state().explorer.point_selection.is_some());
    assert!(h.state().probe.pinned().is_none());
    assert!(h.state().trace.drawn.selected_stations.is_empty());
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().explorer.point_selection.is_none(), "Escape also clears control-point marks");
}

/// Phase 9 review: where a compared run's line and the shown curve meet,
/// the shown curve wins the pointer: the probe follows it and a click pins
/// it rather than showing the compared run.
#[test]
fn the_shown_curve_wins_the_pointer_over_a_compared_run_on_it() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().zoom_ms = 0;
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    let order = h.state_mut().table().order.clone();
    for n in [2, 3] {
        h.state_mut().click_run(Row::Run(n), &order, egui::Modifiers::COMMAND);
    }
    h.run_steps(4);
    assert!(h.state().comparing.any());
    let (data, lines, curve) = (h.state().main_plot.drawn.data.clone(), h.state().main_plot.drawn.compared.clone(), h.state().main_plot.drawn.curve.clone());
    let profile = h.state().regions.profile;
    let compared = |q: &egui::Pos2| lines.iter().flatten().flatten().map(|c| c.distance(*q)).fold(f32::INFINITY, f32::min);
    let clear = |q: &egui::Pos2| data.iter().map(|d| d.distance(*q)).fold(f32::INFINITY, f32::min);
    // A place of the shown curve a compared line runs within half a
    // point of, clear of the data points.
    let at = curve
        .iter()
        .flatten()
        .copied()
        .filter(|q| profile.shrink(40.0).contains(*q) && compared(q) < 0.5 && clear(q) > 8.0)
        .max_by(|a, b| clear(a).total_cmp(&clear(b)))
        .expect("a compared line on the shown curve");
    hover_at(&mut h, at);
    assert_eq!(h.state().main_plot.drawn.compared_hover, None, "the shown curve has the pointer");
    let i = h.state().probe.hover.expect("the probe follows the shown curve");
    click_at(&mut h, at.x, at.y);
    assert_eq!(h.state().projects.shown_run, Some(1), "the click showed no other run");
    assert_eq!(h.state().probe.pinned(), Some(i), "it pinned the probe");
    assert!(h.state().comparing.any(), "still comparing");
}

/// Phase 9 review: F8 also reaches a fit that needs attention inside a
/// closed search, where it would stand, and opens the search to show it.
#[test]
fn f8_reaches_a_fit_inside_a_closed_search() {
    let mut h = small_project(1500.0, 950.0);
    let (search, fit) = {
        let app = h.state();
        let search = app.projects.searches()[0].clone();
        let result = app.projects.search_result(&search).map(|r| r.number);
        let fits: Vec<u32> = app.projects.runs().iter().filter(|r| r.search == Some(search.number)).map(|r| r.number).collect();
        (search.number, fits.iter().copied().find(|n| Some(*n) != result).unwrap_or(fits[0]))
    };
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        let k = file.runs.iter().position(|r| r.number == fit).unwrap();
        let mut run = (*file.runs[k]).clone();
        run.result.converged = false;
        file.runs[k] = std::sync::Arc::new(run);
        app.projects.touch();
        app.toggle_search(search, false);
    }
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    assert!(!h.state_mut().table().places.contains_key(&Row::Run(fit)), "the search is closed");
    let mut landed = false;
    for _ in 0..4 {
        key(&mut h, egui::Key::F8, egui::Modifiers::NONE);
        h.run_steps(3);
        if h.state().explorer.current == Some(Row::Run(fit)) {
            landed = true;
            break;
        }
    }
    assert!(landed, "F8 reached run {fit}");
    assert!(h.state().explorer.expanded.contains(&search), "its search opened");
    assert!(h.state_mut().table().places.contains_key(&Row::Run(fit)), "the fit is listed");
    assert_eq!(h.state().projects.shown_run, Some(fit));
    let status = h.state().status.clone();
    assert!(status.starts_with(&format!("Run {fit} did not converge: ")) && status.ends_with(" of 3 that need attention"), "{status}");
    assert_eq!(h.state().status_kind, crate::messages::Kind::Problem(crate::theme::Glyph::LampNotConverged));
}

/// Phase 9 review: a box the chart stopped seeing (the log showed another
/// view mid-drag) is dropped, not completed later; a box round no run
/// leaves the selection; a sweep's chart, whose points are no runs to
/// pick, has no box.
#[test]
fn a_box_select_only_completes_the_drag_it_saw() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().select_run(Row::Run(1));
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    let points = h.state().comparison.drawn_points.clone();
    let (lo, hi) = points.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), (_, q)| (l.min(q.x), r.max(q.x)));
    let top = points.iter().map(|(_, q)| q.y).fold(f32::INFINITY, f32::min) - 6.0;
    let bottom = points.iter().map(|(_, q)| q.y).fold(f32::NEG_INFINITY, f32::max) + 6.0;
    let selected = h.state().projects.selected.clone();
    // Across every point, then the Rows view before the release.
    drag_to(&mut h, egui::pos2(lo - 6.0, top), egui::pos2(hi + 6.0, bottom), egui::Modifiers::SHIFT, 4);
    assert!(h.state().comparison.drawn_box.is_some());
    h.state_mut().set_log_view(0);
    h.run_steps(2);
    release_at(&mut h, egui::pos2(hi + 6.0, bottom), egui::Modifiers::SHIFT);
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    assert_eq!(h.state().projects.selected, selected, "the box the chart stopped seeing selects nothing");
    assert!(h.state().comparison.drawn_box.is_none());
    // A box round no run.
    let free = |r: &egui::Rect| points.iter().all(|(_, q)| !r.expand(8.0).contains(*q));
    let empty = (0..40)
        .flat_map(|i| (0..20).map(move |j| egui::Rect::from_min_size(egui::pos2(lo + i as f32 * (hi - lo) / 40.0, top + j as f32 * (bottom - top) / 20.0), egui::vec2(12.0, 12.0))))
        .find(|r| free(r))
        .expect("room without runs");
    drag_to(&mut h, empty.min, empty.max, egui::Modifiers::SHIFT, 3);
    release_at(&mut h, empty.max, egui::Modifiers::SHIFT);
    assert_eq!(h.state().status, crate::log::NO_RUN_IN_BOX);
    assert_eq!(h.state().projects.selected, selected, "the selection stays");
    // A sweep's chart: Shift-drag pans, as a drag does.
    {
        let s = &mut h.state_mut().settings;
        s.degree.value.set(3);
        s.degree.toggle(true);
        s.degree.end.set(5);
    }
    h.run_steps(4);
    assert!(h.state().comparison.plan.is_some());
    assert!(!h.state().comparison.view.box_select, "no box over a sweep's points");
}

/// Phase 9 review: the log's row menu (a right-click on a row) offers
/// "Compare with run N" for a run of the shown run's airfoil, which adds
/// it to the selection; the shown run stays.
#[test]
fn the_row_menu_compares_a_run_of_the_shown_airfoil() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(4);
    let cell = run_cell(&h, "2").expect("run 2's row");
    let pos = cell.center();
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(2);
    assert_eq!(h.state().projects.shown_run, Some(1), "a right-click shows no other run");
    for item in ["Load settings", "Copy", "Delete..."] {
        assert!(!rects_of(&h, item).is_empty(), "the menu has {item}");
    }
    shot(&mut h, "p9_row_menu_1500");
    let compare = rects_of(&h, "Compare with run 2").into_iter().next().expect("the menu offers to compare");
    click_at(&mut h, compare.center().x, compare.center().y);
    h.run_steps(3);
    assert_eq!(h.state().projects.shown_run, Some(1), "the shown run stays");
    assert!(h.state().projects.selected.contains(&Row::Run(2)) && h.state().projects.selected.contains(&Row::Run(1)));
    assert_eq!(h.state().comparing.rows.iter().map(|(r, _)| *r).collect::<Vec<_>>(), [Row::Run(2)]);
    // A run of another airfoil is not offered.
    let cell = run_cell(&h, "4").expect("run 4's row");
    let pos = cell.center();
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(2);
    assert!(rects_of(&h, "Compare with run 4").is_empty());
}

/// Phase 9 review: a click on the worst point's target zooms there, as Z
/// does, and the readout beside the autoscale icon says how far; once the
/// profile is autoscaled the target goes with the zoom. Z without a worst
/// point says why there is none.
#[test]
fn a_click_on_the_worst_point_zooms_to_it() {
    let mut h = harness();
    h.run_steps(2);
    key(&mut h, egui::Key::Z, egui::Modifiers::NONE);
    assert_eq!(h.state().status, "There is no worst point: open an airfoil (Ctrl+O) and fit it");
    h.state_mut().set_motion(0, 0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    key(&mut h, egui::Key::Z, egui::Modifiers::NONE);
    assert_eq!(h.state().status, "There is no worst point to zoom to: fit the airfoil first");
    h.state_mut().on_fit();
    h.step();
    if h.state().fitting() {
        key(&mut h, egui::Key::Z, egui::Modifiers::NONE);
        if h.state().fitting() {
            assert_eq!(h.state().status, "The worst point shows when the fit is done");
        }
    }
    finish(&mut h);
    h.state_mut().main_plot.deviation_on = true;
    h.run_steps(3);
    let target = h.state().main_plot.drawn.worst.expect("the target with the deviation on");
    let before = h.state().main_plot.view.shown.unwrap();
    click_at(&mut h, target.x, target.y);
    h.run_steps(4);
    let after = h.state().main_plot.view.shown.unwrap();
    let ratio = before.width() / after.width();
    assert!((15.0..=25.0).contains(&ratio), "zoomed about 20 times: {ratio}");
    assert!(h.state().main_plot.view.zoom_readout.as_deref().is_some_and(|r| r.starts_with("Zoomed ")), "{:?}", h.state().main_plot.view.zoom_readout);
    shot(&mut h, "p9_worst_click_1500");
    // Deviation off, the target stays while zoomed to it; autoscaled, the
    // view is the user's again and the target goes.
    h.state_mut().main_plot.deviation_on = false;
    h.run_steps(3);
    assert!(h.state().main_plot.drawn.worst.is_some(), "marked while zoomed to it");
    h.state_mut().main_plot.view.autoscale();
    h.run_steps(4);
    assert!(h.state().main_plot.view.zoom_readout.is_none());
    assert!(h.state().main_plot.drawn.worst.is_none(), "no target once autoscaled");
}

/// Phase 9 review: a sweep cancelled part-way stays on, and its plan keeps
/// the rings it filled and its best fit.
#[test]
fn a_cancelled_sweep_keeps_its_plan() {
    let mut h = harness();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let s = &mut h.state_mut().settings;
        s.degree.value.set(3);
        s.degree.toggle(true);
        s.degree.end.set(9);
    }
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    h.state_mut().on_fit();
    let deadline = std::time::Instant::now() + Duration::from_secs(300);
    loop {
        h.step();
        let done = h.state().comparison.plan.as_ref().map_or(0, |plan| plan.planned.iter().filter(|q| q.1).count());
        if done >= 2 && h.state().fitting() {
            break;
        }
        assert!(h.state().fitting() && std::time::Instant::now() < deadline, "the sweep ended before two degrees were done");
        std::thread::sleep(Duration::from_millis(5));
    }
    h.state_mut().cancel_now();
    finish(&mut h);
    h.run_steps(3);
    assert!(h.state().settings.sweeping(), "a cancelled sweep stays on");
    let plan = h.state().comparison.plan.clone().expect("the plan stays");
    assert!(plan.planned.iter().filter(|q| q.1).count() >= 2, "its filled rings stay: {plan:?}");
    assert!(plan.best.is_some(), "and its best fit");
    shot(&mut h, "p9_plan_cancelled_1500");
    // Other settings: a fresh plan.
    h.state_mut().settings.degree.end.set(8);
    h.run_steps(4);
    let plan = h.state().comparison.plan.clone().unwrap();
    assert!(plan.planned.iter().all(|q| !q.1) && plan.best.is_none());
}

/// Phase 9 review: the Fit area takes the height of its plan line on the
/// frame the line grows, so its button is never under the status line.
#[test]
fn the_fit_area_grows_with_its_plan_line_at_once() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let fit = |h: &Harness<'static, App>| rects_of(h, "Fit spline").into_iter().max_by(|a, b| a.bottom().total_cmp(&b.bottom())).unwrap();
    let floor = 950.0 - crate::theme::size::STATUS_HEIGHT;
    assert!(fit(&h).bottom() <= floor + 0.5);
    let lines = |h: &Harness<'static, App>| h.query_by_label(&h.state().plan_line()).map(|n| n.rect().height());
    let before = lines(&h);
    {
        let s = &mut h.state_mut().settings;
        s.degree.toggle(true);
        s.degree.end.set(9);
        s.control_points.toggle(true);
        s.control_points.end.set(30);
    }
    h.step();
    assert!(lines(&h) > before, "the plan line grew: {before:?} {:?} ({})", lines(&h), h.state().plan_line());
    assert!(fit(&h).bottom() <= floor + 0.5, "Fit spline above the status line on the frame the line grew: {:?}", fit(&h));
    // Settled, a frame is laid out once.
    let (frames, passes) = (h.ctx.cumulative_frame_nr(), h.ctx.cumulative_pass_nr());
    h.run_steps(5);
    assert_eq!(h.ctx.cumulative_pass_nr() - passes, h.ctx.cumulative_frame_nr() - frames, "one pass a frame");
}

/// Phase 9 on the library project, opened from a copy in a temporary
/// folder, at 1500 x 950: F8, Z, compared runs, the Chart view and a
/// pinned probe. `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<project> SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder>
/// cargo test -- --ignored phase_9_with_a_library`.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn phase_9_with_a_library() {
    let (mut h, _dir) = library_harness();
    h.state_mut().set_motion(0, 0);
    h.run_steps(2);
    key(&mut h, egui::Key::F8, egui::Modifiers::NONE);
    h.run_steps(4);
    shot(&mut h, "p9_library_f8_1500");
    key(&mut h, egui::Key::Z, egui::Modifiers::NONE);
    h.run_steps(4);
    shot(&mut h, "p9_library_z_1500");
    key(&mut h, egui::Key::Z, egui::Modifiers::NONE);
    h.run_steps(2);
    // The shown run and the next rows of its airfoil selected: compared.
    let shown = h.state().projects.shown_run.expect("a run shown");
    let airfoil = h.state().projects.run(shown).unwrap().airfoil;
    let table = h.state_mut().table();
    let rows: Vec<Row> = table.order.iter().copied().filter(|r| h.state().projects.run_of_row(*r).is_some_and(|run| run.airfoil == airfoil)).take(4).collect();
    h.state_mut().projects.selected = rows.iter().copied().collect();
    h.state_mut().on_selection_changed();
    h.run_steps(6);
    shot(&mut h, "p9_library_compare_1500");
    // A probe pinned on the curve.
    let curve = h.state().main_plot.drawn.curve.first().cloned().unwrap_or_default();
    if let Some(at) = curve.get(curve.len() / 3).copied() {
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.run_steps(2);
        click_at(&mut h, at.x, at.y);
        h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(5.0, 500.0)));
        h.run_steps(4);
        shot(&mut h, "p9_library_probe_1500");
    }
    h.state_mut().set_log_view(2);
    h.run_steps(6);
    shot(&mut h, "p9_library_chart_1500");
}

/// Phase 10 on the library project, opened from a copy in a temporary
/// folder, at 1500 x 950: the airfoils' rows with the shown run's airfoil
/// open and closed, and the time the rows take to build.
/// `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<project> SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder> cargo test
/// --release -- --ignored phase_10_with_a_library --nocapture`.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn phase_10_with_a_library() {
    let (mut h, _dir) = library_harness();
    h.state_mut().set_motion(0, 0);
    let t = std::time::Instant::now();
    let built = h.state().build_rows();
    println!("Rows of {} airfoils built in {:.1} ms", built.rows.len(), t.elapsed().as_secs_f64() * 1000.0);
    // Again, as a filter typed builds them: the cells are made.
    let t = std::time::Instant::now();
    let built = h.state().build_rows();
    println!("Built again in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    drop(built);
    h.run_steps(6);
    shot(&mut h, "p10_library_group_open_1500");
    let shown = h.state().projects.shown_run.and_then(|n| h.state().projects.run(n)).map(|r| r.airfoil);
    if let Some(key) = shown {
        h.state_mut().toggle_airfoil(key, false);
        h.run_steps(4);
        shot(&mut h, "p10_library_group_closed_1500");
    }
}

/// Fits naca2412 at 41 points per side with `count` control points per
/// section, and waits for the fit.
fn fitted(count: usize) -> Harness<'static, App> {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().settings.control_points.value.set(count);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h
}

/// Opens the project file at `path` and waits for its reading to end.
fn open_and_wait(h: &mut Harness<'static, App>, path: &std::path::Path) {
    assert!(h.state_mut().open_project(path));
    let mut frames = 0;
    while matches!(h.state().dialog, Some(crate::dialogs::Dialog::Opening(_))) {
        h.step();
        frames += 1;
        assert!(frames < 10_000, "the reading ends");
    }
    h.run_steps(3);
}

/// The trace's channel narrower than its title and the worst point's tag
/// (a narrow window, or a zoomed one) draws the tag at the channel's end
/// instead of ending the app.
#[test]
fn a_narrow_trace_keeps_its_worst_point_tag() {
    let mut h = fitted(12);
    for (w, ht, zoom) in [(540.0, 1400.0, 1.0), (400.0, 2000.0, 1.0), (1100.0, 1800.0, 2.0), (1500.0, 950.0, 3.0)] {
        h.ctx.set_zoom_factor(zoom);
        h.set_size(egui::vec2(w, ht));
        h.run_steps(4);
        assert!(h.state().fit.is_some(), "{w} x {ht} at zoom {zoom}");
    }
    h.ctx.set_zoom_factor(1.0);
    h.set_size(egui::vec2(1500.0, 950.0));
    h.run_steps(3);
}

/// A run whose curve has a point that is not a number (a fit that
/// diverged, or a file edited by hand) is shown, saved and opened again:
/// the trace and the comb measure it evenly in its parameter instead of
/// ending the app.
#[test]
fn a_run_with_a_point_that_is_not_a_number_is_shown() {
    let h = fitted(10);
    let mut project = h.state().projects.file.clone().unwrap();
    drop(h);
    std::sync::Arc::make_mut(&mut project.runs[0]).result.section_control_points[0][3] = spline_airfoil_designer::bspline_varpro::Vec2::new(f64::NAN, 0.0);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diverged.asfproj");
    save_project(&project, &path);
    for comb in [false, true] {
        let mut h = harness();
        h.state_mut().main_plot.comb_on = comb;
        open_and_wait(&mut h, &path);
        if let Some((row, _)) = h.state_mut().first_row() {
            h.state_mut().select_run(row);
        }
        h.run_steps(4);
        assert!(h.state().fit.is_some(), "the run is shown, comb {comb}");
    }
}

/// Ctrl+E does what File > Export CAD does: while a fit runs it opens no
/// dialog for the fit before, and the status line says why.
#[test]
fn ctrl_e_waits_for_the_running_fit_as_its_menu_item_does() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(2);
    h.state_mut().settings.control_points.value.set(12);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().settings.control_points.value.set(60);
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    h.run_steps(2);
    h.state_mut().on_fit();
    h.step();
    assert!(h.state().fitting());
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND);
    assert!(h.state().dialog.is_none(), "no Export CAD dialog while fitting");
    assert_eq!(h.state().status, "Cancel the fit first (Esc) to export the fit");
    h.state_mut().on_cancel();
    finish(&mut h);
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND);
    assert!(h.state().dialog.is_some(), "Export CAD once the fit is over");
}

/// The log's keys work while the log is hidden, as the menu items that
/// name them do: R, P and C and Ctrl+F show it and act, Delete asks to
/// delete the selected runs.
#[test]
fn the_log_s_keys_work_while_it_is_hidden() {
    let mut h = fitted(10);
    if let Some((row, _)) = h.state_mut().first_row() {
        h.state_mut().select_run(row);
    }
    h.run_steps(2);
    let hide = |h: &mut Harness<'static, App>| {
        h.state_mut().set_explorer_visible(false);
        h.run_steps(2);
    };
    hide(&mut h);
    key(&mut h, egui::Key::P, egui::Modifiers::NONE);
    assert!(h.state().explorer_visible && h.state().explorer.columns_view, "P shows the log in the Columns view");
    hide(&mut h);
    key(&mut h, egui::Key::P, egui::Modifiers::NONE);
    assert!(h.state().explorer_visible && !h.state().explorer.columns_view, "P again shows it pivoted back to Rows");
    hide(&mut h);
    key(&mut h, egui::Key::R, egui::Modifiers::NONE);
    assert!(h.state().explorer_visible && !h.state().explorer.columns_view && !h.state().explorer.chart, "R shows the rows");
    hide(&mut h);
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert!(h.state().explorer_visible, "Ctrl+F shows the log");
    assert!(h.state().typing(&h.ctx), "and gives its filter the keys");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    hide(&mut h);
    assert!(!h.state().projects.selected.is_empty());
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    assert!(h.state().dialog.is_some(), "Delete asks to delete the selected run");
}

/// Alt+Down opens a focused dropdown's list (Logbook section 8.4): the
/// runs plot's X axis, in the log's Chart view.
#[test]
fn alt_down_opens_a_dropdown() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_log_view(2);
    h.run_steps(3);
    h.get_by_role_and_label(Role::ComboBox, "X axis").focus();
    h.run_steps(2);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::ALT);
    h.run_steps(1);
    assert!(egui::Popup::is_any_open(&h.ctx), "the list is open");
}

/// Live preview is a segmented choice of the settings column (Minimal |
/// Moderate | Detailed, as the log's Rows | Columns | Chart), across the
/// control column over Fit spline: a click picks how often the plots follow
/// a fit, also while one runs, and the running fit follows it at once.
#[test]
fn live_preview_is_a_segmented_choice() {
    use crate::job::LiveMode;
    use egui::accesskit::Role;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(3);
    let side = h.state().sidebar_rect;
    let cell = |h: &Harness<'static, App>, label: &str| rects_of(h, label).into_iter().find(|r| side.contains(r.center())).unwrap();
    // No dropdown: three cells of one width in one row, 26 tall.
    assert!(egui_kittest::kittest::Queryable::query_by_role_and_label(&h, Role::ComboBox, "Live preview").is_none());
    let cells: Vec<egui::Rect> = LiveMode::LABELS.iter().map(|l| cell(&h, l)).collect();
    for pair in cells.windows(2) {
        assert!((pair[0].right() - pair[1].left()).abs() < 0.5 && pair[0].top() == pair[1].top(), "{cells:?}");
        assert!((pair[0].width() - pair[1].width()).abs() <= 1.0, "{cells:?}");
    }
    assert!(cells.iter().all(|c| (c.height() - crate::theme::size::CONTROL_HEIGHT).abs() < 0.5), "{cells:?}");
    let c = cell(&h, "Detailed").center();
    click_at(&mut h, c.x, c.y);
    assert_eq!(h.state().live_mode, LiveMode::Detailed);
    shot(&mut h, "s_live_preview");
    // One Tab stop before Fit spline, whose choice Left and Right move.
    egui_kittest::kittest::Queryable::get_by_label(&h, "Fit spline").focus();
    h.run_steps(2);
    key(&mut h, egui::Key::Tab, egui::Modifiers::SHIFT);
    let focused = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).map(|r| r.rect);
    assert_eq!(focused, Some(live_preview(&h)), "Shift+Tab from Fit spline reaches Live preview");
    shot(&mut h, "s_live_preview_focused");
    key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
    assert_eq!(h.state().live_mode, LiveMode::Moderate);
    key(&mut h, egui::Key::ArrowRight, egui::Modifiers::NONE);
    assert_eq!(h.state().live_mode, LiveMode::Detailed);
    // While a fit runs it stays live, and the fit follows it.
    h.state_mut().on_fit();
    h.run_steps(2);
    if h.state().fitting() {
        let c = cell(&h, "Minimal").center();
        click_at(&mut h, c.x, c.y);
        assert_eq!(h.state().live_mode, LiveMode::Minimal);
        if let Some(r) = &h.state().running {
            assert_eq!(r.live().mode(), LiveMode::Minimal, "the running fit follows");
        }
    }
    finish(&mut h);
}

/// Files dragged over the window get the drop overlay, which says what a
/// drop would do, and a drop is never ignored silently: one while a fit
/// runs, or of no file the app opens, says why on the status line
/// (Logbook section 11).
#[test]
fn a_drop_says_what_it_does() {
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
    let hover = |h: &mut Harness<'static, App>, names: &[&str]| {
        h.input_mut().hovered_files = names.iter().map(|n| egui::HoveredFile { path: Some(std::path::PathBuf::from(n)), ..Default::default() }).collect();
        h.run_steps(1);
        h.state().drop_said.clone()
    };
    let mut h = harness();
    h.run_steps(2);
    assert_eq!(h.state().drop_said, None, "nothing dragged");
    assert_eq!(hover(&mut h, &["C:/a/e387.dat"]).as_deref(), Some("Drop to open e387.dat"));
    assert_eq!(hover(&mut h, &["C:/a/notes.txt", "C:/a/e387.dat", "C:/a/b.asfproj"]).as_deref(), Some("Drop to open 3 files: the project, b.asfproj, opens alone"));
    assert_eq!(hover(&mut h, &["C:/a/e387.dat", "C:/a/B.SplineAirfoil"]).as_deref(), Some("Drop to open 2 files: the project, B.SplineAirfoil, opens alone"));
    assert_eq!(hover(&mut h, &["C:/a/b.splineairfoil"]).as_deref(), Some("Drop to open b.splineairfoil"));
    assert_eq!(hover(&mut h, &["C:/a/e387.dat", "C:/a/naca0012.dat", "C:/a/notes.txt"]).as_deref(), Some("Drop to open 2 airfoils"));
    let folder = tempfile::tempdir().unwrap();
    let folder_name = crate::actions::file_name(folder.path());
    let folder_path = folder.path().to_string_lossy().into_owned();
    assert_eq!(hover(&mut h, &[&folder_path]), Some(format!("Drop to open the airfoils in {folder_name}")));
    assert_eq!(hover(&mut h, &[&folder_path, "C:/a/e387.dat"]).as_deref(), Some("Drop to open the airfoils of 2 files and folders"));
    assert_eq!(hover(&mut h, &["C:/a/notes.txt"]).as_deref(), Some("Cannot open .txt files. Open an airfoil (.dat) or a project (.splineairfoil)."));
    shot(&mut h, "drop_overlay_refused");
    hover(&mut h, &[]);
    assert_eq!(h.state().drop_said, None);

    // A file of another type, dropped.
    let dir = tempfile::tempdir().unwrap();
    let notes = dir.path().join("notes.txt");
    std::fs::write(&notes, "not an airfoil").unwrap();
    h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(notes)));
    h.run_steps(2);
    assert_eq!(h.state().status, "Cannot open .txt files. Open an airfoil (.dat) or a project (.splineairfoil).");

    // While a fit runs.
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.state_mut().settings.control_points.value.set(60);
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    h.run_steps(2);
    h.state_mut().on_fit();
    h.step();
    assert!(h.state().fitting());
    assert_eq!(hover(&mut h, &["C:/a/e387.dat"]).as_deref(), Some("Cancel the fit (Esc) to open files"));
    shot(&mut h, "drop_overlay_fitting");
    h.input_mut().hovered_files.clear();
    let other = dir.path().join("other.dat");
    std::fs::write(&other, "x").unwrap();
    h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(other)));
    h.run_steps(1);
    assert_eq!(h.state().status, "Cancel the fit first (Esc) to open a file");
    h.state_mut().on_cancel();
    finish(&mut h);
}

/// A sweep goes on while the main window is minimized or covered: eframe
/// then calls `App::logic` alone, which follows the job, so the next fit
/// starts and each run is added without a frame being drawn.
#[test]
fn a_sweep_goes_on_while_the_window_is_hidden() {
    use eframe::App as _;
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let app = h.state_mut();
        app.settings.control_points.value.set(8);
        app.settings.control_points.toggle(true);
        app.settings.control_points.end.set(10);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    let ctx = h.ctx.clone();
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3000 {
        h.state_mut().logic(&ctx, &mut frame);
        if !h.state().fitting() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!h.state().fitting(), "the sweep ended with logic alone");
    assert_eq!(h.state().projects.runs().len(), 3, "a run for each of 8, 9 and 10 control points");
    h.run_steps(2);
}

/// The main window told to close behind a modal dialog (its title bar's
/// X) stays, and the dialog stays as it was: what it was doing is not
/// dropped, nor replaced by the question about unsaved changes. Without a
/// dialog, unsaved changes are asked about as before.
#[test]
fn closing_the_window_behind_a_dialog_leaves_the_dialog() {
    use crate::dialogs::Dialog;
    let close = |h: &mut Harness<'static, App>| {
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        h.step();
        let cancelled = h.output().viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.commands.contains(&egui::ViewportCommand::CancelClose));
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
        h.run_steps(1);
        cancelled
    };
    let mut h = fitted(10);
    assert!(h.state().projects.modified, "a run not saved");
    h.state_mut().dialog = Some(Dialog::PointsPerSide { value: 41 });
    h.run_steps(2);
    assert!(close(&mut h), "the window stays");
    assert!(matches!(h.state().dialog, Some(Dialog::PointsPerSide { .. })), "the dialog stays: {:?}", h.state().dialog.as_ref().map(|_| ()));
    h.state_mut().dialog = None;
    h.run_steps(2);
    assert!(close(&mut h), "unsaved changes keep the window");
    assert!(matches!(&h.state().dialog, Some(Dialog::Confirm(c)) if c.title == "Unsaved changes"));
}

/// A dialog's answer that opens a native file picker (Save fitted airfoil,
/// Export CAD) waits until the dialog's window is gone: the passes in
/// which the window is drawn last and then destroyed.
#[test]
fn a_picker_opens_after_its_dialog_is_gone() {
    use crate::dialogs::Dialog;
    let mut h = fitted(10);
    h.state_mut().dialog = Some(Dialog::PointsPerSide { value: 41 });
    h.run_steps(3);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    assert!(h.state().dialog.is_none(), "answered");
    assert!(h.state().after_dialog.is_some(), "the save waits for the window to go");
    // (Here the picker would open; the test leaves it out.)
    h.state_mut().after_dialog = None;
    h.state_mut().after_dialog(|app| app.set_status("after"));
    h.step();
    assert_ne!(h.state().status, "after");
    h.run_steps(2);
    assert_eq!(h.state().status, "after", "two passes later");
}

/// Holding Down in the log steps faster than the trace measures a run's
/// shape: while the key repeats the trace keeps the shape it measured for
/// up to a tenth of a second, as while a fit runs, and measures the run
/// shown once the key is let go.
#[test]
fn a_held_key_steps_without_measuring_every_run_s_shape() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    for count in [8, 9, 10, 11, 12] {
        h.state_mut().settings.control_points.value.set(count);
        h.run_steps(1);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    // The first run, under its airfoil's row.
    let first = h.state_mut().table().order[1];
    h.state_mut().select_run(first);
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(3);
    let repeat = |h: &mut Harness<'static, App>| {
        h.input_mut().events.push(egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: true, modifiers: egui::Modifiers::NONE });
        h.step();
    };
    let (shapes, shown) = (h.state().trace.shapes, h.state().projects.shown_run);
    for _ in 0..4 {
        repeat(&mut h);
    }
    assert_ne!(h.state().projects.shown_run, shown, "the held key stepped");
    // (One shape a tenth of a second: fewer than the steps, however slow
    // the machine's frames are below that.)
    assert!(h.state().trace.shapes - shapes < 4, "fewer shapes than steps while the key repeats ({})", h.state().trace.shapes - shapes);
    // Let go: the run shown gets its own shape, measured at most once more
    // (none where the last held step already found its tenth of a second
    // up, as on a slow machine).
    let held = h.state().trace.shapes;
    std::thread::sleep(Duration::from_millis(120));
    h.run_steps(2);
    assert!(h.state().trace.shapes - held <= 1, "measured at most once after the key is let go ({})", h.state().trace.shapes - held);
    assert!(h.state().trace.shape_is_current(), "the run shown has its own shape once the key is let go");
    h.run_steps(2);
    let settled = h.state().trace.shapes;
    h.run_steps(2);
    assert_eq!(h.state().trace.shapes, settled, "and is not measured again");
}

/// A change of a display choice (a layer of the profile toggled in the
/// legend) writes the settings file once, not once a key.
#[test]
fn a_display_choice_is_written_once() {
    let mut h = harness();
    h.run_steps(2);
    let before = h.state().store.writes;
    h.state_mut().main_plot.show_knots = !h.state().main_plot.show_knots;
    h.run_steps(2);
    assert_eq!(h.state().store.writes - before, 1);
    let before = h.state().store.writes;
    h.state_mut().set_log_view(1);
    assert_eq!(h.state().store.writes - before, 1, "the log's view, once");
}

/// The audits' fixes on the library project, opened from a copy in a
/// temporary folder, light and dark: the main window showing a run, the
/// Rows with every airfoil closed, the Chart, the report column with every group
/// open, Preferences, and the 911 x 512 window.
/// `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<project> SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder> cargo test
/// --release -- --ignored final_shots_with_a_library --nocapture`.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn final_shots_with_a_library() {
    let (mut h, _dir) = library_harness();
    h.state_mut().set_motion(0, 0);
    for (mode, name) in [(crate::theme::ThemeMode::Light, "light"), (crate::theme::ThemeMode::Dark, "dark")] {
        h.set_size(egui::vec2(1500.0, 950.0));
        h.state_mut().set_theme(Some(mode), Some(0));
        h.state_mut().set_log_view(0);
        h.run_steps(6);
        shot(&mut h, &format!("final_main_{name}"));
        h.state_mut().explorer.open_airfoils.clear();
        h.run_steps(6);
        shot(&mut h, &format!("final_rows_closed_{name}"));
        h.state_mut().set_log_view(2);
        h.run_steps(6);
        shot(&mut h, &format!("final_chart_{name}"));
        h.state_mut().set_log_view(0);
        for group in crate::report::GROUPS.iter().map(|(n, _)| *n) {
            h.state_mut().store.set_bool(&format!("report/open/{group}"), true);
        }
        h.run_steps(6);
        shot(&mut h, &format!("final_report_{name}"));
        h.state_mut().open_preferences(crate::dialogs::Section::Appearance);
        h.run_steps(6);
        shot(&mut h, &format!("final_preferences_{name}"));
        h.state_mut().preferences = None;
        h.set_size(egui::vec2(911.0, 512.0));
        h.run_steps(8);
        shot(&mut h, &format!("final_911_{name}"));
    }
}


/// The runs' profiles of thin, thick and cambered sections, each as large
/// as its box holds, in the rows, in the Columns view (centred over the name)
/// and in the Airfoil column's popup, at 1500 x 950 and 1366 x 768, for
/// the eye: `SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder> cargo test -- --ignored
/// the_profiles_of_thin_thick_and_cambered_sections`.
#[test]
#[ignore = "screenshots only: run with SPLINE_AIRFOIL_DESIGNER_SHOTS"]
fn the_profiles_of_thin_thick_and_cambered_sections() {
    for (w, ht) in [(1500.0, 950.0), (1366.0, 768.0)] {
        let mut h = harness_of(w, ht);
        for code in ["0012", "0021", "4415", "6409", "2412"] {
            h.state_mut().new_naca_airfoil(code, 61, true);
            h.run_steps(2);
            h.state_mut().on_fit();
            finish(&mut h);
        }
        h.run_steps(4);
        shot(&mut h, &format!("profiles_rows_{w}"));
        h.state_mut().explorer.columns_view = true;
        h.run_steps(4);
        shot(&mut h, &format!("profiles_columns_{w}"));
        h.state_mut().explorer.columns_view = false;
        h.run_steps(3);
        let head = h.state().explorer.sections.iter().find(|(c, _)| *c == crate::runs::AIRFOIL_COLUMN).expect("the Airfoil column").1;
        h.state_mut().open_column_popup(crate::runs::AIRFOIL_COLUMN, head);
        h.run_steps(4);
        shot(&mut h, &format!("profiles_popup_{w}"));
    }
}

/// The owner's requests of 2026-12-09, for the eye: every popover of the
/// legend strip opens upward over the profile and inside the window, its
/// bottom on its arrow's top, at 1500 x 950, 1366 x 768 and 880 x 420,
/// with the trace shown and folded; Live preview plain and with the keys;
/// the log's Columns view; the report scrolled until the run title has
/// gone. `SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder> cargo test -- --ignored
/// the_requests_of_2026_12_09`.
#[test]
#[ignore = "screenshots only: run with SPLINE_AIRFOIL_DESIGNER_SHOTS"]
fn the_requests_of_2026_12_09() {
    use egui_kittest::kittest::Queryable;
    let arrows = [
        ("curve", "Curve settings", "curve_settings"),
        ("comb", "Curvature comb settings", "comb_settings"),
        ("points", "Curvature points settings", "extrema_settings"),
        ("deviation", "Deviation settings", "deviation_settings"),
    ];
    for (w, ht) in [(1500.0, 950.0), (1366.0, 768.0), (880.0, 420.0)] {
        let mut h = harness_of(w, ht);
        for code in ["2412", "0012", "4415"] {
            h.state_mut().new_naca_airfoil(code, 61, true);
            h.run_steps(2);
            h.state_mut().on_fit();
            finish(&mut h);
        }
        h.run_steps(3);
        let window = h.ctx.content_rect();
        for folded in [false, true] {
            h.state_mut().set_trace_folded(folded);
            h.run_steps(3);
            let strip = h.state().regions.legend;
            for (name, label, id) in arrows {
                let arrow = rects_of(&h, label).into_iter().find(|r| strip.contains(r.center())).unwrap_or_else(|| panic!("{label} at {w}"));
                click_at(&mut h, arrow.center().x, arrow.center().y);
                h.run_steps(4);
                assert!(crate::dialogs::settings_open(&h.ctx, id), "{name} opens at {w}");
                let popover = h.ctx.memory(|m| m.area_rect(egui::Id::unique(id))).expect("the popover");
                assert!(window.contains_rect(popover), "{name}: {popover:?} inside {window:?}");
                assert!((popover.bottom() - arrow.top()).abs() <= 0.5, "{name}: {popover:?} on {arrow:?} at {w}, folded {folded}");
                shot(&mut h, &format!("a_{name}_{}_{w}", if folded { "folded" } else { "trace" }));
                click_at(&mut h, arrow.center().x, arrow.center().y);
                h.run_steps(3);
                assert!(!crate::dialogs::settings_open(&h.ctx, id), "{name} closes");
            }
        }
        h.state_mut().set_trace_folded(false);
        h.run_steps(3);
        if h.state().regions.report.is_none() {
            continue;
        }
        shot(&mut h, &format!("b_live_preview_{w}"));
        h.get_by_label("Fit spline").focus();
        h.run_steps(2);
        key(&mut h, egui::Key::Tab, egui::Modifiers::SHIFT);
        h.run_steps(2);
        shot(&mut h, &format!("b_live_preview_focused_{w}"));
        key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
        h.run_steps(2);
        shot(&mut h, &format!("b_live_preview_left_{w}"));
        h.state_mut().set_log_view(1);
        h.run_steps(4);
        shot(&mut h, &format!("c_columns_view_{w}"));
        h.state_mut().set_log_view(0);
        h.run_steps(3);
        let column = h.state().regions.report.unwrap();
        shot(&mut h, &format!("d_report_top_{w}"));
        let _ = wheel_into_view(&mut h, column, "Both");
        let title = rects_of(&h, "Run 3").into_iter().find(|r| column.x_range().contains(r.center().x)).expect("the run title");
        assert!(title.bottom() <= column.top() + crate::theme::size::BAR_HEIGHT + 0.5, "{title:?} has left {column:?}");
        shot(&mut h, &format!("d_report_scrolled_{w}"));
    }
}

/// The way the chevron in `arrow` points, as the last frame painted it:
/// up or down (`None` without one).
fn chevron_points_up(h: &Harness<'static, App>, arrow: egui::Rect) -> Option<bool> {
    fn walk(shape: &egui::Shape, arrow: egui::Rect, out: &mut Vec<bool>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, arrow, out)),
            egui::Shape::Path(path) if path.points.len() == 3 && path.points.iter().all(|q| arrow.contains(*q)) => {
                out.push(path.points[1].y < path.points[0].y);
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &h.output().shapes {
        walk(&clipped.shape, arrow, &mut out);
    }
    assert!(out.len() <= 1, "one chevron in {arrow:?}: {out:?}");
    out.pop()
}

/// The owner's request of 2026-12-09: the legend strip's arrows point the
/// way their popovers open, and of 2026-12-10: open, back toward the
/// arrow (a drop-down's chevron, `Glyph::drop_down`). Up closed, down
/// open, as the popovers open over the profile; at the smallest window
/// with the log dragged as tall as it goes the strip stands near the top,
/// the Curvature comb's popover has no room above and opens downward, and
/// its arrow points down before it was ever opened and after, up while it
/// is open; the others still open upward. With the log back at its share,
/// the comb's arrow points up again.
#[test]
fn the_legend_arrows_point_the_way_their_popovers_open() {
    let arrows = [
        ("Curve settings", "curve_settings"),
        ("Curvature comb settings", "comb_settings"),
        ("Curvature points settings", "extrema_settings"),
        ("Deviation settings", "deviation_settings"),
    ];
    let mut h = harness_of(880.0, 420.0);
    h.state_mut().log_height = Some(10_000.0);
    h.state_mut().new_naca_airfoil("2412", 61, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    let check = |h: &mut Harness<'static, App>, downward: &str| {
        let strip = h.state().regions.legend;
        for (label, id) in arrows {
            let down = label == downward;
            let arrow = rects_of(h, label).into_iter().find(|r| strip.contains(r.center())).unwrap_or_else(|| panic!("{label}"));
            assert_eq!(chevron_points_up(h, arrow), Some(!down), "{label} closed, down {down}");
            click_at(h, arrow.center().x, arrow.center().y);
            h.run_steps(4);
            assert!(crate::dialogs::settings_open(&h.ctx, id), "{label} opens");
            let popover = h.ctx.memory(|m| m.area_rect(egui::Id::unique(id))).expect("the popover");
            assert!(h.ctx.content_rect().contains_rect(popover), "{label}: {popover:?} in the window");
            if down {
                assert!(popover.top() >= arrow.bottom() - 0.5, "{label}: {popover:?} under {arrow:?}");
            } else {
                assert!(popover.bottom() <= arrow.top() + 0.5, "{label}: {popover:?} over {arrow:?}");
            }
            assert_eq!(chevron_points_up(h, arrow), Some(down), "{label} open, down {down}");
            shot(h, &format!("legend_arrow_{id}_{}", if downward.is_empty() { "share" } else { "tall_log" }));
            click_at(h, arrow.center().x, arrow.center().y);
            h.run_steps(3);
            assert!(!crate::dialogs::settings_open(&h.ctx, id), "{label} closes");
            assert_eq!(chevron_points_up(h, arrow), Some(!down), "{label} closed again, down {down}");
        }
    };
    let strip = h.state().regions.legend;
    assert!(strip.top() < 200.0, "the strip near the top: {strip:?}");
    check(&mut h, "Curvature comb settings");
    h.state_mut().log_height = None;
    h.run_steps(3);
    check(&mut h, "");
}

/// Screenshots of every Tab stop of the window, the column popup and
/// Preferences > Appearance, with the place of each in `focus_index.txt`,
/// to look at how each shows the keys. `SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder>
/// cargo test -- --ignored every_tab_stop_on_screen`.
#[test]
#[ignore = "screenshots only: run with SPLINE_AIRFOIL_DESIGNER_SHOTS"]
fn every_tab_stop_on_screen() {
    use egui_kittest::kittest::Queryable;
    let Some(dir) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_SHOTS") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut index = String::new();
    let save = |h: &mut Harness<'static, App>, name: &str, index: &mut String| -> bool {
        let Some((id, at)) = focused(h) else { return false };
        let label = h.query_by(|n| n.is_focused()).and_then(|n| { use egui_kittest::kittest::NodeT; n.accesskit_node().label() }).unwrap_or_default().replace(['\n', '\t'], " ");
        let image = h.render().expect("the window renders");
        image.save(dir.join(format!("{name}.png"))).unwrap();
        index.push_str(&format!("{name}\t{}\t{}\t{}\t{}\t{:?}\t{label}\n", at.left(), at.top(), at.right(), at.bottom(), id));
        true
    };
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let mut h = small_project(1500.0, 950.0);
        h.state_mut().set_theme(Some(if dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light }), Some(0));
        h.run_steps(3);
        let mut seen = Vec::new();
        for i in 0..160 {
            key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
            h.run_steps(1);
            let Some((id, _)) = focused(&h) else { continue };
            if seen.contains(&id) {
                break;
            }
            seen.push(id);
            save(&mut h, &format!("focus_{theme}_window_{i:03}"), &mut index);
        }
        // The column popup.
        h.state_mut().explorer.follow.end();
        let column = crate::runs::column_named("Max deviation").unwrap();
        let head = h.state().explorer.sections.iter().find(|(c, _)| *c == column).unwrap().1;
        h.state_mut().open_column_popup(column, head);
        h.run_steps(3);
        let popup = focused(&h).and_then(|(id, _)| h.ctx.read_response(id)).map(|r| r.layer_id);
        save(&mut h, &format!("focus_{theme}_popup_000"), &mut index);
        for i in 1..14 {
            key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
            let Some((id, _)) = focused(&h) else { break };
            if h.ctx.read_response(id).map(|r| r.layer_id) != popup {
                break;
            }
            save(&mut h, &format!("focus_{theme}_popup_{i:03}"), &mut index);
        }
        key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
        h.run_steps(3);
        // Preferences > Appearance.
        h.state_mut().open_preferences(crate::dialogs::Section::Appearance);
        h.run_steps(6);
        let mut seen = Vec::new();
        for i in 0..30 {
            key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
            let Some((id, _)) = focused(&h) else { continue };
            if seen.contains(&id) {
                break;
            }
            seen.push(id);
            save(&mut h, &format!("focus_{theme}_prefs_{i:03}"), &mut index);
        }
    }
    std::fs::write(dir.join("focus_index.txt"), index).unwrap();
}

/// Screenshots of the log following a real sweep of tolerance searches:
/// followed, scrolled away with the round button, and back.
/// `SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder> cargo test -- --ignored
/// a_sweep_of_searches_on_screen`.
#[test]
#[ignore = "screenshots only: run with SPLINE_AIRFOIL_DESIGNER_SHOTS"]
fn a_sweep_of_searches_on_screen() {
    use crate::log::Following;
    let mut h = small_project(1500.0, 950.0);
    append_runs(&mut h, 30);
    h.run_steps(3);
    {
        let app = h.state_mut();
        app.settings.degree.value.set(3);
        app.settings.degree.toggle(true);
        app.settings.degree.end.set(5);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    let runs = |h: &Harness<'static, App>| h.state().projects.runs().len();
    let start = runs(&h);
    let mut stage = 0;
    for _ in 0..6000 {
        h.step();
        if !h.state().fitting() {
            break;
        }
        let added = runs(&h) > start;
        if stage == 0 && added {
            h.run_steps(2);
            assert_eq!(h.state().explorer.follow.state, Following::On);
            shot(&mut h, "follow_search_1_followed");
            scroll_runs(&mut h, 0.0);
            stage = 1;
        } else if stage == 1 && follow_button(&h).is_some() && h.state().explorer.unseen.values().sum::<usize>() > 0 {
            shot(&mut h, "follow_search_2_away_with_button");
            let button = follow_button(&h).unwrap();
            h.input_mut().events.push(egui::Event::PointerMoved(button.center()));
            h.run_steps(4);
            shot(&mut h, "follow_search_3_button_hovered");
            click_at(&mut h, button.center().x, button.center().y);
            h.run_steps(2);
            shot(&mut h, "follow_search_4_back");
            stage = 2;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(3);
    shot(&mut h, "follow_search_5_ended");
    assert!(stage == 2, "stage {stage}");
}

/// The owner's request of 2026-12-09, through the whole window: Tab goes
/// from stop to stop, and every stop shows the keys as a field does, by a
/// 1-point border (or line) of its own in the edge grey or ink on it or
/// round its word, where it is in view: a head of the report Tab reaches
/// below the fold is scrolled into view. Only what the design language
/// leaves out shows none: the plots (the profile, the trace, the
/// convergence chart; their keys are their own) and the menu bar (raised,
/// as under the pointer).
#[test]
fn every_tab_stop_of_the_window_shows_the_keys() {
    fn marks(h: &Harness<'static, App>) -> Vec<(egui::Rect, f32, egui::Color32)> {
        fn walk(shape: &egui::Shape, out: &mut Vec<(egui::Rect, f32, egui::Color32)>) {
            match shape {
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
                egui::Shape::Rect(r) if r.stroke.width > 0.0 => out.push((r.rect, r.stroke.width, r.stroke.color)),
                egui::Shape::LineSegment { points, stroke } => out.push((egui::Rect::from_two_pos(points[0], points[1]), stroke.width, stroke.color)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        h.output().shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    }
    let mut h = small_project(1500.0, 950.0);
    let (edge, ink) = (h.state().palette.edge, h.state().palette.ink);
    let regions = h.state().regions;
    let report = regions.report.expect("the report column");
    let plots: Vec<egui::Rect> = [Some(regions.profile), regions.trace].into_iter().flatten().collect();
    let mut before = marks(&h);
    let mut seen = Vec::new();
    // The stop before: its border goes with the keys, so a border where it
    // was is the next stop's own where the column scrolled that one into
    // its place (consecutive group heads at the column's foot).
    let mut last: Option<egui::Rect> = None;
    for _ in 0..200 {
        key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
        // A scroll into view glides.
        h.run_steps(12);
        let Some((id, at)) = focused(&h) else { continue };
        if seen.contains(&id) {
            break;
        }
        seen.push(id);
        let now = marks(&h);
        let plot = plots.iter().any(|r| r.expand(1.0).contains_rect(at)) && at.height() > crate::theme::size::BAR_HEIGHT;
        let chart = report.contains_rect(at) && at.height() > 60.0;
        if plot || chart || at.top() < crate::theme::size::BAR_HEIGHT - 2.0 {
            before = now;
            last = Some(at);
            continue;
        }
        if report.contains(at.center()) {
            assert!(at.bottom() <= report.bottom() + 0.5 && at.top() >= report.top(), "{id:?} at {at:?} out of view in the report column {report:?}");
        }
        let near = at.expand2(egui::vec2(crate::theme::size::CELL_PADDING + 0.5, crate::theme::size::CONTROL_HEIGHT / 2.0));
        let shown: Vec<_> = now.iter().filter(|m| !before.contains(m) || (Some(m.0) == last && m.0 == at)).collect();
        assert!(
            shown.iter().any(|(r, width, color)| *width == 1.0 && (*color == edge || *color == ink) && near.intersects(*r)),
            "the stop {id:?} at {at:?} shows no border of its own with the keys: {shown:?}"
        );
        // A ring is a rectangle; a line (a field's caret) is not one.
        assert!(!shown.iter().any(|m| m.1 >= crate::theme::Line::Thick.width() && m.0.width() > 0.0 && m.0.height() > 0.0), "a ring with {id:?} at {at:?}: {shown:?}");
        before = now;
        last = Some(at);
    }
    assert!(seen.len() > 80, "{} stops", seen.len());
}

/// File > Export runs as Parquet writes the log's table: a row a run, every
/// column (a hidden one too) in the log's order, named as the log names it.
/// Without runs the entry is unavailable and the action says why. The file
/// is written off the window's thread.
#[test]
fn the_runs_export_as_parquet() {
    use egui_kittest::kittest::Queryable;
    use parquet::file::reader::{FileReader, SerializedFileReader};
    const GOLDEN: &[u8] = include_bytes!("../../spline-airfoil-designer/tests/fixtures/format3.asfproj");
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("runs.parquet");
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().export_runs(&out);
    assert_eq!(h.state().status, "No runs to export");
    assert!(!out.exists());

    let project = dir.path().join("golden.asfproj");
    std::fs::write(&project, GOLDEN).unwrap();
    assert!(h.state_mut().open_project(&project));
    while h.state().dialog.is_some() {
        h.step();
    }
    h.run_steps(3);
    key(&mut h, egui::Key::F, egui::Modifiers::ALT);
    h.run_steps(2);
    assert!(h.query_by_label("Export runs as Parquet...").is_some(), "File lists Export runs as Parquet...");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);

    // Max deviation moved to the end and Date hidden: written all the same,
    // in the order shown.
    let named = |n: &str| crate::runs::column_named(n).unwrap();
    let (max, date) = (named("Max deviation"), named("Date"));
    h.state_mut().explorer.order.retain(|&c| c != max);
    h.state_mut().explorer.order.push(max);
    h.state_mut().explorer.hidden.insert(date);
    let order = h.state().explorer.table_order();
    assert_eq!(order.len(), crate::runs::COLUMNS.len());
    assert_eq!((order[0], order[1], order[order.len() - 1]), (crate::runs::RUN_COLUMN, crate::runs::AIRFOIL_COLUMN, max));
    // It writes on a thread of its own, one export at a time, and the
    // status says when it is done.
    h.state_mut().export_runs(&out);
    let runs = h.state().projects.runs().len();
    assert_eq!(h.state().status, format!("Exporting {runs} runs to {}", out.display()));
    h.state_mut().export_runs(&out);
    assert_eq!(h.state().status, "The runs are still being exported");
    while h.state().exporting.is_some() {
        h.step();
    }
    assert_eq!(h.state().status, format!("Exported {runs} runs to {}", out.display()));
    let reader = SerializedFileReader::new(std::fs::File::open(&out).unwrap()).unwrap();
    let meta = reader.metadata().file_metadata();
    assert_eq!(meta.num_rows() as usize, runs);
    let names: Vec<String> = meta.schema_descr().root_schema().get_fields().iter().map(|f| f.name().to_string()).collect();
    assert_eq!(names, spline_airfoil_designer::runs_parquet::file_columns(&order));
    assert!(names.contains(&"Date".to_string()) && names.last().map(String::as_str) == Some("Max deviation"));
}

/// Closing the window while the runs are being exported waits for the
/// file: the export's thread would end with the process. The window stays
/// (also when told to close again, and after the unsaved-changes question
/// is answered Don't save) and closes once the file is written; an export
/// that fails keeps the window, with the error.
#[test]
fn closing_while_exporting_waits_for_the_file() {
    use crate::actions::{Exporting, CLOSING_AFTER_EXPORT};
    const GOLDEN: &[u8] = include_bytes!("../../spline-airfoil-designer/tests/fixtures/format3.asfproj");
    let has = |h: &Harness<'static, App>, c: &egui::ViewportCommand| h.output().viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.commands.contains(c));
    let close = |h: &mut Harness<'static, App>| {
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        h.step();
        let cancelled = has(h, &egui::ViewportCommand::CancelClose);
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
        cancelled
    };
    // An export held until `go` says, so the close comes while it runs.
    let held = |h: &Harness<'static, App>, out: &std::path::Path, fails: bool| {
        let (file, order, to) = (h.state().projects.file.clone().unwrap(), h.state().explorer.table_order(), out.to_path_buf());
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            wait.recv().unwrap();
            if fails {
                return Err(spline_airfoil_designer::Error::new("the disk is full"));
            }
            spline_airfoil_designer::runs_parquet::save(&file, &order, &to)
        });
        (Exporting { path: out.to_path_buf(), thread }, go)
    };
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("runs.parquet");
    let project = dir.path().join("golden.asfproj");
    std::fs::write(&project, GOLDEN).unwrap();
    let mut h = harness();
    h.run_steps(2);
    assert!(h.state_mut().open_project(&project));
    while h.state().dialog.is_some() {
        h.step();
    }
    h.run_steps(2);
    assert!(!h.state().projects.modified);

    let (exporting, go) = held(&h, &out, false);
    h.state_mut().exporting = Some(exporting);
    assert!(close(&mut h), "the window stays while the runs are exported");
    assert_eq!(h.state().status, CLOSING_AFTER_EXPORT);
    assert!(h.state().dialog.is_none());
    assert!(close(&mut h), "told again, it still waits");
    assert_eq!(h.state().status, CLOSING_AFTER_EXPORT);
    h.run_steps(2);
    assert!(!out.exists());
    go.send(()).unwrap();
    let mut closed = false;
    for _ in 0..500 {
        h.step();
        if has(&h, &egui::ViewportCommand::Close) {
            closed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(closed, "the window closes once the file is written");
    assert!(h.state().exporting.is_none());
    assert!(out.exists(), "the file is written");

    // Unsaved changes are asked about first; Don't save then waits too.
    let mut h = harness();
    h.run_steps(2);
    assert!(h.state_mut().open_project(&project));
    while h.state().dialog.is_some() {
        h.step();
    }
    h.run_steps(2);
    h.state_mut().projects.modified = true;
    let (exporting, go) = held(&h, &out, true);
    h.state_mut().exporting = Some(exporting);
    assert!(close(&mut h));
    assert!(matches!(&h.state().dialog, Some(crate::dialogs::Dialog::Confirm(c)) if c.title == "Unsaved changes"));
    // Don't save: what its answer does.
    h.state_mut().dialog = None;
    h.state_mut().close_now = true;
    h.step();
    assert!(!has(&h, &egui::ViewportCommand::Close));
    assert_eq!(h.state().status, CLOSING_AFTER_EXPORT);
    assert!(h.state().close_after_export);
    // The export fails: the window stays, with the error.
    go.send(()).unwrap();
    let mut closed = false;
    while h.state().exporting.is_some() {
        h.step();
        closed |= has(&h, &egui::ViewportCommand::Close);
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(2);
    closed |= has(&h, &egui::ViewportCommand::Close);
    assert!(!closed, "a failed export keeps the window");
    assert_eq!(h.state().status, "Could not export the runs: the disk is full");
    assert!(!h.state().close_after_export);
}

/// With a fit the trace's station axis is along the data's own chord, as
/// the readout, the report and the log give places: its "0" stands on the
/// data's leading edge (the point farthest from their trailing-edge
/// midpoint, where the two sections meet), not on the fitted curve's own
/// farthest point, which lies elsewhere on a cambered section with few
/// points at its nose (NACA 4424, 18 a side: the curve's nose is 0.0123
/// from the data's). The readout of that point says it is the nose.
#[test]
fn with_a_fit_the_traces_zero_is_the_datas_nose() {
    use spline_airfoil_designer::geometry::{leading_edge, ChordFrame, Place};
    let mut h = harness_of(1500.0, 950.0);
    h.run_steps(2);
    h.state_mut().new_naca_airfoil("4424", 18, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let data = h.state().airfoil.as_ref().unwrap().coordinates.clone();
    let Ok(Place::Point(i)) = leading_edge(&data) else { panic!("a nose point") };
    assert_eq!(ChordFrame::of(&data).along(data[i]), 0.0);
    let curve = spline_airfoil_designer::geometry::Chord::of_curves(&h.state().fit.as_ref().unwrap().curves()).unwrap();
    assert!((curve.leading - data[i]).norm() > 1e-3, "the curve's nose is elsewhere: {curve:?} {:?}", data[i]);
    h.state_mut().probe.pin = Some((i, None));
    h.run_steps(4);
    let d = &h.state().trace.drawn;
    let zero = d.labels.iter().find(|(_, t)| t == "0").map(|l| l.0).expect("a 0 tick");
    let nose = d.junctions.iter().find(|j| j.1 == "G3").map(|j| j.0.center().x).expect("the junction at the nose");
    // The marks stand on whole pixels, the tick's label at its place.
    assert!((zero - nose).abs() < 1.0, "0 at {zero}, the junction at {nose}");
    assert!((d.hairline.unwrap() - zero).abs() < 1.0, "{:?} {zero}", d.hairline);
    let readout = d.readout.clone().unwrap();
    assert!(readout.starts_with("x 0.000, nose"), "{readout}");
    shot(&mut h, "trace_zero_at_the_nose");
}


/// The control points of each section of a spline file, as written.
fn spline_points(path: &std::path::Path) -> Vec<Vec<spline_airfoil_designer::Vec2>> {
    spline_airfoil_designer::io::parse_spline_data(path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e.0)).control_points
}

/// Whether two curves' control points agree to the twelve decimals a
/// spline file is written with.
fn same_points(a: &[Vec<spline_airfoil_designer::Vec2>], b: &[Vec<spline_airfoil_designer::Vec2>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (p - q).norm() < 1e-10))
}

/// File > Save splines of the selected runs writes a spline file of each
/// run the selected rows show into a folder, each run once, as Save spline
/// writes the shown run: named by spec 16 after the airfoil's file and the
/// run's settings, a name taken twice numbered " (2)". An airfoil's row
/// writes its best run; a transformed run is written transformed, on its
/// unit chord, which its name says. Without a selection the item says why
/// it is not available.
#[test]
fn the_selected_runs_save_their_splines_to_a_folder() {
    use egui_kittest::kittest::{NodeT, Queryable};
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = naca_airfoils(&["2412", "0012"]);
    // A second NACA 0012, of other points: another airfoil of the same name.
    h.state_mut().new_naca_airfoil("0012", 30, true);
    h.run_steps(2);
    let ids: Vec<_> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    assert_eq!(ids.len(), 3);
    h.state_mut().projects.selected.clear();
    h.run_steps(2);
    key(&mut h, egui::Key::F, egui::Modifiers::ALT);
    h.run_steps(2);
    let item = crate::app::SAVE_SPLINES;
    assert!(h.get_by_label(item).accesskit_node().is_disabled(), "nothing selected");
    h.get_by_label(item).hover();
    h.run_steps(40);
    assert!(h.query_by_label("Select runs in the log first").is_some(), "the reason in its tooltip");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);

    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    let runs: Vec<_> = h.state().projects.runs().iter().map(|r| (**r).clone()).collect();
    assert_eq!(runs.len(), 3);
    // Every run, and the folder of the first airfoil, whose run it shows.
    h.state_mut().projects.selected = runs.iter().map(|r| Row::Run(r.number)).chain([Row::Airfoil(ids[0])]).collect();
    h.run_steps(2);
    key(&mut h, egui::Key::F, egui::Modifiers::ALT);
    h.run_steps(2);
    assert!(!h.get_by_label(item).accesskit_node().is_disabled());
    shot(&mut h, "save_splines_menu");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    let plan = h.state_mut().spline_plan();
    let mut names: Vec<String> = plan.names().map(String::from).collect();
    names.sort();
    assert_eq!(names, ["naca0012.deg5 (2).spline.dat", "naca0012.deg5.spline.dat", "naca2412.deg5.spline.dat"]);
    h.state_mut().save_splines_to(plan, dir.path().to_path_buf());
    h.run_steps(2);
    assert!(h.state().dialog.is_none(), "nothing there to replace: no question");
    assert_eq!(h.state().status, format!("Saved 3 splines to {}", dir.path().display()));
    // Each file is its run's curve, as Save spline writes it.
    let mut written: Vec<String> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    written.sort();
    assert_eq!(written, names);
    for run in &runs {
        let of_run = written.iter().filter(|n| same_points(&spline_points(&dir.path().join(n)), &run.result.section_control_points)).count();
        assert_eq!(of_run, 1, "run {}", run.number);
    }
    let text = std::fs::read_to_string(dir.path().join("naca2412.deg5.spline.dat")).unwrap();
    assert!(text.contains("NACA 2412"), "named after its airfoil: {text}");

    // An airfoil's row writes its best run: of the second airfoil, now fitted
    // with 20 control points too, the one closest to its points.
    h.state_mut().switch_airfoil(ids[1]);
    h.state_mut().settings.control_points.value.set(20);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let best = h.state().projects.best_run_of(ids[1]).unwrap().clone();
    let last = h.state().projects.last_run_of(ids[1]).unwrap().number;
    let first = runs.iter().find(|r| r.airfoil == ids[1]).unwrap().number;
    assert!([first, last].contains(&best.number) && first != last);
    h.state_mut().projects.selected = [Row::Airfoil(ids[1])].into_iter().collect();
    let plan = h.state_mut().spline_plan();
    assert_eq!(plan.files.len(), 1);
    let name = format!("naca0012.deg5{}.spline.dat", if best.number == first { "" } else { ".n20" });
    assert_eq!(plan.names().collect::<Vec<_>>(), [name.as_str()]);
    let best_dir = tempfile::tempdir().unwrap();
    h.state_mut().save_splines_to(plan, best_dir.path().to_path_buf());
    assert!(same_points(&spline_points(&best_dir.path().join(&name)), &best.result.section_control_points));

    // A transformed run: written as it is shown, mapped onto its unit chord.
    let number = runs.iter().find(|r| r.airfoil == ids[0]).unwrap().number;
    let run = h.state().projects.run(number).unwrap().clone();
    h.state_mut().show_run(&run);
    h.state_mut().normalize_and_align();
    h.run_steps(2);
    let transformed = h.state().projects.run(number).unwrap().clone();
    assert!(transformed.transform.is_some());
    h.state_mut().projects.selected = [Row::Run(number)].into_iter().collect();
    let plan = h.state_mut().spline_plan();
    let name = "naca2412.deg5.normalized.aligned.spline.dat";
    assert_eq!(plan.names().collect::<Vec<_>>(), [name]);
    let shown_dir = tempfile::tempdir().unwrap();
    h.state_mut().save_splines_to(plan, shown_dir.path().to_path_buf());
    let points = spline_points(&shown_dir.path().join(name));
    assert!(same_points(&points, &transformed.shown_result().section_control_points));
    assert!(!same_points(&points, &transformed.result.section_control_points), "not as fitted");
    // Save spline writes the shown run the same.
    assert!(same_points(&points, &h.state().fit.as_ref().unwrap().section_control_points));
}

/// Where spline files of the selected runs are in the folder already,
/// Save splines of the selected runs asks once: Skip existing, the
/// default, writes the others; Replace writes over them; Cancel writes
/// nothing.
#[test]
fn saving_splines_asks_before_replacing_files() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = naca_airfoils(&["2412", "0012", "4415"]);
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    h.state_mut().projects.selected = h.state().projects.runs().iter().map(|r| Row::Run(r.number)).collect();
    let save = |h: &mut Harness<'static, App>| {
        let plan = h.state_mut().spline_plan();
        h.state_mut().save_splines_to(plan, dir.path().to_path_buf());
        h.run_steps(3);
    };
    save(&mut h);
    assert_eq!(h.state().status, format!("Saved 3 splines to {}", dir.path().display()));
    let (old, gone) = (dir.path().join("naca2412.deg5.spline.dat"), dir.path().join("naca4415.deg5.spline.dat"));
    std::fs::write(&old, "old").unwrap();
    std::fs::remove_file(&gone).unwrap();

    // Two of three there: Enter skips them.
    save(&mut h);
    {
        let Some(Dialog::Confirm(c)) = &h.state().dialog else { panic!("asked") };
        assert_eq!(c.title, "Save splines");
        assert_eq!(c.message, format!("2 of the 3 spline files are already in {}. Replace them, or skip them and save the others?", dir.path().display()));
    }
    assert!(h.query_by_label("Replace 2 files").is_some() && h.query_by_label("Skip existing").is_some());
    shot(&mut h, "save_splines_question");
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, format!("Saved 1 spline to {} | skipped 2 already there", dir.path().display()));
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "old", "skipped");
    assert!(gone.exists(), "written again");

    // All three there: Cancel writes nothing.
    save(&mut h);
    assert!(h.state().dialog.is_some());
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert_eq!(h.state().status, "Save cancelled");
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "old");

    // Replace writes over them.
    save(&mut h);
    assert!(matches!(&h.state().dialog, Some(Dialog::Confirm(c)) if c.message == format!("All 3 spline files are already in {}. Replace them?", dir.path().display())));
    h.get_by_label("Replace 3 files").click();
    h.run_steps(2);
    assert_eq!(h.state().status, format!("Saved 3 splines to {}", dir.path().display()));
    assert_ne!(std::fs::read_to_string(&old).unwrap(), "old", "replaced");
}

/// Many spline files are written behind a progress bar, as a project is
/// saved (the dialog "Save splines": "Writing 30 spline files to ...",
/// the bar, what Cancel leaves, Cancel); written within a second they are
/// saved at once. A file is whole once written: Cancel keeps those
/// written and says how many were not saved. The desktop's threads write
/// them while the frames go on.
#[test]
fn many_splines_are_saved_behind_a_progress_bar() {
    use crate::dialogs::Dialog;
    use egui_kittest::kittest::Queryable;
    // One fitted airfoil, its run copied to 30 runs: 30 files of one name,
    // numbered.
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let file = h.state_mut().projects.file.as_mut().unwrap();
        let run = file.runs[0].as_ref().clone();
        for _ in 1..30 {
            let number = file.take_run_number().unwrap();
            file.runs.push(std::sync::Arc::new(spline_airfoil_designer::project::Run { number, ..run.clone() }));
        }
    }
    h.state_mut().projects.touch();
    h.state_mut().projects.selected = h.state().projects.runs().iter().map(|r| Row::Run(r.number)).collect();
    h.run_steps(2);
    let written = |dir: &std::path::Path| std::fs::read_dir(dir).unwrap().count();
    let share = |h: &Harness<'static, App>| match &h.state().dialog {
        Some(Dialog::SavingSplines(saving)) => Some(saving.progress()),
        _ => None,
    };

    // Written within the first slice: saved at once.
    let dir = tempfile::tempdir().unwrap();
    let plan = h.state_mut().spline_plan();
    assert_eq!(plan.files.len(), 30);
    h.state_mut().save_splines_to(plan, dir.path().to_path_buf());
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().status, format!("Saved 30 splines to {}", dir.path().display()));
    assert_eq!(written(dir.path()), 30);

    // A file a frame, on the window's thread: the dialog shows how far.
    h.state_mut().work_threads = 0;
    h.state_mut().file_slice = std::time::Duration::ZERO;
    let slow = tempfile::tempdir().unwrap();
    let plan = h.state_mut().spline_plan();
    h.state_mut().save_splines_to(plan, slow.path().to_path_buf());
    assert_eq!(share(&h), Some(1.0 / 30.0), "one file written");
    assert_eq!(h.state().status, format!("Saving 30 splines to {}", slow.path().display()));
    h.run_steps(3);
    assert!(h.query_by_label("Save splines").is_some());
    assert!(h.query_by_label_contains("Writing 30 spline files to ").is_some());
    assert!(h.query_by_label("Cancel keeps the files written so far.").is_some());
    shot(&mut h, "save_splines_writing");
    let done = (share(&h).unwrap() * 30.0).round() as usize;
    assert_eq!(done, 4, "a file a frame");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(h.state().dialog.is_none());
    // The frames until the click wrote on.
    let kept = written(slow.path());
    assert!(kept >= done && kept < 30, "{kept} after {done}");
    assert_eq!(h.state().status, format!("Saved {kept} splines to {} | cancelled, {} not saved", slow.path().display(), 30 - kept));
    // Written to the end, frame by frame.
    let all = tempfile::tempdir().unwrap();
    let plan = h.state_mut().spline_plan();
    h.state_mut().save_splines_to(plan, all.path().to_path_buf());
    for _ in 0..100 {
        if share(&h).is_none() {
            break;
        }
        h.step();
    }
    assert_eq!(h.state().status, format!("Saved 30 splines to {}", all.path().display()));
    assert_eq!(written(all.path()), 30);

    // Threads of their own (the desktop).
    h.state_mut().work_threads = 2;
    let threads = tempfile::tempdir().unwrap();
    let plan = h.state_mut().spline_plan();
    h.state_mut().save_splines_to(plan, threads.path().to_path_buf());
    let start = std::time::Instant::now();
    while share(&h).is_some() {
        h.step();
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "the saving ends");
    }
    assert_eq!(h.state().status, format!("Saved 30 splines to {}", threads.path().display()));
    let names = |dir: &std::path::Path| {
        let mut n: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        n.sort();
        n
    };
    assert_eq!(names(threads.path()), names(dir.path()));
    for name in names(dir.path()) {
        assert_eq!(std::fs::read(threads.path().join(&name)).unwrap(), std::fs::read(dir.path().join(&name)).unwrap(), "{name}");
    }
}

/// The owner's request of 2026-12-10: every drop-down's chevron points by
/// where its menu really stands (`Glyph::drop_down`): closed, the way the
/// menu will open; open, back toward the control, the way it folds away.
/// Fit spline's chevron opens its menu above it: up closed, down open.
/// The log's Log view dropdown with the log dragged tall stands near the
/// top and its list opens below: down closed, up open; with the log at
/// its least in a short window it stands near the bottom, egui places the
/// list above for want of room, and the chevron is up closed, down open,
/// also before the list was ever shown.
#[test]
fn drop_down_chevrons_point_by_their_menus() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    // Whether the menu stands above the control, and the chevron's way
    // (up or not) in the control's chevron part `arrow`.
    fn check(h: &mut Harness<'static, App>, what: &str, control: egui::Rect, arrow: egui::Rect, menu: &dyn Fn(&Harness<'static, App>) -> Option<egui::Rect>, above: bool, name: &str) {
        assert!(menu(h).is_none(), "{what}: closed");
        assert_eq!(chevron_points_up(h, arrow), Some(above), "{what} closed: the way it opens, above {above}");
        shot(h, &format!("{name}_closed"));
        click_at(h, arrow.center().x, arrow.center().y);
        h.run_steps(4);
        let placed = menu(h).unwrap_or_else(|| panic!("{what}: open"));
        if above {
            assert!(placed.bottom() <= control.top() + 0.5, "{what}: {placed:?} over {control:?}");
        } else {
            assert!(placed.top() >= control.bottom() - 0.5, "{what}: {placed:?} under {control:?}");
        }
        assert_eq!(chevron_points_up(h, arrow), Some(!above), "{what} open: back toward the control, above {above}");
        shot(h, &format!("{name}_open"));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(menu(h).is_none(), "{what}: closed again");
        assert_eq!(chevron_points_up(h, arrow), Some(above), "{what} closed again");
    }
    // Fit spline's chevron: its menu above it.
    let mut h = harness();
    for code in ["2412", "0012"] {
        h.state_mut().new_naca_airfoil(code, 41, true);
        h.run_steps(2);
    }
    h.run_steps(2);
    let (fit, arrow) = (h.get_by_role_and_label(Role::Button, "Fit spline").rect(), h.get_by_label(crate::sidebar::FIT_MORE).rect());
    let menu = |h: &Harness<'static, App>| h.query_by_label("Fit all 2 airfoils").map(|n| n.rect());
    check(&mut h, "Fit spline's chevron", fit.union(arrow), arrow, &menu, true, "dropdown_fit_spline");
    // Log view: its list below with the log tall, above with the log at
    // its least in a short window.
    for (tall, above) in [(true, false), (false, true)] {
        let mut h = harness_of(880.0, 420.0);
        h.state_mut().log_height = Some(if tall { 10_000.0 } else { 0.0 });
        h.state_mut().new_naca_airfoil("2412", 41, true);
        h.run_steps(4);
        let combo = h.get_by_role_and_label(Role::ComboBox, "Log view").rect();
        let arrow = egui::Rect::from_min_max(egui::pos2(combo.right() - crate::theme::size::CONTROL_HEIGHT, combo.top()), combo.max);
        // The list: its items other than the one shown in the control.
        let list = move |h: &Harness<'static, App>| {
            let items: Vec<egui::Rect> = ["Columns", "Chart"].iter().flat_map(|l| rects_of(h, l)).filter(|r| !r.intersects(combo)).collect();
            items.into_iter().reduce(|a, b| a.union(b))
        };
        let name = if tall { "dropdown_log_view_below" } else { "dropdown_log_view_above" };
        check(&mut h, &format!("Log view, log tall {tall}"), combo, arrow, &list, above, name);
    }
}

/// A searchable drop-down (the Chart view's Y axis) whose whole list opens
/// above it but whose filtered list fits below: closed after a search, its
/// chevron still points up, the way the list opens again (whole, as the
/// search is cleared when it closes), not down by the filtered list.
#[test]
fn a_searched_lists_chevron_points_by_the_whole_list() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut h = harness_of(1366.0, 768.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_log_view(2);
    h.run_steps(3);
    let combo = h.get_by_role_and_label(Role::ComboBox, "Y axis").rect();
    let arrow = egui::Rect::from_min_max(egui::pos2(combo.right() - crate::theme::size::CONTROL_HEIGHT, combo.top()), combo.max);
    // The list: the popup layer on top, while one is open.
    let popup = |h: &Harness<'static, App>| {
        let top = h.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Foreground).filter(|l| m.areas().is_visible(l)).and_then(|l| m.area_rect(l.id)));
        top.filter(|_| egui::Popup::is_any_open(&h.ctx))
    };
    let open = |h: &mut Harness<'static, App>| {
        click_at(h, arrow.center().x, arrow.center().y);
        h.run_steps(4);
        popup(h).expect("the list")
    };
    let close = |h: &mut Harness<'static, App>| {
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(!egui::Popup::is_any_open(&h.ctx), "closed");
    };
    assert_eq!(chevron_points_up(&h, arrow), Some(true), "closed, never shown: it opens above");
    let whole = open(&mut h);
    assert!(whole.bottom() <= combo.top() + 0.5, "the whole list above: {whole:?} over {combo:?}");
    assert_eq!(chevron_points_up(&h, arrow), Some(false), "open above: down");
    // Into the search field, the list's first row (the run table kept the
    // keys after the fit).
    click_at(&mut h, whole.left() + 40.0, whole.top() + 20.0);
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("rms".into()));
    h.run_steps(4);
    let filtered = popup(&h).expect("the filtered list");
    assert!(filtered.top() >= combo.bottom() - 0.5, "the filtered list below: {filtered:?} under {combo:?}");
    assert_eq!(chevron_points_up(&h, arrow), Some(true), "open below: up");
    close(&mut h);
    assert_eq!(chevron_points_up(&h, arrow), Some(true), "closed after a search: the whole list opens above");
    shot(&mut h, "dropdown_searched_closed");
    let again = open(&mut h);
    assert!(again.bottom() <= combo.top() + 0.5, "opened again whole, above: {again:?} over {combo:?}");
    assert_eq!(chevron_points_up(&h, arrow), Some(false), "open above again: down");
}

/// The README's pictures and the frames of its video, made again by
/// `SPLINE_AIRFOIL_DESIGNER_SHOTS=docs/media cargo test --release -p spline-airfoil-designer-gui
/// -- --ignored readme_media --nocapture` (docs/media/README.md has the
/// rest). At 1500 x 950, motion off, the neutral temperature and fixed
/// panel sizes: NACA 2412 of 81 points a side after a tolerance search of
/// 1e-5 at the default settings otherwise, light and dark (`fit-*`); the
/// same run at the nose with the report's junctions (`leading-edge-*`);
/// three airfoils each fitted over a sweep of control points, the log in
/// Chart view (`compare-*`); and that search with Live preview, from the
/// loaded airfoil to the verdict (`video/`). Each shown run is normalized
/// and aligned to its curve at the end, as the report offers for a
/// cambered section (whose curve's nose is not quite on (0, 0)), so the
/// pictures end on a run that asks nothing more of the user.
#[test]
#[ignore = "screenshots only: run with SPLINE_AIRFOIL_DESIGNER_SHOTS=docs/media"]
fn readme_media() {
    use crate::theme::{size, ThemeMode};
    let Some(dir) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_SHOTS") else { return };
    // A relative folder is of the workspace's root, where the command runs
    // (cargo runs the test in the crate's folder).
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let shot = |h: &mut Harness<'static, App>, name: &str| {
        h.render().expect("the window renders").save(dir.join(format!("{name}.png"))).unwrap();
    };
    let window = |mode: ThemeMode| {
        let mut h = harness_of(1500.0, 950.0);
        let app = h.state_mut();
        app.set_theme(Some(mode), Some(0));
        app.set_motion(0, 0);
        app.report_width = Some(320.0);
        app.log_height = Some(size::LOG_FIXED + 4.0 * size::ROW_HEIGHT);
        app.set_trace_folded(false);
        app.main_plot.comb_on = true;
        app.main_plot.deviation_on = true;
        h.run_steps(2);
        h
    };
    // The airfoil's own decimals ask for 1e-6, which 2 x 44 control points
    // miss by a little: the pictures show a search that meets its tolerance.
    let naca2412 = |h: &mut Harness<'static, App>| {
        h.state_mut().new_naca_airfoil("2412", 81, true);
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = true;
        s.auto_tolerance = false;
        s.tolerance = 1e-5;
        h.run_steps(3);
    };
    // Normalize and align to curve, which the report offers for these
    // cambered sections: the notice is gone. The view, held where it was,
    // follows the moved data again (autoscale, a double-click).
    let align = |h: &mut Harness<'static, App>| {
        h.state_mut().normalize_and_align();
        h.run_steps(2);
        h.state_mut().main_plot.view.autoscale();
        h.run_steps(4);
        assert!(h.state().status.contains("normalized and aligned"), "{}", h.state().status);
        let offered = h.state().notices().into_iter().any(|n| n.actions.iter().any(|(_, a)| *a == crate::report::NoticeAction::NormalizeAndAlign));
        assert!(!offered, "no notice left");
    };

    // The fit and its nose, light and dark.
    for (mode, tag) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        let mut h = window(mode);
        naca2412(&mut h);
        h.state_mut().on_fit();
        finish(&mut h);
        h.state_mut().main_plot.refresh_comb();
        h.run_steps(4);
        assert!(h.state().status.starts_with("Fitted naca2412: ") && !h.state().status.contains("missed"), "{}", h.state().status);
        align(&mut h);
        shot(&mut h, &format!("fit-{tag}"));
        for (group, open) in [("Deviation", true), ("Junctions", true), ("Solver", false)] {
            h.state_mut().store.set_bool(&format!("report/open/{group}"), open);
        }
        let nose = egui_plot::PlotBounds::from_min_max([-0.012, -0.03], [0.05, 0.045]);
        h.state_mut().main_plot.view.fit(Some(nose));
        h.state_mut().trace.preset(2, 0);
        h.run_steps(6);
        shot(&mut h, &format!("leading-edge-{tag}"));
    }

    // Comparing runs: three airfoils, each over a sweep of control points,
    // NACA 2412's fit of 2 x 12 shown.
    for (mode, tag) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
        let mut h = window(mode);
        h.state_mut().log_height = Some(size::LOG_FIXED + 12.0 * size::ROW_HEIGHT);
        for code in ["0012", "4415", "2412"] {
            h.state_mut().new_naca_airfoil(code, 81, true);
            h.run_steps(2);
        }
        {
            let s = &mut h.state_mut().settings;
            s.control_points.value.set(6);
            s.control_points.toggle(true);
            s.control_points.end.set(16);
        }
        h.run_steps(2);
        h.state_mut().fit_airfoils(false);
        finish(&mut h);
        h.state_mut().settings.control_points.toggle(false);
        h.state_mut().set_log_view(2);
        h.run_steps(2);
        let shown = h.state().projects.runs().iter().find(|r| r.result.section_counts() == vec![12, 12] && h.state().projects.airfoil_name(r.airfoil).contains("2412")).map(|r| r.number);
        h.state_mut().select_run(Row::Run(shown.expect("NACA 2412 at 2 x 12")));
        h.run_steps(6);
        align(&mut h);
        shot(&mut h, &format!("compare-{tag}"));
    }

    // The video's frames: the search with Live preview (Detailed, which
    // holds the fit until the window has drawn each step), a frame every
    // 40 ms of the fit as the window shows it: the time spent saving the
    // frames is left out, as the fit waits for the window meanwhile. The
    // fit's own clock counts that wait, so the report column (whose Solver
    // group shows that clock while a fit runs) is folded until the end, and
    // the result is that of the same search run again without saving
    // frames, which takes the first one's place with the time the window
    // takes.
    let frames = dir.join("video");
    let _ = std::fs::remove_dir_all(&frames);
    std::fs::create_dir_all(&frames).unwrap();
    let mut h = window(ThemeMode::Light);
    h.state_mut().set_live_mode(crate::job::LiveMode::Detailed);
    h.state_mut().set_report_column(false);
    naca2412(&mut h);
    let mut n = 0;
    let mut saving = Duration::ZERO;
    let frame = |h: &mut Harness<'static, App>, n: &mut usize, saving: &mut Duration| {
        let start = web_time::Instant::now();
        *n += 1;
        shot(h, &format!("video/{n:04}"));
        *saving += start.elapsed();
    };
    frame(&mut h, &mut n, &mut saving);
    h.state_mut().on_fit();
    let start = web_time::Instant::now();
    let interval = Duration::from_millis(40);
    let mut next = Duration::ZERO;
    while h.state().fitting() {
        h.step();
        let fitting = start.elapsed().saturating_sub(saving);
        if fitting >= next {
            frame(&mut h, &mut n, &mut saving);
            while fitting >= next {
                next += interval;
            }
        }
        assert!(start.elapsed() < Duration::from_secs(1200), "the search ends");
    }
    let took = start.elapsed().saturating_sub(saving);
    h.run_steps(2);
    let runs = h.state().projects.runs().len();
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state().projects.runs().len(), runs, "the search again takes the first one's place");
    h.state_mut().set_report_column(true);
    h.run_steps(4);
    assert!(!h.state().status.contains("missed"), "{}", h.state().status);
    align(&mut h);
    frame(&mut h, &mut n, &mut saving);
    eprintln!("the search took {took:?} in the window ({saving:?} saving frames), {n} frames; {}", h.state().status);
}
