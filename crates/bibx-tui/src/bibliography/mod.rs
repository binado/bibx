//! The interactive bibliography browser launched by `bibx`.

mod platform;

use std::io::{self, IsTerminal};
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;
use std::{panic, thread};

use anyhow::{Context, ensure};
use bibx_core::BibFile;
use bibx_core::ops::browse::{Bibliography, Direction, InspireLink, Paper, Sort, browse};
use crossterm::cursor::Show;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use ratatui::{Frame, Terminal};
use url::Url;

/// Title, details and the blank line below them.
const ENTRY_HEIGHT: u16 = 3;

/// How often a pending record lookup is checked while no keys arrive.
const LOOKUP_POLL: Duration = Duration::from_millis(100);

/// The order of the fields in the sort menu.
const SORTS: [Sort; 5] = [
    Sort::File,
    Sort::Key,
    Sort::Date,
    Sort::Title,
    Sort::FirstAuthor,
];

fn sort_label(sort: Sort) -> &'static str {
    match sort {
        Sort::File => "File order",
        Sort::Key => "Key",
        Sort::Date => "Date",
        Sort::Title => "Title",
        Sort::FirstAuthor => "First author",
    }
}

/// Browse the bibliography at `path` until the user quits. The UI is drawn on stderr, so
/// stdin and stderr must be terminals.
pub fn run(path: &Path) -> anyhow::Result<()> {
    ensure!(
        io::stdin().is_terminal() && io::stderr().is_terminal(),
        "the bibliography browser requires an interactive terminal on stdin and stderr"
    );
    let file = BibFile::load(path)?;
    let filename = file
        .path
        .file_name()
        .unwrap_or(file.path.as_os_str())
        .to_string_lossy();
    let mut app = Browser::new(browse(&file));
    let mut platform = platform::Desktop;

    terminal::enable_raw_mode().context("enabling raw mode for browse")?;
    let _screen = Screen;
    restore_on_panic();
    let mut stderr = io::stderr();
    execute!(stderr, EnterAlternateScreen).context("entering the alternate screen")?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stderr))?;
    loop {
        app.finish_lookup(&mut platform);
        terminal.draw(|frame| app.draw(frame, &filename))?;
        if app.lookup.is_some() && !event::poll(LOOKUP_POLL)? {
            continue;
        }
        if let Event::Key(key) = event::read()?
            && app.key(key, &mut platform).is_break()
        {
            return Ok(());
        }
    }
}

struct Screen;

impl Drop for Screen {
    fn drop(&mut self) {
        // The panic hook has already restored. Doing it again can move the cursor back over
        // the panic message.
        if !thread::panicking() {
            restore();
        }
    }
}

fn restore() {
    let _ = terminal::disable_raw_mode();
    let _ = execute!(io::stderr(), LeaveAlternateScreen);
    let _ = execute!(io::stderr(), Show);
}

/// Restores the terminal before a panic is reported, so that the message stays on screen.
/// A panic on another thread leaves the browser running, so it prints nothing over it.
fn restore_on_panic() {
    let ui = thread::current().id();
    let report = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if thread::current().id() == ui {
            restore();
            report(info);
        }
    }));
}

enum Mode {
    List {
        /// A first `g` that a second one would complete.
        pending_g: bool,
    },
    Filter {
        before: String,
        selected: Option<usize>,
    },
    Sort(SortChoice),
}

impl Mode {
    const LIST: Self = Self::List { pending_g: false };
}

#[derive(Clone, Copy)]
struct SortChoice {
    field: Sort,
    direction: Direction,
}

impl SortChoice {
    fn new(field: Sort) -> Self {
        Self {
            field,
            direction: field.default_direction(),
        }
    }

    /// The choice after `key` moves through the menu. A new field starts in its default
    /// direction.
    fn moved(self, key: KeyCode) -> Self {
        let index = SORTS.iter().position(|&sort| sort == self.field);
        let field = SORTS[moved(index.unwrap_or_default(), SORTS.len(), key)];
        if field == self.field {
            self
        } else {
            Self::new(field)
        }
    }

    fn direction_label(self) -> &'static str {
        match self.direction {
            Direction::Ascending => "asc",
            Direction::Descending => "desc",
        }
    }
}

/// An INSPIRE record lookup that has not been answered yet.
struct Lookup {
    key: String,
    arxiv_id: String,
    search: Url,
    record: platform::RecordUrl,
}

struct Browser {
    bib: Bibliography,
    mode: Mode,
    query: String,
    sort: SortChoice,
    visible: Vec<usize>,
    list: ListState,
    status: Option<String>,
    lookup: Option<Lookup>,
}

impl Browser {
    fn new(bib: Bibliography) -> Self {
        let mut app = Self {
            bib,
            mode: Mode::LIST,
            query: String::new(),
            sort: SortChoice::new(Sort::File),
            visible: Vec::new(),
            list: ListState::default(),
            status: None,
            lookup: None,
        };
        app.refresh(None);
        app
    }

    fn selected_id(&self) -> Option<usize> {
        self.list.selected().map(|index| self.visible[index])
    }

    fn refresh(&mut self, preferred: Option<usize>) {
        self.visible = self
            .bib
            .visible(&self.query, self.sort.field, self.sort.direction);
        let selected = preferred
            .and_then(|id| self.visible.iter().position(|&visible| visible == id))
            .or_else(|| (!self.visible.is_empty()).then_some(0));
        self.list.select(selected);
    }

    fn key(&mut self, key: KeyEvent, desktop: &mut impl platform::Actions) -> ControlFlow<()> {
        if key.kind == KeyEventKind::Release {
            return ControlFlow::Continue(());
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return ControlFlow::Break(());
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            if let Mode::List { pending_g } = &mut self.mode {
                *pending_g = false;
            }
            return ControlFlow::Continue(());
        }
        match (&self.mode, key.code) {
            (Mode::List { .. }, KeyCode::Char('s')) | (Mode::Sort(_), _) => {}
            _ => self.status = None,
        }
        let selected = self.selected_id();
        match &mut self.mode {
            Mode::List { pending_g } => {
                let pending_g = std::mem::take(pending_g);
                return self.list_key(key.code, pending_g, selected, desktop);
            }
            Mode::Filter {
                before,
                selected: original,
            } => match key.code {
                KeyCode::Enter => self.mode = Mode::LIST,
                KeyCode::Esc => {
                    self.query = std::mem::take(before);
                    let original = *original;
                    self.mode = Mode::LIST;
                    self.refresh(original);
                }
                KeyCode::Backspace => {
                    self.query.pop();
                    self.refresh(selected);
                }
                KeyCode::Char(ch) => {
                    self.query.push(ch);
                    self.refresh(selected);
                }
                _ => {}
            },
            Mode::Sort(choice) => match key.code {
                KeyCode::Enter => {
                    self.sort = *choice;
                    self.mode = Mode::LIST;
                    self.refresh(selected);
                }
                KeyCode::Esc => self.mode = Mode::LIST,
                KeyCode::Char('d') => choice.direction = choice.direction.reversed(),
                code => {
                    let code = match code {
                        KeyCode::Left => KeyCode::Up,
                        KeyCode::Right => KeyCode::Down,
                        code => code,
                    };
                    *choice = choice.moved(code);
                }
            },
        }
        ControlFlow::Continue(())
    }

    fn list_key(
        &mut self,
        code: KeyCode,
        pending_g: bool,
        selected: Option<usize>,
        desktop: &mut impl platform::Actions,
    ) -> ControlFlow<()> {
        match code {
            KeyCode::Char('q') => return ControlFlow::Break(()),
            KeyCode::Char('/') => {
                self.mode = Mode::Filter {
                    before: self.query.clone(),
                    selected,
                };
            }
            KeyCode::Char('s') => self.mode = Mode::Sort(self.sort),
            _ => {
                let Some(id) = selected else {
                    return ControlFlow::Continue(());
                };
                let paper = &self.bib.papers[id];
                match code {
                    KeyCode::Char('g') if pending_g => self.list.select(Some(0)),
                    KeyCode::Char('g') => self.mode = Mode::List { pending_g: true },
                    KeyCode::Char('G') => self.list.select(Some(self.visible.len() - 1)),
                    KeyCode::Char('y') | KeyCode::Enter => match desktop.copy(&paper.key) {
                        Ok(()) if code == KeyCode::Enter => return ControlFlow::Break(()),
                        Ok(()) => self.status = Some(format!("Copied {}", paper.key)),
                        Err(err) => self.status = Some(format!("Could not copy key: {err:#}")),
                    },
                    KeyCode::Char('Y') => {
                        self.status = Some(match desktop.copy(&paper.raw) {
                            Ok(()) => format!("Copied entry {}", paper.key),
                            Err(err) => format!("Could not copy entry: {err:#}"),
                        });
                    }
                    KeyCode::Char('a') => {
                        self.status = Some(open_provider(
                            desktop,
                            "arXiv",
                            paper.arxiv.as_ref().map(url::Url::as_str),
                        ));
                    }
                    KeyCode::Char('i') => self.open_inspire(id, desktop),
                    _ => {
                        let index = self.list.selected().unwrap_or_default();
                        self.list
                            .select(Some(moved(index, self.visible.len(), code)));
                    }
                }
            }
        }
        ControlFlow::Continue(())
    }

    fn open_inspire(&mut self, id: usize, desktop: &mut impl platform::Actions) {
        if self.lookup.is_some() {
            return;
        }
        let paper = &self.bib.papers[id];
        let (arxiv_id, search) = match &paper.inspire {
            Some(InspireLink::ArxivSearch { arxiv_id, search }) => (arxiv_id, search),
            Some(InspireLink::Record(url) | InspireLink::DoiSearch(url)) => {
                self.status = Some(open_provider(desktop, "INSPIRE", Some(url.as_str())));
                return;
            }
            None => {
                self.status = Some(open_provider(desktop, "INSPIRE", None));
                return;
            }
        };
        match desktop.inspire_record_url(arxiv_id) {
            Ok(record) => {
                self.lookup = Some(Lookup {
                    key: paper.key.clone(),
                    arxiv_id: arxiv_id.clone(),
                    search: search.clone(),
                    record,
                });
            }
            Err(err) => {
                let reason = format!("{err:#}");
                self.status = Some(open_search(desktop, &paper.key, search, &reason));
            }
        }
    }

    /// Opens the browser once the pending record lookup has been answered.
    fn finish_lookup(&mut self, desktop: &mut impl platform::Actions) {
        let Some(lookup) = &self.lookup else {
            return;
        };
        let answer = match lookup.record.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("the lookup stopped")),
        };
        self.status = Some(match answer {
            Ok(record) => open_provider(desktop, "INSPIRE", Some(record.as_str())),
            Err(err) => {
                let reason = match err.downcast_ref() {
                    Some(bibx_core::Error::NotFound(_)) => {
                        format!("INSPIRE has no record for arXiv:{}", lookup.arxiv_id)
                    }
                    _ => format!("{err:#}"),
                };
                open_search(desktop, &lookup.key, &lookup.search, &reason)
            }
        });
        self.lookup = None;
    }

    // Layout is one top-to-bottom pass over the frame.
    #[allow(clippy::too_many_lines)]
    fn draw(&mut self, frame: &mut Frame<'_>, filename: &str) {
        let skipped = self.bib.skipped;
        let warning = u16::from(skipped > 0);
        let width = frame.area().width;
        let pending = self
            .lookup
            .as_ref()
            .map(|lookup| format!("Looking up the INSPIRE record for {}…", lookup.key));
        let message = wrapped(
            self.status
                .as_deref()
                .or(pending.as_deref())
                .unwrap_or_default(),
            width,
        );
        let mut list_keys = shortcut_lines(
            &[
                ("↑/↓ j/k", "move"),
                ("gg/G", "jump"),
                ("/", "filter"),
                ("s", "sort"),
                ("y", "key"),
                ("Y", "entry"),
            ],
            width,
        );
        list_keys.extend(shortcut_lines(
            &[
                ("Enter", "copy & exit"),
                ("a", "arXiv"),
                ("i", "INSPIRE"),
                ("q", "quit"),
            ],
            width,
        ));
        let sort_keys = shortcut_lines(
            &[
                ("←/→ ↑/↓ j/k", "field"),
                ("d", "toggle order"),
                ("Enter", "apply"),
                ("Esc", "cancel"),
            ],
            width,
        );
        // One entry stays visible: the message and then the guide give up their lines first.
        // The header and filter take the other two rows.
        let spare = frame
            .area()
            .height
            .saturating_sub(2 + warning + ENTRY_HEIGHT);
        let message_height = height(message.len()).min(spare.saturating_sub(1)).max(1);
        let guide_height = height(list_keys.len().max(1 + sort_keys.len()))
            .min(spare.saturating_sub(message_height))
            .max(1);
        let keys = match self.mode {
            Mode::Filter { .. } => {
                shortcut_lines(&[("Enter", "apply filter"), ("Esc", "cancel")], width)
            }
            Mode::Sort(choice) => {
                let field = Line::from(vec![
                    Span::raw("Sort by  "),
                    Span::styled(sort_label(choice.field), accent_style()),
                    Span::raw(format!(" ({})", choice.direction_label())),
                ]);
                std::iter::once(field).chain(sort_keys).collect()
            }
            Mode::List { .. } => list_keys,
        };
        let [header, warning_area, filter, body, status, guide] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(warning),
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(message_height),
            Constraint::Length(guide_height),
        ])
        .areas(frame.area());
        frame.render_widget(
            Paragraph::new(format!(
                "{filename}  ·  {}/{} papers  ·  {} ({})",
                self.visible.len(),
                self.bib.papers.len(),
                sort_label(self.sort.field),
                self.sort.direction_label(),
            )),
            header,
        );
        if skipped > 0 {
            frame.render_widget(
                Paragraph::new(format!(
                    "Skipped malformed entries ({skipped}). Run bibx check for details."
                )),
                warning_area,
            );
        }
        match self.mode {
            Mode::Filter { .. } => {
                frame.render_widget(Paragraph::new(format!("/{}▏", self.query)), filter);
            }
            Mode::List { .. } | Mode::Sort(_) => {
                if !self.query.is_empty() {
                    frame.render_widget(Paragraph::new(format!("Filter: {}", self.query)), filter);
                }
            }
        }
        if self.visible.is_empty() {
            let message = if self.bib.papers.is_empty() {
                "No entries"
            } else {
                "No matching papers"
            };
            frame.render_widget(Paragraph::new(message), body);
        } else {
            let entries = self
                .visible
                .iter()
                .map(|&id| paper_item(&self.bib.papers[id], body.height));
            let list = List::new(entries).highlight_style(accent_style());
            frame.render_stateful_widget(list, body, &mut self.list);
        }
        frame.render_widget(Paragraph::new(message), status);
        frame.render_widget(Paragraph::new(keys), guide);
    }
}

fn height(lines: usize) -> u16 {
    u16::try_from(lines).unwrap_or(u16::MAX)
}

/// Breaks at the exact width, so that the line count is known and no text is cut off.
fn wrapped(text: &str, width: u16) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for source in text.lines() {
        let mut line = String::new();
        let mut used = 0;
        for ch in source.chars() {
            let columns = Span::raw(ch.to_string()).width();
            if used + columns > usize::from(width) && !line.is_empty() {
                lines.push(Line::from(std::mem::take(&mut line)));
                used = 0;
            }
            line.push(ch);
            used += columns;
        }
        lines.push(Line::from(line));
    }
    lines
}

fn shortcut_lines<'a>(shortcuts: &[(&'a str, &'a str)], width: u16) -> Vec<Line<'a>> {
    let mut lines = Vec::new();
    let mut line = Line::default();
    for &(key, action) in shortcuts {
        let key = Span::styled(key, accent_style());
        let action = Span::raw(action);
        if !line.spans.is_empty() {
            if line.width() + key.width() + action.width() + 3 > usize::from(width) {
                lines.push(std::mem::take(&mut line));
            } else {
                line.push_span("  ");
            }
        }
        line.push_span(key);
        line.push_span(" ");
        line.push_span(action);
    }
    lines.push(line);
    lines
}

fn accent_style() -> Style {
    Style::default().fg(Color::Cyan)
}

/// The list skips an item taller than its area, so lines that cannot fit are dropped.
fn paper_item(paper: &Paper, available: u16) -> ListItem<'_> {
    let title = if paper.title.is_empty() {
        "(Untitled)"
    } else {
        &paper.title
    };
    let mut details = Vec::new();
    for value in [&paper.authors, &paper.year, &paper.key] {
        if !value.is_empty() {
            if !details.is_empty() {
                details.push(Span::raw(" · "));
            }
            details.push(Span::raw(value.as_str()));
        }
    }
    let mut lines = vec![Line::from(title), Line::from(details), Line::default()];
    lines.truncate(usize::from(available));
    ListItem::new(Text::from(lines)).style(Style::default().add_modifier(Modifier::BOLD))
}

fn moved(index: usize, len: usize, key: KeyCode) -> usize {
    match key {
        KeyCode::Up | KeyCode::Char('k') => index.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => (index + 1).min(len - 1),
        _ => index,
    }
}

fn open_provider(desktop: &mut impl platform::Actions, name: &str, url: Option<&str>) -> String {
    match url {
        None => format!("No {name} link for this paper"),
        Some(url) => match desktop.open(url) {
            Ok(()) => format!("Opened {name}"),
            Err(err) => format!("Could not open {name} at {url}\n{err:#}"),
        },
    }
}

fn open_search(desktop: &mut impl platform::Actions, key: &str, url: &Url, reason: &str) -> String {
    let opened = open_provider(desktop, "INSPIRE search", Some(url.as_str()));
    format!("{opened}\nRecord lookup for {key} failed: {reason}")
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use bibx_core::Identifier;
    use ratatui::backend::TestBackend;

    use super::*;

    #[derive(Default)]
    struct FakeDesktop {
        copied: Vec<String>,
        opened: Vec<String>,
        lookups: Vec<String>,
        answers: Vec<mpsc::Sender<anyhow::Result<Url>>>,
        fail: bool,
    }

    impl platform::Actions for FakeDesktop {
        fn copy(&mut self, text: &str) -> anyhow::Result<()> {
            ensure!(!self.fail, "clipboard unavailable");
            self.copied.push(text.to_owned());
            Ok(())
        }

        fn open(&mut self, url: &str) -> anyhow::Result<()> {
            ensure!(!self.fail, "browser unavailable");
            self.opened.push(url.to_owned());
            Ok(())
        }

        fn inspire_record_url(&mut self, arxiv_id: &str) -> anyhow::Result<platform::RecordUrl> {
            self.lookups.push(arxiv_id.to_owned());
            let (answer, record) = mpsc::channel();
            self.answers.push(answer);
            Ok(record)
        }
    }

    fn browser() -> Browser {
        let src = r"
            @article{Exact:Key, title = {Beta}, author = {Ada Zulu}}
            @article{Exact:Key, title = {Alpha}, author = {Juan Brown},
                eprint = {2005.12345}, url = {https://inspirehep.net/literature/451647}}
        ";
        Browser::new(browse(&BibFile::from_source("refs.bib", src.to_owned())))
    }

    fn key(app: &mut Browser, desktop: &mut FakeDesktop, code: KeyCode) -> bool {
        app.key(KeyEvent::new(code, KeyModifiers::NONE), desktop)
            .is_break()
    }

    #[test]
    fn sort_and_filter_preserve_entry_identity() {
        use KeyCode::{Char, Down, Enter, Esc};

        let mut app = browser();
        let mut desktop = FakeDesktop::default();
        for code in [Down, Char('s'), Down, Down, Down, Enter] {
            assert!(!key(&mut app, &mut desktop, code));
        }
        assert_eq!(app.visible, [1, 0]);
        assert_eq!(app.selected_id(), Some(1));

        for code in [Char('s'), Char('d'), Esc] {
            assert!(!key(&mut app, &mut desktop, code));
        }
        assert_eq!(app.visible, [1, 0]);
        for code in [Char('s'), Char('d'), Enter] {
            assert!(!key(&mut app, &mut desktop, code));
        }
        assert_eq!(app.visible, [0, 1]);
        assert_eq!(app.selected_id(), Some(1));

        assert!(!key(&mut app, &mut desktop, Char('g')));
        assert_eq!(app.selected_id(), Some(1));
        assert!(!key(&mut app, &mut desktop, Char('g')));
        assert_eq!(app.selected_id(), Some(0));

        for code in [Char('/'), Char('b'), Char('r'), Enter] {
            assert!(!key(&mut app, &mut desktop, code));
        }
        assert_eq!(app.visible, [1]);
        assert_eq!(app.selected_id(), Some(1));

        for code in [Char('/'), Char('x')] {
            assert!(!key(&mut app, &mut desktop, code));
        }
        assert_eq!(app.visible.as_slice(), [] as [usize; 0]);
        assert_eq!(app.selected_id(), None);
        assert!(!key(&mut app, &mut desktop, Esc));
        assert_eq!(app.visible, [1]);
        assert_eq!(app.selected_id(), Some(1));
    }

    #[test]
    fn actions_preserve_selection_and_enter_exits_only_after_copy() {
        use KeyCode::{Char, Enter};

        let mut app = browser();
        let mut desktop = FakeDesktop::default();
        assert!(!key(&mut app, &mut desktop, Char('a')));
        assert_eq!(app.status.as_deref(), Some("No arXiv link for this paper"));
        assert!(!key(&mut app, &mut desktop, Char('G')));
        for code in [Char('y'), Char('Y'), Char('a'), Char('i')] {
            assert!(!key(&mut app, &mut desktop, code));
            assert_eq!(app.selected_id(), Some(1));
        }
        let entry = "@article{Exact:Key, title = {Alpha}, author = {Juan Brown},\n                eprint = {2005.12345}, url = {https://inspirehep.net/literature/451647}}";
        assert_eq!(desktop.copied, ["Exact:Key", entry]);
        assert_eq!(
            desktop.opened,
            [
                "https://arxiv.org/abs/2005.12345",
                "https://inspirehep.net/literature/451647",
            ]
        );
        assert_eq!(desktop.lookups.as_slice(), [] as [String; 0]);

        desktop.fail = true;
        assert!(!key(&mut app, &mut desktop, Char('i')));
        assert!(
            app.status
                .as_deref()
                .unwrap()
                .contains("browser unavailable")
        );
        assert!(!key(&mut app, &mut desktop, Enter));
        assert!(
            app.status
                .as_deref()
                .unwrap()
                .contains("clipboard unavailable")
        );
        desktop.fail = false;
        assert!(key(&mut app, &mut desktop, Enter));
        assert_eq!(desktop.copied, ["Exact:Key", entry, "Exact:Key"]);
    }

    fn unresolved() -> Browser {
        let src = "@misc{paper, eprint={hep-th/9711200v2}}".to_owned();
        Browser::new(browse(&BibFile::from_source("refs.bib", src)))
    }

    fn screen(app: &mut Browser, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame, "refs.bib")).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    const SEARCH: &str = "https://inspirehep.net/literature?q=arxiv%3Ahep-th%2F9711200";

    #[test]
    fn inspire_lookup_stays_pending_until_answered() {
        use KeyCode::Char;

        let mut app = unresolved();
        let mut desktop = FakeDesktop::default();
        assert!(!key(&mut app, &mut desktop, Char('i')));
        app.finish_lookup(&mut desktop);
        for code in [Char('j'), Char('i')] {
            assert!(!key(&mut app, &mut desktop, code));
        }
        assert_eq!(desktop.lookups, ["hep-th/9711200"]);
        assert_eq!(desktop.opened.as_slice(), [] as [String; 0]);
        assert!(screen(&mut app, 80, 12).contains("Looking up the INSPIRE record for paper"));

        let record_url = "https://inspirehep.net/literature/451647";
        desktop.answers[0]
            .send(Ok(Url::parse(record_url).unwrap()))
            .unwrap();
        app.finish_lookup(&mut desktop);
        assert_eq!(desktop.opened, [record_url]);
        assert_eq!(app.status.as_deref(), Some("Opened INSPIRE"));
        assert!(app.lookup.is_none());
    }

    #[test]
    fn failed_inspire_lookup_opens_search_and_says_why() {
        let missing = bibx_core::Error::NotFound(Identifier::parse("eprint:hep-th/9711200"));
        for (error, reason) in [
            (
                bibx_core::Error::RateLimited.into(),
                "INSPIRE rate limit reached (15 requests per 5 s); retry in at least 5 s",
            ),
            (
                bibx_core::Error::Network("timed out".into()).into(),
                "network error: timed out",
            ),
            (
                anyhow::Error::from(missing),
                "INSPIRE has no record for arXiv:hep-th/9711200",
            ),
        ] {
            let mut app = unresolved();
            let mut desktop = FakeDesktop::default();
            assert!(!key(&mut app, &mut desktop, KeyCode::Char('i')));
            desktop.answers[0].send(Err(error)).unwrap();
            app.finish_lookup(&mut desktop);
            assert_eq!(desktop.opened, [SEARCH]);
            assert_eq!(
                app.status,
                Some(format!(
                    "Opened INSPIRE search\nRecord lookup for paper failed: {reason}"
                ))
            );
        }
    }

    #[test]
    fn abandoned_inspire_lookup_opens_search() {
        let mut app = unresolved();
        let mut desktop = FakeDesktop::default();
        assert!(!key(&mut app, &mut desktop, KeyCode::Char('i')));
        desktop.answers.clear();
        app.finish_lookup(&mut desktop);
        assert_eq!(desktop.opened, [SEARCH]);
        assert!(app.lookup.is_none());
    }

    #[test]
    fn selected_paper_stays_visible_on_small_screens() {
        for status in [None, Some("a long message ".repeat(20))] {
            for (width, height) in [(80, 5), (80, 6), (80, 7), (30, 10), (40, 12)] {
                let mut app = browser();
                let mut desktop = FakeDesktop::default();
                assert!(!key(&mut app, &mut desktop, KeyCode::Char('G')));
                app.status.clone_from(&status);
                let screen = screen(&mut app, width, height);
                assert!(screen.contains("Alpha"), "{width}x{height}: {screen}");
            }
        }
    }

    #[test]
    fn long_status_messages_are_shown_in_full() {
        let mut app = browser();
        let url = format!("https://inspirehep.net/literature?q={}", "a".repeat(100));
        let mut desktop = FakeDesktop {
            fail: true,
            ..Default::default()
        };
        app.status = Some(open_provider(&mut desktop, "INSPIRE", Some(&url)));
        let mut terminal = Terminal::new(TestBackend::new(40, 16)).unwrap();
        terminal.draw(|frame| app.draw(frame, "refs.bib")).unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        let screen = screen.replace(' ', "");
        assert!(screen.contains(&url));
        assert!(screen.contains("browserunavailable"));
    }

    #[test]
    fn renders_spaced_bold_papers_and_accented_shortcuts() {
        let mut app = browser();
        let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
        terminal.draw(|frame| app.draw(frame, "refs.bib")).unwrap();
        let buffer = terminal.backend().buffer();
        for row in [2, 3] {
            let cell = &buffer[(0, row)];
            assert_eq!(cell.fg, Color::Cyan);
            assert_eq!(cell.bg, Color::Reset);
            assert_eq!(cell.modifier, Modifier::BOLD);
        }
        assert_eq!(buffer[(0, 4)].symbol(), " ");
        assert_eq!(buffer[(0, 5)].symbol(), "A");
        assert_eq!(buffer[(0, 5)].fg, Color::Reset);
        assert_eq!(buffer[(0, 10)].symbol(), "↑");
        assert_eq!(buffer[(0, 10)].fg, Color::Cyan);
        assert_eq!(buffer[(8, 10)].symbol(), "m");
        assert_eq!(buffer[(8, 10)].fg, Color::Reset);
    }

    #[test]
    fn sort_changes_only_the_shortcut_area_until_applied() {
        use KeyCode::{Char, Right};

        let mut app = browser();
        let mut desktop = FakeDesktop::default();
        let mut terminal = Terminal::new(TestBackend::new(40, 16)).unwrap();
        terminal.draw(|frame| app.draw(frame, "refs.bib")).unwrap();
        let before = terminal.backend().buffer().clone();
        for code in [Char('s'), Right, Char('d')] {
            assert!(!key(&mut app, &mut desktop, code));
        }
        terminal.draw(|frame| app.draw(frame, "refs.bib")).unwrap();
        let after = terminal.backend().buffer();
        for row in 0..12 {
            for col in 0..40 {
                assert_eq!(before[(col, row)], after[(col, row)]);
            }
        }
        let palette: String = after.content()[12 * 40..]
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert!(palette.contains("Sort by  Key (desc)"));
        assert!(palette.contains("d toggle order"));
    }
}
