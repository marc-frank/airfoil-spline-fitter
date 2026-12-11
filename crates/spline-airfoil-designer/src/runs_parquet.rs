//! The table of runs as a Parquet file: a row a run, a column a column of
//! the run explorer's log ([`crate::runs_table`]), with real types, for
//! pandas, polars and the like. The project file is a nested document and
//! stays JSON; the runs table is a data frame. Desktop and the Python
//! module only: the browser version leaves it out.
//!
//! Every column of the table is written, in the order given (the log's, its
//! hidden columns among them), named as the log names it. A count is a
//! 64-bit integer, the run's number an unsigned 32-bit one, a setting or a
//! measure a 64-bit float bit for bit as the run keeps it (no rounding to
//! text), a text UTF-8, yes or no a boolean, the date a timestamp in
//! microseconds (UTC), the control points of each section a list of
//! integers. The worst point is two columns: its x/c along the chord
//! (`Worst point`) and its side (`Worst point side`: `upper`, `lower` or
//! `nose`). A setting the run did not use, and a measure not measured, is
//! null.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use parquet::basic::{Compression, LogicalType, Repetition, TimeUnit, Type as Physical, ZstdLevel};
use parquet::data_type::{BoolType, ByteArray, ByteArrayType, DataType, DoubleType, Int32Type, Int64Type};
use parquet::errors::ParquetError;
use parquet::file::properties::WriterProperties;
use parquet::file::writer::{SerializedFileWriter, SerializedRowGroupWriter};
use parquet::schema::types::{Type, TypePtr};

use crate::geometry::Side;
use crate::project::{date_instant, ProjectFile, Run};
use crate::runs_table::{worst_point, Cell, Kind, Of, COLUMNS};
use crate::{Error, Result};

/// The most rows a row group holds.
pub const ROW_GROUP: usize = 65_536;

/// The name of the column that holds the side of a [`Kind::Place`]
/// column's place.
pub fn side_name(name: &str) -> String {
    format!("{name} side")
}

/// The names of the file's columns for the table's columns in `order`: a
/// place is two.
pub fn file_columns(order: &[usize]) -> Vec<String> {
    order
        .iter()
        .flat_map(|&c| {
            let column = &COLUMNS[c];
            let side = (column.kind == Kind::Place).then(|| side_name(column.name));
            std::iter::once(column.name.to_string()).chain(side)
        })
        .collect()
}

/// The order of the table's columns where none is chosen: the log's first
/// order, results first ([`crate::runs_table::DEFAULT_ORDER`]).
pub fn default_order() -> Vec<usize> {
    crate::runs_table::default_order()
}

fn error(e: ParquetError) -> Error {
    Error::new(e.to_string())
}

/// Writes the runs of `project` to `path`, a row a run by number, the
/// columns in `order` (every column of the table once); returns how many
/// rows. The file takes the place of one there only when it is whole.
pub fn save(project: &ProjectFile, order: &[usize], path: &Path) -> Result<usize> {
    let mut bytes = Vec::new();
    let rows = write(project, order, &mut bytes)?;
    let mut sink = crate::project::FileSink::create(path)?;
    crate::project::v3::Sink::write(&mut sink, &bytes)?;
    sink.commit()?;
    Ok(rows)
}

/// Writes the runs of `project` as Parquet to `out` ([`save`]).
pub fn write<W: Write + Send>(project: &ProjectFile, order: &[usize], out: W) -> Result<usize> {
    write_in_groups(project, order, out, ROW_GROUP)
}

fn write_in_groups<W: Write + Send>(project: &ProjectFile, order: &[usize], out: W, group_rows: usize) -> Result<usize> {
    let mut seen = vec![false; COLUMNS.len()];
    for &c in order {
        if c >= COLUMNS.len() || std::mem::replace(&mut seen[c], true) {
            crate::bail!("The columns of the runs table are not each named once.");
        }
    }
    if seen.contains(&false) {
        crate::bail!("The columns of the runs table are not each named once.");
    }
    let fields = order.iter().map(|&c| fields(c)).collect::<Result<Vec<_>>>()?.concat();
    let schema = Arc::new(Type::group_type_builder("runs").with_fields(fields).build().map_err(error)?);
    let properties = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::default()))
        .set_created_by(format!("{} {}", crate::APP_NAME, crate::VERSION))
        .build();
    let mut writer = SerializedFileWriter::new(out, schema, Arc::new(properties)).map_err(error)?;
    for runs in project.runs.chunks(group_rows.max(1)) {
        let ofs: Vec<Of> = runs.iter().map(|r| Of::airfoil(project.airfoil(r.airfoil))).collect();
        let mut group = writer.next_row_group().map_err(error)?;
        for &c in order {
            let column = &COLUMNS[c];
            let cells: Vec<Cell> = runs.iter().zip(&ofs).map(|(r, of)| column.cell(r, *of)).collect();
            write_column(&mut group, column.kind, runs, &ofs, &cells)?;
        }
        group.close().map_err(error)?;
    }
    writer.close().map_err(error)?;
    Ok(project.runs.len())
}

/// The file's fields of column `c`.
fn fields(c: usize) -> Result<Vec<TypePtr>> {
    let column = &COLUMNS[c];
    let primitive = |name: &str, physical: Physical, logical: Option<LogicalType>, repetition: Repetition| {
        Type::primitive_type_builder(name, physical).with_logical_type(logical).with_repetition(repetition).build().map(Arc::new)
    };
    let optional = Repetition::OPTIONAL;
    let name = column.name;
    let fields = match column.kind {
        Kind::Number => vec![primitive(name, Physical::INT32, Some(LogicalType::integer(32, false)), Repetition::REQUIRED)],
        Kind::Integer => vec![primitive(name, Physical::INT64, Some(LogicalType::integer(64, true)), optional)],
        Kind::Real => vec![primitive(name, Physical::DOUBLE, None, optional)],
        Kind::Text => vec![primitive(name, Physical::BYTE_ARRAY, Some(LogicalType::String), optional)],
        Kind::YesNo => vec![primitive(name, Physical::BOOLEAN, None, optional)],
        Kind::Instant => vec![primitive(name, Physical::INT64, Some(LogicalType::timestamp(true, TimeUnit::MICROS)), optional)],
        Kind::Place => vec![
            primitive(name, Physical::DOUBLE, None, optional),
            primitive(&side_name(name), Physical::BYTE_ARRAY, Some(LogicalType::String), optional),
        ],
        // The standard three levels of a list: `<name> (LIST) { repeated
        // list { element } }`.
        Kind::Counts => {
            let element = primitive("element", Physical::INT64, Some(LogicalType::integer(64, true)), Repetition::REQUIRED);
            let list = element.and_then(|e| Type::group_type_builder("list").with_repetition(Repetition::REPEATED).with_fields(vec![e]).build().map(Arc::new));
            vec![list.and_then(|l| {
                Type::group_type_builder(name).with_repetition(optional).with_logical_type(Some(LogicalType::List)).with_fields(vec![l]).build().map(Arc::new)
            })]
        }
    };
    fields.into_iter().collect::<std::result::Result<Vec<_>, _>>().map_err(error)
}

/// Writes the next column of `group`: its values where present, and a
/// definition level a row (1 present, 0 null) where it may be null.
fn put<T: DataType, W: Write + Send>(group: &mut SerializedRowGroupWriter<'_, W>, values: impl Iterator<Item = Option<T::T>>, nullable: bool) -> Result<()> {
    let (mut present, mut levels) = (Vec::new(), Vec::new());
    for value in values {
        levels.push(i16::from(value.is_some()));
        present.extend(value);
    }
    if !nullable && present.len() != levels.len() {
        crate::bail!("A run has no number.");
    }
    let mut column = group.next_column().map_err(error)?.ok_or_else(|| Error::new("The runs table has fewer columns than its schema."))?;
    column.typed::<T>().write_batch(&present, nullable.then_some(&levels[..]), None).map_err(error)?;
    column.close().map_err(error)
}

fn text(t: &str) -> ByteArray {
    ByteArray::from(t.as_bytes().to_vec())
}

fn write_column<W: Write + Send>(group: &mut SerializedRowGroupWriter<'_, W>, kind: Kind, runs: &[Arc<Run>], ofs: &[Of], cells: &[Cell]) -> Result<()> {
    match kind {
        Kind::Number => put::<Int32Type, W>(group, cells.iter().map(|c| int(c).map(|n| n as u32 as i32)), false),
        Kind::Integer => put::<Int64Type, W>(group, cells.iter().map(int), true),
        Kind::Real => put::<DoubleType, W>(group, cells.iter().map(|c| if let Cell::Float(v) = c { Some(*v) } else { None }), true),
        Kind::Text => put::<ByteArrayType, W>(group, cells.iter().map(|c| if let Cell::Text(t) = c { Some(text(t)) } else { None }), true),
        Kind::YesNo => put::<BoolType, W>(group, cells.iter().map(|c| if let Cell::Bool(b) = c { Some(*b) } else { None }), true),
        Kind::Instant => put::<Int64Type, W>(group, runs.iter().zip(cells).map(|(r, c)| if c.is_none() { None } else { date_instant(&r.timestamp) }), true),
        Kind::Place => {
            let places: Vec<Option<(f64, Side)>> =
                runs.iter().zip(ofs).zip(cells).map(|((r, of), c)| if c.is_none() { None } else { worst_point(r, *of) }).collect();
            put::<DoubleType, W>(group, places.iter().map(|p| p.map(|(x, _)| x)), true)?;
            let side = |s: Side| match s {
                Side::Upper => "upper",
                Side::Lower => "lower",
                Side::Nose => "nose",
            };
            put::<ByteArrayType, W>(group, places.iter().map(|p| p.map(|(_, s)| text(side(s)))), true)
        }
        Kind::Counts => {
            // A row: none (level 0), no sections (1), or a level of 2 a
            // section, the first beginning the row (repetition 0).
            let (mut values, mut levels, mut repeats) = (Vec::new(), Vec::new(), Vec::new());
            for cell in cells {
                match cell {
                    Cell::Counts(counts) if !counts.is_empty() => {
                        for (k, &n) in counts.iter().enumerate() {
                            values.push(n as i64);
                            levels.push(2);
                            repeats.push(i16::from(k > 0));
                        }
                    }
                    Cell::Counts(_) => {
                        levels.push(1);
                        repeats.push(0);
                    }
                    _ => {
                        levels.push(0);
                        repeats.push(0);
                    }
                }
            }
            let mut column = group.next_column().map_err(error)?.ok_or_else(|| Error::new("The runs table has fewer columns than its schema."))?;
            column.typed::<Int64Type>().write_batch(&values, Some(&levels), Some(&repeats)).map_err(error)?;
            column.close().map_err(error)
        }
    }
}

fn int(cell: &Cell) -> Option<i64> {
    if let Cell::Int(n) = cell {
        Some(*n)
    } else {
        None
    }
}

/// Opens the project file at `path` (any format the application reads)
/// and writes its runs to `parquet` in the default order; returns how many
/// rows. The Python module's `runs_table`.
pub fn project_to_parquet(path: &Path, parquet: &Path) -> Result<usize> {
    let bytes = std::fs::read(path).map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
    let project = crate::project::v3::open(bytes)?.finish()?.project;
    save(&project, &default_order(), parquet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use parquet::file::reader::{FileReader, SerializedFileReader};
    use parquet::record::Field;

    const FORMAT3: &[u8] = include_bytes!("../tests/fixtures/format3.asfproj");
    const PYTHON: &[u8] = include_bytes!("../tests/fixtures/python.asfproj");

    fn project(bytes: &[u8]) -> ProjectFile {
        crate::project::v3::open(bytes.to_vec()).unwrap().finish().unwrap().project
    }

    /// What the file holds of a cell: a field a file column.
    fn expected(run: &Run, of: Of, c: usize) -> Vec<Field> {
        let column = &COLUMNS[c];
        let cell = column.cell(run, of);
        let null = || Field::Null;
        match (column.kind, &cell) {
            (_, Cell::Empty | Cell::Blank) if column.kind == Kind::Place => vec![null(), null()],
            (_, Cell::Empty | Cell::Blank) => vec![null()],
            (Kind::Number, Cell::Int(n)) => vec![Field::UInt(*n as u32)],
            (Kind::Integer, Cell::Int(n)) => vec![Field::Long(*n)],
            (Kind::Real, Cell::Float(v)) => vec![Field::Double(*v)],
            (Kind::Text, Cell::Text(t)) => vec![Field::Str(t.clone())],
            (Kind::YesNo, Cell::Bool(b)) => vec![Field::Bool(*b)],
            (Kind::Instant, Cell::Keyed(..)) => vec![date_instant(&run.timestamp).map_or(Field::Null, Field::TimestampMicros)],
            (Kind::Place, Cell::Keyed(x, text)) => {
                let side = text.rsplit(", ").next().unwrap();
                vec![Field::Double(*x), Field::Str(side.to_string())]
            }
            (Kind::Counts, Cell::Counts(_)) => vec![], // compared apart
            (kind, cell) => panic!("{}: a {kind:?} column with {cell:?}", column.name),
        }
    }

    /// Bit for bit: a float by its bits (a NaN too), the rest as it is.
    fn same(a: &Field, b: &Field) -> bool {
        match (a, b) {
            (Field::Double(x), Field::Double(y)) => x.to_bits() == y.to_bits(),
            _ => a == b,
        }
    }

    /// Writes `project` (in row groups of `group_rows`), reads it back with
    /// the parquet crate's reader and compares every value with the log's
    /// cell: floats bit for bit, null where the cell is blank or not used.
    /// Returns the row groups, the nulls and the columns that hold a value.
    fn round_trip(project: &ProjectFile, group_rows: usize) -> (usize, usize, std::collections::BTreeSet<String>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("runs.parquet");
        let order = default_order();
        let mut bytes = Vec::new();
        assert_eq!(write_in_groups(project, &order, &mut bytes, group_rows).unwrap(), project.runs.len());
        std::fs::write(&path, &bytes).unwrap();
        let reader = SerializedFileReader::new(std::fs::File::open(&path).unwrap()).unwrap();
        let meta = reader.metadata().file_metadata();
        assert_eq!(meta.num_rows() as usize, project.runs.len());
        assert!(meta.created_by().unwrap().starts_with(crate::APP_NAME));
        let names: Vec<String> = meta.schema_descr().root_schema().get_fields().iter().map(|f| f.name().to_string()).collect();
        assert_eq!(names, file_columns(&order));
        let mut nulls = 0;
        let mut held = std::collections::BTreeSet::new();
        let rows: Vec<_> = reader.get_row_iter(None).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(rows.len(), project.runs.len());
        for (run, row) in project.runs.iter().zip(&rows) {
            let of = Of::airfoil(project.airfoil(run.airfoil));
            let fields: Vec<(&String, &Field)> = row.get_column_iter().collect();
            let mut at = 0;
            for &c in &order {
                let column = &COLUMNS[c];
                if column.kind == Kind::Counts {
                    let Cell::Counts(counts) = column.cell(run, of) else { panic!("counts") };
                    let Field::ListInternal(list) = fields[at].1 else { panic!("{}: {:?}", column.name, fields[at].1) };
                    let read: Vec<i64> = list.elements().iter().map(|f| if let Field::Long(n) = f { *n } else { panic!("{f:?}") }).collect();
                    assert_eq!(read, counts.iter().map(|&n| n as i64).collect::<Vec<_>>(), "run {}", run.number);
                    at += 1;
                    continue;
                }
                for want in expected(run, of, c) {
                    let (name, got) = fields[at];
                    assert!(same(got, &want), "run {} {name}: {got:?}, not {want:?}", run.number);
                    nulls += usize::from(matches!(want, Field::Null));
                    if !matches!(want, Field::Null) {
                        held.insert(name.clone());
                    }
                    at += 1;
                }
            }
            assert_eq!(at, fields.len());
        }
        (reader.num_row_groups(), nulls, held)
    }

    /// The runs of a project of format 3 (measured: its reports hold the
    /// curvature and junction measures) and of the Python application's
    /// (imported: those not measured, null), written and read back.
    #[test]
    fn the_runs_read_back_bit_for_bit() {
        let measured = project(FORMAT3);
        let (groups, _, held) = round_trip(&measured, ROW_GROUP);
        assert_eq!(groups, 1);
        // Every kind of column held a value somewhere.
        for name in ["Run", "Degree", "Max deviation", "Airfoil", "Converged", "Date", "Worst point", "Worst point side", "Max curvature", "Junction caution"] {
            assert!(held.contains(name), "{name} holds no value: {held:?}");
        }
        let imported = project(PYTHON);
        assert!(!imported.runs.is_empty());
        let (_, nulls, _) = round_trip(&imported, ROW_GROUP);
        assert!(nulls > 0, "measures not measured are null");
        // A row group a run: every group holds its own rows.
        let (groups, _, _) = round_trip(&imported, 1);
        assert_eq!(groups, imported.runs.len());
    }

    /// The columns' types: the run's number unsigned, the date a timestamp
    /// in microseconds, the control points a list, the texts strings.
    #[test]
    fn the_columns_have_real_types() {
        let order = default_order();
        let mut bytes = Vec::new();
        write(&project(FORMAT3), &order, &mut bytes).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("runs.parquet");
        std::fs::write(&path, &bytes).unwrap();
        let reader = SerializedFileReader::new(std::fs::File::open(&path).unwrap()).unwrap();
        let schema = reader.metadata().file_metadata().schema_descr_ptr();
        let field = |name: &str| schema.root_schema().get_fields().iter().find(|f| f.name() == name).unwrap().clone();
        let run = field("Run");
        assert_eq!((run.get_physical_type(), run.get_basic_info().logical_type_ref().cloned()), (Physical::INT32, Some(LogicalType::integer(32, false))));
        assert!(!run.is_optional());
        assert_eq!(field("Date").get_basic_info().logical_type_ref().cloned(), Some(LogicalType::timestamp(true, TimeUnit::MICROS)));
        assert_eq!(field("Control points").get_basic_info().logical_type_ref().cloned(), Some(LogicalType::List));
        assert_eq!(field("Airfoil").get_basic_info().logical_type_ref().cloned(), Some(LogicalType::String));
        assert_eq!(field("Max deviation").get_physical_type(), Physical::DOUBLE);
        assert_eq!(field("Converged").get_physical_type(), Physical::BOOLEAN);
        assert_eq!(field("Degree").get_physical_type(), Physical::INT64);
        let column = reader.metadata().row_group(0).column(0);
        assert_eq!(column.compression(), Compression::ZSTD(ZstdLevel::default()));
    }

    /// An order that leaves a column out, or names one twice, is refused.
    #[test]
    fn every_column_is_written_once() {
        let measured = project(FORMAT3);
        let mut order = default_order();
        order.pop();
        assert!(write(&measured, &order, Vec::new()).is_err());
        order.push(0);
        assert!(write(&measured, &order, Vec::new()).is_err());
    }

    /// The library (`SPLINE_AIRFOIL_DESIGNER_LIBRARY`, read only): how long its
    /// table takes and how large it is, beside the log's text of the same
    /// cells (tab separated, as Copy writes it). The file goes to
    /// `SPLINE_AIRFOIL_DESIGNER_PARQUET_OUT` (a folder), else a temporary one.
    /// `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<project> cargo test --release -p spline-airfoil-designer -- --ignored the_library_as_parquet --nocapture`.
    #[test]
    #[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
    fn the_library_as_parquet() {
        let source = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_LIBRARY").expect("SPLINE_AIRFOIL_DESIGNER_LIBRARY names no project file");
        let t = std::time::Instant::now();
        let project = crate::project::v3::open(std::fs::read(&source).unwrap()).unwrap().finish().unwrap().project;
        println!("Read {} runs in {:.2?}", project.runs.len(), t.elapsed());
        let temp = tempfile::tempdir().unwrap();
        let dir = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_PARQUET_OUT").map_or_else(|| temp.path().to_path_buf(), std::path::PathBuf::from);
        let path = dir.join("library_runs.parquet");
        let order = default_order();
        let t = std::time::Instant::now();
        let rows = save(&project, &order, &path).unwrap();
        let took = t.elapsed();
        let size = std::fs::metadata(&path).unwrap().len();
        // The same table as text, as the log's Copy writes it.
        let t = std::time::Instant::now();
        let mut csv = order.iter().map(|&c| COLUMNS[c].name).collect::<Vec<_>>().join("\t") + "\n";
        for run in &project.runs {
            let cells = crate::runs_table::row(run, Of::airfoil(project.airfoil(run.airfoil)));
            csv += &order.iter().map(|&c| cells[c].1.as_str()).collect::<Vec<_>>().join("\t");
            csv.push('\n');
        }
        let text_took = t.elapsed();
        let text_path = dir.join("library_runs.tsv");
        std::fs::write(&text_path, &csv).unwrap();
        println!("Parquet: {rows} rows in {took:.2?}, {size} bytes ({})", path.display());
        println!("Text: {text_took:.2?}, {} bytes ({})", csv.len(), text_path.display());
    }
}
