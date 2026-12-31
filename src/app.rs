use crate::metrics::Sample;
use crate::ssh::Message;
use std::collections::VecDeque;

#[derive(Default)]
pub struct Host {
    pub name: String,
    pub invalid: bool,
    pub error: Option<String>,
    pub sample: Option<Sample>,
    pub history: VecDeque<[Option<f64>; 3]>,
}
impl Sample {
    pub fn values(&self) -> [Option<f64>; 3] {
        [
            self.cpu,
            self.ram.map(|m| m.percent()),
            self.busiest().and_then(|g| g.usage),
        ]
    }
}
impl Host {
    pub fn new(name: String) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }
    pub fn is_online(&self) -> bool {
        self.sample.is_some() || self.invalid
    }

    pub fn update(&mut self, input: Message) {
        match input {
            Message::Connecting => self.error = None,
            Message::Sample(sample) => {
                self.sample = sample;
                self.invalid = self.sample.is_none();
                self.error = None;
                if self.history.len() == 600 {
                    self.history.pop_front();
                }
                self.history
                    .push_back(self.sample.as_ref().map(Sample::values).unwrap_or_default());
            }
            Message::Offline(e) => {
                self.invalid = false;
                self.error = Some(e);
                self.sample = None;
                self.history.clear();
            }
        }
    }
}
#[cfg(test)]
pub fn sample(text: &str) -> Message {
    Message::Sample(crate::metrics::Parser::default().parse(text))
}

#[test]
fn bounded() {
    let mut h = Host::default();
    for _ in 0..601 {
        h.update(sample(include_str!("../tests/fixtures/mac")));
    }
    assert_eq!(h.history.len(), 600);
    h.update(Message::Offline("lost".into()));
    assert!(h.sample.is_none() && h.history.is_empty());
    h.update(Message::Connecting);
    assert!(h.error.is_none() && !h.invalid && h.sample.is_none());
}

#[test]
fn missing_measurement_keeps_history() {
    let mut h = Host::default();
    let mac = include_str!("../tests/fixtures/mac");
    h.update(sample(mac));
    h.update(sample("broken"));
    assert!(h.invalid && h.error.is_none() && h.sample.is_none());
    assert_eq!(h.history[1], [None; 3]);
    h.update(sample(mac));
    assert!(!h.invalid);
    assert_eq!(h.history[0], h.history[2]);
}
