use slot_gfx::TexId;
use slot_ui::{
    draw_letter_picker, frost, letter_face, letter_grid, letter_panel, shelf_letters, Canvas, Draw,
    LetterFaces, LetterPicker, LETTERS_CLOSE_MS, LETTERS_GLIDE_MS, LETTERS_IDLE_MS,
    LETTERS_OPEN_MS, LETTER_CELL_H, LETTER_CELL_W,
};

const ALPHABET: &str = "#ABCDEFGHIJKLMNOPQRSTUVWXYZ";

fn all() -> Vec<char> {
    ALPHABET.chars().collect()
}

#[test]
fn a_shelf_s_letters_come_once_each_numbers_first() {
    let names = [
        "Zelda",
        "1942",
        "advance wars",
        "Asterix",
        "- Dash -",
        "Bomberman",
    ];
    assert_eq!(shelf_letters(names), ['#', 'A', 'B', 'Z']);
}

#[test]
fn cjk_and_other_non_latin_titles_file_under_hash_and_fit_480p() {
    // 50+ distinct Japanese kana/kanji, Chinese, Korean, Cyrillic and accented titles alongside
    // every ASCII letter A..=Z: must collapse into '#' plus A..=Z (at most 27 entries).
    let mut names: Vec<String> = (b'A'..=b'Z')
        .map(|b| format!("{} Game", b as char))
        .collect();
    names.extend(
        [
            "あ行",
            "い行",
            "う行",
            "え行",
            "お行",
            "か行",
            "き行",
            "く行",
            "け行",
            "こ行",
            "さ行",
            "し行",
            "す行",
            "せ行",
            "そ行",
            "た行",
            "ち行",
            "つ行",
            "て行",
            "と行",
            "な行",
            "に行",
            "ぬ行",
            "ね行",
            "の行",
            "は行",
            "ひ行",
            "ふ行",
            "へ行",
            "ほ行",
            "ま行",
            "み行",
            "む行",
            "め行",
            "も行",
            "や行",
            "ゆ行",
            "よ行",
            "ら行",
            "り行",
            "る行",
            "れ行",
            "ろ行",
            "わ行",
            "アークザラッド",
            "ゼルダの伝説",
            "ポケットモンスター",
            "スーパーマリオ",
            "任天堂",
            "最終幻想",
            "메트로이드",
            "포켓몬스터",
            "Метроид",
            "Зельда",
            "Étoile",
            "Über",
        ]
        .into_iter()
        .map(str::to_string),
    );
    let letters = shelf_letters(names.iter().map(String::as_str));
    assert_eq!(letters, all());
    assert!(letters.len() <= 27);
    assert!(letters.iter().all(|c| *c == '#' || c.is_ascii_uppercase()));
    assert_eq!(letter_grid(letters.len()), (9, 3));
    let canvas = Canvas { w: 720.0, h: 480.0 };
    let (x, y, w, h) = letter_panel(canvas, letters.len());
    assert!(x > 0.0 && x + w < canvas.w, "across: {x} {w}");
    assert!(y > slot_ui::PLATE_H, "under top bar: {y}");
    assert!(
        y + h < slot_ui::slot_name_y(),
        "overflowed 480p slot name: {}",
        y + h
    );
}

#[test]
fn the_letters_make_even_rows_of_up_to_nine() {
    assert_eq!(letter_grid(27), (9, 3));
    assert_eq!(letter_grid(26), (9, 3));
    assert_eq!(letter_grid(20), (7, 3));
    assert_eq!(letter_grid(10), (5, 2));
    assert_eq!(letter_grid(9), (9, 1));
    assert_eq!(letter_grid(2), (2, 1));
}

#[test]
fn a_short_last_row_sits_centred_under_the_others() {
    let p = LetterPicker::open("ABCDEFGHIJ".chars().collect(), 'A', 0);
    assert_eq!(letter_grid(10), (5, 2));
    assert_eq!(p.cell(5), (0.0, 1.0));
    let p = LetterPicker::open("ABCDEFGHI".chars().collect(), 'A', 0);
    // Nine in rows of nine: no short row.
    assert_eq!(p.cell(8), (8.0, 0.0));
    let p = LetterPicker::open("ABCDEFGHIJK".chars().collect(), 'A', 0);
    // Eleven make rows of six and five: the five shift half a cell across.
    assert_eq!(p.cell(6), (0.5, 1.0));
}

#[test]
fn the_box_fits_both_canvases_with_every_letter() {
    for canvas in [Canvas { w: 720.0, h: 480.0 }, Canvas { w: 720.0, h: 720.0 }] {
        let (x, y, w, h) = letter_panel(canvas, 27);
        assert!(x > 0.0 && x + w < canvas.w, "{canvas:?}: across {x} {w}");
        assert!(y > slot_ui::PLATE_H, "{canvas:?}: under the top bar at {y}");
        assert!(
            y + h < slot_ui::slot_name_y() + canvas.extra(),
            "{canvas:?}: over the slot at {}",
            y + h
        );
    }
}

#[test]
fn it_opens_on_the_letter_it_was_given_or_the_first() {
    assert_eq!(LetterPicker::open(all(), 'N', 0).lit(), 'N');
    assert_eq!(LetterPicker::open(all(), '%', 0).lit(), '#');
}

#[test]
fn left_and_right_step_along_and_wrap() {
    let mut p = LetterPicker::open(all(), 'Z', 0);
    p.step(1, 10);
    assert_eq!(p.lit(), '#');
    p.step(-1, 20);
    assert_eq!(p.lit(), 'Z');
    p.step(-1, 30);
    assert_eq!(p.lit(), 'Y');
}

#[test]
fn up_and_down_move_a_row_and_stop_at_the_ends() {
    let mut p = LetterPicker::open(all(), 'C', 0);
    p.rows(-1, 10);
    assert_eq!(p.lit(), 'C', "went above the top row");
    p.rows(1, 20);
    assert_eq!(p.lit(), 'L');
    p.rows(1, 30);
    assert_eq!(p.lit(), 'U');
    p.rows(1, 40);
    assert_eq!(p.lit(), 'U', "went below the bottom row");
}

#[test]
fn down_into_a_short_row_takes_the_nearest_letter() {
    // Rows of six and five: the second row sits half a cell in.
    let mut p = LetterPicker::open("ABCDEFGHIJK".chars().collect(), 'F', 0);
    p.rows(1, 10);
    assert_eq!(p.lit(), 'K');
}

#[test]
fn the_lit_pane_glides_and_the_letters_cross_fade() {
    let mut p = LetterPicker::open(all(), 'A', 0);
    assert_eq!(p.pill(0), (1.0, 0.0));
    assert_eq!(p.lit_level(1, 0), 1.0);
    p.step(1, 1_000);
    let mid = p.pill(1_000 + LETTERS_GLIDE_MS / 2);
    assert!((mid.0 - 1.5).abs() < 0.01, "{mid:?}");
    let (old, new) = (
        p.lit_level(1, 1_000 + LETTERS_GLIDE_MS / 2),
        p.lit_level(2, 1_000 + LETTERS_GLIDE_MS / 2),
    );
    assert!((old - 0.5).abs() < 0.01 && (new - 0.5).abs() < 0.01);
    assert_eq!(p.pill(1_000 + LETTERS_GLIDE_MS), (2.0, 0.0));
    assert_eq!(p.lit_level(1, 1_000 + LETTERS_GLIDE_MS), 0.0);
}

#[test]
fn ten_seconds_alone_make_it_idle_and_a_touch_resets_them() {
    let mut p = LetterPicker::open(all(), 'A', 1_000);
    assert!(!p.idle(1_000 + LETTERS_IDLE_MS - 1));
    assert!(p.idle(1_000 + LETTERS_IDLE_MS));
    p.touch(5_000);
    assert!(!p.idle(1_000 + LETTERS_IDLE_MS));
    assert!(p.idle(5_000 + LETTERS_IDLE_MS));
    p.close(5_000 + LETTERS_IDLE_MS);
    assert!(!p.idle(50_000), "a closing box is not idle");
}

#[test]
fn it_opens_and_closes_over_its_times() {
    let mut p = LetterPicker::open(all(), 'A', 1_000);
    assert_eq!(p.openness(1_000), 0.0);
    assert_eq!(p.openness(1_000 + LETTERS_OPEN_MS), 1.0);
    p.close(2_000);
    assert!(p.closing());
    assert!(!p.finished(2_000 + LETTERS_CLOSE_MS - 1));
    assert!(p.finished(2_000 + LETTERS_CLOSE_MS));
}

#[test]
fn closing_half_open_closes_from_where_it_got_to() {
    let mut p = LetterPicker::open(all(), 'A', 0);
    p.close(LETTERS_OPEN_MS / 2);
    assert!(p.finished(LETTERS_OPEN_MS / 2 + LETTERS_CLOSE_MS / 2));
}

fn ink(face: &slot_ui::UndoFace) -> usize {
    face.rgba
        .chunks(4)
        .filter(|p| p[3] > 128 && p[0] > 200)
        .count()
}

#[test]
fn a_letter_face_is_a_cell_of_white_ink_and_the_lit_one_is_bigger() {
    let (dim, lit) = (letter_face('M', false), letter_face('M', true));
    assert_eq!((dim.w, dim.h), (LETTER_CELL_W, LETTER_CELL_H));
    assert!(ink(&dim) > 0, "no ink");
    assert!(ink(&lit) > ink(&dim), "the lit letter is no bigger");
}

#[test]
fn frost_shrinks_a_picture_to_a_quarter_and_keeps_a_flat_one_flat() {
    let rgba: Vec<u8> = [40u8, 80, 120, 255].repeat(720 * 480);
    let f = frost(&rgba, 720, 480);
    assert_eq!((f.w, f.h), (180, 120));
    assert!(f.rgba.chunks(4).all(|p| p == [40, 80, 120, 255]));
}

#[test]
fn frost_softens_an_edge() {
    let mut rgba = vec![0u8; 720 * 480 * 4];
    for (i, p) in rgba.chunks_mut(4).enumerate() {
        let v = if i % 720 < 360 { 0 } else { 255 };
        p.copy_from_slice(&[v, v, v, 255]);
    }
    let f = frost(&rgba, 720, 480);
    let at = |x: usize| f.rgba[(60 * 180 + x) * 4];
    assert!(at(89) > 0 && at(90) < 255, "{} {}", at(89), at(90));
    assert_eq!(at(0), 0);
    assert_eq!(at(179), 255);
}

fn faces(letters: &[char]) -> LetterFaces {
    LetterFaces {
        letters: letters.to_vec(),
        panel: (TexId::from_raw(1), 600, 300),
        pill: (TexId::from_raw(2), 72, 78),
        glyphs: (0..letters.len())
            .map(|i| [TexId::from_raw(10 + 2 * i), TexId::from_raw(11 + 2 * i)])
            .collect(),
    }
}

#[test]
fn the_box_draws_nothing_for_another_shelf_s_letters() {
    let p = LetterPicker::open(all(), 'A', 0);
    let mut out = Vec::new();
    draw_letter_picker(
        Canvas::FRAMED,
        &p,
        &faces(&['A', 'B']),
        LETTERS_OPEN_MS,
        &mut out,
    );
    assert!(out.is_empty());
}

#[test]
fn open_it_draws_the_box_the_pane_and_every_letter_once_with_one_lit() {
    let letters = all();
    let p = LetterPicker::open(letters.clone(), 'N', 0);
    let mut out = Vec::new();
    draw_letter_picker(
        Canvas::FRAMED,
        &p,
        &faces(&letters),
        LETTERS_OPEN_MS,
        &mut out,
    );
    assert_eq!(out.len(), 2 + letters.len());
    let lit = TexId::from_raw(11 + 2 * 14);
    let full = out
        .iter()
        .filter(|d| matches!(d, Draw::Tex { tex, alpha, .. } if *tex == lit && *alpha == 1.0))
        .count();
    assert_eq!(full, 1, "N is not drawn lit");
}
