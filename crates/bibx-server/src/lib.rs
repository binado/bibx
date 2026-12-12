//! The local arXiv server behind `bibx serve`: an authenticated JSON API and MCP over
//! Streamable HTTP on a loopback address, sharing one request scheduler.

mod discovery;
mod mcp;
mod termination;

use std::fmt::Write as _;
use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    path::PathBuf,
    sync::Arc,
};

use anyhow::{Context, bail};
use axum::{
    Json, Router,
    extract::{
        Path, Query, Request, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use bibx_arxiv::{
    Arxiv, ArxivId, AsyncArxiv, Scheduler, SchedulerError, SearchOptions, SortBy, SortOrder,
    metadata, validate_category,
};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use tokio::{net::TcpListener, sync::oneshot};

use discovery::Discovery;
use termination::Termination;

/// Where a running server can be reached.
pub struct Ready {
    /// The loopback address of the JSON API (`/v1`) and MCP (`/mcp`).
    pub address: SocketAddrV4,
    /// The user-private file holding the address and bearer token.
    pub discovery: PathBuf,
}

/// Serve until an interrupt, termination or hangup signal, calling `on_ready` once the
/// address and token are published. Open connections finish first; a second signal
/// stops at once. Fails if another server is already running.
pub fn serve(on_ready: impl FnOnce(&Ready)) -> anyhow::Result<()> {
    let discovery = Discovery::new()?;
    let Some(lease) = discovery.claim()? else {
        bail!(
            "a server is already running; see {}",
            discovery.path().display()
        );
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
            let SocketAddr::V4(address) = listener.local_addr()? else {
                unreachable!("bound an IPv4 address")
            };
            // Before publishing, so that whoever finds the server can also stop it.
            let termination = Termination::listen().context("handling termination signals")?;
            let endpoint = discovery::new_endpoint(address)?;
            let state = Service {
                scheduler: Scheduler::new(AsyncArxiv::new()?),
                authorization: format!("Bearer {}", endpoint.token).into(),
            };
            let app = Router::new()
                .route("/v1/papers", get(papers))
                .route("/v1/search", get(search))
                .route("/v1/feeds/{category}", get(feed))
                .route_service(
                    "/mcp",
                    mcp::service(state.scheduler.clone(), discovery.downloads_path()),
                )
                .fallback(|| async {
                    ApiError::new(StatusCode::NOT_FOUND, "not_found", "unknown route")
                })
                .method_not_allowed_fallback(|| async {
                    ApiError::new(
                        StatusCode::METHOD_NOT_ALLOWED,
                        "method_not_allowed",
                        "use GET",
                    )
                })
                .with_state(state.clone())
                .layer(middleware::from_fn_with_state(state.clone(), authenticate));
            lease.publish(&endpoint)?;
            on_ready(&Ready {
                address,
                discovery: discovery.path().to_owned(),
            });
            run_until_stopped(listener, app, state, termination).await
        })
}

#[derive(Clone)]
struct Service {
    scheduler: Scheduler,
    authorization: Arc<str>,
}

async fn authenticate(State(state): State<Service>, request: Request, next: Next) -> Response {
    let authorized = request
        .headers()
        .get(header::AUTHORIZATION)
        .is_some_and(|header| header.as_bytes() == state.authorization.as_bytes());
    if !authorized {
        return ApiError::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "bearer token required",
        )
        .into_response();
    }
    next.run(request).await
}

async fn run_until_stopped(
    listener: TcpListener,
    app: Router,
    state: Service,
    mut termination: Termination,
) -> anyhow::Result<()> {
    let (drain, draining) = oneshot::channel::<()>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async {
        let _ = draining.await;
    });
    let stop = async {
        termination.recv().await;
        state.scheduler.stop();
        let _ = drain.send(());
        termination.recv().await;
    };
    tokio::select! {
        result = async { server.await } => result.context("serving the arXiv API"),
        () = stop => bail!("stopped by a second signal while connections were still open"),
    }
}

#[derive(Deserialize)]
struct PaperParams {
    ids: String,
}

async fn papers(
    State(state): State<Service>,
    params: Result<Query<PaperParams>, QueryRejection>,
) -> Result<Json<Vec<metadata::Paper>>, ApiError> {
    let ids = query_params(params)?
        .ids
        .split(',')
        .map(str::parse)
        .collect::<bibx_arxiv::Result<Vec<ArxivId>>>()?;
    Ok(Json(get_papers(&state.scheduler, &ids).await?))
}

async fn get_papers(
    scheduler: &Scheduler,
    ids: &[ArxivId],
) -> Result<Vec<metadata::Paper>, ApiError> {
    let mut entries = Vec::new();
    for batch in ids.chunks(Arxiv::IDS_PER_REQUEST) {
        let papers = scheduler.paper_batch(batch.to_vec()).await?;
        entries.extend(papers.iter().cloned());
    }
    Ok(metadata::resolve_papers(ids, &entries)?)
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SearchParams {
    /// Native arXiv query, such as cat:cs.LG AND ti:diffusion.
    q: String,
    /// Zero-based result offset.
    #[serde(default)]
    start: u32,
    /// Maximum results to return, from 1 to 2000.
    #[serde(default = "default_limit")]
    #[schemars(range(min = 1, max = Arxiv::MAX_SEARCH_RESULTS))]
    limit: u16,
    /// Field to sort by. Defaults to relevance.
    #[serde(default)]
    sort_by: SearchSort,
    /// Sort direction. Defaults to desc.
    #[serde(default)]
    sort_order: SearchOrder,
}

fn default_limit() -> u16 {
    SearchOptions::DEFAULT_MAX_RESULTS
}

#[derive(Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum SearchSort {
    #[default]
    Relevance,
    Submitted,
    Updated,
}

#[derive(Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum SearchOrder {
    Asc,
    #[default]
    Desc,
}

async fn search(
    State(state): State<Service>,
    params: Result<Query<SearchParams>, QueryRejection>,
) -> Result<Response, ApiError> {
    let page = search_papers(&state.scheduler, query_params(params)?).await?;
    Ok(Json(page.as_ref()).into_response())
}

async fn search_papers(
    scheduler: &Scheduler,
    params: SearchParams,
) -> Result<Arc<metadata::SearchPage>, ApiError> {
    let opts = SearchOptions {
        max_results: params.limit,
        sort_by: match params.sort_by {
            SearchSort::Relevance => SortBy::Relevance,
            SearchSort::Submitted => SortBy::SubmittedDate,
            SearchSort::Updated => SortBy::LastUpdatedDate,
        },
        sort_order: match params.sort_order {
            SearchOrder::Asc => SortOrder::Ascending,
            SearchOrder::Desc => SortOrder::Descending,
        },
    };
    if params.q.trim().is_empty() {
        return Err(bibx_arxiv::Error::BlankQuery.into());
    }
    if !(1..=Arxiv::MAX_SEARCH_RESULTS).contains(&params.limit) {
        return Err(bibx_arxiv::Error::SearchLimit(params.limit).into());
    }
    Ok(scheduler.search(params.q, params.start, opts).await?)
}

async fn feed(
    State(state): State<Service>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Response, ApiError> {
    let Path(category) = path.map_err(|error| ApiError::invalid_input(error.body_text()))?;
    let feed = list_announcements(&state.scheduler, category).await?;
    Ok(Json(feed.as_ref()).into_response())
}

async fn list_announcements(
    scheduler: &Scheduler,
    category: String,
) -> Result<Arc<metadata::AnnouncementFeed>, ApiError> {
    validate_category(&category)?;
    Ok(scheduler.feed(category).await?)
}

fn query_params<T>(params: Result<Query<T>, QueryRejection>) -> Result<T, ApiError> {
    params
        .map(|Query(params)| params)
        .map_err(|error| ApiError::invalid_input(error.body_text()))
}

/// The JSON body of every error response.
#[derive(Clone, Debug, Serialize)]
struct ErrorResponse {
    code: String,
    message: String,
}

#[derive(Clone, Debug)]
struct ApiError {
    status: StatusCode,
    body: ErrorResponse,
}

impl ApiError {
    fn new(status: StatusCode, code: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            body: ErrorResponse {
                code: code.into(),
                message: message.into(),
            },
        }
    }

    fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid_input", message)
    }

    fn queue_full() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "queue_full",
            "the request queue is full",
        )
    }

    fn scheduler_stopped() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "scheduler_stopped",
            "the request scheduler stopped",
        )
    }

    fn upstream_timeout() -> Self {
        Self::new(
            StatusCode::GATEWAY_TIMEOUT,
            "upstream_timeout",
            "arXiv did not finish answering in time",
        )
    }

    fn unserializable(error: &serde_json::Error) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            format!("the result could not be serialized: {error}"),
        )
    }
}

impl From<SchedulerError> for ApiError {
    fn from(error: SchedulerError) -> Self {
        match error {
            SchedulerError::Upstream(error) => Self::upstream(&error),
            SchedulerError::QueueFull => Self::queue_full(),
            SchedulerError::Stopped => Self::scheduler_stopped(),
            SchedulerError::Timeout => Self::upstream_timeout(),
            error => Self::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                error.to_string(),
            ),
        }
    }
}

impl From<bibx_arxiv::Error> for ApiError {
    fn from(error: bibx_arxiv::Error) -> Self {
        Self::upstream(&error)
    }
}

impl ApiError {
    fn upstream(error: &bibx_arxiv::Error) -> Self {
        use bibx_arxiv::ErrorKind;

        let (status, code) = match error.kind() {
            ErrorKind::InvalidInput => (StatusCode::BAD_REQUEST, "invalid_input"),
            ErrorKind::PaperNotFound => (StatusCode::NOT_FOUND, "paper_not_found"),
            ErrorKind::SourceNotFound => (StatusCode::NOT_FOUND, "source_not_found"),
            ErrorKind::Throttled => (StatusCode::SERVICE_UNAVAILABLE, "upstream_throttled"),
            ErrorKind::TooLarge => (StatusCode::BAD_GATEWAY, "too_large"),
            ErrorKind::UnexpectedContent => (StatusCode::BAD_GATEWAY, "unexpected_content"),
            ErrorKind::Upstream => (StatusCode::BAD_GATEWAY, "upstream_failure"),
            ErrorKind::Local => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
        };
        let mut message = error.to_string();
        let mut source = std::error::Error::source(error);
        while let Some(cause) = source {
            let _ = write!(message, ": {cause}");
            source = cause.source();
        }
        Self::new(status, code, message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body)).into_response()
    }
}
