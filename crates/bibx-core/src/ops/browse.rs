use std::cmp::Reverse;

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

/// One recovered entry with its decoded display values and optional provider links.
#[derive(Debug)]
pub struct Paper {
    pub key: String,
    pub title: String,
    pub authors: String,
    pub year: String,
    pub arxiv: Option<Url>,
    pub inspire: Option<Url>,
    key_folded: String,
    title_folded: String,
    authors_folded: String,
    first_author: Option<String>,
    date: Option<(u16, u8, u8)>,
}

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
            let year = field("year")
                .map(|v| v.raw().to_owned())
                .unwrap_or_default();
            let date = field("date")
                .and_then(|v| parse_date(v.raw()))
                .or_else(|| parse_year(&year).map(|year| (year, 0, 0)));
            let year = if year.is_empty() {
                date.map(|(year, _, _)| format!("{year:04}"))
                    .unwrap_or_default()
            } else {
                year
            };
            let url = field("url").and_then(|v| Identifier::from_url(v.raw()).ok());
            let eprint = field("eprint").map(|v| normalize_eprint(v.raw()));
            let doi = field("doi").map(|v| normalize_doi(v.raw()));
            let (arxiv, inspire) = links(url.as_ref(), eprint.as_deref(), doi.as_deref());
            let key = entry.key.value.to_owned();
            Paper {
                key_folded: key.to_lowercase(),
                title_folded: title.to_lowercase(),
                authors_folded: authors.to_lowercase(),
                first_author: first_author
                    .filter(|name| !name.is_empty())
                    .map(|name| name.to_lowercase()),
                key,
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
    /// Indexes of the matching papers, ordered by the selected sort with ties in file order.
    pub fn visible(&self, query: &str, sort: Sort) -> Vec<usize> {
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
        let paper = |id: &usize| &self.papers[*id];
        match sort {
            Sort::File => {}
            Sort::Key => ids.sort_by_key(|id| &paper(id).key_folded),
            Sort::Date => ids.sort_by_key(|id| (paper(id).date.is_none(), Reverse(paper(id).date))),
            Sort::Title => ids.sort_by_key(|id| {
                let title = &paper(id).title_folded;
                (title.is_empty(), title)
            }),
            Sort::FirstAuthor => ids.sort_by_key(|id| {
                let author = &paper(id).first_author;
                (author.is_none(), author)
            }),
        }
        ids
    }
}

fn parse_year(value: &str) -> Option<u16> {
    (value.len() == 4 && value.bytes().all(|b| b.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

fn parse_date(value: &str) -> Option<(u16, u8, u8)> {
    let mut parts = value.split('-');
    let year = parse_year(parts.next()?)?;
    let part = |value: &str, max| {
        let number: u8 = value.parse().ok()?;
        (value.len() == 2
            && value.bytes().all(|b| b.is_ascii_digit())
            && (1..=max).contains(&number))
        .then_some(number)
    };
    let month = match parts.next() {
        Some(month) => part(month, 12)?,
        None => return Some((year, 0, 0)),
    };
    let day = match parts.next() {
        Some(day) => part(day, 31)?,
        None => return Some((year, month, 0)),
    };
    parts.next().is_none().then_some((year, month, day))
}

fn links(
    url: Option<&Identifier>,
    eprint: Option<&str>,
    doi: Option<&str>,
) -> (Option<Url>, Option<Url>) {
    let from_url = |kind| url.filter(|id| id.kind() == kind).map(Identifier::value);
    let arxiv_id = eprint
        .filter(|id| is_arxiv_id(id))
        .or_else(|| from_url(Kind::Eprint));
    let arxiv = arxiv_id.and_then(|id| Url::parse(&format!("https://arxiv.org/abs/{id}")).ok());
    let inspire = if let Some(id) = from_url(Kind::Inspire) {
        Url::parse(&format!("https://inspirehep.net/literature/{id}")).ok()
    } else {
        arxiv_id
            .map(|id| format!("arxiv:{id}"))
            .or_else(|| {
                doi.filter(|doi| !doi.is_empty())
                    .map(|doi| format!("doi:{doi}"))
            })
            .map(|query| {
                let mut url =
                    Url::parse("https://inspirehep.net/literature").expect("valid INSPIRE URL");
                url.query_pairs_mut().append_pair("q", &query);
                url
            })
    };
    (arxiv, inspire)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(src: &str) -> Bibliography {
        browse(&BibFile::from_source("refs.bib", src.to_owned()))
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
        assert_eq!(bib.visible("BETA &", Sort::File), [0, 2]);
        assert_eq!(bib.visible("MÜLLER", Sort::File), [2]);
        assert_eq!(bib.visible("BLANK", Sort::File), [3]);
        assert!(bib.visible("missing", Sort::File).is_empty());
        assert_eq!(bib.visible("", Sort::File), [0, 1, 2, 3]);
        assert_eq!(bib.visible("", Sort::Key), [1, 3, 0, 2]);
        assert_eq!(bib.visible("", Sort::Date), [2, 0, 1, 3]);
        assert_eq!(bib.visible("", Sort::Title), [1, 0, 2, 3]);
        assert_eq!(bib.visible("", Sort::FirstAuthor), [1, 2, 0, 3]);
    }

    #[test]
    fn provider_links_prefer_known_records_and_encode_search() {
        let bib = project(
            r#"
            @article{local, eprint = {arXiv:hep-th/9711200v2}, url = {http://inspirehep.net/literature/451647?old=1}}
            @article{arxiv, url = {https://arxiv.org/pdf/2005.12345v2.pdf}, doi = {10.1/other}}
            @article{doi, eprint = {other}, doi = {https://doi.org/10.1/A&B}}
            @misc{unavailable, url = {https://example.com/paper}}
        "#,
        );
        let rows = &bib.papers;
        assert_eq!(
            rows[0].arxiv.as_ref().unwrap().as_str(),
            "https://arxiv.org/abs/hep-th/9711200"
        );
        assert_eq!(
            rows[0].inspire.as_ref().unwrap().as_str(),
            "https://inspirehep.net/literature/451647"
        );
        assert_eq!(
            rows[1].arxiv.as_ref().unwrap().as_str(),
            "https://arxiv.org/abs/2005.12345"
        );
        assert_eq!(
            rows[1].inspire.as_ref().unwrap().query(),
            Some("q=arxiv%3A2005.12345")
        );
        assert_eq!(
            rows[2].inspire.as_ref().unwrap().query(),
            Some("q=doi%3A10.1%2Fa%26b")
        );
        assert!(rows[3].arxiv.is_none() && rows[3].inspire.is_none());
    }
}
