//! Pure layout and view-model builder for Cart Studio, adapted from upstream
//! `BrandonKowalski/slot` and generalized to all 41 moulds and ScreenScraper cutouts.

use slot_store::{Outline, ShellChoice, ShellFinish};
use slot_ui::palette::{chip_grid, Chip};
use slot_ui::{face_size, mould_of, mould_size, shell_presets};

use crate::studio::{LabelKind, Legend, Row, Screen, Studio, Target};

pub const CART_TILT: f32 = -7.0;
pub const FOOTER_TOP: f32 = 422.0;
pub const CHIP_SIZE: f32 = 48.0;
const CHIP_STEP: f32 = 54.0;
const GRID_W: f32 = 4.0 * CHIP_STEP + CHIP_SIZE;
const GRID_TOP: f32 = 64.0;
const GRID_BOTTOM: f32 = 408.0;
const EDGE: f32 = 24.0;
const ALERT_ERROR: [f32; 4] = [0.80, 0.10, 0.10, 0.95];
const ALERT_WARN: [f32; 4] = [0.78, 0.45, 0.02, 0.95];
const ALERT_LINES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    Heading,
    Detail,
    Digit,
    DigitOn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Cart,
    Text {
        text: String,
        style: Style,
        align: Align,
        x: f32,
        y: f32,
        alpha: f32,
        scale: f32,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
    },
    Chip {
        cell: u32,
        row: u32,
        x: f32,
        y: f32,
        selected: bool,
    },
    Dot {
        x: f32,
        y: f32,
        size: f32,
        alpha: f32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub items: Vec<Item>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub margin: f32,
    pub edge: f32,
    pub cart_x: f32,
    pub cart_y: f32,
    pub cart_w: f32,
    pub cart_h: f32,
}

pub fn layout(canvas_w: f32, studio: &Studio) -> Layout {
    let narrow = canvas_w < 700.0;
    let shaped = studio.shaped();
    let (raw_w, raw_h) = if studio.using_render() {
        face_size(&shaped)
    } else {
        mould_size(mould_of(&shaped))
    };
    let max_w = if narrow { 250.0 } else { 310.0 };
    let max_h = if narrow { 270.0 } else { 300.0 };
    let scale = (max_w / raw_w.max(1) as f32).min(max_h / raw_h.max(1) as f32);
    let cart_w = (raw_w as f32 * scale).round();
    let cart_h = (raw_h as f32 * scale).round();
    let (sin, cos) = CART_TILT.to_radians().abs().sin_cos();
    let wide = cart_w * cos + cart_h * sin;
    let right_col = GRID_W.max(270.0);
    let margin = ((canvas_w - wide - right_col) / 3.0).floor().max(EDGE);
    Layout {
        margin,
        edge: margin + wide,
        cart_x: margin + (wide - cart_w) / 2.0,
        cart_y: ((FOOTER_TOP - cart_h) / 2.0).floor(),
        cart_w,
        cart_h,
    }
}

/// `line` broken at spaces into lines of at most `width` characters.
pub(crate) fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in line.split_whitespace() {
        match out.last_mut() {
            Some(last) if last.chars().count() + 1 + word.chars().count() <= width.max(8) => {
                last.push(' ');
                last.push_str(word);
            }
            _ => out.push(word.to_string()),
        }
    }
    out
}

fn text(text: impl Into<String>, style: Style, align: Align, x: f32, y: f32, alpha: f32) -> Item {
    Item::Text {
        text: text.into(),
        style,
        align,
        x,
        y,
        alpha,
        scale: 1.0,
    }
}

fn preset_name(color: [u8; 3], finish: ShellFinish) -> Option<&'static str> {
    shell_presets().into_iter().find_map(|(name, s)| {
        let same = matches!(
            (s.finish, finish),
            (slot_ui::Finish::Solid, ShellFinish::Solid)
                | (slot_ui::Finish::Translucent, ShellFinish::Clear)
                | (slot_ui::Finish::Glitter, ShellFinish::Glitter)
        );
        (same && s.colour == color).then_some(name)
    })
}

fn shell_name(studio: &Studio, shell: Option<ShellChoice>) -> String {
    match shell {
        None => "Automatic".into(),
        Some(s) if s == studio.auto && !studio.has_render => "Automatic".into(),
        Some(s) => preset_name(s.colour, s.finish)
            .unwrap_or_else(|| {
                if s.colour == studio.auto.colour {
                    "Automatic"
                } else {
                    "Custom"
                }
            })
            .into(),
    }
}

fn ground_name(ground: Option<[u8; 3]>) -> String {
    match ground {
        None => "Automatic".into(),
        Some(g) => shell_presets()
            .into_iter()
            .find(|(_, s)| s.colour == g)
            .map_or("Custom", |(n, _)| n)
            .into(),
    }
}

pub fn kind_name(kind: LabelKind) -> &'static str {
    match kind {
        LabelKind::Existing => "Current Label",
        LabelKind::Real => "Real Label",
        LabelKind::Logo => "Logo + Gradient",
        LabelKind::BoxArt => "Box Art",
        LabelKind::Text => "Text Label",
    }
}

fn row_name(row: Row) -> &'static str {
    match row {
        Row::Style => "Cart Style",
        Row::Label => "Label",
        Row::LabelColor => "Label Color",
        Row::Color => "Shell Color",
        Row::Finish => "Finish",
        Row::Shape => "Shape",
    }
}

fn row_detail(s: &Studio, row: Row) -> (String, Option<(usize, usize)>) {
    let shell = s.current_shell();
    match row {
        Row::Style => {
            if s.using_render() {
                ("ScreenScraper".into(), Some((0, 2)))
            } else {
                ("Custom Cart".into(), Some((1, 2)))
            }
        }
        Row::Label => (kind_name(s.wearing).into(), None),
        Row::LabelColor => (ground_name(s.ground), None),
        Row::Color => (shell_name(s, s.shell), None),
        Row::Finish => {
            if s.has_clear() {
                let (name, idx) = match shell.finish {
                    ShellFinish::Solid => ("Solid", 0),
                    ShellFinish::Clear => ("Clear", 1),
                    ShellFinish::Glitter => ("Glitter", 2),
                };
                (name.into(), Some((idx, 3)))
            } else {
                let (name, idx) = match shell.finish {
                    ShellFinish::Glitter => ("Glitter", 1),
                    _ => ("Solid", 0),
                };
                (name.into(), Some((idx, 2)))
            }
        }
        Row::Shape => {
            let (name, idx) = match shell.outline {
                Outline::Auto => ("Automatic", 0),
                Outline::Notched => ("Notched", 1),
                Outline::Rounded => ("Rounded", 2),
            };
            (name.into(), Some((idx, 3)))
        }
    }
}

pub fn legend_label(legend: Legend) -> (&'static str, &'static str) {
    match legend {
        Legend::Back => ("B", "Back"),
        Legend::Open => ("A", "Open"),
        Legend::Change => ("", "Change"),
        Legend::ChangeVertical => ("", "Change"),
        Legend::Apply => ("A", "Apply"),
        Legend::Move => ("", "Pick"),
        Legend::Reset => ("X", "Reset"),
        Legend::Hex => ("Y", "Hex"),
    }
}

pub fn view(canvas_w: f32, s: &Studio) -> View {
    let lay = layout(canvas_w, s);
    let mut items = vec![Item::Cart];
    let right_x = (lay.edge + lay.margin)
        .min(canvas_w - GRID_W - EDGE)
        .max(lay.edge + 16.0);
    let right_w = (canvas_w - right_x - EDGE).max(200.0);

    match s.screen {
        Screen::List { row } => {
            let rows = s.rows();
            let pitch = 58.0;
            let total_h = rows.len() as f32 * pitch;
            let top = ((FOOTER_TOP - total_h) / 2.0).floor().max(48.0);
            for (i, &r) in rows.iter().enumerate() {
                let selected = i == row;
                let y = top + i as f32 * pitch;
                let alpha = if selected { 1.0 } else { 0.45 };
                if selected {
                    items.push(Item::Rect {
                        x: right_x - 10.0,
                        y: y - 6.0,
                        w: right_w + 14.0,
                        h: 50.0,
                        color: [1.0, 1.0, 1.0, 0.12],
                    });
                }
                items.push(text(
                    row_name(r),
                    Style::Heading,
                    Align::Left,
                    right_x,
                    y,
                    alpha,
                ));
                let (mut detail, dots) = row_detail(s, r);
                if let (Row::Label, Some((error, title, _))) = (r, s.art_alert()) {
                    items.push(Item::Rect {
                        x: right_x - 10.0,
                        y: y - 6.0,
                        w: 5.0,
                        h: 50.0,
                        color: if error { ALERT_ERROR } else { ALERT_WARN },
                    });
                    detail = format!("{detail} — {title}");
                }
                items.push(text(
                    detail,
                    Style::Detail,
                    Align::Left,
                    right_x,
                    y + 24.0,
                    if selected { 0.92 } else { 0.50 },
                ));
                if let Some((idx, count)) = dots {
                    for d in 0..count {
                        items.push(Item::Dot {
                            x: right_x + right_w - 8.0 - (count - 1 - d) as f32 * 14.0,
                            y: y + 14.0,
                            size: 6.0,
                            alpha: if d == idx { 0.95 } else { 0.25 },
                        });
                    }
                }
            }
        }
        Screen::Label { at, .. } => {
            items.push(text(
                "Label",
                Style::Heading,
                Align::Left,
                right_x,
                56.0,
                0.95,
            ));
            let mut top = 126.0;
            if let Some((error, title, why)) = s.art_alert() {
                let lines: Vec<String> = why
                    .iter()
                    .flat_map(|w| wrap(w, (right_w / 8.0) as usize))
                    .take(ALERT_LINES)
                    .collect();
                let h = 44.0 + lines.len() as f32 * 20.0;
                items.push(Item::Rect {
                    x: right_x - 10.0,
                    y: 82.0,
                    w: right_w + 14.0,
                    h,
                    color: if error { ALERT_ERROR } else { ALERT_WARN },
                });
                items.push(Item::Rect {
                    x: right_x - 10.0,
                    y: 82.0,
                    w: 5.0,
                    h,
                    color: [1.0, 1.0, 1.0, 0.9],
                });
                items.push(text(
                    title,
                    Style::Heading,
                    Align::Left,
                    right_x + 4.0,
                    88.0,
                    1.0,
                ));
                for (i, line) in lines.into_iter().enumerate() {
                    items.push(text(
                        line,
                        Style::Detail,
                        Align::Left,
                        right_x + 4.0,
                        116.0 + i as f32 * 20.0,
                        1.0,
                    ));
                }
                top = 82.0 + h + 18.0;
            } else {
                let status = if s.fetching {
                    "Fetching from ScreenScraper & libretro..."
                } else {
                    "Pick a label to preview & apply"
                };
                items.push(text(
                    status,
                    Style::Detail,
                    Align::Left,
                    right_x,
                    84.0,
                    0.58,
                ));
            }

            let pitch = 46.0;
            for (i, &kind) in s.label_choices.iter().enumerate() {
                let selected = i == at;
                let y = top + i as f32 * pitch;
                if selected {
                    items.push(Item::Rect {
                        x: right_x - 10.0,
                        y: y - 6.0,
                        w: right_w + 14.0,
                        h: 38.0,
                        color: [1.0, 1.0, 1.0, 0.14],
                    });
                }
                items.push(text(
                    kind_name(kind),
                    Style::Heading,
                    Align::Left,
                    right_x,
                    y,
                    if selected { 1.0 } else { 0.5 },
                ));
            }
        }
        Screen::Chips { target, at } => {
            let heading = match target {
                Target::Shell => "Shell Color",
                Target::Label => "Label Color",
            };
            items.push(text(
                heading,
                Style::Heading,
                Align::Left,
                right_x,
                24.0,
                0.95,
            ));
            let grid = chip_grid(right_x, GRID_TOP);
            let at = at.min(grid.len().saturating_sub(1));
            let picked = grid[at];
            let scroll = ((picked.y + CHIP_SIZE) - GRID_BOTTOM).max(0.0);
            let presets = shell_presets();
            let row_idx = match target {
                Target::Shell => 0,
                Target::Label => 1,
            };
            for (i, p) in grid.iter().enumerate() {
                let y = p.y - scroll;
                if y + CHIP_SIZE < GRID_TOP - 4.0 || y > GRID_BOTTOM + 4.0 {
                    continue;
                }
                let cell = match p.chip {
                    Chip::Preset(k) => k as u32,
                    Chip::Current => presets.len() as u32,
                    Chip::Auto => presets.len() as u32 + 1,
                    Chip::Custom => presets.len() as u32 + 2,
                };
                items.push(Item::Chip {
                    cell,
                    row: row_idx,
                    x: p.x,
                    y,
                    selected: i == at,
                });
            }
            let caption = match picked.chip {
                Chip::Current => "Current".to_string(),
                Chip::Auto => "Automatic".to_string(),
                Chip::Custom => "Custom RGB...".to_string(),
                Chip::Preset(k) => presets[k].0.to_string(),
            };
            items.push(text(
                caption,
                Style::Detail,
                Align::Center,
                lay.cart_x + lay.cart_w / 2.0,
                (lay.cart_y + lay.cart_h + 18.0).min(FOOTER_TOP - 28.0),
                0.92,
            ));
        }
        Screen::Custom {
            target,
            rgb,
            channel,
            ..
        } => {
            let heading = match target {
                Target::Shell => "Custom Shell",
                Target::Label => "Custom Label",
            };
            items.push(text(
                heading,
                Style::Heading,
                Align::Left,
                right_x,
                60.0,
                0.95,
            ));
            items.push(text(
                format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
                Style::Detail,
                Align::Left,
                right_x,
                92.0,
                0.85,
            ));
            let labels = ["Red", "Green", "Blue"];
            let bar_w = right_w.min(240.0);
            let segs = 24usize;
            for ch in 0..3 {
                let y = 148.0 + ch as f32 * 72.0;
                let active = ch == channel;
                items.push(text(
                    format!("{}  {}", labels[ch], rgb[ch]),
                    Style::Detail,
                    Align::Left,
                    right_x,
                    y,
                    if active { 1.0 } else { 0.5 },
                ));
                let by = y + 26.0;
                let sw = bar_w / segs as f32;
                for s_i in 0..segs {
                    let v = (s_i * 255 / (segs - 1)) as u8;
                    let mut c = rgb;
                    c[ch] = v;
                    items.push(Item::Rect {
                        x: right_x + s_i as f32 * sw,
                        y: by,
                        w: sw + 0.5,
                        h: if active { 18.0 } else { 12.0 },
                        color: [
                            c[0] as f32 / 255.0,
                            c[1] as f32 / 255.0,
                            c[2] as f32 / 255.0,
                            1.0,
                        ],
                    });
                }
                let knob_x = right_x + (rgb[ch] as f32 / 255.0) * bar_w - 3.0;
                items.push(Item::Rect {
                    x: knob_x,
                    y: by - 4.0,
                    w: 6.0,
                    h: if active { 26.0 } else { 20.0 },
                    color: [1.0, 1.0, 1.0, if active { 1.0 } else { 0.6 }],
                });
            }
        }
        Screen::Hex {
            target,
            digits,
            pos,
            ..
        } => {
            let heading = match target {
                Target::Shell => "Shell Hex",
                Target::Label => "Label Hex",
            };
            items.push(text(
                heading,
                Style::Heading,
                Align::Left,
                right_x,
                96.0,
                0.95,
            ));
            items.push(text("#", Style::Digit, Align::Left, right_x, 182.0, 0.7));
            let step_x = 36.0;
            for (i, &d) in digits.iter().enumerate() {
                let x = right_x + 26.0 + i as f32 * step_x;
                let selected = i == pos;
                if selected {
                    items.push(Item::Rect {
                        x: x - 4.0,
                        y: 174.0,
                        w: 30.0,
                        h: 44.0,
                        color: [1.0, 1.0, 1.0, 0.16],
                    });
                }
                items.push(text(
                    format!("{d:X}"),
                    if selected {
                        Style::DigitOn
                    } else {
                        Style::Digit
                    },
                    Align::Center,
                    x + 11.0,
                    182.0,
                    if selected { 1.0 } else { 0.55 },
                ));
            }
        }
    }

    View { items }
}
