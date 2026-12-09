use std::cmp::Ordering;

use biblatex::{Chunk, Date, DateValue, Spanned};
use url::Url;

use super::list::Value;
use crate::identifier::{is_arxiv_id, normalize_doi, normalize_eprint};
use crate::{BibFile, Identifier, Kind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    File,
    Key,
    Date,
    Title,
    FirstAuthor,
}

impl Sort {
    pub fn default_direction(self) -> Direction {
        match self {
            Self::Date => Direction::Descending,
            Self::File | Self::Key | Self::Title | Self::FirstAuthor => Direction::Ascending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ascending,
    Descending,
}

impl Direction {
    #[must_use]
    pub fn reversed(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }

    fn compare<T: Ord>(self, left: Option<T>, right: Option<T>) -> Ordering {
        match (left, right) {
            (Some(left), Some(right)) => match self {
                Self::Ascending => left.cmp(&right),
                Self::Descending => right.cmp(&left),
            },
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
    }
}

/// Where an entry leads on INSPIRE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspireLink {
    /// The literature page named by the entry's `url`.
    Record(Url),
    /// A search by arXiv identifier, which can also be resolved to a literature page.
    ArxivSearch {
        arxiv_id: String,
        search: Url,
    },
    DoiSearch(Url),
}

/// One recovered entry with its decoded display values and optional provider links.
#[derive(Debug)]
pub struct Paper {
    pub key: String,
    /// The entry's source text, from `@` through its closing delimiter.
    pub raw: String,
    pub title: String,
    pub authors: String,
    pub year: String,
    pub arxiv: Option<Url>,
    pub inspire: Option<InspireLink>,
    key_folded: String,
    title_folded: String,
    authors_folded: String,
    first_author: Option<String>,
    date: Option<DateKey>,
}

/// Year, month and day, ordered so that a missing part comes before any value of it.
type DateKey = (i32, Option<u8>, Option<u8>);

#[derive(Debug)]
pub struct Bibliography {
    pub papers: Vec<Paper>,
    pub skipped: usize,
}

/// Project the file into display rows. The index in `papers` identifies an entry in file order.
pub fn browse(file: &BibFile) -> Bibliography {
    let bib = file.parse();
    let papers = bib
        .entries()
        .map(|entry| {
            let field = |name| Value::from_entry(&file.src, entry, name);
            let title = field("title").map_or_else(String::new, |v| v.decoded().into_owned());
            let (authors, first_author) = field("author").map(|v| v.authors()).unwrap_or_default();
            let decoded = |name| field(name).map(|v| v.decoded().into_owned());
            let (year, date) = year_and_date(decoded("date"), decoded("year"));
            let url = field("url").and_then(|v| Identifier::from_url(v.raw()).ok());
            let eprint = field("eprint").map(|v| normalize_eprint(v.raw()));
            let doi = field("doi").map(|v| normalize_doi(v.raw()));
            let url_id = |kind| {
                url.as_ref()
                    .filter(|id| id.kind() == kind)
                    .map(Identifier::value)
            };
            let arxiv_id = eprint
                .as_deref()
                .filter(|id| is_arxiv_id(id))
                .or_else(|| url_id(Kind::Eprint));
            let arxiv =
                arxiv_id.and_then(|id| Url::parse(&format!("https://arxiv.org/abs/{id}")).ok());
            let inspire = inspire_link(url_id(Kind::Inspire), arxiv_id, doi.as_deref());
            let key = entry.key.value.to_owned();
            Paper {
                key_folded: key.to_lowercase(),
                title_folded: title.to_lowercase(),
                authors_folded: authors.to_lowercase(),
                first_author: first_author
                    .filter(|name| !name.is_empty())
                    .map(|name| name.to_lowercase()),
                key,
                raw: entry.span.text(&file.src).to_owned(),
                title,
                authors,
                year,
                arxiv,
                inspire,
                date,
            }
        })
        .collect();
    Bibliography {
        papers,
        skipped: bib.errors().count(),
    }
}

impl Bibliography {
    /// Indexes of the matching papers in the requested order. Papers without the sort
    /// value (for dates, a date that parses) come last in either direction, and ties keep
    /// file order. Descending [`Sort::File`] reverses file order.
    pub fn visible(&self, query: &str, sort: Sort, direction: Direction) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        let mut ids: Vec<_> = self
            .papers
            .iter()
            .enumerate()
            .filter(|(_, paper)| {
                [
                    &paper.title_folded,
                    &paper.authors_folded,
                    &paper.key_folded,
                ]
                .into_iter()
                .any(|field| field.contains(&query))
            })
            .map(|(id, _)| id)
            .collect();
        match sort {
            Sort::File => {
                if direction == Direction::Descending {
                    ids.reverse();
                }
            }
            Sort::Key => self.sort_by_value(&mut ids, direction, |p| Some(&p.key_folded)),
            Sort::Date => self.sort_by_value(&mut ids, direction, |p| p.date),
            Sort::Title => self.sort_by_value(&mut ids, direction, |p| {
                (!p.title_folded.is_empty()).then_some(&p.title_folded)
            }),
            Sort::FirstAuthor => {
                self.sort_by_value(&mut ids, direction, |p| p.first_author.as_ref());
            }
        }
        ids
    }

    fn sort_by_value<'a, T: Ord>(
        &'a self,
        ids: &mut [usize],
        direction: Direction,
        value: impl Fn(&'a Paper) -> Option<T>,
    ) {
        ids.sort_by(|&left, &right| {
            direction.compare(value(&self.papers[left]), value(&self.papers[right]))
        });
    }
}

/// The year to show and the date to order by, both taken from the same field: a `date`
/// that parses, else `year`. Text that does not parse is shown as it is.
fn year_and_date(date: Option<String>, year: Option<String>) -> (String, Option<DateKey>) {
    if let Some(parsed) = date.as_deref().and_then(parse_date) {
        return (format!("{:04}", parsed.0), Some(parsed));
    }
    let text = year
        .filter(|year| !year.is_empty())
        .or(date)
        .unwrap_or_default();
    let parsed = parse_date(&text);
    (text, parsed)
}

/// The date as `biblatex` reads it. A range counts as its start, or its end if open there.
fn parse_date(text: &str) -> Option<DateKey> {
    // `Date::parse` can panic on non-ASCII digits and on unspecified (`X`) dates.
    if !text.is_ascii() || text.contains(['x', 'X']) {
        return None;
    }
    let chunks = [Spanned::zero(Chunk::Normal(text.to_owned()))];
    let start = match Date::parse(&chunks).ok()?.value {
        DateValue::At(date)
        | DateValue::After(date)
        | DateValue::Before(date)
        | DateValue::Between(date, _) => date,
    };
    Some((start.year, start.month, start.day))
}

fn inspire_link(
    record_id: Option<&str>,
    arxiv_id: Option<&str>,
    doi: Option<&str>,
) -> Option<InspireLink> {
    if let Some(id) = record_id {
        let record = Url::parse(&format!("https://inspirehep.net/literature/{id}"));
        return record.ok().map(InspireLink::Record);
    }
    if let Some(id) = arxiv_id {
        return Some(InspireLink::ArxivSearch {
            arxiv_id: id.to_owned(),
            search: inspire_search(&format!("arxiv:{id}")),
        });
    }
    doi.filter(|doi| !doi.is_empty())
        .map(|doi| InspireLink::DoiSearch(inspire_search(&format!("doi:{doi}"))))
}

fn inspire_search(query: &str) -> Url {
    let mut url = Url::parse("https://inspirehep.net/literature").expect("valid INSPIRE URL");
    url.query_pairs_mut().append_pair("q", query);
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(src: &str) -> Bibliography {
        browse(&BibFile::from_source("refs.bib", src.to_owned()))
    }

    fn in_default_order(bib: &Bibliography, query: &str, sort: Sort) -> Vec<usize> {
        bib.visible(query, sort, sort.default_direction())
    }

    #[test]
    fn searches_decoded_fields_and_sorts_with_stable_ties() {
        let bib = project(
            r#"
            @article{Zulu, title = {Beta {\&} Co}, author = {Ada Zulu and Joe Alpha}, date = {2024-02}}
            @article{alpha, title = {algebra}, author = {Brown, Ana}, date = {invalid}, year = 2024}
            @article{Zulu, title = {Beta {\&} Co}, author = {Juan {M\"u}ller}, date = {2024-02-12}}
            @misc{blank}
        "#,
        );
        assert_eq!(bib.papers[0].title, "Beta & Co");
        assert_eq!(bib.papers[2].authors, "Juan Müller");
        assert_eq!(bib.papers[0].year, "2024");
        assert_eq!(in_default_order(&bib, "BETA &", Sort::File), [0, 2]);
        assert_eq!(in_default_order(&bib, "MÜLLER", Sort::File), [2]);
        assert_eq!(in_default_order(&bib, "BLANK", Sort::File), [3]);
        assert_eq!(
            in_default_order(&bib, "missing", Sort::File).as_slice(),
            [] as [usize; 0]
        );
        assert_eq!(in_default_order(&bib, "", Sort::File), [0, 1, 2, 3]);
        assert_eq!(in_default_order(&bib, "", Sort::Key), [1, 3, 0, 2]);
        assert_eq!(in_default_order(&bib, "", Sort::Date), [2, 0, 1, 3]);
        assert_eq!(in_default_order(&bib, "", Sort::Title), [1, 0, 2, 3]);
        assert_eq!(in_default_order(&bib, "", Sort::FirstAuthor), [1, 2, 0, 3]);
        assert_eq!(
            bib.visible("", Sort::Title, Direction::Descending),
            [0, 2, 1, 3]
        );
        assert_eq!(
            bib.visible("", Sort::Date, Direction::Ascending),
            [1, 0, 2, 3]
        );
        assert_eq!(
            bib.visible("", Sort::File, Direction::Descending),
            [3, 2, 1, 0]
        );
    }

    #[test]
    fn year_and_date_order_come_from_the_same_field() {
        let cases = [
            ("year = {{2024}}", "2024", Some((2024, None, None))),
            ("year = 2024", "2024", Some((2024, None, None))),
            (
                "year = {2020}, date = {2024}",
                "2024",
                Some((2024, None, None)),
            ),
            (
                "year = {2020}, date = {soon}",
                "2020",
                Some((2020, None, None)),
            ),
            (
                "date = {{2024-02-12}}",
                "2024",
                Some((2024, Some(1), Some(11))),
            ),
            ("date = {2024-2}", "2024", Some((2024, Some(1), None))),
            (
                "date = {2024-02-12/2024-03-01}",
                "2024",
                Some((2024, Some(1), Some(11))),
            ),
            ("date = {2024/2025}", "2024", Some((2024, None, None))),
            ("date = {2024/}", "2024", Some((2024, None, None))),
            ("date = {../2024}", "2024", Some((2024, None, None))),
            (
                "date = {2024-02-12T10:00:00}",
                "2024",
                Some((2024, Some(1), Some(11))),
            ),
            ("year = {in press}", "in press", None),
            ("date = {2024-02-31}", "2024-02-31", None),
            ("date = {2024-00-XX}", "2024-00-XX", None),
            ("date = {20245X}", "20245X", None),
            ("date = {\u{b2}}", "\u{b2}", None),
            ("title = {Undated}", "", None),
        ];
        for (fields, year, date) in cases {
            let bib = project(&format!("@misc{{k, {fields}}}"));
            assert_eq!(bib.papers[0].year, year, "{fields}");
            assert_eq!(bib.papers[0].date, date, "{fields}");
        }
    }

    #[test]
    fn provider_links_prefer_known_records_and_encode_search() {
        let bib = project(
            r"
            @article{local, eprint = {arXiv:hep-th/9711200v2}, url = {http://inspirehep.net/literature/451647?old=1}}
            @article{arxiv, url = {https://arxiv.org/pdf/2005.12345v2.pdf}, doi = {10.1/other}}
            @article{doi, eprint = {other}, doi = {https://doi.org/10.1/A&B}}
            @misc{unavailable, url = {https://example.com/paper}}
        ",
        );
        let rows = &bib.papers;
        assert_eq!(
            rows[0].arxiv.as_ref().unwrap().as_str(),
            "https://arxiv.org/abs/hep-th/9711200"
        );
        let url = |text| Url::parse(text).unwrap();
        assert_eq!(
            rows[0].inspire,
            Some(InspireLink::Record(url(
                "https://inspirehep.net/literature/451647"
            )))
        );
        assert_eq!(
            rows[1].arxiv.as_ref().unwrap().as_str(),
            "https://arxiv.org/abs/2005.12345"
        );
        assert_eq!(
            rows[1].inspire,
            Some(InspireLink::ArxivSearch {
                arxiv_id: "2005.12345".to_owned(),
                search: url("https://inspirehep.net/literature?q=arxiv%3A2005.12345"),
            })
        );
        assert_eq!(
            rows[2].inspire,
            Some(InspireLink::DoiSearch(url(
                "https://inspirehep.net/literature?q=doi%3A10.1%2Fa%26b"
            )))
        );
        assert!(rows[3].arxiv.is_none() && rows[3].inspire.is_none());
    }
}
