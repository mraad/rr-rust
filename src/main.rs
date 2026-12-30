mod app;
mod hosts;
mod metrics;
mod ssh;
mod ui;
use crossterm::event;
use std::io::IsTerminal;
use std::{io, time::Duration};
use ui::Layout;

const UPDATE_BATCH: usize = 64;
const USAGE: &str =
    "Usage: rr-rust [--interval SECONDS] [--graph-height ROWS] [--layout ORDER] [HOST ...]";

fn parse_args(args: Vec<String>) -> io::Result<(Option<u8>, u16, Layout, Vec<String>)> {
    let mut args = args.into_iter();
    let mut height = None;
    let mut interval = None;
    let mut layout = None;
    let mut hosts = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--interval" || arg.starts_with("--interval=") {
            if interval.is_some() {
                return Err(io::Error::other("Specify --interval only once"));
            }
            let value = arg
                .strip_prefix("--interval=")
                .map(str::to_owned)
                .or_else(|| args.next())
                .unwrap_or_default();
            let seconds = value
                .strip_suffix('s')
                .unwrap_or(&value)
                .parse::<u16>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| {
                    io::Error::other("--interval requires 1 to 65535 whole seconds (e.g. 5s)")
                })?;
            interval = Some(seconds);
        } else if arg == "--layout" {
            if layout.is_some() {
                return Err(io::Error::other("Specify --layout only once"));
            }
            layout = Some(match args.next().as_deref() {
                Some("graph-first") => Layout::GraphFirst,
                Some("usage-first") => Layout::UsageFirst,
                _ => {
                    return Err(io::Error::other(
                        "--layout requires graph-first or usage-first",
                    ));
                }
            });
        } else if arg == "--graph-height" {
            if height.is_some() {
                return Err(io::Error::other("Specify --graph-height only once"));
            }
            let rows = args
                .next()
                .and_then(|s| s.parse::<u8>().ok())
                .filter(|&n| n > 0)
                .ok_or_else(|| io::Error::other("--graph-height requires 1 to 255 rows"))?;
            height = Some(rows);
        } else {
            hosts.push(arg);
        }
    }
    Ok((
        height,
        interval.unwrap_or(2),
        layout.unwrap_or_default(),
        hosts,
    ))
}

#[test]
fn graph_height_args() {
    let parse = |s: &str| parse_args(s.split_whitespace().map(String::from).collect());
    assert_eq!(parse("").unwrap(), (None, 2, Layout::GraphFirst, vec![]));
    assert_eq!(
        parse("a --graph-height 4 b").unwrap(),
        (Some(4), 2, Layout::GraphFirst, vec!["a".into(), "b".into()])
    );
    for bad in ["", "0", "256", "abc", "2 --graph-height 3"] {
        assert!(parse(&format!("--graph-height {bad}")).is_err());
    }
}

#[test]
fn interval_args() {
    let parse = |s: &str| parse_args(s.split_whitespace().map(String::from).collect());
    assert_eq!(
        parse("--interval=12s").unwrap(),
        (None, 12, Layout::GraphFirst, vec![])
    );
    assert_eq!(parse("--interval 5s").unwrap().1, 5);
    assert_eq!(
        parse("lab --interval 1 --graph-height 4").unwrap(),
        (Some(4), 1, Layout::GraphFirst, vec!["lab".into()])
    );
    for bad in ["", "0", "-1", "65536", "oops", "2 --interval=4"] {
        assert!(parse(&format!("--interval {bad}")).is_err());
    }
}

#[test]
fn layout_args() {
    let parse = |s: &str| parse_args(s.split_whitespace().map(String::from).collect());
    assert_eq!(parse("--layout graph-first").unwrap().2, Layout::GraphFirst);
    assert_eq!(
        parse("--layout usage-first lab").unwrap(),
        (None, 2, Layout::UsageFirst, vec!["lab".into()])
    );
    for bad in [
        "--layout",
        "--layout invalid",
        "--layout graph-first --layout usage-first",
    ] {
        assert!(parse(bad).is_err());
    }
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("rr-rust {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args == ["--help"] || args == ["-h"] {
        println!(
            "{USAGE}\nMonitor CPU, RAM and GPU over SSH. Omit hosts to monitor all configured hosts.\n--interval SECONDS   Set the update interval (e.g. 5s, default 2s).\n--graph-height ROWS  Set graph height in terminal rows (1-255, default: automatic).\n--layout ORDER       graph-first (default) or usage-first.\nPress ? for keyboard shortcuts or q to quit."
        );
        return Ok(());
    }
    let (graph_height, interval, layout, args) = parse_args(args)?;
    let targets = hosts::load(args)?;
    if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        return Err(io::Error::other("Open rr-rust in an interactive terminal"));
    }
    let mut terminal = ratatui::try_init()?;
    let (refresh, _) = tokio::sync::watch::channel(());
    let mut ui = ui::Ui {
        graph_height,
        layout,
        interval,
        ascii: std::env::var("TERM").is_ok_and(|t| t == "dumb"),
        ..Default::default()
    };
    let (tx, mut rx) = tokio::sync::mpsc::channel(UPDATE_BATCH);
    let mut workers = vec![];
    for (id, (name, destination)) in targets.into_iter().enumerate() {
        ui.hosts.push(app::Host::new(name));
        workers.push(tokio::spawn(ssh::watch(
            id,
            destination,
            interval,
            tx.clone(),
            refresh.subscribe(),
        )));
    }
    drop(tx);

    let result = run_dashboard(&mut terminal, &mut ui, &mut rx, &refresh);
    let _ = crossterm::execute!(io::stdout(), event::DisableMouseCapture);
    ratatui::restore();
    drop(rx);
    for worker in workers {
        worker.await?;
    }
    result
}

fn run_dashboard(
    terminal: &mut ratatui::DefaultTerminal,
    ui: &mut ui::Ui,
    rx: &mut tokio::sync::mpsc::Receiver<ssh::Update>,
    refresh: &tokio::sync::watch::Sender<()>,
) -> io::Result<()> {
    crossterm::execute!(io::stdout(), event::EnableMouseCapture)?;
    let mut dirty = true;
    loop {
        for _ in 0..UPDATE_BATCH {
            let Ok((id, msg)) = rx.try_recv() else { break };
            ui.hosts[id].update(msg);
            dirty = true;
        }
        if dirty {
            terminal.draw(|f| ui.draw(f))?;
            dirty = false;
        }
        if event::poll(Duration::from_millis(50))? {
            match ui.input(event::read()?) {
                ui::Action::Redraw => dirty = true,
                ui::Action::Retry => {
                    refresh.send_replace(());
                }
                ui::Action::Ignore => {}
                ui::Action::Quit => break,
            }
        }
    }
    Ok(())
}
