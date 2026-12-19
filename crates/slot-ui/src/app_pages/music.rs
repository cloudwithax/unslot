//! The music player, on the same cloth desk as the gallery: the playing record's sleeve with
//! the disc slid half out of it, how far through it is and the buttons that run it, and the
//! library views (songs, artists, albums, liked, playlists, queue, and Last.fm-style stats)
//! down the right as lines on the desk.

use super::skin::DESK_SHADE;
use super::skin::{legend_icon, scrubber, Material, DESK_DIM, DESK_FOOT, DESK_HEAD, DESK_INK};
use super::{
    clock, cover, edge, first_shown, mix, rgb, rgba, Align, Glyph, Menu, MusicPage, MusicRepeat,
    MusicRowKind, MusicStatsSummary, Rect, Sheet,
};
use crate::page::Legend;
use crate::ButtonLegend;

const MARGIN: u32 = 28;
/// The left of the desk the record lies on, and the songs' lines.
const DECK_W: u32 = 296;
const ROW: u32 = 50;
const NUM_W: u32 = 48;
/// The least room the album/detail is given beside a song's name before it is left out.
const ALBUM_MIN: u32 = 64;
const ACCENT: [u8; 4] = rgb(0x5aaeff);
const HEART: [u8; 4] = rgb(0xe8605a);

const MENU_W: u32 = 280;
const MENU_HEAD: u32 = 34;
const MENU_ROW: u32 = 40;
const MENU_FOOT: u32 = 46;

impl MusicPage {
    pub(super) fn draw(&self, s: &mut Sheet) {
        let (w, h) = (s.w, s.h);
        s.material((0, 0, w, h), Material::Linen);
        self.deck(s);
        self.songs(s);
        let meta = if let Some(st) = &self.stats_header {
            st.window.clone()
        } else {
            let kind = self
                .tracks
                .iter()
                .find(|t| t.kind != MusicRowKind::Action)
                .map(|t| t.kind);
            let n = self
                .tracks
                .iter()
                .filter(|t| t.kind != MusicRowKind::Action)
                .count();
            match (n, kind) {
                (0, _) => String::new(),
                (1, Some(MusicRowKind::Artist)) => "1 artist".into(),
                (1, Some(MusicRowKind::Album)) => "1 album".into(),
                (1, Some(MusicRowKind::Playlist)) => "1 playlist".into(),
                (1, _) => "1 song".into(),
                (n, Some(MusicRowKind::Artist)) => format!("{n} artists"),
                (n, Some(MusicRowKind::Album)) => format!("{n} albums"),
                (n, Some(MusicRowKind::Playlist)) => format!("{n} playlists"),
                (n, _) => format!("{n} songs"),
            }
        };
        s.desk_header("Music", self.back.as_deref(), &meta);
        let (caption, sub) = match self.tracks.get(self.cursor) {
            Some(t) if !self.status.is_empty() => (t.name.as_str(), self.status.as_str()),
            Some(t) => (t.name.as_str(), t.album.as_str()),
            None => ("", self.status.as_str()),
        };
        let rest: Vec<Legend> = self
            .legends
            .iter()
            .filter(|l| {
                !l.buttons.iter().any(|b| {
                    matches!(
                        b,
                        ButtonLegend::L1 | ButtonLegend::R1 | ButtonLegend::X | ButtonLegend::Y
                    )
                })
            })
            .cloned()
            .collect();
        s.desk_footer(caption, sub, &rest);
        if let Some(menu) = &self.menu {
            context_menu(s, menu);
        }
    }

    /// The record on the left: its sleeve, the disc out of it while it plays, what it is, how
    /// far through, mode badges, and the buttons.
    fn deck(&self, s: &mut Sheet) {
        let body = s.h - DESK_HEAD - DESK_FOOT;
        // The sleeve, with the words, the scrubber and the buttons under it.
        let side = body.saturating_sub(176).clamp(132, 204);
        let top = DESK_HEAD + (body.saturating_sub(side + 160)) / 2;
        let x = MARGIN;
        if self.loaded {
            record(
                s,
                x + side * 3 / 10 + side / 2,
                top + side / 2,
                side * 47 / 100,
            );
        }
        sleeve(s, self, (x, top, side, side));

        // Shuffle / Repeat / Liked pills tucked at the top-right corner of the deck column.
        let mut badge_y = top + 6;
        let badge_x = x + DECK_W - MARGIN - 28;
        if self.loaded && self.liked {
            s.round((badge_x, badge_y, 26, 26), 13, rgba(0x14171c, 0xc8));
            draw_icon(s, MusicIcon::Heart, badge_x + 13, badge_y + 13, 14.0, HEART);
            badge_y += 32;
        }
        if self.shuffle {
            s.round((badge_x, badge_y, 26, 26), 13, rgba(0x14171c, 0xc8));
            draw_icon(
                s,
                MusicIcon::Shuffle,
                badge_x + 13,
                badge_y + 13,
                14.0,
                ACCENT,
            );
            badge_y += 32;
        }
        if self.repeat != MusicRepeat::Off {
            let icon = match self.repeat {
                MusicRepeat::One => MusicIcon::RepeatOnce,
                _ => MusicIcon::Repeat,
            };
            s.round((badge_x, badge_y, 26, 26), 13, rgba(0x14171c, 0xc8));
            draw_icon(s, icon, badge_x + 13, badge_y + 13, 14.0, ACCENT);
        }

        let cx = x + (DECK_W - MARGIN) / 2;
        let tw = DECK_W - MARGIN;
        let ty = top + side + 12;
        let (title, artist) = match self.loaded {
            true => (self.title.as_str(), self.artist.as_str()),
            false => ("Not Playing", ""),
        };
        s.etched(
            (x, ty, tw, 28),
            title,
            DESK_INK,
            20.0,
            Align::Centre,
            DESK_SHADE,
            -1,
        );
        s.text((x, ty + 28, tw, 22), artist, DESK_DIM, 16.0, Align::Centre);
        let done = match self.total {
            Some(t) if t > 0 && self.loaded => self.secs as f32 / t as f32,
            _ => 0.0,
        };
        let left = match (self.loaded, self.total) {
            (false, _) => String::new(),
            (true, Some(t)) => format!("-{}", clock(t.saturating_sub(self.secs))),
            (true, None) => "--:--".into(),
        };
        let gone = match self.loaded {
            true => clock(self.secs),
            false => String::new(),
        };
        scrubber(
            s,
            (x - 12, ty + 56, tw + 24, 26),
            done,
            &gone,
            &left,
            DESK_DIM,
        );
        let go = match self.loaded && !self.paused {
            true => Glyph::Pause,
            false => Glyph::Play,
        };
        let by = ty + 90;
        let keys = [
            (ButtonLegend::L1, Some(Glyph::Previous)),
            (ButtonLegend::X, Some(go)),
            (ButtonLegend::R1, Some(Glyph::Next)),
            (ButtonLegend::Y, None),
        ];
        let step = 64;
        let first = cx - step * 3 / 2;
        for (i, (button, glyph)) in keys.into_iter().enumerate() {
            key(s, first + i as u32 * step, by, button, glyph);
        }
    }

    /// The right-hand pane: tab strip (or drilled heading), optional stats summary, and rows.
    fn songs(&self, s: &mut Sheet) {
        let w = s.w;
        let (x, right) = (DECK_W + 12, w - 20);
        let list_w = right.saturating_sub(x);
        let mut top = DESK_HEAD;

        if self.back.is_none() && !self.tabs.is_empty() {
            draw_tabs(s, (x, top, list_w, 30), &self.tabs, self.tab);
            top += 34;
        } else {
            s.spaced(
                (x + 10, top, list_w.saturating_sub(20), 30),
                &self.heading,
                DESK_DIM,
                14.0,
                Align::Left,
            );
            top += 32;
        }

        if let Some(stats) = &self.stats_header {
            draw_stats_summary(s, (x, top, list_w, 64), stats);
            top += 72;
        }

        let avail_h = (s.h - DESK_FOOT - 6).saturating_sub(top);
        let shown = (avail_h / ROW).max(1) as usize;
        let first = first_shown(self.tracks.len(), self.cursor, shown, 1);
        for (slot, (at, track)) in self
            .tracks
            .iter()
            .enumerate()
            .skip(first)
            .take(shown)
            .enumerate()
        {
            let y = top + slot as u32 * ROW;
            let lit = at == self.cursor;
            let ink = s.desk_row((x, y, list_w, ROW), lit);
            let dim = if lit { rgb(0xb4bac2) } else { DESK_DIM };

            // Proportional Last.fm bar along the bottom of stat rows.
            if track.kind == MusicRowKind::Stat && track.bar > 0.0 {
                let bar_w = ((list_w.saturating_sub(NUM_W + 18)) as f32 * track.bar.clamp(0.0, 1.0))
                    .round() as u32;
                if bar_w > 2 {
                    let bar_col = if lit {
                        rgba(0xffffff, 0x44)
                    } else {
                        rgba(0x5aaeff, 0x55)
                    };
                    s.round((x + NUM_W, y + ROW - 7, bar_w, 3), 2, bar_col);
                }
            }

            // Left column: playing indicator, icon, or index number.
            match track.kind {
                MusicRowKind::Song => match self.now == Some(at) {
                    true => s.glyph(
                        if self.paused {
                            Glyph::Pause
                        } else {
                            Glyph::Play
                        },
                        x + NUM_W / 2,
                        y + ROW / 2,
                        18.0,
                        if lit { rgb(0xffffff) } else { ACCENT },
                    ),
                    false => s.text(
                        (x, y, NUM_W, ROW),
                        &(at + 1).to_string(),
                        dim,
                        16.0,
                        Align::Centre,
                    ),
                },
                MusicRowKind::Artist => draw_icon(
                    s,
                    MusicIcon::Artist,
                    x + NUM_W / 2,
                    y + ROW / 2,
                    16.0,
                    if lit { rgb(0xffffff) } else { DESK_DIM },
                ),
                MusicRowKind::Album => s.glyph(
                    Glyph::Album,
                    x + NUM_W / 2,
                    y + ROW / 2,
                    19.0,
                    if lit { rgb(0xffffff) } else { DESK_DIM },
                ),
                MusicRowKind::Playlist => draw_icon(
                    s,
                    MusicIcon::Playlist,
                    x + NUM_W / 2,
                    y + ROW / 2,
                    16.0,
                    if lit { rgb(0xffffff) } else { ACCENT },
                ),
                MusicRowKind::Action => draw_icon(
                    s,
                    MusicIcon::PlaylistPlus,
                    x + NUM_W / 2,
                    y + ROW / 2,
                    16.0,
                    if lit { rgb(0xffffff) } else { ACCENT },
                ),
                MusicRowKind::Stat => s.text(
                    (x, y, NUM_W, ROW),
                    &(at + 1).to_string(),
                    dim,
                    15.0,
                    Align::Centre,
                ),
            }

            // Optional right-side heart or chevron.
            let mut right_edge = right - 12;
            if matches!(
                track.kind,
                MusicRowKind::Artist | MusicRowKind::Album | MusicRowKind::Playlist
            ) {
                s.glyph(Glyph::Chevron, right_edge - 8, y + ROW / 2, 18.0, dim);
                right_edge = right_edge.saturating_sub(22);
            } else if track.liked {
                draw_icon(
                    s,
                    MusicIcon::Heart,
                    right_edge - 8,
                    y + ROW / 2,
                    14.0,
                    if lit { rgb(0xffb4ad) } else { HEART },
                );
                right_edge = right_edge.saturating_sub(24);
            }

            let room = right_edge.saturating_sub(x + NUM_W);
            let name_w = (s.text_width(&track.name, 19.0).ceil() as u32 + 4).min(room);
            s.etched(
                (x + NUM_W, y, name_w, ROW),
                &track.name,
                ink,
                19.0,
                Align::Left,
                DESK_SHADE,
                -1,
            );
            let album_w = room.saturating_sub(name_w + 14);
            if album_w >= ALBUM_MIN && !track.album.is_empty() {
                s.text(
                    (right_edge - album_w, y, album_w, ROW),
                    &track.album,
                    dim,
                    15.0,
                    Align::Right,
                );
            }
        }
        if self.tracks.is_empty() {
            s.engraved(
                (x, top + 48, list_w, 30),
                &self.status,
                DESK_DIM,
                DESK_SHADE,
                19.0,
            );
        }
        s.scroll_thumb(
            (w - 10, top, 5, shown as u32 * ROW),
            first,
            shown,
            self.tracks.len(),
            rgba(0xffffff, 0x50),
        );
    }
}

/// Compact horizontal tab strip along the top of the right pane, scrolling if narrow.
fn draw_tabs(s: &mut Sheet, (x, y, w, h): Rect, tabs: &[String], active: usize) {
    let widths: Vec<u32> = tabs
        .iter()
        .map(|t| (s.text_width(t, 13.0).ceil() as u32) + 12)
        .collect();
    let total: u32 = widths.iter().sum::<u32>() + (tabs.len().saturating_sub(1) as u32) * 3;
    let mut start = 0usize;
    if total > w {
        // Keep the active tab in view.
        let mut acc = 0u32;
        for (i, &tw) in widths.iter().enumerate() {
            if i <= active {
                acc += tw + 3;
            }
        }
        while acc > w && start < active {
            acc = acc.saturating_sub(widths[start] + 3);
            start += 1;
        }
    }
    let mut cx = x;
    for (i, label) in tabs.iter().enumerate().skip(start) {
        let tw = widths[i];
        if cx + tw > x + w && i > active {
            break;
        }
        let tw = tw.min((x + w).saturating_sub(cx));
        let is_active = i == active;
        if is_active {
            s.round((cx, y + 2, tw, h - 4), 13, rgba(0x3d9bff, 0x40));
            s.stroke((cx, y + 2, tw, h - 4), 13, 1.0, rgba(0x5aaeff, 0x90));
        }
        s.etched(
            (cx, y, tw, h),
            label,
            if is_active { rgb(0xffffff) } else { DESK_DIM },
            13.0,
            Align::Centre,
            DESK_SHADE,
            -1,
        );
        cx += tw + 3;
        if cx >= x + w {
            break;
        }
    }
}

/// Last.fm-style listening summary strip above the stats list.
fn draw_stats_summary(s: &mut Sheet, (x, y, w, h): Rect, stats: &MusicStatsSummary) {
    s.round((x, y, w, h), 8, rgba(0x16191f, 0x98));
    s.stroke((x, y, w, h), 8, 1.0, rgba(0xffffff, 0x18));
    let cols = [
        ("PLAYS", stats.plays.as_str()),
        ("TIME", stats.time.as_str()),
        ("ARTISTS", stats.artists.as_str()),
        ("TRACKS", stats.tracks.as_str()),
    ];
    let col_w = w / 4;
    for (i, (label, val)) in cols.into_iter().enumerate() {
        let cx = x + i as u32 * col_w;
        s.etched(
            (cx, y + 8, col_w, 26),
            val,
            rgb(0xffffff),
            20.0,
            Align::Centre,
            DESK_SHADE,
            -1,
        );
        s.text(
            (cx, y + 36, col_w, 20),
            label,
            DESK_DIM,
            12.0,
            Align::Centre,
        );
    }
}

/// Smoked glass context menu / playlist picker overlay, scrollable for long playlist lists.
fn context_menu(s: &mut Sheet, menu: &Menu) {
    let (w, h) = (s.w, s.h);
    let max_rows = ((h.saturating_sub(DESK_HEAD + DESK_FOOT + MENU_HEAD + MENU_FOOT)) / MENU_ROW)
        .clamp(3, 8) as usize;
    let shown = menu.rows.len().min(max_rows);
    let first = first_shown(menu.rows.len(), menu.cursor, shown.max(1), 1);
    let mh = MENU_HEAD + shown as u32 * MENU_ROW + MENU_FOOT;
    let mx = (w.saturating_sub(MENU_W)) / 2;
    let my = (h.saturating_sub(mh)) / 2;
    s.smoked((mx, my, MENU_W, mh));
    s.text(
        (mx + 16, my + 4, MENU_W - 32, MENU_HEAD - 4),
        &menu.title,
        DESK_DIM,
        15.0,
        Align::Left,
    );
    let mut y = my + MENU_HEAD;
    for (i, row) in menu.rows.iter().enumerate().skip(first).take(shown) {
        let lit = i == menu.cursor;
        if lit {
            let (top, bottom) = match row.danger {
                true => (rgb(0xe8605a), rgb(0xb3322b)),
                false => (rgb(0x5aaeff), rgb(0x1f6fd6)),
            };
            s.gradient((mx + 6, y + 1, MENU_W - 12, MENU_ROW - 2), 5, top, bottom);
        }
        let ink = match (lit, row.danger) {
            (true, _) => rgb(0xffffff),
            (false, true) => rgb(0xff8a7e),
            (false, false) => DESK_INK,
        };
        draw_menu_icon(s, &row.label, mx + 28, y + MENU_ROW / 2, ink);
        s.etched(
            (mx + 50, y, MENU_W - 62, MENU_ROW),
            &row.label,
            ink,
            18.0,
            Align::Left,
            DESK_SHADE,
            -1,
        );
        y += MENU_ROW;
    }
    s.fill((mx + 12, y + 3, MENU_W - 24, 1), rgba(0x000000, 0x55));
    s.fill((mx + 12, y + 4, MENU_W - 24, 1), rgba(0xffffff, 0x10));
    let hints = [
        Legend::new(ButtonLegend::A, "Choose"),
        Legend::new(ButtonLegend::B, "Close"),
    ];
    let hw = s.hints_width(&hints);
    s.hints(
        &hints,
        mx + (MENU_W.saturating_sub(hw)) / 2,
        y + 12,
        DESK_INK,
        DESK_SHADE,
    );
}

#[derive(Copy, Clone)]
enum MusicIcon {
    Heart,
    HeartOutline,
    Shuffle,
    Repeat,
    RepeatOnce,
    Playlist,
    PlaylistPlus,
    Artist,
    Search,
    Queue,
}

fn draw_menu_icon(s: &mut Sheet, label: &str, cx: u32, cy: u32, ink: [u8; 4]) {
    if label.starts_with("Remove") || label.starts_with("Delete") {
        s.glyph(Glyph::Delete, cx, cy, 19.0, ink);
    } else if label.starts_with("Rename") {
        s.glyph(Glyph::Rename, cx, cy, 19.0, ink);
    } else if label.starts_with("Like") {
        draw_icon(s, MusicIcon::Heart, cx, cy, 15.0, ink);
    } else if label.starts_with("Unlike") {
        draw_icon(s, MusicIcon::HeartOutline, cx, cy, 15.0, ink);
    } else if label.starts_with("Shuffle") {
        draw_icon(s, MusicIcon::Shuffle, cx, cy, 15.0, ink);
    } else if label.starts_with("Repeat: One") {
        draw_icon(s, MusicIcon::RepeatOnce, cx, cy, 15.0, ink);
    } else if label.starts_with("Repeat") {
        draw_icon(s, MusicIcon::Repeat, cx, cy, 15.0, ink);
    } else if label.starts_with("Add to playlist") || label.starts_with("New playlist") {
        draw_icon(s, MusicIcon::PlaylistPlus, cx, cy, 15.0, ink);
    } else if label.starts_with("Play next") || label.starts_with("Add to queue") {
        draw_icon(s, MusicIcon::Queue, cx, cy, 15.0, ink);
    } else if label.starts_with("Search") || label.starts_with("Clear search") {
        draw_icon(s, MusicIcon::Search, cx, cy, 15.0, ink);
    } else {
        draw_icon(s, MusicIcon::Playlist, cx, cy, 15.0, ink);
    }
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (pax, pay) = (px - ax, py - ay);
    let (bax, bay) = (bx - ax, by - ay);
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h)
}

/// Crisp SDF vector icons for music controls (drawn directly so the subsetted symbol font stays tiny).
fn draw_icon(s: &mut Sheet, icon: MusicIcon, cx: u32, cy: u32, size: f32, ink: [u8; 4]) {
    let r = (size * 0.5).ceil() as u32 + 2;
    let rect = (cx.saturating_sub(r), cy.saturating_sub(r), 2 * r, 2 * r);
    let (fx, fy, half) = (cx as f32, cy as f32, size * 0.5);
    let stroke = (size * 0.11).clamp(1.2, 2.0);
    match icon {
        MusicIcon::Heart | MusicIcon::HeartOutline => {
            let outline = matches!(icon, MusicIcon::HeartOutline);
            s.shape(
                rect,
                move |x, y| {
                    // Normalised to [-1, 1] with y pointing up.
                    let nx = ((x - fx) / half).abs();
                    let ny = -(y - fy) / half + 0.12;
                    let d = if ny + nx > 1.0 {
                        (nx - 0.38).hypot(ny - 0.45) - 0.46
                    } else {
                        let a = (nx - 0.0).hypot(ny + 0.72) - 0.05;
                        let b = seg_dist(nx, ny, 0.0, -0.78, 0.78, 0.08);
                        let lobe = (nx - 0.38).hypot(ny - 0.45) - 0.46;
                        let tri = if ny < 0.08 && nx < 0.78 * (ny + 0.78) / 0.86 {
                            -b
                        } else {
                            b
                        };
                        lobe.min(tri).min(a)
                    } * half;
                    if outline {
                        d.abs() - stroke * 0.85
                    } else {
                        d
                    }
                },
                |_, _| ink,
            );
        }
        MusicIcon::Shuffle => {
            s.shape(
                rect,
                move |x, y| {
                    let nx = (x - fx) / half;
                    let ny = (y - fy) / half;
                    let t = stroke / half;
                    let l1 = seg_dist(nx, ny, -0.75, -0.45, -0.25, -0.45)
                        .min(seg_dist(nx, ny, -0.25, -0.45, 0.25, 0.45))
                        .min(seg_dist(nx, ny, 0.25, 0.45, 0.72, 0.45));
                    let l2 = seg_dist(nx, ny, -0.75, 0.45, -0.25, 0.45)
                        .min(seg_dist(nx, ny, -0.25, 0.45, 0.25, -0.45))
                        .min(seg_dist(nx, ny, 0.25, -0.45, 0.72, -0.45));
                    let a1 = seg_dist(nx, ny, 0.48, -0.70, 0.78, -0.45)
                        .min(seg_dist(nx, ny, 0.48, -0.20, 0.78, -0.45));
                    let a2 = seg_dist(nx, ny, 0.48, 0.20, 0.78, 0.45)
                        .min(seg_dist(nx, ny, 0.48, 0.70, 0.78, 0.45));
                    (l1.min(l2).min(a1).min(a2) - t) * half
                },
                |_, _| ink,
            );
        }
        MusicIcon::Repeat | MusicIcon::RepeatOnce => {
            let one = matches!(icon, MusicIcon::RepeatOnce);
            s.shape(
                rect,
                move |x, y| {
                    let nx = (x - fx) / half;
                    let ny = (y - fy) / half;
                    let t = stroke / half;
                    let top = seg_dist(nx, ny, -0.68, -0.45, 0.65, -0.45)
                        .min(seg_dist(nx, ny, -0.68, -0.45, -0.68, 0.05))
                        .min(seg_dist(nx, ny, 0.42, -0.72, 0.72, -0.45))
                        .min(seg_dist(nx, ny, 0.42, -0.18, 0.72, -0.45));
                    let bot = seg_dist(nx, ny, 0.68, 0.45, -0.65, 0.45)
                        .min(seg_dist(nx, ny, 0.68, 0.45, 0.68, -0.05))
                        .min(seg_dist(nx, ny, -0.42, 0.18, -0.72, 0.45))
                        .min(seg_dist(nx, ny, -0.42, 0.72, -0.72, 0.45));
                    let mut d = top.min(bot);
                    if one {
                        d = d.min(seg_dist(nx, ny, 0.0, -0.20, 0.0, 0.22));
                    }
                    (d - t) * half
                },
                |_, _| ink,
            );
        }
        MusicIcon::Playlist | MusicIcon::Queue => {
            s.shape(
                rect,
                move |x, y| {
                    let nx = (x - fx) / half;
                    let ny = (y - fy) / half;
                    let t = stroke / half;
                    let d = seg_dist(nx, ny, -0.72, -0.48, 0.72, -0.48)
                        .min(seg_dist(nx, ny, -0.72, 0.0, 0.72, 0.0))
                        .min(seg_dist(nx, ny, -0.72, 0.48, 0.30, 0.48));
                    (d - t) * half
                },
                |_, _| ink,
            );
        }
        MusicIcon::PlaylistPlus => {
            s.shape(
                rect,
                move |x, y| {
                    let nx = (x - fx) / half;
                    let ny = (y - fy) / half;
                    let t = stroke / half;
                    let lines = seg_dist(nx, ny, -0.72, -0.48, 0.45, -0.48)
                        .min(seg_dist(nx, ny, -0.72, 0.0, 0.25, 0.0))
                        .min(seg_dist(nx, ny, -0.72, 0.48, 0.05, 0.48));
                    let plus = seg_dist(nx, ny, 0.52, 0.10, 0.52, 0.72)
                        .min(seg_dist(nx, ny, 0.22, 0.41, 0.82, 0.41));
                    (lines.min(plus) - t) * half
                },
                |_, _| ink,
            );
        }
        MusicIcon::Artist => {
            s.shape(
                rect,
                move |x, y| {
                    let nx = (x - fx) / half;
                    let ny = (y - fy) / half;
                    let head = nx.hypot(ny + 0.34) - 0.32;
                    let body = (nx * 0.78).hypot(ny - 0.52) - 0.52;
                    let body_clip = body.max(-ny + 0.06).max(ny - 0.76);
                    head.min(body_clip) * half
                },
                |_, _| ink,
            );
        }
        MusicIcon::Search => {
            s.shape(
                rect,
                move |x, y| {
                    let nx = (x - fx) / half;
                    let ny = (y - fy) / half;
                    let t = stroke / half;
                    let ring = ((nx + 0.14).hypot(ny + 0.14) - 0.46).abs();
                    let handle = seg_dist(nx, ny, 0.20, 0.20, 0.72, 0.72);
                    (ring.min(handle) - t) * half
                },
                |_, _| ink,
            );
        }
    }
}

/// The record's sleeve `rect`: the cover printed on card, or a plain dark card with a record
/// pressed into it when there is none.
fn sleeve(s: &mut Sheet, page: &MusicPage, rect: Rect) {
    let (x, y, side, _) = rect;
    s.shadow((x, y + 6, side, side), 3, 16, rgba(0x000000, 0xc0));
    let art = page
        .cover
        .as_ref()
        .filter(|_| page.loaded)
        .and_then(|c| cover(c, side));
    match art {
        Some(px) => s.image(&px, side, side, x, y),
        None => {
            s.gradient(rect, 3, rgb(0x3a3e46), rgb(0x1e2126));
            s.glyph(
                Glyph::Album,
                x + side / 2,
                y + side / 2,
                side as f32 * 0.38,
                rgba(0xffffff, 0x30),
            );
        }
    }
    // The card's edge catching the light, and its worn opening.
    s.stroke(rect, 3, 1.0, rgba(0xffffff, 0x20));
    s.fill((x + side - 2, y + 4, 2, side - 8), rgba(0x000000, 0x50));
}

/// A black disc at `cx`, `cy`, `r` across: fine grooves catching the light at two corners,
/// and a coloured label round the hole.
fn record(s: &mut Sheet, cx: u32, cy: u32, r: u32) {
    s.shadow(
        (cx - r, cy - r + 4, 2 * r, 2 * r),
        r,
        12,
        rgba(0x000000, 0xb0),
    );
    let (fx, fy, fr) = (cx as f32, cy as f32, r as f32);
    let label = fr * 0.34;
    let (x0, y0) = (cx - r, cy - r);
    s.shape(
        (x0, y0, 2 * r, 2 * r),
        move |px, py| (px - fx).hypot(py - fy) - fr,
        move |dx, dy| {
            let (px, py) = ((x0 + dx) as f32 + 0.5 - fx, (y0 + dy) as f32 + 0.5 - fy);
            let d = px.hypot(py);
            if d < label {
                return match d < 3.5 {
                    true => rgb(0x15171a),
                    false => mix(rgb(0xd8573f), rgb(0xa83a28), (py / label + 1.0) / 2.0),
                };
            }
            let groove = ((d * 1.7).sin() * 0.5 + 0.5) * 6.0;
            let sheen = (2.0 * py.atan2(px)).cos().powi(8) * 46.0;
            let rim = if d > fr - 3.0 || d < label + 4.0 {
                0.0
            } else {
                1.0
            };
            let v = (16.0 + groove + sheen * rim) as u8;
            [v, v, v.saturating_add(2), 0xff]
        },
    );
}

/// The handheld's `button` with what it does on the record: `glyph`, or a square for stop.
fn key(s: &mut Sheet, cx: u32, cy: u32, button: ButtonLegend, glyph: Option<Glyph>) {
    match glyph {
        Some(g) => s.etched_glyph(g, cx, cy + 12, 26.0, DESK_INK, DESK_SHADE, -1),
        None => {
            let side = 17.0;
            let b = (
                cx as f32 - side / 2.0,
                (cy + 12) as f32 - side / 2.0,
                side,
                side,
            );
            let around = (cx - 14, cy - 2, 28, 30);
            s.shape(
                around,
                move |x, y| edge(x, y + 1.0, b, 1.5),
                |_, _| DESK_SHADE,
            );
            s.shape(around, move |x, y| edge(x, y, b, 1.5), |_, _| DESK_INK);
        }
    }
    let (icon, iw) = legend_icon(button, 24);
    s.image(&icon, iw, 24, cx - iw / 2, cy + 32);
}
