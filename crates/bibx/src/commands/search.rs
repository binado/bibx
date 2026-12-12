use bibx_arxiv::{
    Arxiv, Error, Query, QueryResult, SearchOptions, SortBy, SortOrder, validate_category,
};
use clap::{ArgGroup, Args, ValueEnum, value_parser};

use super::papers::write_list;

/// Search arXiv, or list a category's latest announcements with `--feed`.
///
/// A query uses native arXiv syntax, such as 'cat:cs.LG AND ti:diffusion':
/// <https://info.arxiv.org/help/api/user-manual.html#51-details-of-query-construction>
///
/// Text output lists each paper with an ID you can pass to `get` or `add`: as a table in
/// a terminal, otherwise as tab-separated lines (`ID`, title and, for a feed, the kind of
/// announcement). `-i` browses the results in an interactive terminal instead.
#[derive(Debug, Args)]
#[command(group(ArgGroup::new("source").required(true).args(["query", "feed"])))]
pub struct SearchArgs {
    /// arXiv search expression.
    #[arg(value_parser = non_blank)]
    query: Option<String>,

    /// List the latest announcements in an arXiv category, such as astro-ph.CO.
    #[arg(long, value_name = "CATEGORY", value_parser = category)]
    feed: Option<String>,

    /// Maximum number of results (1–2000).
    #[arg(long, conflicts_with = "feed", default_value_t = SearchOptions::DEFAULT_MAX_RESULTS, value_parser = value_parser!(u16).range(1..=i64::from(Arxiv::MAX_SEARCH_RESULTS)))]
    limit: u16,

    /// Rank matches by relevance, first submission, or latest revision.
    #[arg(long, conflicts_with = "feed", value_enum, default_value = "relevance")]
    sort_by: SearchSort,

    /// Direction of the sort.
    #[arg(long, conflicts_with = "feed", value_enum, default_value = "desc")]
    sort_order: SearchOrder,

    /// Print an array of results as JSON.
    #[arg(long)]
    json: bool,

    /// Browse the results in the interactive terminal browser.
    #[arg(short, long, conflicts_with = "json")]
    interactive: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum SearchSort {
    Relevance,
    Submitted,
    Updated,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum SearchOrder {
    Asc,
    Desc,
}

fn non_blank(query: &str) -> Result<String, Error> {
    if query.trim().is_empty() {
        return Err(Error::BlankQuery);
    }
    Ok(query.to_owned())
}

fn category(value: &str) -> Result<String, Error> {
    validate_category(value)?;
    Ok(value.to_owned())
}

impl SearchArgs {
    fn query(self) -> Query {
        let Some(query) = self.query else {
            let category = self.feed.expect("clap requires a query or --feed");
            return Query::Feed { category };
        };
        Query::Search {
            query,
            opts: SearchOptions {
                max_results: self.limit,
                sort_by: match self.sort_by {
                    SearchSort::Relevance => SortBy::Relevance,
                    SearchSort::Submitted => SortBy::SubmittedDate,
                    SearchSort::Updated => SortBy::LastUpdatedDate,
                },
                sort_order: match self.sort_order {
                    SearchOrder::Asc => SortOrder::Ascending,
                    SearchOrder::Desc => SortOrder::Descending,
                },
            },
        }
    }
}

pub fn run(args: SearchArgs) -> anyhow::Result<()> {
    let json = args.json;
    let interactive = args.interactive;
    let query = args.query();
    if interactive {
        return super::interactive(query);
    }
    match Arxiv::new().list(&query)? {
        QueryResult::Papers(papers) => write_list(&papers, json, ["ID", "Title"], |paper| {
            [paper.id.as_str(), &paper.title]
        }),
        QueryResult::Announcements(entries) => {
            write_list(&entries, json, ["ID", "Title", "Kind"], |entry| {
                [entry.id.as_str(), &entry.title, entry.kind.as_str()]
            })
        }
    }
}
