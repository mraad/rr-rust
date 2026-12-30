use crate::{app::Host, metrics::Memory};
use ratatui::{
    prelude::*,
    widgets::{Block, BorderType, Paragraph},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Layout {
    #[default]
    GraphFirst,
    UsageFirst,
}

#[derive(Default)]
pub struct Ui {
    pub hosts: Vec<Host>,
    pub selected: usize,
    pub interval: u16,
    pub layout: Layout,
    pub graph_height: Option<u8>,
    pub ascii: bool,
    pub sort: usize,
    pub help: bool,
    pub detail: bool,
    pub scroll: usize,
    pub max_scroll: usize,
}

fn memory(m: Memory) -> String {
    format!("{:.1}/{:.1} GiB", m.used / 1024., m.total / 1024.)
}
fn color(value: f64) -> Color {
    if value >= 90. {
        Color::LightRed
    } else if value >= 70. {
        Color::Yellow
    } else {
        Color::LightGreen
    }
}

fn body(host: &Host, width: usize, rows: usize, ascii: bool, layout: Layout) -> Vec<Line<'static>> {
    let Some(s) = &host.sample else {
        return match &host.error {
            Some(e) => vec![
                "Offline".red().into(),
                e.lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned()
                    .dark_gray()
                    .into(),
                e.lines().nth(1).unwrap_or_default().to_owned().into(),
            ],
            None if host.invalid => vec!["Measurement unavailable".yellow().into()],
            None => vec!["Connecting...".yellow().into()],
        };
    };
    let mut lines = vec![];
    let gpu = s.busiest();
    let values = host.history.back().copied().unwrap_or_default();
    for (i, value) in values.iter().enumerate() {
        if i == 2 && s.gpus.is_empty() {
            continue;
        }
        let label = ["CPU", "RAM", "GPU"][i];
        let mut line = Line::from(format!("{label} "));
        line.push_span(match value {
            Some(v) => format!("{v:3.0}%").fg(color(*v)).bold(),
            None if i == 0 => "  ...".dark_gray(),
            None => "  N/A".dark_gray(),
        });
        if i == 1
            && width >= 27
            && let Some(m) = s.ram
        {
            line.push_span(format!("  {}", memory(m)).gray());
        }
        if i == 2
            && width >= 27
            && let Some(g) = gpu
        {
            line.push_span(format!("  {}", g.name).gray());
        }
        if rows == 0 && width > line.width() + 1 {
            let available = width - line.width() - 1;
            let span = graph(host, i, available, 1, ascii)[0].spans[0].clone();
            if layout == Layout::GraphFirst {
                line.spans.splice(..0, [span, " ".into()]);
                line = line.right_aligned();
            } else {
                line.push_span(" ");
                line.push_span(span);
            }
        }
        if rows > 0 && layout == Layout::GraphFirst {
            lines.extend(graph(host, i, width, rows, ascii));
        }
        lines.push(line);
        if rows > 0 && layout == Layout::UsageFirst {
            lines.extend(graph(host, i, width, rows, ascii));
        }
    }
    if let Some(m) = gpu.and_then(|g| g.memory) {
        let text = format!("VRAM {}", memory(m));
        lines.push(
            if text.len() > width {
                format!("VRAM {:3.0}%", m.percent())
            } else {
                text
            }
            .into(),
        );
    }
    lines
}

// Fixed lines (borders, labels and optional VRAM) and graph count.
fn card_size(host: &Host) -> (u16, u16) {
    let Some(sample) = &host.sample else {
        return (5, 0);
    };
    let graphs = 2 + u16::from(!sample.gpus.is_empty());
    let vram = sample.busiest().is_some_and(|gpu| gpu.memory.is_some());
    (2 + graphs + u16::from(vram), graphs)
}

fn grid(
    width: u16,
    available: u16,
    hosts: usize,
    graph_height: Option<u8>,
    size: (u16, u16),
) -> (u16, u16) {
    let wide = (width / 58).clamp(1, 4);
    let (fixed, graphs) = size;
    let full = fixed + graphs * u16::from(graph_height.unwrap_or(1));
    if hosts <= usize::from(available / full) * usize::from(wide) {
        return (wide, full);
    }
    let cols = (width / 24).clamp(1, 4);
    if graph_height.is_some() {
        return (cols.min(hosts.min(4) as u16), full.min(available));
    }
    let needed = hosts.div_ceil(cols as usize).max(1);
    let height = (available as usize / needed).clamp(fixed.max(5) as usize, full as usize) as u16;
    (cols, height.min(available))
}

#[test]
fn compact_grid() {
    assert_eq!(grid(80, 22, 11, None, (6, 3)), (3, 6));
    assert_eq!(grid(120, 28, 11, None, (6, 3)), (4, 9));
    assert_eq!(grid(120, 28, 4, None, (6, 3)), (2, 9));
    assert_eq!(grid(12, 3, 11, None, (6, 3)), (1, 3));
}

impl Ui {
    pub fn draw(&mut self, f: &mut Frame) {
        let a = f.area();
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        let online = self
            .hosts
            .iter()
            .filter(|h| h.sample.is_some() || h.invalid)
            .count();
        let count = format!("{online}/{}", self.hosts.len());
        let mut header = Line::from(vec![
            " rr-rust ".black().on_cyan().bold(),
            format!("  {count}").bold(),
        ]);
        let mut area = a;
        if header.width() + 1 + version.len() <= usize::from(a.width) {
            area.width -= version.len() as u16 + 1;
            f.render_widget(Line::from(version).right_aligned().cyan(), a);
        }
        if header.width() > usize::from(area.width) {
            header = Line::from(count).bold();
        } else if header.width() + " online".len() <= usize::from(area.width) {
            header.push_span(
                format!(
                    " online   ·   {}   ·   {}s",
                    SORTS[self.sort], self.interval
                )
                .bold(),
            );
        }
        f.render_widget(header, area);
        if a.height < 5 || a.width < 10 {
            return;
        }
        let footer = Rect::new(0, a.height - 1, a.width, 1);
        f.render_widget(
            Line::from(if self.detail {
                " esc back   j/k scroll   q quit"
            } else {
                " q quit   j/k navigate   enter expand   s sort   r retry   ? help"
            })
            .dark_gray(),
            footer,
        );
        let center = Rect::new(0, 1, a.width, a.height - 2);
        if self.help {
            f.render_widget(Paragraph::new("Arrows / hjkl   Navigate\nEnter / Esc     Expand / back\nHome / End      First / last\nMouse wheel     Scroll\ns               Sort\nr               Retry offline\na               ASCII graphs\n?               Close help\nq / Ctrl+C      Quit").block(Block::bordered().title(" Help ")),center);
            return;
        }
        if self.detail {
            let h = &self.hosts[self.selected];
            let lines = details(
                h,
                (a.width - 2) as usize,
                self.graph_height.unwrap_or(3) as usize,
                self.ascii,
                self.layout,
            );
            self.max_scroll = lines.len().saturating_sub((a.height - 4) as usize);
            self.scroll = self.scroll.min(self.max_scroll);
            f.render_widget(
                Paragraph::new(lines).scroll((self.scroll as u16, 0)).block(
                    Block::bordered()
                        .border_style(Color::Cyan)
                        .title(format!(" {} ", h.name)),
                ),
                center,
            );
            return;
        }
        let size = self
            .hosts
            .iter()
            .map(card_size)
            .max_by_key(|&(fixed, graphs)| (graphs, fixed))
            .unwrap();
        let (cols, height) = grid(
            a.width,
            a.height - 2,
            self.hosts.len(),
            self.graph_height,
            size,
        );
        let rows = (a.height - 2) / height;
        let width = a.width / cols;
        let order = self.order();
        let selected = order.iter().position(|&i| i == self.selected).unwrap();
        let start = (selected / cols as usize + 1).saturating_sub(rows as usize) * cols as usize;
        for (pos, index) in order
            .into_iter()
            .skip(start)
            .take((rows * cols) as usize)
            .enumerate()
        {
            let h = &self.hosts[index];
            let pos = pos as u16;
            let area = Rect::new(pos % cols * width, 1 + pos / cols * height, width, height);
            let style = if index == self.selected {
                Color::Cyan
            } else {
                Color::DarkGray
            };
            let status = if h.sample.is_some() || h.invalid {
                " + ".green()
            } else if h.error.is_some() {
                " - ".red()
            } else {
                " . ".yellow()
            };
            let border = Block::bordered()
                .border_type(BorderType::Rounded)
                .border_style(style)
                .title(Line::from(vec![
                    status,
                    h.name.clone().white().bold(),
                    " ".into(),
                ]));
            let (fixed, graphs) = card_size(h);
            let graph_rows = (height.saturating_sub(fixed) / graphs.max(1))
                .min(u16::from(self.graph_height.unwrap_or(1)));
            let lines = body(
                h,
                (width - 2) as usize,
                graph_rows.into(),
                self.ascii,
                self.layout,
            );
            f.render_widget(Paragraph::new(lines).block(border), area);
        }
    }
}

#[test]
fn layout_keeps_vram_last() {
    let mut host = Host::default();
    host.update(crate::ssh::Message::Sample(
        "Linux\ncpu 1 2 3 4 5\nGPU A, 80, 512, 1024".into(),
    ));
    for layout in [Layout::GraphFirst, Layout::UsageFirst] {
        for rows in [0, 1, 3] {
            let lines = body(&host, 40, rows, false, layout);
            assert!(lines.last().unwrap().to_string().starts_with("VRAM "));
            for (i, label) in ["CPU", "RAM", "GPU"].iter().enumerate() {
                let group = &lines[i * (rows + 1)..(i + 1) * (rows + 1)];
                let text = group.iter().map(ToString::to_string).collect::<String>();
                let graph = text
                    .find(|c| ('\u{2800}'..='\u{28ff}').contains(&c))
                    .unwrap();
                assert_eq!(
                    graph < text.find(label).unwrap(),
                    layout == Layout::GraphFirst
                );
            }
        }
    }
}

#[test]
fn graph_height_in_both_views() {
    let mut host = Host::new("mac".into());
    host.update(crate::ssh::Message::Sample(
        include_str!("../tests/fixtures/mac").into(),
    ));
    let mut ui = Ui {
        hosts: vec![host],
        graph_height: Some(4),
        ..Default::default()
    };
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    for detail in [false, true] {
        ui.detail = detail;
        terminal.draw(|f| ui.draw(f)).unwrap();
        let screen = format!("{}", terminal.backend());
        let row = |label: &str| screen.lines().position(|l| l.contains(label)).unwrap();
        assert_eq!(row("RAM") - row("CPU"), 5);
        assert_eq!(row("GPU") - row("RAM"), 5);
    }
    assert_eq!(grid(80, 12, 1, Some(4), (5, 3)), (1, 12));
}

#[test]
fn cpu_only_cards_fit_six_rows() {
    let mut host = Host::default();
    host.update(crate::ssh::Message::Sample(
        include_str!("../tests/fixtures/linux").into(),
    ));
    assert_eq!(grid(80, 22, 1, Some(6), card_size(&host)), (1, 16));
    let mut ui = Ui {
        hosts: vec![host, Host::default()],
        graph_height: Some(6),
        ..Default::default()
    };
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| ui.draw(f)).unwrap();
    let screen = format!("{}", terminal.backend());
    let row = |label: &str| screen.lines().position(|l| l.contains(label)).unwrap();
    assert_eq!(row("RAM") - row("CPU"), 7);
}

#[test]
fn header_preserves_host_count() {
    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    for (online, total) in [(1, 1), (9, 12), (10, 12)] {
        let mut ui = Ui::default();
        for i in 0..total {
            let mut host = Host::default();
            if i < online {
                host.update(crate::ssh::Message::Sample(
                    include_str!("../tests/fixtures/mac").into(),
                ));
            }
            ui.hosts.push(host);
        }
        let count = format!("{online}/{total}");
        let threshold = format!(" rr-rust   {count} {version}").len() as u16;
        for width in 10..=threshold + 1 {
            let mut terminal =
                Terminal::new(ratatui::backend::TestBackend::new(width, 10)).unwrap();
            terminal.draw(|f| ui.draw(f)).unwrap();
            let screen = format!("{}", terminal.backend());
            let header = screen.lines().next().unwrap().trim_matches('"');
            assert!(header.contains(&count), "{width}: {header}");
            if width == 16 {
                assert_eq!(header.trim_end(), format!(" rr-rust   {count}"));
            }
            assert_eq!(
                header.ends_with(version),
                width >= threshold,
                "{width}: {header}"
            );
        }
    }
}

#[test]
fn sizes() {
    let mut ui = Ui::default();
    let mut h = Host::new("mac".into());
    h.update(crate::ssh::Message::Sample(
        include_str!("../tests/fixtures/mac").to_owned(),
    ));
    ui.hosts.push(h);
    for (w, h) in [(8, 3), (40, 12), (120, 30), (240, 60)] {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| ui.draw(f)).unwrap();
        let screen = format!("{}", terminal.backend());
        let header = screen.lines().next().unwrap().trim_matches('"');
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        if w > 10 {
            assert!(
                header.starts_with(" rr-rust ") && header.ends_with(version),
                "{header}"
            );
            assert!(screen.contains("CPU"));
        } else {
            assert!(!header.contains(version));
        }
    }
}

fn graph(host: &Host, metric: usize, width: usize, rows: usize, ascii: bool) -> Vec<Line<'static>> {
    let mut output = vec![String::new(); rows];
    let data = &host.history;
    let count = data.len().min(width * 2);
    let start = data.len() - count;
    let bits = [[0x40, 0x04, 0x02, 0x01], [0x80, 0x20, 0x10, 0x08]];
    let ramp = b" .:-=+*#%@";
    for i in (start..data.len()).step_by(2) {
        for (row, line) in output.iter_mut().rev().enumerate() {
            let mut dots = 0;
            let mut level = 0.;
            for (side, map) in bits.iter().enumerate() {
                if let Some(v) = data.get(i + side).and_then(|p| p[metric]) {
                    let fraction = (v / 100. * rows as f64 - row as f64).clamp(0., 1.);
                    level = fraction.max(level);
                    for mask in map.iter().take((fraction * 4.).ceil() as usize) {
                        dots |= mask;
                    }
                }
            }
            line.push(if ascii {
                ramp[(level * 9.).round() as usize] as char
            } else {
                char::from_u32(0x2800 + dots).unwrap()
            });
        }
    }
    let tint = data
        .back()
        .and_then(|p| p[metric])
        .map_or(Color::DarkGray, color);
    output
        .into_iter()
        .map(|l| Line::from(l.fg(tint)).right_aligned())
        .collect()
}

#[test]
fn full_scale() {
    let mut h = Host::default();
    h.history.push_back([Some(100.); 3]);
    h.history.push_back([Some(100.); 3]);
    assert_eq!(graph(&h, 0, 1, 1, false)[0].to_string(), "⣿");
    assert_eq!(graph(&h, 0, 1, 1, true)[0].to_string(), "@");
    h.history.push_back([None; 3]);
    assert_eq!(
        graph(&h, 0, 2, 1, false)[0].spans[0].style.fg,
        Some(Color::DarkGray)
    );
}

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
#[derive(Debug, PartialEq)]
pub enum Action {
    Quit,
    Redraw,
    Retry,
    Ignore,
}

const SORTS: [&str; 5] = ["default", "name", "CPU", "RAM", "GPU"];
impl Ui {
    fn order(&self) -> Vec<usize> {
        let mut ids: Vec<_> = (0..self.hosts.len()).collect();
        ids.sort_by(|&a, &b| {
            let (a, b) = (&self.hosts[a], &self.hosts[b]);
            match self.sort {
                0 => (b.sample.is_some() || b.invalid).cmp(&(a.sample.is_some() || a.invalid)),
                1 => a.name.cmp(&b.name),
                n => {
                    let metric = |h: &Host| h.history.back().and_then(|v| v[n - 2]).unwrap_or(-1.);
                    metric(b).total_cmp(&metric(a))
                }
            }
        });
        ids
    }
    pub fn input(&mut self, event: Event) -> Action {
        use Action::*;
        use KeyCode::*;
        let code = match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                if k.code == Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                    return Quit;
                }
                k.code
            }
            Event::Resize(..) => return Redraw,
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollDown => Down,
                MouseEventKind::ScrollUp => Up,
                _ => return Ignore,
            },
            _ => return Ignore,
        };
        match code {
            Char('q') => return Quit,
            Char('?') => self.help = !self.help,
            Esc if self.help => self.help = false,
            _ if self.help => return Ignore,
            Char('r') if matches!(event,Event::Key(k) if k.kind==KeyEventKind::Press) => {
                return Retry;
            }
            Enter if !self.detail => self.detail = true,
            Esc if self.detail => {
                self.detail = false;
                self.scroll = 0;
            }
            Char('s') => self.sort = (self.sort + 1) % SORTS.len(),
            Char('a') => self.ascii = !self.ascii,
            _ => {
                let delta = match code {
                    Down | Right | Char('j' | 'l') => 1,
                    Up | Left | Char('k' | 'h') => -1,
                    PageDown => 8,
                    PageUp => -8,
                    Home => isize::MIN,
                    End => isize::MAX,
                    _ => return Ignore,
                };
                let before = (self.scroll, self.selected);
                if self.detail {
                    self.scroll = self
                        .scroll
                        .saturating_add_signed(delta)
                        .min(self.max_scroll);
                } else {
                    let order = self.order();
                    let pos = order.iter().position(|&id| id == self.selected).unwrap();
                    self.selected = order[pos.saturating_add_signed(delta).min(order.len() - 1)];
                }
                if before == (self.scroll, self.selected) {
                    return Ignore;
                }
            }
        }
        Redraw
    }
}
fn details(h: &Host, width: usize, rows: usize, ascii: bool, layout: Layout) -> Vec<Line<'static>> {
    let mut lines = body(h, width, rows, ascii, layout);
    if let Some(s) = &h.sample {
        for (n, g) in s.gpus.iter().enumerate() {
            lines.push(format!("GPU {n}  {}", g.name).cyan().into());
            let usage = g.usage.map_or("N/A".into(), |p| format!("{p:.0}%"));
            let ram = g
                .memory
                .map_or(String::new(), |m| format!("   VRAM {}", memory(m)));
            lines.push(format!("{usage}{ram}").into());
        }
        if !s.cores.is_empty() {
            lines.push("CPU cores".cyan().into());
            let columns = (width / 12).max(1);
            for chunk in s.cores.chunks(columns) {
                lines.push(Line::from(
                    chunk
                        .iter()
                        .map(|&(id, p)| format!("{id:3} {p:3.0}%    ").fg(color(p)))
                        .collect::<Vec<_>>(),
                ));
            }
        }
    }
    lines
}

#[test]
fn sorted_navigation() {
    use crossterm::event::KeyEvent;
    let mut ui = Ui {
        hosts: vec![Host::new("z".into()), Host::new("a".into())],
        ..Default::default()
    };
    let key = |c| Event::Key(KeyEvent::from(c));
    ui.input(key(KeyCode::Char('s')));
    assert_eq!(ui.order(), [1, 0]);
    assert_eq!(ui.selected, 0);
    ui.input(key(KeyCode::Up));
    assert_eq!(ui.selected, 1);
    ui.input(key(KeyCode::Enter));
    assert!(ui.detail);
    ui.input(key(KeyCode::Esc));
    assert!(!ui.detail);
}

#[test]
fn windows_key_release_and_ascii_detail() {
    use crossterm::event::KeyEvent;
    let mut h = Host::new("test".to_string());
    h.update(crate::ssh::Message::Sample(
        include_str!("../tests/fixtures/mac").replace('\n', "\r\n"),
    ));
    let mut ui = Ui {
        hosts: vec![h],
        ..Default::default()
    };
    let mut key = KeyEvent::from(KeyCode::Char('a'));
    ui.input(Event::Key(key));
    key.kind = KeyEventKind::Release;
    ui.input(Event::Key(key));
    assert!(ui.ascii);
    ui.detail = true;
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(42, 20)).unwrap();
    terminal.draw(|f| ui.draw(f)).unwrap();
    let screen = format!("{}", terminal.backend());
    assert!(
        screen.contains("Apple GPU")
            && !screen
                .chars()
                .any(|ch| ('\u{2800}'..='\u{28ff}').contains(&ch))
    );
}

#[test]
fn metric_sort_uses_latest_values() {
    let mut ui = Ui {
        hosts: vec![Host::default(), Host::default(), Host::default()],
        sort: 2,
        ..Default::default()
    };
    ui.hosts[0].history.push_back([Some(1.), Some(90.), None]);
    ui.hosts[1]
        .history
        .push_back([Some(2.), Some(10.), Some(77.)]);
    assert_eq!(ui.order(), [1, 0, 2]);
    ui.sort = 3;
    assert_eq!(ui.order(), [0, 1, 2]);
    ui.sort = 4;
    assert_eq!(ui.order(), [1, 0, 2]);
}

#[test]
fn redraw_only_on_change() {
    use crossterm::event::KeyEvent;
    let mut ui = Ui {
        hosts: vec![Host::default()],
        ..Default::default()
    };
    let key = |c| Event::Key(KeyEvent::from(c));
    assert_eq!(ui.input(key(KeyCode::Up)), Action::Ignore);
    assert_eq!(ui.input(key(KeyCode::Char('x'))), Action::Ignore);
    assert_eq!(ui.input(Event::FocusGained), Action::Ignore);
    assert_eq!(ui.input(Event::Resize(80, 24)), Action::Redraw);
    assert_eq!(ui.input(key(KeyCode::Char('r'))), Action::Retry);
    assert_eq!(ui.input(key(KeyCode::Enter)), Action::Redraw);
    assert_eq!(ui.input(key(KeyCode::Enter)), Action::Ignore);
    assert_eq!(ui.input(key(KeyCode::Char('q'))), Action::Quit);
}
