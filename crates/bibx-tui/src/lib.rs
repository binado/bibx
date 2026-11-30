//! The interactive bibliography browser launched by `bibx`.

mod platform;

use std::io::{self, IsTerminal};
use std::ops::ControlFlow;
use std::path::Path;
use std::{panic, thread};

use anyhow::{Context, ensure};
use bibx_core::BibFile;
use bibx_core::ops::browse::{Bibliography, Direction, Paper, Sort, browse};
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

const SORTS: [(Sort, &str); 5] = [
    (Sort::File, "File order"),
    (Sort::Key, "Key"),
    (Sort::Date, "Date"),
    (Sort::Title, "Title"),
    (Sort::FirstAuthor, "First author"),
];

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
        terminal.draw(|frame| app.draw(frame, &filename))?;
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

#[derive(Default)]
enum Mode {
    #[default]
    List,
    Filter {
        before: String,
        selected: Option<usize>,
    },
    Sort(SortChoice),
}

#[derive(Clone, Copy)]
struct SortChoice {
    field: usize,
    direction: Direction,
}

impl SortChoice {
    fn new(field: usize) -> Self {
        Self {
            field,
            direction: SORTS[field].0.default_direction(),
        }
    }

    fn direction_label(self) -> &'static str {
        match self.direction {
            Direction::Ascending => "asc",
            Direction::Descending => "desc",
        }
    }
}

struct Browser {
    bib: Bibliography,
    mode: Mode,
    query: String,
    sort: SortChoice,
    pending_g: bool,
    visible: Vec<usize>,
    list: ListState,
    status: Option<String>,
}

impl Browser {
    fn new(bib: Bibliography) -> Self {
        let mut app = Self {
            bib,
            mode: Mode::List,
            query: String::new(),
            sort: SortChoice::new(0),
            pending_g: false,
            visible: Vec::new(),
            list: ListState::default(),
            status: None,
        };
        app.refresh(None);
        app
    }

    fn selected_id(&self) -> Option<usize> {
        self.list.selected().map(|index| self.visible[index])
    }

    fn refresh(&mut self, preferred: Option<usize>) {
        self.visible =
            self.bib
                .visible_in_order(&self.query, SORTS[self.sort.field].0, self.sort.direction);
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
            self.pending_g = false;
            return ControlFlow::Continue(());
        }
        match (&self.mode, key.code) {
            (Mode::List, KeyCode::Char('s')) | (Mode::Sort(_), _) => {}
            _ => self.status = None,
        }
        let selected = self.selected_id();
        match &mut self.mode {
            Mode::List => return self.list_key(key.code, selected, desktop),
            Mode::Filter {
                before,
                selected: original,
            } => match key.code {
                KeyCode::Enter => self.mode = Mode::List,
                KeyCode::Esc => {
                    self.query = std::mem::take(before);
                    let original = *original;
                    self.mode = Mode::List;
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
                    self.mode = Mode::List;
                    self.refresh(selected);
                }
                KeyCode::Esc => self.mode = Mode::List,
                KeyCode::Char('d') => {
                    choice.direction = match choice.direction {
                        Direction::Ascending => Direction::Descending,
                        Direction::Descending => Direction::Ascending,
                    };
                }
                code => {
                    let code = match code {
                        KeyCode::Left => KeyCode::Up,
                        KeyCode::Right => KeyCode::Down,
                        code => code,
                    };
                    let field = moved(choice.field, SORTS.len(), code);
                    if field != choice.field {
                        *choice = SortChoice::new(field);
                    }
                }
            },
        }
        ControlFlow::Continue(())
    }

    fn list_key(
        &mut self,
        code: KeyCode,
        selected: Option<usize>,
        desktop: &mut impl platform::Actions,
    ) -> ControlFlow<()> {
        let pending_g = std::mem::take(&mut self.pending_g);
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
                    KeyCode::Char('g') => self.pending_g = true,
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
                            paper.arxiv.as_ref().map(|url| url.as_str()),
                        ));
                    }
                    KeyCode::Char('i') => {
                        self.status = Some(open_inspire(desktop, paper));
                    }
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

    fn draw(&mut self, frame: &mut Frame<'_>, filename: &str) {
        let skipped = self.bib.skipped;
        let warning = u16::from(skipped > 0);
        let width = frame.area().width;
        let message = wrapped(self.status.as_deref().unwrap_or_default(), width);
        let message_height = u16::try_from(message.len()).unwrap_or(u16::MAX).max(1);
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
        let guide_height =
            u16::try_from(list_keys.len().max(1 + sort_keys.len())).unwrap_or(u16::MAX);
        let keys = match self.mode {
            Mode::Filter { .. } => {
                shortcut_lines(&[("Enter", "apply filter"), ("Esc", "cancel")], width)
            }
            Mode::Sort(choice) => {
                let field = Line::from(vec![
                    Span::raw("Sort by  "),
                    Span::styled(SORTS[choice.field].1, accent_style()),
                    Span::raw(format!(" ({})", choice.direction_label())),
                ]);
                std::iter::once(field).chain(sort_keys).collect()
            }
            Mode::List => list_keys,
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
                SORTS[self.sort.field].1,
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
            Mode::List | Mode::Sort(_) => {
                if !self.query.is_empty() {
                    frame.render_widget(Paragraph::new(format!("Filter: {}", self.query)), filter);
                }
            }
        };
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
                .map(|&id| paper_item(&self.bib.papers[id]));
            let list = List::new(entries).highlight_style(accent_style());
            frame.render_stateful_widget(list, body, &mut self.list);
        }
        frame.render_widget(Paragraph::new(message), status);
        frame.render_widget(Paragraph::new(keys), guide);
    }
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

fn paper_item(paper: &Paper) -> ListItem<'_> {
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
    ListItem::new(Text::from(vec![
        Line::from(title),
        Line::from(details),
        Line::default(),
    ]))
    .style(Style::default().add_modifier(Modifier::BOLD))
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

fn open_inspire(desktop: &mut impl platform::Actions, paper: &Paper) -> String {
    let url = paper.inspire.as_ref().map(|url| url.as_str());
    if let Some(id) = paper.inspire_arxiv_id() {
        return match desktop.inspire_record_url(id) {
            Ok(record) => open_provider(desktop, "INSPIRE", Some(&record)),
            Err(_) => open_provider(desktop, "INSPIRE search (record lookup failed)", url),
        };
    }
    open_provider(desktop, "INSPIRE", url)
}

#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;

    use super::*;

    #[derive(Default)]
    struct FakeDesktop {
        copied: Vec<String>,
        opened: Vec<String>,
        lookups: Vec<String>,
        record_url: Option<&'static str>,
        fail: bool,
    }

    impl platform::Actions for FakeDesktop {
        fn copy(&mut self, key: &str) -> anyhow::Result<()> {
            ensure!(!self.fail, "clipboard unavailable");
            self.copied.push(key.to_owned());
            Ok(())
        }

        fn open(&mut self, url: &str) -> anyhow::Result<()> {
            ensure!(!self.fail, "browser unavailable");
            self.opened.push(url.to_owned());
            Ok(())
        }

        fn inspire_record_url(&mut self, arxiv_id: &str) -> anyhow::Result<String> {
            self.lookups.push(arxiv_id.to_owned());
            self.record_url
                .map(str::to_owned)
                .context("INSPIRE record unavailable")
        }
    }

    fn browser() -> Browser {
        let src = r#"
            @article{Exact:Key, title = {Beta}, author = {Ada Zulu}}
            @article{Exact:Key, title = {Alpha}, author = {Juan Brown},
                eprint = {2005.12345}, url = {https://inspirehep.net/literature/451647}}
        "#;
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
        assert!(app.visible.is_empty());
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
        assert!(desktop.lookups.is_empty());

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

    #[test]
    fn inspire_opens_the_resolved_record_or_falls_back_to_search() {
        let file = BibFile::from_source(
            "refs.bib",
            "@misc{paper, eprint={hep-th/9711200v2}}".to_owned(),
        );
        let mut app = Browser::new(browse(&file));
        let record_url = "https://inspirehep.net/literature/451647";
        let mut desktop = FakeDesktop {
            record_url: Some(record_url),
            ..Default::default()
        };
        let inspire = KeyCode::Char('i');
        assert!(!key(&mut app, &mut desktop, inspire));
        assert_eq!(desktop.lookups, ["hep-th/9711200"]);
        assert_eq!(desktop.opened, [record_url]);

        desktop.record_url = None;
        assert!(!key(&mut app, &mut desktop, inspire));
        assert_eq!(
            desktop.opened,
            [
                record_url,
                "https://inspirehep.net/literature?q=arxiv%3Ahep-th%2F9711200"
            ]
        );
        assert_eq!(
            app.status.as_deref(),
            Some("Opened INSPIRE search (record lookup failed)")
        );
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
            .map(|cell| cell.symbol())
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
            .map(|cell| cell.symbol())
            .collect();
        assert!(palette.contains("Sort by  Key (desc)"));
        assert!(palette.contains("d toggle order"));
    }
}
