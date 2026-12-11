//! Project files (`.splineairfoil`, and `.asfproj` of the versions up to
//! 0.2.1): airfoils and the fit runs made on them.
//!
//! The application keeps a project as [`ProjectFile`] has it: flat lists of
//! airfoils, runs and searches, each run and search with the cut it was
//! fitted on. It reads and writes files of format 3 ([`v3`]). Files of
//! formats 1 and 2, which the Python application and release 0.2 wrote,
//! are read by the reader of release 0.2 (`legacy`) and brought into the
//! project by [`import`]; [`wire`] carries a fit to the browser version's
//! worker and back, in the JSON of format 2. This module writes a file
//! safely ([`FileSink`]).

use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
use crate::{Error, Result};

pub mod import;
mod legacy;
mod model;
pub mod v3;
pub mod wire;

pub use model::{AirfoilKey, LoadedProject, ProjectAirfoil, ProjectFile, Run, Search, SearchOutcomeStored};

/// The extension a project is saved with: `library.splineairfoil`.
pub const EXTENSION: &str = "splineairfoil";

/// The extension of the projects that versions up to 0.2.1 saved (as
/// Airfoil Spline Fitter), which still open: their content is the same.
pub const OLD_EXTENSION: &str = "asfproj";

/// The extensions a project file opens by, the one it is saved with first.
pub const EXTENSIONS: [&str; 2] = [EXTENSION, OLD_EXTENSION];

/// Whether the file at `path` is a project by its extension, in any case
/// (`.splineairfoil`, `.asfproj`). A project chosen as one (File > Open
/// project) opens whatever its name; this is how the app tells projects
/// from airfoils among files dropped, pasted or opened together.
pub fn is_project_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The name a project is saved under, of a file name without its
/// extension: `library` -> `library.splineairfoil`.
pub fn project_file_name(stem: &str) -> String {
    format!("{stem}.{EXTENSION}")
}

/// Local time with its UTC offset, always to the microsecond:
/// `2026-12-07T10:13:02.114502+01:00`. The offset makes dates of different
/// time zones (and either side of a clock change) comparable; dates read
/// from older projects have none.
pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string()
}

/// The instant a date of a project names, in microseconds since 1970, so
/// that dates sort by when they were taken, not by their text: a date with
/// its UTC offset ([`now_iso`]) names one. A date of an older project has
/// none; it was local time where it was written, and is read as local time
/// here (of an hour a clock change repeats, the first). None for a text
/// that is no date.
pub fn date_instant(date: &str) -> Option<i64> {
    use chrono::{Local, NaiveDateTime, Offset, TimeZone};
    if let Ok(instant) = chrono::DateTime::parse_from_rfc3339(date) {
        return Some(instant.timestamp_micros());
    }
    let naive = NaiveDateTime::parse_from_str(date, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    match Local.from_local_datetime(&naive).earliest() {
        Some(local) => Some(local.timestamp_micros()),
        // An hour a clock change skips, which no clock showed: at the
        // offset of the time it names.
        None => {
            let offset = Local.offset_from_utc_datetime(&naive).fix().local_minus_utc();
            Some(naive.and_utc().timestamp_micros() - i64::from(offset) * 1_000_000)
        }
    }
}

fn platform() -> String {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "Darwin",
        "linux" => "Linux",
        _ if cfg!(target_arch = "wasm32") => "Web",
        other => other,
    }
    .to_string()
}

// ---------------------------------------------------------------------------
// Files

/// Says why `path` cannot be written over, when it is read-only.
#[cfg(not(target_arch = "wasm32"))]
pub fn check_writable(path: &Path) -> Result<()> {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.permissions().readonly() {
            crate::bail!("{} is read-only.", path.display());
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn io_error(e: std::io::Error) -> Error {
    Error::new(e.to_string())
}

/// A file being saved, a chunk at a time, so that the whole text of a
/// large project is never held in memory. The chunks go to a temporary
/// file beside the target (`.<name>.XXXXXX.tmp`, of a long name its start),
/// which replaces the target only when [`Self::commit`] is called: until
/// then the target is as it was, or is not there. Dropping the sink without committing it (Cancel,
/// a failure) removes the temporary file.
#[cfg(not(target_arch = "wasm32"))]
pub struct FileSink {
    temp: tempfile::NamedTempFile,
    path: std::path::PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileSink {
    /// Begins saving to `path`. A read-only target is refused here, before
    /// anything is written, as is a folder where no file can be made.
    pub fn create(path: &Path) -> Result<Self> {
        check_writable(path)?;
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let temp = tempfile::Builder::new().prefix(&temp_prefix(path)).suffix(".tmp").tempfile_in(dir).map_err(io_error)?;
        Ok(FileSink { temp, path: path.to_path_buf() })
    }

    /// Puts the written file in the target's place in one step, on disk
    /// first and with the target's permissions, so that a crash leaves
    /// either the old file or the new one whole. A failure leaves the
    /// target as it was and removes the temporary file.
    pub fn commit(self) -> Result<()> {
        let FileSink { temp, path } = self;
        temp.as_file().sync_all().map_err(io_error)?;
        if let Ok(meta) = std::fs::metadata(&path) {
            temp.as_file().set_permissions(meta.permissions()).map_err(io_error)?;
        }
        temp.persist(&path).map_err(|e| io_error(e.error))?;
        Ok(())
    }
}

/// The start of the temporary file's name: a dot and the target's name,
/// so that a file left by a crash says what it was for. Of a long name only
/// the first 64 bytes are taken: the temporary name then stays well inside
/// the 255 a file system allows, however long the target's name is.
#[cfg(not(target_arch = "wasm32"))]
fn temp_prefix(path: &Path) -> String {
    const NAME_BYTES: usize = 64;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut end = name.len().min(NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!(".{}.", &name[..end])
}

/// The writer hands its bytes over in chunks of about a megabyte, so they
/// go to the file as they come, without a buffer of their own.
#[cfg(not(target_arch = "wasm32"))]
impl v3::Sink for FileSink {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        use std::io::Write;
        self.temp.as_file_mut().write_all(bytes).map_err(io_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Projects are told by either extension, in any case; a spline file or
    /// an airfoil is no project, nor is a name that only ends in the word.
    #[test]
    fn projects_have_either_extension() {
        for name in ["library.splineairfoil", "library.asfproj", "C:/data/Library.SplineAirfoil", "old.ASFPROJ", "a.b.splineairfoil"] {
            assert!(is_project_file(Path::new(name)), "{name}");
        }
        for name in ["library.dat", "a.deg5.spline.dat", "splineairfoil", "library_splineairfoil", "library.asfproj.bak", "library"] {
            assert!(!is_project_file(Path::new(name)), "{name}");
        }
        assert_eq!(project_file_name("library"), "library.splineairfoil");
        assert!(is_project_file(Path::new(&project_file_name("e387"))));
    }

    /// A project saved under the new extension opens again as it was, and
    /// a file saved before under the old one (the format 3 fixture) opens
    /// from its file the same way: the extension is only the name.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_project_saved_as_splineairfoil_and_an_asfproj_both_open() {
        let read = |path: &Path| match v3::open(std::fs::read(path).unwrap()).unwrap() {
            v3::Opened::Format3(reader) => reader.finish().unwrap().project,
            v3::Opened::Older(_) => panic!("not of format 3"),
        };
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("golden.asfproj");
        std::fs::write(&old, include_bytes!("../../tests/fixtures/format3.asfproj")).unwrap();
        let opened = read(&old);
        let new = dir.path().join(project_file_name("golden"));
        let mut writer = v3::ProjectWriter::unstamped(&opened, FileSink::create(&new).unwrap());
        while writer.advance() {}
        writer.finish().unwrap().commit().unwrap();
        assert!(is_project_file(&old) && is_project_file(&new));
        assert_eq!(std::fs::read(&new).unwrap(), std::fs::read(&old).unwrap(), "the same content under the new name");
        assert_eq!(read(&new), opened);
    }

    /// A date of now is local time with its UTC offset and six fraction
    /// digits (also on a whole second), and names the instant it was taken.
    #[test]
    fn now_iso_has_an_offset() {
        let before = chrono::Utc::now();
        let date = now_iso();
        let after = chrono::Utc::now();
        let form = regex::Regex::new(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{6}[+-]\d\d:\d\d$").unwrap();
        assert!(form.is_match(&date), "{date}");
        let instant = chrono::DateTime::parse_from_rfc3339(&date).unwrap();
        // To the microsecond: the clocks read after it are not before it.
        let micros = |t: chrono::DateTime<chrono::Utc>| t.timestamp_micros();
        assert!((micros(before)..=micros(after)).contains(&instant.timestamp_micros()), "{date}");
        assert_eq!(instant.offset().local_minus_utc(), chrono::Local::now().offset().local_minus_utc(), "{date}");
    }

    /// Dates with their offsets name the instants they were taken at, also
    /// either side of a clock change, where the text says otherwise; a date
    /// of an older project, without an offset, is local time.
    #[test]
    fn dates_name_their_instants() {
        use chrono::TimeZone;
        // Half past two in summer time, then ten past two in winter time,
        // forty minutes later.
        let summer = date_instant("2026-10-25T02:30:00.000000+02:00").unwrap();
        let winter = date_instant("2026-10-25T02:10:00.000000+01:00").unwrap();
        assert_eq!(winter - summer, 40 * 60 * 1_000_000);
        let noon = chrono::Local.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).unwrap().timestamp_micros();
        assert_eq!(date_instant("2026-07-01T12:00:00.204118"), Some(noon + 204_118));
        assert_eq!(date_instant("2026-07-01T12:00:00"), Some(noon));
        let now = now_iso();
        assert_eq!(date_instant(&now), Some(chrono::DateTime::parse_from_rfc3339(&now).unwrap().timestamp_micros()));
        assert_eq!(date_instant(""), None);
        assert_eq!(date_instant("yesterday"), None);
    }
}
