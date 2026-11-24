//! A page of rows slot fills at run time: the Wi-Fi networks in range, the Bluetooth devices
//! nearby. Drawn whole into one picture each time it changes, like the keyboard.

use slot_gfx::Draw;

use crate::cart::CartFace;
use crate::hud::Millis;
use crate::page::{
    label_into, label_left, legends_into, over, rounded, shrink, Legend, DIM, INK, LIT, LIT_INK,
};
use crate::plate::UndoFace;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ListRow {
    pub label: String,
    /// What is said of it on the right: "Connected", "Saved".
    pub detail: String,
    /// Signal strength, 0 to 3 bars, for a row that has one.
    pub bars: Option<u8>,
    /// A small picture before the label: a game's cart, card or disc with its label on.
    pub icon: Option<ListIcon>,
}

/// A row's picture, no taller than a row leaves room for.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ListIcon {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

/// How tall a row's picture is drawn, and the room kept for it however wide it is, so the
/// labels after it line up.
pub const ICON_H: u32 = 38;
const ICON_BOX: u32 = 52;

impl ListIcon {
    /// A cart's face, shrunk to a row's picture.
    pub fn of(face: &CartFace) -> ListIcon {
        let (rgba, w) = shrink(&face.rgba, face.w, face.h, ICON_H);
        // Wider than the room for it, it is shrunk again to fit across.
        if w > ICON_BOX {
            let h = (ICON_H * ICON_BOX / w).max(1);
            let (rgba, w) = shrink(&face.rgba, face.w, face.h, h);
            return ListIcon { rgba, w, h };
        }
        ListIcon { rgba, w, h: ICON_H }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ListPage {
    pub title: String,
    /// A line under the title: what is happening, or what went wrong.
    pub status: String,
    pub rows: Vec<ListRow>,
    pub cursor: usize,
    /// What each button does here, for the row the cursor is on.
    pub legends: Vec<Legend>,
}

pub const LIST_W: u32 = 680;
pub const LIST_H: u32 = 440;
/// How many rows are in view at once. A longer list scrolls to keep the cursor in view.
pub const LIST_ROWS: usize = 7;

const TITLE_H: u32 = 32;
const STATUS_Y: u32 = 34;
const STATUS_H: u32 = 26;
const ROWS_Y: u32 = 70;
const ROW_H: u32 = 46;
const ROW_PAD: u32 = 18;
const HINTS_H: u32 = 40;
const BARS_W: u32 = 34;
const DETAIL_W: u32 = 150;

/// The throbber's dots: their size and pitch, and how long one wave takes to cross them.
const THROB_DOT: f32 = 7.0;
const THROB_PITCH: f32 = 11.0;
const THROB_MS: Millis = 1100;
/// An unlit dot, as faint as an unlit signal bar.
const THROB_FAINT: f32 = 0x50 as f32 / 255.0;

/// The first row in view of `rows` with the cursor on `cursor`: the window keeps the cursor as
/// near its middle as the ends allow.
fn first_shown(rows: usize, cursor: usize) -> usize {
    if rows <= LIST_ROWS {
        return 0;
    }
    cursor.saturating_sub(LIST_ROWS / 2).min(rows - LIST_ROWS)
}

impl ListPage {
    pub fn first_shown(&self) -> usize {
        first_shown(self.rows.len(), self.cursor)
    }

    pub fn face(&self) -> UndoFace {
        let mut rgba = vec![0u8; (LIST_W * LIST_H * 4) as usize];
        label_into(
            &mut rgba,
            LIST_W,
            (0, 0, LIST_W, TITLE_H),
            &self.title,
            DIM,
            20.0,
            true,
        );
        label_into(
            &mut rgba,
            LIST_W,
            (0, STATUS_Y, LIST_W, STATUS_H),
            &self.status,
            INK,
            18.0,
            false,
        );
        let first = self.first_shown();
        for (slot, (at, row)) in self
            .rows
            .iter()
            .enumerate()
            .skip(first)
            .take(LIST_ROWS)
            .enumerate()
        {
            let y = ROWS_Y + slot as u32 * ROW_H;
            let lit = at == self.cursor;
            let ink = match lit {
                true => {
                    rounded(&mut rgba, LIST_W, (0, y + 3, LIST_W, ROW_H - 6), 8, LIT);
                    LIT_INK
                }
                false => INK,
            };
            let right = LIST_W - ROW_PAD;
            let bars_x = right - BARS_W;
            let detail_x = bars_x - 8 - DETAIL_W;
            let label_x = match &row.icon {
                Some(icon) => {
                    let x = ROW_PAD + (ICON_BOX - icon.w) / 2;
                    over(
                        &mut rgba,
                        LIST_W,
                        &icon.rgba,
                        icon.w,
                        icon.h,
                        x,
                        y + (ROW_H - icon.h) / 2,
                    );
                    ROW_PAD + ICON_BOX + 10
                }
                None => ROW_PAD,
            };
            let label_w = detail_x - label_x - 8;
            label_left(
                &mut rgba,
                LIST_W,
                (label_x, y, label_w, ROW_H),
                &row.label,
                ink,
                22.0,
            );
            if !row.detail.is_empty() {
                let dim = if lit { LIT_INK } else { DIM };
                label_into(
                    &mut rgba,
                    LIST_W,
                    (detail_x, y, DETAIL_W, ROW_H),
                    &row.detail,
                    dim,
                    16.0,
                    false,
                );
            }
            if let Some(level) = row.bars {
                bars(&mut rgba, (bars_x, y, BARS_W, ROW_H), level, ink);
            }
        }
        if self.rows.len() > LIST_ROWS {
            let more = format!("{} of {}", self.cursor + 1, self.rows.len());
            label_into(
                &mut rgba,
                LIST_W,
                (0, ROWS_Y + LIST_ROWS as u32 * ROW_H, LIST_W, 10),
                &more,
                DIM,
                12.0,
                false,
            );
        }
        legends_into(
            &mut rgba,
            LIST_W,
            (0, LIST_H - HINTS_H, LIST_W, HINTS_H),
            &self.legends,
            INK,
        );
        UndoFace {
            rgba,
            w: LIST_W,
            h: LIST_H,
        }
    }
}

/// Three dots a wave of light crosses, in the right-hand column of row `row` of a page of
/// `rows` drawn at `page` on the canvas, where a network's signal bars go: for a row whose work
/// goes on with nothing to count. Drawn each frame over the page's picture, which is only drawn
/// again when what it says changes.
pub fn draw_row_throbber(
    page: (f32, f32),
    (rows, cursor, row): (usize, usize, usize),
    now: Millis,
    out: &mut Vec<Draw>,
) {
    let first = first_shown(rows, cursor);
    if !(first..first + LIST_ROWS).contains(&row) {
        return;
    }
    let ink = match row == cursor {
        true => LIT_INK,
        false => INK,
    };
    let x = page.0 + (LIST_W - ROW_PAD - BARS_W) as f32;
    let y =
        page.1 + (ROWS_Y + (row - first) as u32 * ROW_H) as f32 + (ROW_H as f32 - THROB_DOT) / 2.0;
    let wave = (now % THROB_MS) as f32 / THROB_MS as f32;
    for i in 0..3 {
        // Each dot rises and falls on a raised cosine, a little after the one before it.
        let u = (wave - i as f32 / 6.0).rem_euclid(1.0);
        let glow = (0.5 - 0.5 * (u * std::f32::consts::TAU).cos()).powi(2);
        out.push(Draw::Rect {
            x: x + i as f32 * THROB_PITCH,
            y,
            w: THROB_DOT,
            h: THROB_DOT,
            colour: [
                ink[0] as f32 / 255.0,
                ink[1] as f32 / 255.0,
                ink[2] as f32 / 255.0,
                THROB_FAINT + (1.0 - THROB_FAINT) * glow,
            ],
        });
    }
}

/// Three rising bars, `level` of them in ink and the rest faint.
fn bars(rgba: &mut [u8], (x, y, w, h): (u32, u32, u32, u32), level: u8, ink: [u8; 4]) {
    let bar_w = w / 4;
    let base = y + h - 12;
    for i in 0..3u32 {
        let tall = 8 + i * 7;
        let fill = match i < u32::from(level) {
            true => ink,
            false => [ink[0], ink[1], ink[2], 0x50],
        };
        let bx = x + i * (bar_w + bar_w / 3);
        rounded(rgba, LIST_W, (bx, base - tall, bar_w, tall), 1, fill);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize) -> Vec<ListRow> {
        (0..n)
            .map(|i| ListRow {
                label: format!("Network {i}"),
                ..ListRow::default()
            })
            .collect()
    }

    fn dots(rows: usize, cursor: usize, row: usize, now: Millis) -> Vec<(f32, f32, [f32; 4])> {
        let mut out = Vec::new();
        draw_row_throbber((20.0, 30.0), (rows, cursor, row), now, &mut out);
        out.into_iter()
            .map(|d| match d {
                Draw::Rect { x, y, colour, .. } => (x, y, colour),
                other => panic!("the throbber drew {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_throbber_sits_in_its_rows_bar_column() {
        let d = dots(2, 0, 1, 0);
        assert_eq!(d.len(), 3);
        let (x0, y0) = (
            20.0 + (LIST_W - ROW_PAD - BARS_W) as f32,
            30.0 + (ROWS_Y + ROW_H) as f32,
        );
        for (x, y, _) in &d {
            assert!(
                (x0..x0 + BARS_W as f32 - THROB_DOT).contains(x),
                "a dot left the column at {x}"
            );
            assert!(
                (y0..y0 + ROW_H as f32 - THROB_DOT).contains(y),
                "a dot left its row at {y}"
            );
        }
        assert_eq!(d[0].2[..3], d[1].2[..3], "the dots are not one ink");
        assert_ne!(
            dots(2, 1, 1, 0)[0].2[..3],
            d[0].2[..3],
            "a lit row's dots are not dark"
        );
    }

    #[test]
    fn the_throbbers_light_crosses_its_dots_and_comes_round() {
        let alphas = |now| {
            dots(1, 0, 0, now)
                .iter()
                .map(|d| d.2[3])
                .collect::<Vec<_>>()
        };
        let brightest = |now| {
            let a = alphas(now);
            (0..3).max_by(|&i, &j| a[i].total_cmp(&a[j])).unwrap()
        };
        let step = THROB_MS / 6;
        assert_eq!(
            [
                brightest(3 * step),
                brightest(4 * step),
                brightest(5 * step)
            ],
            [0, 1, 2],
            "the light does not cross left to right"
        );
        assert_eq!(alphas(0), alphas(THROB_MS), "the wave does not come round");
        for now in (0..THROB_MS).step_by(37) {
            assert!(alphas(now).iter().all(|a| (THROB_FAINT..=1.0).contains(a)));
        }
    }

    #[test]
    fn a_row_scrolled_out_of_view_has_no_throbber() {
        assert!(dots(20, 19, 0, 0).is_empty());
        assert_eq!(dots(20, 0, 0, 0).len(), 3);
    }

    #[test]
    fn a_short_list_never_scrolls() {
        let page = ListPage {
            rows: rows(5),
            cursor: 4,
            ..ListPage::default()
        };
        assert_eq!(page.first_shown(), 0);
    }

    #[test]
    fn a_long_list_keeps_the_cursor_in_view_and_stops_at_its_ends() {
        let mut page = ListPage {
            rows: rows(20),
            ..ListPage::default()
        };
        for cursor in 0..20 {
            page.cursor = cursor;
            let first = page.first_shown();
            assert!(
                (first..first + LIST_ROWS).contains(&cursor),
                "row {cursor} is out of view from {first}"
            );
            assert!(first + LIST_ROWS <= 20, "the window ran past the end");
        }
    }

    #[test]
    fn the_cursors_row_is_lit() {
        let page = ListPage {
            rows: rows(3),
            cursor: 1,
            ..ListPage::default()
        };
        let face = page.face();
        let at = |x: u32, y: u32| &face.rgba[((y * LIST_W + x) * 4) as usize..][..4];
        assert_eq!(
            at(LIST_W / 2, ROWS_Y + ROW_H + ROW_H / 2),
            &LIT,
            "row 1 is not lit"
        );
        assert_ne!(at(LIST_W / 2, ROWS_Y + ROW_H / 2), &LIT, "row 0 is lit too");
    }

    #[test]
    fn a_one_letter_label_is_drawn_as_big_as_a_longer_one() {
        if crate::text::label_font().is_none() {
            return;
        }
        let page = ListPage {
            rows: ["X", "A", "AAAA"]
                .map(|label| ListRow {
                    label: label.into(),
                    ..ListRow::default()
                })
                .to_vec(),
            ..ListPage::default()
        };
        let face = page.face();
        let tall = |row: u32| {
            let y0 = ROWS_Y + row * ROW_H;
            (y0..y0 + ROW_H)
                .filter(|&y| {
                    (ROW_PAD..LIST_W / 2)
                        .any(|x| face.rgba[((y * LIST_W + x) * 4 + 3) as usize] > 0)
                })
                .count()
        };
        assert!(tall(2) > 0, "the long label drew nothing");
        assert_eq!(tall(1), tall(2), "the one letter is drawn smaller");
    }
}
