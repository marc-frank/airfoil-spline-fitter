//! Opening, creating, saving and exporting airfoils, fits and projects.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use spline_fitter::analysis::default_tolerance;
use spline_fitter::bspline_varpro::airfoil::{resample, trailing_edge_segment, Naca4};
use spline_fitter::bspline_varpro::export::{self, merge_curves, Units};
use spline_fitter::formatting::file_stem;
use spline_fitter::geometry::{AirfoilData, Split};
use spline_fitter::io::{airfoil_data_text, decode, parse_airfoil_text, spline_data_text, ParsedAirfoil, SplineFile};
use spline_fitter::project::{read_project_text, LoadedProject, ProjectFile, ProjectReader, ProjectWriter};
use spline_fitter::{Result, Vec2};

use crate::app::App;
use crate::dialogs::{CadChoice, Dialog, ReadReport};

/// Fewest pasted coordinates that make an airfoil.
const MIN_PASTED_POINTS: usize = 5;

/// How long a frame reads on in a project being opened, or writes on in
/// one being saved, before the window is drawn again: the bar moves ten
/// times a second.
pub const FILE_SLICE: Duration = Duration::from_millis(100);
/// The share of a project the first slice has to read or write for the
/// project to open or be saved without the dialog: such a project is open,
/// or saved, within a second.
const AT_ONCE: f32 = 0.1;

/// A project being read, a slice of time a frame, in the dialog that shows
/// how far the reading is.
pub struct Opening {
    reader: ProjectReader,
    path: PathBuf,
    /// The file is one to list among the recent files.
    recent: bool,
}

impl Opening {
    /// Reads on for `slice`, a step at least; false when the file is read.
    pub fn read(&mut self, slice: Duration) -> bool {
        let start = Instant::now();
        loop {
            if !self.reader.advance() {
                return false;
            }
            if start.elapsed() >= slice {
                return true;
            }
        }
    }

    /// The share of the file that is read, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.reader.progress()
    }

    /// The file's name.
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// A project being saved: its text made a slice of time a frame, in the
/// dialog that shows how far the writing is. The file is written when the
/// text is whole, so giving the saving up leaves the file as it was.
pub struct Saving {
    writer: ProjectWriter,
    path: PathBuf,
    /// The path becomes the project's file (Save project as).
    becomes: bool,
    /// The project's stamp when the saving began: what changed since is
    /// not in the file.
    stamp: u64,
    /// What goes on once the project is saved: the action that asked
    /// whether to save first.
    pub then: Option<Box<dyn FnOnce(&mut App)>>,
}

impl Saving {
    /// Writes on for `slice`, a step at least; false when the text is whole.
    pub fn write(&mut self, slice: Duration) -> bool {
        let start = Instant::now();
        loop {
            if !self.writer.advance() {
                return false;
            }
            if start.elapsed() >= slice {
                return true;
            }
        }
    }

    /// The share of the project that is written, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.writer.progress()
    }

    /// The file's name.
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// A save the browser finishes later (it asks where to save, or writes
/// the file in its own time, and then says so): what the save was of, and
/// what goes on when it is done.
pub struct SavedLater {
    /// The project's stamp when its text was made: what changed since is
    /// not in the file.
    pub stamp: u64,
    /// The action that asked whether to save first.
    pub then: Option<Box<dyn FnOnce(&mut App)>>,
}

/// Where a project comes from: a file, or the text of one the browser read.
enum ProjectSource {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Path(PathBuf),
    /// Read by the browser; `path` when it can be written back.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Text {
        name: String,
        text: String,
        path: Option<String>,
    },
}

/// What a finished save says: the browser downloads the file.
const SAVED: &str = if cfg!(target_arch = "wasm32") { "Downloaded" } else { "Saved" };

fn extension(path: &Path) -> String {
    path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

fn plural(k: usize) -> &'static str {
    if k == 1 {
        ""
    } else {
        "s"
    }
}

/// The files the app opens, by their extensions: airfoil coordinates and
/// projects. What is dropped on the window and what the side bar's Open
/// offers are these.
pub const OPENABLE: [&str; 2] = ["dat", "asfproj"];

impl App {
    /// The side bar's Open: any file the app opens, an airfoil or a
    /// project (the menu's entries each ask for one kind).
    pub fn on_open(&mut self) {
        if self.fitting() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self
            .file_dialog()
            .set_title("Open")
            .set_directory(crate::parent::home())
            .add_filter("Airfoils and projects", &OPENABLE)
            .add_filter("Airfoil data", &["dat"])
            .add_filter("Spline project", &["asfproj"])
            .pick_file()
        {
            self.open_path(&path);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_file("Open", "Airfoils and projects", &OPENABLE);
    }

    /// File > Open airfoil.
    pub fn on_open_airfoil(&mut self) {
        if self.fitting() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self
            .file_dialog()
            .set_title("Open airfoil")
            .set_directory(crate::parent::home())
            .add_filter("Airfoil data", &["dat"])
            .pick_file()
        {
            self.load_airfoil(&path);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_file("Open airfoil", "Airfoil data", &["dat"]);
    }

    /// Opens a file the browser read: an airfoil or a project.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn open_bytes(&mut self, name: &str, bytes: &[u8], path: Option<&str>) {
        if self.fitting() {
            self.set_status("Cancel the running fit to open a file");
            return;
        }
        let ext = extension(Path::new(name));
        if ext == ".asfproj" {
            self.open_project_from(ProjectSource::Text { name: name.to_string(), text: decode(bytes), path: path.map(String::from) });
        } else if ext == ".dat" {
            let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let parsed = parse_airfoil_text(&decode(bytes), Some(&stem));
            self.set_parsed_airfoil(Ok(parsed), &stem, path.unwrap_or(""));
        } else {
            self.set_status(format!("Unsupported file type: {ext}"));
        }
    }

    /// Opens an airfoil or project file (recent files, drag and drop).
    pub fn open_path(&mut self, path: &Path) {
        if self.fitting() {
            self.set_status("Cancel the running fit to open a file");
            return;
        }
        // The browser reopens a file it was allowed to keep; it answers later.
        #[cfg(target_arch = "wasm32")]
        crate::web::reopen(&path.to_string_lossy());
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !path.is_file() {
                self.store.remove_recent(&path.to_string_lossy());
                self.fail(format!("File not found: {}", path.display()));
                return;
            }
            if extension(path) == ".asfproj" {
                self.open_project(path);
            } else {
                self.load_airfoil(path);
            }
        }
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn load_airfoil(&mut self, path: &Path) {
        let ext = extension(path);
        if ext != ".dat" {
            self.set_status(format!("Unsupported file type: {ext}"));
            return;
        }
        let filename = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let parsed = spline_fitter::io::read_text(path).map(|text| parse_airfoil_text(&text, Some(&filename)));
        self.set_parsed_airfoil(parsed, &filename, &path.to_string_lossy());
    }

    /// Makes a read airfoil file the airfoil; `path` is empty for one the
    /// browser read.
    fn set_parsed_airfoil(&mut self, parsed: Result<Option<ParsedAirfoil>>, filename: &str, path: &str) {
        let parsed = match parsed {
            Err(e) => return self.fail(format!("Failed to load: {e}")),
            Ok(None) => return self.fail("No coordinates found in the file"),
            Ok(Some(p)) => p,
        };
        let name = parsed.name.clone().unwrap_or_else(|| filename.to_string());
        let source = Path::new(path).file_name().map_or_else(|| format!("{filename}.dat"), |f| f.to_string_lossy().into_owned());
        self.offer_corrections(parsed, &source, filename, &name, path, "Loaded", |p| p);
    }

    /// Loads a read airfoil; when the reader found mistakes, first shows
    /// them and lets the user choose which corrections to make (all by
    /// default). `precision` adjusts the read precision.
    fn offer_corrections(&mut self, parsed: ParsedAirfoil, source: &str, filename: &str, name: &str, path: &str, verb: &str, precision: fn(i32) -> i32) {
        if parsed.cleanup.any() {
            self.dialog = Some(Dialog::ReadReport(ReadReport::new(parsed, source, filename, name, path, verb, precision)));
        } else {
            self.set_airfoil(parsed.coords, filename, name, precision(parsed.precision), path, verb);
        }
    }

    /// Puts `coords` on screen as an airfoil of the project: added to it,
    /// or the one it holds already, with its latest fit (a file's `path`
    /// goes to the recent files); false when the coordinates cannot be
    /// split.
    pub fn set_airfoil(&mut self, coords: Vec<Vec2>, filename: &str, name: &str, precision: i32, path: &str, verb: &str) -> bool {
        // The airfoil is built before anything changes, so a failure leaves
        // the window as it was.
        let most = coords.len().saturating_sub(1).max(1);
        // Cut as the fit will cut it; settings that cannot be fitted yet
        // leave it to the section count.
        let sections = self.settings.sections.value.value.min(most);
        let split = self.settings.spline_config().map_or(Split::from(sections), |c| Split { sections, ..c.split() });
        let airfoil = match AirfoilData::new(coords, split, filename, name, precision) {
            Ok(a) => a,
            Err(e) => {
                self.fail(format!("Failed to load: {e}"));
                return false;
            }
        };
        let id = self.projects.file.get_or_insert_with(ProjectFile::default).add_airfoil(airfoil);
        self.projects.touch();
        if !path.is_empty() {
            self.projects.sources.insert(id.clone(), path.to_string());
            self.store.add_recent(Path::new(path));
        }
        self.show_airfoil(&id);
        if let Some(run) = self.projects.last_run_of(&id).cloned() {
            self.show_run(&run);
        }
        if let Some(a) = &self.airfoil {
            let status =
                format!("{verb}: {} ({} points, {} sections: {})", a.display_name(), a.coordinates.len(), a.num_sections(), a.section_sizes());
            self.set_status(status);
        }
        true
    }

    /// Puts an airfoil of the project on screen, without a fit; false when
    /// the project does not hold it.
    pub fn show_airfoil(&mut self, id: &str) -> bool {
        let Some(airfoil) = self.projects.file.as_ref().and_then(|f| f.airfoil(id)).cloned() else { return false };
        self.projects.current = Some(id.to_string());
        self.projects.shown_run = None;
        self.quiet = true;
        self.settings.sections.value.set_max(airfoil.coordinates.len().saturating_sub(1).max(1));
        self.fit = None;
        self.main_plot.set_data(&airfoil.coordinates);
        self.loss.reset();
        self.airfoil = Some(airfoil);
        self.update_auto_tolerance();
        self.accept_settings_quietly();
        true
    }

    /// Puts another airfoil of the project on screen, with its latest fit
    /// (the one that takes the place of a removed airfoil, a restored one).
    pub fn switch_airfoil(&mut self, id: &str) {
        if self.fitting() {
            return self.set_status("Cancel the running fit to show another airfoil");
        }
        if !self.show_airfoil(id) {
            return;
        }
        let last = self.projects.last_run_of(id).cloned();
        if let Some(run) = &last {
            self.show_run(run);
        }
        let Some(a) = &self.airfoil else { return };
        let fit = last.map_or_else(|| "not fitted yet".to_string(), |r| format!("run {}", r.number));
        let status = format!("Showing {} ({} points), {fit}", a.display_name(), a.coordinates.len());
        self.set_status(status);
    }

    /// The airfoil on screen cut another way, in the window and the project.
    pub fn set_current_split(&mut self, airfoil: AirfoilData) {
        if let (Some(file), Some(id)) = (self.projects.file.as_mut(), self.projects.current.as_deref()) {
            if let Some(kept) = file.airfoil_mut(id) {
                *kept = airfoil.clone();
            }
        }
        self.airfoil = Some(airfoil);
    }

    /// No airfoil on screen: the window as at its start.
    pub fn clear_airfoil(&mut self) {
        self.airfoil = None;
        self.fit = None;
        self.projects.current = None;
        self.projects.shown_run = None;
        self.main_plot.set_data(&[]);
        self.loss.reset();
    }

    /// The file the airfoil on screen was read from, else the project's.
    pub fn airfoil_source(&self) -> String {
        let read = self.projects.current.as_ref().and_then(|id| self.projects.sources.get(id)).cloned();
        read.or_else(|| self.projects.path.as_ref().map(|p| p.to_string_lossy().into_owned())).unwrap_or_default()
    }

    /// File > New project: an empty project.
    pub fn on_new_project(&mut self) {
        if self.fitting() {
            return;
        }
        if !self.confirm_discard("Cancelled: the project stays open", |app| app.on_new_project()) {
            return;
        }
        self.clear_airfoil();
        self.reset_project();
        self.set_status("New project");
    }

    /// Edit > Remove airfoil from project: asks when it has runs.
    pub fn confirm_remove_airfoil(&mut self) {
        let Some(id) = self.projects.current.clone().filter(|_| !self.fitting()) else { return };
        let k = self.projects.runs().iter().filter(|r| r.airfoil == id).count();
        if k == 0 {
            return self.remove_current_airfoil();
        }
        let name = self.projects.airfoil_name(&id).to_string();
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title: "Remove airfoil".into(),
            message: format!("Remove {name} and its {k} run{} from the project? Edit > Restore deleted runs brings them back.", plural(k)),
            accept: "Remove".into(),
            other: None,
            save_first: false,
            default_accept: true,
            cancelled: String::new(),
            then: Box::new(|app: &mut App| app.remove_current_airfoil()),
        }));
    }

    /// Records this frame's program changes as quiet ones.
    pub fn accept_settings_quietly(&mut self) {
        self.history.on_change(self.settings.values(), true, web_time::Instant::now());
        self.history.commit(&self.settings.values());
        self.accept_settings();
        self.quiet = false;
    }

    /// Sets the tolerance from the airfoil when Auto is checked.
    pub fn update_auto_tolerance(&mut self) {
        if let (true, Some(a)) = (self.settings.auto_tolerance, &self.airfoil) {
            self.settings.tolerance = default_tolerance(&a.coordinates, a.precision).max(1e-9);
        }
    }

    /// Edit > Paste airfoil: a file on the clipboard, or coordinates as text.
    pub fn on_paste(&mut self) {
        if self.fitting() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.paste_text(&arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default());
        // The browser answers later (crate::web::Incoming::Text).
        #[cfg(target_arch = "wasm32")]
        crate::web::read_clipboard();
    }

    /// Pastes `text`: a file path, or coordinates.
    pub fn paste_text(&mut self, text: &str) {
        if self.fitting() {
            return;
        }
        let as_path = PathBuf::from(text.trim().trim_matches('"'));
        let ext = extension(&as_path);
        if (ext == ".dat" || ext == ".asfproj") && as_path.is_file() {
            return self.open_path(&as_path);
        }
        match parse_airfoil_text(text, None) {
            Some(parsed) if parsed.coords.len() >= MIN_PASTED_POINTS => {
                let name = parsed.name.clone().unwrap_or_else(|| "Pasted airfoil".into());
                self.offer_corrections(parsed, "The pasted airfoil", "", &name, "", "Pasted", |p| if p > 0 { p } else { 6 });
            }
            _ => self.fail("No airfoil coordinates on the clipboard: copy x y pairs, one point per line"),
        }
    }

    /// File > New NACA airfoil.
    pub fn on_new_naca(&mut self) {
        if !self.fitting() {
            self.dialog = Some(Dialog::naca(&self.store));
        }
    }

    pub fn new_naca_airfoil(&mut self, code: &str, per_side: usize, closed: bool) {
        if self.fitting() {
            return;
        }
        let points = match Naca4::new(code, closed) {
            Ok(naca) => naca.points(per_side).into_iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect(),
            Err(e) => return self.fail(format!("Cannot create the airfoil: {e}")),
        };
        self.set_airfoil(points, &format!("naca{code}"), &format!("NACA {code}"), 6, "", "Created");
    }

    /// Asks where to save (the browser downloads `default` instead) and
    /// writes the text `make` returns for that file; `None` when cancelled.
    fn save_text_as(
        &mut self,
        title: &str,
        default: &str,
        filter: (&str, &[&str]),
        make: impl FnOnce(&Path) -> Result<String>,
    ) -> Option<Result<Option<PathBuf>>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = self
                .file_dialog()
                .set_title(title)
                .set_directory(crate::parent::home())
                .set_file_name(default)
                .add_filter(filter.0, filter.1)
                .save_file()?;
            Some(make(&path).and_then(|text| {
                std::fs::write(&path, text).map_err(|e| spline_fitter::Error::new(e.to_string()))?;
                Ok(Some(path))
            }))
        }
        #[cfg(target_arch = "wasm32")]
        {
            // Chrome and Edge ask where (the answer arrives later); others download.
            let _ = title;
            let path = PathBuf::from(default);
            Some(make(&path).and_then(|text| {
                match crate::web::save_as(default, filter.0, filter.1, &text, false).map_err(spline_fitter::Error::new)? {
                    crate::web::Saving::Downloaded => Ok(Some(path)),
                    crate::web::Saving::Asked => Ok(None),
                }
            }))
        }
    }

    /// File > Save fitted airfoil: asks for the points per side first.
    pub fn on_save_airfoil(&mut self) {
        let (Some(_), Some(airfoil)) = (&self.fit, &self.airfoil) else {
            return self.set_status("No fitted spline to save.");
        };
        let default = 20.max(airfoil.coordinates.len().div_ceil(2));
        self.dialog = Some(Dialog::points_per_side(default));
    }

    pub fn save_airfoil(&mut self, per_side: usize) {
        let (Some(fit), Some(airfoil)) = (self.fit.clone(), self.airfoil.clone()) else { return };
        let name = if airfoil.name.is_empty() { &airfoil.filename } else { &airfoil.name };
        let default = format!("{}_fitted.dat", file_stem(airfoil.file_base(), "airfoil"));
        let make = |_: &Path| {
            resample(&fit.curves(), per_side).and_then(|points| airfoil_data_text(&points, Some(name), Some(airfoil.precision.max(6))))
        };
        match self.save_text_as("Save fitted airfoil", &default, ("Airfoil data", &["dat"]), make) {
            None => self.set_status("Save cancelled."),
            Some(Ok(Some(path))) => self.set_status(format!("{SAVED}: {}", path.display())),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(format!("Save failed: {e}")),
        }
    }

    /// File > Save spline.
    pub fn on_save_spline(&mut self) {
        let (Some(fit), Some(airfoil)) = (self.fit.clone(), self.airfoil.clone()) else {
            return self.set_status("No fitted spline to save.");
        };
        let default = format!("{}.deg{}.spline.dat", file_stem(airfoil.file_base(), "airfoil"), fit.degree);
        let continuity = self
            .projects
            .shown()
            .map(|run| run.spline_config.clone())
            .or_else(|| self.settings.spline_config().ok())
            .map(|c| self.junction_labels(&c));
        let spline = SplineFile {
            name: if airfoil.name.is_empty() { airfoil.file_base().to_string() } else { airfoil.name.clone() },
            degree: Some(fit.degree),
            control_points: fit.section_control_points.clone(),
            knots: Some(fit.all_knots()),
            continuity,
        };
        let make = |_: &Path| spline_data_text(&spline, Some(12));
        match self.save_text_as("Save spline control points", &default, ("Spline data", &["spline.dat", "dat"]), make) {
            None => self.set_status("Save cancelled."),
            Some(Ok(Some(path))) => self.set_status(format!("{SAVED}: {}", path.display())),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(format!("Save failed: {e}")),
        }
    }

    /// File > Export CAD.
    pub fn on_export_cad(&mut self) {
        if self.fit.is_none() {
            return self.set_status("No fitted spline to export.");
        }
        self.dialog = Some(Dialog::cad(&self.store));
    }

    pub fn export_cad(&mut self, choice: CadChoice) {
        let (Some(fit), Some(airfoil)) = (self.fit.clone(), self.airfoil.clone()) else { return };
        self.store.set_int("cad_format", choice.format as i64);
        self.store.set_string("cad_units", choice.units);
        self.store.set_float("cad_scale", choice.scale);
        self.store.set_bool("cad_merge", choice.merge);
        self.store.set_bool("cad_close_te", choice.close_te);
        let (label, suffix) = crate::dialogs::CAD_FORMATS[choice.format];
        let default = format!("{}{suffix}", file_stem(airfoil.file_base(), "airfoil"));
        let make = |path: &Path| {
            let mut curves = fit.curves();
            if choice.merge {
                curves = vec![merge_curves(&curves)?];
            }
            if choice.close_te {
                if let Some(segment) = trailing_edge_segment(&curves) {
                    curves.push(segment);
                }
            }
            let units: Units = choice.units.parse()?;
            Ok(export::text(path, &curves, choice.scale, units)?)
        };
        match self.save_text_as("Export CAD", &default, (label, &[suffix.trim_start_matches('.')]), make) {
            None => self.set_status("Export cancelled."),
            Some(Ok(Some(path))) => self.set_status(format!("Exported: {}", path.display())),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(format!("Export failed: {e}")),
        }
    }

    /// View > Fit report: the report of the shown fit in the bottom block.
    pub fn on_report(&mut self) {
        if !self.ensure_report_panel() {
            return self.set_status("No fitted spline.");
        }
        self.set_bottom_view(1);
    }

    // -----------------------------------------------------------------
    // Projects

    /// True when nothing unsaved is lost (or the user already said so).
    /// Otherwise asks, in the app's own dialog: Save (then goes on if it
    /// saved), Don't save (goes on) or Cancel (status `cancelled`); going
    /// on calls `retry`, which repeats the action that asked.
    pub fn confirm_discard(&mut self, cancelled: &str, retry: impl FnOnce(&mut App) + 'static) -> bool {
        if std::mem::take(&mut self.discard_confirmed) || self.projects.file.is_none() || !self.projects.modified {
            return true;
        }
        let name = self
            .projects
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "the project".into());
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title: "Unsaved runs".into(),
            message: format!("Save the changes to {name}? Runs that are not saved are lost."),
            accept: "Save".into(),
            other: Some("Don't save".into()),
            save_first: true,
            default_accept: true,
            cancelled: cancelled.into(),
            then: Box::new(move |app: &mut App| {
                app.discard_confirmed = true;
                retry(app);
                app.discard_confirmed = false;
            }),
        }));
        false
    }

    /// The window may close: unsaved runs confirmed, a running fit cancelled.
    pub fn confirm_close(&mut self) -> bool {
        if !self.confirm_discard("Close cancelled.", |app| app.close_now = true) {
            return false;
        }
        if let Some(r) = &self.running {
            r.cancel();
        }
        true
    }

    pub fn reset_project(&mut self) {
        self.projects = crate::explorer::Projects::default();
        self.projects.touch();
        self.explorer.forget_points();
        self.refresh_comparison();
    }

    /// File > Open project.
    pub fn on_open_project(&mut self) {
        if self.fitting() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self
            .file_dialog()
            .set_title("Open project")
            .set_directory(crate::parent::home())
            .add_filter("Spline project", &["asfproj"])
            .add_filter("All files", &["*"])
            .pick_file()
        {
            self.open_project(&path);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_file("Open project", "Spline project", &["asfproj"]);
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn open_project(&mut self, path: &Path) -> bool {
        self.open_project_from(ProjectSource::Path(path.to_path_buf()))
    }

    /// Reads the project and opens it: at once when it is read within a
    /// second, else in a dialog that shows how far the reading is and can
    /// cancel it. False when the project was not opened and will not be.
    fn open_project_from(&mut self, source: ProjectSource) -> bool {
        if self.fitting() {
            self.set_status("Cancel the running fit to open a file");
            return false;
        }
        let (text, path, recent) = match source {
            ProjectSource::Path(path) => (read_project_text(&path), path, true),
            ProjectSource::Text { name, text, path } => {
                let recent = path.is_some();
                (Ok(text), PathBuf::from(path.unwrap_or(name)), recent)
            }
        };
        let text = match text {
            Ok(text) => text,
            Err(e) => {
                self.fail(format!("Failed to load project: {e}"));
                return false;
            }
        };
        // Pre-check, as the airfoils are read: each splits as it says.
        let reader = ProjectReader::new(text).checking(|a| a.resplit(a.split).map(|_| ()));
        let mut opening = Opening { reader, path, recent };
        if opening.read(self.file_slice) && opening.progress() < AT_ONCE {
            self.dialog = Some(Dialog::Opening(opening));
            return true;
        }
        self.finish_opening(opening)
    }

    /// Opens the project that is read (what is left of it is read now).
    pub fn finish_opening(&mut self, opening: Opening) -> bool {
        // A fit started while the project was read (the Fit button behind
        // the dialog, where the dialog is inside the window): its run
        // belongs to the project that is open, which stays.
        if self.fitting() {
            self.set_status("Cancel the running fit to open a file");
            return false;
        }
        let Opening { reader, path, recent } = opening;
        let read = reader.finish().and_then(|l| {
            // Pre-check: every run's control points and knots are curves of
            // its degree (any run can be shown, and one that is not ends the
            // app when it is drawn), and the last run's airfoil splits as
            // the run says.
            for run in &l.project.runs {
                run.result.check().map_err(|e| spline_fitter::Error::new(format!("Run {}: {e}", run.number)))?;
            }
            if let Some(last) = l.project.runs.last() {
                if let Some(a) = l.project.airfoil(&last.airfoil) {
                    a.resplit(last.spline_config.split())?;
                }
            }
            Ok(l)
        });
        match read {
            Ok(loaded) => self.open_loaded(loaded, path, recent),
            Err(e) => {
                self.fail(format!("Failed to load project: {e}"));
                false
            }
        }
    }

    /// Makes the project read the open one, after asking about unsaved runs
    /// (the project read waits for the answer).
    fn open_loaded(&mut self, loaded: LoadedProject, path: PathBuf, recent: bool) -> bool {
        let held = Rc::new(RefCell::new(Some((loaded, path, recent))));
        let again = held.clone();
        if !self.confirm_discard("Open cancelled.", move |app| {
            if let Some((loaded, path, recent)) = again.borrow_mut().take() {
                app.open_loaded(loaded, path, recent);
            }
        }) {
            return false;
        }
        let Some((loaded, path, recent)) = held.take() else { return false };
        let path = path.as_path();
        let project = loaded.project;
        let (airfoil_count, run_count) = (project.airfoils.len(), project.runs.len());
        let last = project.runs.last().cloned();
        let first_airfoil = project.airfoils.first().map(|a| a.id.clone());
        self.clear_airfoil();
        self.projects = crate::explorer::Projects::default();
        self.projects.last_number = project.runs.iter().map(|r| r.number).max().unwrap_or(0);
        self.projects.file = Some(project);
        self.projects.path = Some(path.to_path_buf());
        self.projects.touch();
        // The table's first run is selected, as by a click on it: it shows
        // in the plots, on its airfoil, and in the info box. A project
        // without runs shows its first airfoil.
        let first = self.first_row();
        let shown = first.as_ref().map(|(_, run)| run.airfoil.clone()).or(first_airfoil);
        if shown.is_some_and(|id| self.show_airfoil(&id)) {
            let sections = self.airfoil.as_ref().map_or(1, |a| a.split.sections);
            self.quiet = true;
            self.settings.sections.value.set(sections);
            self.accept_settings_quietly();
        }
        // The sidebar has the settings of the last run: the work as it was left.
        if let Some(last) = &last {
            self.apply_run_settings(last);
        }
        if run_count > 0 {
            let airfoils = if airfoil_count == 1 { String::new() } else { format!("{airfoil_count} airfoils and ") };
            let showing = first.as_ref().map_or(String::new(), |(_, run)| format!(", showing {}", run.optimization_config.optimizer.display_name()));
            self.set_status(format!("Loaded project with {airfoils}{run_count} run{}{showing}", plural(run_count)));
        } else {
            self.set_status(format!("Loaded project: {}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
        }
        for warning in loaded.warnings {
            eprintln!("{warning}");
        }
        self.explorer.forget_points();
        self.refresh_comparison();
        if let Some((row, _)) = &first {
            self.select_run(row);
            // In view, wherever the table of the project before was
            // scrolled to.
            self.explorer.reveal = true;
        }
        if recent {
            self.store.add_recent(path);
        }
        true
    }

    /// File > Save project.
    pub fn on_save_project(&mut self) {
        let Some(path) = self.projects.path.clone().filter(|_| self.projects.file.is_some()) else {
            return self.on_save_project_as();
        };
        self.begin_saving(path, false);
    }

    /// File > Save project as.
    pub fn on_save_project_as(&mut self) {
        let Some(file) = &self.projects.file else {
            return self.set_status("No airfoil loaded to save.");
        };
        // Named after its airfoil while it has one.
        let base = match &file.airfoils[..] {
            [only] => only.data.file_base(),
            _ => "",
        };
        let default = format!("{}.asfproj", file_stem(base, "project"));
        // The browser downloads the file under its default name.
        #[cfg(target_arch = "wasm32")]
        self.save_project_to(PathBuf::from(default));
        #[cfg(not(target_arch = "wasm32"))]
        self.ask_project_path(default);
    }

    /// Asks where to save the project, then saves it there.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask_project_path(&mut self, default: String) {
        let Some(mut path) = self
            .file_dialog()
            .set_title("Save project as")
            .set_directory(crate::parent::home())
            .set_file_name(default)
            .add_filter("Spline project", &["asfproj"])
            .save_file()
        else {
            return self.set_status("Save cancelled.");
        };
        if extension(&path) != ".asfproj" {
            path = PathBuf::from(format!("{}.asfproj", path.display()));
            if path.exists() {
                let base = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
                    title: "Save project as".into(),
                    message: format!("{base} already exists. Replace it?"),
                    accept: "Replace".into(),
                    other: None,
                    save_first: false,
                    default_accept: false,
                    cancelled: "Save cancelled.".into(),
                    then: Box::new(move |app: &mut App| app.save_project_to(path)),
                }));
                return;
            }
        }
        self.save_project_to(path);
    }

    /// Saves the project to `path`, which becomes its file.
    fn save_project_to(&mut self, path: PathBuf) {
        self.begin_saving(path, true);
    }

    /// Saves the project to `path`: at once when its text is made within a
    /// second, else in a dialog that shows how far the writing is and can
    /// cancel it. The file is of the project as it is now. `becomes`: the
    /// path becomes the project's file.
    fn begin_saving(&mut self, path: PathBuf, becomes: bool) {
        let Some(file) = self.projects.file.as_mut() else { return };
        // Said before the text is made, not after.
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(e) = spline_fitter::project::check_writable(&path) {
            return self.fail(format!("Save failed: {e}"));
        }
        let mut saving = Saving { writer: ProjectWriter::new(file), path, becomes, stamp: self.projects.stamp, then: None };
        if saving.write(self.file_slice) && saving.progress() < AT_ONCE {
            self.dialog = Some(Dialog::Saving(saving));
            return;
        }
        self.finish_saving(saving);
    }

    /// Writes the file of the project whose text is made (what is left of
    /// it is made now), then goes on with what waited for the save.
    pub fn finish_saving(&mut self, saving: Saving) {
        let Saving { writer, path, becomes, stamp, then } = saving;
        match write_project(&writer.finish(), &path) {
            // The browser saves it and says so later (`project_saved`).
            Ok(false) => self.saved_later = Some(SavedLater { stamp, then }),
            Ok(true) => {
                if becomes {
                    self.projects.path = Some(path.clone());
                    self.store.add_recent(&path);
                }
                // A project that changed while it was written (a fit
                // ended) holds what the file does not.
                if self.projects.stamp == stamp {
                    self.projects.modified = false;
                }
                self.set_status(format!("{SAVED}: {}", path.display()));
                if let Some(then) = then.filter(|_| !self.projects.modified) {
                    then(self);
                }
            }
            Err(e) => self.fail(format!("Save failed: {e}")),
        }
    }

    /// The browser has written the project, to `path`, which is its file
    /// from now on. The project is saved only if it did not change since
    /// the text that was written was made (a fit that ended meanwhile is
    /// not in the file), and what waited for the save goes on only then.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn project_saved(&mut self, path: PathBuf) {
        self.projects.path = Some(path.clone());
        self.store.add_recent(&path);
        let later = self.saved_later.take();
        if later.as_ref().is_none_or(|l| l.stamp == self.projects.stamp) {
            self.projects.modified = false;
        }
        if let Some(then) = later.and_then(|l| l.then).filter(|_| !self.projects.modified) {
            then(self);
        }
    }

    /// Delete runs: confirm, then remove the selected runs.
    pub fn confirm_delete_runs(&mut self) {
        let k = self.projects.selected.len();
        if k == 0 || self.fitting() {
            return;
        }
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title: "Delete runs".into(),
            message: format!("Delete {k} run{} from the project? Edit > Restore deleted runs brings them back.", plural(k)),
            accept: "Delete".into(),
            other: None,
            save_first: false,
            default_accept: true,
            cancelled: String::new(),
            then: Box::new(|app: &mut App| app.delete_selected_runs()),
        }));
    }
}

/// Writes the text of a project to `path`; false when the browser
/// finishes it later. The browser writes over a file it was given (Chrome,
/// Edge), asks where to save a new one there, and elsewhere downloads it
/// under its name.
fn write_project(text: &str, path: &Path) -> Result<bool> {
    #[cfg(not(target_arch = "wasm32"))]
    return spline_fitter::project::write_project_text(text, path).map(|()| true);
    #[cfg(target_arch = "wasm32")]
    {
        let path = path.to_string_lossy();
        if crate::web::fsa_id(&path).is_some() {
            crate::web::save_in_place(&path, text, true);
            return Ok(false);
        }
        let name = crate::web::name_of(&path);
        match crate::web::save_as(&name, "Spline project", &["asfproj"], text, true).map_err(spline_fitter::Error::new)? {
            crate::web::Saving::Downloaded => Ok(true),
            crate::web::Saving::Asked => Ok(false),
        }
    }
}
