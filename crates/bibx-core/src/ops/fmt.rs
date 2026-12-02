use crate::bibfile::{BibFile, LineEnding};
use crate::ops::check::{Diagnostic, DiagnosticKind, check_parsed};

/// The result of `fmt`: the whole file with entries and `@string` blocks rebuilt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FmtPlan {
    pub new_src: String,
    /// Whether `new_src` differs from the file.
    pub changed: bool,
    /// The file mixes LF and CRLF. Rebuilt entries use the first line ending found.
    pub mixed_line_endings: bool,
}

/// Rebuild entries and `@string` blocks. A syntax diagnostic produces no plan, so the
/// caller leaves the file as it is; `Err` holds the syntax diagnostics only. Duplicate keys
/// still format.
pub fn fmt(file: &BibFile) -> Result<FmtPlan, Vec<Diagnostic<'_>>> {
    let bib = file.parse();
    let syntax: Vec<_> = check_parsed(file, &bib)
        .into_iter()
        .filter(|diagnostic| matches!(diagnostic.kind, DiagnosticKind::Syntax(_)))
        .collect();
    if !syntax.is_empty() {
        return Err(syntax);
    }
    let new_src = bibx_fmt::format(&file.src, &bib, newline(file.line_ending));
    Ok(FmtPlan {
        changed: new_src != file.src,
        mixed_line_endings: has_mixed_line_endings(&file.src),
        new_src,
    })
}

fn has_mixed_line_endings(src: &str) -> bool {
    let crlf = src.matches("\r\n").count();
    let lf = src.matches('\n').count();
    crlf != 0 && crlf != lf
}

fn newline(line_ending: LineEnding) -> bibx_fmt::Newline {
    match line_ending {
        LineEnding::Lf => bibx_fmt::Newline::Lf,
        LineEnding::Crlf => bibx_fmt::Newline::CrLf,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_syntax_error_produces_no_plan() {
        let file = BibFile::from_source("t.bib", "@article{bad,\n  title {no}\n}\n".into());
        let err = fmt(&file).unwrap_err();
        assert!(
            err.iter()
                .all(|d| matches!(d.kind, DiagnosticKind::Syntax(_)))
        );
    }

    #[test]
    fn duplicate_keys_still_format() {
        let src = "@book{same, title = {A}}\n@book{same, title = {B}}\n";
        let file = BibFile::from_source("t.bib", src.into());
        let plan = fmt(&file).unwrap();
        assert_eq!(
            plan.new_src,
            "@book{same,\n  title = \"A\"\n}\n@book{same,\n  title = \"B\"\n}\n"
        );
    }

    #[test]
    fn reports_a_change_and_mixed_line_endings() {
        let file = BibFile::from_source("t.bib", "@book{k,\n  title = \"A\"\n}\n".into());
        let plan = fmt(&file).unwrap();
        assert!(!plan.changed && !plan.mixed_line_endings);

        let file = BibFile::from_source("t.bib", "@book{k, title = {A}}\r\n% c\n".into());
        let plan = fmt(&file).unwrap();
        assert!(plan.changed && plan.mixed_line_endings);
    }

    #[test]
    fn uses_the_file_line_ending() {
        let file = BibFile::from_source("t.bib", "@book{k, title = {A}}\r\n".into());
        let plan = fmt(&file).unwrap();
        assert_eq!(plan.new_src, "@book{k,\r\n  title = \"A\"\r\n}\r\n");
    }
}
