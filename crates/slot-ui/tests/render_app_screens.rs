//! The built-in apps' screens drawn at each of the canvas's sizes, written out as PNGs when
//! `SCRATCH_PNG_DIR` is set.

use std::path::PathBuf;

use slot_ui::{
    files_grid, files_rows, gallery_grid, library_grid, video_osd, AppPage, ButtonLegend, Dialog,
    FileIcon, FileRow, FilesPage, GalleryPage, Legend, LibraryPage, Menu, MenuRow, MusicPage,
    MusicRepeat, MusicRowKind, MusicStatsSummary, MusicTrack, ReaderPage, StickLedPage,
    StickLedScreen, Tile, VideoOsd, ViewerPage, BOOKS_ACCENT, MANUALS_ACCENT,
};

const SIZES: [(u32, u32); 3] = [(720, 480), (720, 720), (720, 540)];

fn write_png(px: &[u8], w: u32, h: u32, name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let path = format!("{dir}/{name}.png");
    let file = std::fs::File::create(&path).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .expect("png header")
        .write_image_data(px)
        .expect("png data");
}

fn asset(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .join(name)
}

fn legends(of: &[(ButtonLegend, &str)]) -> Vec<Legend> {
    of.iter().map(|(b, l)| Legend::new(*b, l)).collect()
}

fn row(name: &str, icon: FileIcon, size: &str) -> FileRow {
    FileRow {
        name: name.into(),
        icon,
        size: size.into(),
        date: "12 Nov 2026".into(),
        faded: false,
        picture: None,
    }
}

fn tile(name: &str, icon: FileIcon, picture: Option<&str>) -> Tile {
    Tile {
        name: name.into(),
        icon,
        picture: picture.map(asset),
        detail: "EPUB · 40%".into(),
        read: Some(40),
        lines: Vec::new(),
    }
}

fn files() -> FilesPage {
    let mut rows = vec![
        row("Roms", FileIcon::Folder, "18 items"),
        row("Pictures", FileIcon::Folder, "42 items"),
        row("Super Metroid.sfc", FileIcon::Game, "3.0 MB"),
        row("notes.txt", FileIcon::Text, "2 KB"),
        row("manual.pdf", FileIcon::Pdf, "12.4 MB"),
        row("theme.mp3", FileIcon::Audio, "4.1 MB"),
        row("clip.mp4", FileIcon::Video, "88 MB"),
        row("screenshot.png", FileIcon::Picture, "640 KB"),
        row("backup.zip", FileIcon::Archive, "1.2 GB"),
        row("start.sh", FileIcon::Script, "1 KB"),
    ];
    rows[3].faded = true;
    rows[7].picture = Some(asset("snes_neutral.png"));
    FilesPage {
        crumbs: vec!["Files".into()],
        grid: false,
        rows,
        cursor: 2,
        status: "28.4 GB free".into(),
        meta: "10 items".into(),
        legends: legends(&[
            (ButtonLegend::A, "Open"),
            (ButtonLegend::X, "Actions"),
            (ButtonLegend::Y, "Grid"),
        ]),
        menu: None,
        dialog: None,
    }
}

fn pages() -> Vec<(&'static str, AppPage)> {
    let mut sub = files();
    sub.crumbs = vec!["Files".into(), "Roms".into(), "Super Nintendo".into()];
    let mut grid = files();
    grid.grid = true;
    grid.crumbs = sub.crumbs.clone();
    let mut grid_menu = grid.clone();
    let mut menu = files();
    menu.menu = Some(Menu {
        title: "Super Metroid.sfc".into(),
        rows: ["Copy", "Cut", "Rename", "New folder", "Delete"]
            .iter()
            .map(|l| MenuRow {
                label: l.to_string(),
                danger: *l == "Delete",
            })
            .collect(),
        cursor: 1,
    });
    grid_menu.menu = menu.menu.clone();
    let mut delete = files();
    delete.dialog = Some(Dialog {
        title: "Delete".into(),
        body: "Delete Super Metroid.sfc? This cannot be undone.".into(),
        progress: None,
        legends: legends(&[(ButtonLegend::B, "Cancel"), (ButtonLegend::A, "Delete")]),
    });
    let mut alert = files();
    alert.dialog = Some(Dialog {
        title: "Copying".into(),
        body: "Super Metroid.sfc to Roms".into(),
        progress: Some(0.4),
        legends: legends(&[(ButtonLegend::B, "Cancel")]),
    });
    let mut empty = files();
    empty.rows.clear();
    let gallery = GalleryPage {
        title: "Gallery".into(),
        back: None,
        meta: "9 items".into(),
        tiles: vec![
            tile("Screenshots", FileIcon::Folder, Some("gba_interior.png")),
            tile("snes.png", FileIcon::Picture, Some("snes_neutral.png")),
            tile("clip.mp4", FileIcon::Video, Some("n64_neutral.png")),
            tile("gbc.png", FileIcon::Picture, Some("gbc_neutral.png")),
            tile("missing.png", FileIcon::Picture, None),
            tile("lynx.png", FileIcon::Picture, Some("lynx_neutral.png")),
            tile("ngp.png", FileIcon::Picture, Some("ngp_neutral.png")),
            tile("trip.mp4", FileIcon::Video, None),
            tile("sticker.png", FileIcon::Picture, Some("sticker.png")),
        ],
        cursor: 1,
        status: "2 of 9".into(),
        legends: legends(&[(ButtonLegend::A, "View"), (ButtonLegend::B, "Back")]),
    };
    let viewer = ViewerPage {
        name: "snes.png".into(),
        path: asset("snes_neutral.png"),
        back: "Gallery".into(),
        place: "2 of 9".into(),
        chrome: true,
        error: None,
        legends: legends(&[
            (ButtonLegend::Left, "Previous"),
            (ButtonLegend::Right, "Next"),
            (ButtonLegend::A, "Hide"),
        ]),
    };
    let library = LibraryPage {
        title: "Books".into(),
        back: None,
        accent: BOOKS_ACCENT,
        meta: "7 books".into(),
        tiles: vec![
            Tile {
                detail: "4 items".into(),
                read: None,
                ..tile("Classics", FileIcon::Folder, None)
            },
            tile("Dune", FileIcon::Book, None),
            tile("The Hobbit", FileIcon::Book, Some("snes_neutral.png")),
            Tile {
                lines: vec![
                    "Call me Ishmael. Some years ago - never mind how long precisely - having \
                     little or no money in my purse, and nothing particular to interest me on \
                     shore, I thought I would sail about a little and see the watery part of \
                     the world."
                        .into();
                    3
                ],
                read: None,
                ..tile("Moby Dick", FileIcon::Text, None)
            },
            tile("Neuromancer", FileIcon::Book, None),
            tile("Emma", FileIcon::Book, None),
            tile("Ulysses", FileIcon::Book, None),
        ],
        cursor: 1,
        status: String::new(),
        legends: legends(&[(ButtonLegend::A, "Read"), (ButtonLegend::B, "Back")]),
    };
    let text = "It was a bright cold day in April, and the clocks were striking thirteen. \
        Winston Smith, his chin nuzzled into his breast in an effort to escape the vile wind, \
        slipped quickly through the glass doors of Victory Mansions, though not quickly enough \
        to prevent a swirl of gritty dust from entering along with him.";
    let reader = ReaderPage {
        title: "Nineteen Eighty-Four".into(),
        accent: BOOKS_ACCENT,
        page: 3,
        pages: 212,
        lines: slot_ui::wrap_reader(&[text; 6].join("\n\n")),
        picture: None,
        error: None,
        legends: legends(&[
            (ButtonLegend::B, "Close"),
            (ButtonLegend::Left, "Back"),
            (ButtonLegend::Right, "Next"),
        ]),
    };
    let mut pdf = reader.clone();
    pdf.title = "Manual".into();
    pdf.lines.clear();
    pdf.picture = Some(asset("gba_interior.png"));
    let music = MusicPage {
        title: "Green Hill Zone".into(),
        artist: "Masato Nakamura".into(),
        cover: None,
        secs: 74,
        total: Some(201),
        loaded: true,
        paused: false,
        shuffle: true,
        liked: true,
        tabs: vec![
            "All".into(),
            "Artists".into(),
            "Albums".into(),
            "Liked".into(),
            "Playlists".into(),
            "Queue".into(),
            "Stats".into(),
        ],
        tab: 0,
        heading: "All songs".into(),
        tracks: (1..=14)
            .map(|i| MusicTrack {
                name: format!("Track number {i}"),
                album: if i < 8 {
                    "Sonic the Hedgehog".into()
                } else {
                    String::new()
                },
                liked: i % 3 == 0,
                ..Default::default()
            })
            .collect(),
        now: Some(2),
        cursor: 4,
        status: String::new(),
        legends: legends(&[
            (ButtonLegend::L1, "Previous"),
            (ButtonLegend::R1, "Next"),
            (ButtonLegend::A, "Play"),
            (ButtonLegend::X, "Pause"),
            (ButtonLegend::Y, "Stop"),
            (ButtonLegend::Select, "Like"),
            (ButtonLegend::Start, "More"),
        ]),
        ..Default::default()
    };
    let mut manuals = library.clone();
    manuals.title = "Manuals".into();
    manuals.accent = MANUALS_ACCENT;
    manuals.tiles = ["GBA", "SNES", "PSX", "N64"]
        .iter()
        .map(|n| Tile {
            detail: "12 items".into(),
            read: None,
            ..tile(n, FileIcon::Folder, None)
        })
        .collect();
    let mut music_playlists = music.clone();
    music_playlists.tab = 4;
    music_playlists.repeat = MusicRepeat::All;
    music_playlists.heading = "Playlists".into();
    music_playlists.now = None;
    music_playlists.cursor = 1;
    music_playlists.tracks = vec![
        MusicTrack {
            name: "New playlist…".into(),
            album: String::new(),
            kind: MusicRowKind::Action,
            ..Default::default()
        },
        MusicTrack {
            name: "Late Night Drives".into(),
            album: "24 songs".into(),
            kind: MusicRowKind::Playlist,
            ..Default::default()
        },
        MusicTrack {
            name: "Boss Themes".into(),
            album: "18 songs".into(),
            kind: MusicRowKind::Playlist,
            ..Default::default()
        },
        MusicTrack {
            name: "Chill VGM".into(),
            album: "41 songs".into(),
            kind: MusicRowKind::Playlist,
            ..Default::default()
        },
    ];

    let mut music_stats = music.clone();
    music_stats.tab = 6;
    music_stats.back = Some("Stats".into());
    music_stats.heading = "Top Artists · All time".into();
    music_stats.now = None;
    music_stats.cursor = 0;
    music_stats.stats_header = Some(MusicStatsSummary {
        window: "All time".into(),
        plays: "342".into(),
        time: "18h 24m".into(),
        artists: "29".into(),
        tracks: "148".into(),
    });
    music_stats.tracks = vec![
        MusicTrack {
            name: "Masato Nakamura".into(),
            album: "3h 40m · 68 plays".into(),
            kind: MusicRowKind::Stat,
            bar: 1.0,
            ..Default::default()
        },
        MusicTrack {
            name: "Yuzo Koshiro".into(),
            album: "2h 55m · 54 plays".into(),
            kind: MusicRowKind::Stat,
            bar: 0.79,
            ..Default::default()
        },
        MusicTrack {
            name: "Nobuo Uematsu".into(),
            album: "2h 12m · 41 plays".into(),
            kind: MusicRowKind::Stat,
            bar: 0.60,
            ..Default::default()
        },
        MusicTrack {
            name: "Koji Kondo".into(),
            album: "1h 38m · 32 plays".into(),
            kind: MusicRowKind::Stat,
            bar: 0.47,
            ..Default::default()
        },
        MusicTrack {
            name: "David Wise".into(),
            album: "1h 10m · 24 plays".into(),
            kind: MusicRowKind::Stat,
            bar: 0.35,
            ..Default::default()
        },
    ];

    let mut music_menu = music.clone();
    music_menu.repeat = MusicRepeat::One;
    music_menu.menu = Some(Menu {
        title: "Music".into(),
        rows: vec![
            MenuRow {
                label: "Unlike".into(),
                danger: false,
            },
            MenuRow {
                label: "Add to playlist…".into(),
                danger: false,
            },
            MenuRow {
                label: "Play next".into(),
                danger: false,
            },
            MenuRow {
                label: "Shuffle: On".into(),
                danger: false,
            },
            MenuRow {
                label: "Repeat: One".into(),
                danger: false,
            },
            MenuRow {
                label: "Search library…".into(),
                danger: false,
            },
        ],
        cursor: 1,
    });

    let mut no_music = music.clone();
    no_music.loaded = false;
    no_music.tracks.clear();
    no_music.now = None;
    no_music.status = "Put music in Music on the card".into();
    let stick_led_picker = StickLedPage {
        back: Some("Settings".into()),
        screen: StickLedScreen::Picker {
            heading: "Stick LED Color".into(),
            hue: 280,
            sat: 85,
            val: 100,
            cursor: 0,
        },
        legends: legends(&[
            (ButtonLegend::A, "Save"),
            (ButtonLegend::Left, "Adjust"),
            (ButtonLegend::L1, "Fast"),
            (ButtonLegend::B, "Cancel"),
        ]),
    };
    let stick_led_sequence = StickLedPage {
        back: Some("Settings".into()),
        screen: StickLedScreen::Sequence {
            stops: vec![
                [0x00, 0xE5, 0xFF],
                [0x9B, 0x3C, 0xFF],
                [0xFF, 0x2E, 0x97],
                [0xFF, 0x7A, 0x1A],
            ],
            cursor: 1,
        },
        legends: legends(&[
            (ButtonLegend::A, "Edit"),
            (ButtonLegend::X, "Remove"),
            (ButtonLegend::L1, "Move"),
            (ButtonLegend::B, "Done"),
        ]),
    };
    vec![
        ("files", AppPage::Files(files())),
        ("files_sub", AppPage::Files(sub)),
        ("files_menu", AppPage::Files(menu)),
        ("files_grid", AppPage::Files(grid)),
        ("files_grid_menu", AppPage::Files(grid_menu)),
        ("files_delete", AppPage::Files(delete)),
        ("files_alert", AppPage::Files(alert)),
        ("files_empty", AppPage::Files(empty)),
        ("gallery", AppPage::Gallery(gallery)),
        ("viewer", AppPage::Viewer(viewer)),
        ("library", AppPage::Library(library)),
        ("manuals", AppPage::Library(manuals)),
        ("reader", AppPage::Reader(reader)),
        ("reader_pdf", AppPage::Reader(pdf)),
        ("music", AppPage::Music(music)),
        ("music_playlists", AppPage::Music(music_playlists)),
        ("music_stats", AppPage::Music(music_stats)),
        ("music_menu", AppPage::Music(music_menu)),
        ("music_empty", AppPage::Music(no_music)),
        ("stick_led_picker", AppPage::StickLed(stick_led_picker)),
        ("stick_led_sequence", AppPage::StickLed(stick_led_sequence)),
    ]
}

#[test]
fn every_screen_fills_every_canvas() {
    for (w, h) in SIZES {
        for (name, page) in pages() {
            let face = page.screen(w, h);
            assert_eq!((face.w, face.h), (w, h), "{name}");
            assert!(
                face.rgba.chunks(4).all(|p| p[3] == 0xff),
                "{name} at {w}x{h} leaves the screen showing through"
            );
            write_png(&face.rgba, w, h, &format!("app_{name}_{w}x{h}"));
        }
        let frame = vec![0x40u8; (w * h * 4) as usize];
        let osd = VideoOsd {
            title: "clip.mp4".into(),
            secs: 31,
            total: Some(95),
            paused: true,
            legends: legends(&[
                (ButtonLegend::A, "Pause"),
                (ButtonLegend::Left, "-10s"),
                (ButtonLegend::Right, "+10s"),
                (ButtonLegend::B, "Done"),
            ]),
        };
        let face = video_osd(&frame, w, h, &osd);
        write_png(&face.rgba, w, h, &format!("app_video_{w}x{h}"));
    }
}

#[test]
fn layouts_grow_with_the_screen() {
    assert!(files_rows(720) > files_rows(480));
    assert!(files_grid(720, 720).1 > files_grid(720, 480).1);
    assert!(gallery_grid(720, 720).1 > gallery_grid(720, 480).1);
    assert!(library_grid(720, 720).1 >= library_grid(720, 480).1);
    assert_eq!(gallery_grid(720, 480).0, 4);
}
