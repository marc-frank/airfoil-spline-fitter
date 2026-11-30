//! Updates: the app asks GitHub for its latest release when it starts and
//! says so at the right of the menu bar when that is newer. The window that
//! shows what changed downloads the file of this copy of the app and runs it
//! when it is an installer.
//!
//! The requests are made by the system's own `curl` (Windows 10 and later
//! and macOS bring it; Linux has it, or `wget`), so the app has no network
//! code of its own. Without either nothing is checked. A request names the
//! release wanted and nothing of the user or the computer.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

use eframe::egui::{self, Ui};

use crate::app::App;
use crate::dialogs::Dialog;
use crate::theme::{size, typeface, Palette};
use crate::widgets;

/// The latest published release (GitHub's API; drafts and pre-releases are
/// not it).
const LATEST: &str = "https://api.github.com/repos/marc-frank/airfoil-spline-fitter/releases/latest";
/// Where the files of a release are: none is downloaded from elsewhere.
const FILES: &str = "https://github.com/marc-frank/airfoil-spline-fitter/releases/download/";
/// The latest release as a page, for a copy of the app that no file of a
/// release is for.
const PAGE: &str = "https://github.com/marc-frank/airfoil-spline-fitter/releases/latest";

/// What a file of a release is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The Windows installer.
    Msi,
    /// The Windows program, run as it is.
    Exe,
    /// The macOS disk image.
    Dmg,
    /// The Linux program, run as it is.
    AppImage,
    /// The Debian package.
    Deb,
}

impl Kind {
    fn extension(self) -> &'static str {
        match self {
            Kind::Msi => "msi",
            Kind::Exe => "exe",
            Kind::Dmg => "dmg",
            Kind::AppImage => "AppImage",
            Kind::Deb => "deb",
        }
    }

    /// What the window's button says it does with the file.
    pub fn button(self) -> &'static str {
        match self {
            Kind::Msi => "Download and install",
            Kind::Dmg | Kind::Deb => "Download and open",
            Kind::Exe | Kind::AppImage => "Download",
        }
    }
}

/// This copy of the app: which file of a release replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Build {
    pub kind: Kind,
    pub system: &'static str,
    pub arch: &'static str,
}

impl Build {
    /// How the name of its file ends (`-windows-x64.msi`).
    fn suffix(&self) -> String {
        format!("-{}-{}.{}", self.system, self.arch, self.kind.extension())
    }

    /// The running copy; none where no file of a release is for it.
    pub fn this() -> Option<Build> {
        let exe = std::env::current_exe().ok()?;
        if cfg!(target_os = "windows") {
            let arch = match std::env::consts::ARCH {
                "x86_64" => "x64",
                "x86" => "x86",
                "aarch64" => "arm64",
                _ => return None,
            };
            // Installed: the installer put it where it is.
            let kind = if installed_on_windows(&exe) { Kind::Msi } else { Kind::Exe };
            Some(Build { kind, system: "windows", arch })
        } else if cfg!(target_os = "macos") {
            Some(Build { kind: Kind::Dmg, system: "macos", arch: "universal" })
        } else if cfg!(target_os = "linux") {
            let arch = match std::env::consts::ARCH {
                "x86_64" => "x86_64",
                "aarch64" => "aarch64",
                _ => return None,
            };
            // An AppImage says so; a package installs under /usr.
            let packaged = std::env::var_os("APPIMAGE").is_none() && exe.starts_with("/usr");
            Some(Build { kind: if packaged { Kind::Deb } else { Kind::AppImage }, system: "linux", arch })
        } else {
            None
        }
    }
}

/// Whether the Windows installer put the program where it runs from: the
/// folder it recorded in the registry is the program's.
fn installed_on_windows(exe: &Path) -> bool {
    let Some(folder) = exe.parent() else { return false };
    let asked = quiet("reg").args(["query", r"HKLM\Software\AirfoilSplineFitter", "/v", "InstallDir"]).output();
    let Ok(output) = asked else { return false };
    recorded_folder(&String::from_utf8_lossy(&output.stdout)).is_some_and(|recorded| same_folder(&recorded, &folder.to_string_lossy()))
}

/// The folder in what `reg query ... /v InstallDir` prints.
fn recorded_folder(printed: &str) -> Option<String> {
    let line = printed.lines().find(|l| l.contains("InstallDir"))?;
    let (_, value) = line.split_once("REG_SZ")?;
    Some(value.trim().to_string()).filter(|v| !v.is_empty())
}

/// Two Windows folders, however they are written.
fn same_folder(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.trim().trim_start_matches(r"\\?\").trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    plain(a) == plain(b)
}

/// A file of a release, for this copy of the app.
#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseFile {
    pub name: String,
    pub url: String,
    /// Bytes; 0 when the release does not say.
    pub size: u64,
    pub kind: Kind,
}

/// A release newer than the running app.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// Its version, without the tag's `v`.
    pub version: String,
    /// Its notes, as written (Markdown).
    pub notes: String,
    /// Its file for this copy of the app, when it has one.
    pub file: Option<ReleaseFile>,
}

/// The numbers of a version (`v1.2.3-rc.1` is 1, 2, 3).
fn numbers(version: &str) -> Vec<u64> {
    let plain = version.trim().trim_start_matches(['v', 'V']);
    plain.split(['-', '+']).next().unwrap_or("").split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// Whether version `latest` is later than `current`.
pub fn newer(latest: &str, current: &str) -> bool {
    let (a, b) = (numbers(latest), numbers(current));
    let n = a.len().max(b.len());
    let padded = |v: &[u64]| (0..n).map(|i| v.get(i).copied().unwrap_or(0)).collect::<Vec<_>>();
    padded(&a) > padded(&b)
}

/// The release GitHub answered with (`json`), when it is newer than
/// `current`; with its file for `build`.
pub fn newer_release(json: &str, current: &str, build: Option<Build>) -> Result<Option<Release>, String> {
    let answer: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("the answer is not a release ({e})"))?;
    let Some(tag) = answer["tag_name"].as_str() else {
        return Err(answer["message"].as_str().map_or_else(|| "the answer names no release".to_string(), str::to_string));
    };
    if answer["draft"].as_bool() == Some(true) || answer["prerelease"].as_bool() == Some(true) || !newer(tag, current) {
        return Ok(None);
    }
    let file = build.and_then(|build| {
        let suffix = build.suffix();
        answer["assets"].as_array()?.iter().find_map(|asset| {
            let (name, url) = (asset["name"].as_str()?, asset["browser_download_url"].as_str()?);
            // A name that is a file's, from the releases of the app.
            let plain = !name.contains(['/', '\\']) && !name.starts_with('.');
            (name.ends_with(&suffix) && plain && url.starts_with(FILES)).then(|| ReleaseFile {
                name: name.to_string(),
                url: url.to_string(),
                size: asset["size"].as_u64().unwrap_or(0),
                kind: build.kind,
            })
        })
    });
    let notes = answer["body"].as_str().unwrap_or("").replace("\r\n", "\n");
    Ok(Some(Release { version: tag.trim_start_matches(['v', 'V']).to_string(), notes, file }))
}

/// Where a tool of the system is, where the system has a fixed place for
/// it. Windows looks for a program started by its bare name in the folder
/// of the app first, so a file named `curl.exe` beside a copy of the app
/// (the program that runs as it is, in a Downloads folder) would be run in
/// the tool's place, at every start.
fn tool(name: &str) -> PathBuf {
    if cfg!(target_os = "windows") {
        let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        // Explorer is the one that is not among the system's tools.
        let folder = if name == "explorer" { windows } else { windows.join("System32") };
        folder.join(format!("{name}.exe"))
    } else if cfg!(target_os = "macos") && matches!(name, "curl" | "open") {
        Path::new("/usr/bin").join(name)
    } else {
        // Elsewhere a bare name is looked for along the PATH alone.
        PathBuf::from(name)
    }
}

/// A command of a tool of the system that shows no console window of its own.
fn quiet(program: &str) -> Command {
    let mut command = Command::new(tool(program));
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW
        command.creation_flags(0x0800_0000);
    }
    command
}

/// What a failed tool said, or that it failed.
fn said(tool: &str, stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let line = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
    if line.is_empty() {
        format!("{tool} failed")
    } else {
        line
    }
}

/// The text at `url`.
fn fetch(url: &str) -> Result<String, String> {
    let curl = quiet("curl")
        .args(["--silent", "--show-error", "--fail", "--location", "--max-time", "20"])
        .args(["--header", "Accept: application/vnd.github+json", url])
        .output();
    let output = match curl {
        Ok(output) if output.status.success() => output,
        Ok(output) => return Err(said("curl", &output.stderr)),
        // No curl: wget, where there is one.
        Err(_) => match quiet("wget").args(["--quiet", "--timeout=20", "--output-document=-", url]).output() {
            Ok(output) if output.status.success() => output,
            Ok(output) => return Err(said("wget", &output.stderr)),
            Err(_) => return Err("neither curl nor wget is installed".into()),
        },
    };
    String::from_utf8(output.stdout).map_err(|_| "the answer is not text".into())
}

/// A check for a newer release, made beside the window.
pub struct Check(mpsc::Receiver<Result<Option<Release>, String>>);

impl Check {
    /// Asks; the window is drawn again when the answer is there.
    pub fn start(ctx: egui::Context) -> Self {
        let (answer, check) = mpsc::channel();
        std::thread::spawn(move || {
            let found = fetch(LATEST).and_then(|json| newer_release(&json, spline_fitter::VERSION, Build::this()));
            let _ = answer.send(found);
            ctx.request_repaint();
        });
        Check(check)
    }

    /// A check that has its answer already.
    #[cfg(test)]
    pub fn answered(found: Result<Option<Release>, String>) -> Self {
        let (answer, check) = mpsc::channel();
        let _ = answer.send(found);
        Check(check)
    }

    /// The answer, once it is there.
    fn poll(&self) -> Option<Result<Option<Release>, String>> {
        match self.0.try_recv() {
            Ok(found) => Some(found),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("the check ended early".into())),
        }
    }
}

/// A file of a release being downloaded: into the Downloads folder, under
/// another name until it is whole.
pub struct Download {
    tool: Child,
    file: ReleaseFile,
    part: PathBuf,
    path: PathBuf,
}

impl Download {
    pub fn start(file: &ReleaseFile) -> Result<Self, String> {
        let folder = dirs::download_dir().or_else(dirs::home_dir).ok_or("there is no folder to download to")?;
        Self::into(file, &folder)
    }

    /// Downloads `file` into `folder`.
    pub fn into(file: &ReleaseFile, folder: &Path) -> Result<Self, String> {
        let path = folder.join(&file.name);
        let part = folder.join(format!("{}.part", file.name));
        let _ = std::fs::remove_file(&part);
        let piped = |command: &mut Command| command.stdout(Stdio::null()).stderr(Stdio::piped()).spawn();
        let curl = piped(quiet("curl").args(["--silent", "--show-error", "--fail", "--location", "--output"]).arg(&part).arg(&file.url));
        let tool = match curl {
            Ok(tool) => tool,
            Err(_) => piped(quiet("wget").arg("--quiet").arg("--output-document").arg(&part).arg(&file.url))
                .map_err(|_| "neither curl nor wget is installed".to_string())?,
        };
        Ok(Download { tool, file: file.clone(), part, path })
    }

    /// The file's name.
    pub fn name(&self) -> &str {
        &self.file.name
    }

    /// The share of the file that is there, 0 to 1.
    pub fn progress(&self) -> f32 {
        let there = std::fs::metadata(&self.part).map_or(0, |m| m.len());
        if self.file.size == 0 {
            0.0
        } else {
            (there as f64 / self.file.size as f64).min(1.0) as f32
        }
    }

    /// Nothing while it runs; then the file, whole, or what went wrong.
    pub fn poll(&mut self) -> Option<Result<PathBuf, String>> {
        let status = match self.tool.try_wait() {
            Ok(None) => return None,
            Ok(Some(status)) => status,
            Err(e) => return Some(Err(e.to_string())),
        };
        if !status.success() {
            let mut said_so = Vec::new();
            if let Some(mut stderr) = self.tool.stderr.take() {
                let _ = std::io::Read::read_to_end(&mut stderr, &mut said_so);
            }
            return Some(Err(said("the download", &said_so)));
        }
        let there = std::fs::metadata(&self.part).map_or(0, |m| m.len());
        if there == 0 || (self.file.size > 0 && there != self.file.size) {
            return Some(Err(format!("{} of {} bytes arrived", there, self.file.size)));
        }
        let _ = std::fs::remove_file(&self.path);
        Some(std::fs::rename(&self.part, &self.path).map(|()| self.path.clone()).map_err(|e| e.to_string()))
    }
}

impl Drop for Download {
    /// Given up: the tool is stopped and what arrived is removed.
    fn drop(&mut self) {
        let _ = self.tool.kill();
        let _ = self.tool.wait();
        let _ = std::fs::remove_file(&self.part);
    }
}

/// Runs a downloaded installer, opens a disk image or a package, and shows
/// a program that runs as it is in its folder.
fn open(path: &Path, kind: Kind) -> Result<(), String> {
    let started = match kind {
        Kind::Msi => quiet("msiexec").arg("/i").arg(path).spawn(),
        Kind::Dmg => quiet("open").arg(path).spawn(),
        Kind::Deb => quiet("xdg-open").arg(path).spawn(),
        Kind::Exe => quiet("explorer").arg("/select,").arg(path).spawn(),
        Kind::AppImage => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
            }
            quiet("xdg-open").arg(path.parent().unwrap_or(Path::new("."))).spawn()
        }
    };
    started.map(|_| ()).map_err(|e| e.to_string())
}

/// Opens the page of the latest release in the browser.
fn open_page() -> Result<(), String> {
    let started = if cfg!(target_os = "windows") {
        quiet("explorer").arg(PAGE).spawn()
    } else if cfg!(target_os = "macos") {
        quiet("open").arg(PAGE).spawn()
    } else {
        quiet("xdg-open").arg(PAGE).spawn()
    };
    started.map(|_| ()).map_err(|e| e.to_string())
}

/// What the window knows of updates.
#[derive(Default)]
pub struct Updates {
    /// The check that runs.
    pub(crate) check: Option<Check>,
    /// The user asked for that check: its answer is said, whatever it is.
    pub(crate) asked: bool,
    /// The release that is newer than the app: the menu bar offers it.
    pub latest: Option<Release>,
    /// Check when the app starts.
    pub on_start: bool,
    /// The box under the version in the menu bar is open: it says the
    /// answer of a check that was asked for, where it was asked.
    pub(crate) shown: bool,
    /// The answer of the last check that was asked for: the newer
    /// release's version, none, or why the check failed.
    pub(crate) said: Option<Result<Option<String>, String>>,
}

/// The window of a newer release: what changed, and its download.
pub struct UpdateDialog {
    pub release: Release,
    pub download: Option<Download>,
    /// Why the download did not end with the file.
    pub failed: Option<String>,
}

impl App {
    /// The setting of the last session, and the check when the app starts.
    pub fn start_updates(&mut self, ctx: &egui::Context) {
        self.updates.on_start = self.store.bool("updates/on_start", true);
        // Not under test: a test asks nothing of the network.
        if self.updates.on_start && !cfg!(test) {
            self.updates.check = Some(Check::start(ctx.clone()));
        }
    }

    /// Help > Check for updates, and a click on the version in the menu
    /// bar: the answer is said, whatever it is, in the box under the
    /// version (not in the status line, at the other end of the window
    /// from where it was asked).
    pub fn check_for_updates(&mut self, ctx: &egui::Context) {
        self.updates.asked = true;
        self.updates.said = None;
        self.updates.shown = true;
        // Not under test: a test asks nothing of the network.
        if self.updates.check.is_none() && !cfg!(test) {
            self.updates.check = Some(Check::start(ctx.clone()));
        }
        ctx.request_repaint();
    }

    /// Help > Check when the app starts.
    pub fn set_update_check(&mut self, on: bool) {
        self.updates.on_start = on;
        self.store.set_bool("updates/on_start", on);
    }

    /// Takes the answer of a check when it is there.
    pub fn tick_updates(&mut self) {
        let Some(found) = self.updates.check.as_ref().and_then(Check::poll) else { return };
        self.updates.check = None;
        let asked = std::mem::take(&mut self.updates.asked);
        if asked {
            self.updates.said = Some(found.as_ref().map(|release| release.as_ref().map(|r| r.version.clone())).map_err(String::clone));
        }
        match found {
            Ok(Some(release)) => {
                self.updates.latest = Some(release);
                if asked {
                    // Its window says the rest.
                    self.updates.shown = false;
                    self.open_update();
                }
            }
            // Nothing newer, or no answer: the box says it when it was
            // asked for; a check nobody asked for says nothing.
            Ok(None) | Err(_) => {}
        }
    }

    /// What the box under the version says of the check that was asked
    /// for, and whether that is a failure.
    pub fn update_answer(&self) -> (String, bool) {
        match &self.updates.said {
            _ if self.updates.asked => ("Checking for updates...".into(), false),
            Some(Ok(Some(version))) => (format!("{version} is available."), false),
            Some(Ok(None)) => ("This is the latest release.".into(), false),
            Some(Err(e)) => (format!("Could not check for updates: {e}"), true),
            None => (String::new(), false),
        }
    }

    /// Opens the window of the newer release.
    pub fn open_update(&mut self) {
        if let (Some(release), true) = (self.updates.latest.clone(), self.dialog.is_none()) {
            self.dialog = Some(Dialog::Update(UpdateDialog { release, download: None, failed: None }));
        }
    }

    /// The window's button: downloads the release's file, or opens its page
    /// where it has none for this copy. False when the window is done.
    pub fn start_update(&mut self, update: &mut UpdateDialog) -> bool {
        update.failed = None;
        match &update.release.file {
            Some(file) => match Download::start(file) {
                Ok(download) => update.download = Some(download),
                Err(e) => update.failed = Some(format!("The download did not start: {e}.")),
            },
            None => match open_page() {
                Ok(()) => {
                    self.set_status("Opened the release's page in the browser");
                    return false;
                }
                Err(e) => update.failed = Some(format!("The release's page did not open: {e}.")),
            },
        }
        true
    }

    /// The file is there: an installer runs and the app closes for it, a
    /// disk image or a package opens, a program is shown in its folder.
    pub fn finish_update(&mut self, ctx: &egui::Context, release: &Release, path: &Path) {
        let Some(kind) = release.file.as_ref().map(|f| f.kind) else { return };
        let shown = path.display();
        match (open(path, kind), kind) {
            (Err(e), _) => self.fail(format!("Downloaded {shown}, which did not open: {e}")),
            (Ok(()), Kind::Msi) => {
                self.set_status(format!("Installing {} {}: the app closes for it", spline_fitter::APP_NAME, release.version));
                // As the window's close button: unsaved runs are asked about.
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            (Ok(()), Kind::Dmg | Kind::Deb) => self.set_status(format!("Opened {shown}")),
            (Ok(()), Kind::Exe | Kind::AppImage) => self.set_status(format!("Downloaded: {shown}")),
        }
    }
}

/// A part of the notes of a release.
#[derive(Debug, Clone, PartialEq)]
enum Block {
    Heading(String),
    Bullet(String),
    Text(String),
    /// Rows of cells, the first the head.
    Table(Vec<Vec<String>>),
}

/// The notes of a release as blocks: headings (`#`), list items (`-`, `*`),
/// tables (`|`) and paragraphs, whose lines are joined.
fn blocks(notes: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    // Whether the next plain line goes on with the block before it.
    let mut open = false;
    for line in notes.lines() {
        let line = line.trim();
        if line.is_empty() {
            open = false;
        } else if let Some(heading) = line.strip_prefix('#') {
            blocks.push(Block::Heading(heading.trim_start_matches('#').trim().to_string()));
            open = false;
        } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            blocks.push(Block::Bullet(item.trim().to_string()));
            open = true;
        } else if line.starts_with('|') {
            let cells: Vec<String> = line.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
            // The rule under the head is no row.
            let rule = cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')));
            match blocks.last_mut() {
                Some(Block::Table(rows)) if open => {
                    if !rule {
                        rows.push(cells);
                    }
                }
                _ => blocks.push(Block::Table(vec![cells])),
            }
            open = true;
        } else {
            match blocks.last_mut() {
                Some(Block::Text(text) | Block::Bullet(text)) if open => {
                    text.push(' ');
                    text.push_str(line);
                }
                _ => blocks.push(Block::Text(line.to_string())),
            }
            open = true;
        }
    }
    blocks
}

/// How a run of a line's text is set.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Run {
    Plain,
    Strong,
    Code,
}

/// A line of the notes as runs: `**strong**`, `` `code` `` and the text of
/// a `[link](address)`.
fn runs(line: &str) -> Vec<(String, Run)> {
    let mut runs: Vec<(String, Run)> = Vec::new();
    let mut push = |text: &str, run: Run| {
        if !text.is_empty() {
            match runs.last_mut() {
                Some((last, r)) if *r == run => last.push_str(text),
                _ => runs.push((text.to_string(), run)),
            }
        }
    };
    let mut rest = line;
    while !rest.is_empty() {
        let marks = [("**", "**", Run::Strong), ("`", "`", Run::Code), ("[", "](", Run::Plain)];
        let next = marks.iter().filter_map(|m| rest.find(m.0).map(|at| (at, m))).min_by_key(|(at, _)| *at);
        let Some((at, &(opening, closing, run))) = next else {
            push(rest, Run::Plain);
            break;
        };
        let inside = &rest[at + opening.len()..];
        match inside.find(closing) {
            // A link: its text, and its address left out.
            Some(end) if opening == "[" => match inside[end + closing.len()..].find(')') {
                Some(address) => {
                    push(&rest[..at], Run::Plain);
                    push(&inside[..end], Run::Plain);
                    rest = &inside[end + closing.len() + address + 1..];
                }
                None => {
                    push(&rest[..at + opening.len()], Run::Plain);
                    rest = inside;
                }
            },
            Some(end) => {
                push(&rest[..at], Run::Plain);
                push(&inside[..end], run);
                rest = &inside[end + closing.len()..];
            }
            // A mark without its end is text.
            None => {
                push(&rest[..at + opening.len()], Run::Plain);
                rest = inside;
            }
        }
    }
    runs
}

/// A line of the notes laid out: strong runs semibold, code monospaced.
fn laid_out(line: &str, color: egui::Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for (text, run) in runs(line) {
        let font = match run {
            Run::Plain => egui::FontId::proportional(typeface::BASE),
            Run::Strong => crate::fonts::semibold_id(typeface::BASE),
            Run::Code => egui::FontId::monospace(typeface::BASE),
        };
        job.append(&text, 0.0, egui::TextFormat { font_id: font, color, ..Default::default() });
    }
    job
}

/// The notes of a release, as a document.
pub fn notes_ui(ui: &mut Ui, p: &Palette, notes: &str) {
    let wrapped = |ui: &mut Ui, line: &str, color: egui::Color32| ui.add(egui::Label::new(laid_out(line, color)).wrap());
    for (i, block) in blocks(notes).into_iter().enumerate() {
        match block {
            Block::Heading(text) => {
                if i > 0 {
                    ui.add_space(size::GROUP);
                }
                widgets::caption(ui, p, &text);
            }
            Block::Text(text) => {
                wrapped(ui, &text, p.text);
            }
            Block::Bullet(text) => {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let line = ui.text_style_height(&egui::TextStyle::Body);
                    let (mark, _) = ui.allocate_exact_size(egui::vec2(size::PAD_LARGE, line), egui::Sense::hover());
                    ui.painter().circle_filled(mark.center(), 1.5, p.text_3);
                    wrapped(ui, &text, p.text);
                });
            }
            Block::Table(rows) => {
                let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
                let color = |row: usize| if row == 0 { p.text_3 } else { p.text };
                // Every column as wide as its widest cell; the last takes
                // the room the others leave, wrapped.
                let widths: Vec<f32> = (0..columns.saturating_sub(1))
                    .map(|c| {
                        let cells = rows.iter().enumerate().filter_map(|(r, row)| row.get(c).map(|cell| laid_out(cell, color(r))));
                        cells.map(|job| ui.painter().layout_job(job).size().x).fold(0.0, f32::max)
                    })
                    .collect();
                for (r, row) in rows.iter().enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = size::PAD_LARGE;
                        for c in 0..columns {
                            let cell = row.get(c).map_or("", String::as_str);
                            match widths.get(c) {
                                Some(&width) => {
                                    let line = ui.text_style_height(&egui::TextStyle::Body);
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, line), egui::Sense::hover());
                                    let layout = egui::Layout::left_to_right(egui::Align::Center);
                                    let mut at = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
                                    at.add(egui::Label::new(laid_out(cell, color(r))).extend());
                                }
                                None => {
                                    wrapped(ui, cell, color(r));
                                }
                            }
                        }
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: Build = Build { kind: Kind::Msi, system: "windows", arch: "x64" };

    /// What GitHub answers for a release, with two of its files.
    fn answer(tag: &str) -> String {
        let file = |name: &str, size: u64| {
            serde_json::json!({ "name": name, "size": size, "browser_download_url": format!("{FILES}{tag}/{name}") })
        };
        serde_json::json!({
            "tag_name": tag,
            "draft": false,
            "prerelease": false,
            "body": "Line one.\r\n\r\n## Changes\r\n- **Corners** are joined.",
            "assets": [
                file("airfoil-spline-fitter-9.9.9-windows-x64.exe", 12),
                file("airfoil-spline-fitter-9.9.9-windows-x64.msi", 34),
                file("airfoil-spline-fitter-9.9.9-linux-x86_64.AppImage", 56),
                file("SHA256SUMS.txt", 7),
            ],
        })
        .to_string()
    }

    #[test]
    fn a_later_version_is_newer() {
        for (latest, current, is) in [
            ("v0.2.0", "0.1.0", true),
            ("v0.2.0", "0.2.0", false),
            ("v0.1.9", "0.2.0", false),
            ("0.10.0", "0.9.3", true),
            ("v1.0", "0.9.9", true),
            ("v1.0", "1.0.0", false),
            ("v1.0.1", "1.0", true),
            ("v2.1.0-rc.1", "2.0.9", true),
            ("nonsense", "0.1.0", false),
        ] {
            assert_eq!(newer(latest, current), is, "{latest} after {current}");
        }
    }

    /// A newer release comes with its notes and the file of this copy of
    /// the app; the same or an older one, a draft or a pre-release is none.
    #[test]
    fn the_answer_names_the_release_and_its_file() {
        let release = newer_release(&answer("v9.9.9"), "0.2.0", Some(WINDOWS)).unwrap().expect("newer");
        assert_eq!(release.version, "9.9.9");
        assert_eq!(release.notes, "Line one.\n\n## Changes\n- **Corners** are joined.");
        let file = release.file.expect("a file for Windows x64, installed");
        assert_eq!((file.name.as_str(), file.size, file.kind), ("airfoil-spline-fitter-9.9.9-windows-x64.msi", 34, Kind::Msi));
        assert_eq!(file.url, format!("{FILES}v9.9.9/airfoil-spline-fitter-9.9.9-windows-x64.msi"));
        // Each copy its own file; none where the release has none for it.
        let of = |build: Build| newer_release(&answer("v9.9.9"), "0.2.0", Some(build)).unwrap().unwrap().file.map(|f| f.name);
        assert_eq!(of(Build { kind: Kind::Exe, ..WINDOWS }).as_deref(), Some("airfoil-spline-fitter-9.9.9-windows-x64.exe"));
        let linux = Build { kind: Kind::AppImage, system: "linux", arch: "x86_64" };
        assert_eq!(of(linux).as_deref(), Some("airfoil-spline-fitter-9.9.9-linux-x86_64.AppImage"));
        assert_eq!(of(Build { kind: Kind::Deb, ..linux }), None);
        assert_eq!(of(Build { kind: Kind::Dmg, system: "macos", arch: "universal" }), None);
        assert_eq!(newer_release(&answer("v9.9.9"), "0.2.0", None).unwrap().unwrap().file, None);

        assert_eq!(newer_release(&answer("v0.2.0"), "0.2.0", Some(WINDOWS)), Ok(None));
        assert_eq!(newer_release(&answer("v0.1.0"), "0.2.0", Some(WINDOWS)), Ok(None));
        let marked = |key: &str| answer("v9.9.9").replacen(&format!("\"{key}\":false"), &format!("\"{key}\":true"), 1);
        assert_eq!(newer_release(&marked("draft"), "0.2.0", Some(WINDOWS)), Ok(None));
        assert_eq!(newer_release(&marked("prerelease"), "0.2.0", Some(WINDOWS)), Ok(None));
        // What is no release says what GitHub said.
        assert_eq!(newer_release(r#"{"message":"Not Found"}"#, "0.2.0", Some(WINDOWS)), Err("Not Found".into()));
        assert!(newer_release("<html>", "0.2.0", Some(WINDOWS)).unwrap_err().starts_with("the answer is not a release"));
    }

    /// A file is only taken from the releases of the app, under a plain name.
    #[test]
    fn a_file_from_elsewhere_is_not_taken() {
        let elsewhere = answer("v9.9.9").replace(FILES, "https://example.com/releases/download/");
        assert_eq!(newer_release(&elsewhere, "0.2.0", Some(WINDOWS)).unwrap().unwrap().file, None);
        let path = answer("v9.9.9").replace("\"name\":\"airfoil", "\"name\":\"../airfoil");
        assert_eq!(newer_release(&path, "0.2.0", Some(WINDOWS)).unwrap().unwrap().file, None);
    }

    #[test]
    fn the_installed_folder_is_read_from_the_registry() {
        let printed = "\r\nHKEY_LOCAL_MACHINE\\Software\\AirfoilSplineFitter\r\n    InstallDir    REG_SZ    C:\\Program Files\\Airfoil Spline Fitter\\\r\n\r\n";
        let folder = recorded_folder(printed).unwrap();
        assert_eq!(folder, "C:\\Program Files\\Airfoil Spline Fitter\\");
        assert!(same_folder(&folder, "c:/program files/Airfoil Spline Fitter"));
        assert!(same_folder(&folder, r"\\?\C:\Program Files\Airfoil Spline Fitter"));
        assert!(!same_folder(&folder, r"C:\Users\someone\Downloads"));
        assert_eq!(recorded_folder("ERROR: The system was unable to find the specified registry key or value."), None);
    }

    /// The tools are started from the system's own folders, not by a name
    /// the folder of the app could answer to.
    #[test]
    fn tools_are_the_system_s() {
        for name in ["curl", "reg", "msiexec", "explorer", "open"] {
            let path = tool(name);
            if cfg!(target_os = "windows") {
                assert!(path.is_absolute(), "{path:?}");
                assert_eq!(path.file_name().unwrap().to_string_lossy(), format!("{name}.exe"));
                // What this system has of them is where they are looked for.
                assert!(name == "open" || path.is_file(), "{path:?}");
            } else if cfg!(target_os = "macos") && matches!(name, "curl" | "open") {
                assert!(path.is_file(), "{path:?}");
            } else {
                assert_eq!(path, Path::new(name));
            }
        }
    }

    #[test]
    fn notes_are_read_as_blocks() {
        let notes = "First line\nof a paragraph.\n\n## Which file\n\n| Computer | File |\n| --- | --- |\n| Windows | `x64.msi` |\n\n- **One**: a\n  second line.\n- Two\n\nLast.";
        assert_eq!(
            blocks(notes),
            vec![
                Block::Text("First line of a paragraph.".into()),
                Block::Heading("Which file".into()),
                Block::Table(vec![vec!["Computer".into(), "File".into()], vec!["Windows".into(), "`x64.msi`".into()]]),
                Block::Bullet("**One**: a second line.".into()),
                Block::Bullet("Two".into()),
                Block::Text("Last.".into()),
            ]
        );
    }

    #[test]
    fn a_line_is_read_as_runs() {
        let plain = |t: &str| (t.to_string(), Run::Plain);
        assert_eq!(
            runs("**Corners** are `G0`, see [the README](https://example.com/readme) now."),
            vec![("Corners".to_string(), Run::Strong), plain(" are "), ("G0".to_string(), Run::Code), plain(", see the README now.")]
        );
        assert_eq!(runs("A * b ** c ` d [e"), vec![plain("A * b ** c ` d [e")]);
        assert_eq!(runs(""), vec![]);
    }

    /// A download arrives under another name and has the file's name when it
    /// is whole; given up, nothing of it is left.
    #[test]
    fn a_download_is_whole_or_not_there() {
        if quiet("curl").arg("--version").output().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.bin");
        std::fs::write(&source, vec![7u8; 4096]).unwrap();
        let url = format!("file:///{}", source.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
        let target = dir.path().join("to");
        std::fs::create_dir(&target).unwrap();
        let file = |size: u64| ReleaseFile { name: "app-9.9.9.msi".into(), url: url.clone(), size, kind: Kind::Msi };
        let wait = |download: &mut Download| loop {
            if let Some(ended) = download.poll() {
                return ended;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };

        let mut download = Download::into(&file(4096), &target).unwrap();
        let path = wait(&mut download).unwrap();
        assert_eq!(path, target.join("app-9.9.9.msi"));
        assert_eq!(std::fs::read(&path).unwrap().len(), 4096);
        drop(download);
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 1, "the part is the file now");

        // Not the size the release says: no file.
        std::fs::remove_file(&path).unwrap();
        let mut short = Download::into(&file(5000), &target).unwrap();
        assert_eq!(wait(&mut short).unwrap_err(), "4096 of 5000 bytes arrived");
        drop(short);
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);

        // A file that is not there: what the tool said.
        let missing = ReleaseFile { url: format!("{url}.missing"), ..file(4096) };
        let mut failing = Download::into(&missing, &target).unwrap();
        assert!(wait(&mut failing).is_err());
        drop(failing);
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
    }

    /// Asks GitHub itself: run by hand (`cargo test -- --ignored the_real`).
    #[test]
    #[ignore = "asks the network"]
    fn the_real_releases_answer() {
        let json = fetch(LATEST).expect("GitHub answers");
        let release = newer_release(&json, "0.0.1", Build::this()).unwrap().expect("a release after 0.0.1");
        println!("latest {}: {} characters of notes, file {:?}", release.version, release.notes.len(), release.file);
        assert!(newer(&release.version, "0.0.1"));
        assert!(!blocks(&release.notes).is_empty());
        assert_eq!(newer_release(&json, &release.version, Build::this()), Ok(None));
    }

    /// Downloads the latest release's file for this copy from GitHub itself,
    /// into a folder that is removed: run by hand.
    #[test]
    #[ignore = "asks the network"]
    fn the_real_file_downloads() {
        let json = fetch(LATEST).expect("GitHub answers");
        let file = newer_release(&json, "0.0.1", Build::this()).unwrap().and_then(|r| r.file).expect("a file for this copy");
        let dir = tempfile::tempdir().unwrap();
        let started = std::time::Instant::now();
        let mut download = Download::into(&file, dir.path()).unwrap();
        let mut shares = vec![];
        let path = loop {
            if let Some(ended) = download.poll() {
                break ended.expect("the download ends with the file");
            }
            shares.push(download.progress());
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        println!("{} bytes in {:.1} s, {} looks at its progress", file.size, started.elapsed().as_secs_f64(), shares.len());
        assert_eq!(std::fs::metadata(&path).unwrap().len(), file.size);
        assert!(shares.windows(2).all(|w| w[0] <= w[1]));
    }
}
