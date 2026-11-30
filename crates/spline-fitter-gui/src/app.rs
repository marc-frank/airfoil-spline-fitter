//! The main window: menus, layout, status bar and the frame loop.

use web_time::Instant;

use eframe::egui::{self, Align, Key, KeyboardShortcut, Layout, Modifiers, RichText, Ui};
use spline_fitter::geometry::AirfoilData;
use spline_fitter::models::FitResult;

use crate::dialogs::{Dialog, ReportPanel};
use crate::explorer::{ExplorerState, Projects};
use crate::fitting::Running;
use crate::history::History;
use crate::job::LiveMode;
use crate::plots::{ComparisonPlot, LossPlot, MainPlot};
use crate::settings::{AdvancedBaseline, Settings, Values};
use crate::store::Store;
use crate::theme::{self, size, typeface, Palette, ThemeMode};
use crate::widgets;

/// The browser version (packaging/web): no Exit.
const WEB: bool = cfg!(target_arch = "wasm32");

/// A shortcut a browser keeps to itself (a new window): no page is told of
/// the keys, so the browser version's menu does not name it.
fn browsers_own(shortcut: &'static str) -> &'static str {
    if WEB {
        ""
    } else {
        shortcut
    }
}

/// Whether files and folders can be kept and written back: always on the
/// desktop, in Chrome and Edge in the browser (recent files, batch).
fn keeps_files() -> bool {
    #[cfg(target_arch = "wasm32")]
    return crate::web::files_supported();
    #[cfg(not(target_arch = "wasm32"))]
    true
}

pub const DEFAULT_SCROLL_MS: u64 = 350;
pub const DEFAULT_ZOOM_MS: u64 = 650;
pub const MAX_MOTION_MS: u64 = 1000;

/// The application window.
pub struct App {
    pub palette: Palette,
    pub theme_mode: ThemeMode,
    pub temperature: i32,
    pub scroll_ms: u64,
    pub zoom_ms: u64,
    applied: Option<(bool, i32, u64)>,
    pub store: Store,
    pub settings: Settings,
    /// The settings as of the end of the previous frame.
    before: Settings,
    pub history: History<Values>,
    /// Changes made now are the program's, not the user's (no undo step).
    pub quiet: bool,
    pub baseline: AdvancedBaseline,
    pub advanced_open: bool,
    /// The airfoil on screen: the project's `current` one, cut as it was
    /// last fitted.
    pub airfoil: Option<AirfoilData>,
    pub fit: Option<FitResult>,
    pub status: String,
    pub running: Option<Running>,
    pub live_mode: LiveMode,
    pub main_plot: MainPlot,
    pub loss: LossPlot,
    pub comparison: ComparisonPlot,
    pub projects: Projects,
    pub explorer: ExplorerState,
    pub explorer_visible: bool,
    pub sidebar_visible: bool,
    /// Where the sidebar was on the last frame (its fields are settings).
    pub sidebar_rect: egui::Rect,
    /// Put the side panels back to their default widths on the next frame.
    pub reset_sidebar: bool,
    pub reset_explorer: bool,
    /// A submenu button its access key chose: it opens on the next frame.
    open_submenu: Option<egui::Id>,
    /// Ctrl+Enter was pressed: fit once the sidebar has taken its fields.
    fit_requested: bool,
    /// The user chose to lose the unsaved runs for the action now repeated.
    pub discard_confirmed: bool,
    /// How long a frame reads on in a project being opened.
    pub file_slice: std::time::Duration,
    /// The user answered the unsaved-runs question of closing: close.
    pub close_now: bool,
    /// The window title as last set: setting it draws a frame, so it is
    /// set only when it changes.
    title_set: Option<String>,
    /// The display choices last written to the settings file.
    saved_display: Option<Display>,
    /// The sidebar settings last written to the settings file.
    saved_settings: Values,
    /// The status text tells of a failure (drawn in the error colour).
    pub status_failed: bool,
    /// A fit `on_fit` prepared: it starts on the next frame.
    pub preparing: Option<Box<(spline_fitter::models::SplineConfig, spline_fitter::models::OptimizationConfig, AirfoilData)>>,
    pub dialog: Option<Dialog>,
    /// The report of the shown fit, for the Report and Shape views.
    pub report_panel: Option<ReportPanel>,
    /// The bottom-left block's view: convergence, report or shape.
    pub bottom_view: usize,
    pub batch_source: String,
    pub batch_target: String,
    /// The main window, which owns the native file pickers (none under test).
    pub parent: Option<crate::parent::ParentWindow>,
    /// A save of the project the browser has yet to finish.
    pub saved_later: Option<crate::actions::SavedLater>,
    /// The check for a newer release, and the one it found.
    #[cfg(not(target_arch = "wasm32"))]
    pub updates: crate::update::Updates,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::fonts::install(&cc.egui_ctx);
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::set_context(&cc.egui_ctx);
            // The wheel as on the desktop (`raw_input_hook`), and a fitting
            // worker ready before the first fit.
            cc.egui_ctx.options_mut(|o| o.input_options.line_scroll_speed = widgets::LINE_SCROLL);
            crate::job::warm();
        }
        spline_fitter::formatting::set_decimal_point(crate::locale::decimal_point());
        let store = Store::open();
        let theme_mode = ThemeMode::from_value(&store.string("theme/mode", "system"));
        let temperature = store.int("theme/temperature", 0).clamp(-100, 100) as i32;
        let scroll_ms = (store.int("motion/scroll_ms", DEFAULT_SCROLL_MS as i64).clamp(0, MAX_MOTION_MS as i64)) as u64;
        let zoom_ms = (store.int("motion/zoom_ms", DEFAULT_ZOOM_MS as i64).clamp(0, MAX_MOTION_MS as i64)) as u64;
        let mut explorer = ExplorerState::with_column_names(&store.string("explorer/columns", ""));
        explorer.pivot = store.bool("explorer/pivot", false);
        explorer.tab = store.int("explorer/tab", 0).clamp(0, crate::explorer::EXPLORER_TABS.len() as i64 - 1) as usize;
        let (explorer_visible, sidebar_visible) = (store.bool("panels/explorer", true), store.bool("panels/sidebar", true));
        let bottom_view = store.int("view/bottom", 0).clamp(0, 2) as usize;
        let mut settings = Settings::default();
        if let Some(kept) = store.value("sidebar") {
            settings.restore(&Values::from_json(kept, &settings.values()));
        }
        let saved_settings = settings.values();
        let mut app = App {
            palette: Palette::new(true, temperature),
            theme_mode,
            temperature,
            scroll_ms,
            zoom_ms,
            applied: None,
            store,
            history: History::new(settings.values()),
            before: settings.clone(),
            baseline: AdvancedBaseline::of(&settings),
            settings,
            quiet: false,
            advanced_open: false,
            airfoil: None,
            fit: None,
            status: "Ready".into(),
            running: None,
            live_mode: LiveMode::Moderate,
            main_plot: MainPlot::default(),
            loss: LossPlot::new(),
            comparison: ComparisonPlot::default(),
            projects: Projects::default(),
            explorer,
            explorer_visible,
            sidebar_visible,
            sidebar_rect: egui::Rect::NOTHING,
            reset_sidebar: false,
            reset_explorer: false,
            open_submenu: None,
            fit_requested: false,
            discard_confirmed: false,
            file_slice: crate::actions::FILE_SLICE,
            close_now: false,
            title_set: None,
            saved_display: None,
            saved_settings,
            status_failed: false,
            preparing: None,
            dialog: None,
            report_panel: None,
            bottom_view,
            batch_source: String::new(),
            batch_target: String::new(),
            parent: crate::parent::ParentWindow::of(cc),
            saved_later: None,
            #[cfg(not(target_arch = "wasm32"))]
            updates: Default::default(),
        };
        app.load_display();
        #[cfg(not(target_arch = "wasm32"))]
        app.start_updates(&cc.egui_ctx);
        app.refresh_comparison();
        app
    }

    /// The plot and view choices as kept between sessions.
    fn display(&self) -> Display {
        let m = &self.main_plot;
        Display {
            curve: m.show_curve,
            curve_density: m.curve_density,
            polygon: m.show_polygon,
            knots: m.show_knots,
            extrema: m.show_extrema,
            comb: m.comb_on,
            comb_quantity: m.comb.quantity,
            comb_height: m.comb.height,
            comb_density: m.comb.density,
            deviation: m.deviation_on,
            deviation_scale: m.deviation_scale,
            live: self.live_mode as usize,
            loss_x: self.loss.x_axis,
            loss_log: self.loss.log_mode,
            runs_x: self.explorer.x_axis.name(),
            runs_y: crate::runs::COLUMNS[self.explorer.y_column].name,
        }
    }

    /// The display choices of the last session (defaults where none).
    pub(crate) fn load_display(&mut self) {
        let d = self.display();
        let s = &self.store;
        let m = &mut self.main_plot;
        let densities = crate::plots::CURVE_DENSITIES;
        m.show_curve = s.bool("display/curve", d.curve);
        m.curve_density = s.int("display/curve_density", d.curve_density as i64).clamp(densities.0 as i64, densities.1 as i64) as usize;
        m.show_polygon = s.bool("display/polygon", d.polygon);
        m.show_knots = s.bool("display/knots", d.knots);
        m.show_extrema = s.bool("display/extrema", d.extrema);
        m.comb_on = s.bool("display/comb", d.comb);
        m.comb.quantity = (s.int("display/comb_quantity", d.comb_quantity as i64).max(0) as usize).min(crate::overlays::QUANTITIES.len() - 1);
        // As their fields take them (dialogs::comb_toggle).
        let (heights, densities) = (crate::dialogs::COMB_HEIGHTS, crate::dialogs::COMB_DENSITIES);
        let height = s.float("display/comb_height", d.comb_height);
        m.comb.height = if height.is_finite() { height.clamp(heights.0, heights.1) } else { d.comb_height };
        m.comb.density = s.int("display/comb_density", d.comb_density as i64).clamp(densities.0 as i64, densities.1 as i64) as usize;
        m.deviation_on = s.bool("display/deviation", d.deviation);
        m.deviation_scale = s.float("display/deviation_scale", d.deviation_scale);
        if !(m.deviation_scale.is_finite() && m.deviation_scale > 0.0) {
            m.deviation_scale = d.deviation_scale;
        }
        self.live_mode = LiveMode::ALL[s.int("display/live", d.live as i64).clamp(0, 2) as usize];
        self.loss.x_axis = s.int("display/loss_x", d.loss_x as i64).clamp(0, 1) as usize;
        self.loss.log_mode = s.int("display/loss_log", d.loss_log as i64).clamp(0, 3) as usize;
        let column = |name: String, default: usize| crate::runs::COLUMNS.iter().position(|c| c.name == name).unwrap_or(default);
        self.explorer.x_axis = crate::runs::XAxis::named(&s.string("display/runs_x", d.runs_x)).unwrap_or(self.explorer.x_axis);
        self.explorer.y_column = column(s.string("display/runs_y", d.runs_y), self.explorer.y_column);
        self.saved_display = Some(self.display());
    }

    /// Writes the sidebar settings when one changed (sweeps are not kept).
    fn save_settings(&mut self) {
        let values = self.settings.values();
        if values != self.saved_settings {
            self.store.set_value("sidebar", values.to_json());
            self.saved_settings = values;
        }
    }

    /// Writes the display choices when one changed.
    fn save_display(&mut self) {
        let d = self.display();
        if self.saved_display.as_ref() == Some(&d) {
            return;
        }
        let s = &mut self.store;
        s.set_bool("display/curve", d.curve);
        s.set_int("display/curve_density", d.curve_density as i64);
        s.set_bool("display/polygon", d.polygon);
        s.set_bool("display/knots", d.knots);
        s.set_bool("display/extrema", d.extrema);
        s.set_bool("display/comb", d.comb);
        s.set_int("display/comb_quantity", d.comb_quantity as i64);
        s.set_float("display/comb_height", d.comb_height);
        s.set_int("display/comb_density", d.comb_density as i64);
        s.set_bool("display/deviation", d.deviation);
        s.set_float("display/deviation_scale", d.deviation_scale);
        s.set_int("display/live", d.live as i64);
        s.set_int("display/loss_x", d.loss_x as i64);
        s.set_int("display/loss_log", d.loss_log as i64);
        s.set_string("display/runs_x", d.runs_x);
        s.set_string("display/runs_y", d.runs_y);
        self.saved_display = Some(d);
    }

    pub fn fitting(&self) -> bool {
        self.running.is_some() || self.preparing.is_some()
    }

    pub fn set_status(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_failed = false;
    }

    /// A failure: the status text, in the error colour, and the error chime.
    pub fn fail(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_failed = true;
        crate::chime::error();
    }

    /// The decimal point, theme and motion settings in effect.
    fn apply_theme(&mut self, ctx: &egui::Context) {
        let dark = match self.theme_mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => ctx.system_theme().is_none_or(|t| t == egui::Theme::Dark),
        };
        let key = (dark, self.temperature, self.scroll_ms);
        if self.applied == Some(key) {
            return;
        }
        self.applied = Some(key);
        self.palette = Palette::new(dark, self.temperature);
        theme::apply(ctx, &self.palette);
        let seconds = self.scroll_ms as f32 / 1000.0;
        ctx.all_styles_mut(|s| s.scroll_animation.duration = egui::Rangef::new(seconds * 0.3, seconds));
        ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    }

    pub fn set_theme(&mut self, mode: Option<ThemeMode>, temperature: Option<i32>) {
        if let Some(m) = mode {
            self.theme_mode = m;
            self.store.set_string("theme/mode", m.value());
        }
        if let Some(t) = temperature {
            self.temperature = t.clamp(-100, 100);
            self.store.set_int("theme/temperature", self.temperature as i64);
        }
    }

    pub fn set_motion(&mut self, scroll_ms: u64, zoom_ms: u64) {
        self.scroll_ms = scroll_ms.min(MAX_MOTION_MS);
        self.zoom_ms = zoom_ms.min(MAX_MOTION_MS);
        self.store.set_int("motion/scroll_ms", self.scroll_ms as i64);
        self.store.set_int("motion/zoom_ms", self.zoom_ms as i64);
    }

    /// Settles the settings after this frame's edits: the rules and the undo
    /// history. A new section count changes nothing else; the next fit splits.
    fn settle_settings(&mut self) {
        if self.settings.values() == self.before.values() {
            return;
        }
        let before = self.before.clone();
        self.settings.settle(&before);
        let quiet = self.quiet || self.fitting();
        self.history.on_change(self.settings.values(), quiet, Instant::now());
        self.before = self.settings.clone();
    }

    /// Makes `change` one undo step of its own, however long it takes: a
    /// pending change of the user settles first as its own step.
    pub fn as_one_step(&mut self, change: impl FnOnce(&mut Self)) {
        self.settle_settings();
        self.history.commit(&self.settings.values());
        change(self);
        // The sidebar's rules run for what changed, as for any change.
        let before = self.before.clone();
        self.settings.settle(&before);
        let values = self.settings.values();
        let quiet = self.quiet || self.fitting();
        self.history.on_change(values.clone(), quiet, Instant::now());
        self.history.commit(&values);
        self.before = self.settings.clone();
    }

    /// Takes the settings as they are as settled, without rules or a step.
    pub fn accept_settings(&mut self) {
        self.before = self.settings.clone();
    }

    pub fn undo(&mut self) {
        if let Some(values) = self.history.undo(&self.settings.values()) {
            self.restore(&values);
        }
    }

    pub fn redo(&mut self) {
        if let Some(values) = self.history.redo(&self.settings.values()) {
            self.restore(&values);
        }
    }

    fn restore(&mut self, values: &Values) {
        self.settings.restore(values);
        self.history.restored(self.settings.values());
        self.before = self.settings.clone();
    }

    /// Keeps a side panel's width between sessions, once the mouse lets go
    /// of its edge (not on every frame of a drag).
    pub fn remember_width(&mut self, ctx: &egui::Context, key: &str, width: f32) {
        if ctx.input(|i| i.pointer.any_down()) || width <= 0.0 {
            return;
        }
        let stored = self.store.float(key, -1.0) as f32;
        if (stored - width).abs() > 0.5 {
            self.store.set_float(key, f64::from(width));
        }
    }

    /// Shows or hides the project explorer; kept between sessions.
    pub fn set_explorer_visible(&mut self, visible: bool) {
        self.explorer_visible = visible;
        self.store.set_bool("panels/explorer", visible);
    }

    /// Shows or hides the sidebar; kept between sessions.
    pub fn set_sidebar_visible(&mut self, visible: bool) {
        self.sidebar_visible = visible;
        if !visible {
            self.sidebar_rect = egui::Rect::NOTHING;
        }
        self.store.set_bool("panels/sidebar", visible);
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        let ctrl_shift = |key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, key);
        let typing = ctx.egui_wants_keyboard_input();
        let pressed = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));
        if pressed(ctrl_shift(Key::O)) {
            self.on_open_project();
        }
        if pressed(ctrl_shift(Key::N)) && self.projects.file.is_some() {
            self.on_new_project();
        }
        if pressed(ctrl_shift(Key::E)) {
            self.set_explorer_visible(!self.explorer_visible);
        }
        if pressed(ctrl(Key::B)) {
            self.set_sidebar_visible(!self.sidebar_visible);
        }
        if pressed(ctrl(Key::N)) {
            self.on_new_naca();
        }
        if pressed(ctrl(Key::O)) {
            self.on_open_airfoil();
        }
        if pressed(ctrl(Key::S)) && self.projects.file.is_some() {
            self.on_save_project();
        }
        if pressed(ctrl(Key::E)) && self.fit.is_some() {
            self.on_export_cad();
        }
        if pressed(ctrl(Key::R)) && self.fit.is_some() {
            self.on_report();
        }
        // Ctrl+Enter fits, also from a settings field: the field gives up
        // the focus, so its text is committed when the sidebar is drawn,
        // and the fit starts after that.
        if pressed(ctrl(Key::Enter)) && !self.fitting() {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.fit_requested = true;
        }
        if self.fitting() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.on_cancel();
        }
        // Undo and redo reach the settings also from a focused settings
        // field (the field keeps its own text undo otherwise).
        let in_settings =
            ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)).is_some_and(|r| self.sidebar_rect.contains(r.rect.center()));
        if (!typing || in_settings) && !self.fitting() {
            let (redo, undo) = (pressed(ctrl_shift(Key::Z)) || pressed(ctrl(Key::Y)), pressed(ctrl(Key::Z)));
            if redo || undo {
                widgets::forget_edits(ctx);
                if redo {
                    self.redo();
                } else {
                    self.undo();
                }
            }
        }
        if !typing && !self.fitting() {
            let pasted = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(text) => Some(text.clone()),
                    _ => None,
                })
            });
            // The browser hands the pasted text over with the event; the
            // desktop reads the clipboard (which may hold a file).
            #[cfg(target_arch = "wasm32")]
            if let Some(text) = pasted {
                self.paste_text(&text);
            }
            #[cfg(not(target_arch = "wasm32"))]
            if pasted.is_some() {
                self.on_paste();
            }
        }
    }

    /// What the browser brought since the last frame (crate::web).
    #[cfg(target_arch = "wasm32")]
    fn incoming(&mut self, item: crate::web::Incoming) {
        use crate::web::Incoming;
        match item {
            Incoming::File { name, bytes, path } => self.open_bytes(&name, &bytes, path.as_deref()),
            Incoming::Text(text) => self.paste_text(&text),
            Incoming::Saved { path, project } => {
                self.set_status(format!("Saved: {}", crate::web::name_of(&path)));
                if project {
                    self.project_saved(std::path::PathBuf::from(&path));
                }
            }
            Incoming::Status(text) => self.set_status(text),
            Incoming::Failed(text) => {
                // A save that did not end: nothing waits for it any more.
                self.saved_later = None;
                self.fail(text);
            }
            Incoming::Folder { target, path } => {
                if target {
                    self.batch_target = path;
                } else {
                    self.batch_source = path;
                }
            }
            Incoming::Batch { sources, existing } => self.start_batch_with(sources, existing),
        }
    }

    fn dropped_files(&mut self, ctx: &egui::Context) {
        let files: Vec<_> = ctx.input(|i| i.raw.dropped_files.clone());
        if self.fitting() {
            return;
        }
        let supported =
            |p: &std::path::Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).is_some_and(|e| e == "dat" || e == "asfproj");
        let Some(file) = files.into_iter().find(|f| supported(f.path())) else { return };
        // The browser reads the file later and hands it over (crate::web).
        #[cfg(target_arch = "wasm32")]
        crate::web::read_dropped(file);
        #[cfg(not(target_arch = "wasm32"))]
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.open_path(&file.path().to_path_buf());
        }
    }

    fn menu_bar(&mut self, ui: &mut Ui) {
        let fitting = self.fitting();
        let has_fit = self.fit.is_some() && !fitting;
        // Bar items with 10 px beside and 4 px above their text, 6 px apart
        // and from the edge; menu items 5 px above and about 22 px beside
        // (Python: 20 left, 24 right).
        let bar = egui::style::StyleModifier::new(|style| {
            egui::containers::menu::menu_style(style);
            style.spacing.button_padding = egui::vec2(10.0, 4.0);
            style.spacing.item_spacing.x = size::GAP;
        });
        // Menus on the field grey, 4 px above and below their items.
        let field = self.palette.field;
        let items = egui::style::StyleModifier::new(move |style| {
            egui::containers::menu::menu_style(style);
            style.spacing.button_padding = egui::vec2(22.0, 5.0);
            style.spacing.item_spacing.y = 0.0;
            style.spacing.menu_margin = egui::Margin::symmetric(0, 4);
            style.visuals.window_fill = field;
            style.visuals.menu_corner_radius = egui::CornerRadius::ZERO;
        });
        let p = self.palette.clone();
        let mut titles = Vec::new();
        egui::MenuBar::new().style(bar).config(egui::containers::menu::MenuConfig::new().style(items)).ui(ui, |ui| {
            ui.add_space(size::GAP);
            titles.push(bar_menu(ui, "&File", |ui| {
                let has_project = self.projects.file.is_some();
                let entries = [
                    ("&New NACA airfoil...", browsers_own("Ctrl+N")),
                    ("&Open airfoil...", "Ctrl+O"),
                    ("Open &recent", ""),
                    ("Save fitted airfoil (.dat)...", ""),
                    ("Save spline (.spline.dat)...", ""),
                    ("Export CAD (STEP, IGES, DXF)...", "Ctrl+E"),
                    ("Ne&w project", browsers_own("Ctrl+Shift+N")),
                    ("Open &project...", "Ctrl+Shift+O"),
                    ("&Save project", "Ctrl+S"),
                    ("Save project &as...", ""),
                    ("&Batch convert...", ""),
                    ("E&xit", "Alt+F4"),
                ];
                let m = MenuLayout::of(ui, &entries, false);
                if m.item(ui, &p, entries[0], !fitting, None) {
                    self.on_new_naca();
                }
                if m.item(ui, &p, entries[1], !fitting, None) {
                    self.on_open_airfoil();
                }
                ui.add_enabled_ui(!fitting && keeps_files(), |ui| {
                    ui.spacing_mut().button_padding.x = m.text_x;
                    let id = ui.next_auto_id();
                    if self.open_submenu == Some(id) {
                        // Chosen by its access key: as if Enter were pressed on it.
                        self.open_submenu = None;
                        ui.memory_mut(|m| m.request_focus(id));
                        ui.input_mut(|i| {
                            i.events.push(egui::Event::Key {
                                key: Key::Enter,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: Modifiers::NONE,
                            })
                        });
                    }
                    let text = access_key(entries[2].0).0;
                    let (button, _) =
                        egui::containers::menu::SubMenuButton::from_button(egui::Button::new(text)).ui(ui, |ui| self.recent_menu(ui));
                    underline_button(ui, &button, entries[2].0, false);
                    submenu_arrow(ui, &p, button.rect);
                    if ui.is_enabled() && access_key_pressed(ui, entries[2].0) {
                        self.open_submenu = Some(button.id);
                        ui.ctx().request_repaint();
                    }
                });
                menu_separator(ui);
                if m.item(ui, &p, entries[3], has_fit, None) {
                    self.on_save_airfoil();
                }
                if m.item(ui, &p, entries[4], has_fit, None) {
                    self.on_save_spline();
                }
                if m.item(ui, &p, entries[5], has_fit, None) {
                    self.on_export_cad();
                }
                menu_separator(ui);
                if m.item(ui, &p, entries[6], !fitting && has_project, None) {
                    self.on_new_project();
                }
                if m.item(ui, &p, entries[7], !fitting, None) {
                    self.on_open_project();
                }
                if m.item(ui, &p, entries[8], has_project, None) {
                    self.on_save_project();
                }
                if m.item(ui, &p, entries[9], has_project, None) {
                    self.on_save_project_as();
                }
                menu_separator(ui);
                if m.item(ui, &p, entries[10], !fitting && keeps_files(), None) {
                    self.dialog = Some(Dialog::batch());
                }
                menu_separator(ui);
                if m.item(ui, &p, entries[11], !WEB, None) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }));
            titles.push(bar_menu(ui, "&Edit", |ui| {
                let entries = [
                    ("&Undo", "Ctrl+Z"),
                    ("&Redo", "Ctrl+Y"),
                    ("Restore &deleted runs", ""),
                    ("&Paste airfoil", "Ctrl+V"),
                    ("Re&move airfoil from project", ""),
                ];
                let m = MenuLayout::of(ui, &entries, false);
                if m.item(ui, &p, entries[0], !fitting && self.history.can_undo(), None) {
                    self.undo();
                }
                if m.item(ui, &p, entries[1], !fitting && self.history.can_redo(), None) {
                    self.redo();
                }
                if m.item(ui, &p, entries[2], !fitting && !self.projects.deleted.is_empty(), None) {
                    self.restore_deleted_runs();
                }
                menu_separator(ui);
                if m.item(ui, &p, entries[3], !fitting, None) {
                    self.on_paste();
                }
                if m.item(ui, &p, entries[4], !fitting && self.projects.current.is_some(), None) {
                    self.confirm_remove_airfoil();
                }
            }));
            titles.push(bar_menu(ui, "&View", |ui| {
                let entries = [
                    ("&Fit report", "Ctrl+R"),
                    ("Project &explorer", "Ctrl+Shift+E"),
                    ("&Sidebar", "Ctrl+B"),
                    ("&Theme...", ""),
                    ("&Scrolling and zooming...", ""),
                ];
                let m = MenuLayout::of(ui, &entries, true);
                if m.item(ui, &p, entries[0], has_fit, None) {
                    self.on_report();
                }
                menu_separator(ui);
                if m.item(ui, &p, entries[1], true, Some(self.explorer_visible)) {
                    self.set_explorer_visible(!self.explorer_visible);
                }
                if m.item(ui, &p, entries[2], true, Some(self.sidebar_visible)) {
                    self.set_sidebar_visible(!self.sidebar_visible);
                }
                menu_separator(ui);
                if m.item(ui, &p, entries[3], true, None) {
                    self.dialog = Some(Dialog::theme(self));
                }
                if m.item(ui, &p, entries[4], true, None) {
                    self.dialog = Some(Dialog::motion(self));
                }
            }));
            titles.push(bar_menu(ui, "&Help", |ui| {
                // The browser's page is the latest release: nothing to check.
                let all = [("&About", ""), ("Check for &updates", ""), ("Check when the app &starts", "")];
                let entries = &all[..if WEB { 1 } else { all.len() }];
                let m = MenuLayout::of(ui, entries, !WEB);
                if m.item(ui, &p, entries[0], true, None) {
                    self.set_status(format!("{} {}", spline_fitter::APP_NAME, spline_fitter::VERSION));
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    menu_separator(ui);
                    if m.item(ui, &p, entries[1], true, None) {
                        self.check_for_updates(ui.ctx());
                    }
                    if m.item(ui, &p, entries[2], true, Some(self.updates.on_start)) {
                        self.set_update_check(!self.updates.on_start);
                    }
                }
            }));
            // The right end of the bar: the version of this copy, always
            // there and quiet (the third text grey); a click on it checks
            // for a newer release. A newer release that is known is
            // offered left of it.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(size::GAP);
                let this = format!("v{}", spline_fitter::VERSION);
                let name = format!("{} {}", spline_fitter::APP_NAME, spline_fitter::VERSION);
                // In the browser the page is the release: nothing to check.
                #[cfg(target_arch = "wasm32")]
                ui.label(RichText::new(this).color(p.text_3)).on_hover_text(name);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let latest = self.updates.latest.as_ref().map(|release| release.version.clone());
                    let tip = match &latest {
                        Some(version) => format!("{name}. {version} is available. Click to check again."),
                        None => format!("{name}. Click to check for a newer release."),
                    };
                    let mut shown = self.updates.shown;
                    let button = ui.add(egui::Button::new(RichText::new(this).color(if shown { p.text } else { p.text_3 })).selected(shown));
                    if button.clicked() {
                        // A click asks; a click while the answer shows puts it away.
                        match shown {
                            true => self.updates.shown = false,
                            false => self.check_for_updates(ui.ctx()),
                        }
                        shown = self.updates.shown;
                    }
                    // The answer is said here, under what was clicked (and
                    // for Help > Check for updates too): a box that stays
                    // until a click elsewhere or Escape.
                    let (answer, failed) = self.update_answer();
                    egui::Popup::from_response(&button)
                        .id(egui::Id::unique("update_answer"))
                        .open_bool(&mut shown)
                        .align(egui::RectAlign::BOTTOM_END)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            ui.set_max_width(size::ANSWER_WIDTH);
                            ui.label(RichText::new(name.as_str()).color(p.text));
                            ui.label(RichText::new(answer).color(if failed { p.warn } else { p.text_2 }));
                        });
                    self.updates.shown = shown;
                    if !shown {
                        button.on_hover_text(tip);
                    }
                    if let Some(version) = latest {
                        let tip = format!("{} {version} is available: see what changed and download it.", spline_fitter::APP_NAME);
                        if ui.button(format!("Update to {version}")).on_hover_text(tip).clicked() {
                            self.open_update();
                        }
                    }
                }
            });
        });
        // Alt and a menu's access key opens the menu.
        for (title, button) in titles {
            let pressed = access_key_code(title).is_some_and(|key| ui.input_mut(|i| i.consume_key(Modifiers::ALT, key)));
            if pressed {
                egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&button));
                ui.ctx().request_repaint();
            }
        }
    }

    fn recent_menu(&mut self, ui: &mut Ui) {
        let files = self.store.recent_files();
        if files.is_empty() {
            ui.add_enabled(false, egui::Button::new("No recent files"));
            return;
        }
        for (i, file) in files.iter().enumerate() {
            let name = std::path::Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            // The first nine are numbered, the number their access key.
            let name = name.replace('&', "&&");
            let text = if i < 9 { format!("&{} {name}", i + 1) } else { name };
            let button = ui.button(access_key(&text).0).on_hover_text(crate::store::shown_path(file));
            underline_button(ui, &button, &text, false);
            if button.clicked() || access_key_pressed(ui, &text) {
                ui.close();
                self.open_path(std::path::Path::new(file));
            }
        }
        menu_separator(ui);
        if ui.button("Clear recent files").clicked() {
            self.store.set_recent_files(&[]);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let p = &self.palette;
        let margin = egui::Margin { left: 8, right: 8, top: 2, bottom: 3 };
        egui::Panel::bottom("status").frame(egui::Frame::new().fill(p.window).inner_margin(margin)).show(ui, |ui| {
            let color = if self.status_failed { p.error } else { p.text_2 };
            ui.label(RichText::new(&self.status).color(color));
            // The size grip in the window's corner (none when maximized).
            if !ui.input(|i| i.viewport().maximized.unwrap_or(false)) {
                let corner = ui.max_rect().right_bottom() + egui::vec2(margin.right as f32, margin.bottom as f32);
                widgets::size_grip(ui, p, corner);
            }
        });
    }

    fn title(&self) -> String {
        match &self.projects.file {
            None => spline_fitter::APP_NAME.to_string(),
            Some(_) => format!("{}{} - {}", self.projects.name(), if self.projects.modified { "*" } else { "" }, spline_fitter::APP_NAME),
        }
    }

    fn central(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let frame = egui::Frame::new().fill(p.window).inner_margin(egui::Margin::same(8));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            // Toolbar, main plot and the bottom plots a gap apart; the plots
            // share the height 3 : 2.
            ui.spacing_mut().item_spacing = egui::vec2(size::GAP, size::GAP);
            self.plot_toolbar(ui);
            let total = ui.available_height();
            let main_height = (total - size::GAP) * 0.6;
            // The tolerance line follows the sidebar: shown as soon as the
            // goal is a largest deviation, drawn from the data, not the fit.
            let s = &self.settings;
            let goal = s.tolerance_mode() && s.tolerance_metric == spline_fitter::models::ToleranceMetric::MaxDeviation;
            self.main_plot.set_tolerance(Some(s.tolerance).filter(|t| goal && t.is_finite() && *t > 0.0));
            ui.allocate_ui(egui::vec2(ui.available_width(), main_height), |ui| self.main_plot.show(ui, &p, self.zoom_ms));
            let rest = ui.available_height();
            let wide = ui.available_width() >= 2.0 * 440.0 + size::GROUP;
            // The bottom plots are a group's space apart.
            let between = size::GROUP - size::GAP;
            if wide {
                let half = (ui.available_width() - size::GROUP) / 2.0;
                ui.horizontal(|ui| {
                    ui.allocate_ui(egui::vec2(half, rest), |ui| self.loss_block(ui));
                    ui.add_space(between);
                    ui.allocate_ui(egui::vec2(half, rest), |ui| self.comparison_block(ui));
                });
            } else {
                let half = (rest - size::GROUP) / 2.0;
                ui.allocate_ui(egui::vec2(ui.available_width(), half), |ui| self.loss_block(ui));
                ui.add_space(between);
                ui.allocate_ui(egui::vec2(ui.available_width(), half), |ui| self.comparison_block(ui));
            }
        });
    }

    fn plot_toolbar(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        // The live preview setting at the right of the display toggles, or
        // under them when the plot is too narrow for both.
        let font = egui::FontId::proportional(crate::theme::typeface::BASE);
        let live_width = crate::fonts::layout_width(ui, "Live preview", &font, false) + size::GAP + widgets::combo_width(ui, &LiveMode::LABELS);
        let mut wraps = false;
        // The toggles in the order of what they show: the curve and what
        // makes it, then what is measured on it. As many to a row as fit.
        let mut rows: Vec<Vec<PlotToggle>> = vec![vec![]];
        let mut used = 0.0;
        for toggle in PlotToggle::ALL {
            let width = toggle.width(ui);
            if used > 0.0 && used + size::GAP + width > ui.available_width() {
                rows.push(vec![]);
                used = 0.0;
            }
            used += if used > 0.0 { size::GAP } else { 0.0 } + width;
            rows.last_mut().unwrap().push(toggle);
        }
        let last = rows.len() - 1;
        for (i, row) in rows.into_iter().enumerate() {
            if i > 0 {
                ui.add_space(size::GAP - ui.spacing().item_spacing.y);
            }
            ui.horizontal(|ui| {
                for toggle in row {
                    self.plot_toggle(ui, &p, toggle);
                }
                if i == last {
                    wraps = ui.available_width() < live_width + size::GAP;
                    if !wraps {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.live_preview(ui, &p, true));
                    }
                }
            });
        }
        if wraps {
            ui.add_space(size::GAP - ui.spacing().item_spacing.y);
            ui.horizontal(|ui| self.live_preview(ui, &p, false));
        }
    }

    /// One of the plot's display toggles.
    fn plot_toggle(&mut self, ui: &mut Ui, p: &crate::theme::Palette, toggle: PlotToggle) {
        let plot = &mut self.main_plot;
        match toggle {
            PlotToggle::Curve => crate::dialogs::curve_toggle(self, ui),
            PlotToggle::Polygon => {
                let tip = "Display the control points of every section\nand the lines joining them.";
                if widgets::toggle_button(ui, p, toggle.text(), plot.show_polygon, tip).clicked() {
                    plot.show_polygon = !plot.show_polygon;
                }
            }
            PlotToggle::Knots => {
                if widgets::toggle_button(ui, p, toggle.text(), plot.show_knots, "Mark the curve points at the knots of every section.").clicked() {
                    plot.show_knots = !plot.show_knots;
                    plot.refresh_knots();
                }
            }
            PlotToggle::Comb => crate::dialogs::comb_toggle(self, ui),
            PlotToggle::Extrema => {
                let tip = "Mark the curvature extrema the fit report counts (dots)\nand the inflections, where the curvature changes sign (rings).";
                if widgets::toggle_button(ui, p, toggle.text(), plot.show_extrema, tip).clicked() {
                    plot.show_extrema = !plot.show_extrema;
                    plot.refresh_extrema();
                }
            }
            PlotToggle::Deviation => crate::dialogs::deviation_toggle(self, ui),
        }
    }

    /// The Live preview label and combo (`reversed` in a right-to-left row).
    fn live_preview(&mut self, ui: &mut Ui, p: &crate::theme::Palette, reversed: bool) {
        let label = |ui: &mut Ui| widgets::toolbar_label(ui, p, "Live preview");
        if !reversed {
            label(ui);
        }
        let mut mode = self.live_mode as usize;
        let tip = "How often the plots update while fitting.\nMinimal: only at the end. Moderate: once a second.\nDetailed: every iteration (slower).";
        if widgets::combo(ui, p, "live_mode", &mut mode, &LiveMode::LABELS, 0.0, tip) {
            self.live_mode = LiveMode::ALL[mode];
            if let Some(live) = self.running.as_ref().map(|r| r.live()) {
                live.set_mode(self.live_mode);
            }
        }
        if reversed {
            label(ui);
        }
    }
}

/// The display toggles above the main plot.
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

    fn text(self) -> &'static str {
        match self {
            PlotToggle::Curve => crate::dialogs::CURVE_TOGGLE,
            PlotToggle::Polygon => "Control polygon",
            PlotToggle::Knots => "Knots",
            PlotToggle::Comb => crate::dialogs::COMB_TOGGLE,
            PlotToggle::Extrema => "Curvature points",
            PlotToggle::Deviation => crate::dialogs::DEVIATION_TOGGLE,
        }
    }

    /// With a drop-down of settings beside it.
    fn has_settings(self) -> bool {
        matches!(self, PlotToggle::Curve | PlotToggle::Comb | PlotToggle::Deviation)
    }

    fn width(self, ui: &Ui) -> f32 {
        widgets::tool_button_width(ui, self.text()) + if self.has_settings() { size::ARROW_BUTTON_WIDTH } else { 0.0 }
    }
}

/// The plot and view choices kept between sessions: the plot toggles and
/// their settings, the live preview, the convergence axes and the runs
/// plot's columns.
#[derive(Debug, Clone, PartialEq)]
struct Display {
    curve: bool,
    curve_density: usize,
    polygon: bool,
    knots: bool,
    extrema: bool,
    comb: bool,
    comb_quantity: usize,
    comb_height: f64,
    comb_density: usize,
    deviation: bool,
    deviation_scale: f64,
    live: usize,
    loss_x: usize,
    loss_log: usize,
    runs_x: &'static str,
    runs_y: &'static str,
}

/// The columns of a menu as Qt lays them out: the text 20 px in (and a
/// check column more when an item can be checked), the shortcuts in a
/// column of their own at the right, 24 px from the edge.
struct MenuLayout {
    text_x: f32,
    shortcut_x: f32,
    width: f32,
}

impl MenuLayout {
    const PAD_LEFT: f32 = 20.0;
    const PAD_RIGHT: f32 = 24.0;
    /// The check column moves the text 14 px and widens the menu 18 px.
    const CHECK_COLUMN: f32 = 14.0;
    const CHECK_WIDTH: f32 = 18.0;
    /// An entry with a shortcut is this much wider (Qt's tab).
    const TAB: f32 = 12.0;
    const ROW: f32 = 26.0;

    /// Qt's rule: the widest entry (its text, padding, and the tab when it
    /// has a shortcut) and the widest shortcut.
    fn of(ui: &Ui, entries: &[(&str, &str)], checkable: bool) -> Self {
        let font = egui::FontId::proportional(typeface::BASE);
        let width = |t: &str| crate::fonts::layout_width(ui, &access_key(t).0, &font, false);
        let check = if checkable { Self::CHECK_WIDTH } else { 0.0 };
        let entry = entries
            .iter()
            .map(|(t, s)| Self::PAD_LEFT + width(t) + Self::PAD_RIGHT + check + if s.is_empty() { 0.0 } else { Self::TAB })
            .fold(0.0, f32::max);
        let shortcut = entries.iter().map(|(_, s)| width(s)).fold(0.0, f32::max);
        let width = entry + shortcut;
        let text_x = Self::PAD_LEFT + if checkable { Self::CHECK_COLUMN } else { 0.0 };
        MenuLayout { text_x, shortcut_x: width - Self::PAD_RIGHT - shortcut, width }
    }

    /// An item (checked or not when `check` is given); true when clicked,
    /// which closes the menu.
    fn item(&self, ui: &mut Ui, p: &crate::theme::Palette, (text, shortcut): (&str, &str), enabled: bool, check: Option<bool>) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(self.width, Self::ROW), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
        if enabled && response.hovered() {
            ui.painter().rect_filled(rect, 0.0, p.select);
        }
        let color = if enabled { p.text } else { p.text_3 };
        let font = egui::FontId::proportional(typeface::BASE);
        if check == Some(true) {
            crate::theme::Glyph::MenuCheck.paint(ui.painter(), egui::pos2(rect.left() + 7.0, rect.center().y + 0.5), 12.0, color);
        }
        paint_access_text(ui, egui::pos2(rect.left() + self.text_x, rect.center().y), text, color);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, access_key(text).0));
        if !shortcut.is_empty() {
            ui.painter().text(egui::pos2(rect.left() + self.shortcut_x, rect.center().y), egui::Align2::LEFT_CENTER, shortcut, font, color);
        }
        let clicked = enabled && (response.clicked() || access_key_pressed(ui, text));
        if clicked {
            ui.close();
        }
        clicked
    }
}

/// A menu text with its access key marked by `&` ("E&xit"; "&&" is an
/// ampersand): the text without the marks, and the access key with its
/// index among the text's characters.
fn access_key(text: &str) -> (String, Option<(usize, char)>) {
    let mut plain = String::new();
    let mut key = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            plain.push(c);
            continue;
        }
        match chars.next() {
            Some('&') => plain.push('&'),
            Some(k) => {
                key = key.or(Some((plain.chars().count(), k)));
                plain.push(k);
            }
            None => {}
        }
    }
    (plain, key)
}

/// The key that presses an entry's access key.
fn access_key_code(text: &str) -> Option<Key> {
    access_key(text).1.and_then(|(_, c)| Key::from_name(&c.to_uppercase().to_string()))
}

/// Underlines the access key of a menu text laid out from `left_center`,
/// 1 px below the baseline as Qt draws it (always, in this window's style).
fn underline_access_key(ui: &Ui, left_center: egui::Pos2, text: &str, color: egui::Color32) {
    let (plain, Some((index, _))) = access_key(text) else { return };
    let galley = ui.painter().layout_no_wrap(plain, egui::FontId::proportional(typeface::BASE), color);
    let Some(row) = galley.rows.first() else { return };
    let Some(glyph) = row.glyphs.get(index) else { return };
    let top = left_center.y - galley.size().y / 2.0;
    let baseline = (top + row.pos.y + glyph.pos.y).round();
    let left = (left_center.x + row.pos.x + glyph.pos.x).round();
    let line = egui::Rect::from_min_size(egui::pos2(left, baseline + 1.0), egui::vec2(glyph.advance_width.round(), 1.0));
    ui.painter().rect_filled(line, 0.0, color);
}

/// Paints a menu text from `left_center`, its access key underlined.
fn paint_access_text(ui: &Ui, left_center: egui::Pos2, text: &str, color: egui::Color32) {
    let font = egui::FontId::proportional(typeface::BASE);
    ui.painter().text(left_center, egui::Align2::LEFT_CENTER, access_key(text).0, font, color);
    underline_access_key(ui, left_center, text, color);
}

/// A menu button (or submenu or entry button) showing `text` without its
/// marks: the access key's underline goes on top, the label to assistive
/// technology.
fn underline_button(ui: &Ui, response: &egui::Response, text: &str, centered: bool) {
    let plain = access_key(text).0;
    let color = if ui.is_enabled() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    let width = ui.painter().layout_no_wrap(plain.clone(), egui::FontId::proportional(typeface::BASE), color).size().x;
    let rect = response.rect;
    let left = if centered { rect.center().x - width / 2.0 } else { rect.left() + ui.spacing().button_padding.x };
    underline_access_key(ui, egui::pos2(left, rect.center().y), text, color);
}

/// Whether the access key of an entry of the open menu was pressed (alone
/// or with Alt); the key press is used up.
fn access_key_pressed(ui: &Ui, text: &str) -> bool {
    let Some(key) = access_key_code(text) else { return false };
    ui.input_mut(|i| i.consume_key(Modifiers::NONE, key) || i.consume_key(Modifiers::ALT, key))
}

/// A menu of the menu bar: its title (the access key marked) as wide as Qt
/// makes it; the title and the title's response.
fn bar_menu<'t>(ui: &mut Ui, title: &'t str, content: impl FnOnce(&mut Ui)) -> (&'t str, egui::Response) {
    let font = egui::FontId::proportional(typeface::BASE);
    let plain = access_key(title).0;
    let width = crate::fonts::layout_width(ui, &plain, &font, false) + 2.0 * ui.spacing().button_padding.x;
    let button = egui::Button::new(plain).min_size(egui::vec2(width, 0.0));
    let (response, _) = egui::containers::menu::MenuButton::from_button(button).ui(ui, content);
    underline_button(ui, &response, title, true);
    (title, response)
}

/// The arrow of a submenu entry: a small triangle near the menu's edge.
fn submenu_arrow(ui: &Ui, p: &crate::theme::Palette, rect: egui::Rect) {
    let color = if ui.is_enabled() { p.text_2 } else { p.text_3 };
    let tip = egui::pos2(rect.right() - 5.5, rect.center().y);
    let points = vec![tip + egui::vec2(-4.5, -4.5), tip + egui::vec2(-4.5, 4.5), tip];
    ui.painter().add(egui::Shape::convex_polygon(points, color, egui::Stroke::NONE));
}

/// A menu separator: a 1 px rule across the menu, 4 px above and below.
fn menu_separator(ui: &mut Ui) {
    ui.add(egui::Separator::default().spacing(9.0).grow(0.0));
}

impl eframe::App for App {
    /// The browser's wheel events as the desktop's, before anything reads them.
    /// The app itself, for the page's code that reaches it between frames
    /// (crate::web::follow_job_while_hidden).
    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }

    #[cfg(target_arch = "wasm32")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        widgets::wheel_as_desktop(&mut raw_input.events);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Behind a dialog (a window of its own) the main window takes no input.
        if self.modal_open() && !ctx.embed_viewports() {
            ctx.input_mut(|i| {
                i.pointer = Default::default();
                i.events.clear();
                i.keys_down.clear();
                i.smooth_scroll_delta = egui::Vec2::ZERO;
            });
        }
        self.apply_theme(&ctx);
        self.tick_job(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.tick_updates();
        // A dialog is modal: the window behind it takes no shortcut and no
        // dropped file. (Where the dialog is a window of its own the main
        // window has no input at all, above; inside the main window, as in
        // the browser, its keys and drops would still arrive here: Ctrl+Enter
        // would fit behind a project being opened, a file dropped behind
        // "Remove airfoil?" would be the one removed.)
        if !self.modal_open() {
            self.shortcuts(&ctx);
            self.dropped_files(&ctx);
        }
        #[cfg(target_arch = "wasm32")]
        for item in crate::web::take() {
            self.incoming(item);
        }
        let title = self.title();
        if self.title_set.as_ref() != Some(&title) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title_set = Some(title);
        }

        let p = self.palette.clone();
        let menu = egui::Panel::top("menu").exact_size(size::MENU_BAR_HEIGHT).frame(egui::Frame::new().fill(p.window)).show(ui, |ui| {
            ui.spacing_mut().interact_size.y = size::MENU_BAR_HEIGHT - 1.0;
            self.menu_bar(ui)
        });
        let r = menu.response.rect;
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        self.status_bar(ui);
        if self.sidebar_visible {
            self.sidebar(ui);
        } else {
            self.sidebar_rail(ui);
        }
        if self.explorer_visible {
            self.explorer_panel(ui);
        } else {
            self.explorer_rail(ui);
        }
        self.central(ui);
        self.show_dialogs(&ctx);

        self.settle_settings();
        self.save_settings();
        self.save_display();
        if std::mem::take(&mut self.fit_requested) {
            self.on_fit();
        }
        let now = Instant::now();
        let current = self.settings.values();
        self.history.tick(now, &current);
        if let Some(left) = self.history.time_left(now) {
            ctx.request_repaint_after(left);
        }
        if self.fitting() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::set_unsaved((self.projects.file.is_some() && self.projects.modified) || self.fitting());
        if std::mem::take(&mut self.close_now) {
            if let Some(r) = &self.running {
                r.cancel();
            }
            self.projects.modified = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if ctx.input(|i| i.viewport().close_requested()) && !self.confirm_close() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }
}
