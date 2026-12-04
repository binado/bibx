//! Rebuild BibTeX entries and `@string` blocks from parser spans.
//!
//! [`Comment`](bibx_parser::Item::Comment), [`Preamble`](bibx_parser::Item::Preamble), and
//! [`Error`](bibx_parser::Item::Error) items are copied byte for byte. Field order, names,
//! keys, and entry types stay as spelled. Every entry and `@string` uses `{` `}`. Text
//! values use quotes; numbers and abbreviations stay bare. `%` comments inside an entry
//! are kept but moved onto their own indented lines.

use bibx_parser::{Bib, Entry, Field, Item, ValuePart};

/// The line ending written wherever `format` inserts a newline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Newline {
    Lf,
    CrLf,
}

impl Newline {
    fn as_str(self) -> &'static str {
        match self {
            Newline::Lf => "\n",
            Newline::CrLf => "\r\n",
        }
    }
}

/// Rewrite each entry and `@string` in `bib`.
///
/// `bib` must be `bibx_parser::parse(src)`. `newline` is used only for newlines this function inserts. Newlines inside a copied value
/// or a copied item stay as they are.
pub fn format(src: &str, bib: &Bib<'_>, newline: Newline) -> String {
    let newline = newline.as_str();
    let mut out = String::with_capacity(src.len());
    for item in &bib.items {
        match item {
            Item::Entry(entry) => render_record(src, entry, true, newline, &mut out),
            Item::String(entry) => render_record(src, entry, false, newline, &mut out),
            Item::Preamble(span) | Item::Comment(span) => out.push_str(span.text(src)),
            Item::Error { span, .. } => out.push_str(span.text(src)),
        }
    }
    out
}

/// Rebuild one entry (`keyed`) or `@string` block. Copies the span unchanged if no opening
/// delimiter is found.
fn render_record(src: &str, entry: &Entry<'_>, keyed: bool, newline: &str, out: &mut String) {
    let Some((open_at, _)) = open_delimiter(src, entry) else {
        out.push_str(entry.span.text(src));
        return;
    };
    let closer = entry.span.end - 1;
    debug_assert!(matches!(src.as_bytes()[closer], b'}' | b')'));

    let mut leading = comments_in(src, entry.span.start + 1, entry.kind.span.start);
    leading.extend(comments_in(src, entry.kind.span.end, open_at));
    if entry.key.value.is_empty() {
        let until = entry.fields.first().map(|f| f.span.start).unwrap_or(closer);
        leading.extend(comments_in(src, open_at + 1, until));
    } else {
        leading.extend(comments_in(src, open_at + 1, entry.key.span.start));
        let until = entry.fields.first().map(|f| f.span.start).unwrap_or(closer);
        leading.extend(comments_in(src, entry.key.span.end, until));
    }
    let between: Vec<Vec<&str>> = entry
        .fields
        .windows(2)
        .map(|pair| comments_in(src, pair[0].span.end, pair[1].span.start))
        .collect();
    let trailing = entry
        .fields
        .last()
        .map(|field| comments_in(src, field.span.end, closer))
        .unwrap_or_default();
    let has_comments = !leading.is_empty()
        || between.iter().any(|comments| !comments.is_empty())
        || !trailing.is_empty();

    out.push('@');
    out.push_str(entry.kind.value);
    out.push('{');
    if entry.fields.is_empty() && !has_comments {
        out.push_str(entry.key.value);
        out.push('}');
        return;
    }

    if keyed {
        out.push_str(entry.key.value);
        out.push(',');
    }
    out.push_str(newline);
    push_comments(&leading, newline, out);
    for (i, field) in entry.fields.iter().enumerate() {
        push_comments(&value_comments(src, field), newline, out);
        out.push_str("  ");
        out.push_str(field.name.value);
        out.push_str(" = ");
        push_value(field, out);
        if i + 1 != entry.fields.len() {
            out.push(',');
        }
        out.push_str(newline);
        if let Some(comments) = between.get(i) {
            push_comments(comments, newline, out);
        }
    }
    push_comments(&trailing, newline, out);
    out.push('}');
}

/// `%` comments between a field's name and its value, and around each `#`.
fn value_comments<'a>(src: &'a str, field: &Field<'_>) -> Vec<&'a str> {
    let mut comments = Vec::new();
    let mut from = field.name.span.end;
    for part in &field.value {
        comments.extend(comments_in(src, from, part.span.start));
        from = part.span.end;
    }
    comments.extend(comments_in(src, from, field.span.end));
    comments
}

/// Text in quotes, numbers and abbreviations bare, pieces joined by ` # `.
fn push_value(field: &Field<'_>, out: &mut String) {
    for (i, part) in field.value.iter().enumerate() {
        if i > 0 {
            out.push_str(" # ");
        }
        match part.value {
            ValuePart::Number(text) | ValuePart::Macro(text) => out.push_str(text),
            ValuePart::Braced(text) | ValuePart::Quoted(text) => {
                out.push('"');
                push_quoted(text, out);
                out.push('"');
            }
        }
    }
}

/// `text` inside quotes. A `"` at brace depth zero is written `{"}` so it does not
/// end the quoted value.
fn push_quoted(text: &str, out: &mut String) {
    let mut depth = 0i32;
    for c in text.chars() {
        match c {
            '{' => {
                depth += 1;
                out.push(c);
            }
            '}' => {
                debug_assert!(depth > 0, "unbalanced `}}` in a value");
                depth = depth.saturating_sub(1);
                out.push(c);
            }
            '"' if depth == 0 => out.push_str("{\"}"),
            _ => out.push(c),
        }
    }
}

/// The `{` or `(` after the entry type. `%` lines in between are not delimiters.
fn open_delimiter(src: &str, entry: &Entry<'_>) -> Option<(usize, u8)> {
    let bytes = src.as_bytes();
    let end = entry.span.end.min(bytes.len());
    let mut i = entry.kind.span.end;
    while i < end {
        match bytes[i] {
            b'{' | b'(' => return Some((i, bytes[i])),
            b'%' => {
                i += 1;
                while i < end && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// `%` comments in `start..end`, each running to the end of its line or of the range.
fn comments_in(src: &str, start: usize, end: usize) -> Vec<&str> {
    let Some(_) = src.get(start..end) else {
        debug_assert!(
            false,
            "comment range {start}..{end} is not a slice of the source"
        );
        return Vec::new();
    };
    let bytes = src.as_bytes();
    let mut i = start;
    let mut comments = Vec::new();
    while i < end {
        if bytes[i] == b'%' {
            let mut j = i + 1;
            while j < end && bytes[j] != b'\n' && bytes[j] != b'\r' {
                j += 1;
            }
            comments.push(&src[i..j]);
            i = j;
        } else {
            i += 1;
        }
    }
    comments
}

fn push_comments(comments: &[&str], newline: &str, out: &mut String) {
    for comment in comments {
        out.push_str("  ");
        out.push_str(comment);
        out.push_str(newline);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_fmt(src: &str, newline: &str, expected: &str) {
        let newline = if newline == "\r\n" {
            Newline::CrLf
        } else {
            Newline::Lf
        };
        let once = format(src, &bibx_parser::parse(src), newline);
        assert_eq!(once, expected);
        let twice = format(&once, &bibx_parser::parse(&once), newline);
        assert_eq!(twice, once);
    }

    #[test]
    fn one_field_per_line_keeps_order_and_spelling() {
        let src = "@Article{Key, year = 1999, Title = {T}}\n";
        let expected = "\
@Article{Key,
  year = 1999,
  Title = \"T\"
}
";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn empty_entry_stays_one_line_and_drops_a_stray_comma() {
        assert_fmt("@book{key}\n", "\n", "@book{key}\n");
        assert_fmt("@book{key,}\n", "\n", "@book{key}\n");
        assert_fmt("@string{}\n", "\n", "@string{}\n");
    }

    #[test]
    fn string_definitions_are_one_per_line() {
        let src = "@string{jan = jan, feb = feb}\n";
        let expected = "\
@string{
  jan = jan,
  feb = feb
}
";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn concatenation_uses_quotes_and_a_spaced_hash() {
        let src = "@article{k, title = {A} # \"B\", note = {C}#{D}}\n";
        let expected = "\
@article{k,
  title = \"A\" # \"B\",
  note = \"C\" # \"D\"
}
";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn nested_braces_and_newlines_inside_a_value_are_copied() {
        let src = "@article{k, title = {A {B}\n  % stays in the value\nC}}\n";
        let expected = "\
@article{k,
  title = \"A {B}
  % stays in the value
C\"
}
";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn comments_between_a_name_and_its_value_stay() {
        let src =
            "@article{k,\n  title % before equals\n  = {A},\n  year = % before value\n  1999\n}\n";
        let expected = "\
@article{k,
  % before equals
  title = \"A\",
  % before value
  year = 1999
}
";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn comments_in_gaps_become_indented_lines() {
        let src = "@article % before\n{key, % after key\n  title = {A}, % between\n  year = 1999 % after\n}\n";
        let expected = "\
@article{key,
  % before
  % after key
  title = \"A\",
  % between
  year = 1999
  % after
}
";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn a_comment_between_at_and_kind_stays() {
        assert_fmt(
            "@%note\narticle{k, title = {A}}\n",
            "\n",
            "@article{k,\n  %note\n  title = \"A\"\n}\n",
        );
    }

    #[test]
    fn comments_between_concatenated_parts_stay() {
        let src =
            "@article{k,\n  title = {A} % mid\n  # {B},\n  note = {C} # % after hash\n  {D}\n}\n";
        let expected = "\
@article{k,
  % mid
  title = \"A\" # \"B\",
  % after hash
  note = \"C\" # \"D\"
}
";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn a_percent_inside_a_value_is_not_a_comment() {
        assert_fmt(
            "@article{k, a = {50% off}, b = \"10%\"}\n",
            "\n",
            "@article{k,\n  a = \"50% off\",\n  b = \"10%\"\n}\n",
        );
    }

    #[test]
    fn a_comment_only_entry_keeps_its_comment() {
        assert_fmt(
            "@article{k, % only\n}\n",
            "\n",
            "@article{k,\n  % only\n}\n",
        );
    }

    #[test]
    fn text_after_the_closer_and_a_missing_final_newline_stay() {
        assert_fmt(
            "@book{k, t = {A}}  trailing",
            "\n",
            "@book{k,\n  t = \"A\"\n}  trailing",
        );
    }

    #[test]
    fn an_empty_key_keeps_its_comma() {
        assert_fmt(
            "@article{, title = {A}}\n",
            "\n",
            "@article{,\n  title = \"A\"\n}\n",
        );
    }

    #[test]
    fn parenthesis_entries_become_braces() {
        let src = "@article(key, title = {A})\n";
        let expected = "\
@article{key,
  title = \"A\"
}
";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn a_quote_in_a_value_is_braced_inside_the_quotes() {
        let src = "@article{k, title = {say \"hi\"}}\n";
        let expected = "@article{k,\n  title = \"say {\"}hi{\"}\"\n}\n";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn inserted_newlines_use_crlf() {
        let src = "@article{key, title = {A}}\r\n";
        let expected = "@article{key,\r\n  title = \"A\"\r\n}\r\n";
        assert_fmt(src, "\r\n", expected);
    }

    #[test]
    fn preamble_comment_and_surrounding_text_are_copied() {
        let src = "%  keep me\n@comment{ hi }\n@preamble{ \"odd  spacing\" }\n\n@article{K, year = 1999, title = {T}}\n";
        let expected = "\
%  keep me
@comment{ hi }
@preamble{ \"odd  spacing\" }

@article{K,
  year = 1999,
  title = \"T\"
}
";
        assert_fmt(src, "\n", expected);
    }

    #[test]
    fn a_malformed_entry_is_copied_and_the_next_one_is_rebuilt() {
        let src = "@article{bad,\n  title {no}\n}\n@book{ok, title = {T}}\n";
        let expected = "\
@article{bad,
  title {no}
}
@book{ok,
  title = \"T\"
}
";
        assert_fmt(src, "\n", expected);
    }

    /// One line per entry: type, key, then each field with its parts, quote style erased.
    fn structure(src: &str) -> Vec<String> {
        let bib = bibx_parser::parse(src);
        assert!(
            bib.items.iter().all(|i| !matches!(i, Item::Error { .. })),
            "does not parse: {src}"
        );
        bib.items
            .iter()
            .filter_map(|item| match item {
                Item::Entry(e) | Item::String(e) => Some(e),
                _ => None,
            })
            .map(|e| {
                let fields: Vec<String> = e
                    .fields
                    .iter()
                    .map(|f| {
                        let parts: Vec<String> = f
                            .value
                            .iter()
                            .map(|p| match p.value {
                                ValuePart::Number(t) => format!("n:{t}"),
                                ValuePart::Macro(t) => format!("m:{t}"),
                                ValuePart::Braced(t) | ValuePart::Quoted(t) => {
                                    format!("t:{}", t.replace("{\"}", "\""))
                                }
                            })
                            .collect();
                        format!("{}={}", f.name.value, parts.join("#"))
                    })
                    .collect();
                format!("{}|{}|{}", e.kind.value, e.key.value, fields.join("|"))
            })
            .collect()
    }

    #[test]
    fn formatting_keeps_the_parsed_content_and_every_comment() {
        let corpus = [
            "@article{k, title = {A {B} C}, note = \"x{\"}y\", y = 1999}\n",
            "@article{k, title = {say \"hi\"}, a = {}, b = \"\"}\n",
            "@article{k, t = {A} % c1\n # {B} # jan,\n % c2\n u = 2 % c3\n}\n",
            "@article{, t = {50% off}}\n",
            "@article{k, % only a comment\n}\n",
            "@string{ jan = \"January\", feb = {February} }\n@book(k2, t = {\u{e9}})\n",
            "junk % x\n@comment{ % }\n@article{k,\r\n t = {A},\r\n}\r\n",
            "@article{k, t = {a\\\"b}}\n",
        ];
        for src in corpus {
            let newline = if src.contains("\r\n") {
                Newline::CrLf
            } else {
                Newline::Lf
            };
            let out = format(src, &bibx_parser::parse(src), newline);
            assert_eq!(structure(&out), structure(src), "content changed: {src}");
            assert_eq!(
                out.matches('%').count(),
                src.matches('%').count(),
                "comment lost: {src}"
            );
            let again = format(&out, &bibx_parser::parse(&out), newline);
            assert_eq!(again, out, "not idempotent: {src}");
        }
    }
}
