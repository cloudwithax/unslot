use std::path::Path;
use std::time::{Duration, Instant};

use slot_ftrace::{self as ft, ev};
use slot_gfx::{Canvas, Compositor, Draw, Layout, ScreenEffect, TexId, OUT_H, OUT_W};

const PAPER: &[u8] = include_bytes!("../assets/paper.png");
use slot_input::{InputSource, Millis};
use slot_power::{Platform, Power};
use slot_store::{format_stamp, Appearance, BezelPick, Platform as Console};
use slot_ui::{
    about_face, arrows_hint_face, badge_face, bezel_face, date_time, default_game_bezel_face,
    footer_ink, hint_face, icon_face, keyboard_cap_faces, keyboard_faces, keyboard_text_face,
    letter_face, letter_panel_face, letter_pill_face, link_button_legends, menu_face, mould_shadow,
    photo_face, quick_caret_face, quick_label_face, quick_legend_faces, quick_pointer_face,
    set_clock_hint_face, slot_back, slot_back_light, slot_front, slot_front_light, sticker_face,
    time_text, title_face, toast_face, value_face, wallpaper_face, word_ink, AboutInfo, BezelArt,
    CartFace, GbShell, Icon, KeyLayout, KeyTex, Keyboard, LetterFaces, LinkBadge, Mould,
    PowerChoice, QuickMenuFaces, QuickRow, QuickValue, StickerFields, Toast, UndoFace, ALERT_PX,
    BOLT_PX, HUD_ICON_PX, HUD_INK, LEGEND,
};

use crate::app::{App, Ground, LinkRow, Phase};
use crate::build_info::Build;
use crate::cart_faces::CartFaces;
use crate::face_builder::FaceBuilder;
use crate::label_cache::{self, Rebuild};
use crate::link_art_builder::LinkArtBuilder;
use crate::link_screen::{LinkSprites, Sprite};
use crate::link_start::{LinkFail, LinkStep};
use crate::session::Session;

const ALERT_INK: [u8; 3] = [0xf0, 0xb4, 0x3c];

/// Draws the card's boot logo as the first frame, before the shelf is built, so the panel is not
/// left black (or on a stale picture) for the second or so the card takes to read. The same bmp
/// BaseOS shows on the kernel splash is used, so the two join. Whether anything was drawn.
pub fn draw_boot_splash(
    compositor: &mut Compositor,
    root: &std::path::Path,
    window: (u32, u32),
) -> bool {
    let Some(logo) = crate::bootlogo::splash_rgba(root, (OUT_W as usize, OUT_H as usize)) else {
        return false;
    };
    compositor.fit(window);
    compositor.begin_frame(Layout::Native);
    compositor.set_screen_power(1.0);
    let tex = compositor.create_texture(OUT_W, OUT_H, &logo);
    let canvas = Canvas::of(Layout::Native, window);
    compositor.draw_list(&[
        Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: OUT_W as f32,
            h: canvas.h,
            colour: [0.0, 0.0, 0.0, 1.0],
        },
        Draw::Tex {
            x: 0.0,
            y: canvas.extra() / 2.0,
            w: OUT_W as f32,
            h: OUT_H as f32,
            tex,
            alpha: 1.0,
        },
    ]);
    compositor.end_frame(window);
    true
}

pub struct Frontend {
    session: Session,
    start: Instant,
    last: Instant,
    draws: Vec<Draw>,
    polaroid_texes: Vec<TexId>,
    title_tex: Option<TexId>,
    faces: FaceBuilder,
    cart_faces: CartFaces,
    rebuild: Option<Rebuild>,
    stale_check: Option<std::sync::mpsc::Receiver<Vec<slot_store::Cart>>>,
    ui_faces: Option<std::sync::mpsc::Receiver<UiFaces>>,
    mould_shadows: Option<std::sync::mpsc::Receiver<(Mould, CartFace)>>,
    link_art: LinkArtBuilder,
    link_art_done: bool,
    core_asked: Option<(Console, String)>,
    core_tex: CoreTextures,
    core_built: Option<(Console, String)>,
    undo_tex: Option<TexId>,
    switcher: Switcher,
    fps: FpsCounter,
    clocks: Clocks,
    about: AboutFace,
    quick_clock: QuickClock,
    quick_palette: QuickPalette,
    quick_theme: QuickTheme,
    quick_boot_logo: QuickTheme,
    quick_hostname: QuickTheme,
    wallpaper: WallpaperSync,
    letters: LetterSync,
    page: PageSync,
    keyboard: KeyboardSync,
    trophies: TrophySync,
    game_bezel: BezelSync,
    shader: ShaderSync,
    look: Option<ShelfLook>,
    link_shot: Option<TexId>,
    link_shot_size: (u32, u32),
    link_shot_shown: bool,
    screenshot_done: Option<std::sync::mpsc::Receiver<Result<std::path::PathBuf, String>>>,
    studio_worker: crate::studio_faces::StudioWorker,
    studio_sync: StudioSync,
    browser_worker: crate::studio_browser::BrowserFaceWorker,
    /// The aspect of the last game frame drawn at its own size, or None for the Game Boy
    /// family's fixed canvas.
    game_aspect: Option<f32>,
    game_rotation: u32,
    /// Whether a game was showing last frame; one coming back starts its blending afresh.
    game_was_visible: bool,
}

#[derive(Default)]
struct StudioSync {
    session: u64,
    gen_sent: u64,
    face_tex: Option<TexId>,
    under_tex: [Option<TexId>; 2],
    chips_tex: Option<TexId>,
}

#[derive(Default)]
struct QuickClock {
    dim: Option<TexId>,
    lit: Option<TexId>,
    shown: String,
}

#[derive(Default)]
struct QuickPalette {
    dim: Option<TexId>,
    lit: Option<TexId>,
    shown: &'static str,
}

#[derive(Default)]
struct QuickTheme {
    dim: Option<TexId>,
    lit: Option<TexId>,
    shown: String,
}

type BezelKey = (Console, BezelPick, Option<BezelArt>, (u32, u32));

struct BezelSync {
    tex: Option<TexId>,
    image: Option<BezelKey>,
    labels: [String; Console::COUNT],
    faces: [(Option<TexId>, Option<TexId>); Console::COUNT],
}

// By hand: the standard library derives Default for arrays of no more than 32.
impl Default for BezelSync {
    fn default() -> Self {
        BezelSync {
            tex: None,
            image: None,
            labels: std::array::from_fn(|_| String::new()),
            faces: [(None, None); Console::COUNT],
        }
    }
}

struct ShaderSync {
    /// The shader file the compositor draws the game with, for its platform.
    shown: Option<(Console, Option<String>)>,
    params_rev: Option<(Console, Option<String>, u64)>,
    labels: [Option<String>; Console::COUNT],
    faces: [(Option<TexId>, Option<TexId>); Console::COUNT],
}

impl Default for ShaderSync {
    fn default() -> Self {
        ShaderSync {
            shown: None,
            params_rev: None,
            labels: std::array::from_fn(|_| None),
            faces: [(None, None); Console::COUNT],
        }
    }
}

#[derive(Default)]
struct WallpaperSync {
    tex: Option<TexId>,
    image: Option<String>,
    /// The wallpaper blurred small, for the letters' glass, made as it is read.
    frost: Option<UndoFace>,
    label: String,
    dim: Option<TexId>,
    lit: Option<TexId>,
}

/// The letters' pictures: each letter made once, the box for as many as the shelf has, and the
/// blurred picture behind them.
#[derive(Default)]
struct LetterSync {
    glyphs: std::collections::HashMap<char, [TexId; 2]>,
    panel: Option<TexId>,
    panel_size: (u32, u32),
    panel_for: Option<(usize, usize)>,
    pill: Option<(TexId, u32, u32)>,
    shown: Vec<char>,
    frost: Option<TexId>,
    frost_of: Option<(Option<Ground>, Option<String>)>,
}

#[derive(Default)]
struct AboutFace {
    tex: Option<TexId>,
    battery: Option<u8>,
    panel: Option<TexId>,
    info: Option<AboutInfo>,
    /// When the panel's readings were last taken. None while About is closed, so opening it
    /// takes them afresh.
    read_at: Option<Millis>,
}

#[derive(Default)]
struct Clocks {
    line: Option<TexId>,
    hint: Option<TexId>,
    shelf: Option<TexId>,
    picked: Option<String>,
    shown: String,
    battery: String,
    battery_tex: Option<TexId>,
    platform: String,
    platform_tex: Option<TexId>,
    note: String,
    note_tex: Option<TexId>,
    title: String,
    title_tex: Option<TexId>,
    ink: [u8; 3],
    sync: Option<String>,
    sync_tex: Option<TexId>,
    cheevo: Option<String>,
    cheevo_tex: Option<TexId>,
    fps: Option<String>,
    fps_tex: Option<TexId>,
}

struct ShelfLook {
    slot: [[TexId; 2]; 2],
    bolt: [TexId; 2],
    /// The footer's Wi-Fi, Bluetooth and cast icons, for the dark look and the light.
    net: [[TexId; 3]; 2],
    port: [Option<TexId>; 2],
    legend: [Vec<(TexId, u32)>; 2],
    /// The textures for a slot in a look other than the plain dark or light: its back, front
    /// and link port. Made once and drawn over for each look after.
    skin: Option<[TexId; 3]>,
    /// The look last loaded into `skin`, and whether it loaded. One that did not is not asked of
    /// the card again until the look changes.
    skin_of: Option<(Appearance, bool)>,
    applied: Option<(Appearance, bool, bool, bool)>,
}

#[derive(Default)]
struct Switcher {
    open: bool,
    titled: Option<String>,
}

struct FpsCounter {
    since: Instant,
    frames: u64,
    active: bool,
    label: String,
    tex: Option<TexId>,
    size: (u32, u32),
}

impl FpsCounter {
    fn new(now: Instant) -> Self {
        Self {
            since: now,
            frames: 0,
            active: false,
            label: String::new(),
            tex: None,
            size: (0, 0),
        }
    }

    fn draw(
        &mut self,
        compositor: &mut Compositor,
        out: &mut Vec<Draw>,
        frames: u64,
        now: Instant,
    ) {
        if !self.active || frames < self.frames {
            self.since = now;
            self.frames = frames;
            self.active = true;
            self.label.clear();
        }
        let elapsed = now.duration_since(self.since);
        if elapsed >= Duration::from_millis(500) {
            let rate = frames.saturating_sub(self.frames) as f64 / elapsed.as_secs_f64();
            ft::counter(ev::UI_FPS_MILLI, (rate * 1000.0).round() as i64);
            ft::counter(ev::UI_FPS_FRAMES, frames.saturating_sub(self.frames) as i64);
            ft::counter(ev::UI_FPS_WINDOW_NS, elapsed.as_nanos() as i64);
            let label = format!("{rate:.0} FPS");
            if label != self.label {
                let face = word_ink(&label, [255, 255, 255]);
                self.size = (face.w, face.h);
                upload(compositor, &mut self.tex, face);
                self.label = label;
            }
            self.since = now;
            self.frames = frames;
        }
        if let Some(tex) = self.tex.filter(|_| !self.label.is_empty()) {
            let (w, h) = (self.size.0 as f32, self.size.1 as f32);
            let x = OUT_W as f32 - w - 8.0;
            out.push(Draw::Rect {
                x: x - 4.0,
                y: 4.0,
                w: w + 8.0,
                h: h + 4.0,
                colour: [0.0, 0.0, 0.0, 0.7],
            });
            out.push(Draw::Tex {
                x,
                y: 6.0,
                w,
                h,
                tex,
                alpha: 1.0,
            });
        }
    }
}

impl Frontend {
    pub fn boot(platform: Box<dyn Platform>) -> Self {
        Self::boot_with(platform, crate::audio::opened_sink())
    }

    pub fn boot_with(platform: Box<dyn Platform>, sink: Box<dyn crate::audio::AudioSink>) -> Self {
        let now = Instant::now();
        let root = platform.root().to_path_buf();
        let cart_faces = CartFaces::spawn(root.clone());
        let mut session = Session::boot_with(root.clone(), sink);
        crate::boot_time::mark("session");
        let stale_check = Self::check_labels(&root, session.app().carts().cloned().collect());
        let timeout = session.app().standby_timeout();
        session.app_mut().set_power(Power::new(platform, timeout));
        Frontend {
            session,
            start: now,
            last: now,
            draws: Vec::new(),
            polaroid_texes: Vec::new(),
            title_tex: None,
            faces: FaceBuilder::spawn(root.clone()),
            cart_faces,
            rebuild: None,
            stale_check,
            ui_faces: None,
            mould_shadows: None,
            link_art: LinkArtBuilder::spawn(),
            link_art_done: false,
            core_asked: None,
            core_tex: CoreTextures::default(),
            core_built: None,
            undo_tex: None,
            switcher: Switcher::default(),
            fps: FpsCounter::new(now),
            clocks: Clocks::default(),
            about: AboutFace::default(),
            quick_clock: QuickClock::default(),
            quick_palette: QuickPalette::default(),
            quick_theme: QuickTheme::default(),
            quick_boot_logo: QuickTheme::default(),
            quick_hostname: QuickTheme::default(),
            wallpaper: WallpaperSync::default(),
            letters: LetterSync::default(),
            page: PageSync::default(),
            keyboard: KeyboardSync::default(),
            trophies: TrophySync::default(),
            game_bezel: BezelSync::default(),
            shader: ShaderSync::default(),
            look: None,
            link_shot: None,
            link_shot_size: (0, 0),
            link_shot_shown: false,
            screenshot_done: None,
            studio_worker: crate::studio_faces::StudioWorker::spawn(),
            studio_sync: StudioSync::default(),
            browser_worker: crate::studio_browser::BrowserFaceWorker::spawn(Some(root)),
            game_aspect: None,
            game_rotation: 0,
            game_was_visible: false,
        }
    }

    fn upload_paper(compositor: &mut Compositor) {
        let mut dec = png::Decoder::new(std::io::Cursor::new(PAPER));
        dec.set_transformations(png::Transformations::normalize_to_color8());
        let Ok(mut reader) = dec.read_info() else {
            return;
        };
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let Ok(info) = reader.next_frame(&mut buf) else {
            return;
        };
        if info.color_type != png::ColorType::Grayscale || info.width != info.height {
            return;
        }
        compositor.set_paper(info.width, &buf[..info.buffer_size()]);
    }

    pub fn upload_faces(&mut self, compositor: &mut Compositor) {
        self.upload_boot_faces(compositor);
        self.cart_faces.settle(self.session.app_mut(), compositor);
        if let Some(faces) = self.ui_faces.take().and_then(|rx| rx.recv().ok()) {
            self.place_ui_faces(compositor, faces);
        }
        if let Some(rx) = self.mould_shadows.take() {
            for (mould, shadow) in rx {
                let id = compositor.create_texture(shadow.w, shadow.h, &shadow.rgba);
                self.session.app_mut().set_cart_shadow(mould, id);
            }
        }
    }

    pub fn upload_boot_faces(&mut self, compositor: &mut Compositor) {
        Self::upload_paper(compositor);
        crate::boot_time::mark("paper");
        // Enqueue visible carts immediately without blocking the first frame; CartFaces
        // streams finished textures in asynchronously every frame while placeholders show.
        self.cart_faces.sync(self.session.app_mut(), compositor);
        crate::boot_time::mark("cart faces");
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("slot-ui-faces".into())
            .spawn(move || {
                let _ = tx.send(UiFaces::build());
            });
        match spawned {
            Ok(_) => self.ui_faces = Some(rx),
            Err(_) => self.place_ui_faces(compositor, UiFaces::build()),
        }
        let icons = Icon::ALL
            .iter()
            .map(|i| {
                let f = icon_face(*i, HUD_ICON_PX, HUD_INK);
                compositor.create_texture(f.w, f.h, &f.rgba)
            })
            .collect();
        self.session.app_mut().set_icon_faces(icons);
        let alert = icon_face(Icon::Alert, ALERT_PX, ALERT_INK);
        let alert = compositor.create_texture(alert.w, alert.h, &alert.rgba);
        self.session.app_mut().set_alert_face(alert);
        let legend = legend_faces(compositor, &LEGEND);
        self.session.app_mut().set_legend_faces(legend);
        let hint = set_clock_hint_face();
        self.clocks.hint = Some(compositor.create_texture(hint.w, hint.h, &hint.rgba));
        let back = hint_face("B", "Back");
        let tex = compositor.create_texture(back.w, back.h, &back.rgba);
        self.session.app_mut().set_clock_back_face((tex, back.w));
        if crate::update::DEV {
            let root = self.session.app().root();
            let version = root.and_then(crate::update::installed_version);
            let version = version.unwrap_or_default();
            let tape = slot_ui::dev_tape_face(&format!("DEV BUILD {version}"));
            let id = compositor.create_texture(tape.w, tape.h, &tape.rgba);
            self.session.app_mut().set_dev_tape(id);
        }
        let star = slot_ui::star_face(slot_ui::STAR_SCALE, slot_ui::STAR_INK);
        let id = compositor.texture_nearest(star.w, star.h, &star.rgba);
        self.session.app_mut().set_star_face(id, star.w, star.h);
        // Upload only the active shelf's mould shadows at boot so we do not block on decoding
        // all 41 embedded shell PNGs; the rest stream in from a background worker.
        let mut eager = [false; Mould::COUNT];
        for mould in self.session.app().active_moulds() {
            if !eager[mould.index()] {
                eager[mould.index()] = true;
                let shadow = mould_shadow(mould);
                let id = compositor.create_texture(shadow.w, shadow.h, &shadow.rgba);
                self.session.app_mut().set_cart_shadow(mould, id);
            }
        }
        let mut rest: Vec<Mould> = self
            .session
            .app()
            .present_moulds()
            .into_iter()
            .filter(|m| !eager[m.index()])
            .collect();
        for mould in Mould::ALL {
            if !eager[mould.index()] && !rest.contains(&mould) {
                rest.push(mould);
            }
        }
        if !rest.is_empty() {
            let (tx, rx) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("slot-mould-shadows".into())
                .spawn(move || {
                    for mould in rest {
                        let shadow = mould_shadow(mould);
                        if tx.send((mould, shadow)).is_err() {
                            return;
                        }
                    }
                });
            match spawned {
                Ok(_) => self.mould_shadows = Some(rx),
                Err(_) => {
                    for mould in Mould::ALL {
                        if !eager[mould.index()] {
                            let shadow = mould_shadow(mould);
                            let id = compositor.create_texture(shadow.w, shadow.h, &shadow.rgba);
                            self.session.app_mut().set_cart_shadow(mould, id);
                        }
                    }
                }
            }
        }
        for (mould, shell) in [
            (Mould::Gba, None),
            (Mould::Notched, Some(GbShell::Notched)),
            (Mould::Rounded, Some(GbShell::Rounded)),
        ] {
            let board = slot_ui::cart_backing(shell);
            let board = compositor.create_texture(board.w, board.h, &board.rgba);
            self.session.app_mut().set_cart_backing(mould, board);
        }
        let slot = {
            let mut upload =
                |bytes: &[u8]| compositor.create_texture(slot_ui::SLOT_W, slot_ui::SLOT_H, bytes);
            [
                [upload(slot_back()), upload(slot_front())],
                [upload(slot_back_light()), upload(slot_front_light())],
            ]
        };
        let dark_bolt = icon_face(Icon::Charging, BOLT_PX, footer_ink(false));
        let light_bolt = icon_face(Icon::Charging, BOLT_PX, footer_ink(true));
        let bolt = [
            compositor.create_texture(dark_bolt.w, dark_bolt.h, &dark_bolt.rgba),
            compositor.create_texture(light_bolt.w, light_bolt.h, &light_bolt.rgba),
        ];
        let net = [false, true].map(|light| {
            [Icon::Wifi, Icon::Bluetooth, Icon::Cast].map(|icon| {
                let f = icon_face(icon, BOLT_PX, footer_ink(light));
                compositor.create_texture(f.w, f.h, &f.rgba)
            })
        });
        self.look = Some(ShelfLook {
            slot,
            bolt,
            net,
            port: [None, None],
            legend: [Vec::new(), Vec::new()],
            skin: None,
            skin_of: None,
            applied: None,
        });
        self.apply_look(compositor);
        crate::boot_time::mark("shelf faces");
        self.upload_ground(compositor);
    }

    fn upload_ground(&mut self, compositor: &mut Compositor) {
        let Some(rgba) = slot_ui::default_background() else {
            return;
        };
        let id = compositor.create_texture(OUT_W, OUT_H, rgba);
        self.session.app_mut().set_ground(id);
        if let Some(rgba) = slot_ui::blur_background() {
            let id = compositor.create_texture(OUT_W, OUT_H, rgba);
            self.session.app_mut().set_blur(id);
        }
    }

    fn apply_look(&mut self, compositor: &mut Compositor) {
        self.sync_skin(compositor);
        let appearance = self.session.app().appearance().clone();
        let light = self.session.app().light();
        let ready = self.look.as_ref().map(|look| {
            let i = usize::from(light);
            let legend_ready = !look.legend[i].is_empty();
            let skin = match &look.skin_of {
                Some((of, true)) if *of == appearance => look.skin,
                _ => None,
            };
            let port = match skin {
                Some([_, _, port]) => Some(port),
                None => look.port[i],
            };
            let port_ready = port.is_some();
            (
                look.applied == Some((appearance.clone(), light, legend_ready, port_ready)),
                skin.map_or(look.slot[i], |[back, front, _]| [back, front]),
                look.bolt[i],
                look.bolt[0],
                port,
                look.legend[i].clone(),
                legend_ready,
                port_ready,
            )
        });
        let Some((done, slot, bolt, hud_bolt, port, legend, legend_ready, port_ready)) = ready
        else {
            return;
        };
        if done {
            return;
        }
        if let Some(look) = &self.look {
            let net = look.net[usize::from(light)];
            self.session.app_mut().set_net_faces(net);
        }
        self.session.app_mut().set_slot_faces(slot[0], slot[1]);
        self.session.app_mut().set_bolt_face(bolt);
        self.session.app_mut().set_hud_bolt_face(hud_bolt);
        if let Some(tex) = port {
            self.session.app_mut().set_link_port(tex);
        }
        if legend_ready {
            self.session.app_mut().set_link_legend_faces(legend);
        }
        if let Some(look) = &mut self.look {
            look.applied = Some((appearance, light, legend_ready, port_ready));
        }
    }

    /// Loads the slot for the look picked into the skin textures when the look changes to one
    /// that is not the plain dark or light.
    fn sync_skin(&mut self, compositor: &mut Compositor) {
        let appearance = self.session.app().appearance().clone();
        let root = self.session.app().root().map(Path::to_path_buf);
        let Some(look) = &mut self.look else {
            return;
        };
        if matches!(&look.skin_of, Some((of, _)) if *of == appearance) {
            return;
        }
        let skin = crate::slot_skin::load(root.as_deref(), &appearance);
        look.skin_of = Some((appearance.clone(), skin.is_some()));
        let Some(skin) = skin else {
            return;
        };
        let (w, h) = (slot_ui::SLOT_W, slot_ui::SLOT_H);
        let strips = [&skin.back, &skin.front, &skin.port];
        match look.skin {
            Some(texes) => {
                for (tex, rgba) in texes.into_iter().zip(strips) {
                    compositor.update_texture(tex, w, h, rgba);
                }
            }
            None => look.skin = Some(strips.map(|rgba| compositor.create_texture(w, h, rgba))),
        }
        if let Appearance::Own(_) = appearance {
            self.session
                .app_mut()
                .set_own_slot_light(slot_ui::strip_is_light(&skin.front));
        }
    }

    fn poll_ui_faces(&mut self, compositor: &mut Compositor) {
        let Some(rx) = &self.ui_faces else {
            return;
        };
        match rx.try_recv() {
            Ok(faces) => {
                self.ui_faces = None;
                self.place_ui_faces(compositor, faces);
                crate::boot_time::mark("ui faces");
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.ui_faces = None,
        }
    }

    fn place_ui_faces(&mut self, compositor: &mut Compositor, faces: UiFaces) {
        let mut cart = |f: CartFace| compositor.create_texture(f.w, f.h, &f.rgba);
        let link_badges = faces.link_badges.into_iter().map(&mut cart).collect();
        let toasts = faces.toasts.into_iter().map(&mut cart).collect();
        let mut up = |f: UndoFace| (compositor.create_texture(f.w, f.h, &f.rgba), f.w, f.h);
        let lines = faces.shutdown.into_iter().map(&mut up).collect();
        let shared: Vec<_> = faces
            .quick_labels
            .into_iter()
            .map(|l| l.map(&mut up))
            .collect();
        let labels = faces.quick_label_of.iter().map(|&i| shared[i]).collect();
        let pointer = up(faces.quick_pointer);
        let values = faces
            .quick_values
            .into_iter()
            .map(|v| v.map(&mut up))
            .collect();
        let carets = faces.quick_carets.map(&mut up);
        let mut pack_legend = |faces: [UndoFace; 7]| {
            faces.map(|f| {
                let (tex, w, _) = up(f);
                (tex, w)
            })
        };
        let legend = pack_legend(faces.quick_legend);
        let legend_light = pack_legend(faces.quick_legend_light);
        let roles = faces.link_roles.into_iter().map(&mut up).collect();
        let linked = up(faces.linked);
        let mut pack = |faces: Vec<UndoFace>| -> Vec<(TexId, u32)> {
            faces
                .into_iter()
                .map(|f| {
                    let (tex, w, _) = up(f);
                    (tex, w)
                })
                .collect()
        };
        let link_legend = pack(faces.link_legend);
        let link_legend_light = pack(faces.link_legend_light);
        let steps = faces.link_steps.into_iter().map(&mut up).collect();
        let fails = faces.link_fails.into_iter().map(&mut up).collect();
        if let Some(look) = &mut self.look {
            look.legend = [link_legend.clone(), link_legend_light];
            look.applied = None;
        }
        let app = self.session.app_mut();
        app.set_link_badge_faces(link_badges);
        app.set_shutdown_faces(lines);
        app.set_quick_menu_faces(QuickMenuFaces {
            labels,
            pointer,
            values,
            carets,
            legend,
            legend_light,
        });
        app.set_link_menu_faces(roles);
        app.set_link_linked_face(linked);
        app.set_link_legend_faces(link_legend);
        app.set_link_step_faces(steps);
        app.set_link_fail_faces(fails);
        app.set_toast_faces(toasts);
    }

    pub fn upload_bezel(&mut self, compositor: &mut Compositor, panel: (u32, u32)) {
        self.session.app_mut().set_panel(panel);
        if !slot_gfx::framed(panel) {
            return;
        }
        let Some(path) = self
            .session
            .app()
            .root()
            .and_then(|root| crate::bezel::pick(root, panel))
        else {
            return;
        };
        if let Some(rgba) = bezel_face(&path, panel.0, panel.1) {
            compositor.set_bezel(panel.0, panel.1, &rgba);
            eprintln!("slot: bezel {}", path.display());
        }
    }

    pub fn render(&mut self, compositor: &mut Compositor, window: (u32, u32)) {
        self.session.app_mut().set_panel(window);
        compositor.fit(window);
        let composed = ft::span(ev::RENDER_COMPOSE, 0);
        self.compose(compositor);
        drop(composed);
        if self.session.app_mut().take_screenshot_due() {
            self.capture_screenshot(compositor);
        }
        let _s = ft::span(ev::GFX_END_FRAME, 0);
        compositor.end_frame(window);
    }

    fn capture_screenshot(&mut self, compositor: &mut Compositor) {
        let Some(root) = self.session.app().root().map(|r| r.to_path_buf()) else {
            self.session.app_mut().screenshot_saved(false);
            return;
        };
        let (w, h) = compositor.frame_size();
        if w == 0 || h == 0 {
            self.session.app_mut().screenshot_saved(false);
            return;
        }
        let rgba = compositor.read_frame();
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("slot-screenshot".into())
            .spawn(move || {
                let _ = tx.send(crate::screenshot::save_rgba(&root, w, h, &rgba));
            });
        match spawned {
            Ok(_) => self.screenshot_done = Some(rx),
            Err(e) => {
                eprintln!("slot: screenshot thread failed: {e}");
                self.session.app_mut().screenshot_saved(false);
            }
        }
    }

    fn poll_screenshot(&mut self) {
        let Some(rx) = &self.screenshot_done else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(path)) => {
                eprintln!("slot: screenshot saved {}", path.display());
                self.screenshot_done = None;
                self.session.app_mut().screenshot_saved(true);
            }
            Ok(Err(e)) => {
                eprintln!("slot: screenshot failed: {e}");
                self.screenshot_done = None;
                self.session.app_mut().screenshot_saved(false);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.screenshot_done = None;
            }
        }
    }

    fn grab_link_shot(&mut self, compositor: &mut Compositor) {
        let open = self.session.app().game_menu_open();
        if !open {
            if self.link_shot_shown {
                self.link_shot_shown = false;
                self.session.app_mut().set_link_shot(None);
            }
            return;
        }
        if self.link_shot_shown {
            return;
        }
        let (w, h) = compositor.frame_size();
        if w == 0 || h == 0 {
            return;
        }
        let rgba = compositor.read_frame();
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        let tex = match self.link_shot {
            Some(id) if self.link_shot_size == (w, h) => {
                compositor.update_texture(id, w, h, &rgba);
                id
            }
            _ => {
                let id = compositor.texture_nearest(w, h, &rgba);
                self.link_shot = Some(id);
                self.link_shot_size = (w, h);
                id
            }
        };
        self.session.app_mut().set_link_shot(Some(tex));
        self.link_shot_shown = true;
    }

    pub fn compose(&mut self, compositor: &mut Compositor) {
        compositor.set_blue_light(self.session.app().blue_light());
        compositor.set_dim(self.session.app().dim());
        compositor.set_saturation(self.session.app().saturation());
        compositor.set_contrast(self.session.app().contrast());
        compositor.set_lcd(self.session.app().lcd());
        compositor.set_frame_blend(self.session.app().frame_blend());
        let visible = self.session.game_visible();
        if visible && !self.game_was_visible {
            compositor.cut_frame_blend();
        }
        self.game_was_visible = visible;
        compositor.set_picture(self.session.app().picture_rect());
        compositor.set_screen_effect(match self.session.app().screen_shader() {
            slot_store::Shader::Off => ScreenEffect::None,
            slot_store::Shader::Lcd3x => ScreenEffect::Lcd3x,
            slot_store::Shader::Grid => ScreenEffect::Grid,
            slot_store::Shader::Dot => ScreenEffect::Dot,
            slot_store::Shader::Simpletex => ScreenEffect::Simpletex,
        });
        compositor.set_shake(self.session.app().screen_shake());
        compositor.set_screen_power(self.session.app().screen_power());
        compositor.set_screen_footer(self.session.app().screen_footer());
        compositor.set_overlay_slide(self.session.app().overlay_slide());
        compositor.set_game_source_rect(self.session.app().source_rect());
        compositor.set_game_layout(self.session.app().game_layout());
        compositor.show_overlay(self.session.app().overlay_shown());
        self.grab_link_shot(compositor);
        let begun = ft::span(ev::GFX_BEGIN_FRAME, 0);
        compositor.begin_frame(self.session.app().layout());
        drop(begun);
        self.poll_background(compositor);
        if let Some(frame) = self.session.frame() {
            ft::instant(ev::RENDER_FRAME, frame.seq as i64);
            let _s = ft::span(ev::GFX_UPLOAD_GAME, frame.seq as i64);
            let size = (frame.shape.width, frame.shape.height);
            let mut drawn = false;
            if let Some(shared) = frame.buffer() {
                // A core in another process left the frame in a buffer its GPU draws into: the
                // GPU here draws it where it is, so nothing is copied of it at all.
                let outcome = compositor.draw_game_shared(
                    shared.generation,
                    shared.index,
                    size.0,
                    size.1,
                    shared.fds.as_deref(),
                );
                drawn = outcome == slot_gfx::SharedGame::Drawn;
                self.session.picture_drawn(shared.generation, outcome);
            }
            if !drawn {
                // Copied out of the core's buffer, or one this frontend cannot draw where it is.
                if let Some(pixels) = frame.pixels() {
                    compositor.upload_game(pixels, size);
                }
            }
            self.game_aspect = frame.shape.aspect;
            self.game_rotation = frame.shape.rotation;
            crate::latency::taken();
        } else if self.session.game_visible() {
            ft::instant(ev::RENDER_REPEAT, 0);
        }
        if self.game_aspect.is_some() {
            // A frame at its own size is all picture, so none of the Game Boy canvas rules apply.
            compositor.set_picture(slot_gfx::WHOLE_TEXTURE);
            compositor.set_game_source_rect(slot_gfx::WHOLE_TEXTURE);
        }
        let stretched = self.session.app().picture_stretched();
        // A picture turned on its side shows the other way round.
        let turned = self.game_rotation % 2 == 1;
        let aspect = self.game_aspect.map(|a| if turned { 1.0 / a } else { a });
        // Drawn over the whole panel, the 720 by 480 canvas is stretched to the panel's shape,
        // so the shape kept on it is the picture's taken back by as much.
        let aspect = match self.session.app().game_layout().panel {
            true => {
                let (w, h) = self.session.app().panel();
                let stretch = (h as f32 / OUT_H as f32) / (w as f32 / OUT_W as f32);
                aspect.map(|a| a * stretch)
            }
            false => aspect,
        };
        compositor.set_game_rotation(self.game_rotation);
        compositor.set_game_aspect(aspect.filter(|_| !stretched));
        let synced = ft::span(ev::RENDER_SYNC, 0);
        self.cart_faces.sync(self.session.app_mut(), compositor);
        sync_clock(self.session.app_mut(), compositor, &mut self.clocks);
        sync_about(self.session.app_mut(), compositor, &mut self.about);
        sync_quick_clock(self.session.app_mut(), compositor, &mut self.quick_clock);
        sync_quick_palette(self.session.app_mut(), compositor, &mut self.quick_palette);
        sync_quick_theme(self.session.app_mut(), compositor, &mut self.quick_theme);
        sync_extra_setting(
            self.session.app_mut(),
            compositor,
            &mut self.quick_boot_logo,
            false,
        );
        sync_extra_setting(
            self.session.app_mut(),
            compositor,
            &mut self.quick_hostname,
            true,
        );
        sync_wallpaper(self.session.app_mut(), compositor, &mut self.wallpaper);
        sync_letters(
            self.session.app_mut(),
            compositor,
            &mut self.letters,
            &self.wallpaper,
        );
        sync_page(self.session.app_mut(), compositor, &mut self.page);
        sync_keyboard(self.session.app_mut(), compositor, &mut self.keyboard);
        sync_trophies(self.session.app_mut(), compositor, &mut self.trophies);
        sync_studio(
            self.session.app_mut(),
            compositor,
            &self.studio_worker,
            &mut self.studio_sync,
        );
        sync_studio_browser(self.session.app_mut(), compositor, &mut self.browser_worker);
        sync_game_bezel(self.session.app_mut(), compositor, &mut self.game_bezel);
        sync_shader(self.session.app_mut(), compositor, &mut self.shader);
        compositor.set_game_bezel(self.session.app().shown_game_bezel());
        compositor.set_sp_frame(self.session.app().sp_frame());
        sync_core_picker(
            self.session.app_mut(),
            compositor,
            &self.faces,
            &mut self.core_asked,
            &mut self.core_tex,
            &mut self.core_built,
        );
        if !self.link_art_done {
            if let Some(art) = self.link_art.take() {
                let mut up = |f: &slot_ui::CartFace| Sprite {
                    tex: compositor.create_texture(f.w, f.h, &f.rgba),
                    w: f.w,
                    h: f.h,
                };
                let port_dark = up(&art.port);
                let port_light = up(&art.port_light);
                if let Some(look) = &mut self.look {
                    look.port = [Some(port_dark.tex), Some(port_light.tex)];
                    look.applied = None;
                }
                let sprites = LinkSprites {
                    port: port_dark,
                    plug_host: up(&art.plug_host),
                    plug_join: up(&art.plug_join),
                    adapter: up(&art.adapter),
                    arcs_right: [
                        up(&art.arcs_right[0]),
                        up(&art.arcs_right[1]),
                        up(&art.arcs_right[2]),
                    ],
                    arcs_left: [
                        up(&art.arcs_left[0]),
                        up(&art.arcs_left[1]),
                        up(&art.arcs_left[2]),
                    ],
                    clicks: up(&art.clicks),
                    arrow_left: up(&art.arrow_left),
                    arrow_right: up(&art.arrow_right),
                };
                self.session.app_mut().set_link_sprites(sprites);
                self.link_art_done = true;
            }
        }
        self.apply_look(compositor);
        sync_switcher(
            self.session.app_mut(),
            compositor,
            Faces {
                pool: &mut self.polaroid_texes,
                title: &mut self.title_tex,
                undo: &mut self.undo_tex,
            },
            &mut self.switcher,
        );
        drop(synced);
        self.draws.clear();
        let app_draw = ft::span(ev::RENDER_APP_DRAW, 0);
        self.session.app().draw(&mut self.draws);
        self.session.app().draw_launch_error(&mut self.draws);
        drop(app_draw);
        if self.session.game_visible()
            && self.session.app().playing_platform() == Console::Dreamcast
        {
            self.fps.draw(
                compositor,
                &mut self.draws,
                self.session.frames_published(),
                Instant::now(),
            );
        } else {
            self.fps.active = false;
        }
        let _s = ft::span(ev::GFX_DRAW_LIST, self.draws.len() as i64);
        compositor.draw_list(&self.draws);
    }

    pub fn drive_emulator(&mut self) {
        self.session.set_driven(true);
    }

    pub fn step_emulator(&self, present: Duration, timeout: Duration) -> bool {
        self.session.step_emulator(present, timeout)
    }

    pub fn rebuilding_labels(&self) -> bool {
        false
    }

    fn check_labels(
        root: &std::path::Path,
        carts: Vec<slot_store::Cart>,
    ) -> Option<std::sync::mpsc::Receiver<Vec<slot_store::Cart>>> {
        let (tx, rx) = std::sync::mpsc::channel();
        let root = root.to_path_buf();
        std::thread::Builder::new()
            .name("slot-label-check".into())
            .spawn(move || {
                let _ = tx.send(label_cache::stale(&root, carts.iter()));
            })
            .ok()
            .map(|_| rx)
    }

    fn poll_label_check(&mut self) {
        if let Some(rebuild) = &self.rebuild {
            if rebuild.finished() {
                self.rebuild = None;
            }
        }
        let Some(rx) = &self.stale_check else {
            return;
        };
        let stale = match rx.try_recv() {
            Ok(stale) => stale,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Vec::new(),
        };
        self.stale_check = None;
        let Some(root) = self.session.app().root().map(|r| r.to_path_buf()) else {
            return;
        };
        if !stale.is_empty() {
            eprintln!(
                "slot: label cache: warming {} new labels in background",
                stale.len()
            );
            self.rebuild = Some(Rebuild::start_background(&root, stale));
        }
    }

    fn poll_mould_shadows(&mut self, compositor: &mut Compositor) {
        let Some(rx) = &self.mould_shadows else {
            return;
        };
        // Upload a few per frame so frame pacing stays steady while shadows stream in.
        for _ in 0..4 {
            match rx.try_recv() {
                Ok((mould, shadow)) => {
                    let id = compositor.create_texture(shadow.w, shadow.h, &shadow.rgba);
                    self.session.app_mut().set_cart_shadow(mould, id);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.mould_shadows = None;
                    return;
                }
            }
        }
    }

    fn poll_background(&mut self, compositor: &mut Compositor) {
        self.poll_label_check();
        self.poll_ui_faces(compositor);
        self.poll_mould_shadows(compositor);
        self.poll_screenshot();
    }

    pub fn advance(&mut self, input: &mut dyn InputSource) {
        let now = self.now();
        let polled = ft::span(ev::INPUT_POLL, 0);
        let events = input.poll(now);
        drop(polled);
        let fed = ft::span(ev::INPUT_FEED, events.len() as i64);
        self.session
            .set_menu_dpad_display(input.menu_dpad_display());
        self.session.set_sticks(input.sticks());
        self.session.feed(events, now);
        drop(fed);
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        let _update = ft::span(ev::SESSION_UPDATE, 0);
        self.sync_link_recovery();
        self.session.update(dt);
        self.sync_link_recovery();
    }

    /// Clears a transient link-loss countdown on the app whenever the emulator reports the peer
    /// back, keeping `app` in sync with `EmuHandle::link_lost`.
    fn sync_link_recovery(&mut self) {
        if self.session.app().link_active() && self.session.emu().is_some_and(|e| !e.link_lost()) {
            self.session.app_mut().peer_back();
        }
    }

    pub fn app(&self) -> &crate::app::App {
        self.session.app()
    }

    pub fn set_left_stick(&mut self, present: bool) {
        self.session.app_mut().set_left_stick(present);
    }

    pub fn core_settling(&self) -> bool {
        self.session.core_settling()
    }

    pub fn advance_at(&mut self, input: &mut dyn InputSource, now: Millis, dt: f32) {
        let events = input.poll(now);
        self.session
            .set_menu_dpad_display(input.menu_dpad_display());
        self.session.set_sticks(input.sticks());
        self.session.feed(events, now);
        self.sync_link_recovery();
        self.session.update(dt);
        self.sync_link_recovery();
    }

    pub fn now_ms(&self) -> Millis {
        self.now()
    }

    fn now(&self) -> Millis {
        self.start.elapsed().as_millis() as Millis
    }

    pub fn dozing(&self) -> bool {
        self.session.dozing()
    }

    pub fn can_deep_sleep(&self) -> bool {
        self.session.app().can_deep_sleep()
    }

    pub fn suspend_timeout(&self) -> Option<std::time::Duration> {
        self.session.app().suspend_timeout()
    }

    pub fn suspend_to_ram(
        &mut self,
        timeout: Option<std::time::Duration>,
    ) -> (slot_power::WakeReason, u64) {
        self.session.app_mut().settle_saves();
        self.session.app_mut().suspend_to_ram(timeout)
    }

    pub fn wake_from_suspend(&mut self) {
        self.session.app_mut().wake_from_suspend();
    }

    pub fn prepare_suspend_poweroff(&mut self) {
        self.session.app_mut().prepare_suspend_poweroff();
    }

    pub fn powering_off(&self) -> bool {
        self.session.app().ready_to_power_off()
    }

    pub fn restarting(&self) -> bool {
        self.session.app().ready_to_restart()
    }

    pub fn restart(&mut self) {
        self.session.close_audio();
        self.session.app_mut().clear_loading_mark();
        self.session.app_mut().restart();
    }

    pub fn reloading(&self) -> bool {
        self.session.app().ready_to_reload()
    }

    pub fn reload(&mut self) {
        self.session.app_mut().clear_loading_mark();
        self.session.app_mut().reload();
    }

    pub fn poweroff(&mut self) {
        self.session.close_audio();
        self.session.app_mut().clear_loading_mark();
        self.session.app_mut().poweroff();
    }

    pub fn switch_display(&mut self) {
        self.session.app_mut().switch_display();
    }

    pub fn set_external_display(&mut self, on: bool) {
        self.session.app_mut().set_external_display(on);
    }
}

fn link_legend_faces(ink: [u8; 3]) -> Vec<UndoFace> {
    link_button_legends(ink)
}

fn legend_faces(compositor: &mut Compositor, legend: &[(&str, &str)]) -> Vec<TexId> {
    legend
        .iter()
        .map(|(key, label)| {
            let f = hint_face(key, label);
            compositor.create_texture(f.w, f.h, &f.rgba)
        })
        .collect()
}

struct UiFaces {
    link_badges: Vec<CartFace>,
    shutdown: Vec<UndoFace>,
    /// One a label: the per-system rows share theirs ("Shader", "Bezel").
    quick_labels: Vec<[UndoFace; 2]>,
    /// Which of `quick_labels` each row of `QuickRow::ALL` shows.
    quick_label_of: Vec<usize>,
    quick_pointer: UndoFace,
    quick_values: Vec<[UndoFace; 2]>,
    quick_carets: [UndoFace; 2],
    quick_legend: [UndoFace; 7],
    quick_legend_light: [UndoFace; 7],
    link_roles: Vec<UndoFace>,
    linked: UndoFace,
    link_legend: Vec<UndoFace>,
    link_legend_light: Vec<UndoFace>,
    link_steps: Vec<UndoFace>,
    link_fails: Vec<UndoFace>,
    toasts: Vec<CartFace>,
}

impl UiFaces {
    fn build() -> Self {
        UiFaces {
            link_badges: LinkBadge::FACES
                .iter()
                .map(|b| {
                    let (badge, ink) = (
                        b.badge().expect("a face has a glyph"),
                        b.colour().expect("and a colour"),
                    );
                    badge_face(badge, HUD_ICON_PX, ink)
                })
                .collect(),
            shutdown: PowerChoice::ALL
                .iter()
                .map(|c| {
                    menu_face(match c {
                        PowerChoice::Restart => "Restarting",
                        PowerChoice::PowerOff => "Powering Down",
                        PowerChoice::Reload => "Reloading",
                    })
                })
                .collect(),
            quick_labels: quick_label_rows()
                .0
                .iter()
                .map(|r| [false, true].map(|lit| quick_label_face(*r, lit)))
                .collect(),
            quick_label_of: quick_label_rows().1,
            quick_pointer: quick_pointer_face(),
            quick_values: QuickValue::ALL
                .iter()
                .map(|v| [false, true].map(|lit| value_face(v.text(), lit)))
                .collect(),
            quick_carets: [false, true].map(quick_caret_face),
            quick_legend: quick_legend_faces(footer_ink(false)),
            quick_legend_light: quick_legend_faces(footer_ink(true)),
            link_roles: LinkRow::ALL.iter().map(|r| menu_face(r.text())).collect(),
            linked: menu_face("Linked"),
            link_legend: link_legend_faces(footer_ink(false)),
            link_legend_light: link_legend_faces(footer_ink(true)),
            link_steps: LinkStep::ALL.iter().map(|s| menu_face(s.line())).collect(),
            link_fails: LinkFail::SHOWN
                .iter()
                .map(|f| menu_face(f.line()))
                .collect(),
            toasts: Toast::all().into_iter().map(toast_face).collect(),
        }
    }
}

struct Faces<'a> {
    pool: &'a mut Vec<TexId>,
    title: &'a mut Option<TexId>,
    undo: &'a mut Option<TexId>,
}

fn sync_switcher(app: &mut App, compositor: &mut Compositor, texes: Faces, state: &mut Switcher) {
    if !matches!(app.phase(), Phase::Polaroids { .. }) {
        state.open = false;
        return;
    }
    if !state.open {
        state.open = true;
        state.titled = None;
        let faces: Vec<_> = app.polaroid_entries().iter().map(photo_face).collect();
        let ids = faces
            .iter()
            .enumerate()
            .map(|(i, f)| match texes.pool.get(i) {
                Some(id) => {
                    compositor.update_texture(*id, f.w, f.h, &f.rgba);
                    *id
                }
                None => {
                    let id = compositor.texture_nearest(f.w, f.h, &f.rgba);
                    texes.pool.push(id);
                    id
                }
            })
            .collect();
        app.set_polaroid_faces(ids);

        let label = app
            .undo_label()
            .map(|l| upload(compositor, texes.undo, hint_face("X", l)));
        app.set_undo_face(label);
    }
    if state.titled.as_deref() != app.polaroid_stamp() {
        state.titled = app.polaroid_stamp().map(str::to_string);
        let face = title_face(&app.polaroid_title(&format_stamp(app.wall_secs())));
        let id = upload(compositor, texes.title, face);
        app.set_polaroid_title_face(id);
    }
}

fn sync_clock(app: &mut App, compositor: &mut Compositor, clocks: &mut Clocks) {
    let ink = app.status_ink();
    if clocks.ink != ink {
        clocks.ink = ink;
        clocks.shown.clear();
        clocks.battery.clear();
    }
    let picked = app.picker().map(|p| p.text());
    if picked != clocks.picked {
        clocks.picked = picked;
        if let (Some(face), Some(hint)) = (app.picker().map(|p| p.face()), clocks.hint) {
            let line = upload(compositor, &mut clocks.line, face);
            app.set_clock_faces(line, hint);
        }
    }
    let shown = time_text(app.wall_secs(), app.clock_12h());
    if shown != clocks.shown {
        let face = word_ink(&shown, clocks.ink);
        clocks.shown = shown;
        let w = face.w;
        let id = upload(compositor, &mut clocks.shelf, face);
        app.set_shelf_clock_face(id, w);
    }
    let sync = app.sync_text();
    if sync != clocks.sync {
        clocks.sync = sync.clone();
        let face = sync.map(|line| {
            let f = slot_ui::line_toast_face(&line);
            let id = upload_rgba(compositor, &mut clocks.sync_tex, f.w, f.h, &f.rgba);
            (id, f.w, f.h)
        });
        app.set_sync_face(face);
    }
    let cheevo = app.cheevo_text();
    if cheevo != clocks.cheevo {
        clocks.cheevo = cheevo.clone();
        let face = cheevo.map(|line| {
            let f = slot_ui::line_toast_face(&line);
            let id = upload_rgba(compositor, &mut clocks.cheevo_tex, f.w, f.h, &f.rgba);
            (id, f.w, f.h)
        });
        app.set_cheevo_face(face);
    }
    let fps = app.fps_text();
    if fps != clocks.fps {
        clocks.fps = fps.clone();
        let face = fps.map(|line| {
            let f = slot_ui::fps_face(&line);
            let id = upload_rgba(compositor, &mut clocks.fps_tex, f.w, f.h, &f.rgba);
            (id, f.w, f.h)
        });
        app.set_fps_face(face);
    }
    let platform_shown = app.slot_text().unwrap_or_default();
    if platform_shown != clocks.platform {
        clocks.platform = platform_shown.clone();
        if platform_shown.is_empty() {
            app.clear_shelf_platform();
        } else {
            let face = word_ink(&platform_shown, [0xff, 0xff, 0xff]);
            let w = face.w;
            let id = upload(compositor, &mut clocks.platform_tex, face);
            app.set_shelf_platform_face(id, w);
        }
    }
    let note_shown = app.note_text().unwrap_or_default();
    if note_shown != clocks.note {
        clocks.note = note_shown.clone();
        if note_shown.is_empty() {
            app.clear_shelf_note();
        } else {
            let face = word_ink(&note_shown, [0xff, 0xff, 0xff]);
            let w = face.w;
            let id = upload(compositor, &mut clocks.note_tex, face);
            app.set_shelf_note_face(id, w);
        }
    }
    let title_shown = app.title_text().unwrap_or_default();
    if title_shown != clocks.title {
        clocks.title = title_shown.clone();
        if title_shown.is_empty() {
            app.clear_shelf_title();
        } else {
            let face = slot_ui::title_line_face(&title_shown);
            let w = face.w;
            let id = upload(compositor, &mut clocks.title_tex, face);
            app.set_shelf_title_face(id, w);
        }
    }
    let battery_shown = app
        .battery()
        .map(|b| format!("{}%", b.percent))
        .unwrap_or_default();
    if battery_shown != clocks.battery {
        clocks.battery = battery_shown.clone();
        if !battery_shown.is_empty() {
            let face = word_ink(&battery_shown, clocks.ink);
            let w = face.w;
            let id = upload(compositor, &mut clocks.battery_tex, face);
            app.set_battery_percent_face(id, w);
        }
    }
}

fn bezel_key(pick: &BezelPick, art: Option<BezelArt>, last: Option<BezelArt>) -> Option<BezelArt> {
    match pick {
        BezelPick::Default => art.or(last),
        _ => None,
    }
}

fn sync_game_bezel(app: &mut App, compositor: &mut Compositor, state: &mut BezelSync) {
    let platform = app.playing_platform();
    let pick = app.resolved_bezel(platform);
    let (w, h) = app.game_bezel_size();
    let last = state.image.as_ref().and_then(|image| image.2);
    let art = bezel_key(&pick, app.bezel_art(), last);
    let shown = (platform, pick, art, (w, h));
    if state.image.as_ref() != Some(&shown) {
        let mut overlay = None;
        let rgba = match &shown.1 {
            BezelPick::None | BezelPick::Auto | BezelPick::Ags102 => None,
            BezelPick::Default => shown
                .2
                .and_then(|kind| default_game_bezel_face(platform == Console::Gbc, kind, w, h)),
            BezelPick::File(name) => {
                overlay = app
                    .root()
                    .and_then(|root| crate::bezel::find(root, platform, name, app.panel()))
                    .and_then(|path| crate::bezel::load(&path));
                None
            }
        };
        compositor.set_overlay(
            overlay
                .as_ref()
                .map(|o| (o.w, o.h, o.rgba.as_slice(), o.window)),
        );
        app.set_game_overlay(overlay.is_some());
        // One texture, resized in place when the bezel's size changes, as the compositor has no
        // way to free one.
        let tex = rgba.map(|rgba| match state.tex {
            Some(id) => {
                compositor.update_texture(id, w, h, &rgba);
                id
            }
            None => {
                let id = compositor.create_texture(w, h, &rgba);
                state.tex = Some(id);
                id
            }
        });
        app.set_game_bezel(tex);
        state.image = Some(shown);
    }
    if app.quick_menu().is_none() && app.in_game_menu().is_none() {
        return;
    }
    for (at, platform) in Console::ALL.into_iter().enumerate() {
        let label = app.resolved_bezel(platform).label();
        if state.labels[at] == label {
            continue;
        }
        let (dim, lit) = (value_face(&label, false), value_face(&label, true));
        let (dim_size, lit_size) = ((dim.w, dim.h), (lit.w, lit.h));
        let dim = upload(compositor, &mut state.faces[at].0, dim);
        let lit = upload(compositor, &mut state.faces[at].1, lit);
        app.set_quick_bezel_faces(
            platform,
            (dim, dim_size.0, dim_size.1),
            (lit, lit_size.0, lit_size.1),
        );
        state.labels[at] = label;
    }
}

fn sync_shader(app: &mut App, compositor: &mut Compositor, state: &mut ShaderSync) {
    let platform = app.playing_platform();
    let shown = (platform, app.custom_shader(platform).map(str::to_owned));
    if state.shown.as_ref() != Some(&shown) {
        let loaded = shown.1.as_deref().and_then(|name| {
            let loaded = crate::shader::load(app.root()?, name);
            loaded.map_err(|e| eprintln!("slot: shader {e}")).ok()
        });
        let built = compositor.set_custom_shader(
            loaded.as_ref().map(|l| l.source.as_str()),
            loaded.as_ref().is_some_and(|l| l.linear),
        );
        if let (Err(e), Some(name)) = (built, &shown.1) {
            eprintln!("slot: shader {name}: {e}");
        }
        state.shown = Some(shown.clone());
        state.params_rev = None;
    }
    let rev_key = (shown.0, shown.1, app.shader_params_rev());
    if state.params_rev.as_ref() != Some(&rev_key) {
        let overrides = app.shader_param_overrides(platform);
        compositor.set_shader_parameters(&overrides);
        state.params_rev = Some(rev_key);
    }
    if app.quick_menu().is_none() && app.in_game_menu().is_none() {
        return;
    }
    for (at, platform) in Console::ALL.into_iter().enumerate() {
        let label = app.custom_shader(platform).map(|name| {
            Path::new(name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(name)
                .to_owned()
        });
        if state.labels[at] == label {
            continue;
        }
        let faces = label.as_deref().map(|label| {
            let (dim, lit) = (value_face(label, false), value_face(label, true));
            let (dim_size, lit_size) = ((dim.w, dim.h), (lit.w, lit.h));
            let dim = upload(compositor, &mut state.faces[at].0, dim);
            let lit = upload(compositor, &mut state.faces[at].1, lit);
            [(dim, dim_size.0, dim_size.1), (lit, lit_size.0, lit_size.1)]
        });
        app.set_quick_shader_faces(platform, faces);
        state.labels[at] = label;
    }
}

fn sync_wallpaper(app: &mut App, compositor: &mut Compositor, state: &mut WallpaperSync) {
    let shown = app.shown_wallpaper();
    if state.image != shown {
        state.image = shown.clone();
        state.frost = None;
        if let Some(name) = &shown {
            if let Some(rgba) = app
                .root()
                .map(|root| crate::wallpaper::path(root, name))
                .and_then(|path| wallpaper_face(&path))
            {
                let id = match state.tex {
                    Some(id) => {
                        compositor.update_texture(id, OUT_W, OUT_H, &rgba);
                        id
                    }
                    None => {
                        let id = compositor.create_texture(OUT_W, OUT_H, &rgba);
                        state.tex = Some(id);
                        id
                    }
                };
                app.set_wallpaper(id);
                state.frost = Some(slot_ui::frost(&rgba, OUT_W, OUT_H));
            }
        }
    }
    if app.quick_menu().is_none() {
        return;
    }
    let label = app.resolved_wallpaper().label();
    if state.label == label {
        return;
    }
    let (dim, lit) = (value_face(&label, false), value_face(&label, true));
    let (dim_size, lit_size) = ((dim.w, dim.h), (lit.w, lit.h));
    let dim = upload(compositor, &mut state.dim, dim);
    let lit = upload(compositor, &mut state.lit, lit);
    app.set_quick_wallpaper_faces((dim, dim_size.0, dim_size.1), (lit, lit_size.0, lit_size.1));
    state.label = label;
}

/// Makes the letters' pictures as they open: each letter the first time a shelf has it, the box
/// when its rows or columns change, and the frosted picture when what is behind the shelf does.
fn sync_letters(
    app: &mut App,
    compositor: &mut Compositor,
    state: &mut LetterSync,
    wallpaper: &WallpaperSync,
) {
    let Some(letters) = app.letter_picker().map(|p| p.letters().to_vec()) else {
        return;
    };
    let ground = app.shown_ground();
    let behind = (
        ground,
        wallpaper
            .image
            .clone()
            .filter(|_| ground == Some(Ground::Own)),
    );
    if state.frost_of.as_ref() != Some(&behind) {
        let made = match ground {
            Some(Ground::Default) => slot_ui::default_background(),
            Some(Ground::Blur) => slot_ui::blur_background(),
            Some(Ground::Own) | None => None,
        }
        .map(|rgba| slot_ui::frost(rgba, OUT_W, OUT_H));
        let frost = match ground {
            Some(Ground::Own) => wallpaper.frost.as_ref(),
            _ => made.as_ref(),
        };
        let tex = frost.map(|f| upload_rgba(compositor, &mut state.frost, f.w, f.h, &f.rgba));
        app.set_letter_frost(tex);
        state.frost_of = Some(behind);
    }
    if state.shown == letters {
        return;
    }
    for &letter in &letters {
        state.glyphs.entry(letter).or_insert_with(|| {
            [false, true].map(|lit| {
                let f = letter_face(letter, lit);
                compositor.create_texture(f.w, f.h, &f.rgba)
            })
        });
    }
    let grid = slot_ui::letter_grid(letters.len());
    if state.panel_for != Some(grid) {
        let face = letter_panel_face(letters.len());
        state.panel_size = (face.w, face.h);
        upload(compositor, &mut state.panel, face);
        state.panel_for = Some(grid);
    }
    let pill = *state.pill.get_or_insert_with(|| {
        let f = letter_pill_face();
        (compositor.create_texture(f.w, f.h, &f.rgba), f.w, f.h)
    });
    let (Some(panel), (pw, ph)) = (state.panel, state.panel_size) else {
        return;
    };
    app.set_letter_faces(LetterFaces {
        glyphs: letters.iter().map(|c| state.glyphs[c]).collect(),
        letters: letters.clone(),
        panel: (panel, pw, ph),
        pill,
    });
    state.shown = letters;
}

fn sync_quick_clock(app: &mut App, compositor: &mut Compositor, state: &mut QuickClock) {
    if app.quick_menu().is_none() {
        return;
    }
    let text = date_time(app.wall_secs(), app.clock_12h());
    if text == state.shown {
        return;
    }
    let (dim, lit) = (value_face(&text, false), value_face(&text, true));
    let (dim_size, lit_size) = ((dim.w, dim.h), (lit.w, lit.h));
    let dim = upload(compositor, &mut state.dim, dim);
    let lit = upload(compositor, &mut state.lit, lit);
    app.set_quick_clock_faces((dim, dim_size.0, dim_size.1), (lit, lit_size.0, lit_size.1));
    state.shown = text;
}

fn sync_quick_theme(app: &mut App, compositor: &mut Compositor, state: &mut QuickTheme) {
    if app.quick_menu().is_none() {
        return;
    }
    let text = app.resolved_appearance().label();
    if text == state.shown {
        return;
    }
    let (dim, lit) = (value_face(&text, false), value_face(&text, true));
    let (dim_size, lit_size) = ((dim.w, dim.h), (lit.w, lit.h));
    let dim = upload(compositor, &mut state.dim, dim);
    let lit = upload(compositor, &mut state.lit, lit);
    app.set_quick_theme_faces((dim, dim_size.0, dim_size.1), (lit, lit_size.0, lit_size.1));
    state.shown = text;
}

fn sync_extra_setting(
    app: &mut App,
    compositor: &mut Compositor,
    state: &mut QuickTheme,
    hostname: bool,
) {
    if app.quick_menu().is_none() {
        return;
    }
    let text = if hostname {
        app.hostname_label()
    } else {
        app.boot_logo_label()
    };
    if text == state.shown {
        return;
    }
    let text = text.to_string();
    let (dim, lit) = (value_face(&text, false), value_face(&text, true));
    let (ds, ls) = ((dim.w, dim.h), (lit.w, lit.h));
    let dim = upload(compositor, &mut state.dim, dim);
    let lit = upload(compositor, &mut state.lit, lit);
    app.set_extra_setting_faces(hostname, [(dim, ds.0, ds.1), (lit, ls.0, ls.1)]);
    state.shown = text;
}

fn sync_quick_palette(app: &mut App, compositor: &mut Compositor, state: &mut QuickPalette) {
    if app.in_game_menu().is_none() {
        return;
    }
    let text = app.gb_palette_label();
    if text == state.shown {
        return;
    }
    let (dim, lit) = (value_face(text, false), value_face(text, true));
    let (dim_size, lit_size) = ((dim.w, dim.h), (lit.w, lit.h));
    let dim = upload(compositor, &mut state.dim, dim);
    let lit = upload(compositor, &mut state.lit, lit);
    app.set_quick_palette_faces((dim, dim_size.0, dim_size.1), (lit, lit_size.0, lit_size.1));
    state.shown = text;
}

fn sync_about(app: &mut App, compositor: &mut Compositor, state: &mut AboutFace) {
    if !matches!(app.phase(), Phase::About) {
        state.read_at = None;
        return;
    }
    let now = app.now();
    if state
        .read_at
        .is_none_or(|at| now.saturating_sub(at) >= crate::about::POLL_MS)
    {
        state.read_at = Some(now);
        let info = crate::about::info(app);
        if state.info.as_ref() != Some(&info) {
            let id = upload(compositor, &mut state.panel, about_face(&info));
            app.set_about_face(id);
            state.info = Some(info);
        }
    }
    let battery = app.battery().map(|b| b.percent);
    if state.tex.is_some() && state.battery == battery {
        return;
    }
    state.battery = battery;
    let build = Build::current();
    let face = sticker_face(&StickerFields {
        battery,
        serial: &build.serial(),
        dirty_digit: build.dirty_digit(),
    });
    let id = upload(compositor, &mut state.tex, face);
    app.set_sticker_face(id);
}

/// The textures a UMD's disc and shell reuse from one cart to the next.
#[derive(Default)]
struct CoreTextures {
    disc: Option<TexId>,
    shell: Option<TexId>,
}

fn request_core_faces(
    app: &App,
    builder: &FaceBuilder,
    asked: &mut Option<(Console, String)>,
    built: &mut Option<(Console, String)>,
) -> Option<(Console, String)> {
    let highlighted = app.selected_cart().map(|c| (c.platform, c.stem.clone()));
    if highlighted.is_some() && *asked != highlighted {
        if let Some(cart) = app.selected_cart() {
            builder.request(cart.clone());
        }
        *asked = highlighted.clone();
        *built = None;
    }
    highlighted
}

fn sync_core_picker(
    app: &mut App,
    compositor: &mut Compositor,
    builder: &FaceBuilder,
    asked: &mut Option<(Console, String)>,
    tex: &mut CoreTextures,
    built: &mut Option<(Console, String)>,
) {
    let highlighted = request_core_faces(app, builder, asked, built);
    let Some(faces) = builder.take() else {
        return;
    };
    let Some((platform, stem)) = &highlighted else {
        return;
    };
    if faces.platform != *platform || *stem != faces.stem || *built == highlighted {
        return;
    }
    if let Some(spin) = &faces.spin {
        let disc = upload_rgba(
            compositor,
            &mut tex.disc,
            spin.disc.w,
            spin.disc.h,
            &spin.disc.rgba,
        );
        let shell = upload_rgba(
            compositor,
            &mut tex.shell,
            spin.shell.w,
            spin.shell.h,
            &spin.shell.rgba,
        );
        app.set_spin_faces(faces.stem.clone(), disc, shell);
    }
    *built = Some((*platform, faces.stem));
}

#[derive(Default)]
struct TrophySync {
    textures: Option<slot_ui::TrophyTextures>,
}

fn studio_text_face(text: &str, style: crate::studio_view::Style) -> CartFace {
    use crate::studio_view::Style;
    let (px, ink): (f32, [u8; 3]) = match style {
        Style::Heading => (22.0, [0xff, 0xff, 0xff]),
        Style::Detail => (15.0, [0xd8, 0xee, 0xe4]),
        Style::Digit => (28.0, [0xd0, 0xe8, 0xde]),
        Style::DigitOn => (28.0, [0xff, 0xff, 0xff]),
    };
    let Some(font) = slot_ui::text::label_font() else {
        let f = word_ink(text, ink);
        return CartFace {
            rgba: f.rgba,
            w: f.w,
            h: f.h,
        };
    };
    let tracking = px * 0.03;
    let mut adv = 0.0f32;
    for ch in text.chars() {
        adv += font.metrics(ch, px).advance_width + tracking;
    }
    let w = (adv.ceil() as u32 + 8).max(2);
    let h = (px * 1.4).ceil() as u32;
    let layout = slot_ui::text::Layout {
        lines: vec![text.to_string()],
        px,
        tracking,
    };
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    slot_ui::text::draw_left(&mut rgba, w, h, &layout, 2.0, ink);
    CartFace { rgba, w, h }
}

fn sync_studio(
    app: &mut App,
    compositor: &mut Compositor,
    worker: &crate::studio_faces::StudioWorker,
    sync: &mut StudioSync,
) {
    for msg in worker.poll() {
        match msg {
            crate::studio_faces::WorkerOut::Preview(built) => {
                let face_tex = upload_rgba(
                    compositor,
                    &mut sync.face_tex,
                    built.face.w,
                    built.face.h,
                    &built.face.rgba,
                );
                let under = built.under.map(|[int_f, back_f]| {
                    let i_tex = upload_rgba(
                        compositor,
                        &mut sync.under_tex[0],
                        int_f.w,
                        int_f.h,
                        &int_f.rgba,
                    );
                    let b_tex = upload_rgba(
                        compositor,
                        &mut sync.under_tex[1],
                        back_f.w,
                        back_f.h,
                        &back_f.rgba,
                    );
                    [(i_tex, int_f.w, int_f.h), (b_tex, back_f.w, back_f.h)]
                });
                app.set_studio_face((face_tex, built.face.w, built.face.h), under);
            }
            crate::studio_faces::WorkerOut::Chips(atlas) => {
                let tex = upload_rgba(
                    compositor,
                    &mut sync.chips_tex,
                    atlas.w,
                    atlas.h,
                    &atlas.rgba,
                );
                app.set_studio_chips(tex, atlas.w, atlas.h, atlas.cell);
            }
        }
    }

    for (text, style) in app.launch_error_texts() {
        if !app.has_studio_text(&text, style) {
            let f = studio_text_face(&text, style);
            let tex = compositor.create_texture(f.w, f.h, &f.rgba);
            app.set_studio_text(text, style, (tex, f.w, f.h));
        }
    }

    if !app.studio_open() {
        return;
    }

    if let Some(title) = app
        .studio()
        .map(|s| crate::studio_browser::ellipsize(&slot_ui::label_text(&s.cart), 34))
    {
        if !app.has_studio_text(&title, crate::studio_view::Style::Heading) {
            let f = studio_text_face(&title, crate::studio_view::Style::Heading);
            let tex = compositor.create_texture(f.w, f.h, &f.rgba);
            app.set_studio_text(title, crate::studio_view::Style::Heading, (tex, f.w, f.h));
        }
    }

    let session = app.studio_session();
    if sync.session != session {
        sync.session = session;
        sync.gen_sent = 0;
        if let Some(s) = app.studio() {
            worker.chips(s.cart.clone(), s.current_shell().colour, s.current_ground());
        }
    }

    if let Some(job) = app.studio_preview_job() {
        if job.gen != sync.gen_sent {
            sync.gen_sent = job.gen;
            worker.preview(job);
        }
    }

    if let Some(v) = app.studio_view() {
        for item in v.items {
            if let crate::studio_view::Item::Text { text, style, .. } = item {
                if !app.has_studio_text(&text, style) {
                    let f = studio_text_face(&text, style);
                    let tex = compositor.create_texture(f.w, f.h, &f.rgba);
                    app.set_studio_text(text, style, (tex, f.w, f.h));
                }
            }
        }
    }

    if let Some(legends) = app.studio().map(|s| s.legends()) {
        for legend in legends {
            if !app.has_studio_legend(legend) {
                let (key, label) = crate::studio_view::legend_label(legend);
                let f = if key.is_empty() {
                    arrows_hint_face(label)
                } else {
                    hint_face(key, label)
                };
                let tex = compositor.create_texture(f.w, f.h, &f.rgba);
                app.set_studio_legend(legend, (tex, f.w, f.h));
            }
        }
    }
}

fn sync_studio_browser(
    app: &mut App,
    compositor: &mut Compositor,
    worker: &mut crate::studio_browser::BrowserFaceWorker,
) {
    const MAX_BROWSER_FACES: usize = 48;
    const MAX_BROWSER_TEXTS: usize = 128;

    for key in app.take_browser_invalidated() {
        worker.invalidate(&key);
    }

    let wanted = app.browser_wanted_carts();
    let keep: std::collections::HashSet<(Console, String)> = wanted
        .iter()
        .map(|c| (c.platform, c.stem.clone()))
        .collect();

    for (key, face) in worker.poll() {
        let tex = if let Some(&(existing, _, _, _)) = app.browser_faces_map().get(&key) {
            compositor.update_texture(existing, face.w, face.h, &face.rgba);
            existing
        } else if let Some(reused) = app.evict_oldest_browser_face(&keep, MAX_BROWSER_FACES) {
            compositor.update_texture(reused, face.w, face.h, &face.rgba);
            reused
        } else {
            compositor.create_texture(face.w, face.h, &face.rgba)
        };
        app.set_browser_face(key, tex, face.w, face.h);
    }

    if app.studio_browser().is_none() {
        return;
    }

    worker.request(wanted, app.browser_faces_map());

    if let Some(v) = app.browser_view() {
        for item in v.items {
            if let crate::studio_browser::BrowserItem::Text { text, style, .. } = item {
                if !app.has_browser_text(&text, style) {
                    let f = studio_text_face(&text, style);
                    let tex = if let Some(reused) = app.evict_oldest_browser_text(MAX_BROWSER_TEXTS)
                    {
                        compositor.update_texture(reused, f.w, f.h, &f.rgba);
                        reused
                    } else {
                        compositor.create_texture(f.w, f.h, &f.rgba)
                    };
                    app.set_browser_text(text, style, tex, f.w, f.h);
                }
            }
        }
    }

    if let Some(legends) = app.studio_browser().map(|b| b.legends()) {
        for legend in legends {
            if !app.has_browser_legend(legend) {
                let (key, label) = legend.key_label();
                let f = hint_face(key, label);
                let tex = compositor.create_texture(f.w, f.h, &f.rgba);
                app.set_browser_legend(legend, (tex, f.w, f.h));
            }
        }
    }
}

fn sync_trophies(app: &mut App, compositor: &mut Compositor, state: &mut TrophySync) {
    if !app.in_trophy_room() {
        return;
    }
    if state.textures.is_none() {
        let Some(assets) = slot_ui::trophy_assets() else {
            return;
        };
        let tiers = [0, 1, 2, 3, 4].map(|i| {
            let (rgba, w, h) = &assets.tiers[i];
            compositor.create_texture(*w, *h, rgba)
        });
        let (glow, gw, gh) = slot_ui::spotlight_rgba();
        let (shaft, sw, sh) = slot_ui::beam_rgba();
        state.textures = Some(slot_ui::TrophyTextures {
            tiers,
            spot: compositor.create_texture(gw, gh, &glow),
            beam: compositor.create_texture(sw, sh, &shaft),
        });
    }
    app.set_trophy_textures(state.textures);
}

#[derive(Default)]
struct PageSync {
    shown: Option<crate::app::PageModel>,
    tex: Option<TexId>,
}

/// Draws the page slot lays out whole, a list or reader, each time what it shows changes.
fn sync_page(app: &mut App, compositor: &mut Compositor, state: &mut PageSync) {
    let model = app.page_model();
    if model == state.shown {
        return;
    }
    if let Some(page) = &model {
        let face = match page {
            crate::app::PageModel::List(list) => list.face(),
            crate::app::PageModel::Qr(qr) => qr.face(),
            crate::app::PageModel::Text(text) => text.face(),
            crate::app::PageModel::Picture(picture) => picture.face(),
            crate::app::PageModel::App(app) => app.face(),
            crate::app::PageModel::Screen(page) => {
                let canvas = app.canvas();
                page.screen(canvas.w as u32, canvas.h as u32)
            }
            crate::app::PageModel::Video(video) => {
                let (w, h) = (crate::apps::video::W, crate::apps::video::H);
                // Nothing to show until the first picture is in.
                if video.frame.rgba.len() == (w * h * 4) as usize {
                    let tex = match &video.osd {
                        Some(osd) => upload(
                            compositor,
                            &mut state.tex,
                            slot_ui::video_osd(&video.frame.rgba, w, h, osd),
                        ),
                        None => upload_rgba(compositor, &mut state.tex, w, h, &video.frame.rgba),
                    };
                    app.set_page_face(tex, w, h);
                }
                state.shown = model;
                return;
            }
        };
        let (w, h) = (face.w, face.h);
        let tex = upload(compositor, &mut state.tex, face);
        app.set_page_face(tex, w, h);
    }
    state.shown = model;
}

#[derive(PartialEq, Eq)]
struct KeyShape {
    layout: KeyLayout,
    canvas: (u32, u32),
    light: bool,
    title: String,
    subtitle: Option<String>,
    alert: bool,
    masked: bool,
    text: String,
    shift: bool,
    symbols: bool,
}

impl KeyShape {
    fn of(kb: &Keyboard, canvas: Canvas, light: bool) -> KeyShape {
        KeyShape {
            layout: kb.layout(),
            canvas: (canvas.w as u32, canvas.h as u32),
            light,
            title: kb.title().to_string(),
            subtitle: kb.subtitle().map(str::to_string),
            alert: kb.alert(),
            masked: kb.is_masked(),
            text: kb.text(),
            shift: kb.shift(),
            symbols: kb.symbols(),
        }
    }
}

#[derive(Default)]
struct KeyboardSync {
    pool: Vec<TexId>,
    keys: Option<KeyShape>,
}

fn swap_key_tex(compositor: &mut Compositor, slot: &mut KeyTex, face: &UndoFace) {
    compositor.update_texture(slot.0, face.w, face.h, &face.rgba);
    *slot = (slot.0, face.w, face.h);
}

fn sync_keyboard(app: &mut App, compositor: &mut Compositor, state: &mut KeyboardSync) {
    let Some(kb) = app.keyboard().cloned() else {
        if state.keys.take().is_some() {
            app.set_keyboard_tex(None);
            for id in &state.pool {
                compositor.update_texture(*id, 1, 1, &[0; 4]);
            }
        }
        return;
    };
    let canvas = app.canvas();
    let light = app.light();
    let now = KeyShape::of(&kb, canvas, light);
    let held = app.take_keyboard_tex();
    let (Some(was), Some(mut tex)) = (state.keys.as_ref(), held) else {
        return upload_keyboard(app, compositor, state, &kb, now);
    };
    if was.layout != now.layout
        || was.canvas != now.canvas
        || was.light != now.light
        || was.title != now.title
        || was.subtitle != now.subtitle
        || was.alert != now.alert
    {
        return upload_keyboard(app, compositor, state, &kb, now);
    }
    if was.text != now.text {
        let (face, stops) = keyboard_text_face(&kb);
        swap_key_tex(compositor, &mut tex.text, &face);
        tex.stops = stops;
    }
    if (was.shift, was.symbols) != (now.shift, now.symbols) {
        let faces = keyboard_cap_faces(&kb, canvas);
        for (row, faces) in tex.caps.iter_mut().zip(faces) {
            for (pair, faces) in row.iter_mut().zip(faces) {
                for (slot, face) in pair.iter_mut().zip(faces.iter()) {
                    swap_key_tex(compositor, slot, face);
                }
            }
        }
    }
    app.set_keyboard_tex(Some(tex));
    state.keys = Some(now);
}

fn upload_keyboard(
    app: &mut App,
    compositor: &mut Compositor,
    state: &mut KeyboardSync,
    kb: &Keyboard,
    shape: KeyShape,
) {
    let pool = &mut state.pool;
    let mut at = 0;
    let canvas = app.canvas();
    let light = app.light();
    let tex = keyboard_faces(kb, canvas, light).upload(|f| {
        let id = match pool.get(at) {
            Some(&id) => {
                compositor.update_texture(id, f.w, f.h, &f.rgba);
                id
            }
            None => {
                let id = compositor.create_texture(f.w, f.h, &f.rgba);
                pool.push(id);
                id
            }
        };
        at += 1;
        id
    });
    app.set_keyboard_tex(Some(tex));
    state.keys = Some(shape);
}

fn upload(compositor: &mut Compositor, slot: &mut Option<TexId>, face: slot_ui::UndoFace) -> TexId {
    upload_rgba(compositor, slot, face.w, face.h, &face.rgba)
}

fn upload_rgba(
    compositor: &mut Compositor,
    slot: &mut Option<TexId>,
    w: u32,
    h: u32,
    rgba: &[u8],
) -> TexId {
    match *slot {
        Some(id) => {
            compositor.update_texture(id, w, h, rgba);
            id
        }
        None => {
            let id = compositor.create_texture(w, h, rgba);
            *slot = Some(id);
            id
        }
    }
}

/// The rows whose labels differ, one for each wording, and for each row of `QuickRow::ALL` which
/// of them it shows.
fn quick_label_rows() -> (Vec<QuickRow>, Vec<usize>) {
    let mut unique: Vec<QuickRow> = Vec::new();
    let of = QuickRow::ALL
        .iter()
        .map(
            |r| match unique.iter().position(|u| u.label() == r.label()) {
                Some(i) => i,
                None => {
                    unique.push(*r);
                    unique.len() - 1
                }
            },
        )
        .collect();
    (unique, of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_input::{Action, Btn};
    use slot_store::Cart;
    use std::path::PathBuf;

    fn cart(platform: Console, stem: &str) -> Cart {
        Cart {
            platform,
            stem: stem.to_string(),
            rom: PathBuf::from(format!("Games/{}/{stem}.iso", platform.dir_name())),
            label: None,
            title: String::new(),
            code: String::new(),
            shell: None,
        }
    }

    #[test]
    fn duplicate_stem_on_ps1_does_not_suppress_psp_umd_spin_faces() {
        let mut app = App::new(vec![
            cart(Console::PlayStation, "Final Fantasy Tactics"),
            cart(Console::Psp, "Final Fantasy Tactics"),
        ]);
        let builder = FaceBuilder::spawn(std::path::PathBuf::new());
        let mut asked = None;
        let mut built = None;

        let ps1 = request_core_faces(&app, &builder, &mut asked, &mut built);
        assert_eq!(
            ps1,
            Some((Console::PlayStation, "Final Fantasy Tactics".into()))
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let ps1_faces = loop {
            if let Some(f) = builder.take() {
                break f;
            }
            assert!(Instant::now() < deadline, "timed out waiting for PS1 faces");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(ps1_faces.spin.is_none());
        built = ps1;

        // Switching to PSP with the identical stem must re-request the PSP cart and build UMD spin.
        app.apply(Action::GbaDown(Btn::R1));
        let psp = request_core_faces(&app, &builder, &mut asked, &mut built);
        assert_eq!(psp, Some((Console::Psp, "Final Fantasy Tactics".into())));
        assert_eq!(built, None);
        let deadline = Instant::now() + Duration::from_secs(5);
        let psp_faces = loop {
            if let Some(f) = builder.take() {
                break f;
            }
            assert!(Instant::now() < deadline, "timed out waiting for PSP faces");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(
            psp_faces.spin.is_some(),
            "PSP cart with same stem as PS1 cart did not produce UMD spin faces"
        );
    }
}
