use std::collections::BTreeMap;
#[derive(Default, Debug)]
pub struct Sample {
    pub gpus: Vec<Gpu>,
    busiest: Option<usize>,
    pub cpu: Option<f64>,
    pub cores: Vec<(u32, f64)>,
    pub ram: Option<Memory>,
}
#[derive(Clone, Copy, Debug)]
pub struct Memory {
    pub used: f64,
    pub total: f64,
}
impl Memory {
    fn new(used: f64, total: f64) -> Option<Self> {
        (total.is_finite() && total > 0. && (0.0..=total).contains(&used))
            .then_some(Self { used, total })
    }
    pub fn percent(self) -> f64 {
        self.used / self.total * 100.
    }
}

#[derive(Default)]
pub struct Parser {
    previous: BTreeMap<Option<u32>, (u64, u64)>,
}

fn value(text: &str, key: &str) -> Option<f64> {
    text.lines()
        .find_map(|l| l.strip_prefix(key))?
        .split_whitespace()
        .next()?
        .trim_end_matches('.')
        .parse()
        .ok()
}

impl Parser {
    pub fn parse(&mut self, text: &str) -> Option<Sample> {
        let previous = std::mem::take(&mut self.previous);
        let mut sample = Sample::default();
        match text.lines().next()? {
            "Linux" => {
                let mut current = BTreeMap::new();
                for line in text.lines().filter(|l| l.starts_with("cpu")) {
                    let mut fields = line.split_whitespace();
                    let suffix = fields.next()?.strip_prefix("cpu")?;
                    let mut total = 0u64;
                    let mut idle = 0u64;
                    for i in 0..8 {
                        let Some(field) = fields.next() else {
                            if i < 5 {
                                return None;
                            }
                            break;
                        };
                        let ticks = field.parse::<u64>().ok()?;
                        total = total.checked_add(ticks)?;
                        if i == 3 || i == 4 {
                            idle += ticks;
                        }
                    }
                    let id = if suffix.is_empty() {
                        None
                    } else {
                        Some(suffix.parse::<u32>().ok()?)
                    };
                    if current.insert(id, (total, idle)).is_some() {
                        return None;
                    }
                }
                if !current.contains_key(&None) {
                    return None;
                }
                for (&id, &(total, idle)) in &current {
                    let Some(&(old, rest)) = previous.get(&id) else {
                        continue;
                    };
                    if total > old && idle >= rest && idle - rest <= total - old {
                        let pct = 100. * (1. - (idle - rest) as f64 / (total - old) as f64);
                        if let Some(id) = id {
                            sample.cores.push((id, pct))
                        } else {
                            sample.cpu = Some(pct)
                        }
                    }
                }
                self.previous = current;
                if let (Some(total), Some(free)) =
                    (value(text, "MemTotal:"), value(text, "MemAvailable:"))
                {
                    sample.ram = Memory::new((total - free) / 1024., total / 1024.);
                }
            }
            "Darwin" => {
                sample = darwin(text)?;
            }
            _ => return None,
        }
        if sample.gpus.is_empty() {
            sample.gpus = text.lines().filter_map(gpu).collect();
        }
        sample.busiest = sample
            .gpus
            .iter()
            .enumerate()
            .filter(|(_, g)| g.usage.is_some())
            .max_by(|(_, a), (_, b)| a.usage.partial_cmp(&b.usage).unwrap())
            .map(|(i, _)| i);
        Some(sample)
    }
}

impl Sample {
    pub fn busiest(&self) -> Option<&Gpu> {
        self.busiest.map(|i| &self.gpus[i])
    }
}
#[test]
fn linux() {
    let mut p = Parser::default();
    let text = include_str!("../tests/fixtures/linux");
    assert!(p.parse(text).unwrap().cpu.is_none());
    let s = p.parse(&text.replace("10 0 0 10", "15 0 0 25")).unwrap();
    assert_eq!(s.cpu, Some(25.));
    assert_eq!(s.cores, [(0, 25.)]);
    assert_eq!(s.ram.unwrap().percent(), 75.);
    assert!(p.parse("Linux\ncpu garbage").is_none());
    assert!(p.parse("Linux\ncpu 30 0 0 30 0").unwrap().cpu.is_none());
    assert_eq!(p.parse("Linux\ncpu 40 0 0 40 0").unwrap().cpu, Some(50.));
}

#[derive(Debug)]
pub struct Gpu {
    pub name: String,
    pub usage: Option<f64>,
    pub memory: Option<Memory>,
}
fn percent(x: f64) -> Option<f64> {
    (0.0..=100.).contains(&x).then_some(x)
}
fn gpu(line: &str) -> Option<Gpu> {
    if let Some(load) = line.strip_prefix("Jetson ") {
        return Some(Gpu {
            name: "Jetson".into(),
            usage: percent(load.trim().parse::<f64>().ok()? / 10.),
            memory: None,
        });
    }
    let mut fields = line.strip_prefix("GPU ")?.rsplitn(4, ',').map(str::trim);
    let total = fields.next()?.parse().ok();
    let used = fields.next()?.parse().ok();
    let usage = fields.next()?.parse().ok().and_then(percent);
    let name = fields
        .next()?
        .chars()
        .filter(|c| !c.is_control())
        .take(96)
        .collect();
    let memory = used.zip(total).and_then(|(u, t)| Memory::new(u, t));
    Some(Gpu {
        name,
        usage,
        memory,
    })
}

#[test]
fn devices() {
    let input = "Linux\ncpu 1 2 3 4 5\nGPU A, 12, 32, 64\nGPU B, 93, N/A, N/A\nGPU C, N/A, 0, 0";
    let s = Parser::default().parse(input).unwrap();
    assert_eq!(s.gpus.len(), 3);
    assert_eq!(s.busiest().unwrap().name, "B");
    assert_eq!(s.gpus[0].memory.unwrap().percent(), 50.);
    assert_eq!(s.gpus[1].usage, Some(93.));
    assert!(s.gpus[2].usage.is_none() && s.gpus[2].memory.is_none());
    assert_eq!(gpu("Jetson 456").unwrap().usage, Some(45.6));
}

fn darwin(text: &str) -> Option<Sample> {
    let idle = text
        .lines()
        .find(|l| l.starts_with("CPU usage:"))?
        .trim_end()
        .strip_suffix("% idle")?
        .split_whitespace()
        .last()?
        .parse::<f64>()
        .ok()?;
    let mut sample = Sample {
        cpu: percent(100. - idle),
        ..Sample::default()
    };
    sample.ram = (|| {
        let size = value(text, "Mach Virtual Memory Statistics: (page size of ")?;
        let pages = value(text, "Pages active:")?
            + value(text, "Pages wired down:")?
            + value(text, "Pages occupied by compressor:")?;
        Memory::new(
            size * pages / 1048576.,
            value(text, "hw.memsize:")? / 1048576.,
        )
    })();
    if let Some((_, raw)) = text.split_once("\"Device Utilization %\"") {
        let usage = raw
            .trim_start()
            .trim_start_matches('=')
            .trim_start()
            .split([',', '}'])
            .next()?
            .trim()
            .parse()
            .ok()
            .and_then(percent);
        sample.gpus.push(Gpu {
            name: "Apple GPU".into(),
            usage,
            memory: None,
        });
    }
    Some(sample)
}
#[test]
fn apple() {
    let s = Parser::default()
        .parse(&include_str!("../tests/fixtures/mac").replace("idle", "idle "))
        .unwrap();
    assert_eq!(s.cpu, Some(20.));
    assert_eq!(s.ram.unwrap().percent(), 50.);
    assert_eq!(s.gpus[0].usage, Some(0.));
    assert!(s.gpus[0].memory.is_none());
}

#[test]
fn sparse_cores() {
    let mut p = Parser::default();
    p.parse("Linux\ncpu 10 0 0 10 0\ncpu0 10 0 0 10 0\ncpu2 1 0 0 2 0");
    let s = p
        .parse("Linux\ncpu 12 0 0 11 0\ncpu2 3 0 0 2 0\ncpu4 2 0 0 3 0")
        .unwrap();
    assert_eq!(s.cores, [(2, 100.)]);
}

#[test]
fn require_one_aggregate() {
    for bad in [
        "cpu 1 2 3 4",
        "cpu 18446744073709551615 1 0 0 0",
        "cpu0 30 0 0 30 0",
        "cpu 1 2 3 4 5\ncpu 1 2 3 4 5",
        "cpu 1 2 3 4 5\ncpux 1 2 3 4 5",
    ] {
        assert!(Parser::default().parse(&format!("Linux\n{bad}")).is_none());
    }
}
