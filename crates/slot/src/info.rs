//! What ScreenScraper knows about a game besides its art: the synopsis, year, genre, developer,
//! publisher and player count, kept for the shelf's Info page.
//!
//! Each game has one small file, `Labels/<system>/Info/<game>.txt`: `key=value` lines with the
//! synopsis last, running to the end of the file. One file a game is cheap to read for the one
//! game on show, is written whole in a single atomic step, and survives updates; it sits in its
//! own folder, as the pictures of real carts do, so nothing that lists a system's labels sees
//! it. Game Art's Clear All Art leaves it be, since it is not art and costs a lookup to fetch.
//! A file with no fields in it says ScreenScraper was asked and knew nothing, so it is not asked
//! again.

use std::path::{Path, PathBuf};

use serde_json::Value;
use slot_store::Platform;

/// The folder, in a system's `Labels`, the files go in.
pub const DIR: &str = "Info";

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GameInfo {
    pub year: String,
    pub genre: String,
    pub developer: String,
    pub publisher: String,
    pub players: String,
    pub synopsis: String,
}

impl GameInfo {
    /// Whether there is nothing to show.
    pub fn is_empty(&self) -> bool {
        *self == GameInfo::default()
    }

    /// The file's text: a line a field that is there, then the synopsis.
    pub fn format(&self) -> String {
        let one = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut out = String::new();
        for (key, value) in [
            ("year", &self.year),
            ("genre", &self.genre),
            ("developer", &self.developer),
            ("publisher", &self.publisher),
            ("players", &self.players),
        ] {
            if !value.trim().is_empty() {
                out += &format!("{key}={}\n", one(value));
            }
        }
        if !self.synopsis.trim().is_empty() {
            out += &format!("synopsis={}\n", self.synopsis.trim());
        }
        out
    }

    /// What `format` wrote. Lines it does not know are passed over.
    pub fn parse(text: &str) -> GameInfo {
        let mut info = GameInfo::default();
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim().to_string();
            match key.trim() {
                "year" => info.year = value,
                "genre" => info.genre = value,
                "developer" => info.developer = value,
                "publisher" => info.publisher = value,
                "players" => info.players = value,
                "synopsis" => {
                    let rest: Vec<&str> = lines.by_ref().collect();
                    info.synopsis = std::iter::once(value.as_str())
                        .chain(rest)
                        .collect::<Vec<_>>()
                        .join("\n")
                        .trim()
                        .to_string();
                }
                _ => {}
            }
        }
        info
    }
}

/// Where a game's file is.
pub fn path(root: &Path, platform: Platform, stem: &str) -> PathBuf {
    root.join("Labels")
        .join(platform.dir_name())
        .join(DIR)
        .join(format!("{stem}.txt"))
}

/// Whether ScreenScraper has been asked about the game, whatever it said.
pub fn asked(root: &Path, platform: Platform, stem: &str) -> bool {
    path(root, platform, stem).is_file()
}

/// A game's info, if it has any.
pub fn read(root: &Path, platform: Platform, stem: &str) -> Option<GameInfo> {
    let text = std::fs::read_to_string(path(root, platform, stem)).ok()?;
    Some(GameInfo::parse(&text)).filter(|i| !i.is_empty())
}

pub fn write(root: &Path, platform: Platform, stem: &str, info: &GameInfo) -> std::io::Result<()> {
    let path = path(root, platform, stem);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    slot_store::atomic_write(&path, info.format().as_bytes())
}

/// The language a ScreenScraper region is mostly written in.
fn language_of(region: &str) -> &'static str {
    match region.to_ascii_lowercase().as_str() {
        "fr" | "ca" => "fr",
        "de" => "de",
        "es" | "mx" => "es",
        "it" => "it",
        "pt" | "br" => "pt",
        "jp" => "ja",
        "kr" => "ko",
        "cn" | "tw" | "hk" => "zh",
        "ru" => "ru",
        "nl" => "nl",
        "se" => "sv",
        "dk" => "da",
        "no" => "no",
        "fi" => "fi",
        "pl" => "pl",
        "tr" => "tr",
        "gr" => "el",
        "cz" => "cs",
        "hu" => "hu",
        _ => "en",
    }
}

/// Text with the character references HTML puts in it turned back into characters.
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
            let ch = match &rest[1..end] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                num => {
                    let num = num.strip_prefix('#')?;
                    let code = match num.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => num.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((ch, end))
        });
        match decoded {
            Some((ch, end)) => {
                out.push(ch);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The text of the entry of `list` whose `key` is first in `prefer`, else the first entry's.
fn pick(list: &Value, key: &str, prefer: &[&str]) -> Option<String> {
    let list = list.as_array()?;
    let text = |e: &Value| {
        e["text"]
            .as_str()
            .map(|t| unescape(t).trim().to_string())
            .filter(|t| !t.is_empty())
    };
    prefer
        .iter()
        .find_map(|want| {
            list.iter()
                .find(|e| {
                    e[key]
                        .as_str()
                        .is_some_and(|v| v.eq_ignore_ascii_case(want))
                })
                .and_then(text)
        })
        .or_else(|| list.iter().find_map(text))
}

/// A name that is a bare `{"text": ...}` object, as the developer, publisher and players are.
fn named(v: &Value) -> String {
    v["text"]
        .as_str()
        .map(|t| unescape(t).trim().to_string())
        .unwrap_or_default()
}

/// The info in a `jeuInfos` answer, in the language of the player's `region` preference (as in
/// `screenscraper.conf`) else English else any, and the release date of that region else the
/// world's, the USA's, Europe's or any. None when the answer is not one or has none of it.
pub fn from_screenscraper(answer: &str, region: Option<&str>) -> Option<GameInfo> {
    let json: Value = serde_json::from_str(answer).ok()?;
    let game = &json["response"]["jeu"];
    if !game.is_object() {
        return None;
    }
    let regions: Vec<&str> = region
        .into_iter()
        .flat_map(|r| r.split(','))
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .collect();
    let mut langs: Vec<&str> = regions.iter().map(|r| language_of(r)).collect();
    langs.push("en");
    let mut dates = regions.clone();
    dates.extend(["wor", "us", "eu", "ss", "jp"]);

    let year = pick(&game["dates"], "region", &dates)
        .map(|d| d.chars().take(4).collect::<String>())
        .filter(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or_default();
    let mut genres: Vec<String> = Vec::new();
    for genre in game["genres"].as_array().into_iter().flatten() {
        if let Some(name) = pick(&genre["noms"], "langue", &langs) {
            if !genres.contains(&name) {
                genres.push(name);
            }
        }
    }
    genres.truncate(3);
    let info = GameInfo {
        year,
        genre: genres.join(", "),
        developer: named(&game["developpeur"]),
        publisher: named(&game["editeur"]),
        players: named(&game["joueurs"]),
        synopsis: pick(&game["synopsis"], "langue", &langs).unwrap_or_default(),
    };
    Some(info).filter(|i| !i.is_empty())
}

/// What the Info page says about a game, as its lines, before they are cut into pages.
pub fn lines(cart: &slot_store::Cart, info: Option<&GameInfo>, played_secs: u64) -> Vec<String> {
    let mut lines = slot_ui::wrap_text(&slot_ui::label_text(cart));
    let system = cart.platform.name();
    lines.push(
        match info.map(|i| i.year.as_str()).filter(|y| !y.is_empty()) {
            Some(year) => format!("{system} · {year}"),
            None => system.to_string(),
        },
    );
    let Some(info) = info else {
        lines.push(String::new());
        lines.push("No info for this game yet.".into());
        lines.push("Game Art finds it, with ScreenScraper.".into());
        return lines;
    };
    let mut fact = |text: String| lines.extend(slot_ui::wrap_text(&text));
    if !info.genre.is_empty() {
        fact(format!("Genre: {}", info.genre));
    }
    match (info.developer.as_str(), info.publisher.as_str()) {
        ("", "") => {}
        (made, "") => fact(format!("Made by {made}")),
        ("", published) => fact(format!("Published by {published}")),
        (made, published) if made == published => fact(format!("Made and published by {made}")),
        (made, published) => fact(format!("Made by {made}, published by {published}")),
    }
    if !info.players.is_empty() {
        fact(format!("Players: {}", info.players));
    }
    fact(match played_secs {
        0 => "Not played yet".into(),
        secs => format!("Played {}", crate::playtime::format_duration(secs)),
    });
    if !info.synopsis.is_empty() {
        lines.push(String::new());
        lines.extend(slot_ui::wrap_text(&info.synopsis));
    }
    lines
}

/// One page of a game's Info, and how many pages there are. `page` is kept within them.
pub fn page(
    cart: &slot_store::Cart,
    info: Option<&GameInfo>,
    played_secs: u64,
    page: usize,
) -> (slot_ui::TextPage, usize) {
    let lines = lines(cart, info, played_secs);
    let pages = lines.len().div_ceil(slot_ui::TEXT_LINES).max(1);
    let page = page.min(pages - 1);
    let mut legends = vec![slot_ui::Legend::new(slot_ui::ButtonLegend::B, "Back")];
    if pages > 1 {
        legends.push(slot_ui::Legend::pair(
            slot_ui::ButtonLegend::Left,
            slot_ui::ButtonLegend::Right,
            "Page",
        ));
    }
    let page_lines = lines
        .into_iter()
        .skip(page * slot_ui::TEXT_LINES)
        .take(slot_ui::TEXT_LINES)
        .collect();
    let model = slot_ui::TextPage {
        title: "Info".into(),
        status: if pages > 1 {
            format!("Page {} of {pages}", page + 1)
        } else {
            String::new()
        },
        lines: page_lines,
        legends,
    };
    (model, pages)
}
