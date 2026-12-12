//! Opening, creating, saving and exporting airfoils, fits and projects.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use spline_airfoil_designer::analysis::default_tolerance_and_source;
use spline_airfoil_designer::batch::Batch;
use spline_airfoil_designer::bspline_varpro::airfoil::{resample, trailing_edge_segment, Naca4};
use spline_airfoil_designer::bspline_varpro::export::{self, merge_curves, Units};
use spline_airfoil_designer::formatting::{file_stem, format_count, format_count_with};
use spline_airfoil_designer::geometry::{AirfoilData, Outline, Split};
use spline_airfoil_designer::io::{airfoil_data_text, decode, parse_airfoil_text, spline_data_text, LoadFrame, ParsedAirfoil, SplineFile};
use spline_airfoil_designer::models::FitResult;
use spline_airfoil_designer::project::v3::{self, Opened, ProjectWriter};
use spline_airfoil_designer::naming::{numbered, output_name};
use spline_airfoil_designer::project::{self, AirfoilKey, LoadedProject, ProjectAirfoil, ProjectFile, Run};
use spline_airfoil_designer::{Result, Vec2};

use crate::app::App;
use crate::dialogs::{CadChoice, Choice, Dialog, ReadReport, Unread};
use crate::explorer::Row;
use crate::messages::lower_first;

/// The text of a spline file of `fit`, as Save spline writes it: the
/// airfoil's `name`, the degree, each section's control points and knots,
/// and the continuity of each junction where it is known.
fn spline_text(fit: &FitResult, name: String, continuity: Option<Vec<String>>) -> Result<String> {
    let spline = SplineFile {
        name,
        degree: Some(fit.degree),
        control_points: fit.section_control_points.clone(),
        knots: Some(fit.all_knots()),
        continuity,
    };
    spline_data_text(&spline, Some(12))
}

/// The spline files File > Save splines of the selected runs writes.
pub struct SplinePlan {
    pub(crate) files: Vec<PlannedSpline>,
}

impl SplinePlan {
    /// The files' names, in order.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|f| f.name.as_str())
    }
}

/// A spline file to write: its name and the run it is of.
pub(crate) struct PlannedSpline {
    pub name: String,
    run: Arc<Run>,
    airfoil: Arc<ProjectAirfoil>,
}

impl PlannedSpline {
    /// The file's text, as Save spline writes the run when it is shown:
    /// its curve as shown, mapped by its transform where it has one.
    fn text(&self) -> Result<String> {
        let outline = &self.airfoil.outline;
        let name = if outline.name.is_empty() { outline.file_base().to_string() } else { outline.name.clone() };
        spline_text(&self.run.shown_result(), name, self.run.curve_continuity())
    }
}

/// The folder the splines of the selected runs are saved into: as the
/// status line names it, and the folder itself (on the desktop its path,
/// in the browser its id with web/fs.js).
pub(crate) struct SplineFolder {
    pub shown: String,
    #[cfg(not(target_arch = "wasm32"))]
    pub path: PathBuf,
    #[cfg(target_arch = "wasm32")]
    pub id: String,
}

/// Fewest pasted coordinates that make an airfoil.
const MIN_PASTED_POINTS: usize = 5;

/// How long a frame reads on in a project being opened, or writes on in
/// one being saved, before the window is drawn again: the bar moves ten
/// times a second.
pub const FILE_SLICE: Duration = Duration::from_millis(100);
/// The share of a project the first slice has to read or write for the
/// project to open or be saved without the dialog: such a project is open,
/// or saved, within a second. So too for airfoil files read and spline
/// files written together.
const AT_ONCE: f32 = 0.1;

/// Whether work given its first slice of time goes on behind the dialog
/// that shows how far it is: it is not done (`more`), and did less than a
/// tenth of it (`done`, the share done); else what is left is done at once.
fn behind_bar(more: bool, done: f32) -> bool {
    more && done < AT_ONCE
}

/// A project being read, a slice of time a frame, in the dialog that shows
/// how far the reading is.
pub struct Opening {
    opened: Opened,
    path: PathBuf,
    /// The file is one to list among the recent files.
    recent: bool,
}

impl Opening {
    /// Reads on for `slice`, a step at least; false when the file is read.
    pub fn read(&mut self, slice: Duration) -> bool {
        let start = Instant::now();
        loop {
            if !self.opened.advance() {
                return false;
            }
            if start.elapsed() >= slice {
                return true;
            }
        }
    }

    /// The share of the file that is read, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.opened.progress()
    }

    /// The file's name.
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// Where a project being saved goes, chunk by chunk: on the desktop a
/// temporary file that replaces the project's file at the end, in the
/// browser the file the browser writes (or the parts of a download).
#[cfg(not(target_arch = "wasm32"))]
type ProjectSink = spline_airfoil_designer::project::FileSink;
#[cfg(target_arch = "wasm32")]
type ProjectSink = crate::web::SaveSink;

/// A project being saved: written a slice of time a frame, in the dialog
/// that shows how far the writing is. The bytes go to the file as they are
/// made, but the file takes its new content only at the end, so giving the
/// saving up (dropping it) leaves a file saved over as it was. The one
/// exception is a file chosen in the browser's save picker: Chrome and Edge
/// empty it as soon as it is chosen, so it is left empty, and the app says
/// so (`crate::web::Incoming::Emptied`).
pub struct Saving {
    writer: ProjectWriter<ProjectSink>,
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
    /// Writes on for `slice`; false when the bytes are whole, or the save
    /// was given up. It stops early while the file has not yet taken what
    /// was written (the browser writes in its own time, and holds what
    /// waits in memory), so it may write nothing in a frame.
    pub fn write(&mut self, slice: Duration) -> bool {
        let start = Instant::now();
        loop {
            if self.waits() {
                return true;
            }
            if !self.writer.advance() || self.given_up() {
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

    /// The user gave the save up outside the app: in the browser, the
    /// picker that asked where to save was cancelled. The desktop asks
    /// before the saving begins.
    fn given_up(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return self.writer.sink().cancelled();
        #[cfg(not(target_arch = "wasm32"))]
        false
    }

    /// The file has not yet taken enough of what was written for more to
    /// be written now: in the browser, while the picker is open or the
    /// disk is slower than the writer. The desktop writes each chunk
    /// before it goes on.
    fn waits(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return self.writer.sink().busy();
        #[cfg(not(target_arch = "wasm32"))]
        false
    }
}

/// A save the browser finishes later (it asks where to save, or writes
/// the file in its own time, and then says so): what the save was of, and
/// what goes on when it is done.
pub struct SavedLater {
    /// The project's stamp when its bytes were made: what changed since is
    /// not in the file.
    pub stamp: u64,
    /// The action that asked whether to save first.
    pub then: Option<Box<dyn FnOnce(&mut App)>>,
}

/// Where a project comes from: a file, or the bytes of one the browser read.
enum ProjectSource {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Path(PathBuf),
    /// Read by the browser; `path` when it can be written back.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Bytes {
        name: String,
        bytes: Vec<u8>,
        path: Option<String>,
    },
}

/// A file name as messages say it: "library.splineairfoil".
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// An airfoil's points as messages say them: "161 points in 2 sections of
/// 81", "160 points in 2 sections of 81 and 80", "61 points".
pub(crate) fn points_words(a: &AirfoilData) -> String {
    let points = format_count(a.coordinates.len(), "point");
    let sizes: Vec<String> = a.sections.iter().map(|s| format_count_with(s.len(), "", "").trim_end().to_string()).collect();
    match &sizes[..] {
        [] | [_] => points,
        [first, rest @ ..] if rest.iter().all(|s| s == first) => format!("{points} in {} sections of {first}", sizes.len()),
        [most @ .., last] => format!("{points} in {} sections of {} and {last}", sizes.len(), most.join(", ")),
    }
}

/// What a file of another type says: "Cannot open .x files. Open an
/// airfoil (.dat) or a project (.splineairfoil)." Projects of the old
/// extension (.asfproj) open too; the message names the one they are saved
/// with.
pub(crate) fn cannot_open_type(ext: &str) -> String {
    let what = if ext.is_empty() { "files without an extension".to_string() } else { format!("{ext} files") };
    format!("Cannot open {what}. Open an airfoil (.dat) or a project (.{}).", project::EXTENSION)
}

/// Why a file of several is not loaded for its type: "Cannot open
/// notes.txt: it is not an airfoil file (.dat)."
fn not_an_airfoil(source: &str) -> String {
    format!("Cannot open {source}: it is not an airfoil file (.dat).")
}

/// Why an outline is not added: "Cannot open e387: ..." with why the
/// settings cannot cut it.
fn cannot_cut(outline: &Outline, why: &str) -> String {
    format!("Cannot open {}: {}", outline.display_name(), lower_first(why))
}

/// What a folder without airfoil files says: "No airfoils in uiuc: the
/// folder holds no .dat files."
fn no_airfoils_in(folder: &str) -> String {
    format!("No airfoils in {folder}: the folder holds no .dat files.")
}

/// What `folders` (several) without airfoil files say: "No airfoils in
/// the 2 folders: they hold no .dat files."
fn no_airfoils_in_folders(folders: usize) -> String {
    format!("No airfoils in the {folders} folders: they hold no .dat files.")
}

/// Why a folder could not be read: "Cannot read the folder uiuc: access
/// is denied."
fn folder_unread(folder: &str, error: &str) -> String {
    format!("Cannot read the folder {folder}: {}", lower_first(error))
}

/// A file the browser read, of several read together: its name, its bytes
/// or why they could not be read, and its path where it can be written
/// back (crate::web). `folder`: a folder that could not be read, in place
/// of its files.
pub struct ReadFile {
    pub name: String,
    pub bytes: std::result::Result<Vec<u8>, String>,
    pub path: Option<String>,
    pub folder: bool,
}

impl ReadFile {
    /// Why it was not read at all, the browser's `error`: "Cannot open
    /// a.dat: ...", "Cannot read the folder uiuc: ...".
    fn unread(&self, error: &str) -> String {
        if self.folder {
            folder_unread(&self.name, error)
        } else {
            format!("Cannot open {}: {}", self.name, lower_first(error))
        }
    }
}

/// A file of several to read for the load window: a file on disk (the
/// desktop), one the browser read, or one known already not to be read.
pub(crate) enum ToRead {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Path(PathBuf),
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Read(ReadFile),
    Unread(Unread),
}

impl ToRead {
    /// The file read and placed in `frame`, for the load window; why not.
    fn read(self, frame: LoadFrame) -> std::result::Result<ReadReport, Unread> {
        let (source, stem, parsed, path) = match self {
            ToRead::Unread(unread) => return Err(unread),
            ToRead::Path(path) => {
                let source = file_name(&path);
                if extension(&path) != ".dat" {
                    return Err(Unread { reason: not_an_airfoil(&source), source });
                }
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let parsed = spline_airfoil_designer::io::read_text(&path).map(|text| parse_airfoil_text(&text, Some(&stem)));
                (source, stem, parsed, path.to_string_lossy().into_owned())
            }
            ToRead::Read(f) => {
                let source = f.name.clone();
                // Not read at all (a folder that could not be), or not an airfoil.
                let bytes = match &f.bytes {
                    Err(e) => return Err(Unread { reason: f.unread(e), source }),
                    Ok(_) if extension(Path::new(&f.name)) != ".dat" => return Err(Unread { reason: not_an_airfoil(&source), source }),
                    Ok(bytes) => bytes,
                };
                let stem = Path::new(&f.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                (source, stem.clone(), Ok(parse_airfoil_text(&decode(bytes), Some(&stem))), f.path.clone().unwrap_or_default())
            }
        };
        read_report(parsed, &stem, &path, "Loaded", frame).map_err(|reason| Unread { source, reason })
    }
}

/// Airfoil files read together (Open, Open folder of airfoils, a drop, the
/// browser's picker) on their way to the load window: on the desktop by
/// threads of their own, in the browser a slice of time a frame, in the
/// dialog that shows how far the reading is. Cancel gives the reading up:
/// nothing is loaded, as the load window's Cancel loads nothing.
pub struct ReadingAirfoils {
    batch: Batch<ToRead, std::result::Result<ReadReport, Unread>>,
    frame: LoadFrame,
}

impl ReadingAirfoils {
    /// Reads on for `slice` (on the desktop, waits that long for the
    /// threads); false when every file is read.
    pub fn read(&mut self, slice: Duration) -> bool {
        self.batch.run_for(slice)
    }

    /// The share of the files that are read, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.batch.progress()
    }

    /// How many files are read.
    pub fn count(&self) -> usize {
        self.batch.len()
    }

    /// Whether threads read them (the desktop): the window need not wait.
    pub fn in_background(&self) -> bool {
        self.batch.threaded()
    }
}

/// A spline file of Save splines of the selected runs to write: what it is
/// of, and on the desktop where it goes.
struct SplineTask {
    file: PlannedSpline,
    #[cfg(not(target_arch = "wasm32"))]
    path: PathBuf,
}

/// What became of a spline file: written (on the desktop), its name and
/// text to write (the browser writes them all together), or its name and
/// why it could not be.
#[cfg(not(target_arch = "wasm32"))]
type SplineWritten = std::result::Result<(), (String, String)>;
#[cfg(target_arch = "wasm32")]
type SplineWritten = std::result::Result<(String, String), (String, String)>;

impl SplineTask {
    fn write(self) -> SplineWritten {
        let name = self.file.name.clone();
        let text = self.file.text().map_err(|e| (name.clone(), e.0))?;
        #[cfg(not(target_arch = "wasm32"))]
        return std::fs::write(&self.path, text).map_err(|e| (name, e.to_string()));
        #[cfg(target_arch = "wasm32")]
        Ok((name, text))
    }
}

/// Why File > Export runs as Parquet waits: an export is still writing.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const EXPORTING: &str = "The runs are still being exported";

/// The status while closing waits for an export of the runs to write its
/// file.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const CLOSING_AFTER_EXPORT: &str = "The window closes once the runs are exported";

/// An export of the runs as Parquet, writing on its thread
/// ([`App::export_runs`]).
#[cfg(not(target_arch = "wasm32"))]
pub struct Exporting {
    pub(crate) path: PathBuf,
    pub(crate) thread: std::thread::JoinHandle<spline_airfoil_designer::Result<usize>>,
}

/// The splines of the selected runs being saved, in the dialog that shows
/// how far it is: on the desktop each file made and written by threads of
/// their own, in the browser each made a slice of time a frame and then
/// written together. A file is whole once written: Cancel keeps those
/// written (the browser has written none yet).
pub struct SavingSplines {
    batch: Batch<SplineTask, SplineWritten>,
    folder: SplineFolder,
    /// Files there already that were skipped.
    skipped: usize,
}

impl SavingSplines {
    /// Writes on for `slice` (on the desktop, waits that long for the
    /// threads); false when every file is done.
    pub fn write(&mut self, slice: Duration) -> bool {
        self.batch.run_for(slice)
    }

    /// The share of the files that are done, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.batch.progress()
    }

    /// How many files it writes.
    pub fn count(&self) -> usize {
        self.batch.len()
    }

    /// The folder, as the status line names it.
    pub fn folder(&self) -> &str {
        &self.folder.shown
    }

    /// Whether threads write them (the desktop): the window need not wait.
    pub fn in_background(&self) -> bool {
        self.batch.threaded()
    }
}

/// An airfoil file read, for the load window; why not, as the window or
/// the status line says it, where it could not be read or holds no
/// coordinates. `path` is empty for a file the browser read. Placed in
/// `frame`.
fn read_report(parsed: Result<Option<ParsedAirfoil>>, filename: &str, path: &str, verb: &str, frame: LoadFrame) -> std::result::Result<ReadReport, String> {
    let source = Path::new(path).file_name().map_or_else(|| format!("{filename}.dat"), |f| f.to_string_lossy().into_owned());
    // A browser's path (fsa/<id>/<name>) ends in the name too.
    match parsed {
        Err(e) => Err(format!("Cannot open {source}: {}", lower_first(&e.0))),
        Ok(None) => Err(format!("No coordinates in {source}: the file needs x y pairs, one point per line.")),
        Ok(Some(parsed)) => {
            let name = parsed.name.clone().unwrap_or_else(|| filename.to_string());
            Ok(ReadReport::placed_in(parsed, &source, filename, &name, path, verb, frame))
        }
    }
}

/// A save that failed: "Could not save library.asfproj: the disk is
/// full. The file on disk is unchanged." (a project is written beside its
/// file and put in its place only when whole).
pub(crate) fn could_not_save(path: &Path, error: &str) -> String {
    let why = error.strip_prefix("Save failed: ").unwrap_or(error).trim_end_matches('.');
    format!("Could not save {}: {}. The file on disk is unchanged.", file_name(path), lower_first(why))
}

/// What a finished save says: the browser downloads the file.
const SAVED: &str = if cfg!(target_arch = "wasm32") { "Downloaded" } else { "Saved" };

/// Why a save of the fit waits while a fit runs: the fit kept is the one
/// before, no longer the one on screen (the menu items are disabled).
const FIT_RUNS_SAVE: &str = "Cancel the fit first (Esc) to save the fit";

pub(crate) fn extension(path: &Path) -> String {
    path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

fn plural(k: usize) -> &'static str {
    if k == 1 {
        ""
    } else {
        "s"
    }
}

/// The major number of a format version ("2.0.0": 2); 0 for a version
/// without one.
fn major_version(version: &str) -> u32 {
    version.split('.').next().and_then(|m| m.trim().parse().ok()).unwrap_or(0)
}

/// The files the app opens, by their extensions: airfoil coordinates and
/// projects, of the extension they are saved with and of the one versions
/// up to 0.2.1 saved. What is dropped on the window and what the side
/// bar's Open offers are these.
pub const OPENABLE: [&str; 3] = ["dat", project::EXTENSION, project::OLD_EXTENSION];

/// Whether the file at `path` is a project, by its extension
/// (`.splineairfoil` or `.asfproj`, in any case).
pub(crate) fn is_project(path: &Path) -> bool {
    project::is_project_file(path)
}

/// Whether the app opens the file at `path`, by its extension.
pub fn openable(path: &Path) -> bool {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).is_some_and(|e| OPENABLE.contains(&e.as_str()))
}

impl App {
    /// The side bar's Open, Ctrl+O and the empty window's first button:
    /// any file the app opens, an airfoil or a project, as their labels
    /// say (the menu's entries each ask for one kind); several
    /// airfoils wait in the load window together, a project opens alone.
    pub fn on_open(&mut self) {
        if self.fitting() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(paths) = self
            .file_dialog()
            .set_title("Open")
            .set_directory(crate::parent::home())
            .add_filter("Airfoils and projects", &OPENABLE)
            .add_filter("Airfoil data", &["dat"])
            .add_filter("Spline project", &project::EXTENSIONS)
            .pick_files()
        {
            self.open_airfoil_paths(&paths);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_files("Open", "Airfoils and projects", &OPENABLE);
    }

    /// File > Open airfoil: one file or several (the load window for
    /// several files).
    pub fn on_open_airfoil(&mut self) {
        if self.fitting() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(paths) = self
            .file_dialog()
            .set_title("Open airfoil")
            .set_directory(crate::parent::home())
            .add_filter("Airfoil data", &["dat"])
            .pick_files()
        {
            self.open_airfoil_paths(&paths);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_files("Open airfoil", "Airfoil data", &["dat"]);
    }

    /// File > Open folder of airfoils: every airfoil file of a folder (not
    /// its subfolders), sorted by name. In the browser where it can open
    /// folders (Chrome, Edge); the folder arrives later.
    pub fn on_open_folder(&mut self) {
        if self.fitting() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(folder) = self.file_dialog().set_title("Open folder of airfoils").set_directory(crate::parent::home()).pick_folder() {
            self.open_airfoil_paths(&[folder]);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_airfoil_folder();
    }

    /// Opens airfoil files and folders chosen or dropped together: a
    /// project among them opens alone; else every airfoil file, and those
    /// of each folder (sorted by name, not its subfolders), waits in the
    /// load window, as one file does alone. A file of another type is
    /// listed as one that could not be read.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn open_airfoil_paths(&mut self, paths: &[PathBuf]) {
        if self.fitting() {
            return self.set_status("Cancel the fit first (Esc) to open a file");
        }
        if let Some(project) = paths.iter().find(|p| !p.is_dir() && is_project(p)) {
            return self.open_path(project);
        }
        // The files chosen by name, then each folder's.
        let (folders, mut files): (Vec<&PathBuf>, Vec<&PathBuf>) = paths.iter().partition(|p| p.is_dir());
        files.sort_by_key(|p| file_name(p));
        let mut listed: Vec<std::result::Result<PathBuf, Unread>> = files.into_iter().map(|p| Ok(p.clone())).collect();
        for folder in &folders {
            match spline_airfoil_designer::naming::airfoil_files(folder) {
                Ok(names) => listed.extend(names.into_iter().map(|n| Ok(folder.join(n)))),
                Err(e) => {
                    let source = file_name(folder);
                    listed.push(Err(Unread { reason: folder_unread(&source, &e.0), source }));
                }
            }
        }
        match &listed[..] {
            [] => match &folders[..] {
                [folder] => self.fail(no_airfoils_in(&file_name(folder))),
                _ => self.fail(no_airfoils_in_folders(folders.len())),
            },
            [Ok(path)] => self.open_path(path),
            [Err(u)] => self.fail(u.reason.clone()),
            _ => self.begin_reading(listed.into_iter().map(|l| l.map_or_else(ToRead::Unread, ToRead::Path)).collect()),
        }
    }

    /// Opens files the browser read together (chosen in its picker, of a
    /// folder, dropped): a project among them opens alone; else the airfoil
    /// files wait in the load window, one alone as it always did. `folders`:
    /// the folders chosen or dropped, which say so when they hold none.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn open_read_files(&mut self, mut files: Vec<ReadFile>, folders: &[String]) {
        if self.fitting() {
            return self.set_status("Cancel the fit first (Esc) to open a file");
        }
        if let Some(k) = files.iter().position(|f| is_project(Path::new(&f.name))) {
            let f = files.swap_remove(k);
            return match &f.bytes {
                Ok(bytes) => self.open_bytes(&f.name, bytes, f.path.as_deref()),
                Err(e) => self.fail(f.unread(e)),
            };
        }
        match &files[..] {
            // Nothing chosen says nothing; folders without airfoils say so.
            [] => match folders {
                [] => {}
                [folder] => self.fail(no_airfoils_in(folder)),
                _ => self.fail(no_airfoils_in_folders(folders.len())),
            },
            [f] => match &f.bytes {
                Ok(bytes) => self.open_bytes(&f.name, bytes, f.path.as_deref()),
                Err(e) => self.fail(f.unread(e)),
            },
            _ => self.load_read_files(files),
        }
    }

    /// The load window for several files the browser read.
    fn load_read_files(&mut self, files: Vec<ReadFile>) {
        self.begin_reading(files.into_iter().map(ToRead::Read).collect());
    }

    /// Reads several airfoil files for the load window: at once where they
    /// are read within a second (as a project is opened), else in a dialog
    /// that shows how far the reading is and can cancel it. On the desktop
    /// threads read them, so the window is drawn meanwhile; the browser
    /// reads them between its frames.
    fn begin_reading(&mut self, files: Vec<ToRead>) {
        let frame = self.load_frame();
        let mut batch = Batch::new(files, move |file: ToRead| file.read(frame));
        batch.spawn(self.work_threads);
        let mut reading = ReadingAirfoils { batch, frame };
        if behind_bar(reading.read(self.file_slice), reading.progress()) {
            self.show_progress(format!("Opening {}", format_count(reading.count(), "file")));
            self.dialog = Some(Dialog::ReadingAirfoils(reading));
            return;
        }
        self.finish_reading(reading);
    }

    /// The load window for the files read (what is left of them is read now).
    pub fn finish_reading(&mut self, reading: ReadingAirfoils) {
        let ReadingAirfoils { batch, frame } = reading;
        self.dialog = Some(Dialog::LoadMany(crate::dialogs::LoadMany::new(batch.finish(), frame)));
    }

    /// Where the load window places airfoils at first: the user's last
    /// choice, off at first.
    fn load_frame(&self) -> LoadFrame {
        LoadFrame { normalize: self.store.bool("load/normalize", false), align: self.store.bool("load/align", false) }
    }

    /// Loads the files of the load window for several: every one that was
    /// read, with its own corrections checked and placed in `frame`, joins
    /// the project (one it holds already is not added twice), and the
    /// first is shown with its latest fit. "Loaded 3 airfoils, normalized |
    /// 1 could not be read"; the message log says why of each.
    pub fn load_many(&mut self, files: Vec<std::result::Result<ReadReport, Unread>>, frame: LoadFrame) {
        let mut failed = 0;
        let (mut outlines, mut paths) = (Vec::new(), Vec::new());
        for file in files {
            let mut r = match file {
                Ok(r) => r,
                Err(unread) => {
                    failed += 1;
                    self.log_error(unread.reason);
                    continue;
                }
            };
            // The points as the preview placed them.
            let (coords, precision) = r.take_loads(frame);
            let outline = Outline { coordinates: coords, filename: std::mem::take(&mut r.filename), name: std::mem::take(&mut r.name), precision };
            match self.cut_by_settings(&outline) {
                Ok(_) => {
                    outlines.push(outline);
                    paths.push(std::mem::take(&mut r.path));
                }
                Err(e) => {
                    failed += 1;
                    self.log_error(cannot_cut(&outline, &e.0));
                }
            }
        }
        let keys = self.add_outlines(outlines, &paths);
        let (first, loaded) = (keys.first().copied(), keys.len());
        // The boxes keep their last choice, the first file loaded tops the
        // recent files: one write of the settings.
        self.store.set_many(|store| {
            for (key, on) in [("load/normalize", frame.normalize), ("load/align", frame.align)] {
                if store.bool(key, false) != on {
                    store.set_bool(key, on);
                }
            }
            store.add_recents(paths.iter().filter(|p| !p.is_empty()).map(Path::new));
        });
        if let Some(key) = first {
            self.show_airfoil(key);
            if let Some(run) = self.projects.last_run_of(key).cloned() {
                self.show_run(&run);
            }
        }
        let placed = crate::dialogs::placed_words(frame);
        let mut status = format!("Loaded {}", format_count(loaded, "airfoil"));
        if !placed.is_empty() {
            status += &format!(", {placed}");
        }
        if failed > 0 {
            status += &format!(" | {} could not be read", format_count_with(failed, "", "").trim_end());
            self.fail_after_logged(status);
        } else {
            self.set_status(status);
        }
    }

    /// Opens a file the browser read: an airfoil or a project.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn open_bytes(&mut self, name: &str, bytes: &[u8], path: Option<&str>) {
        if self.fitting() {
            self.set_status("Cancel the fit first (Esc) to open a file");
            return;
        }
        let ext = extension(Path::new(name));
        if is_project(Path::new(name)) {
            self.open_project_from(ProjectSource::Bytes { name: name.to_string(), bytes: bytes.to_vec(), path: path.map(String::from) });
        } else if ext == ".dat" {
            let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let parsed = parse_airfoil_text(&decode(bytes), Some(&stem));
            self.set_parsed_airfoil(Ok(parsed), &stem, path.unwrap_or(""));
        } else {
            self.fail(cannot_open_type(&ext));
        }
    }

    /// Opens an airfoil or project file (recent files, drag and drop).
    pub fn open_path(&mut self, path: &Path) {
        if self.fitting() {
            self.set_status("Cancel the fit first (Esc) to open a file");
            return;
        }
        // The browser reopens a file it was allowed to keep; it answers later.
        #[cfg(target_arch = "wasm32")]
        crate::web::reopen(&path.to_string_lossy());
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !path.is_file() {
                self.store.remove_recent(&path.to_string_lossy());
                self.fail(format!(
                    "Not found: {}. It may have been moved or renamed; open it from its new place (Ctrl+O).",
                    path.display()
                ));
                return;
            }
            if is_project(path) {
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
            self.fail(cannot_open_type(&ext));
            return;
        }
        let filename = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let parsed = spline_airfoil_designer::io::read_text(path).map(|text| parse_airfoil_text(&text, Some(&filename)));
        self.set_parsed_airfoil(parsed, &filename, &path.to_string_lossy());
    }

    /// Makes a read airfoil file the airfoil; `path` is empty for one the
    /// browser read.
    fn set_parsed_airfoil(&mut self, parsed: Result<Option<ParsedAirfoil>>, filename: &str, path: &str) {
        match read_report(parsed, filename, path, "Loaded", self.load_frame()) {
            Ok(report) => self.offer(report),
            Err(e) => self.fail(e),
        }
    }

    /// Offers a read airfoil in the load window before it loads: where it
    /// is placed (Normalize and Align, as last chosen) and, where the reader
    /// found mistakes, which corrections to make (all by default). The
    /// decimals are those the values use: a text without decimals (pasted,
    /// or a file) is of whole numbers, as in millimetres.
    fn offer(&mut self, report: ReadReport) {
        self.dialog = Some(Dialog::ReadReport(report));
    }

    /// Puts `coords` on screen as an airfoil of the project: added to it,
    /// or the one it holds already, with its latest fit (a file's `path`
    /// goes to the recent files); false when the coordinates cannot be
    /// split.
    pub fn set_airfoil(&mut self, coords: Vec<Vec2>, filename: &str, name: &str, precision: i32, path: &str, verb: &str) -> bool {
        let outline = Outline { coordinates: coords, filename: filename.into(), name: name.into(), precision };
        let key = match self.add_outline(outline, path) {
            Ok(key) => key,
            Err(e) => {
                self.fail(e);
                return false;
            }
        };
        if !path.is_empty() {
            self.store.add_recent(Path::new(path));
        }
        self.show_airfoil(key);
        if let Some(run) = self.projects.last_run_of(key).cloned() {
            self.show_run(&run);
        }
        if let Some(a) = &self.airfoil {
            // "Loaded e387: ...", "Pasted t with 1 of 2 corrections: ...".
            let (action, how) = verb.split_once(' ').unwrap_or((verb, ""));
            let how = if how.is_empty() { String::new() } else { format!(" {how}") };
            let status = format!("{action} {}{how}: {}", a.display_name(), points_words(a));
            self.set_status(status);
        }
        true
    }

    /// Adds an outline to the project, or finds the one it holds already
    /// (a file's `path` is kept as its source), and opens its folder in the
    /// log, so its first fit shows there; why not, where the outline cannot
    /// be split by the settings. The airfoil is cut before anything
    /// changes, so a failure leaves the window as it was.
    fn add_outline(&mut self, outline: Outline, path: &str) -> std::result::Result<AirfoilKey, String> {
        if let Err(e) = self.cut_by_settings(&outline) {
            return Err(cannot_cut(&outline, &e.0));
        }
        let project = self.projects.file.get_or_insert_with(ProjectFile::default);
        let airfoils = project.airfoils.len();
        let key = project.add_airfoil(outline);
        // An airfoil new to the project is a change to it, to be saved.
        if project.airfoils.len() != airfoils {
            self.projects.modified = true;
        }
        self.projects.touch();
        if !path.is_empty() {
            self.projects.sources.insert(key, path.to_string());
        }
        self.toggle_airfoil(key, true);
        Ok(key)
    }

    /// Adds outlines the settings cut to the project as [`Self::add_outline`]
    /// adds one, each with its file's path (empty for none), looked up at
    /// once among those it holds; their keys.
    fn add_outlines(&mut self, outlines: Vec<Outline>, paths: &[String]) -> Vec<AirfoilKey> {
        if outlines.is_empty() {
            return Vec::new();
        }
        let project = self.projects.file.get_or_insert_with(ProjectFile::default);
        let airfoils = project.airfoils.len();
        let keys = project.add_airfoils(outlines);
        if project.airfoils.len() != airfoils {
            self.projects.modified = true;
        }
        self.projects.touch();
        for (&key, path) in keys.iter().zip(paths) {
            if !path.is_empty() {
                self.projects.sources.insert(key, path.clone());
            }
            self.toggle_airfoil(key, true);
        }
        keys
    }

    /// An outline cut as the next fit will cut it: for the sidebar's
    /// section count (at most one fewer than its points) and corners
    /// setting; settings that cannot be fitted yet leave it to the section
    /// count.
    pub(crate) fn cut_by_settings(&self, outline: &Outline) -> Result<AirfoilData> {
        let most = outline.coordinates.len().saturating_sub(1).max(1);
        let sections = self.settings.sections.value.value.min(most);
        let split = self.settings.spline_config().map_or(Split::from(sections), |c| Split { sections, ..c.split() });
        outline.cut(split)
    }

    /// Puts an airfoil of the project on screen, without a fit, cut as the
    /// next fit will cut it (in one section where the settings cannot cut
    /// it); false when the project does not hold it.
    pub fn show_airfoil(&mut self, key: AirfoilKey) -> bool {
        let Some(outline) = self.projects.file.as_ref().and_then(|f| f.airfoil(key)).map(|a| a.outline.clone()) else { return false };
        let Ok(airfoil) = self.cut_by_settings(&outline).or_else(|_| outline.cut(1)) else { return false };
        self.projects.current = Some(key);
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
    pub fn switch_airfoil(&mut self, key: AirfoilKey) {
        if self.fitting() {
            return self.set_status("Cancel the fit first (Esc) to show another airfoil");
        }
        if !self.show_airfoil(key) {
            return;
        }
        let last = self.projects.last_run_of(key).cloned();
        if let Some(run) = &last {
            self.show_run(run);
        }
        let Some(a) = &self.airfoil else { return };
        let fit = last.map_or_else(|| "not fitted yet".to_string(), |r| format!("run {}", r.number));
        let status = format!("Showing {} ({} points), {fit}", a.display_name(), a.coordinates.len());
        self.set_status(status);
    }

    /// Normalize and align to curve (the report's notice): the shown run is
    /// transformed on the chord of its own fitted curve
    /// ([`ProjectFile::transform_run`]), so its curve's nose is shown on
    /// (0, 0) and its trailing edge on (1, 0), its data with it. The
    /// airfoil's points and the other runs stay as they are; Revert gives
    /// the run back as fitted. Not a settings change: undo does not take it
    /// back.
    pub fn normalize_and_align(&mut self) {
        if self.fitting() {
            return self.set_status("Cancel the fit (Esc) to normalize and align the run");
        }
        let Some(number) = self.projects.shown_run else { return };
        let Some(file) = self.projects.file.as_mut() else { return };
        let Some(chord) = file.transform_run(number) else { return };
        self.transform_changed(number);
        // The status line says what was done, the message log also where
        // the curve was.
        self.messages.add(&crate::report::transformed_words(number, &chord), crate::messages::Kind::Ordinary);
        self.status = format!("Run {number} normalized and aligned to its fitted curve.");
        self.status_kind = crate::messages::Kind::Ordinary;
    }

    /// Revert (the report of a transformed run): the shown run's transform
    /// is cleared, and it is shown as fitted again.
    pub fn revert_transform(&mut self) {
        if self.fitting() {
            return self.set_status("Cancel the fit (Esc) to revert the run");
        }
        let Some(number) = self.projects.shown_run else { return };
        let Some(file) = self.projects.file.as_mut() else { return };
        if file.revert_transform(number).is_none() {
            return;
        }
        self.transform_changed(number);
        self.set_status(format!("Run {number} reverted to the airfoil's points as they are."));
    }

    /// Run `number`'s transform changed: the project is modified, and the
    /// run is shown again in its frame, its comparison with it.
    fn transform_changed(&mut self, number: u32) {
        self.projects.modified = true;
        self.projects.touch();
        if let Some(run) = self.projects.run(number).cloned() {
            self.show_run(&run);
        }
        self.explorer.forget_points();
        self.refresh_comparison();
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
        let read = self.projects.current.and_then(|key| self.projects.sources.get(&key)).cloned();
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

    /// Edit > Remove airfoil from project: asks when it has runs, whether
    /// to remove it with them (the default) or to delete them and keep it.
    /// The buttons are those of Delete's question ([`Self::confirm_delete_runs`]),
    /// the text saying what goes with the airfoil, so the question keeps
    /// the width of every question.
    pub fn confirm_remove_airfoil(&mut self) {
        let Some(key) = self.projects.current.filter(|_| !self.fitting()) else { return };
        let k = self.projects.runs().iter().filter(|r| r.airfoil == key).count();
        if k == 0 {
            return self.remove_current_airfoil();
        }
        let name = self.projects.airfoil_name(key).to_string();
        let its = if k == 1 { "its run".to_string() } else { format!("its {k} runs") };
        self.ask_to_delete(
            "Remove airfoil".into(),
            format!("Remove {name} and {its} from the project, or delete {its} and keep the airfoil? Edit > Restore deleted runs brings them back."),
            format!("Remove {}", crate::dialogs::button_object(&name, "airfoil")),
            Box::new(|app: &mut App| app.remove_current_airfoil()),
            Some((format!("Delete {k} run{}", plural(k)), Box::new(|app: &mut App| app.delete_runs_of_current_airfoil()))),
            Choice::Accept,
            Some((name.clone(), "airfoil")),
        );
    }

    /// Records this frame's program changes as quiet ones.
    pub fn accept_settings_quietly(&mut self) {
        self.history.on_change(self.settings.values(), true, web_time::Instant::now());
        self.history.commit(&self.settings.values());
        self.accept_settings();
        self.quiet = false;
    }

    /// Sets the tolerance from the airfoil when Auto is checked.
    /// Where it came from is Auto's note.
    pub fn update_auto_tolerance(&mut self) {
        if let (true, Some(a)) = (self.settings.auto_tolerance, &self.airfoil) {
            let (tolerance, source) = default_tolerance_and_source(&a.coordinates, a.precision);
            self.settings.tolerance = tolerance.max(1e-9);
            self.tolerance_source = Some(source);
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
        if (extension(&as_path) == ".dat" || is_project(&as_path)) && as_path.is_file() {
            return self.open_path(&as_path);
        }
        match parse_airfoil_text(text, None) {
            Some(parsed) if parsed.coords.len() >= MIN_PASTED_POINTS => {
                let name = parsed.name.clone().unwrap_or_else(|| "Pasted airfoil".into());
                self.offer(ReadReport::placed_in(parsed, "The pasted airfoil", "", &name, "", "Pasted", self.load_frame()));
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
                std::fs::write(&path, text).map_err(|e| spline_airfoil_designer::Error::new(e.to_string()))?;
                Ok(Some(path))
            }))
        }
        #[cfg(target_arch = "wasm32")]
        {
            // Chrome and Edge ask where (the answer arrives later); others download.
            let _ = title;
            let path = PathBuf::from(default);
            Some(make(&path).and_then(|text| {
                match crate::web::save_as(default, filter.0, filter.1, &text).map_err(spline_airfoil_designer::Error::new)? {
                    crate::web::Saving::Downloaded => Ok(Some(path)),
                    crate::web::Saving::Asked => Ok(None),
                }
            }))
        }
    }

    /// File > Save fitted airfoil: asks for the points per side first.
    pub fn on_save_airfoil(&mut self) {
        if self.fitting() {
            return self.set_status(FIT_RUNS_SAVE);
        }
        let (Some(_), Some(airfoil)) = (&self.fit, &self.airfoil) else {
            return self.set_status("No fitted spline to save");
        };
        let default = 20.max(airfoil.coordinates.len().div_ceil(2));
        self.dialog = Some(Dialog::points_per_side(default));
    }

    pub fn save_airfoil(&mut self, per_side: usize) {
        let (Some(fit), Some(airfoil)) = (self.fit.clone(), self.airfoil.clone()) else { return };
        let default = format!("{}_fitted.dat", file_stem(airfoil.file_base(), "airfoil"));
        let make = |_: &Path| fitted_airfoil_text(&fit, &airfoil, per_side);
        match self.save_text_as("Save fitted airfoil", &default, ("Airfoil data", &["dat"]), make) {
            None => self.set_status("Save cancelled"),
            Some(Ok(Some(path))) => self.set_status(format!("{SAVED} {}", path.display())),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(format!("Could not save the file: {}", lower_first(&e.0))),
        }
    }

    /// File > Save spline.
    pub fn on_save_spline(&mut self) {
        if self.fitting() {
            return self.set_status(FIT_RUNS_SAVE);
        }
        let (Some(fit), Some(airfoil)) = (self.fit.clone(), self.airfoil.clone()) else {
            return self.set_status("No fitted spline to save");
        };
        let stem = file_stem(airfoil.file_base(), "airfoil");
        let default = match self.projects.shown() {
            Some(run) => {
                let frame = if run.transform.is_some() { LoadFrame { normalize: true, align: true } } else { LoadFrame::default() };
                output_name(&stem, &run.spline_config, &run.optimization_config, false, frame)
            }
            None => match (self.settings.spline_config(), self.settings.optimization_config()) {
                (Ok(config), Ok(options)) => output_name(&stem, &config, &options, false, LoadFrame::default()),
                _ => format!("{stem}.deg{}.spline.dat", fit.degree),
            },
        };
        // A label a junction of the curve: of the run on screen, the
        // continuity it was fitted with; of a fit the project does not
        // hold, what the settings give the airfoil on screen. None where
        // they do not count the curve's junctions.
        let continuity = match self.projects.shown() {
            Some(run) => run.curve_continuity(),
            None => match (self.settings.spline_config(), self.settings.optimization_config()) {
                (Ok(config), Ok(options)) => Some(self.junction_labels(&config, &options)),
                _ => None,
            },
        }
        .filter(|labels| labels.len() + 1 == fit.section_control_points.len());
        let name = if airfoil.name.is_empty() { airfoil.file_base().to_string() } else { airfoil.name.clone() };
        let make = |_: &Path| spline_text(&fit, name, continuity);
        match self.save_text_as("Save spline control points", &default, ("Spline data", &["spline.dat", "dat"]), make) {
            None => self.set_status("Save cancelled"),
            Some(Ok(Some(path))) => self.set_status(format!("{SAVED} {}", path.display())),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(format!("Could not save the file: {}", lower_first(&e.0))),
        }
    }

    /// File > Save splines of the selected runs: a spline file of each
    /// run the selected rows show (a search's row the fit it ended on, an
    /// airfoil's its best run), each once, into a folder chosen now. On the
    /// desktop the native folder picker; in the browser (Chrome, Edge)
    /// its picker, which answers later.
    pub fn on_save_selected_splines(&mut self) {
        let plan = self.spline_plan();
        if plan.files.is_empty() {
            return self.set_status("Select runs in the log first");
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let picked = self.file_dialog().set_title("Save splines of the selected runs").set_directory(crate::parent::home()).pick_folder();
            match picked {
                Some(folder) => self.save_splines_to(plan, folder),
                None => self.set_status("Save cancelled"),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if !crate::web::files_supported() {
                return self.set_status(crate::app::NO_FILES);
            }
            self.splines_waiting = Some(plan);
            crate::web::pick_save_folder();
        }
    }

    /// The spline files of the selected rows: the run each shows (a
    /// search's row the fit it ended on, an airfoil's its best run), each
    /// run once, in the log's order (rows its filters hide, or a closed
    /// folder holds, after it), named by spec 16 after the airfoil's file
    /// and the run's settings ([`spline_airfoil_designer::naming::output_name`]). A
    /// transformed run is written on its unit chord, which its name says
    /// as Normalize and Align say theirs. Names taken twice are numbered.
    pub(crate) fn spline_plan(&mut self) -> SplinePlan {
        let table = self.table();
        let selected = &self.projects.selected;
        let mut rows: Vec<Row> = table.order.iter().copied().filter(|r| selected.contains(r)).collect();
        let listed: std::collections::HashSet<Row> = rows.iter().copied().collect();
        rows.extend(selected.iter().copied().filter(|r| !listed.contains(r)));
        let mut seen = std::collections::HashSet::new();
        let (mut names, mut files) = (Vec::new(), Vec::new());
        for row in rows {
            let Some(run) = self.projects.run_of_row(row) else { continue };
            let (Some(run), Some(airfoil)) = (self.projects.run_arc(run.number), self.projects.airfoil_arc(run.airfoil)) else { continue };
            if !seen.insert(run.number) {
                continue;
            }
            let stem = file_stem(airfoil.outline.file_base(), "airfoil");
            let frame = if run.transform.is_some() { LoadFrame { normalize: true, align: true } } else { LoadFrame::default() };
            names.push(output_name(&stem, &run.spline_config, &run.optimization_config, false, frame));
            files.push(PlannedSpline { name: String::new(), run: run.clone(), airfoil: airfoil.clone() });
        }
        for (file, name) in files.iter_mut().zip(numbered(&names)) {
            file.name = name;
        }
        SplinePlan { files }
    }

    /// Saves the planned splines into `folder` (the desktop), asking
    /// first where files of their names are there already.
    /// What is in the folder is listed once: a file of a name is there
    /// where the listing has the name, or has it in other case and the
    /// folder takes it for the name (Windows and macOS tell names apart
    /// whatever their case).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_splines_to(&mut self, plan: SplinePlan, folder: PathBuf) {
        let listed: Vec<String> = std::fs::read_dir(&folder).map_or_else(|_| Vec::new(), |entries| entries.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect());
        let exact: std::collections::HashSet<&str> = listed.iter().map(String::as_str).collect();
        let lower: std::collections::HashSet<String> = listed.iter().map(|n| n.to_lowercase()).collect();
        let there = plan.names().map(|n| exact.contains(n) || (lower.contains(&n.to_lowercase()) && folder.join(n).exists())).collect();
        let folder = SplineFolder { shown: folder.display().to_string(), path: folder };
        self.ask_and_save_splines(plan, folder, there);
    }

    /// Writes the planned splines into `folder`; where some are there
    /// already (`there`, one per file) it asks once first: Replace them,
    /// Skip existing (the default) or Cancel.
    pub(crate) fn ask_and_save_splines(&mut self, plan: SplinePlan, folder: SplineFolder, there: Vec<bool>) {
        let k = there.iter().filter(|&&t| t).count();
        if k == 0 {
            return self.write_splines(plan, folder, &there, true);
        }
        let n = plan.files.len();
        let first = plan.files.iter().zip(&there).find(|(_, &t)| t).map(|(f, _)| f.name.clone()).unwrap_or_default();
        let message = match (k, n) {
            (1, 1) => format!("{first} is already in {}. Replace it?", folder.shown),
            (1, _) => format!("{first} is already in {}. Replace it, or skip it and save the others?", folder.shown),
            _ if k == n => format!("All {} spline files are already in {}. Replace them?", format_count_with(n, "", "").trim_end(), folder.shown),
            _ => format!(
                "{} of the {} spline files are already in {}. Replace them, or skip them and save the others?",
                format_count_with(k, "", "").trim_end(),
                format_count_with(n, "", "").trim_end(),
                folder.shown
            ),
        };
        let accept = match k {
            1 => format!("Replace {}", crate::dialogs::button_object(&first, "file")),
            _ => format!("Replace {}", format_count(k, "file")),
        };
        let skip = Rc::new(RefCell::new(Some((plan, folder, there))));
        let replace = skip.clone();
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title: "Save splines".into(),
            message,
            accept,
            destructive: true,
            other: Some("Skip existing".into()),
            other_destructive: false,
            otherwise: Some(Box::new(move |app: &mut App| {
                if let Some((plan, folder, there)) = skip.borrow_mut().take() {
                    app.write_splines(plan, folder, &there, false);
                }
            })),
            save_first: false,
            named: (k == 1).then(|| (first.clone(), "file")),
            default: crate::dialogs::Choice::Other,
            cancelled: "Save cancelled".into(),
            then: Box::new(move |app: &mut App| {
                if let Some((plan, folder, there)) = replace.borrow_mut().take() {
                    app.write_splines(plan, folder, &there, true);
                }
            }),
        }));
    }

    /// Writes each planned spline, as Save spline writes the shown run,
    /// over a file of its name where `replace`, else skipping those
    /// `there` says are there already: at once where they are written
    /// within a second, else in a dialog that shows how far the writing is
    /// and can cancel it.
    fn write_splines(&mut self, plan: SplinePlan, folder: SplineFolder, there: &[bool], replace: bool) {
        let mut skipped = 0;
        let mut tasks = Vec::new();
        for (file, &is_there) in plan.files.into_iter().zip(there) {
            if is_there && !replace {
                skipped += 1;
                continue;
            }
            #[cfg(not(target_arch = "wasm32"))]
            tasks.push(SplineTask { path: folder.path.join(&file.name), file });
            #[cfg(target_arch = "wasm32")]
            tasks.push(SplineTask { file });
        }
        let mut batch = Batch::new(tasks, SplineTask::write);
        batch.spawn(self.work_threads);
        let mut saving = SavingSplines { batch, folder, skipped };
        if behind_bar(saving.write(self.file_slice), saving.progress()) {
            self.show_progress(format!("Saving {} to {}", format_count(saving.count(), "spline"), saving.folder()));
            self.dialog = Some(Dialog::SavingSplines(saving));
            return;
        }
        self.finish_saving_splines(saving);
    }

    /// Writes what is left of the splines being saved and says what was
    /// saved (the browser writes them now, and says so later).
    pub fn finish_saving_splines(&mut self, saving: SavingSplines) {
        let SavingSplines { batch, folder, skipped } = saving;
        let (mut done, mut failed) = (Vec::new(), Vec::new());
        for written in batch.finish() {
            match written {
                Ok(file) => done.push(file),
                Err(failure) => failed.push(failure),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.splines_saved(&folder.shown, done.len(), skipped, failed, 0);
        #[cfg(target_arch = "wasm32")]
        crate::web::write_files(&folder.id, &folder.shown, done, skipped, failed);
    }

    /// Cancel of the splines being saved: those written are kept, and the
    /// status line says how many, and how many were not saved. The browser
    /// writes them all together at the end, so none is.
    pub fn cancel_saving_splines(&mut self, saving: SavingSplines) {
        let count = saving.count();
        let SavingSplines { batch, folder, skipped } = saving;
        let written = batch.stop();
        if cfg!(target_arch = "wasm32") {
            return self.set_status("Save cancelled");
        }
        let (mut saved, mut failed) = (0, Vec::new());
        for (_, w) in written {
            match w {
                Ok(_) => saved += 1,
                Err(failure) => failed.push(failure),
            }
        }
        let left = count - saved - failed.len();
        self.splines_saved(&folder.shown, saved, skipped, failed, left);
    }

    /// Says what was saved: "Saved 12 splines to C:\splines | skipped 3
    /// already there | cancelled, 40 not saved | 1 failed:
    /// naca0012.deg5.spline.dat: access is denied", each failure in the
    /// message log.
    pub(crate) fn splines_saved(&mut self, folder: &str, saved: usize, skipped: usize, failed: Vec<(String, String)>, cancelled: usize) {
        let mut status = format!("Saved {} to {folder}", format_count(saved, "spline"));
        if skipped > 0 {
            status += &format!(" | skipped {} already there", format_count_with(skipped, "", "").trim_end());
        }
        if cancelled > 0 {
            status += &format!(" | cancelled, {} not saved", format_count_with(cancelled, "", "").trim_end());
        }
        let Some((name, why)) = failed.first() else {
            return self.set_status(status);
        };
        status += &format!(" | {} failed: {name}: {}", format_count_with(failed.len(), "", "").trim_end(), lower_first(why));
        for (name, why) in &failed {
            self.log_error(format!("Could not save {name}: {}", lower_first(why)));
        }
        self.fail_after_logged(status);
    }

    /// File > Export CAD.
    pub fn on_export_cad(&mut self) {
        if self.fit.is_none() {
            return self.set_status("No fitted spline to export");
        }
        // The fit kept is the one before the fit that runs, no longer the
        // one on screen (the menu item and the Export icon are disabled).
        if self.fitting() {
            return self.set_status("Cancel the fit first (Esc) to export the fit");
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
        let (_, label, suffix) = crate::dialogs::CAD_FORMATS[choice.format];
        let default = format!("{}{suffix}", file_stem(airfoil.file_base(), "airfoil"));
        let make = |path: &Path| cad_text(&fit, &airfoil, &choice, path);
        match self.save_text_as("Export CAD", &default, (label, &[suffix.trim_start_matches('.')]), make) {
            None => self.set_status("Export cancelled"),
            Some(Ok(Some(path))) => self.set_status(format!("Exported {}", path.display())),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(format!("Could not export the curve: {}", lower_first(&e.0))),
        }
    }

    /// File > Export runs as Parquet (desktop): the log's table, a row a
    /// run and every column, hidden ones too, in the log's order, with
    /// real types ([`spline_airfoil_designer::runs_parquet`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn on_export_runs(&mut self) {
        if self.projects.runs().is_empty() {
            return self.set_status("No runs to export");
        }
        // Named after the project's file, else as Save project as names it.
        let base = match (&self.projects.path, self.projects.airfoils()) {
            (Some(path), _) => path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            (None, [only]) => only.outline.file_base().to_string(),
            (None, _) => String::new(),
        };
        let default = format!("{}_runs.parquet", file_stem(&base, "project"));
        let Some(path) = self
            .file_dialog()
            .set_title("Export runs as Parquet")
            .set_directory(crate::parent::home())
            .set_file_name(default)
            .add_filter("Parquet", &["parquet"])
            .save_file()
        else {
            return self.set_status("Export cancelled");
        };
        self.export_runs(&path);
    }

    /// Writes the runs table to `path` (File > Export runs as Parquet) on a
    /// thread of its own, from a copy of the project as it is now (its
    /// lists share their runs): the window goes on meanwhile, and
    /// [`Self::tick_export`] says how it went. One export at a time.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_runs(&mut self, path: &Path) {
        if self.exporting.is_some() {
            return self.set_status(EXPORTING);
        }
        let Some(file) = &self.projects.file else {
            return self.set_status("No runs to export");
        };
        if file.runs.is_empty() {
            return self.set_status("No runs to export");
        }
        let (file, order, path) = (file.clone(), self.explorer.table_order(), path.to_path_buf());
        self.set_status(format!("Exporting {} to {}", format_count(file.runs.len(), "run"), path.display()));
        let to = path.clone();
        let thread = std::thread::spawn(move || spline_airfoil_designer::runs_parquet::save(&file, &order, &to));
        self.exporting = Some(Exporting { path, thread });
    }

    /// Takes in a finished export of the runs ([`Self::export_runs`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn tick_export(&mut self, ctx: &eframe::egui::Context) {
        let Some(exporting) = &self.exporting else { return };
        if !exporting.thread.is_finished() {
            return ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let Exporting { path, thread } = self.exporting.take().unwrap();
        let closing = std::mem::take(&mut self.close_after_export);
        match thread.join() {
            Ok(Ok(rows)) => {
                self.set_status(format!("Exported {} to {}", format_count(rows, "run"), path.display()));
                if closing {
                    self.close_window(ctx);
                }
                return;
            }
            Ok(Err(e)) => self.fail(format!("Could not export the runs: {}", lower_first(&e.0))),
            Err(_) => self.fail("Could not export the runs: the export failed".to_string()),
        }
        // The window waited to close: it stays, shown, to say why.
        if closing {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
        }
    }

    /// View > Fit report: the report of the shown fit, in the report
    /// column (shown again if it was hidden), or the sheet's Report tab
    /// where the column is folded. Without a fit the report says how to
    /// make one.
    pub fn on_report(&mut self) {
        self.set_report_column(true);
        self.set_report_tab(0);
        // Where the column stands beside the profile the folded sheet keeps
        // its tab, so narrowing the window later shows the profile.
        if !self.regions.column_fits {
            self.sheet_tab = 1;
        }
    }

    // -----------------------------------------------------------------
    // Projects

    /// True when nothing unsaved is lost (or the user already said so).
    /// Otherwise asks, in the app's own dialog: Save (then goes on if it
    /// saved), Don't save (goes on) or Cancel (status `cancelled`); going
    /// on calls `retry`, which repeats the action that asked. The changes
    /// are runs, or airfoils added or removed: the question names neither.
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
            title: "Unsaved changes".into(),
            message: format!("Save the changes to {name}? Changes that are not saved are lost."),
            accept: format!("Save {}", crate::dialogs::button_object(&name, "project")),
            named: Some((name.clone(), "project")),
            destructive: false,
            other: Some("Don't save".into()),
            other_destructive: true,
            otherwise: None,
            save_first: true,
            default: crate::dialogs::Choice::Accept,
            cancelled: cancelled.into(),
            then: Box::new(move |app: &mut App| {
                app.discard_confirmed = true;
                retry(app);
                app.discard_confirmed = false;
            }),
        }));
        false
    }

    /// The window may close: unsaved runs confirmed, a running fit
    /// cancelled. While the runs are being exported it waits for the file
    /// (the export's thread would die with the window): the window stays
    /// and closes once the file is written ([`Self::tick_export`]), or
    /// stays to show the error.
    pub fn confirm_close(&mut self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.close_after_export {
            self.set_status(CLOSING_AFTER_EXPORT);
            return false;
        }
        if !self.confirm_discard("Close cancelled.", |app| app.close_now = true) {
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.exporting.is_some() {
            self.close_after_export = true;
            self.set_status(CLOSING_AFTER_EXPORT);
            return false;
        }
        if let Some(r) = &self.running {
            r.cancel();
        }
        true
    }

    /// Closes the main window, the user having said so (the unsaved-runs
    /// question answered): a running fit is cancelled and nothing is asked
    /// again. While the runs are being exported it waits for the file
    /// first, as [`Self::confirm_close`] does.
    pub(crate) fn close_window(&mut self, ctx: &eframe::egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.exporting.is_some() {
            self.close_after_export = true;
            return self.set_status(CLOSING_AFTER_EXPORT);
        }
        if let Some(r) = &self.running {
            r.cancel();
        }
        self.projects.modified = false;
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
    }

    pub fn reset_project(&mut self) {
        self.projects = crate::explorer::Projects::default();
        self.projects.touch();
        self.measuring = None;
        self.explorer.forget_points();
        self.explorer.forget_open_rows();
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
            .add_filter("Spline project", &project::EXTENSIONS)
            .add_filter("All files", &["*"])
            .pick_file()
        {
            self.open_project(&path);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_file("Open project", "Spline project", &project::EXTENSIONS);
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
            self.set_status("Cancel the fit first (Esc) to open a file");
            return false;
        }
        let (bytes, path, recent) = match source {
            ProjectSource::Path(path) => (std::fs::read(&path).map_err(|e| spline_airfoil_designer::Error::new(e.to_string())), path, true),
            ProjectSource::Bytes { name, bytes, path } => {
                let recent = path.is_some();
                (Ok(bytes), PathBuf::from(path.unwrap_or(name)), recent)
            }
        };
        // The reader of the file's format, which checks what it reads.
        let opened = match bytes.and_then(v3::open) {
            Ok(opened) => opened,
            Err(e) => {
                self.fail(format!("Cannot open {}: {}", file_name(&path), lower_first(&e.0)));
                return false;
            }
        };
        let mut opening = Opening { opened, path, recent };
        if behind_bar(opening.read(self.file_slice), opening.progress()) {
            self.show_progress(format!("Opening {}", opening.name()));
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
            self.set_status("Cancel the fit first (Esc) to open a file");
            return false;
        }
        let Opening { opened, path, recent } = opening;
        match opened.finish() {
            Ok(loaded) => self.open_loaded(loaded, path, recent),
            Err(e) => {
                self.fail(format!("Cannot open {}: {}", file_name(&path), lower_first(&e.0)));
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
        let LoadedProject { project, warnings } = loaded;
        let (airfoil_count, run_count) = (project.airfoils.len(), project.runs.len());
        // The run of the highest number: the work as it was left.
        let last = project.runs.last().map(|r| (**r).clone());
        let first_airfoil = project.airfoils.first().map(|a| a.key);
        self.clear_airfoil();
        self.projects = crate::explorer::Projects::default();
        self.explorer.forget_open_rows();
        self.projects.file = Some(project);
        self.projects.path = Some(path.to_path_buf());
        self.projects.touch();
        // What its runs lack is measured in the background.
        self.start_measuring();
        // The table's first run is selected, as by a click on it: it shows
        // in the plots, on its airfoil, and in the info box. A project
        // without runs shows its first airfoil.
        let first = self.first_row();
        if let Some(key) = first.as_ref().map(|(_, run)| run.airfoil).or(first_airfoil) {
            self.show_airfoil(key);
        }
        // The sidebar has the settings of the last run, as they were set.
        if let Some(last) = &last {
            self.apply_run_settings(last);
        }
        // What the import of an older file changed on the way: each a line
        // of the message log (and of the console); the status line says
        // that they are there, after what was opened.
        for warning in &warnings {
            eprintln!("{warning}");
            self.messages.add(warning, crate::messages::Kind::Ordinary);
        }
        let mut status = format!(
            "Opened {} with {} and {}",
            file_name(path),
            format_count(airfoil_count, "airfoil"),
            format_count(run_count, "run")
        );
        if !warnings.is_empty() {
            let notes = if warnings.len() == 1 { "the change" } else { "the changes" };
            status += &format!(". The message log lists {notes} its import made.");
        }
        self.set_status(status);
        self.explorer.forget_points();
        self.refresh_comparison();
        if let Some((row, _)) = first {
            self.select_run(row);
            // Its folders start closed, but those that hold the run shown
            // open (its airfoil's, a search's).
            if let Some(n) = self.projects.shown_run {
                self.open_to(crate::explorer::Row::Run(n));
            }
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
        self.save_project_then(None);
    }

    /// Saves the project to its file (asks where, for a project without
    /// one), then goes on with `then` once the file is written: at once,
    /// after the dialog that writes it, or when the browser has written it.
    /// Not saved (cancelled, or failed), nothing goes on.
    ///
    /// A project read from a file of format 1 or 2 is saved over it only
    /// when the user says so: format 3 is what versions before 0.3 cannot
    /// open. Saved once, it is of format 3, and is not asked about again.
    pub fn save_project_then(&mut self, then: Option<Box<dyn FnOnce(&mut App)>>) {
        let Some(path) = self.projects.path.clone().filter(|_| self.projects.file.is_some()) else {
            self.on_save_project_as();
            return self.go_on_when_saved(then);
        };
        let older = self.projects.file.as_ref().and_then(|f| f.read_version.as_deref()).is_some_and(|v| major_version(v) < 3);
        if older {
            return self.ask_to_convert(path, then);
        }
        self.begin_saving(path, false);
        self.go_on_when_saved(then);
    }

    /// Before a file of an older format is saved over: Convert saves the
    /// project to it, Save as... asks for another file (the old one stays
    /// as it is), Cancel saves nothing. Either save goes on with `then`.
    fn ask_to_convert(&mut self, path: PathBuf, then: Option<Box<dyn FnOnce(&mut App)>>) {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let then = Rc::new(RefCell::new(then));
        let elsewhere = then.clone();
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title: "Save project".into(),
            message: format!("{name} was saved by an older version. Saving converts it to format 3, which versions before 0.3 cannot open."),
            accept: format!("Convert {}", crate::dialogs::button_object(&name, "project")),
            named: Some((name.clone(), "project")),
            destructive: true,
            other: Some("Save as...".into()),
            other_destructive: false,
            otherwise: Some(Box::new(move |app: &mut App| {
                app.on_save_project_as();
                app.go_on_when_saved(elsewhere.borrow_mut().take());
            })),
            save_first: false,
            default: crate::dialogs::Choice::Accept,
            cancelled: "Save cancelled".into(),
            then: Box::new(move |app: &mut App| {
                app.begin_saving(path, false);
                app.go_on_when_saved(then.borrow_mut().take());
            }),
        }));
    }

    /// Goes on with `then` once the save just begun has written the file:
    /// after the dialog that writes it, when the browser has written it,
    /// or now, where it is written. Not saved (Save as or the question
    /// before converting cancelled, or the save failed), nothing goes on.
    fn go_on_when_saved(&mut self, then: Option<Box<dyn FnOnce(&mut App)>>) {
        let Some(then) = then else { return };
        if let Some(Dialog::Saving(saving)) = &mut self.dialog {
            saving.then = Some(then);
        } else if let Some(later) = &mut self.saved_later {
            later.then = Some(then);
        } else if !self.projects.modified && self.dialog.is_none() {
            then(self);
        }
    }

    /// File > Save project as.
    pub fn on_save_project_as(&mut self) {
        let Some((folder, default)) = self.save_as_proposal() else {
            return self.set_status("No airfoil loaded to save");
        };
        // The browser downloads the file under its default name.
        #[cfg(target_arch = "wasm32")]
        {
            let _ = folder;
            self.save_project_to(PathBuf::from(default));
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.ask_project_path(folder.unwrap_or_else(crate::parent::home), default);
    }

    /// What Save project as proposes: the folder (None: the home folder)
    /// and the file name, always with the extension projects are saved
    /// with. A project that has a file proposes its own name in its own
    /// folder (`library.asfproj` of an older version: `library.splineairfoil`
    /// beside it); one that has none is named after its airfoil while it
    /// has one, else `project`. None without a project.
    pub(crate) fn save_as_proposal(&self) -> Option<(Option<PathBuf>, String)> {
        let file = self.projects.file.as_ref()?;
        let own = self.projects.path.as_deref().and_then(|path| {
            let stem = path.file_stem()?.to_string_lossy().into_owned();
            // The browser's paths name a file it was given, in no folder
            // it can show: there the name alone is proposed.
            let folder = path.parent().filter(|f| cfg!(not(target_arch = "wasm32")) && f.is_dir()).map(Path::to_path_buf);
            Some((folder, stem))
        });
        let (folder, stem) = own.unwrap_or_else(|| {
            let base = match &file.airfoils[..] {
                [only] => only.outline.file_base(),
                _ => "",
            };
            (None, file_stem(base, "project"))
        });
        Some((folder, project::project_file_name(&stem)))
    }

    /// Asks where to save the project, then saves it there.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask_project_path(&mut self, folder: PathBuf, default: String) {
        let Some(chosen) = self
            .file_dialog()
            .set_title("Save project as")
            .set_directory(folder)
            .set_file_name(default)
            .add_filter("Spline project", &[project::EXTENSION])
            .save_file()
        else {
            return self.set_status("Save cancelled");
        };
        let path = with_project_extension(&chosen);
        if path != chosen {
            if path.exists() {
                let base = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
                    title: "Save project as".into(),
                    message: format!("{base} already exists. Replace it?"),
                    accept: format!("Replace {}", crate::dialogs::button_object(&base, "file")),
                    named: Some((base.clone(), "file")),
                    destructive: true,
                    other: None,
                    other_destructive: false,
                    otherwise: None,
                    save_first: false,
                    default: crate::dialogs::Choice::Cancel,
                    cancelled: "Save cancelled".into(),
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

    /// Saves the project to `path`: at once when it is written within a
    /// second, else in a dialog that shows how far the writing is and can
    /// cancel it. The file is of the project as it is now. `becomes`: the
    /// path becomes the project's file.
    fn begin_saving(&mut self, path: PathBuf, becomes: bool) {
        if self.projects.file.is_none() {
            return;
        }
        // The file is opened first: one that cannot be written says so
        // before anything is written, and the browser asks where to save
        // while the click that asked still lets it.
        let sink = match open_sink(&path) {
            Ok(sink) => sink,
            Err(e) => return self.fail(could_not_save(&path, &e.0)),
        };
        let Some(file) = self.projects.file.as_mut() else { return };
        let mut saving = Saving { writer: ProjectWriter::new(file, sink), path, becomes, stamp: self.projects.stamp, then: None };
        // What is left of a save that will take under a second is written
        // now, but no faster than the file takes it: one the browser has
        // to catch up with goes on in the dialog.
        if saving.write(self.file_slice) && (saving.progress() < AT_ONCE || saving.write(Duration::MAX)) {
            self.show_progress(format!("Saving {}", saving.name()));
            self.dialog = Some(Dialog::Saving(saving));
            return;
        }
        self.finish_saving(saving);
    }

    /// Writes what is left of the project being saved and puts the file in
    /// place, then goes on with what waited for the save.
    pub fn finish_saving(&mut self, saving: Saving) {
        if saving.given_up() {
            return self.set_status("Save cancelled");
        }
        let Saving { writer, path, becomes, stamp, then } = saving;
        // A project the reader would refuse is not saved: the error says
        // where it is wrong ("Save failed: <place>: <problem>."). Nor is
        // one the file did not take ("Save failed: <why>").
        let sink = match writer.finish() {
            Ok(sink) => sink,
            Err(e) => return self.fail(could_not_save(&path, &e.0)),
        };
        match end_saving(sink) {
            // The browser saves it and says so later (`project_saved`).
            Ok(false) => self.saved_later = Some(SavedLater { stamp, then }),
            Ok(true) => {
                if becomes {
                    self.projects.path = Some(path.clone());
                    self.store.add_recent(&path);
                }
                self.saved_as_format_3();
                // A project that changed while it was written (a fit
                // ended) holds what the file does not.
                if self.projects.stamp == stamp {
                    self.projects.modified = false;
                }
                self.set_status(format!("{SAVED} {}", path.display()));
                if let Some(then) = then.filter(|_| !self.projects.modified) {
                    then(self);
                }
            }
            Err(e) => self.fail(could_not_save(&path, &e.0)),
        }
    }

    /// The browser has written the project, to `path`, which is its file
    /// from now on. The project is saved only if it did not change since
    /// the bytes that were written were made (a fit that ended meanwhile is
    /// not in the file), and what waited for the save goes on only then.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn project_saved(&mut self, path: PathBuf) {
        self.projects.path = Some(path.clone());
        self.store.add_recent(&path);
        self.saved_as_format_3();
        let later = self.saved_later.take();
        if later.as_ref().is_none_or(|l| l.stamp == self.projects.stamp) {
            self.projects.modified = false;
        }
        if let Some(then) = later.and_then(|l| l.then).filter(|_| !self.projects.modified) {
            then(self);
        }
    }

    /// The project's file is of format 3 now, whatever it was read from:
    /// a later Save does not ask before converting it.
    fn saved_as_format_3(&mut self) {
        if let Some(file) = self.projects.file.as_mut() {
            file.read_version = Some(v3::FORMAT_VERSION.to_string());
        }
    }

    /// Delete runs: confirm, then delete the selected runs. Where airfoils'
    /// rows are selected, one question for all of them: delete their runs
    /// and keep them (the default), or remove them with their runs.
    pub fn confirm_delete_runs(&mut self) {
        let k = self.projects.selected.len();
        if k == 0 || self.fitting() {
            return;
        }
        let removal = self.removal();
        let delete = |app: &mut App| app.delete_selected_runs();
        let Some(&first) = removal.airfoils.first() else {
            // What goes, counted as the status counts it after: a search's
            // row stands for its fits, and the search goes with them.
            let (r, n) = (removal.other_runs, removal.other_searches);
            let runs = format!("{r} run{}", plural(r));
            let searches = match n {
                1 => "1 tolerance search".to_string(),
                n => format!("{n} tolerance searches"),
            };
            let (title, what, button) = match (r, n) {
                (0, 0) => return,
                (0, _) => (format!("Delete tolerance search{}", if n == 1 { "" } else { "es" }), searches.clone(), searches),
                (_, 0) => (format!("Delete run{}", plural(r)), runs.clone(), runs),
                _ => (format!("Delete run{}", plural(r)), format!("{runs} and {searches}"), runs),
            };
            // Singular for one, as "Remove airfoil" is.
            return self.ask_to_delete(
                title,
                format!("Delete {what} from the project? Edit > Restore deleted runs brings them back."),
                format!("Delete {button}"),
                Box::new(delete),
                None,
                Choice::Accept,
                None,
            );
        };
        // A long name gives way to its noun on the button.
        let name = self.projects.airfoil_name(first).to_string();
        let a = removal.airfoils.len();
        let remove = match a {
            1 => format!("Remove {}", crate::dialogs::button_object(&name, "airfoil")),
            a => format!("Remove {a} airfoils"),
        };
        let named = (a == 1).then(|| (name.clone(), "airfoil"));
        let remove_them = Box::new(|app: &mut App| app.remove_selected_airfoils());
        let r = removal.runs();
        if r == 0 {
            // Airfoils without runs, and nothing else: no run to delete,
            // so removing them is all there is to ask about.
            // Cancel is the default: Delete then Enter never removes an
            // airfoil, also not one a deletion just emptied of runs.
            let title = if a == 1 { "Remove airfoil" } else { "Remove airfoils" };
            let message = format!("Remove {} from the project? Edit > Restore deleted runs brings them back.", removal.words(&name));
            return self.ask_to_delete(title.into(), message, remove, remove_them, None, Choice::Cancel, named);
        }
        // What else is selected is said apart (Logbook detail 14.3).
        let title = if a == 1 { "Delete runs or airfoil" } else { "Delete runs or airfoils" };
        let message = format!("{} Edit > Restore deleted runs brings them back.", removal.question(&name));
        self.ask_to_delete(title.into(), message, format!("Delete {r} run{}", plural(r)), Box::new(delete), Some((remove, remove_them)), Choice::Accept, named);
    }

    /// The question before rows are deleted: `accept` does `then`; the
    /// `other` button, destructive too, does its own action; `default` is
    /// what Enter presses; `named`, the airfoil's name on a button and the
    /// noun for it ([`crate::dialogs::Confirm::named`]).
    fn ask_to_delete(
        &mut self,
        title: String,
        message: String,
        accept: String,
        then: Box<dyn FnOnce(&mut App)>,
        other: Option<(String, Box<dyn FnOnce(&mut App)>)>,
        default: Choice,
        named: Option<(String, &'static str)>,
    ) {
        let (other, otherwise) = other.map_or((None, None), |(label, action)| (Some(label), Some(action)));
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title,
            message,
            accept,
            destructive: true,
            other_destructive: other.is_some(),
            other,
            otherwise,
            save_first: false,
            default,
            cancelled: String::new(),
            then,
            named,
        }));
    }
}

/// The file a project chosen to be saved at `path` is written to: `path`
/// when it names a project (`.splineairfoil`, or `.asfproj` where the user
/// typed that), else `path` with `.splineairfoil` added. (The browser's
/// picker adds the extension itself.)
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn with_project_extension(path: &Path) -> PathBuf {
    if is_project(path) {
        return path.to_path_buf();
    }
    let mut name = path.as_os_str().to_os_string();
    name.push(".");
    name.push(project::EXTENSION);
    PathBuf::from(name)
}

/// Opens the file a project is saved to. The desktop writes a temporary
/// file beside `path`, refusing a read-only `path`. The browser writes over
/// a file it was given (Chrome, Edge), asks where to save a new one there,
/// and elsewhere gathers a download under the name of `path`.
fn open_sink(path: &Path) -> Result<ProjectSink> {
    #[cfg(not(target_arch = "wasm32"))]
    return spline_airfoil_designer::project::FileSink::create(path);
    #[cfg(target_arch = "wasm32")]
    crate::web::SaveSink::begin(&path.to_string_lossy(), "Spline project", &project::EXTENSIONS).map_err(spline_airfoil_designer::Error::new)
}

/// Puts the written file in place; false when the browser finishes it
/// later (and says so).
fn end_saving(sink: ProjectSink) -> Result<bool> {
    #[cfg(not(target_arch = "wasm32"))]
    return sink.commit().map(|()| true);
    #[cfg(target_arch = "wasm32")]
    Ok(sink.end())
}

/// What Save fitted airfoil writes: `per_side` points a side of the fit's
/// curve, where the airfoil was loaded, in its units: with its decimals,
/// and at least those that resolve a millionth of the chord (6 at unit
/// chord, 4 for a chord of 250 mm).
pub(crate) fn fitted_airfoil_text(fit: &FitResult, airfoil: &AirfoilData, per_side: usize) -> Result<String> {
    let name = if airfoil.name.is_empty() { &airfoil.filename } else { &airfoil.name };
    let decimals = airfoil.precision.max(chord_decimals(airfoil.chord_frame().length));
    resample(&fit.curves(), per_side).and_then(|points| airfoil_data_text(&points, Some(name), Some(decimals)))
}

/// What Export CAD writes to `path` (its suffix names the format): the
/// fit's curves, merged and closed as `choice` says, scaled so that the
/// airfoil's chord is `choice.scale` long in its units.
pub(crate) fn cad_text(fit: &FitResult, airfoil: &AirfoilData, choice: &CadChoice, path: &Path) -> Result<String> {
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
    Ok(export::text(path, &curves, choice.scale / airfoil.chord_frame().length, units)?)
}

/// The decimals that resolve a millionth of a chord `chord` long: 6 at a
/// unit chord, fewer for a longer one.
fn chord_decimals(chord: f64) -> i32 {
    if chord.is_finite() && chord > 0.0 {
        ((6.0 - chord.log10()) - 1e-9).ceil().max(0.0) as i32
    } else {
        6
    }
}

#[cfg(test)]
mod tests {
    use super::chord_decimals;

    /// The decimals that resolve a millionth of the chord: 6 at a unit
    /// chord, 4 for 250 mm, 3 for exactly 1000, none for a chord past a
    /// million; 6 where there is no chord to measure.
    #[test]
    fn chord_decimals_resolve_a_millionth_of_the_chord() {
        assert_eq!(chord_decimals(1.0), 6);
        assert_eq!(chord_decimals(250.0), 4);
        assert_eq!(chord_decimals(0.2), 7);
        assert_eq!(chord_decimals(1000.0), 3);
        assert_eq!(chord_decimals(1001.0), 3);
        assert_eq!(chord_decimals(999.0), 4);
        assert_eq!(chord_decimals(1e7), 0);
        for none in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(chord_decimals(none), 6, "{none}");
        }
    }
}
