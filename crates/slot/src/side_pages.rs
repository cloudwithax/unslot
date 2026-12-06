//! Pages that open over whatever page is below them and go back to it: the time zone to pick,
//! and a release's notes to read. Neither is a place of its own to be in, so they keep their own
//! state here and the phase underneath stays as it was.

use slot_input::{Action, Btn};
use slot_ui::{wrap_text, ButtonLegend, Legend, ListPage, ListRow, TextPage, TEXT_LINES};

use crate::app::PageModel;
use crate::timezone::{self, TimeZone};

/// What a page asks of the app after a press.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    Stay,
    /// Closed: back to the page under it.
    Close,
    /// A time zone was picked.
    Pick(String),
}

#[derive(Debug)]
pub enum SidePage {
    Zones(ZonePicker),
    Notes(Notes),
}

impl SidePage {
    pub fn input(&mut self, action: Action) -> Step {
        match self {
            SidePage::Zones(z) => z.input(action),
            SidePage::Notes(n) => n.input(action),
        }
    }

    pub fn model(&self) -> PageModel {
        match self {
            SidePage::Zones(z) => PageModel::List(z.page()),
            SidePage::Notes(n) => PageModel::Text(n.page()),
        }
    }
}

fn back() -> Legend {
    Legend::new(ButtonLegend::B, "Back")
}

/// The zone picker: the regions first, then the zones of the one opened.
#[derive(Debug)]
pub struct ZonePicker {
    tz: TimeZone,
    /// The zone in force, as `timedatectl` has it.
    now: Option<String>,
    regions: Vec<String>,
    /// The region opened, and its zones, in full (`America/Chicago`).
    open: Option<(String, Vec<String>)>,
    cursor: usize,
    /// Why the last pick went nowhere.
    pub note: Option<String>,
}

impl ZonePicker {
    pub fn new(tz: &TimeZone) -> ZonePicker {
        let now = tz.current();
        let regions = tz.regions();
        let at = now
            .as_deref()
            .and_then(|z| regions.iter().position(|r| in_region(z, r)))
            .unwrap_or(0);
        ZonePicker {
            tz: tz.clone(),
            now,
            regions,
            open: None,
            cursor: at,
            note: None,
        }
    }

    fn len(&self) -> usize {
        match &self.open {
            Some((_, zones)) => zones.len(),
            None => self.regions.len(),
        }
    }

    pub fn input(&mut self, action: Action) -> Step {
        let n = self.len().max(1);
        match action {
            Action::GbaDown(Btn::Up) => self.cursor = (self.cursor + n - 1) % n,
            Action::GbaDown(Btn::Down) => self.cursor = (self.cursor + 1) % n,
            Action::GbaDown(Btn::A) | Action::Insert => return self.enter(),
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                let Some((region, _)) = self.open.take() else {
                    return Step::Close;
                };
                self.note = None;
                self.cursor = self.regions.iter().position(|r| *r == region).unwrap_or(0);
            }
            _ => {}
        }
        Step::Stay
    }

    fn enter(&mut self) -> Step {
        if let Some((_, zones)) = &self.open {
            return zones
                .get(self.cursor)
                .map_or(Step::Stay, |z| Step::Pick(z.clone()));
        }
        let Some(region) = self.regions.get(self.cursor).cloned() else {
            return Step::Stay;
        };
        if region == "UTC" {
            return Step::Pick(timezone::UTC.into());
        }
        let zones = self.tz.zones(&region);
        self.cursor = self
            .now
            .as_ref()
            .and_then(|z| zones.iter().position(|c| c == z))
            .unwrap_or(0);
        self.open = Some((region, zones));
        self.note = None;
        Step::Stay
    }

    pub fn page(&self) -> ListPage {
        let current = |zone: &str| self.now.as_deref() == Some(zone);
        let (title, rows, legend): (String, Vec<ListRow>, &str) = match &self.open {
            Some((region, zones)) => (
                region.clone(),
                zones
                    .iter()
                    .map(|z| ListRow {
                        label: place(z, region),
                        detail: if current(z) {
                            "Now".into()
                        } else {
                            String::new()
                        },
                        ..ListRow::default()
                    })
                    .collect(),
                "Set",
            ),
            None => (
                "Time Zone".to_string(),
                self.regions
                    .iter()
                    .map(|r| ListRow {
                        label: r.clone(),
                        detail: match self.now.as_deref() {
                            Some(z) if in_region(z, r) => "Now".into(),
                            _ => String::new(),
                        },
                        ..ListRow::default()
                    })
                    .collect(),
                "Open",
            ),
        };
        let status = match (&self.note, &self.now) {
            (Some(note), _) => note.clone(),
            (None, Some(z)) => format!("Now {}", timezone::label(z)),
            (None, None) => String::new(),
        };
        ListPage {
            title,
            status,
            cursor: self.cursor.min(rows.len().saturating_sub(1)),
            rows,
            legends: vec![back(), Legend::new(ButtonLegend::A, legend)],
        }
    }
}

/// Whether `zone` is in `region`; UTC has a region of its own.
fn in_region(zone: &str, region: &str) -> bool {
    match region {
        "UTC" => zone == timezone::UTC || zone == "UTC",
        _ => zone.split('/').next() == Some(region),
    }
}

/// A zone's name within its region: "Argentina / Buenos Aires".
fn place(zone: &str, region: &str) -> String {
    let within = zone
        .strip_prefix(region)
        .map_or(zone, |z| z.trim_start_matches('/'));
    within
        .split('/')
        .collect::<Vec<_>>()
        .join(" / ")
        .replace('_', " ")
}

/// A release's notes, as lines to scroll through.
#[derive(Debug)]
pub struct Notes {
    title: String,
    lines: Vec<String>,
    top: usize,
}

impl Notes {
    /// `text` is plain, as `release_notes::plain` makes it.
    pub fn new(title: &str, text: &str) -> Notes {
        Notes {
            title: title.into(),
            lines: wrap_text(text),
            top: 0,
        }
    }

    fn last_top(&self) -> usize {
        self.lines.len().saturating_sub(TEXT_LINES)
    }

    pub fn input(&mut self, action: Action) -> Step {
        let page = TEXT_LINES.saturating_sub(1).max(1);
        match action {
            Action::GbaDown(Btn::Up) => self.top = self.top.saturating_sub(1),
            Action::GbaDown(Btn::Down) => self.top = (self.top + 1).min(self.last_top()),
            Action::GbaDown(Btn::Left | Btn::L1) => self.top = self.top.saturating_sub(page),
            Action::GbaDown(Btn::Right | Btn::R1) => {
                self.top = (self.top + page).min(self.last_top())
            }
            Action::GbaDown(Btn::B | Btn::A) | Action::QuickMenu => return Step::Close,
            _ => {}
        }
        Step::Stay
    }

    pub fn page(&self) -> TextPage {
        let shown = self.lines.iter().skip(self.top).take(TEXT_LINES);
        let status = match self.last_top() {
            0 => String::new(),
            last => format!("{}%", self.top * 100 / last),
        };
        TextPage {
            title: self.title.clone(),
            status,
            lines: shown.cloned().collect(),
            legends: vec![
                Legend::new(ButtonLegend::B, "Back"),
                Legend::pair(ButtonLegend::L1, ButtonLegend::R1, "Page"),
            ],
        }
    }
}
