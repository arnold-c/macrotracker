//! MacroFactor export files (`data/MacroFactor-*.xlsx`, `*.csv`).

use calamine::{Reader, open_workbook_auto};
use std::path::Path;

/// A sheet's name, its header row and its number of data rows.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetSummary {
    pub name: String,
    pub headers: Vec<String>,
    pub rows: usize,
}

/// Summarises every sheet in a workbook: name, header row, row count.
pub fn summarise_workbook(path: &Path) -> Result<Vec<SheetSummary>, calamine::Error> {
    let mut workbook = open_workbook_auto(path)?;
    let names = workbook.sheet_names().to_vec();
    names
        .into_iter()
        .map(|name| {
            let range = workbook.worksheet_range(&name)?;
            let mut rows = range.rows();
            let headers = rows
                .next()
                .map(|row| row.iter().map(ToString::to_string).collect())
                .unwrap_or_default();
            Ok(SheetSummary {
                name,
                headers,
                rows: rows.count(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spike: prints the structure of the local export.
    /// Run with `cargo test -p tracker-import -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn print_local_workbook_structure() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .expect("data/ exists")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                let name = path.file_name().unwrap().to_string_lossy();
                name.starts_with("MacroFactor-") && name.ends_with(".xlsx")
            })
            .expect("a MacroFactor-*.xlsx in data/");
        for sheet in summarise_workbook(&path).expect("readable workbook") {
            println!("## {} ({} rows)\n{:?}\n", sheet.name, sheet.rows, sheet.headers);
        }
    }
}
