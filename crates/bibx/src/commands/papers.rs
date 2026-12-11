use std::fmt::Write as _;
use std::io::{self, IsTerminal};

use comfy_table::presets::UTF8_FULL_CONDENSED;
use comfy_table::{ColumnConstraint, ContentArrangement, Table};

use super::write_stdout;

/// Print `entries` as JSON, as a table in a terminal, or as tab-separated lines.
pub(super) fn write_list<T: serde::Serialize, const N: usize>(
    entries: &[T],
    json: bool,
    header: [&str; N],
    row: impl Fn(&T) -> [&str; N],
) -> anyhow::Result<()> {
    let out = if json {
        serde_json::to_string_pretty(entries)? + "\n"
    } else if io::stdout().is_terminal() && !entries.is_empty() {
        format!("{}\n", table(header, entries.iter().map(row)))
    } else {
        let mut out = String::new();
        for entry in entries {
            writeln!(out, "{}", row(entry).join("\t"))?;
        }
        out
    };
    write_stdout("search", out)
}

/// Titles wrap to the terminal width. IDs never wrap, so they stay easy to copy.
fn table<'a, const N: usize>(header: [&str; N], rows: impl Iterator<Item = [&'a str; N]>) -> Table {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL_CONDENSED)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(header)
        .add_rows(rows);
    if let Some(ids) = table.column_mut(0) {
        ids.set_constraint(ColumnConstraint::ContentWidth);
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_tables_wrap_titles_but_not_ids() {
        let (id, title) = (
            "hep-th/9711200v3",
            "The Large N Limit of Superconformal field theories and supergravity",
        );
        let mut table = table(["ID", "Title"], std::iter::once([id, title]));
        table.set_width(40);

        let lines: Vec<_> = table.lines().collect();
        assert!(lines.iter().any(|line| line.contains(id)));
        assert!(!lines.iter().any(|line| line.contains(title)));
        assert!(lines.iter().all(|line| line.chars().count() <= 40));
    }
}
