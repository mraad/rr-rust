use crate::metrics::{Parser, Sample};
use std::{io, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{ChildStderr, Command},
    sync::{mpsc::Sender, watch::Receiver},
    time::timeout,
};

#[derive(Debug)]
pub enum Message {
    Connecting,
    Sample(Option<Sample>),
    Offline(String),
}

pub type Update = (usize, Message);

async fn frame(reader: &mut (impl AsyncBufReadExt + Unpin)) -> io::Result<String> {
    let mut reader = reader.take(512 * 1024 + 1);
    let mut buffer = String::new();
    loop {
        let start = buffer.len();
        let n = reader.read_line(&mut buffer).await?;
        if n == 0 {
            return Err(io::Error::other("SSH disconnected"));
        }
        if matches!(&buffer[start..], "RR_END\n" | "RR_END\r\n") {
            buffer.truncate(start);
            return Ok(buffer);
        }
        if buffer.len() > 512 * 1024 {
            return Err(io::Error::other("Oversized sample"));
        }
    }
}

fn diagnostic(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect()
}

async fn drain(mut pipe: ChildStderr) -> String {
    let mut tail = Vec::new();
    let mut buf = [0; 2048];
    while let Ok(n) = pipe.read(&mut buf).await {
        if n == 0 {
            break;
        }
        tail.extend_from_slice(&buf[..n]);
        tail.drain(..tail.len().saturating_sub(4096));
    }
    diagnostic(&tail)
}

async fn session(
    id: usize,
    host: &str,
    interval: u16,
    tx: &Sender<Update>,
    delay: &mut u64,
) -> io::Result<()> {
    let program = if cfg!(all(test, unix)) {
        "tests/fake-ssh.sh"
    } else {
        "ssh"
    };
    let mut child = Command::new(program)
        .args([
            "-T",
            "-oBatchMode=yes",
            "-oConnectTimeout=5",
            "-oStrictHostKeyChecking=yes",
            "-oClearAllForwardings=yes",
            "-oUpdateHostKeys=no",
            "-x",
            "-oForwardAgent=no",
            "-oControlMaster=no",
            "-S",
            "none",
            "--",
            host,
            &format!("sh -s -- {interval}"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut stderr = tokio::spawn(drain(child.stderr.take().unwrap()));
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let result = async {
        timeout(
            Duration::from_secs(8),
            child
                .stdin
                .take()
                .unwrap()
                .write_all(include_bytes!("sample.sh")),
        )
        .await??;
        let sample_timeout = Duration::from_secs(8 + u64::from(interval));
        let startup = Duration::from_secs(8);
        let ready = timeout(startup, frame(&mut output)).await??;
        // Linux collects immediately. macOS top waits for its second reading.
        let mut deadline = match ready.lines().last() {
            Some("RR_READY Linux") => startup,
            Some("RR_READY Darwin") => sample_timeout,
            _ => return Err(io::Error::other("Unsupported sampler response")),
        };
        let mut parser = Parser::default();
        loop {
            let sample = timeout(deadline, frame(&mut output)).await??;
            deadline = sample_timeout;
            let sample = parser.parse(&sample);
            if sample.is_some() {
                *delay = 5;
            }
            if tx.send((id, Message::Sample(sample))).await.is_err() {
                return Ok(());
            }
        }
    };
    let outcome: io::Result<()> = tokio::select! {r=result=>r, _=tx.closed()=>Ok(())};
    let _ = child.kill().await;
    if let Err(e) = &outcome
        && matches!(e.kind(), io::ErrorKind::Other | io::ErrorKind::BrokenPipe)
        && let Ok(Ok(reason)) = timeout(Duration::from_millis(200), &mut stderr).await
        && !reason.is_empty()
    {
        return Err(io::Error::other(reason));
    }
    stderr.abort();
    outcome
}

fn next_delay(delay: u64) -> u64 {
    (delay * 2).min(60)
}

pub async fn watch(
    id: usize,
    host: String,
    interval: u16,
    tx: Sender<Update>,
    mut refresh: Receiver<()>,
) {
    let mut delay = 5;
    while !tx.is_closed() && refresh.has_changed().is_ok() {
        if let Err(e) = session(id, &host, interval, &tx, &mut delay).await {
            // Discard refresh requests sent while this connection was healthy.
            refresh.borrow_and_update();
            let message = match e.kind() {
                io::ErrorKind::NotFound => "OpenSSH missing".to_owned(),
                io::ErrorKind::TimedOut => "Sample timeout".to_owned(),
                _ => e.to_string(),
            };
            if tx
                .send((
                    id,
                    Message::Offline(format!("{message}\nRetry after {delay}s")),
                ))
                .await
                .is_err()
            {
                break;
            }
            tokio::select! {
                _=tx.closed()=>break,
                _=refresh.changed()=>delay=5,
                _=tokio::time::sleep(Duration::from_secs(delay))=>delay=next_delay(delay)
            }
            if tx.send((id, Message::Connecting)).await.is_err() {
                break;
            }
        }
    }
}

#[tokio::test]
async fn bounded_frame() {
    let data = vec![b'x'; 1024 * 1024];
    let mut input = data.as_slice();
    assert!(frame(&mut input).await.is_err());
    assert!(input.len() > 500000);
}

#[tokio::test]
async fn boundaries() {
    let mut input = &b"one\nRR_END\r\ntwo\nRR_END\npartial"[..];
    assert_eq!(frame(&mut input).await.unwrap(), "one\n");
    assert_eq!(frame(&mut input).await.unwrap(), "two\n");
    assert!(frame(&mut input).await.is_err());
    let mut truncated = &b"three\nRR_END"[..];
    assert!(frame(&mut truncated).await.is_err());
}

#[test]
fn concise_ssh_error() {
    assert_eq!(
        diagnostic(b"warning\nPermission denied\x1b\r\n"),
        "Permission denied"
    );
    assert_eq!(diagnostic(&[b'x'; 1024]).len(), 160);
}

#[test]
fn bounded_backoff() {
    assert_eq!([5, 10, 20, 40, 60].map(next_delay), [10, 20, 40, 60, 60]);
}

#[cfg(unix)]
#[tokio::test]
async fn ssh_recovery() {
    let dir = std::env::temp_dir().join(format!("rr-rust-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let state = dir.join("attempts");
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    let (retry, signal) = tokio::sync::watch::channel(());
    let worker = tokio::spawn(watch(
        0,
        state.to_string_lossy().into_owned(),
        2,
        tx,
        signal,
    ));
    let seconds = Duration::from_secs;
    let mut receive = async |limit| timeout(seconds(limit), rx.recv()).await.unwrap().unwrap().1;
    assert!(matches!(receive(3).await, Message::Offline(e) if e.contains("Permission denied")));
    let start = std::time::Instant::now();
    assert!(matches!(receive(8).await, Message::Connecting));
    assert!(start.elapsed() >= seconds(4));
    assert!(matches!(receive(3).await, Message::Sample(Some(_))));
    retry.send_replace(());
    let start = std::time::Instant::now();
    assert!(
        matches!(receive(13).await, Message::Offline(e) if e.contains("Sample timeout") && e.contains("5s"))
    );
    assert!(start.elapsed() >= seconds(9));
    retry.send_replace(());
    assert!(matches!(receive(3).await, Message::Connecting));
    assert!(matches!(receive(3).await, Message::Sample(Some(_))));
    drop(rx);
    timeout(seconds(2), worker).await.unwrap().unwrap();
    let attempts = std::fs::read_to_string(&state).unwrap();
    assert_eq!(attempts.lines().count(), 3);
    for pid in attempts.lines() {
        assert!(
            !std::process::Command::new("kill")
                .args(["-0", pid])
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    std::fs::remove_file(state).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn first_sample_deadlines() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(2);
    let (_retry, signal) = tokio::sync::watch::channel(());
    let start = std::time::Instant::now();
    let linux = tokio::spawn(watch(0, "stalled".into(), 3600, tx.clone(), signal.clone()));
    let mac = tokio::spawn(watch(1, "delayed".into(), 10, tx, signal));
    let mut seen = [false; 2];
    timeout(Duration::from_secs(12), async {
        while !seen.iter().all(|&v| v) {
            let (id, msg) = rx.recv().await.unwrap();
            match (id, msg) {
                (0, Message::Offline(e)) => assert!(
                    e.contains("Sample timeout") && start.elapsed() >= Duration::from_secs(8)
                ),
                (1, Message::Sample(_)) => assert!(start.elapsed() >= Duration::from_secs(9)),
                other => panic!("unexpected update {other:?}"),
            }
            seen[id] = true;
        }
    })
    .await
    .unwrap();
    drop(rx);
    linux.await.unwrap();
    mac.await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn malformed_samples_keep_retry_delay() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(2);
    let mut delay = 10;
    for _ in 0..2 {
        assert!(session(0, "malformed", 2, &tx, &mut delay).await.is_err());
        assert!(matches!(rx.try_recv(), Ok((0, Message::Sample(None)))));
        assert_eq!(delay, 10);
    }
}
