use std::collections::{HashMap, HashSet};
use std::{env, fs, io, path::PathBuf};

pub type Host = (String, String);

fn path() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(xdg.join("rr-rust").join("hosts"));
    }
    let var = if cfg!(windows) { "APPDATA" } else { "HOME" };
    let mut dir =
        PathBuf::from(env::var_os(var).ok_or_else(|| io::Error::other(format!("Missing {var}")))?);
    if !cfg!(windows) {
        dir.push(".config");
    }
    Ok(dir.join("rr-rust").join("hosts"))
}

fn valid(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-@:[]".contains(&c))
}

fn parse(text: &str) -> io::Result<Vec<Host>> {
    let mut hosts = Vec::new();
    let mut seen = HashSet::new();
    for (i, line) in text.lines().enumerate() {
        let mut fields = line.split('#').next().unwrap().split_whitespace();
        let Some(name) = fields.next() else { continue };
        let dst = fields.next().unwrap_or(name);
        if fields.next().is_some() || !valid(name) || !valid(dst) {
            return Err(io::Error::other(format!(
                "hosts line {} expected [name] user@host or SSH alias",
                i + 1
            )));
        }
        if !seen.insert(name) {
            return Err(io::Error::other(format!("Duplicate host {name}")));
        }
        hosts.push((name.to_owned(), dst.to_owned()));
    }
    Ok(hosts)
}

pub fn load(args: Vec<String>) -> io::Result<Vec<Host>> {
    let path = path()?;
    let all = match fs::read_to_string(&path) {
        Ok(text) => parse(&text)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e),
    };
    if args.is_empty() {
        if all.is_empty() {
            return Err(io::Error::other(format!(
                "Run rr-rust HOST or add hosts to {}",
                path.display()
            )));
        }
        return Ok(all);
    }
    select(all, args)
}

fn select(all: Vec<Host>, args: Vec<String>) -> io::Result<Vec<Host>> {
    let mut aliases: HashMap<_, _> = all.into_iter().collect();
    let mut selected = vec![];
    let mut seen = HashSet::new();
    for arg in &args {
        if !valid(arg) {
            return Err(io::Error::other(crate::USAGE));
        }
        if !seen.insert(arg) {
            continue;
        }
        let dest = aliases.remove(arg).unwrap_or_else(|| arg.clone());
        selected.push((arg.clone(), dest));
    }
    Ok(selected)
}

#[test]
fn aliases() {
    assert_eq!(
        parse("# hi\r\na user@host\r\nb # c").unwrap(),
        [("a".into(), "user@host".into()), ("b".into(), "b".into())]
    );
    for bad in ["a\na b", "a b c", "a -oProxyCommand=x", "a;id"] {
        assert!(parse(bad).is_err());
    }
}

#[test]
fn ordered_unique_targets() {
    let all = parse("a one\nb two").unwrap();
    let args = ["b", "a", "b", "direct", "direct"]
        .map(String::from)
        .to_vec();
    assert_eq!(
        select(all, args).unwrap(),
        parse("b two\na one\ndirect").unwrap()
    );
}
