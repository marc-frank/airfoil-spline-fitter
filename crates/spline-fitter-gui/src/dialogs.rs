//! Dialogs (Logbook section 7.7), the Preferences and Keyboard shortcuts
//! windows, and the legend strip's toggles with their popovers.
//!
//! Every dialog is built from one kit. On the desktop a dialog is a window
//! of its own, centred on the main window, which lays the scrim over itself
//! while a modal one is open; its title is in the system's title bar. In
//! the browser (and under test, where there is one window) it is an
//! `egui::Modal` over the scrim, with its title as its first line. Placed
//! as it opens, it keeps its top and grows downward. The body is a
//! sentence, a form with labels 112 wide, and the buttons at the right,
//! the default first in Windows order. Enter presses the default, Esc
//! closes, and the first control takes the focus; Preferences and Keyboard
//! shortcuts, which leave the main window live, take Enter and Esc only
//! while they have the keys.

use std::collections::HashSet;
use std::time::Duration;
use web_time::Instant;

use eframe::egui::{self, Align, Layout, RichText, Ui};
use spline_fitter::formatting::{format_count, format_count_with, number};
use spline_fitter::io::{Finding, LoadFrame, ParsedAirfoil};
use spline_fitter::Vec2;

use crate::app::{App, DEFAULT_SCROLL_MS, DEFAULT_ZOOM_MS};
use crate::overlays::QUANTITIES;
use crate::plots::View;
use crate::store::Store;
use crate::theme::{size, typeface, Glyph, Palette, ThemeMode};
use crate::widgets::{self, form_row, muted, Field, IntOptions};

/// Motion durations: steps of 25, 0 shown as Off.
const MILLISECONDS: IntOptions = IntOptions { suffix: " milliseconds", zero: Some("Off"), step: 25 };

/// CAD formats: the segment's name, the file dialog's filter (the format
/// in full, then its files) and the suffix.
pub const CAD_FORMATS: [(&str, &str, &str); 3] = [("STEP", "STEP AP214 (*.step)", ".step"), ("IGES", "IGES 5.3 (*.igs)", ".igs"), ("DXF", "DXF R2000 (*.dxf)", ".dxf")];
const CAD_UNITS: [&str; 3] = ["mm", "m", "inch"];

/// The Export CAD choices.
#[derive(Debug, Clone, PartialEq)]
pub struct CadChoice {
    pub format: usize,
    pub units: &'static str,
    pub scale: f64,
    pub merge: bool,
    pub close_te: bool,
}

/// A question before an action: the accept button does it (after saving
/// the project, for `save_first`), `other` does it without saving (or does
/// `otherwise`), Cancel or closing leaves things as they are with the
/// status `cancelled`. Buttons that delete or overwrite what cannot be had
/// back otherwise are destructive, and name their object ("Delete 3
/// runs", "Replace library.asfproj").
pub struct Confirm {
    pub title: String,
    pub message: String,
    pub accept: String,
    /// The accept button is destructive.
    pub destructive: bool,
    pub other: Option<String>,
    /// The other button is destructive (Don't save).
    pub other_destructive: bool,
    /// What the other button does where that is not the action without
    /// saving: Save as..., before a file of an older format is converted.
    pub otherwise: Option<Box<dyn FnOnce(&mut App)>>,
    pub save_first: bool,
    /// Enter answers with the accept button; else with Cancel (replacing
    /// a file, as Qt's question defaulted to No).
    pub default_accept: bool,
    pub cancelled: String,
    pub then: Box<dyn FnOnce(&mut App)>,
}

/// A name for a button: the name itself while it is short, else its noun
/// ("Save project" for "Save airfoil_library_2026.asfproj"), which the
/// sentence above names in full (Logbook section 7.7, the detail of 1.3).
pub fn button_object<'a>(name: &'a str, noun: &'a str) -> &'a str {
    const LONGEST: usize = 16;
    if name.chars().count() <= LONGEST {
        name
    } else {
        noun
    }
}

/// The load window: an airfoil that was read, before it loads (every
/// file opened, dropped or pasted). Two check boxes say where it is placed
/// (Normalize, Align; remembered, off at first), and a preview shows the
/// points where they load. Where the reader found mistakes it lists them,
/// a check box per mistake choosing which corrections to make (all by
/// default), and the preview rings the points they remove: Load corrected
/// loads the airfoil with them, Load as read with none. Without mistakes
/// Load loads it. Cancel leaves the window as it was.
pub struct ReadReport {
    /// The file (or "The pasted airfoil") that was read.
    pub source: String,
    pub parsed: ParsedAirfoil,
    /// One per finding: make its correction.
    pub accept: Vec<bool>,
    /// Where the airfoil is placed as it loads.
    pub frame: LoadFrame,
    /// The finding the preview is zoomed to.
    pub selected: Option<usize>,
    pub view: View,
    /// What `App::set_airfoil` takes besides.
    pub filename: String,
    pub name: String,
    pub path: String,
    pub verb: String,
    /// The check boxes of the last frame: Enter on one loads, as anywhere
    /// else in the window, instead of toggling it (Space toggles).
    checks: Vec<egui::Id>,
    /// Every point read, where it goes with the corrections and the frame
    /// chosen ([`ParsedAirfoil::placement`]), and the points that load:
    /// worked out again when either changes.
    placed: PlacedPoints,
}

/// The points of a [`ReadReport`] where they go, and what they are of.
#[derive(Default)]
struct PlacedPoints {
    of: Option<(Vec<bool>, LoadFrame)>,
    /// Every point read, placed; the findings' indices point into it.
    points: Vec<Vec2>,
    /// The points that load.
    loads: Vec<Vec2>,
}

impl ReadReport {
    pub fn new(parsed: ParsedAirfoil, source: &str, filename: &str, name: &str, path: &str, verb: &str) -> Self {
        let mut report = ReadReport {
            source: source.to_string(),
            accept: vec![true; parsed.cleanup.findings.len()],
            parsed,
            frame: LoadFrame::default(),
            selected: None,
            view: View::default(),
            filename: filename.to_string(),
            name: name.to_string(),
            path: path.to_string(),
            verb: verb.to_string(),
            checks: Vec::new(),
            placed: PlacedPoints::default(),
        };
        report.place();
        report
    }

    /// The same, placing the airfoil in `frame`.
    pub fn in_frame(mut self, frame: LoadFrame) -> Self {
        self.frame = frame;
        self.place();
        self
    }

    pub fn findings(&self) -> &[Finding] {
        &self.parsed.cleanup.findings
    }

    /// Whether the reader found mistakes: the window lists them.
    pub fn has_mistakes(&self) -> bool {
        !self.findings().is_empty()
    }

    /// The window's title.
    pub fn title(&self) -> &'static str {
        if self.has_mistakes() {
            "Mistakes in the airfoil file"
        } else if self.verb == "Pasted" {
            "Paste airfoil"
        } else {
            "Open airfoil"
        }
    }

    /// Every point read, where it goes as the airfoil loads now.
    pub fn placed_points(&self) -> &[Vec2] {
        &self.placed.points
    }

    /// The points that load now.
    pub fn loads(&self) -> &[Vec2] {
        &self.placed.loads
    }

    /// Places the points again where the corrections or the frame chosen
    /// changed. Where that moves them, the preview follows: zoomed to the
    /// mistake it shows, else the whole airfoil.
    fn place(&mut self) {
        let of = (self.accept.clone(), self.frame);
        if self.placed.of.as_ref() == Some(&of) {
            return;
        }
        let placement = self.parsed.placement(&self.accept, self.frame);
        let points: Vec<Vec2> = self.parsed.read_points.iter().map(|&q| placement.apply(q)).collect();
        let moved = self.placed.of.is_some() && points != self.placed.points;
        self.placed = PlacedPoints { loads: self.parsed.with_corrections(&self.accept, self.frame).0, points, of: Some(of) };
        if moved {
            match self.selected {
                Some(i) => self.zoom_to(i),
                None => self.view.follow = true,
            }
        }
    }

    /// Zooms the preview to finding `i`: its points and the neighbours
    /// within a tenth of the airfoil, at least 2 % of the airfoil across;
    /// where no other point is that near, with the points beside it in the
    /// file; a tenth of that more on each side, so that a mistake at the
    /// edge of what is framed (a point that sticks out of the outline) stays
    /// clear of the frame and what stands on it. For the selected one, back
    /// to the whole airfoil. The points are where they load.
    pub fn toggle_selected(&mut self, i: usize) {
        self.place();
        self.selected = if self.selected == Some(i) { None } else { Some(i) };
        match self.selected {
            Some(i) => self.zoom_to(i),
            None => self.view.follow = true,
        }
    }

    fn zoom_to(&mut self, i: usize) {
        let points = &self.placed.points;
        let xy = |k: usize| [points[k].x, points[k].y];
        let Some(all) = crate::plots::bounds_of(points.iter().map(|q| [q.x, q.y])) else { return };
        let span = all.width().max(all.height());
        let f = &self.parsed.cleanup.findings[i];
        let own = crate::plots::bounds_of(f.removes.iter().map(|&k| xy(k))).expect("a finding removes points");
        let centre = own.center();
        let near = |k: usize| ((points[k].x - centre.x).hypot(points[k].y - centre.y)) <= 0.1 * span;
        let (first, last) = (f.removes[0], *f.removes.last().unwrap());
        let neighbours = (first.saturating_sub(3)..=(last + 3).min(points.len() - 1)).filter(|&k| near(k));
        let boxed = |with: &[usize]| {
            let b = crate::plots::bounds_of(f.removes.iter().chain(with).map(|&k| xy(k))).expect("not empty");
            let c = b.center();
            let (w, h) = (b.width().max(0.02 * span) / 2.0, b.height().max(0.02 * span) / 2.0);
            egui_plot::PlotBounds::from_min_max([c.x - w, c.y - h], [c.x + w, c.y + h])
        };
        let mut b = boxed(&neighbours.collect::<Vec<_>>());
        // A mistake far from every other point (a mistyped point inside the
        // airfoil) would show alone, with nothing to say where it belongs:
        // then with the points beside it in the file's order, the outline
        // it leaves and comes back to.
        let inside = |k: usize| points[k].x >= b.min()[0] && points[k].x <= b.max()[0] && points[k].y >= b.min()[1] && points[k].y <= b.max()[1];
        if !(0..points.len()).any(|k| !f.removes.contains(&k) && inside(k)) {
            let beside: Vec<usize> = first.checked_sub(1).into_iter().chain((last + 1 < points.len()).then_some(last + 1)).collect();
            b = boxed(&beside);
        }
        let pad = |lo: f64, hi: f64| (lo - 0.1 * (hi - lo), hi + 0.1 * (hi - lo));
        let ((x0, x1), (y0, y1)) = (pad(b.min()[0], b.max()[0]), pad(b.min()[1], b.max()[1]));
        self.view.fit(Some(egui_plot::PlotBounds::from_min_max([x0, y0], [x1, y1])));
        self.view.follow = false;
    }

    /// The status verb for the corrections chosen and the placing:
    /// "Loaded with all 2 corrections, normalized", "Pasted as read".
    fn verb(&self) -> String {
        let (made, all) = (self.accept.iter().filter(|a| **a).count(), self.accept.len());
        let corrections = match made {
            _ if all == 0 => String::new(),
            0 => " as read".to_string(),
            1 if all == 1 => " with its correction".to_string(),
            m if m == all => format!(" with all {all} corrections"),
            m => format!(" with {m} of {all} corrections"),
        };
        let placed = placed_words(self.frame);
        let comma = if corrections.is_empty() || placed.is_empty() { "" } else { "," };
        let space = if placed.is_empty() { "" } else { " " };
        format!("{}{corrections}{comma}{space}{placed}", self.verb)
    }
}

/// How an airfoil was placed as it loaded, for the status line:
/// "normalized", "aligned", "normalized and aligned", or nothing.
pub fn placed_words(frame: LoadFrame) -> &'static str {
    match (frame.normalize, frame.align) {
        (false, false) => "",
        (true, false) => "normalized",
        (false, true) => "aligned",
        (true, true) => "normalized and aligned",
    }
}

/// The load window's title for several files.
pub const LOAD_MANY: &str = "Open airfoils";

/// A file of several that could not be read at all: listed with why, and
/// not loaded.
pub struct Unread {
    /// The file's name.
    pub source: String,
    /// Why, a sentence that names the file.
    pub reason: String,
}

/// The load window for several files (opened together, a folder, a drop):
/// the list of the files at its left, then for the file selected in it what
/// the load window shows of one file, its preview and its mistakes with
/// their check boxes (each file keeps its own checks). Normalize and Align
/// place every file. Load loads every file that was read, Cancel none.
pub struct LoadMany {
    /// Every file, as listed: read, or why it could not be.
    pub files: Vec<Result<ReadReport, Unread>>,
    /// The file the window shows.
    pub selected: usize,
    /// Where every airfoil is placed as it loads.
    pub frame: LoadFrame,
    /// The height of the column right of the list, the tallest drawn yet:
    /// the list is as tall.
    column: f32,
    /// A row the keys moved the selection to: it takes the focus.
    focus_row: Option<usize>,
    /// How far the list is scrolled, as last drawn.
    offset: f32,
    /// The check boxes of the last frame: Enter on one loads.
    checks: Vec<egui::Id>,
}

impl LoadMany {
    /// The window for `files`, every one placed in `frame`.
    pub fn new(files: Vec<Result<ReadReport, Unread>>, frame: LoadFrame) -> Self {
        let files = files.into_iter().map(|f| f.map(|r| r.in_frame(frame))).collect();
        LoadMany { files, selected: 0, frame, column: 0.0, focus_row: None, offset: 0.0, checks: Vec::new() }
    }

    /// How many of the files were read: the airfoils Load loads.
    pub fn readable(&self) -> usize {
        self.files.iter().filter(|f| f.is_ok()).count()
    }

    /// Shows file `i` (in range), placed as every file is.
    pub fn select(&mut self, i: usize) {
        self.selected = i.min(self.files.len().saturating_sub(1));
        let frame = self.frame;
        if let Some(Ok(r)) = self.files.get_mut(self.selected) {
            if r.frame != frame {
                r.frame = frame;
                r.place();
            }
        }
    }

    /// The file shown, where it was read.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn report(&self) -> Option<&ReadReport> {
        self.files.get(self.selected).and_then(|f| f.as_ref().ok())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn report_mut(&mut self) -> Option<&mut ReadReport> {
        self.files.get_mut(self.selected).and_then(|f| f.as_mut().ok())
    }

    /// The window's Load button: "Load 3 airfoils".
    pub fn load_label(&self) -> String {
        format!("Load {}", format_count(self.readable(), "airfoil"))
    }
}

/// The check boxes that place an airfoil as it loads (the load window,
/// Batch convert): their text and tooltip.
pub const NORMALIZE: (&str, &str) = (
    "Normalize to unit chord",
    "Move the leading edge to (0, 0) and scale the chord to 1,\ndividing data in percent of the chord by 100 first.",
);
pub const ALIGN: (&str, &str) = ("Align the chord with the x axis", "Turn the outline about its leading edge until the chord is level.");

/// New NACA airfoil: the digits, the points a side, the trailing edge; the
/// decoded airfoil's outline, drawn once per digits and trailing edge.
pub struct Naca {
    pub code: String,
    pub per_side: usize,
    pub closed: bool,
    outline: Option<((String, bool), Vec<egui::Pos2>)>,
}

/// Batch convert: what its folders hold, listed once they are both chosen
/// (again when either changes), and the summary of the last settings.
#[derive(Default)]
pub struct BatchDialog {
    listing: Option<Listing>,
    /// The browser lists the folders in its own time: the folders it was
    /// asked to list.
    asked: Option<(String, String)>,
    /// The summary, and the settings (as the name they give a file) and
    /// listing it is of.
    summary: Option<(String, Summary)>,
}

/// The names in a batch's folders.
pub struct Listing {
    pub folders: (String, String),
    /// The airfoil files of the source folder, or the sentence that says
    /// why it could not be read.
    pub sources: Result<Vec<String>, String>,
    /// The names in the target folder, or the sentence that says why it
    /// could not be read.
    pub existing: Result<HashSet<String>, String>,
}

/// What a batch would do, by the batch's own naming and skip rules.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Summary {
    files: usize,
    skipped: usize,
}

impl BatchDialog {
    /// The names the browser listed for these folders.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn listed(&mut self, folders: (String, String), listing: Result<(Vec<String>, Vec<String>), String>) {
        if self.asked.as_ref() != Some(&folders) {
            return;
        }
        let (sources, existing) = match listing {
            Ok((sources, existing)) => {
                let mut sources: Vec<String> = sources.into_iter().filter(|n| spline_fitter::batch::is_airfoil_file(n)).collect();
                sources.sort();
                (Ok(sources), Ok(existing.into_iter().collect()))
            }
            Err(e) => {
                let e = unreadable(&e);
                (Err(e.clone()), Err(e))
            }
        };
        self.listing = Some(Listing { folders, sources, existing });
        self.summary = None;
    }
}

/// The Preferences window (Logbook section 7.7): Appearance, Motion and
/// Runs. Changes apply at once; it is not modal, so the theme is judged on
/// the window itself.
pub struct Preferences {
    /// A temperature dragged to, applied a moment later.
    pending: Option<(i32, Instant)>,
    slider: i32,
    /// The section whose first control takes the focus on opening.
    pub section: Section,
    /// Asked for again while open: it comes to the front, its section's
    /// first control taking the keys.
    raise: bool,
}

/// A section of Preferences, opened by its menu item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Motion,
}

/// The Keyboard shortcuts window: its filter, and whether it was asked
/// for again while open (it comes to the front with the keys).
#[derive(Default)]
pub struct Shortcuts {
    pub filter: String,
    raise: bool,
}

/// An open dialog.
pub enum Dialog {
    Confirm(Confirm),
    ReadReport(ReadReport),
    /// The load window for several files.
    LoadMany(LoadMany),
    Naca(Naca),
    Cad(CadChoice),
    Batch(BatchDialog),
    PointsPerSide { value: usize },
    /// About Airfoil Spline Fitter: whether its font licence is shown.
    About { licence: bool },
    /// A project being read: how far it is, and Cancel.
    Opening(crate::actions::Opening),
    /// A project being saved: how far it is, and Cancel.
    Saving(crate::actions::Saving),
    /// A newer release: what changed, and its download.
    #[cfg(not(target_arch = "wasm32"))]
    Update(crate::update::UpdateDialog),
    /// Cancel asked of a job of several fits (a sweep, a batch, a
    /// tolerance search): how far it is, Cancel batch or Keep fitting. The
    /// job goes on while it asks; it closes when the job ends.
    CancelJob,
}

impl Dialog {
    pub fn naca(store: &Store) -> Self {
        Dialog::Naca(Naca {
            code: store.string("naca_code", "2412"),
            per_side: store.int("naca_points", 81).clamp(10, NACA_POINTS as i64) as usize,
            closed: store.bool("naca_closed_te", true),
            outline: None,
        })
    }

    pub fn cad(store: &Store) -> Self {
        let units = store.string("cad_units", "mm");
        Dialog::Cad(CadChoice {
            format: (store.int("cad_format", 0).clamp(0, 2)) as usize,
            units: CAD_UNITS.into_iter().find(|u| *u == units).unwrap_or("mm"),
            scale: store.float("cad_scale", 1.0).max(1e-6),
            merge: store.bool("cad_merge", false),
            close_te: store.bool("cad_close_te", true),
        })
    }

    pub fn batch() -> Self {
        Dialog::Batch(BatchDialog::default())
    }

    pub fn points_per_side(value: usize) -> Self {
        Dialog::PointsPerSide { value }
    }

    pub fn about() -> Self {
        Dialog::About { licence: false }
    }
}

impl Preferences {
    pub fn new(app: &App, section: Section) -> Self {
        Preferences { pending: None, slider: app.temperature, section, raise: false }
    }
}

/// What a dialog's buttons asked for.
enum Answer {
    Open,
    Accept,
    Reject,
}

/// The licence of the B612 typeface, which travels with it: shown in the
/// About window, so every copy of the app carries it, a lone executable too.
pub const FONT_LICENCE: &str = include_str!("../assets/fonts/OFL-B612.txt");
/// The app's one line, in the About window.
pub const ABOUT_LINE: &str = "Fits exact B-splines to airfoil coordinates for CAD.";
/// Where the source is.
pub const SOURCE: &str = "https://github.com/marc-frank/airfoil-spline-fitter";

/// Whether a dialog keeps the main window waiting (a modal one, over the
/// scrim) or lets it be used (Preferences, Keyboard shortcuts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Host {
    Modal,
    Modeless,
}

/// How a dialog opens: its title, width and host, whether its first
/// control takes the focus (a dialog without a form gives it to a button
/// itself, by `focus_here` before it), and whether it is to come to the
/// front and take the keys again (a window open already, asked for again).
struct Spec<'a> {
    title: &'a str,
    width: f32,
    host: Host,
    focus_first: bool,
    raise: bool,
}

impl<'a> Spec<'a> {
    fn modal(title: &'a str, width: f32) -> Self {
        Spec { title, width, host: Host::Modal, focus_first: true, raise: false }
    }

    fn modeless(title: &'a str, width: f32) -> Self {
        Spec { title, width, host: Host::Modeless, focus_first: true, raise: false }
    }

    fn focus_later(mut self) -> Self {
        self.focus_first = false;
        self
    }

    fn raised(mut self, raise: bool) -> Self {
        self.raise = raise;
        self
    }
}

/// The titles of the windows that leave the main window live.
pub const PREFERENCES: &str = "Preferences";
pub const SHORTCUTS: &str = "Keyboard shortcuts";

/// Where a dialog keeps the pass it was last shown in.
fn shown_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog_shown", title))
}

/// Where a dialog keeps the place it was given when it opened.
fn placed_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog_placed", title))
}

/// Where a modeless window inside the main window keeps whether its own
/// widget had the keys at the end of its last frame.
fn had_keys_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog", title)).with("had_keys")
}

/// Where the dialog being drawn says whether Enter is its own: always for
/// a modal dialog or a window of its own; for a modeless window inside the
/// main window, which shares the main window's keys, only while one of its
/// widgets has them.
fn enter_ours_id() -> egui::Id {
    egui::Id::unique("dialog_enter_ours")
}

/// Whether the dialog was shown in the pass before this one (or in this
/// one): it is open, not opening.
fn shown_lately(ctx: &egui::Context, title: &str) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(shown_id(title))).is_some_and(|seen| seen + 1 >= pass)
}

/// Forgets what a dialog decided when it opened (where it is, which control
/// had the focus first): opened again, it decides them anew.
fn forget_opening(ctx: &egui::Context, title: &str) {
    ctx.data_mut(|d| {
        d.remove::<u8>(opened_id(title));
        d.remove::<(f32, bool)>(placed_id(title));
        d.remove::<Placed>(placed_id(title));
        d.remove::<u64>(shown_id(title));
        d.remove::<bool>(had_keys_id(title));
    });
}

/// Whether Preferences or Keyboard shortcuts, inside the main window (the
/// browser; under test), has the keys: the main window then leaves Esc and
/// F1 to it. (On the desktop each is a window of its own, with its own
/// keys.)
pub fn modeless_has_keys(ctx: &egui::Context, title: &str) -> bool {
    ctx.embed_viewports() && shown_lately(ctx, title) && ctx.data(|d| d.get_temp::<bool>(had_keys_id(title))).unwrap_or(false)
}

/// Where the height a dialog's body may take is kept for its content.
fn room_id() -> egui::Id {
    egui::Id::unique("dialog_room")
}

/// The height a dialog's body may take: the main window's, less what the
/// dialog keeps free around it. Parts that scroll (release notes, a
/// licence, the mistakes' preview) take what is left of it.
fn room(ui: &Ui) -> f32 {
    ui.ctx().data(|d| d.get_temp(room_id())).unwrap_or(f32::INFINITY)
}

/// A dialog as its spec says; the content returns the answer. Closing the
/// window or Escape rejects.
fn open_dialog(ctx: &egui::Context, p: &Palette, spec: Spec, content: impl FnOnce(&mut Ui) -> Answer) -> Answer {
    let main_height = ctx.input(|i| i.viewport().inner_rect.map(|r| r.height())).unwrap_or_else(|| ctx.content_rect().height());
    let inset = size::INSET;
    let title = spec.title.to_string();
    // Not shown in the pass before: it opens now, and finds its place and
    // its first control anew. Asked for again while open, it gives its
    // first control the keys again.
    if !shown_lately(ctx, &title) {
        forget_opening(ctx, &title);
    } else if spec.raise {
        ctx.data_mut(|d| d.remove::<u8>(opened_id(&title)));
    }
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(shown_id(&title), pass));
    let answer = if ctx.embed_viewports() {
        // The title as the first line, and the gap under it.
        let title = typeface::TITLE_LINE + size::LABEL_GAP;
        let room = ctx.content_rect().height() - size::DIALOG_CLEARANCE - 2.0 * inset - title;
        ctx.data_mut(|d| d.insert_temp(room_id(), room));
        embedded(ctx, p, spec, content)
    } else {
        ctx.data_mut(|d| d.insert_temp(room_id(), main_height - size::DIALOG_CLEARANCE - 2.0 * inset));
        in_window(ctx, p, spec, content)
    };
    ctx.data_mut(|d| d.insert_temp(enter_ours_id(), true));
    if !matches!(answer, Answer::Open) {
        // Opened again, it is placed and focused again.
        forget_opening(ctx, &title);
    }
    answer
}

/// The frame of a dialog drawn inside the window: the sheet, a rule border,
/// the dialog radius and the level-2 shadow.
fn dialog_frame(ctx: &egui::Context, p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.sheet)
        .stroke(egui::Stroke::new(1.0, p.rule))
        .corner_radius(egui::CornerRadius::same(size::DIALOG_RADIUS))
        .shadow(ctx.global_style().visuals.window_shadow)
        .inner_margin(egui::Margin::same(size::INSET as i8))
}

/// The body of a dialog, `width` wide: its spacing, and the focus for its
/// first control.
fn body(ui: &mut Ui, spec: &Spec, content: impl FnOnce(&mut Ui) -> Answer) -> Answer {
    ui.set_width(spec.width - 2.0 * size::INSET);
    ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
    if spec.focus_first {
        focus_here(ui, spec.title);
    }
    content(ui)
}

/// A dialog inside the main window (the browser; under test): a modal over
/// the scrim, or a window that leaves the main window live.
fn embedded(ctx: &egui::Context, p: &Palette, spec: Spec, content: impl FnOnce(&mut Ui) -> Answer) -> Answer {
    let id = egui::Id::unique(("dialog", spec.title));
    let frame = dialog_frame(ctx, p);
    let titled = |ui: &mut Ui, content: Box<dyn FnOnce(&mut Ui) -> Answer + '_>| {
        // The title, Title Bold at the left, then the body 8 below it.
        let title = RichText::new(spec.title).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink);
        ui.add(egui::Label::new(title).selectable(false));
        ui.add_space(size::LABEL_GAP - ui.spacing().item_spacing.y);
        body(ui, &spec, content)
    };
    // Placed once: centred as it opens (the first frame only measures it),
    // then its top stays where it is and it grows or shrinks downward, so
    // nothing moves under the caret or the pointer as its content changes
    // (egui keeps it inside the window).
    let screen = ctx.content_rect();
    let placed_id = placed_id(spec.title);
    let placed: Option<(f32, bool)> = ctx.data(|d| d.get_temp(placed_id));
    let mut sizing = false;
    let (mut answer, rect) = match spec.host {
        Host::Modal => {
            let area = match placed {
                Some((top, _)) => egui::Modal::default_area(id).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, top - screen.top())),
                None => egui::Modal::default_area(id),
            };
            let shown = egui::Modal::new(id).area(area).backdrop_color(p.scrim).frame(frame).show(ctx, |ui| {
                sizing = ui.is_sizing_pass();
                titled(ui, Box::new(content))
            });
            (shown.inner, Some(shown.response.rect))
        }
        Host::Modeless => {
            let window = egui::Window::new(spec.title).id(id).title_bar(false).auto_sized().collapsible(false).frame(frame);
            let window = match placed {
                None => window.pivot(egui::Align2::CENTER_CENTER).current_pos(screen.center()),
                Some((top, false)) => window.pivot(egui::Align2::CENTER_TOP).current_pos(egui::pos2(screen.center().x, top)),
                // Where it is, or where it was dragged to.
                Some((_, true)) => window.pivot(egui::Align2::CENTER_TOP),
            };
            if let (true, Some(_)) = (spec.raise, placed) {
                ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
            }
            let had_keys = had_keys_id(spec.title);
            let shown = window.show(ctx, |ui| {
                sizing = ui.is_sizing_pass();
                // Esc closes it while it has the keys: egui takes the
                // focus away on Esc before the window is drawn, so
                // whether it had them is kept from the frame before.
                let had = ui.ctx().data(|d| d.get_temp::<bool>(had_keys)).unwrap_or(false);
                let escape = had && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                // Enter, likewise, is its own only while it has the keys
                // (a field that takes Enter gives them up as it does).
                let enter = had || widget_has_keys(ui);
                ui.ctx().data_mut(|d| d.insert_temp(enter_ours_id(), enter));
                let answer = titled(ui, Box::new(content));
                let ours = widget_has_keys(ui);
                ui.ctx().data_mut(|d| d.insert_temp(had_keys, ours));
                if escape { Answer::Reject } else { answer }
            });
            let rect = shown.as_ref().map(|s| s.response.rect);
            (shown.and_then(|s| s.inner).unwrap_or(Answer::Open), rect)
        }
    };
    match (placed, rect) {
        (None, Some(rect)) if !sizing => {
            ctx.data_mut(|d| d.insert_temp(placed_id, (rect.top(), false)));
        }
        (Some((top, false)), _) => {
            ctx.data_mut(|d| d.insert_temp(placed_id, (top, true)));
        }
        _ => {}
    }
    if spec.host == Host::Modal && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        answer = Answer::Reject;
    }
    answer
}

/// Whether the widget with the keys is one of this `ui`'s layer (a window
/// inside the main window has the keys).
fn widget_has_keys(ui: &Ui) -> bool {
    let layer = ui.layer_id();
    ui.memory(|m| m.focused()).and_then(|f| ui.ctx().read_response(f)).is_some_and(|r| r.layer_id == layer)
}

/// A dialog in a window of its own, `width` wide; its height follows the
/// content. Its first frame measures it, hidden; then it shows, centred on
/// the main window, and takes the keys. From then on its top stays where
/// it is and it grows downward, moving up only as far as it must to stay
/// over the main window. A modal one stays in front of the main window
/// (which takes no input behind it, so a click there brings the dialog
/// back to the front); one asked for again comes to the front.
fn in_window(ctx: &egui::Context, p: &Palette, spec: Spec, content: impl FnOnce(&mut Ui) -> Answer) -> Answer {
    let width = spec.width;
    let placed_id = placed_id(spec.title);
    let placed: Option<Placed> = ctx.data(|d| d.get_temp(placed_id));
    let (main_inner, main_outer, main_focused, main_minimized, main_scale) = ctx.input(|i| {
        let v = i.viewport();
        (v.inner_rect, v.outer_rect, v.focused == Some(true), v.minimized == Some(true), v.native_pixels_per_point)
    });
    let main_height = main_inner.map_or_else(|| ctx.content_rect().height(), |r| r.height());
    // No taskbar button of its own: the dialog belongs to the main window.
    let mut builder = egui::ViewportBuilder::default()
        .with_title(spec.title)
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_taskbar(false);
    builder = match placed {
        // Hidden while the main window is minimized, shown with it again.
        Some(placed) => {
            let builder = builder.with_inner_size([width, placed.height]).with_visible(!main_minimized);
            match placed.at {
                // The place is in the main window's points; the dialog's
                // window takes it in its own, which differ on a monitor of
                // another scale.
                Some(at) => builder.with_position(at * scale_ratio(main_scale, placed.scale)),
                None => builder,
            }
        }
        // Measured hidden in a window as tall as the dialog may grow: a part
        // that scrolls takes the height it will have (egui keeps a scroll
        // area within the room the window gives it), so the dialog is
        // centred at its own height, not grown downward from a short one.
        None => builder.with_inner_size([width, (main_height - size::DIALOG_CLEARANCE).max(size::DIALOG_TEXT_MIN)]).with_visible(false),
    };
    let (title, modal, raise) = (spec.title, spec.host == Host::Modal, spec.raise);
    let mut content = Some(content);
    let sheet = p.sheet;
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(("dialog", title)), builder, |ui, _class| {
        let mut answer = Answer::Open;
        let frame = egui::Frame::new().fill(sheet).inner_margin(egui::Margin::same(size::INSET as i8));
        let used = frame
            .show(ui, |ui| {
                if let Some(content) = content.take() {
                    answer = body(ui, &spec, content);
                }
                ui.min_rect().height()
            })
            .inner;
        let height = (used + 2.0 * size::INSET).ceil();
        let scale = ui.input(|i| i.viewport().native_pixels_per_point);
        let next = match placed {
            // Measured: centred on the main window, shown from the next frame.
            None => Placed { at: centred_on(main_inner, main_outer, egui::vec2(width, height)), height, shown: false, scale },
            Some(placed) => Placed { at: placed.at.map(|at| kept_over(at, height, main_inner, main_outer)), height, shown: !main_minimized, scale },
        };
        if placed != Some(next) {
            ui.ctx().data_mut(|d| d.insert_temp(placed_id, next));
            ui.ctx().request_repaint();
        }
        // Shown for the first time, or asked for again: it takes the keys
        // (not while hidden, being measured).
        let first_shown = placed.is_some_and(|placed| !placed.shown) && !main_minimized;
        let raised = modal && ui.ctx().data_mut(|d| d.remove_temp::<bool>(raise_modal_id())).is_some();
        if placed.is_some() && ((modal && main_focused) || raise || raised || first_shown) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if ui.input(|i| i.viewport().close_requested()) {
            answer = Answer::Reject;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            answer = Answer::Reject;
        }
        answer
    })
}

/// Set while a folder picker of Batch convert has just closed.
fn picked_id() -> egui::Id {
    egui::Id::unique("batch_folder_picked")
}

fn raise_modal_id() -> egui::Id {
    egui::Id::unique("raise_modal_dialog")
}

/// Brings the modal dialog's window to the front on its next frame (the
/// main window was told to close behind it).
pub fn raise_modal(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(raise_modal_id(), true));
}

/// Where a dialog in a window of its own was placed as it opened: its
/// outer top left (where the main window's place is known), the height
/// measured, and whether it has been shown.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placed {
    at: Option<egui::Pos2>,
    height: f32,
    shown: bool,
    /// The dialog window's own scale (its monitor's), as last drawn.
    scale: Option<f32>,
}

/// What a place in the main window's points is multiplied by to be the
/// same place in the points of a window of scale `dialog` (1 where either
/// scale is not known).
fn scale_ratio(main: Option<f32>, dialog: Option<f32>) -> f32 {
    match (main, dialog) {
        (Some(m), Some(d)) if m > 0.0 && d > 0.0 => m / d,
        _ => 1.0,
    }
}

/// A dialog's outer top left `at` kept as it is, or moved up as far as a
/// dialog `height` tall must move to end over the main window (whose inner
/// and outer rectangles are given), but not above its top.
fn kept_over(at: egui::Pos2, height: f32, main_inner: Option<egui::Rect>, main_outer: Option<egui::Rect>) -> egui::Pos2 {
    let (Some(inner), Some(outer)) = (main_inner, main_outer) else { return at };
    // The dialog's frame is taken to be as tall as the main window's.
    let frame = inner.top() - outer.top();
    let lowest = outer.bottom() - height - frame;
    egui::pos2(at.x, at.y.min(lowest).max(outer.top()))
}

/// The outer position that centres a window of `inner` size on the main
/// window, whose inner and outer rectangles are given (screen points). The
/// dialog's frame is taken to be as wide as the main window's.
fn centred_on(main_inner: Option<egui::Rect>, main_outer: Option<egui::Rect>, inner: egui::Vec2) -> Option<egui::Pos2> {
    let (main_inner, main_outer) = (main_inner?, main_outer?);
    let border = main_inner.min - main_outer.min;
    Some((main_inner.center() - inner / 2.0 - border).round())
}

/// Where a dialog keeps how many frames it has been open (up to three).
fn opened_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog_opened", title))
}

/// The anchor [`focus_here`] places, which has the focus until the control
/// after it takes it.
fn anchor_id(title: &str) -> egui::Id {
    opened_id(title).with("anchor")
}

/// Gives the control after this point the focus when the dialog opens
/// (Qt's dialogs give their first control the focus): an anchor here takes
/// the focus on the first frame and passes it on to the next control on
/// the second. A text field that takes it selects its text.
fn focus_here(ui: &mut Ui, title: &str) {
    let id = opened_id(title);
    let frames = ui.ctx().data(|d| d.get_temp::<u8>(id)).unwrap_or(0);
    if frames >= 3 {
        return;
    }
    // A window's first frame only measures it: nothing takes the focus.
    if ui.is_sizing_pass() {
        ui.ctx().request_repaint();
        return;
    }
    // The move is asked for before the anchor registers: the widget after
    // it then takes the focus.
    let anchor_id = anchor_id(title);
    if frames == 1 && ui.memory(|m| m.has_focus(anchor_id)) {
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
    }
    let anchor = egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::ZERO);
    let anchor = ui.interact(anchor, anchor_id, egui::Sense::focusable_noninteractive());
    if frames == 0 {
        anchor.request_focus();
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, frames + 1));
    ui.ctx().request_repaint();
}

/// A button of a dialog: its label (the action and its object), whether it
/// is destructive or not available, and the width it keeps at least (a
/// label that changes with the form keeps the width of its longest form).
#[derive(Clone, Copy)]
struct Button<'a> {
    label: &'a str,
    destructive: bool,
    enabled: bool,
    width: f32,
    tooltip: &'a str,
}

impl<'a> Button<'a> {
    fn new(label: &'a str) -> Self {
        Button { label, destructive: false, enabled: true, width: 0.0, tooltip: "" }
    }

    fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }

    fn enabled(mut self, enabled: bool, why_not: &'a str) -> Self {
        self.enabled = enabled;
        if !enabled {
            self.tooltip = why_not;
        }
        self
    }

    fn at_least(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    fn width(&self, ui: &Ui) -> f32 {
        button_width(ui, self.label).max(self.width)
    }
}

/// A button's width: its label, 12 each side, and at least 72.
fn button_width(ui: &Ui, label: &str) -> f32 {
    widgets::push_button_width(ui, label).max(size::DIALOG_BUTTON_MIN)
}

/// Where a dialog remembers the button that had the focus last.
fn last_focused_id() -> egui::Id {
    egui::Id::unique("dialog_focused_button")
}

/// A button of a dialog's own (a reset icon, a link) that answers Enter
/// itself, as a click, while it has the focus: the default button then
/// does not.
fn answers_enter(ui: &Ui, response: &egui::Response) {
    if response.has_focus() {
        ui.ctx().data_mut(|d| d.insert_temp(last_focused_id(), response.id));
    }
}

/// Paints a dialog button (Logbook sections 7.7 and 8.1): no fill and a
/// 1-point rule border, its label in ink; destructive, an alert border and
/// label, the alert tint under the pointer. The default (the one with the
/// focus; without a button in focus, the dialog's default) has a border of
/// 1.5, ink or alert: its own border shows the focus, no ring. True when
/// pressed: clicked, or Enter while it is the default and no button has
/// the focus (a focused button answers Enter
/// itself, as a click). A window that leaves the main window live takes
/// Enter only while one of its own widgets has the keys: elsewhere Enter
/// is the main window's (or a dialog's over it).
fn dialog_button(ui: &mut Ui, p: &Palette, button: &Button, default: bool) -> bool {
    let enabled = button.enabled && ui.is_enabled();
    let width = button.width(ui);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, size::CONTROL_HEIGHT), sense);
    let focused = response.has_focus();
    answers_enter(ui, &response);
    let other = ui.memory(|m| m.focused()).is_some_and(|f| f != response.id && ui.ctx().data(|d| d.get_temp::<egui::Id>(last_focused_id())) == Some(f));
    let is_default = enabled && (focused || (default && !other));
    let (pressed, hovered) = (response.is_pointer_button_down_on(), response.hovered());
    let (fill, border, label) = match (enabled, button.destructive) {
        (false, _) => (None, p.rule, p.disabled),
        (true, true) if pressed => (Some(p.alert_pressed), p.alert, p.alert),
        (true, true) if hovered => (Some(p.alert_tint), p.alert, p.alert),
        (true, true) => (None, p.alert, p.alert),
        (true, false) if pressed => (Some(p.selected), p.edge, p.ink),
        (true, false) if hovered => (Some(p.hover), p.edge, p.ink),
        (true, false) => (None, p.rule, p.ink),
    };
    let (border, stroke) = match (is_default, button.destructive) {
        (true, true) => (p.alert, size::DEFAULT_BORDER),
        (true, false) => (p.ink, size::DEFAULT_BORDER),
        _ => (border, 1.0),
    };
    let radius = egui::CornerRadius::same(size::CONTROL_RADIUS);
    let painter = ui.painter();
    if let Some(fill) = fill {
        painter.rect_filled(rect, radius, fill);
    }
    painter.rect_stroke(rect, radius, egui::Stroke::new(stroke, border), egui::StrokeKind::Inside);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, button.label, egui::FontId::proportional(typeface::BASE), label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, button.label));
    let response = if enabled || button.tooltip.is_empty() { response } else { response.on_disabled_hover_text(button.tooltip) };
    let enter_ours = ui.ctx().data(|d| d.get_temp::<bool>(enter_ours_id())).unwrap_or(true);
    enabled && (response.clicked() || (is_default && !focused && enter_ours && ui.input(|i| i.key_pressed(egui::Key::Enter))))
}

/// The buttons of a dialog, right-aligned in Windows order (the action
/// asked for, the alternatives, Cancel or Close), 8 apart; `default` is
/// the one Enter presses. `focus`: the dialog's title, when the default
/// button takes the focus as the dialog opens (a dialog without a form).
/// The index of the button pressed.
fn buttons(ui: &mut Ui, p: &Palette, row: &[Button], default: Option<usize>, focus: Option<&str>) -> Option<usize> {
    let mut pressed = None;
    let size = egui::vec2(ui.available_width(), size::CONTROL_HEIGHT);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = size::DIALOG_BUTTON_GAP;
        let widths: f32 = row.iter().map(|b| b.width(ui)).sum::<f32>() + size::DIALOG_BUTTON_GAP * row.len().saturating_sub(1) as f32;
        ui.add_space((ui.available_width() - widths).max(0.0));
        for (k, button) in row.iter().enumerate() {
            if let (Some(title), true) = (focus, Some(k) == default) {
                focus_here(ui, title);
            }
            if dialog_button(ui, p, button, Some(k) == default) {
                pressed = Some(k);
            }
        }
    });
    pressed
}

/// The sentence that says what is happening or being asked: Reading, ink,
/// at most 440 wide (about 64 characters a line).
fn sentence(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    sentence_in(ui, p, text, 0)
}

/// A sentence that keeps the room of `lines` lines however many it takes,
/// so the form under it stays where it is as it changes (New NACA
/// airfoil's, said as the digits are typed).
fn sentence_in(ui: &mut Ui, p: &Palette, text: &str, lines: usize) -> egui::Response {
    let width = ui.available_width().min(size::DIALOG_MEASURE);
    let text = RichText::new(text).size(typeface::READING).line_height(Some(typeface::READING_LINE)).color(p.ink);
    let room = egui::vec2(width, lines as f32 * typeface::READING_LINE);
    ui.allocate_ui_with_layout(egui::vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_min_size(room);
        ui.add(egui::Label::new(text).wrap())
    })
    .inner
}

/// The gap between a dialog's groups: the sentence, the form, the buttons.
fn group_gap(ui: &mut Ui) {
    ui.add_space(size::INSET - ui.spacing().item_spacing.y);
}

/// A row of a dialog's form: the label in a column of 112, then the
/// control, which `control_width` fills.
fn row<R>(ui: &mut Ui, p: &Palette, label: &str, tooltip: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    widgets::labelled_row(ui, p, label, size::DIALOG_LABEL, true, tooltip, control)
}

/// The width of a dialog's control column, in its row.
fn control_width(ui: &Ui) -> f32 {
    ui.available_width()
}

/// A note under a control: Micro, in pencil (alert for an error), 2 under
/// it, in the control column.
fn note(ui: &mut Ui, p: &Palette, text: &str, alert: bool) {
    ui.add_space(2.0 - ui.spacing().item_spacing.y);
    ui.horizontal(|ui| {
        ui.add_space(size::DIALOG_LABEL + size::LABEL_GAP);
        let color = if alert { p.alert } else { p.pencil };
        ui.add(egui::Label::new(RichText::new(text).size(typeface::MICRO).line_height(Some(typeface::MICRO_LINE)).color(color)).wrap());
    });
}

/// Why the default button is not available: Micro pencil at the right,
/// over the buttons. Its line is kept while the button is available too,
/// so the buttons stay where they are under the pointer.
fn reason(ui: &mut Ui, p: &Palette, text: Option<&str>) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), typeface::MICRO_LINE), egui::Sense::hover());
    if let Some(text) = text {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::right_to_left(Align::Center)));
        child.label(RichText::new(text).size(typeface::MICRO).line_height(Some(typeface::MICRO_LINE)).color(p.pencil));
    }
}

/// A group head inside a dialog: Base Bold, 26 tall; the rect of its row,
/// for a tool at its right.
fn group_head(ui: &mut Ui, p: &Palette, title: &str) -> egui::Rect {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), size::CONTROL_HEIGHT), egui::Sense::hover());
    ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, title, crate::fonts::bold_id(typeface::BASE), p.ink);
    rect
}

/// A path cut from the left to fit `width` in Base, an ellipsis first, at
/// a separator ("…\wings\2026\library.asfproj"): it keeps its end, where
/// its name is, and whole folder names. A last name too long for the width
/// alone is cut where it must be.
fn cut_from_left(ui: &Ui, text: &str, width: f32) -> String {
    let font = egui::FontId::proportional(typeface::BASE);
    if crate::fonts::layout_width(ui, text, &font) <= width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let fits = |from: usize| {
        let tail: String = std::iter::once('…').chain(chars[from..].iter().copied()).collect();
        crate::fonts::layout_width(ui, &tail, &font) <= width
    };
    // The fewest characters cut that fit, then on to the next separator.
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if fits(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let at = (lo..chars.len()).find(|&k| matches!(chars[k], '/' | '\\')).unwrap_or(lo);
    std::iter::once('…').chain(chars[at..].iter().copied()).collect()
}

/// `before`, then a file name, then `after`, in `font`, the name cut in
/// the middle where the whole does not fit `width`: the extension and the
/// last 8 characters of the stem stay ("Reading airfoil_libr…26_final
/// .asfproj"), so names that differ at their end stay apart.
fn cut_name(ui: &Ui, before: &str, name: &str, after: &str, font: &egui::FontId, width: f32) -> String {
    let whole = |name: &str| format!("{before}{name}{after}");
    if crate::fonts::layout_width(ui, &whole(name), font) <= width {
        return whole(name);
    }
    let chars: Vec<char> = name.chars().collect();
    let dot = name.rfind('.').filter(|&k| k > 0).map_or(chars.len(), |k| name[..k].chars().count());
    let kept = dot.saturating_sub(8);
    let tail: String = chars[kept..].iter().collect();
    let with = |n: usize| whole(&format!("{}…{tail}", chars[..n].iter().collect::<String>()));
    // The most characters of the stem's start that fit.
    let (mut lo, mut hi) = (0, kept);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if crate::fonts::layout_width(ui, &with(mid), font) <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    with(lo)
}

/// A determinate bar with its percentage at the right (Logbook section
/// 8.10): whole percent, 99% at most while the work is not done.
fn progress_row(ui: &mut Ui, p: &Palette, share: f32) {
    let percent = ((share.clamp(0.0, 1.0) * 100.0).floor() as i32).min(99);
    let label = format!("{percent}%");
    let font = egui::FontId::proportional(typeface::BASE);
    let label_width = crate::fonts::layout_width(ui, "100%", &font);
    ui.horizontal(|ui| {
        ui.set_min_height(typeface::READING_LINE);
        ui.spacing_mut().item_spacing.x = size::LABEL_GAP;
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width() - label_width - size::LABEL_GAP, typeface::READING_LINE), Layout::left_to_right(Align::Center), |ui| {
            widgets::progress_bar(ui, p, share);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(label).color(p.ink)));
    });
}

/// The NACA digits decoded, as the dialog's sentence says them: the camber
/// in percent of the chord at its position in tenths of it, and the
/// thickness, by `Naca4`'s own rule (no camber without its position).
pub fn decode(code: &str) -> String {
    if code.chars().count() != 4 || !code.chars().all(|c| c.is_ascii_digit()) {
        return "Type four digits: the camber, its position and the thickness.".into();
    }
    let digit = |i: usize| code.as_bytes()[i] - b'0';
    let (m, position, t) = (digit(0), digit(1), u32::from(digit(2)) * 10 + u32::from(digit(3)));
    let head = format!("NACA {code}:");
    match (m, position, t) {
        (0, 0, 0) => format!("{head} no thickness and no camber, a flat line along the chord."),
        (_, _, 0) if m > 0 && position > 0 => format!("{head} no thickness, only the camber line of {m}% at {}% chord.", 10 * position),
        (_, _, 0) => format!("{head} no thickness and no camber, a flat line along the chord."),
        (0, 0, _) => format!("{head} symmetric, {t}% thick."),
        (0, _, _) => format!("{head} symmetric, {t}% thick. The position digit has no effect without camber."),
        // Two lines at most (the dialog keeps their room): the position is
        // named as the digit it is.
        (_, 0, _) => format!("{head} symmetric, {t}% thick. A {m}% camber needs a second digit of 1 to 9."),
        _ => format!("{head} {m}% camber at {}% chord, {t}% thick.", 10 * position),
    }
}

/// The points a side a fitted or NACA airfoil is made with, said under the
/// field: the total (the trailing edge is shared) and the spacing.
fn points_note(per_side: usize) -> String {
    format!("{} in all, closer toward the leading and trailing edges", format_count((2 * per_side).saturating_sub(1), "point"))
}

/// The version line of the About window.
fn version_line() -> String {
    if cfg!(target_arch = "wasm32") {
        return format!("Version {}, in the browser", spline_fitter::VERSION);
    }
    let system = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let bits = if cfg!(target_pointer_width = "64") { "64-bit" } else { "32-bit" };
    format!("Version {}, {system}, {bits}", spline_fitter::VERSION)
}

/// Opens a web address: in the system's browser, or a tab of the page's.
fn open_address(ctx: &egui::Context, address: &str) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        ctx.open_url(egui::OpenUrl::new_tab(address));
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = ctx;
        if cfg!(test) {
            return Ok(());
        }
        crate::update::open_address(address)
    }
}

/// A control laid on a rect already taken (a tool in a group head's row, a
/// check box in a table's row): unlike `Ui::put`, the cursor stays where
/// it is.
fn on_top<R>(ui: &mut Ui, rect: egui::Rect, salt: impl egui::AsIdSalt, add: impl FnOnce(&mut Ui) -> R) -> R {
    let builder = egui::UiBuilder::new().id_salt(salt).max_rect(rect).layout(Layout::centered_and_justified(egui::Direction::TopDown));
    let mut child = ui.new_child(builder);
    add(&mut child)
}

/// A control of text alone (a link, a disclosure) `width` wide: it has no
/// frame, so its rect reaches a cell's padding past the text each side,
/// into the gap before it, for the focus border on it (a field's, the
/// edge grey, covering nothing of the text); the text stays
/// where the layout puts it. The rect, its response and the text's left
/// edge.
fn text_control(ui: &mut Ui, width: f32) -> (egui::Rect, egui::Response, f32) {
    debug_assert!(ui.layout().is_horizontal(), "a text control stands in a row");
    let room = size::CELL_PADDING;
    ui.add_space(-room);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width + 2.0 * room, size::CONTROL_HEIGHT), egui::Sense::click());
    ui.add_space(-room);
    (rect, response, rect.left() + room)
}

/// A link: Base ink, underlined; its address in the tooltip.
fn link(ui: &mut Ui, p: &Palette, text: &str, address: &str) -> bool {
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(typeface::BASE), p.ink);
    let (rect, response, left) = text_control(ui, galley.size().x);
    let at = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
    let underline = at.y + galley.size().y;
    let under = egui::Rangef::new(left, left + galley.size().x);
    ui.painter().galley(at, galley, p.ink);
    ui.painter().hline(under, underline.round() - 0.5, egui::Stroke::new(1.0, if response.hovered() { p.ink } else { p.pencil }));
    if response.has_focus() {
        ui.painter().add(widgets::focus_border(p, rect, widgets::control_radius()));
    }
    answers_enter(ui, &response);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(address).clicked()
}

/// A text button with a disclosure chevron ("Show the licence"): pencil,
/// ink under the pointer; true when clicked.
fn disclosure(ui: &mut Ui, p: &Palette, text: &str, open: bool) -> bool {
    let font = egui::FontId::proportional(typeface::BASE);
    let width = size::GLYPH + size::CONTROL_GAP + crate::fonts::layout_width(ui, text, &font);
    let (rect, response, left) = text_control(ui, width);
    let color = if response.hovered() { p.ink } else { p.pencil };
    let glyph = if open { Glyph::ChevronDown } else { Glyph::ChevronRight };
    glyph.paint(ui.painter(), egui::pos2(left + size::GLYPH / 2.0, rect.center().y), size::GLYPH, color);
    ui.painter().text(egui::pos2(left + size::GLYPH + size::CONTROL_GAP, rect.center().y), egui::Align2::LEFT_CENTER, text, font, color);
    if response.has_focus() {
        ui.painter().add(widgets::focus_border(p, rect, widgets::control_radius()));
    }
    answers_enter(ui, &response);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, text));
    response.clicked()
}

impl App {
    /// Whether a modal dialog is open (the main window then takes no input,
    /// as behind a modal dialog). Preferences and Keyboard shortcuts leave
    /// it live.
    pub fn modal_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// Opens Preferences at a section (View > Theme..., View > Scrolling
    /// and zooming...); open already, it comes to the front with the
    /// section's first control taking the keys.
    pub fn open_preferences(&mut self, section: Section) {
        match &mut self.preferences {
            Some(open) => {
                open.section = section;
                open.raise = true;
            }
            None => self.preferences = Some(Preferences::new(self, section)),
        }
    }

    /// Help > Keyboard shortcuts: opens or closes the window.
    pub fn toggle_shortcuts(&mut self) {
        self.shortcuts = match self.shortcuts {
            Some(_) => None,
            None => Some(Shortcuts::default()),
        };
    }

    /// F1 from the main window: Keyboard shortcuts takes the keys, opened
    /// or brought to the front (F1 in it closes it).
    pub fn shortcuts_to_front(&mut self) {
        match &mut self.shortcuts {
            Some(open) => open.raise = true,
            None => self.shortcuts = Some(Shortcuts::default()),
        }
    }

    /// The scrim over the main window while a modal dialog is open in a
    /// window of its own (inside the window the modal brings its own).
    pub fn paint_scrim(&self, ctx: &egui::Context) {
        if self.modal_open() && !ctx.embed_viewports() {
            let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("scrim"));
            ctx.layer_painter(layer).rect_filled(ctx.content_rect(), 0.0, self.palette.scrim);
        }
    }

    /// The windows that leave the main window live, then the modal dialog.
    pub fn show_dialogs(&mut self, ctx: &egui::Context) {
        self.show_preferences(ctx);
        self.show_shortcuts(ctx);
        self.show_modal(ctx);
    }

    fn show_modal(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let p = self.palette.clone();
        let keep = match &mut dialog {
            Dialog::Naca(naca) => self.naca_dialog(ctx, &p, naca),
            Dialog::Cad(choice) => self.cad_dialog(ctx, &p, choice),
            Dialog::Batch(batch) => self.batch_dialog(ctx, &p, batch),
            Dialog::LoadMany(many) => self.load_many_dialog(ctx, &p, many),
            Dialog::Confirm(c) => {
                let mut other = false;
                let answer = open_dialog(ctx, &p, Spec::modal(&c.title, size::DIALOG_CONFIRM).focus_later(), |ui| {
                    sentence(ui, &p, &c.message);
                    group_gap(ui);
                    let mut row = vec![Button::new(&c.accept).destructive(c.destructive)];
                    if let Some(o) = &c.other {
                        row.push(Button::new(o).destructive(c.other_destructive));
                    }
                    row.push(Button::new("Cancel"));
                    let default = if c.default_accept { 0 } else { row.len() - 1 };
                    match buttons(ui, &p, &row, Some(default), Some(&c.title)) {
                        Some(0) => Answer::Accept,
                        Some(k) if k + 1 == row.len() => Answer::Reject,
                        Some(_) => {
                            other = true;
                            Answer::Accept
                        }
                        None => Answer::Open,
                    }
                });
                match answer {
                    Answer::Open => true,
                    Answer::Accept => {
                        let Dialog::Confirm(c) = dialog else { unreachable!() };
                        match c.otherwise {
                            Some(otherwise) if other => otherwise(self),
                            // It goes on once the file is written, which may
                            // be behind the saving's bar, after the question
                            // before converting an older file, or when the
                            // browser has written it; not saved, it does not.
                            _ if c.save_first && !other => self.save_project_then(Some(c.then)),
                            _ => (c.then)(self),
                        }
                        return;
                    }
                    Answer::Reject => {
                        if !c.cancelled.is_empty() {
                            self.set_status(c.cancelled.clone());
                        }
                        false
                    }
                }
            }
            Dialog::CancelJob => {
                // Asked while the job runs: its end answers it.
                let Some((title, message)) = self.running.as_ref().and_then(|r| r.cancel_question()) else { return };
                let answer = open_dialog(ctx, &p, Spec::modal(title, size::DIALOG_CONFIRM).focus_later(), |ui| {
                    sentence(ui, &p, &message);
                    group_gap(ui);
                    // Keep fitting is the default, and Esc's: a second Esc
                    // does not end the job.
                    match buttons(ui, &p, &[Button::new(title), Button::new("Keep fitting")], Some(1), Some(title)) {
                        Some(0) => Answer::Accept,
                        Some(_) => Answer::Reject,
                        None => Answer::Open,
                    }
                });
                match answer {
                    Answer::Open => true,
                    Answer::Accept => {
                        self.cancel_now();
                        false
                    }
                    Answer::Reject => false,
                }
            }
            Dialog::ReadReport(report) => {
                let zoom_ms = self.zoom_ms;
                let mut as_read = false;
                // The first control takes the focus: the table's head, else
                // Normalize (after the preview, which is no control).
                let spec = Spec::modal(report.title(), size::DIALOG_TABLE);
                let spec = if report.has_mistakes() { spec } else { spec.focus_later() };
                let title = report.title();
                let answer = open_dialog(ctx, &p, spec, |ui| {
                    // Enter on a check box loads, also while the focus is on
                    // its way to the first one as the window opens.
                    let on_check = ui.memory(|m| m.focused()).is_some_and(|f| report.checks.contains(&f) || f == anchor_id(title));
                    let enter = on_check && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                    read_report_content(ui, &p, report, zoom_ms, true);
                    group_gap(ui);
                    let row: &[Button] = if report.has_mistakes() {
                        &[Button::new("Load corrected"), Button::new("Load as read"), Button::new("Cancel")]
                    } else {
                        &[Button::new("Load"), Button::new("Cancel")]
                    };
                    match buttons(ui, &p, row, Some(0), None) {
                        Some(0) => Answer::Accept,
                        Some(k) if k + 1 == row.len() => Answer::Reject,
                        Some(_) => {
                            as_read = true;
                            Answer::Accept
                        }
                        None if enter => Answer::Accept,
                        None => Answer::Open,
                    }
                });
                match answer {
                    Answer::Open => true,
                    Answer::Reject => {
                        self.set_status("Cancelled: the airfoil was not loaded");
                        false
                    }
                    Answer::Accept => {
                        let Dialog::ReadReport(mut r) = dialog else { unreachable!() };
                        if as_read {
                            r.accept.iter_mut().for_each(|a| *a = false);
                        }
                        // The boxes keep their last choice for the next load.
                        for (key, on) in [("load/normalize", r.frame.normalize), ("load/align", r.frame.align)] {
                            if self.store.bool(key, false) != on {
                                self.store.set_bool(key, on);
                            }
                        }
                        let (coords, precision) = r.parsed.with_corrections(&r.accept, r.frame);
                        self.set_airfoil(coords, &r.filename, &r.name, precision, &r.path, &r.verb());
                        return;
                    }
                }
            }
            Dialog::About { licence } => {
                let answer = open_dialog(ctx, &p, Spec::modal(&format!("About {}", spline_fitter::APP_NAME), size::DIALOG_WIDE).focus_later(), |ui| {
                    about_content(ui, &p, licence);
                    group_gap(ui);
                    let title = format!("About {}", spline_fitter::APP_NAME);
                    match buttons(ui, &p, &[Button::new("Close")], Some(0), Some(&title)) {
                        Some(_) => Answer::Reject,
                        None => Answer::Open,
                    }
                });
                !matches!(answer, Answer::Reject)
            }
            Dialog::PointsPerSide { value } => {
                let name = self.airfoil.as_ref().map(|a| a.display_name()).unwrap_or_default();
                let answer = open_dialog(ctx, &p, Spec::modal("Save fitted airfoil", size::DIALOG_CONFIRM), |ui| {
                    sentence(ui, &p, &format!("Save the fitted curve of {name} as coordinates in a .dat file."));
                    group_gap(ui);
                    row(ui, &p, "Points per side", "", |ui| {
                        let f = Field::new(control_width(ui), "Spaced closer toward the leading and trailing edge");
                        widgets::int_field(ui, &p, "points_per_side", value, (3, 100_000), f, IntOptions::default());
                    });
                    note(ui, &p, &points_note(*value), false);
                    group_gap(ui);
                    match buttons(ui, &p, &[Button::new("Choose file..."), Button::new("Cancel")], Some(0), None) {
                        Some(0) => Answer::Accept,
                        Some(_) => Answer::Reject,
                        None => Answer::Open,
                    }
                });
                match answer {
                    Answer::Accept => {
                        let n = *value;
                        self.after_dialog(move |app| app.save_airfoil(n));
                        false
                    }
                    Answer::Reject => {
                        self.set_status("Save cancelled");
                        false
                    }
                    Answer::Open => true,
                }
            }
            Dialog::Opening(opening) => {
                // Reads on, then shows how far it is.
                let more = opening.read(self.file_slice);
                let answer = open_dialog(ctx, &p, Spec::modal("Open project", size::DIALOG_CONFIRM).focus_later(), |ui| {
                    let reading = egui::FontId::proportional(typeface::READING);
                    let line = cut_name(ui, "Reading ", &opening.name(), "", &reading, ui.available_width());
                    ui.add(egui::Label::new(RichText::new(line).size(typeface::READING).color(p.ink)).truncate()).on_hover_text(opening.name());
                    ui.add_space(size::LABEL_GAP - ui.spacing().item_spacing.y);
                    progress_row(ui, &p, opening.progress());
                    ui.label(RichText::new("Cancel leaves the open project as it was.").color(p.pencil));
                    group_gap(ui);
                    match buttons(ui, &p, &[Button::new("Cancel")], Some(0), Some("Open project")) {
                        Some(_) => Answer::Reject,
                        None => Answer::Open,
                    }
                });
                match answer {
                    Answer::Reject => {
                        self.set_status("Open cancelled");
                        false
                    }
                    _ if more => {
                        ctx.request_repaint();
                        true
                    }
                    _ => {
                        let Dialog::Opening(opening) = dialog else { unreachable!() };
                        self.finish_opening(opening);
                        return;
                    }
                }
            }
            Dialog::Saving(saving) => {
                // Writes on, then shows how far it is.
                let more = saving.write(self.file_slice);
                let answer = open_dialog(ctx, &p, Spec::modal("Save project", size::DIALOG_CONFIRM).focus_later(), |ui| {
                    let name = saving.name();
                    let reading = egui::FontId::proportional(typeface::READING);
                    let line = cut_name(ui, "Writing ", &name, "", &reading, ui.available_width());
                    ui.add(egui::Label::new(RichText::new(line).size(typeface::READING).color(p.ink)).truncate()).on_hover_text(&name);
                    ui.add_space(size::LABEL_GAP - ui.spacing().item_spacing.y);
                    progress_row(ui, &p, saving.progress());
                    let base = egui::FontId::proportional(typeface::BASE);
                    let line = cut_name(ui, "Cancel leaves ", &name, " as it was.", &base, ui.available_width());
                    ui.add(egui::Label::new(RichText::new(line).color(p.pencil)).truncate());
                    group_gap(ui);
                    match buttons(ui, &p, &[Button::new("Cancel")], Some(0), Some("Save project")) {
                        Some(_) => Answer::Reject,
                        None => Answer::Open,
                    }
                });
                match answer {
                    Answer::Reject => {
                        self.set_status("Save cancelled");
                        false
                    }
                    _ if more => {
                        ctx.request_repaint();
                        true
                    }
                    _ => {
                        let Dialog::Saving(saving) = dialog else { unreachable!() };
                        self.finish_saving(saving);
                        return;
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Dialog::Update(update) => self.update_dialog(ctx, &p, update),
        };
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    /// The load window for several files: the list of them, the file
    /// selected in it as the load window shows one, the boxes that place
    /// them all; Load {n} airfoils, Cancel. The list takes the keys first;
    /// Enter loads, also on a check box.
    fn load_many_dialog(&mut self, ctx: &egui::Context, p: &Palette, many: &mut LoadMany) -> bool {
        const NONE_READ: &str = "None of the files could be read";
        let zoom_ms = self.zoom_ms;
        let (load, readable) = (many.load_label(), many.readable());
        let answer = open_dialog(ctx, p, Spec::modal(LOAD_MANY, size::DIALOG_LOAD_MANY).focus_later(), |ui| {
            let on_check = ui.memory(|m| m.focused()).is_some_and(|f| many.checks.contains(&f));
            let enter = on_check && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            load_many_content(ui, p, many, zoom_ms);
            group_gap(ui);
            if readable == 0 {
                reason(ui, p, Some(NONE_READ));
            }
            let row = [Button::new(&load).enabled(readable > 0, NONE_READ), Button::new("Cancel")];
            match buttons(ui, p, &row, Some(0), None) {
                Some(0) => Answer::Accept,
                Some(_) => Answer::Reject,
                None if enter && readable > 0 => Answer::Accept,
                None => Answer::Open,
            }
        });
        match answer {
            Answer::Open => true,
            Answer::Reject => {
                self.set_status("Cancelled: the airfoils were not loaded");
                false
            }
            Answer::Accept => {
                let files = std::mem::take(&mut many.files);
                self.load_many(files, many.frame);
                false
            }
        }
    }

    /// New NACA airfoil (Logbook section 7.7): the digits decoded as they
    /// are typed, the profile they make, Create when there are four.
    fn naca_dialog(&mut self, ctx: &egui::Context, p: &Palette, naca: &mut Naca) -> bool {
        let valid = naca.code.len() == 4 && naca.code.chars().all(|c| c.is_ascii_digit());
        let create = if valid { format!("Create NACA {}", naca.code) } else { "Create NACA airfoil".to_string() };
        let answer = open_dialog(ctx, p, Spec::modal("New NACA airfoil", size::DIALOG_NARROW), |ui| {
            // Two lines kept, the longest it says: the form stays put.
            sentence_in(ui, p, &decode(&naca.code), 2);
            ui.add_space(size::LABEL_GAP - ui.spacing().item_spacing.y);
            naca_profile(ui, p, naca, valid);
            group_gap(ui);
            row(ui, p, "Digits", "", |ui| {
                let tip = "Four digits: the camber in percent of the chord, its position in tenths\nof the chord, and the thickness in percent. 2412 has 2% camber at 40%\nof the chord and is 12% thick; 0012 is symmetric.";
                let width = widgets::spin_width(ui, &["0000"]);
                widgets::text_field(ui, p, "naca_code", &mut naca.code, width, "", 0).on_hover_text(tip);
                // Digits only, four at most: a pasted name with its digits keeps them.
                if naca.code.chars().any(|c| !c.is_ascii_digit()) || naca.code.len() > 4 {
                    naca.code = naca.code.chars().filter(char::is_ascii_digit).take(4).collect();
                }
            });
            row(ui, p, "Points per side", "", |ui| {
                let f = Field::new(control_width(ui), "Spaced closer toward the leading and trailing edge");
                widgets::int_field(ui, p, "naca_points", &mut naca.per_side, (10, NACA_POINTS), f, IntOptions::default());
            });
            note(ui, p, &points_note(naca.per_side), false);
            row(ui, p, "Trailing edge", "", |ui| {
                let items = [
                    (true, "Closed", "Modified thickness coefficient: a sharp trailing edge"),
                    (false, "Open", "Original thickness coefficient: a thin blunt trailing edge"),
                ];
                widgets::segmented_by_labels(ui, p, &mut naca.closed, &items);
            });
            group_gap(ui);
            const WHY: &str = "Type four digits, such as 2412 or 0012";
            reason(ui, p, (!valid).then_some(WHY));
            let widest = button_width(ui, "Create NACA 0000").max(button_width(ui, "Create NACA airfoil"));
            match buttons(ui, p, &[Button::new(&create).enabled(valid, WHY).at_least(widest), Button::new("Cancel")], Some(0), None) {
                Some(0) => Answer::Accept,
                Some(_) => Answer::Reject,
                None => Answer::Open,
            }
        });
        match answer {
            Answer::Accept if valid => {
                self.store.set_string("naca_code", &naca.code);
                self.store.set_int("naca_points", naca.per_side as i64);
                self.store.set_bool("naca_closed_te", naca.closed);
                let (code, n, c) = (naca.code.clone(), naca.per_side, naca.closed);
                self.new_naca_airfoil(&code, n, c);
                false
            }
            Answer::Open | Answer::Accept => true,
            Answer::Reject => false,
        }
    }

    /// Export CAD (Logbook section 7.7): the format as a segmented choice,
    /// what the scale makes of the chord.
    fn cad_dialog(&mut self, ctx: &egui::Context, p: &Palette, choice: &mut CadChoice) -> bool {
        let name = self.airfoil.as_ref().map(|a| a.display_name()).unwrap_or_default();
        // The chord the airfoil's lengths are given in.
        let chord = self.airfoil.as_ref().map(|a| a.chord_frame().length);
        let what = match self.projects.shown_run {
            Some(run) => format!("Export the fitted curve of {name}, run {run}, as exact B-splines."),
            None => format!("Export the fitted curve of {name} as exact B-splines."),
        };
        let answer = open_dialog(ctx, p, Spec::modal("Export CAD", size::DIALOG_FORM), |ui| {
            sentence(ui, p, &what);
            group_gap(ui);
            row(ui, p, "Format", "", |ui| {
                let items: Vec<(usize, &str, &str)> = CAD_FORMATS.iter().enumerate().map(|(k, f)| (k, f.0, f.1)).collect();
                widgets::segmented_by_labels(ui, p, &mut choice.format, &items);
            });
            let (_, filter, suffix) = CAD_FORMATS[choice.format];
            let full = filter.split(" (").next().unwrap_or(filter);
            note(ui, p, &format!("{full}, written as {suffix}"), false);
            row(ui, p, "Units", "", |ui| {
                let items: Vec<(&'static str, &str, &str)> = CAD_UNITS.iter().map(|u| (*u, *u, "")).collect();
                widgets::segmented_by_labels(ui, p, &mut choice.units, &items);
            });
            row(ui, p, "Scale", "", |ui| {
                let f = Field::new(control_width(ui), "The chord length of the exported airfoil, in these units.");
                widgets::scientific_field(ui, p, "cad_scale", &mut choice.scale, (1e-6, f64::INFINITY), 1.0, f);
            });
            if let Some(chord) = chord {
                note(ui, p, &format!("The coordinates are multiplied by {}", number(choice.scale / chord, ".4g")), false);
            }
            widgets::labelled_row(ui, p, "Sections", size::DIALOG_LABEL, true, "", |ui| {
                widgets::checkbox(ui, p, &mut choice.merge, "Merge sections into one curve").on_hover_text(
                    "Write the whole chain as a single B-spline (junctions become knots).\nOtherwise every section is its own curve.",
                );
            });
            widgets::labelled_row(ui, p, "Trailing edge", size::DIALOG_LABEL, true, "", |ui| {
                widgets::checkbox(ui, p, &mut choice.close_te, "Close a blunt trailing edge with a line");
            });
            group_gap(ui);
            match buttons(ui, p, &[Button::new("Export..."), Button::new("Cancel")], Some(0), None) {
                Some(0) => Answer::Accept,
                Some(_) => Answer::Reject,
                None => Answer::Open,
            }
        });
        match answer {
            Answer::Accept => {
                let c = choice.clone();
                self.after_dialog(move |app| app.export_cad(c));
                false
            }
            Answer::Reject => {
                self.set_status("Export cancelled");
                false
            }
            Answer::Open => true,
        }
    }

    /// Batch convert (Logbook section 7.7): the folders, "Not chosen" until
    /// they are, what the batch will do by its own naming and skip rules,
    /// and what stands in its way under the row it concerns.
    fn batch_dialog(&mut self, ctx: &egui::Context, p: &Palette, batch: &mut BatchDialog) -> bool {
        let parent = self.parent.as_ref();
        let (mut source, mut target) = (self.batch_source.clone(), self.batch_target.clone());
        let mut frame = self.batch_frame;
        let folders = (source.clone(), target.clone());
        let chosen = !source.is_empty() && !target.is_empty();
        if chosen && batch.listing.as_ref().is_none_or(|l| l.folders != folders) {
            list_folders(batch, &folders);
        }
        // The settings a fit would take, as the name they give a file.
        let settings = match (self.settings.spline_config(), self.settings.optimization_config()) {
            (Ok(c), Ok(o)) => Ok(spline_fitter::batch::output_name("x", &c, &o, self.settings.auto_tolerance, frame)),
            (Err(e), _) | (_, Err(e)) => Err(crate::fitting::settings_words(&e.0)),
        };
        let listing = batch.listing.as_ref().filter(|l| l.folders == folders);
        let summary = match (&settings, listing) {
            (Ok(key), Some(Listing { sources: Ok(files), existing: Ok(existing), .. })) => {
                let key = format!("{key}\n{}\n{}", folders.0, folders.1);
                if batch.summary.as_ref().is_none_or(|(k, _)| *k != key) {
                    let s = self.batch_summary(files, existing);
                    batch.summary = Some((key, s));
                }
                batch.summary.as_ref().map(|(_, s)| *s)
            }
            _ => None,
        };
        // What stands in the way, under its row.
        let source_problem = listing.and_then(|l| match &l.sources {
            Err(e) => Some(e.clone()),
            Ok(files) if files.is_empty() => Some("This folder holds no .dat files. Choose another folder.".to_string()),
            Ok(_) => None,
        });
        // The browser reads both folders at once: one failure is said once.
        let target_problem = listing.and_then(|l| match &l.existing {
            Err(e) if l.sources.as_ref().err() != Some(e) => Some(e.clone()),
            _ => None,
        });
        let fitted = summary.map(|s| s.files - s.skipped);
        let why_not = if source.is_empty() {
            Some("Choose a source folder".to_string())
        } else if target.is_empty() {
            Some("Choose a target folder".to_string())
        } else if settings.is_err() {
            // What is wrong is said in full in alert under the form.
            Some("Fix the settings first".to_string())
        } else if source_problem.is_some() || target_problem.is_some() {
            Some("Choose other folders".to_string())
        } else if summary.is_none() {
            Some("Reading the folders".to_string())
        } else if fitted == Some(0) {
            Some("Every file is in the target already".to_string())
        } else {
            None
        };
        let convert = match fitted {
            Some(n) if n > 0 => format!("Convert {}", format_count(n, "file")),
            _ => "Convert".to_string(),
        };
        let answer = open_dialog(ctx, p, Spec::modal("Batch convert", size::DIALOG_BATCH), |ui| {
            if ui.data_mut(|d| d.remove_temp::<bool>(picked_id())).is_some() {
                ui.input_mut(|i| {
                    i.pointer = Default::default();
                    i.events.retain(|e| !matches!(e, egui::Event::PointerButton { .. }));
                });
            }
            sentence(ui, p, "Fit every .dat file in a folder with the current settings, save each fit as .spline.dat in another folder, and keep the fits in the project.");
            group_gap(ui);
            for (label, title, folder, problem) in [("Source folder", "Source", &mut source, &source_problem), ("Target folder", "Target", &mut target, &target_problem)] {
                row(ui, p, label, "", |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if dialog_button(ui, p, &Button::new("Choose..."), false) {
                            if let Some(dir) = crate::parent::pick_folder(parent, title) {
                                *folder = dir.to_string_lossy().into_owned();
                            }
                            // Clicks on this window while the picker was open
                            // arrive after it: they press nothing.
                            ui.data_mut(|d| d.insert_temp(picked_id(), true));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            // A folder the browser picked shows by its name.
                            if folder.is_empty() {
                                ui.label(RichText::new("Not chosen").color(p.pencil));
                            } else {
                                let shown = crate::store::shown_path(folder);
                                let cut = cut_from_left(ui, shown, ui.available_width());
                                ui.label(RichText::new(cut).color(p.ink)).on_hover_text(shown);
                            }
                        });
                    });
                });
                if let Some(problem) = problem {
                    note(ui, p, problem, true);
                }
            }
            // Where each file is placed as it is read, as the load window
            // places one: by default where the file has it, in its units.
            widgets::labelled_row(ui, p, "Points", size::DIALOG_LABEL, true, "", |ui| {
                widgets::checkbox(ui, p, &mut frame.normalize, NORMALIZE.0).on_hover_text(NORMALIZE.1);
            });
            widgets::labelled_row(ui, p, "", size::DIALOG_LABEL, true, "", |ui| {
                widgets::checkbox(ui, p, &mut frame.align, ALIGN.0).on_hover_text(ALIGN.1);
            });
            if let Some(s) = summary.filter(|_| source_problem.is_none() && target_problem.is_none()) {
                group_gap(ui);
                let files = format_count(s.files, ".dat file");
                let text = match s.skipped {
                    0 => format!("{files}."),
                    k if k == s.files => format!("All {files} are already in the target with these settings."),
                    1 => format!("{files}. 1 is already in the target with these settings and is skipped."),
                    k => format!("{files}. {} are already in the target with these settings and are skipped.", spline_fitter::formatting::format_count_with(k, "", "").trim_end()),
                };
                sentence(ui, p, &text);
            } else if let Err(e) = &settings {
                group_gap(ui);
                ui.add(egui::Label::new(RichText::new(e).size(typeface::READING).color(p.alert)).wrap());
            }
            group_gap(ui);
            reason(ui, p, why_not.as_deref());
            let row = [Button::new(&convert).enabled(why_not.is_none(), why_not.as_deref().unwrap_or("")), Button::new("Close")];
            match buttons(ui, p, &row, Some(0), None) {
                Some(0) => Answer::Accept,
                Some(_) => Answer::Reject,
                None => Answer::Open,
            }
        });
        self.batch_source = source;
        self.batch_target = target;
        if frame != self.batch_frame {
            self.batch_frame = frame;
            self.store.set_bool("batch/normalize", frame.normalize);
            self.store.set_bool("batch/align", frame.align);
        }
        match answer {
            Answer::Accept => {
                self.start_batch();
                false
            }
            Answer::Reject => false,
            Answer::Open => true,
        }
    }

    /// How many airfoil files a batch would read and how many it would
    /// skip, by its own rules: a file is skipped when the target holds the
    /// file its fit would be written to.
    fn batch_summary(&self, files: &[String], existing: &HashSet<String>) -> Summary {
        let (Ok(config), Ok(opt)) = (self.settings.spline_config(), self.settings.optimization_config()) else {
            return Summary { files: files.len(), skipped: 0 };
        };
        let (auto, frame) = (self.settings.auto_tolerance, self.batch_frame);
        let skipped = files
            .iter()
            .filter(|name| {
                let stem = std::path::Path::new(name.as_str()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                existing.contains(&spline_fitter::batch::output_name(&stem, &config, &opt, auto, frame))
            })
            .count();
        Summary { files: files.len(), skipped }
    }

    /// Update (Logbook section 7.7, the desktop): what changed, the
    /// download with its bar, and a failure inside with the fix.
    #[cfg(not(target_arch = "wasm32"))]
    fn update_dialog(&mut self, ctx: &egui::Context, p: &Palette, update: &mut crate::update::UpdateDialog) -> bool {
        use crate::update::Failure;
        // A download that runs: whether it ended, then how far it is.
        let ended = update.download.as_mut().and_then(|d| d.poll());
        let downloading = update.download.is_some() && ended.is_none();
        let (mut stop, mut page) = (false, false);
        let answer = open_dialog(ctx, p, Spec::modal("Update", size::DIALOG_DOCUMENT).focus_later(), |ui| {
            let line = format!("{} {} is available. This is {}.", spline_fitter::APP_NAME, update.release.version, spline_fitter::VERSION);
            sentence(ui, p, &line);
            group_gap(ui);
            // What changed: the release's notes, as a document, as tall as
            // the window leaves.
            let below = 2.0 * size::INSET + size::CONTROL_HEIGHT + if update.failed.is_some() || downloading { 3.0 * typeface::READING_LINE } else { 0.0 };
            let used = ui.min_rect().height();
            let height = (room(ui) - used - below - 2.0 * size::LABEL_GAP).clamp(size::DIALOG_TEXT_MIN, size::DIALOG_TEXT);
            egui::Frame::new().fill(p.sheet).stroke(egui::Stroke::new(1.0, p.rule)).inner_margin(egui::Margin::same(size::LABEL_GAP as i8)).show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if update.release.notes.trim().is_empty() {
                        ui.label(RichText::new("This release has no notes.").color(p.pencil));
                    } else {
                        crate::update::notes_ui(ui, p, &update.release.notes);
                    }
                });
            });
            if let Some(failed) = &update.failed {
                group_gap(ui);
                ui.horizontal_top(|ui| {
                    let (lamp, _) = ui.allocate_exact_size(egui::vec2(size::GLYPH, typeface::READING_LINE), egui::Sense::hover());
                    Glyph::Cross.paint(ui.painter(), lamp.center(), size::LAMP, p.alert);
                    ui.add(egui::Label::new(RichText::new(failed.text()).size(typeface::READING).color(p.ink)).wrap().selectable(true));
                });
            }
            match &update.download {
                Some(download) if downloading => {
                    group_gap(ui);
                    let base = egui::FontId::proportional(typeface::BASE);
                    let line = cut_name(ui, "Downloading ", download.name(), "", &base, ui.available_width());
                    ui.add(egui::Label::new(RichText::new(line).color(p.ink)).truncate());
                    progress_row(ui, p, download.progress());
                    group_gap(ui);
                    stop = buttons(ui, p, &[Button::new("Cancel")], Some(0), None).is_some();
                    Answer::Open
                }
                _ => {
                    group_gap(ui);
                    let label = update.release.file.as_ref().map_or("Open the release page", |file| file.kind.button());
                    let row: Vec<Button> = match &update.failed {
                        Some(Failure::Download(_)) => vec![Button::new("Try again"), Button::new("Open the release page"), Button::new("Later")],
                        Some(Failure::Page(_)) => vec![Button::new("Try again"), Button::new("Later")],
                        None => vec![Button::new(label), Button::new("Later")],
                    };
                    let last = row.len() - 1;
                    match buttons(ui, p, &row, Some(0), Some("Update")) {
                        Some(0) => Answer::Accept,
                        Some(k) if k == last => Answer::Reject,
                        Some(_) => {
                            page = true;
                            Answer::Open
                        }
                        None => Answer::Open,
                    }
                }
            }
        });
        match (answer, ended) {
            // Closed: a download that runs is given up with it.
            (Answer::Reject, _) => false,
            (_, Some(Ok(path))) => {
                let release = update.release.clone();
                self.finish_update(ctx, &release, &path);
                false
            }
            (_, Some(Err(e))) => {
                update.download = None;
                update.failed = Some(Failure::Download(format!("The download failed: {e}. Try again, or download it from the release page.")));
                true
            }
            (Answer::Accept, _) => match &update.failed {
                Some(Failure::Page(_)) => self.open_release_page(update),
                _ => self.start_update(update),
            },
            _ if page => self.open_release_page(update),
            _ => {
                if stop {
                    // Cancel stops the download; the window stays.
                    update.download = None;
                } else if downloading {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                true
            }
        }
    }

    /// Preferences (Logbook section 7.7): Appearance, Motion and Runs,
    /// applied as they change; Close is the only button.
    fn show_preferences(&mut self, ctx: &egui::Context) {
        let Some(mut prefs) = self.preferences.take() else { return };
        let p = self.palette.clone();
        let mut mode = self.theme_mode;
        let (mut scroll, mut zoom) = (self.scroll_ms as usize, self.zoom_ms as usize);
        let mut profiles = self.explorer.profiles;
        let section = prefs.section;
        let raise = std::mem::take(&mut prefs.raise);
        let answer = open_dialog(ctx, &p, Spec::modeless(PREFERENCES, size::DIALOG_WIDE).focus_later().raised(raise), |ui| {
            let reset = |ui: &mut Ui, head: egui::Rect, name: &str, tip: &str, enabled: bool| {
                let at = egui::Rect::from_min_size(egui::pos2(head.right() - size::CONTROL_HEIGHT, head.top()), egui::Vec2::splat(size::CONTROL_HEIGHT));
                let r = on_top(ui, at, name, |ui| widgets::named_icon_button(ui, &p, Glyph::Reset, enabled, name, tip));
                answers_enter(ui, &r);
                r.clicked()
            };
            let appearance = group_head(ui, &p, "Appearance");
            if section == Section::Appearance {
                focus_here(ui, PREFERENCES);
            }
            row(ui, &p, "Mode", "", |ui| {
                let items: Vec<(ThemeMode, &str, &str)> = ThemeMode::ALL
                    .iter()
                    .map(|m| (*m, m.label(), if *m == ThemeMode::System { "Follow the light or dark setting of the system" } else { "" }))
                    .collect();
                widgets::segmented_by_labels(ui, &p, &mut mode, &items);
            });
            row(ui, &p, "Temperature", "", |ui| {
                ui.label(RichText::new("Cool").color(p.pencil));
                let width = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x - crate::fonts::layout_width(ui, "Warm", &egui::FontId::proportional(typeface::BASE))).min(size::SLIDER_WIDTH);
                let r = widgets::temperature_slider(ui, &p, &mut prefs.slider, width).on_hover_text("Tint the greys cool (blue) or warm (sand); neutral in the middle");
                if r.dragged() && prefs.slider.abs() <= 4 {
                    prefs.slider = 0;
                }
                if r.changed() {
                    prefs.pending = Some((prefs.slider, Instant::now()));
                }
                ui.label(RichText::new("Warm").color(p.pencil));
            });
            let readout = match prefs.slider {
                0 => "Neutral".to_string(),
                t if t < 0 => format!("Cool {}", -t),
                t => format!("Warm {t}"),
            };
            note(ui, &p, &readout, false);
            if reset(ui, appearance, "Neutral", "Untinted greys (the default)", prefs.slider != 0) {
                prefs.slider = 0;
                prefs.pending = Some((0, Instant::now() - Duration::from_millis(100)));
            }
            group_gap(ui);
            let motion = group_head(ui, &p, "Motion");
            if section == Section::Motion {
                focus_here(ui, PREFERENCES);
            }
            row(ui, &p, "Scrolling", "", |ui| {
                let f = Field::new(control_width(ui), "How long a wheel step glides in lists, tables, panels and documents; off jumps at once");
                widgets::int_field(ui, &p, "scroll_ms", &mut scroll, (0, 1000), f, MILLISECONDS);
            });
            row(ui, &p, "Zooming", "", |ui| {
                let f = Field::new(control_width(ui), "How long a wheel step glides when zooming a plot; off jumps at once");
                widgets::int_field(ui, &p, "zoom_ms", &mut zoom, (0, 1000), f, MILLISECONDS);
            });
            let defaults = (DEFAULT_SCROLL_MS as usize, DEFAULT_ZOOM_MS as usize);
            if reset(ui, motion, "Default", "350 milliseconds scrolling, 650 zooming", (scroll, zoom) != defaults) {
                (scroll, zoom) = defaults;
            }
            group_gap(ui);
            group_head(ui, &p, "Runs");
            widgets::labelled_row(ui, &p, "Profiles", size::DIALOG_LABEL, true, "", |ui| {
                widgets::checkbox(ui, &p, &mut profiles, "Show each airfoil's outline in the log").on_hover_text(crate::profiles::TOOLTIP);
            });
            group_gap(ui);
            match buttons(ui, &p, &[Button::new("Close")], Some(0), None) {
                Some(_) => Answer::Reject,
                None => Answer::Open,
            }
        });
        if mode != self.theme_mode {
            self.set_theme(Some(mode), None);
        }
        if (scroll as u64, zoom as u64) != (self.scroll_ms, self.zoom_ms) {
            self.set_motion(scroll as u64, zoom as u64);
        }
        if profiles != self.explorer.profiles {
            self.set_log_profiles(profiles);
        }
        let closing = matches!(answer, Answer::Reject);
        let due = prefs.pending.is_some_and(|(_, t)| t.elapsed() >= Duration::from_millis(60));
        if let (true, Some((v, _))) = (due || closing, prefs.pending) {
            if v != self.temperature {
                self.set_theme(None, Some(v));
            }
            prefs.pending = None;
        } else if prefs.pending.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        if !closing && self.preferences.is_none() {
            self.preferences = Some(prefs);
        }
    }

    /// Keyboard shortcuts (Logbook section 7.7): every key, grouped by
    /// where it works, with a field that finds a key or an action. Not
    /// modal; F1 again closes it.
    fn show_shortcuts(&mut self, ctx: &egui::Context) {
        let Some(mut window) = self.shortcuts.take() else { return };
        let p = self.palette.clone();
        let mut toggled = false;
        let raise = std::mem::take(&mut window.raise);
        let answer = open_dialog(ctx, &p, Spec::modeless(SHORTCUTS, size::DIALOG_DOCUMENT).raised(raise), |ui| {
            // F1 in its own window closes it too.
            toggled = !ctx.embed_viewports() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1));
            widgets::text_field(ui, &p, "shortcuts_filter", &mut window.filter, ui.available_width(), "Find a key or an action", 0);
            group_gap(ui);
            let found = crate::keys::matching(&window.filter);
            let below = size::INSET + size::CONTROL_HEIGHT;
            let height = (room(ui) - ui.min_rect().height() - below).clamp(size::DIALOG_TEXT_MIN, size::DIALOG_DOCUMENT);
            let mut list = egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]);
            // It opens at the top of the list, whatever the focus moving to
            // the filter as it opens asks.
            if ctx.data(|d| d.get_temp::<u8>(opened_id(SHORTCUTS))).unwrap_or(0) < 3 {
                list = list.vertical_scroll_offset(0.0);
            }
            list.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if found.is_empty() {
                    ui.label(RichText::new(format!("No key or action matches \"{}\".", window.filter.trim())).color(p.pencil));
                }
                let font = egui::FontId::proportional(typeface::BASE);
                for (k, (group, keys)) in found.iter().enumerate() {
                    if k > 0 {
                        ui.add_space(size::INSET);
                    }
                    group_head(ui, &p, group);
                    for (action, key) in keys {
                        // The key at the right; the action wraps in what is
                        // left of the row, so a long one never runs into it.
                        let width = ui.available_width();
                        let right = width - size::SCROLL_BAR - size::CONTROL_GAP;
                        let key_galley = ui.painter().layout_no_wrap(key.to_string(), font.clone(), p.pencil);
                        let room = (right - key_galley.size().x - size::CONTROL_GAP).max(size::DIALOG_LABEL);
                        let action_galley = ui.painter().layout(action.to_string(), font.clone(), p.ink, room);
                        let lines = action_galley.size().y + size::ROW_HEIGHT - typeface::BASE_LINE;
                        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, lines.max(size::ROW_HEIGHT)), egui::Sense::hover());
                        let pad = (size::ROW_HEIGHT - typeface::BASE_LINE) / 2.0;
                        ui.painter().galley(egui::pos2(rect.left(), rect.top() + pad), action_galley, p.ink);
                        ui.painter().galley(egui::pos2(rect.left() + right - key_galley.size().x, rect.top() + pad), key_galley, p.pencil);
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{action}: {key}")));
                    }
                }
            });
            group_gap(ui);
            match buttons(ui, &p, &[Button::new("Close")], Some(0), None) {
                Some(_) => Answer::Reject,
                None => Answer::Open,
            }
        });
        if !(toggled || matches!(answer, Answer::Reject)) && self.shortcuts.is_none() {
            self.shortcuts = Some(window);
        }
    }
}

/// The sentence under a folder that could not be read.
fn unreadable(error: &str) -> String {
    format!("Cannot read this folder: {}.", crate::messages::lower_first(error).trim_end_matches('.'))
}

/// Asks for the names in a batch's folders: on the desktop it reads them
/// at once; the browser answers later (`BatchDialog::listed`).
fn list_folders(batch: &mut BatchDialog, folders: &(String, String)) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let source = std::path::Path::new(&folders.0);
        let target = std::path::Path::new(&folders.1);
        let gone = |p: &std::path::Path| if p.is_dir() { None } else { Some("This folder no longer exists. Choose it again.".to_string()) };
        let sources = match gone(source) {
            Some(e) => Err(e),
            None => spline_fitter::batch::airfoil_files(source).map_err(|e| unreadable(&e.0)),
        };
        let existing = match gone(target) {
            Some(e) => Err(e),
            None => std::fs::read_dir(target)
                .map(|entries| entries.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
                .map_err(|e| unreadable(&e.to_string())),
        };
        batch.listing = Some(Listing { folders: folders.clone(), sources, existing });
        batch.summary = None;
    }
    #[cfg(target_arch = "wasm32")]
    if batch.asked.as_ref() != Some(folders) {
        batch.asked = Some(folders.clone());
        crate::web::list_batch(&folders.0, &folders.1);
    }
}

/// The decoded airfoil's profile, 280 by 60, drawn as the log draws its
/// profiles (the outline in a thin ink line, 1.5 times as tall as true),
/// the chord as a thin chain line in the rule grey. Without four digits
/// the room stays with only the chord across it, so nothing below it moves.
fn naca_profile(ui: &mut Ui, p: &Palette, naca: &mut Naca, valid: bool) {
    let [w, h] = size::NACA_PROFILE;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    let chain = crate::theme::Line::Chain;
    if !valid {
        chain.draw(ui.painter(), &[rect.left_center(), rect.right_center()], egui::Stroke::new(chain.width(), p.rule), 0.0);
        return;
    }
    let key = (naca.code.clone(), naca.closed);
    if naca.outline.as_ref().is_none_or(|(k, _)| *k != key) {
        // At most 200 points a side, whatever the field says: the drawing
        // is 280 wide.
        let points = spline_fitter::bspline_varpro::airfoil::Naca4::new(&naca.code, naca.closed).map(|n| n.points(200)).unwrap_or_default();
        naca.outline = Some((key, crate::profiles::fitted(&points, egui::vec2(w, h))));
    }
    let Some((_, outline)) = &naca.outline else { return };
    if outline.len() < 2 {
        return;
    }
    let points: Vec<egui::Pos2> = outline.iter().map(|q| rect.min + q.to_vec2()).collect();
    // The chord: from the leading edge (the leftmost point) to the trailing edge.
    let leading = points.iter().copied().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or(rect.left_center());
    let trailing = egui::pos2((points[0].x + points[points.len() - 1].x) / 2.0, (points[0].y + points[points.len() - 1].y) / 2.0);
    chain.draw(ui.painter(), &[leading, trailing], egui::Stroke::new(chain.width(), p.rule), 0.0);
    ui.painter().add(egui::Shape::line(points, egui::Stroke::new(crate::theme::Line::Thin.width(), p.ink)));
}

/// About Airfoil Spline Fitter: the name, the version, the one line, the
/// licence, the source, and the embedded fonts with their licence; a copy
/// icon at the right of the version line copies it.
fn about_content(ui: &mut Ui, p: &Palette, licence: &mut bool) {
    // Inside the main window the title, "About Airfoil Spline Fitter", is
    // the first line and names it; in a window of its own the name is.
    if !ui.ctx().embed_viewports() {
        let name = RichText::new(spline_fitter::APP_NAME).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink);
        ui.add(egui::Label::new(name));
    }
    let version = version_line();
    let line = ui.label(RichText::new(&version).color(p.pencil)).rect;
    // The copy icon at the block's right, centred on the line it copies.
    let right = ui.max_rect().right();
    let copy = egui::Rect::from_center_size(egui::pos2(right - size::CONTROL_HEIGHT / 2.0, line.center().y), egui::Vec2::splat(size::CONTROL_HEIGHT));
    // What it copies, as the tooltip says it: the name and the version.
    let text = format!("{} {}", spline_fitter::APP_NAME, version.trim_start_matches("Version "));
    let copied = on_top(ui, copy, "copy_version", |ui| widgets::copy_button(ui, p, true, &format!("Copy the version: {text}")));
    answers_enter(ui, &copied);
    if copied.clicked() && crate::parent::copy_text(ui.ctx(), text).is_ok() {
        widgets::mark_copied(ui.ctx(), &copied);
    }
    group_gap(ui);
    sentence(ui, p, ABOUT_LINE);
    group_gap(ui);
    row(ui, p, "Licence", "", |ui| ui.label(RichText::new(env!("CARGO_PKG_LICENSE")).color(p.ink)));
    row(ui, p, "Source", "", |ui| {
        if link(ui, p, SOURCE.trim_start_matches("https://"), SOURCE) {
            let _ = open_address(ui.ctx(), SOURCE);
        }
    });
    row(ui, p, "Fonts", "", |ui| ui.label(RichText::new("B612, under the SIL Open Font License 1.1").color(p.ink)));
    ui.horizontal(|ui| {
        ui.add_space(size::DIALOG_LABEL + size::LABEL_GAP);
        if disclosure(ui, p, if *licence { "Hide the licence" } else { "Show the licence" }, *licence) {
            *licence = !*licence;
        }
    });
    if *licence {
        let height = (room(ui) - ui.min_rect().height() - 2.0 * size::INSET - size::CONTROL_HEIGHT).clamp(size::DIALOG_TEXT_MIN, size::DIALOG_TEXT);
        egui::Frame::new().fill(p.sheet).stroke(egui::Stroke::new(1.0, p.rule)).inner_margin(egui::Margin::same(size::LABEL_GAP as i8)).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(FONT_LICENCE).color(p.ink)).wrap().selectable(true));
            });
        });
    }
}

/// The load window's body: what was read; where the reader found mistakes,
/// the table of them with a check box each; the preview of the points where
/// they load, ringing those the checked corrections remove; and the boxes
/// that place the airfoil. Clicking a row zooms the preview to it; clicking
/// it again shows the whole airfoil.
/// `focus`: Normalize takes the focus as the window opens (a file without
/// mistakes in the window for one file).
fn read_report_content(ui: &mut Ui, p: &Palette, report: &mut ReadReport, motion_ms: u64, focus: bool) {
    const PREVIEW_MIN: f32 = 104.0;
    const PREVIEW_MAX: f32 = 280.0;
    report.checks.clear();
    report.place();
    // The note under the preview (two lines), the two boxes with the note
    // under them, then the buttons.
    let note_height = 2.0 * typeface::MICRO_LINE;
    let boxes = size::INSET + 2.0 * (size::CONTROL_HEIGHT + size::CONTROL_GAP) + 2.0 + typeface::MICRO_LINE;
    let after = size::INSET + note_height + size::CONTROL_GAP + boxes + size::INSET + size::CONTROL_HEIGHT;
    if report.has_mistakes() {
        mistakes_table(ui, p, report, after, PREVIEW_MIN);
        // A correction checked or not moves what loads.
        report.place();
    } else {
        let decimals = match report.parsed.read_precision() {
            0 => "as whole numbers".to_string(),
            1 => "with 1 decimal".to_string(),
            d => format!("with {d} decimals"),
        };
        let points = format_count(report.parsed.read_points.len(), "point");
        sentence(ui, p, &format!("{} holds {points}, written {decimals}.", report.source));
        group_gap(ui);
    }

    // The preview, of the points where they load.
    let points = report.placed_points().to_vec();
    let xy = |i: &usize| [points[*i].x, points[*i].y];
    if report.view.follow {
        report.view.fit(crate::plots::bounds_of(points.iter().map(|q| [q.x, q.y])));
    }
    let removed: Vec<usize> = report.findings().iter().zip(&report.accept).filter(|(_, a)| **a).flat_map(|(f, _)| f.removes.iter().copied()).collect();
    let kept_back: Vec<usize> = report.findings().iter().zip(&report.accept).filter(|(_, a)| !**a).flat_map(|(f, _)| f.removes.iter().copied()).collect();
    let selected: Vec<usize> = report.selected.map_or(vec![], |i| report.findings()[i].removes.clone());
    let line: Vec<[f64; 2]> = (0..points.len()).filter(|i| !removed.contains(i)).map(|i| xy(&i)).collect();
    // x/c and y/c where what loads is at unit chord and level.
    let unit = spline_fitter::geometry::ChordFrame::at_unit_chord(report.loads());
    let axes = crate::plots::Axes {
        x_label: if unit { "x/c" } else { "x" },
        y_label: if unit { "y/c" } else { "y" },
        log_x: false,
        log_y: false,
        x_ticks: None,
        whole_x: false,
        y_ticks: None,
        whole_y: false,
        equal_aspect: true,
        marker_pad: crate::plots::marker_pad(size::MARKED_RING, 1.5),
        profile: false,
        key: &[],
    };
    let preview = (room(ui) - ui.min_rect().height() - after + size::INSET).clamp(PREVIEW_MIN, PREVIEW_MAX);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), preview), egui::Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    crate::plots::show_plot(&mut child, p, "read_report_preview", &mut report.view, &axes, motion_ms, |c| {
        use crate::plots::Marker;
        // Drawing order: the outline that is loaded, the data, then the rings.
        c.polyline(line.iter().copied(), egui::Stroke::new(crate::theme::Line::Thin.width(), p.edge), crate::theme::Line::Thin);
        c.markers(points.iter().map(|q| [q.x, q.y]), Marker::Circle, size::DATA_RING, p.edge, egui::Stroke::NONE);
        let ring = |stroke: egui::Color32, width: f32| egui::Stroke::new(width, stroke);
        c.markers(kept_back.iter().map(xy), Marker::Circle, size::EXTREMUM_DOT + 1.0, egui::Color32::TRANSPARENT, ring(p.pencil, 1.5));
        c.markers(removed.iter().map(xy), Marker::Circle, size::EXTREMUM_DOT + 1.0, egui::Color32::TRANSPARENT, ring(p.alert, 1.5));
        c.markers(selected.iter().map(xy), Marker::Circle, size::MARKED_RING, egui::Color32::TRANSPARENT, ring(p.ink, 1.5));
    });
    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
    if report.has_mistakes() {
        muted(
            ui,
            p,
            "The line joins the points that are loaded. Rings mark the points the checked corrections remove, grey rings
the mistakes left in. Click a row to zoom to it; scroll to zoom, drag to pan.",
        );
    } else {
        muted(ui, p, "The line joins the points that are loaded, where they load. Scroll to zoom, drag to pan.");
    }
    group_gap(ui);

    // Where the airfoil is placed: by default where the file has it.
    if focus && !report.has_mistakes() {
        focus_here(ui, report.title());
    }
    let mut frame = report.frame;
    let boxes = placing_rows(ui, p, &mut frame);
    report.checks.extend(boxes);
    if frame != report.frame {
        report.frame = frame;
        report.place();
    }
    note(ui, p, &chord_words(report.loads()), false);
}

/// The rows that place the airfoils as they load, Normalize and Align
/// under the label Points: their check boxes' ids.
fn placing_rows(ui: &mut Ui, p: &Palette, frame: &mut LoadFrame) -> [egui::Id; 2] {
    let normalize = row(ui, p, "Points", "", |ui| widgets::checkbox(ui, p, &mut frame.normalize, NORMALIZE.0).on_hover_text(NORMALIZE.1));
    let align = row(ui, p, "", "", |ui| widgets::checkbox(ui, p, &mut frame.align, ALIGN.0).on_hover_text(ALIGN.1));
    [normalize.id, align.id]
}

/// What the chord of the points that load is: "The chord is 250 long and
/// level", "The chord is 1 long and turned 3.2 degrees".
fn chord_words(points: &[Vec2]) -> String {
    let Some(chord) = spline_fitter::geometry::Chord::of(points) else {
        return "The points have no chord: their ends are farthest apart.".to_string();
    };
    let length = number(chord.length(), ".4g");
    let d = chord.direction();
    let degrees = d.y.atan2(d.x).to_degrees();
    if degrees.abs() < 0.05 {
        format!("The chord is {length} long and level.")
    } else {
        format!("The chord is {length} long and turned {} degrees.", number(degrees, ".1f"))
    }
}

/// The body of the load window for several files: the list at the left, as
/// tall as the column beside it; in that column the file selected as the
/// load window shows one file (what was read, its mistakes, its preview),
/// or why it could not be read, and the boxes that place every file.
fn load_many_content(ui: &mut Ui, p: &Palette, many: &mut LoadMany, motion_ms: u64) {
    many.checks.clear();
    // The list keeps 6 rows under its head at least.
    let least = size::CONTROL_HEIGHT + 6.0 * size::ROW_HEIGHT;
    let height = many.column.max(least);
    let column = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = size::INSET;
            ui.allocate_ui_with_layout(egui::vec2(size::LOAD_LIST, height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(size::LOAD_LIST);
                files_list(ui, p, many, height);
            });
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
                let frame = many.frame;
                let selected = many.selected;
                let mut placed = frame;
                match many.files.get_mut(selected) {
                    Some(Ok(report)) => {
                        if report.frame != frame {
                            report.frame = frame;
                            report.place();
                        }
                        report.checks.clear();
                        // Each file its own table and preview.
                        ui.push_id(("load_many", selected), |ui| read_report_content(ui, p, report, motion_ms, false));
                        placed = report.frame;
                        many.checks.append(&mut report.checks);
                    }
                    Some(Err(unread)) => {
                        let reason = unread.reason.trim_end().trim_end_matches('.');
                        sentence(ui, p, &format!("{reason}. It is not loaded; the other files are."));
                        group_gap(ui);
                        let boxes = placing_rows(ui, p, &mut placed);
                        many.checks.extend(boxes);
                    }
                    None => {}
                }
                many.frame = placed;
                ui.min_rect().height()
            })
            .inner
        })
        .inner;
    // The list ends with the tallest column shown yet, from the next frame:
    // the buttons stay where they are as other files are selected.
    if column > many.column + 0.5 {
        many.column = column;
        ui.ctx().request_repaint();
    }
}

/// The list of the load window for several files: per file its name, its
/// points and the count of its mistakes where it has any (in alert), or
/// that it was not read, under a head on the frame as the mistakes table's.
/// A click selects a file; with the keys Up and Down move the selection,
/// Home and End to the ends. The selected row's tooltip says it all.
fn files_list(ui: &mut Ui, p: &Palette, many: &mut LoadMany, height: f32) {
    const ROW: f32 = size::ROW_HEIGHT;
    const HEAD: f32 = size::CONTROL_HEIGHT;
    let font = egui::FontId::proportional(typeface::BASE);
    let header = crate::fonts::bold_id(typeface::BASE);
    let heads = ["File", "Points", "Mistakes"];
    struct Line {
        name: String,
        points: String,
        mistakes: String,
        tip: String,
        read: bool,
    }
    let lines: Vec<Line> = many
        .files
        .iter()
        .map(|f| match f {
            Ok(r) => {
                let (points, mistakes) = (r.parsed.read_points.len(), r.findings().len());
                let tip = match mistakes {
                    0 => format!("{} holds {}", r.source, format_count(points, "point")),
                    m => format!("{} holds {} and has {}", r.source, format_count(points, "point"), format_count(m, "mistake")),
                };
                let mistakes = if mistakes == 0 { String::new() } else { format_count_with(mistakes, "", "").trim_end().to_string() };
                Line { name: r.source.clone(), points: format_count_with(points, "", "").trim_end().to_string(), mistakes, tip, read: true }
            }
            Err(u) => Line { name: u.source.clone(), points: String::new(), mistakes: String::new(), tip: u.reason.clone(), read: false },
        })
        .collect();
    let painter = ui.painter().clone();
    let width = |text: &str, font: &egui::FontId| painter.layout_no_wrap(text.to_string(), font.clone(), p.ink).size().x;
    // Points and mistakes as wide as their widest text; the name takes the rest.
    let points_w = lines.iter().map(|l| width(&l.points, &font)).fold(width(heads[1], &header), f32::max) + size::INSET;
    let mistakes_w = lines.iter().map(|l| width(&l.mistakes, &font)).fold(width(heads[2], &header), f32::max) + size::INSET;
    const NOT_READ: &str = "Not read";
    let cells = |ui: &Ui, r: egui::Rect, line: Option<&Line>| {
        let name_room = r.width() - points_w - mistakes_w - 2.0 * size::CELL_PADDING;
        let right = |x: f32, text: &str, font: egui::FontId, color: egui::Color32| {
            ui.painter().text(egui::pos2(x - size::CELL_PADDING, r.center().y), egui::Align2::RIGHT_CENTER, text, font, color);
        };
        let (points_end, end) = (r.right() - mistakes_w, r.right());
        let at = egui::pos2(r.left() + size::CELL_PADDING, r.center().y);
        match line {
            None => {
                ui.painter().text(at, egui::Align2::LEFT_CENTER, heads[0], header.clone(), p.ink);
                right(points_end, heads[1], header.clone(), p.ink);
                right(end, heads[2], header.clone(), p.ink);
            }
            Some(line) => {
                let name = cut_name(ui, "", &line.name, "", &font, name_room.max(0.0));
                ui.painter().text(at, egui::Align2::LEFT_CENTER, name, font.clone(), p.ink);
                if line.read {
                    right(points_end, &line.points, font.clone(), p.ink);
                    right(end, &line.mistakes, font.clone(), p.alert);
                } else {
                    right(end, NOT_READ, font.clone(), p.pencil);
                }
            }
        }
    };

    let outline = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), height));
    ui.spacing_mut().item_spacing.y = 0.0;
    let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), HEAD), egui::Sense::hover());
    ui.painter().rect_filled(head, 0.0, p.frame);
    cells(ui, head, None);

    // The keys move the selection while a row has them.
    let rows = many.files.len();
    let mut moved = None;
    let row_ids: Vec<egui::Id> = (0..rows).map(|i| ui.scope_id().with(("load_many_row", i))).collect();
    if ui.memory(|m| m.focused()).is_some_and(|f| row_ids.contains(&f)) {
        let page = ((height - HEAD) / ROW).floor().max(1.0) as usize;
        ui.input_mut(|i| {
            let s = many.selected;
            for (key, to) in [
                (egui::Key::ArrowDown, (s + 1).min(rows - 1)),
                (egui::Key::ArrowUp, s.saturating_sub(1)),
                (egui::Key::PageDown, (s + page).min(rows - 1)),
                (egui::Key::PageUp, s.saturating_sub(page)),
                (egui::Key::Home, 0),
                (egui::Key::End, rows - 1),
            ] {
                if i.consume_key(egui::Modifiers::NONE, key) {
                    moved = Some(to);
                }
            }
        });
    }
    if let Some(to) = moved {
        many.select(to);
        many.focus_row = Some(to);
    }

    // A row the keys moved to is scrolled into view by as little as shows it.
    let view = height - HEAD;
    let mut area = egui::ScrollArea::vertical().id_salt("load_many_list").max_height(view).auto_shrink([false, false]);
    if let Some(to) = moved {
        let (top, bottom) = (to as f32 * ROW, (to + 1) as f32 * ROW);
        let offset = if top < many.offset { top } else if bottom > many.offset + view { bottom - view } else { many.offset };
        area = area.vertical_scroll_offset(offset);
    }
    let mut clicked = None;
    let mut focused = false;
    // The list takes the keys as the window opens: its first row.
    focus_here(ui, LOAD_MANY);
    let shown = area.show_rows(ui, ROW, rows, |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for i in range {
            let line = &lines[i];
            let rect = ui.allocate_space(egui::vec2(ui.available_width(), ROW)).1;
            let row = ui.interact(rect, row_ids[i], egui::Sense::click());
            let fill = if many.selected == i {
                Some(p.selected)
            } else if row.hovered() {
                Some(p.hover)
            } else if (i / 3) % 2 == 1 {
                Some(p.band)
            } else {
                None
            };
            if let Some(fill) = fill {
                ui.painter().rect_filled(rect, 0.0, fill);
            }
            if row.has_focus() {
                ui.painter().add(widgets::focus_border(p, rect, egui::CornerRadius::ZERO));
            }
            cells(ui, rect, Some(line));
            if many.focus_row == Some(i) {
                row.request_focus();
                focused = true;
            }
            let selected = many.selected == i;
            row.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, selected, &line.name));
            let row = row.on_hover_text(&line.tip);
            if row.clicked() {
                row.request_focus();
                clicked = Some(i);
            }
        }
    });
    many.offset = shown.state.clamped_offset().y;
    if focused {
        many.focus_row = None;
    }
    ui.painter().rect_stroke(outline, 0.0, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
    ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
    if let Some(i) = clicked {
        many.select(i);
    }
}

/// The mistakes part of the load window: the sentence and the table, as
/// many rows as leave the preview its least (3 at least, 6 at most).
fn mistakes_table(ui: &mut Ui, p: &Palette, report: &mut ReadReport, after: f32, preview_min: f32) {
    const ROW: f32 = size::ROW_HEIGHT;
    const HEAD: f32 = size::CONTROL_HEIGHT;
    const MAX_ROWS: usize = 6;
    const FEWEST_ROWS: usize = 3;
    let mistakes = report.findings().len();
    let removed: usize = report.findings().iter().zip(&report.accept).filter(|(_, a)| **a).map(|(f, _)| f.removed()).sum();
    let all = report.parsed.read_points.len();
    let message = if removed == 0 {
        format!(
            "{} has {} {} that would make the fitted curve loop or turn back. With no correction checked, it is loaded as read.",
            report.source,
            mistakes,
            if mistakes == 1 { "mistake" } else { "mistakes" },
        )
    } else {
        format!(
            "{} has {} {} that would make the fitted curve loop or turn back. With the checked corrections the airfoil leaves out {} of its {} points.",
            report.source,
            mistakes,
            if mistakes == 1 { "mistake" } else { "mistakes" },
            removed,
            all,
        )
    };
    sentence(ui, p, &message);
    group_gap(ui);

    // The table, its preview and what is under it share what the window
    // leaves: the table shows 6 rows, fewer (3 at least) where the preview
    // would otherwise be smaller than its least.
    let left = room(ui) - ui.min_rect().height() - HEAD - size::INSET - after;
    let rows_fit = ((left - preview_min) / ROW).floor().max(0.0) as usize;
    let rows_shown = mistakes.min(rows_fit.clamp(FEWEST_ROWS, MAX_ROWS));

    let font = egui::FontId::proportional(typeface::BASE);
    let header = crate::fonts::bold_id(typeface::BASE);
    // x and y with the decimals the file's values use (a mistyped value
    // with more shows them, as it counts among the values read).
    let decimals = report.parsed.read_precision().clamp(0, 12);
    let coordinate = |v: f64| number(v, &format!(".{decimals}f"));
    let rows: Vec<[String; 4]> = report
        .findings()
        .iter()
        .map(|f| [f.line.map_or(String::new(), |l| l.to_string()), coordinate(f.point.x), coordinate(f.point.y), f.description()])
        .collect();
    let painter = ui.painter().clone();
    let width = |text: &str, font: &egui::FontId| painter.layout_no_wrap(text.to_string(), font.clone(), p.ink).size().x;
    let heads = ["Line", "x", "y", "Mistake"];
    // The check box, then line, x and y as wide as their widest text; the mistake takes the rest.
    let check = size::CONTROL_HEIGHT;
    let widths: Vec<f32> = (0..3).map(|c| rows.iter().map(|r| width(&r[c], &font)).fold(width(heads[c], &header), f32::max) + size::INSET).collect();
    let cells = |ui: &Ui, r: egui::Rect, texts: [&str; 4], head: bool| {
        let mut x = r.left() + check;
        for (c, text) in texts.iter().enumerate() {
            let font = if head { header.clone() } else { font.clone() };
            let color = p.ink;
            // Numbers right-aligned in their column, the words left.
            if c < 3 {
                let right = x + widths[c] - size::CELL_PADDING;
                ui.painter().text(egui::pos2(right, r.center().y), egui::Align2::RIGHT_CENTER, *text, font, color);
                x += widths[c];
            } else {
                let at = egui::pos2(x + size::CELL_PADDING, r.center().y);
                let room = (r.right() - at.x - size::CELL_PADDING).max(0.0);
                let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                let galley = ui.painter().layout_job(job);
                ui.painter().galley(egui::pos2(at.x, at.y - galley.size().y / 2.0), galley, color);
            }
        }
    };
    let check_rect = |r: egui::Rect| egui::Rect::from_min_size(egui::pos2(r.left() + (check - size::CHECK_BOX) / 2.0, r.center().y - size::CHECK_BOX / 2.0), egui::Vec2::splat(size::CHECK_BOX));
    ui.spacing_mut().item_spacing.y = 0.0;

    // The head, on the frame: a check box for all of them.
    let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), HEAD), egui::Sense::hover());
    ui.painter().rect_filled(head, 0.0, p.frame);
    let mut every = report.accept.iter().all(|a| *a);
    let partly = !every && report.accept.iter().any(|a| *a);
    let all_box = on_top(ui, check_rect(head), "check_all", |ui| widgets::tristate_checkbox(ui, p, &mut every, partly, ""));
    report.checks.push(all_box.id);
    let toggled = all_box.on_hover_text("Make all corrections or none").changed();
    if toggled {
        report.accept.iter_mut().for_each(|a| *a = every);
    }
    cells(ui, head, heads, true);

    let mut clicked = None;
    egui::ScrollArea::vertical().id_salt("read_report").max_height(ROW * rows_shown as f32).auto_shrink([false, true]).show_rows(ui, ROW, rows.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for i in range {
            let r = &rows[i];
            let (rect, row) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
            // Banded in threes; the row shown in the preview selected.
            let fill = if report.selected == Some(i) {
                Some(p.selected)
            } else if row.hovered() {
                Some(p.hover)
            } else if (i / 3) % 2 == 1 {
                Some(p.band)
            } else {
                None
            };
            if let Some(fill) = fill {
                ui.painter().rect_filled(rect, 0.0, fill);
            }
            // With the keys, the row's outline in the edge grey, as a field's.
            if row.has_focus() {
                ui.painter().add(widgets::focus_border(p, rect, egui::CornerRadius::ZERO));
            }
            let check = on_top(ui, check_rect(rect), ("check", i), |ui| widgets::checkbox(ui, p, &mut report.accept[i], ""));
            report.checks.push(check.id);
            check.on_hover_text("Make this correction");
            cells(ui, rect, [&r[0], &r[1], &r[2], &r[3]], false);
            if row.on_hover_text("Show it in the preview; click again for the whole airfoil").clicked() {
                clicked = Some(i);
            }
        }
    });
    // Ctrl+C copies the row shown in the preview, tab separated as the
    // rows of the explorer's tables.
    if let Some(row) = report.selected.and_then(|i| rows.get(i)) {
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            ui.ctx().copy_text(row.join("\t"));
        }
    }
    ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
    group_gap(ui);
    if let Some(i) = clicked {
        report.toggle_selected(i);
    }
}


/// The texts of a toggle with settings, and how it shows in the legend
/// strip: its swatch, and its name where every name fits.
struct SplitToggle<'a> {
    text: &'a str,
    tooltip: &'a str,
    arrow_tooltip: &'a str,
    id: &'a str,
    swatch: crate::plots::Swatch,
    show_name: bool,
    /// Whether there is a curve for it to draw on: without, the toggle is
    /// disabled, its arrow and settings stay live.
    live: bool,
}

/// Whether the settings drop-down of a toggle (`id`) is open.
pub fn settings_open(ctx: &egui::Context, id: &str) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique(id))).unwrap_or(false)
}

/// Where a popover of the legend strip opens: the strip stands under the
/// profile, so upward, over the profile, its left edge on its arrow's.
/// Where that does not fit, egui takes the first other place that does:
/// above with its right edge on the arrow's, then below, then beside.
const POPOVER_ALIGN: egui::RectAlign = egui::RectAlign::TOP_START;

/// Whether the popover `popup_id` of the arrow `arrow` opens upward this
/// frame, so its chevron points the way it opens: the place egui gives it
/// (the side it picks for the size the popover had when last shown, moved
/// into the window as every area is) has its middle above the arrow's.
/// Before it was first shown its size is unknown and egui places it as a
/// point, as here.
fn popover_opens_upward(popup_id: egui::Id, arrow: &egui::Response) -> bool {
    let popup = egui::Popup::new(popup_id, arrow.ctx.clone(), arrow, arrow.layer_id).align(POPOVER_ALIGN);
    let Some(anchor) = popup.get_anchor_rect() else {
        return true;
    };
    let placed = popup.get_popup_rect().unwrap_or_else(|| popup.get_best_align().align_rect(&anchor, egui::Vec2::ZERO, 0.0));
    // An area is kept inside the window, unless it is taller.
    let window = arrow.ctx.content_rect();
    let spare = (placed.height() - window.height()).max(0.0);
    let top = placed.top().min(window.bottom() + spare - placed.height()).max(window.top() - spare);
    // Beside the arrow and centred on it, it opens neither way: up, as set.
    top + placed.height() / 2.0 <= anchor.center().y + 0.5
}

/// A toggle of the legend strip with a popover of settings above it;
/// returns whether it was toggled and whether a setting changed.
fn split_toggle(
    ui: &mut Ui,
    p: &crate::theme::Palette,
    toggle: SplitToggle,
    on: &mut bool,
    content: impl FnOnce(&mut Ui) -> bool,
) -> (bool, bool) {
    let SplitToggle { text, tooltip: tip, arrow_tooltip: arrow_tip, id, swatch, show_name, live } = toggle;
    let mut toggled = false;
    let mut changed = false;
    ui.horizontal(|ui| {
        // The toggle and its arrow, a point apart.
        ui.spacing_mut().item_spacing.x = 1.0;
        let left = egui::CornerRadius { nw: size::CONTROL_RADIUS, sw: size::CONTROL_RADIUS, ne: 0, se: 0 };
        let r = ui.add_enabled_ui(live, |ui| widgets::legend_toggle(ui, p, text, show_name, *on, tip, left, |painter, centre, look| swatch.paint(painter, p, centre, look))).inner;
        if r.clicked() {
            *on = !*on;
            toggled = true;
        }
        let right = egui::CornerRadius { nw: 0, sw: 0, ne: size::CONTROL_RADIUS, se: size::CONTROL_RADIUS };
        // The popover stays open while the rest of the window is used; its
        // arrow or Escape closes it. Whether it is open is kept here, not
        // as egui's one open popup: a combo box inside it opens a list,
        // which would take that place and close it.
        let popup_id = egui::Id::unique(id);
        let mut open = settings_open(ui.ctx(), id);
        let arrow = widgets::legend_arrow(ui, p, *on && live, open, arrow_tip, right, |arrow| popover_opens_upward(popup_id, arrow));
        if arrow.clicked() {
            open = !open;
        }
        let frame = egui::Frame::popup(ui.style()).inner_margin(0);
        let popup = egui::Popup::from_response(&arrow)
            .id(popup_id)
            .align(POPOVER_ALIGN)
            .frame(frame)
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks);
        // Until the popover was first laid out, where it opens is not
        // known, nor which way the arrow points: it is laid out once,
        // unseen and untouchable, and the arrow points its way from the
        // next frame on.
        let measured = egui::AreaState::load(ui.ctx(), popup_id).is_some_and(|s| s.size.is_some());
        let popup = if open || measured {
            popup.open_bool(&mut open)
        } else {
            ui.ctx().request_repaint();
            popup.open(true).sizing_pass(true)
        };
        popup.show(|ui| {
            egui::Frame::new().inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                changed = content(ui);
            });
        });
        ui.ctx().data_mut(|d| d.insert_temp(popup_id, open));
    });
    (toggled, changed)
}

/// The texts of the plot's toggles that have settings.
pub const CURVE_TOGGLE: &str = "Curve";
pub const COMB_TOGGLE: &str = "Curvature comb";
/// The Curvature points toggle's name.
pub const EXTREMA_TOGGLE: &str = "Curvature points";
pub const DEVIATION_TOGGLE: &str = "Deviation";

/// The Curve toggle and its sampling density.
pub fn curve_toggle(app: &mut App, ui: &mut Ui, show_name: bool) {
    use crate::plots::CURVE_DENSITIES;
    let p = app.palette.clone();
    let live = app.overlays_live();
    let plot = &mut app.main_plot;
    let mut density = plot.curve_density as f64;
    let toggle = SplitToggle {
        text: CURVE_TOGGLE,
        tooltip: "Display the fitted curve.\nUse the arrow for its sampling density.",
        arrow_tooltip: "Curve settings",
        id: "curve_settings",
        swatch: crate::plots::Swatch::Curve,
        show_name,
        live,
    };
    let (toggled, changed) = split_toggle(ui, &p, toggle, &mut plot.show_curve, |ui| {
        let mut changed = false;
        form_row(ui, &p, "Density", true, "", |ui| {
            let fmt = |v: f64| format!("{}", v.round() as i64);
            let parse = |t: &str| widgets::parse_scientific(t).map(f64::round);
            let step = |v: f64, k: i32| step_1_2_5(v, k);
            let f = widgets::NumberFormat { format: &fmt, parse: &parse, step: &step };
            let range = (CURVE_DENSITIES.0 as f64, CURVE_DENSITIES.1 as f64);
            changed |= widgets::number_field(
                ui,
                &p,
                "curve_density",
                &mut density,
                range,
                Field::new(
                    widgets::spin_width(ui, &[&fmt(range.0), &fmt(range.1)]),
                    "Points the curve is drawn through in each section, evenly spaced\nalong its parameter. More keeps it smooth when zoomed in far.",
                ),
                &f,
            );
        });
        changed
    });
    plot.curve_density = (density.round() as usize).clamp(CURVE_DENSITIES.0, CURVE_DENSITIES.1);
    if toggled || changed {
        plot.refresh_curve();
    }
}

/// A popover's controls are all this wide: the widest of its fields.
fn popover_width(ui: &Ui) -> f32 {
    widgets::spin_width(ui, &["1000.0000", "1e+09"]).max(widgets::combo_width(ui, &QUANTITIES))
}

/// The most points a side a NACA airfoil is made with: as many as the
/// points a fitted airfoil is saved with at most. Without an end, a slip of
/// the hand asked for more points than the memory holds, which ends the app.
pub const NACA_POINTS: usize = 100_000;

/// What the comb's Scale and Density fields take; a kept setting outside
/// is brought inside when it is read.
pub const COMB_HEIGHTS: (f64, f64) = (0.0, 1000.0);
pub const COMB_DENSITIES: (usize, usize) = (5, 2000);

/// The Curvature comb toggle and its settings: the quantity, the law
/// (compressed or linear), the scale (automatic, or fixed in chords where
/// the quantity is 1) and the density.
pub fn comb_toggle(app: &mut App, ui: &mut Ui, show_name: bool) {
    use crate::plots::CombLaw;
    let p = app.palette.clone();
    let live = app.overlays_live();
    let plot = &mut app.main_plot;
    let mut settings = plot.comb;
    let toggle = SplitToggle {
        text: COMB_TOGGLE,
        tooltip: "Display the curvature as teeth along the curve's normal,\nin the side colours on alternate sections.\nUse the arrow for its quantity, law, scale and density.",
        arrow_tooltip: "Curvature comb settings",
        id: "comb_settings",
        swatch: crate::plots::Swatch::Comb,
        show_name,
        live,
    };
    let (toggled, changed) = split_toggle(ui, &p, toggle, &mut plot.comb_on, |ui| {
        let mut changed = false;
        let width = popover_width(ui);
        form_row(ui, &p, "Quantity", true, "", |ui| {
            changed |= widgets::named_combo(ui, &p, "comb_quantity", "Quantity", &mut settings.quantity, &QUANTITIES, width, "")
        });
        form_row(ui, &p, "Law", true, "", |ui| {
            let laws = [
                (CombLaw::Compressed, "Compressed", "Large values grow as their logarithm, as in the trace:\nthe nose stays in view"),
                (CombLaw::Linear, "Linear", "Every tooth in proportion to the quantity"),
            ];
            changed |= widgets::segmented(ui, &p, &mut settings.law, &laws, width);
        });
        form_row(ui, &p, "Scale", true, "", |ui| {
            let scales = [
                (true, "Auto", "The median tooth is 8 points long at any zoom"),
                (false, "Fixed", "A tooth is the size below, in chords, for each unit of the quantity:\none value draws one length in every run.\nCompressed, it grows as its logarithm beyond 1"),
            ];
            changed |= widgets::segmented(ui, &p, &mut settings.auto, &scales, width);
        });
        form_row(ui, &p, "Fixed scale", !settings.auto, "", |ui| {
            let mut h = settings.height;
            let fmt = |v: f64| spline_fitter::formatting::number(v, ".4f");
            let parse = |t: &str| widgets::parse_scientific(t);
            let step = |v: f64, k: i32| v + 0.01 * k as f64;
            let f = widgets::NumberFormat { format: &fmt, parse: &parse, step: &step };
            let tip = "Length of a tooth, in chords, for each unit of the quantity on the\nairfoil scaled to a unit chord (compressed: up to 1, then as its\nlogarithm). The comb looks the same at any size of the data.";
            ui.add_enabled_ui(!settings.auto, |ui| {
                changed |= widgets::number_field(ui, &p, "comb_height", &mut h, COMB_HEIGHTS, Field::new(width, tip), &f);
            });
            settings.height = h;
        });
        form_row(ui, &p, "Density", true, "", |ui| {
            changed |= widgets::int_field(ui, &p, "comb_density", &mut settings.density, COMB_DENSITIES, Field::new(width, "Teeth in each section"), IntOptions::default())
        });
        changed
    });
    let measured = (plot.comb.quantity, plot.comb.density) != (settings.quantity, settings.density);
    plot.comb = settings;
    if toggled || (changed && plot.comb_on && measured) {
        plot.refresh_comb();
    }
}

/// The deviation scales the Scale field takes.
pub const DEVIATION_SCALES: (f64, f64) = (0.001, 1e9);

/// `k` steps along 1, 2, 5, 10, 20, ... from `v` (from the step below or
/// above `v` when it is between two).
pub fn step_1_2_5(v: f64, k: i32) -> f64 {
    if !(v.is_finite() && v > 0.0) || k == 0 {
        return v;
    }
    // Index on the 1-2-5 ladder: 3 per decade.
    let ladder = |i: i32| [1.0, 2.0, 5.0][i.rem_euclid(3) as usize] * 10f64.powi(i.div_euclid(3));
    let mut i = 3 * v.log10().floor() as i32;
    while ladder(i + 1) <= v * (1.0 + 1e-9) {
        i += 1;
    }
    // `i` is the rung at or below `v`; from between two rungs one step
    // either way takes the nearer rung on that side.
    let on_rung = (ladder(i) - v).abs() <= 1e-9 * v;
    ladder(if k < 0 && !on_rung { i + k + 1 } else { i + k })
}

/// The Deviation toggle and its scale: automatic (a deviation as large as
/// the reference is 14 points long) or fixed (so many times its size).
pub fn deviation_toggle(app: &mut App, ui: &mut Ui, show_name: bool) {
    let p = app.palette.clone();
    let live = app.overlays_live();
    let plot = &mut app.main_plot;
    let mut scale = plot.deviation_scale;
    let mut auto = plot.deviation_auto;
    let toggle = SplitToggle {
        text: DEVIATION_TOGGLE,
        tooltip: "Display each data point's distance from the curve, drawn outward:\na dot for a point outside the curve, a ring for one inside,\nin alert beyond the tolerance. The phantom line is the tolerance.\nUse the arrow for the scale.",
        arrow_tooltip: "Deviation settings",
        id: "deviation_settings",
        swatch: crate::plots::Swatch::Deviation,
        show_name,
        live,
    };
    let (toggled, _) = split_toggle(ui, &p, toggle, &mut plot.deviation_on, |ui| {
        let mut changed = false;
        let width = popover_width(ui);
        form_row(ui, &p, "Scale", true, "", |ui| {
            let scales = [
                (true, "Auto", "A deviation as large as the tolerance (else the largest)\nis 14 points long at any zoom"),
                (false, "Fixed", "So many times its size as the field below says"),
            ];
            changed |= widgets::segmented(ui, &p, &mut auto, &scales, width);
        });
        form_row(ui, &p, "Fixed scale", !auto, "", |ui| {
            let fmt = |v: f64| spline_fitter::formatting::number(v, "g");
            let parse = |t: &str| widgets::parse_scientific(t);
            let step = |v: f64, k: i32| step_1_2_5(v, k);
            let f = widgets::NumberFormat { format: &fmt, parse: &parse, step: &step };
            ui.add_enabled_ui(!auto, |ui| {
                changed |= widgets::number_field(
                    ui,
                    &p,
                    "deviation_scale",
                    &mut scale,
                    DEVIATION_SCALES,
                    Field::new(width, "How many times the real distance the deviations and the\ntolerance line are drawn: 1 is true to size."),
                    &f,
                );
            });
        });
        changed
    });
    plot.deviation_scale = scale;
    plot.deviation_auto = auto;
    if toggled {
        plot.refresh_deviation();
    }
}

/// The Curvature points toggle: the curvature extrema the report counts
/// and the inflections, on the profile and in the trace; its arrow opens
/// the option of the data's own curvature in the trace.
pub fn extrema_toggle(app: &mut App, ui: &mut Ui, show_name: bool) {
    let p = app.palette.clone();
    let live = app.overlays_live();
    let mut data_curvature = app.trace.data_curvature;
    let plot = &mut app.main_plot;
    let toggle = SplitToggle {
        text: EXTREMA_TOGGLE,
        tooltip: "Mark the curvature extrema the fit report counts (dots)
and the inflections, where the curvature changes sign (rings).
Use the arrow for the data's own curvature in the trace.",
        arrow_tooltip: "Curvature points settings",
        id: "extrema_settings",
        swatch: crate::plots::Swatch::Points,
        show_name,
        live,
    };
    let (toggled, _) = split_toggle(ui, &p, toggle, &mut plot.show_extrema, |ui| {
        widgets::checkbox(ui, &p, &mut data_curvature, crate::trace::DATA_CURVATURE)
            .on_hover_text("The circle through each point and its neighbours, as a dot
in the curvature channel: noise or a mistyped point shows
as a cloud or a spike around the fitted line.")
            .changed()
    });
    if toggled {
        plot.refresh_extrema();
    }
    app.trace.data_curvature = data_curvature;
}

#[cfg(test)]
mod tests {
    use super::{decode, scale_ratio, step_1_2_5};
    use eframe::egui;

    /// The NACA dialog's sentence says what `Naca4` makes of the digits,
    /// for every code: symmetric (or without camber) exactly where the
    /// sides mirror each other, without thickness exactly where they meet.
    #[test]
    fn the_naca_digits_are_decoded_as_made() {
        use spline_fitter::bspline_varpro::airfoil::Naca4;
        for k in 0..10_000 {
            let code = format!("{k:04}");
            let said = decode(&code);
            assert!(said.starts_with(&format!("NACA {code}: ")), "{said}");
            let points = Naca4::new(&code, true).unwrap().points(21);
            let n = points.len();
            let mirrored = (0..n).all(|i| (points[i].y + points[n - 1 - i].y).abs() < 1e-12);
            let flat = (0..n).all(|i| (points[i].y - points[n - 1 - i].y).abs() < 1e-12);
            assert_eq!(mirrored, said.contains("symmetric") || said.contains("no camber"), "{said}");
            assert_eq!(flat, said.contains("no thickness"), "{said}");
        }
        assert_eq!(decode("2412"), "NACA 2412: 2% camber at 40% chord, 12% thick.");
        assert_eq!(decode("241"), "Type four digits: the camber, its position and the thickness.");
    }

    /// A path too long for its place is cut from the left at a separator,
    /// a file name in the middle, keeping its extension and the last 8
    /// characters of its stem (the detail of Logbook section 7.7, 1.6).
    #[test]
    fn long_paths_and_names_are_cut_where_they_stay_readable() {
        use super::{cut_from_left, cut_name};
        use crate::fonts::layout_width;
        use eframe::egui;
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let base = egui::FontId::proportional(crate::theme::typeface::BASE);
            let path = r"C:\Users\someone\AppData\Local\Temp\airfoils\uiuc";
            assert_eq!(cut_from_left(ui, path, 1000.0), path, "it fits");
            // Room for part of "Local": the cut goes on to the separator.
            let width = layout_width(ui, r"…cal\Temp\airfoils\uiuc", &base);
            assert_eq!(cut_from_left(ui, path, width), r"…\Temp\airfoils\uiuc");
            // A last name longer than the room alone is cut where it must be.
            let width = layout_width(ui, "…oils", &base);
            assert_eq!(cut_from_left(ui, "D:/airfoils", width), "…oils");

            let name = "airfoil_library_2026_final.asfproj";
            let whole = format!("Reading {name}");
            assert_eq!(cut_name(ui, "Reading ", name, "", &base, 1000.0), whole);
            let width = layout_width(ui, &whole, &base) - 20.0;
            let cut = cut_name(ui, "Reading ", name, "", &base, width);
            assert!(cut.starts_with("Reading airfoil_") && cut.ends_with("…26_final.asfproj"), "{cut}");
            assert!(layout_width(ui, &cut, &base) <= width, "{cut}");
            let whole = format!("Cancel leaves {name} as it was.");
            let width = layout_width(ui, &whole, &base) - 20.0;
            let cut = cut_name(ui, "Cancel leaves ", name, " as it was.", &base, width);
            assert!(cut.starts_with("Cancel leaves airfoil_") && cut.ends_with("…26_final.asfproj as it was."), "{cut}");
        });
        // No painter takes the fonts' texture here.
        output.textures_delta.clear();
    }

    /// A dialog's place in the main window's points, in the points of a
    /// dialog window on a monitor of another scale: the same pixels. The
    /// main window at 100 % beside a 150 % primary monitor where the dialog
    /// is made: 1500 points there are 1000 of the dialog's.
    #[test]
    fn a_dialog_is_placed_in_its_own_monitor_s_points() {
        let at = egui::pos2(1500.0, 300.0);
        assert_eq!(at * scale_ratio(Some(1.0), Some(1.5)), egui::pos2(1000.0, 200.0));
        assert_eq!(at * scale_ratio(Some(1.5), Some(1.5)), at);
        assert_eq!(at * scale_ratio(None, Some(1.5)), at, "unknown: as it is");
    }

    /// The wheel walks the deviation scale along 1, 2, 5, 10, ...; from
    /// between two rungs it lands on the nearer one in that direction.
    #[test]
    fn the_scale_steps_along_1_2_5() {
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b;
        for (v, k, want) in [(1.0, 1, 2.0), (2.0, 1, 5.0), (5.0, 1, 10.0), (10.0, -1, 5.0), (1.0, -1, 0.5), (1.0, 3, 10.0), (3.0, 1, 5.0), (3.0, -1, 2.0), (1000.0, 2, 5000.0), (0.002, -1, 0.001)] {
            assert!(close(step_1_2_5(v, k), want), "{v} {k}: {}", step_1_2_5(v, k));
        }
    }
}
