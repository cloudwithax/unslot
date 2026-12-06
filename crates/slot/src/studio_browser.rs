//! Onboard Cart Studio Browser: entered from Settings (`QuickMenu` -> Cart Studio),
//! allowing system selection, Carousel / List / Grid browsing, and live search before
//! opening Cart Studio on a chosen cartridge.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use slot_input::Btn;
use slot_store::{Cart, Platform};
use slot_ui::{label_text, raw_render_of, CartFace};

pub const INLINE_KEYS: [&[&str]; 4] = [
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
    &["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    &["A", "S", "D", "F", "G", "H", "J", "K", "L", "-"],
    &["Z", "X", "C", "V", "B", "N", "M", "SPC", "DEL", "OK"],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Carousel,
    List,
    Grid,
}

impl ViewMode {
    pub const ALL: [ViewMode; 3] = [ViewMode::Carousel, ViewMode::List, ViewMode::Grid];

    pub fn next(self) -> Self {
        match self {
            ViewMode::Carousel => ViewMode::List,
            ViewMode::List => ViewMode::Grid,
            ViewMode::Grid => ViewMode::Carousel,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Carousel => "Carousel",
            ViewMode::List => "List",
            ViewMode::Grid => "Grid",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserStage {
    Systems,
    Games,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BrowserLegend {
    Back,
    ClearSearch,
    DoneSearch,
    TypeKey,
    Backspace,
    ClearInline,
    Open,
    Edit,
    View,
    Search,
    System,
}

impl BrowserLegend {
    pub fn key_label(self) -> (&'static str, &'static str) {
        match self {
            BrowserLegend::Back => ("B", "Back"),
            BrowserLegend::ClearSearch => ("B", "Clear"),
            BrowserLegend::DoneSearch => ("B", "Done"),
            BrowserLegend::TypeKey => ("A", "Type"),
            BrowserLegend::Backspace => ("Y", "Delete"),
            BrowserLegend::ClearInline => ("X", "Clear"),
            BrowserLegend::Open => ("A", "Open"),
            BrowserLegend::Edit => ("A", "Edit"),
            BrowserLegend::View => ("Y", "View"),
            BrowserLegend::Search => ("X", "Search"),
            BrowserLegend::System => ("L/R", "System"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserEffect {
    Close,
    Edit(Cart),
}

#[derive(Clone, Debug)]
pub struct SystemEntry {
    /// `None` means "All Systems".
    pub platform: Option<Platform>,
    pub name: String,
    pub count: usize,
    pub custom: usize,
    pub sample: Cart,
}

#[derive(Clone, Copy, Debug)]
pub struct BrowserMetrics {
    pub pad: f32,
    pub header_h: f32,
    pub footer_h: f32,
    pub body_top: f32,
    pub body_bottom: f32,
    pub body_h: f32,
    pub sys_rows: usize,
    pub list_rows: usize,
    pub grid_cols: usize,
    pub grid_rows: usize,
}

impl BrowserMetrics {
    pub fn for_canvas(w: f32, h: f32) -> Self {
        let pad = 24.0;
        let header_h = 56.0;
        let footer_h = 52.0;
        let body_top = header_h + 12.0;
        let body_bottom = (h - footer_h - 12.0).max(body_top + 120.0);
        let body_h = body_bottom - body_top;
        let sys_rows = ((body_h / 46.0).floor() as usize).max(4);
        let list_rows = ((body_h / 40.0).floor() as usize).max(4);
        let grid_cols = if w >= 900.0 { 5 } else { 4 };
        let grid_area_h = (body_h - 46.0).max(160.0);
        let grid_rows = if grid_area_h >= 420.0 { 3 } else { 2 };
        Self {
            pad,
            header_h,
            footer_h,
            body_top,
            body_bottom,
            body_h,
            sys_rows,
            list_rows,
            grid_cols,
            grid_rows,
        }
    }
}

pub struct StudioBrowser {
    pub stage: BrowserStage,
    pub systems: Vec<SystemEntry>,
    pub system_at: usize,
    pub sys_scroll: usize,
    pub all_carts: Vec<Cart>,
    pub games: Vec<Cart>,
    pub game_at: usize,
    pub view_mode: ViewMode,
    pub query: String,
    pub searching: bool,
    pub key_row: usize,
    pub key_col: usize,
    pub carousel_scroll: f32,
    carousel_vel: f32,
    pub list_scroll: usize,
    pub grid_scroll: usize,
}

impl StudioBrowser {
    pub fn new(mut carts: Vec<Cart>, initial_platform: Option<Platform>) -> Self {
        carts.retain(|c| !matches!(c.platform, Platform::Apps | Platform::Ports));
        let systems = build_systems(&carts);
        let system_at = initial_platform
            .and_then(|p| systems.iter().position(|s| s.platform == Some(p)))
            .unwrap_or(0);
        let mut b = StudioBrowser {
            stage: BrowserStage::Systems,
            systems,
            system_at,
            sys_scroll: 0,
            all_carts: carts,
            games: Vec::new(),
            game_at: 0,
            view_mode: ViewMode::Carousel,
            query: String::new(),
            searching: false,
            key_row: 1,
            key_col: 0,
            carousel_scroll: 0.0,
            carousel_vel: 0.0,
            list_scroll: 0,
            grid_scroll: 0,
        };
        b.rebuild_games(None);
        b
    }

    pub fn current_system(&self) -> Option<&SystemEntry> {
        self.systems.get(self.system_at)
    }

    pub fn selected_game(&self) -> Option<&Cart> {
        self.games.get(self.game_at)
    }

    pub fn set_query(&mut self, query: &str) {
        let trimmed = query.trim().to_string();
        let from_systems = self.stage == BrowserStage::Systems;
        self.query = trimmed;
        if from_systems && !self.query.is_empty() {
            // Searching from the system menu searches across All Systems.
            self.system_at = 0;
            self.stage = BrowserStage::Games;
        }
        self.rebuild_games(None);
    }

    /// Refreshes a cart after Cart Studio saves changes to its shell/label/render.
    pub fn update_cart(&mut self, updated: &Cart) {
        let key = (updated.platform, updated.stem.clone());
        for c in &mut self.all_carts {
            if c.platform == key.0 && c.stem == key.1 {
                *c = updated.clone();
            }
        }
        for c in &mut self.games {
            if c.platform == key.0 && c.stem == key.1 {
                *c = updated.clone();
            }
        }
        let prev_platform = self.current_system().and_then(|s| s.platform);
        self.systems = build_systems(&self.all_carts);
        self.system_at = prev_platform
            .and_then(|p| self.systems.iter().position(|s| s.platform == Some(p)))
            .unwrap_or(0)
            .min(self.systems.len().saturating_sub(1));
    }

    fn rebuild_games(&mut self, keep_key: Option<(Platform, String)>) {
        let filter_platform = self.current_system().and_then(|s| s.platform);
        let pool: Vec<Cart> = self
            .all_carts
            .iter()
            .filter(|c| filter_platform.is_none_or(|p| c.platform == p))
            .cloned()
            .collect();

        self.games = if self.query.is_empty() {
            pool
        } else {
            let names: Vec<String> = pool.iter().map(label_text).collect();
            crate::search::matches(names.iter().map(String::as_str), &self.query)
                .into_iter()
                .map(|i| pool[i].clone())
                .collect()
        };

        self.game_at = keep_key
            .and_then(|(p, stem)| {
                self.games
                    .iter()
                    .position(|c| c.platform == p && c.stem == stem)
            })
            .unwrap_or(0)
            .min(self.games.len().saturating_sub(1));
        self.carousel_scroll = self.game_at as f32;
        self.carousel_vel = 0.0;
        self.list_scroll = 0;
        self.grid_scroll = 0;
    }

    pub fn press(&mut self, btn: Btn, m: BrowserMetrics) -> Option<BrowserEffect> {
        if self.searching {
            self.press_search(btn, m);
            return None;
        }
        match self.stage {
            BrowserStage::Systems => self.press_systems(btn, m),
            BrowserStage::Games => self.press_games(btn, m),
        }
    }

    fn open_inline_search(&mut self, m: BrowserMetrics) {
        if self.stage == BrowserStage::Systems {
            // Searching from the system picker searches across All Systems inline.
            self.system_at = 0;
            self.stage = BrowserStage::Games;
            self.rebuild_games(None);
        }
        self.searching = true;
        self.keep_visible(m);
    }

    fn press_search(&mut self, btn: Btn, m: BrowserMetrics) {
        let rows = INLINE_KEYS.len();
        let cols = INLINE_KEYS[self.key_row].len();
        match btn {
            Btn::B | Btn::Start => {
                self.searching = false;
                self.keep_visible(m);
            }
            Btn::Up => {
                self.key_row = (self.key_row + rows - 1) % rows;
                self.key_col = self.key_col.min(INLINE_KEYS[self.key_row].len() - 1);
            }
            Btn::Down => {
                self.key_row = (self.key_row + 1) % rows;
                self.key_col = self.key_col.min(INLINE_KEYS[self.key_row].len() - 1);
            }
            Btn::Left => self.key_col = (self.key_col + cols - 1) % cols,
            Btn::Right => self.key_col = (self.key_col + 1) % cols,
            Btn::Y => {
                if self.query.pop().is_some() {
                    self.rebuild_games(None);
                    self.keep_visible(m);
                }
            }
            Btn::X => {
                if !self.query.is_empty() {
                    self.query.clear();
                    self.rebuild_games(None);
                    self.keep_visible(m);
                }
            }
            Btn::L1 if self.systems.len() > 1 => {
                let s = self.systems.len();
                self.system_at = (self.system_at + s - 1) % s;
                self.rebuild_games(None);
                self.keep_visible(m);
            }
            Btn::R1 if self.systems.len() > 1 => {
                let s = self.systems.len();
                self.system_at = (self.system_at + 1) % s;
                self.rebuild_games(None);
                self.keep_visible(m);
            }
            Btn::A => {
                let key = INLINE_KEYS[self.key_row][self.key_col];
                match key {
                    "OK" => {
                        self.searching = false;
                        self.keep_visible(m);
                    }
                    "DEL" => {
                        if self.query.pop().is_some() {
                            self.rebuild_games(None);
                            self.keep_visible(m);
                        }
                    }
                    "SPC" => {
                        if self.query.len() < 32
                            && !self.query.ends_with(' ')
                            && !self.query.is_empty()
                        {
                            self.query.push(' ');
                            self.rebuild_games(None);
                            self.keep_visible(m);
                        }
                    }
                    ch => {
                        if self.query.len() < 32 {
                            self.query.push_str(&ch.to_ascii_lowercase());
                            self.rebuild_games(None);
                            self.keep_visible(m);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn press_systems(&mut self, btn: Btn, m: BrowserMetrics) -> Option<BrowserEffect> {
        let n = self.systems.len();
        match btn {
            Btn::B => return Some(BrowserEffect::Close),
            Btn::X => self.open_inline_search(m),
            Btn::A if n > 0 => {
                self.query.clear();
                self.stage = BrowserStage::Games;
                self.rebuild_games(None);
                self.keep_visible(m);
            }
            Btn::Up if n > 0 => {
                self.system_at = (self.system_at + n - 1) % n;
                self.keep_sys_visible(m.sys_rows);
            }
            Btn::Down if n > 0 => {
                self.system_at = (self.system_at + 1) % n;
                self.keep_sys_visible(m.sys_rows);
            }
            Btn::L1 if n > 0 => {
                self.system_at = self.system_at.saturating_sub(m.sys_rows);
                self.keep_sys_visible(m.sys_rows);
            }
            Btn::R1 if n > 0 => {
                self.system_at = (self.system_at + m.sys_rows).min(n - 1);
                self.keep_sys_visible(m.sys_rows);
            }
            _ => {}
        }
        None
    }

    fn press_games(&mut self, btn: Btn, m: BrowserMetrics) -> Option<BrowserEffect> {
        let n = self.games.len();
        match btn {
            Btn::B => {
                if !self.query.is_empty() {
                    let keep = self.selected_game().map(|c| (c.platform, c.stem.clone()));
                    self.query.clear();
                    self.rebuild_games(keep);
                    self.keep_visible(m);
                } else {
                    self.stage = BrowserStage::Systems;
                    self.keep_sys_visible(m.sys_rows);
                }
            }
            Btn::X => self.open_inline_search(m),
            Btn::Y => {
                self.view_mode = self.view_mode.next();
                self.carousel_scroll = self.game_at as f32;
                self.carousel_vel = 0.0;
                self.keep_visible(m);
            }
            Btn::L1 if self.systems.len() > 1 => {
                let s = self.systems.len();
                self.system_at = (self.system_at + s - 1) % s;
                self.rebuild_games(None);
                self.keep_visible(m);
            }
            Btn::R1 if self.systems.len() > 1 => {
                let s = self.systems.len();
                self.system_at = (self.system_at + 1) % s;
                self.rebuild_games(None);
                self.keep_visible(m);
            }
            Btn::A if n > 0 => {
                return Some(BrowserEffect::Edit(self.games[self.game_at].clone()));
            }
            _ if n > 0 => match self.view_mode {
                ViewMode::Carousel => self.nav_carousel(btn),
                ViewMode::List => {
                    self.nav_list(btn, m.list_rows);
                    self.keep_visible(m);
                }
                ViewMode::Grid => {
                    self.nav_grid(btn, m.grid_cols);
                    self.keep_visible(m);
                }
            },
            _ => {}
        }
        None
    }

    fn nav_carousel(&mut self, btn: Btn) {
        let n = self.games.len();
        if n < 2 {
            return;
        }
        match btn {
            Btn::Left => {
                if self.game_at == 0 {
                    self.game_at = n - 1;
                    self.carousel_scroll += n as f32;
                } else {
                    self.game_at -= 1;
                }
            }
            Btn::Right => {
                if self.game_at + 1 == n {
                    self.game_at = 0;
                    self.carousel_scroll -= n as f32;
                } else {
                    self.game_at += 1;
                }
            }
            Btn::Up => self.jump_letter(-1),
            Btn::Down => self.jump_letter(1),
            _ => {}
        }
    }

    fn jump_letter(&mut self, dir: i32) {
        let n = self.games.len();
        if n < 2 {
            return;
        }
        let here = slot_store::initial(&self.games[self.game_at].stem);
        let mut at = self.game_at;
        for _ in 0..n {
            at = (at as i32 + dir).rem_euclid(n as i32) as usize;
            if slot_store::initial(&self.games[at].stem) != here {
                self.game_at = at;
                self.carousel_scroll = at as f32;
                self.carousel_vel = 0.0;
                return;
            }
        }
    }

    fn nav_list(&mut self, btn: Btn, rows: usize) {
        let n = self.games.len();
        match btn {
            Btn::Up => self.game_at = (self.game_at + n - 1) % n,
            Btn::Down => self.game_at = (self.game_at + 1) % n,
            Btn::Left => self.game_at = self.game_at.saturating_sub(rows),
            Btn::Right => self.game_at = (self.game_at + rows).min(n - 1),
            _ => {}
        }
    }

    fn nav_grid(&mut self, btn: Btn, cols: usize) {
        let n = self.games.len();
        match btn {
            Btn::Left => self.game_at = (self.game_at + n - 1) % n,
            Btn::Right => self.game_at = (self.game_at + 1) % n,
            Btn::Up => {
                if self.game_at >= cols {
                    self.game_at -= cols;
                } else {
                    let col = self.game_at % cols;
                    let last_row = (n - 1) / cols;
                    self.game_at = (last_row * cols + col).min(n - 1);
                }
            }
            Btn::Down => {
                if self.game_at + cols < n {
                    self.game_at += cols;
                } else {
                    self.game_at = (self.game_at % cols).min(n - 1);
                }
            }
            _ => {}
        }
    }

    fn keep_sys_visible(&mut self, rows: usize) {
        let rows = rows.max(1);
        if self.system_at < self.sys_scroll {
            self.sys_scroll = self.system_at;
        } else if self.system_at >= self.sys_scroll + rows {
            self.sys_scroll = self.system_at + 1 - rows;
        }
    }

    pub fn keep_visible(&mut self, m: BrowserMetrics) {
        self.keep_sys_visible(m.sys_rows);
        let list_rows = m.list_rows.max(1);
        if self.game_at < self.list_scroll {
            self.list_scroll = self.game_at;
        } else if self.game_at >= self.list_scroll + list_rows {
            self.list_scroll = self.game_at + 1 - list_rows;
        }

        let cols = m.grid_cols.max(1);
        let grid_rows = m.grid_rows.max(1);
        let cur_row = self.game_at / cols;
        if cur_row < self.grid_scroll {
            self.grid_scroll = cur_row;
        } else if cur_row >= self.grid_scroll + grid_rows {
            self.grid_scroll = cur_row + 1 - grid_rows;
        }
    }

    pub fn update(&mut self, dt: f32) {
        if self.stage != BrowserStage::Games || self.view_mode != ViewMode::Carousel {
            return;
        }
        let target = self.game_at as f32;
        let omega = 18.0;
        let accel =
            -2.0 * omega * self.carousel_vel - omega * omega * (self.carousel_scroll - target);
        self.carousel_vel += accel * dt;
        self.carousel_scroll += self.carousel_vel * dt;
        if (self.carousel_scroll - target).abs() < 0.002 && self.carousel_vel.abs() < 0.01 {
            self.carousel_scroll = target;
            self.carousel_vel = 0.0;
        }
    }

    pub fn legends(&self) -> Vec<BrowserLegend> {
        if self.searching {
            return vec![
                BrowserLegend::DoneSearch,
                BrowserLegend::Backspace,
                BrowserLegend::ClearInline,
                BrowserLegend::TypeKey,
            ];
        }
        match self.stage {
            BrowserStage::Systems => {
                vec![
                    BrowserLegend::Back,
                    BrowserLegend::Search,
                    BrowserLegend::Open,
                ]
            }
            BrowserStage::Games => {
                let mut out = vec![if self.query.is_empty() {
                    BrowserLegend::Back
                } else {
                    BrowserLegend::ClearSearch
                }];
                if self.systems.len() > 1 {
                    out.push(BrowserLegend::System);
                }
                out.push(BrowserLegend::View);
                out.push(BrowserLegend::Search);
                if !self.games.is_empty() {
                    out.push(BrowserLegend::Edit);
                }
                out
            }
        }
    }

    /// Carts whose faces are currently visible (plus immediate neighbors) and should be loaded
    /// into the browser face texture cache.
    pub fn wanted_carts(&self, m: BrowserMetrics) -> Vec<Cart> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut push = |c: &Cart| {
            let k = (c.platform, c.stem.clone());
            if seen.insert(k) {
                out.push(c.clone());
            }
        };
        match self.stage {
            BrowserStage::Systems => {
                let n = self.systems.len();
                if n > 0 {
                    push(&self.systems[self.system_at].sample);
                    if n > 1 {
                        push(&self.systems[(self.system_at + 1) % n].sample);
                        push(&self.systems[(self.system_at + n - 1) % n].sample);
                    }
                }
            }
            BrowserStage::Games => {
                let n = self.games.len();
                if n == 0 {
                    return out;
                }
                match self.view_mode {
                    ViewMode::Carousel => {
                        for off in [0i32, -1, 1, -2, 2] {
                            let idx = (self.game_at as i32 + off).rem_euclid(n as i32) as usize;
                            push(&self.games[idx]);
                        }
                    }
                    ViewMode::List => {
                        push(&self.games[self.game_at]);
                        if n > 1 {
                            push(&self.games[(self.game_at + 1) % n]);
                            push(&self.games[(self.game_at + n - 1) % n]);
                        }
                    }
                    ViewMode::Grid => {
                        let start = self.grid_scroll * m.grid_cols;
                        let count = (m.grid_rows + 1) * m.grid_cols;
                        for c in self.games.iter().skip(start).take(count) {
                            push(c);
                        }
                    }
                }
            }
        }
        out
    }
}

pub fn cart_style_tag(cart: &Cart) -> &'static str {
    if cart.shell.is_some() {
        "Custom Cart"
    } else if raw_render_of(cart).is_some() {
        "ScreenScraper"
    } else {
        "Default Shell"
    }
}

pub fn ellipsize(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        let trimmed: String = head.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", trimmed.trim_end())
    } else {
        head
    }
}

fn build_systems(carts: &[Cart]) -> Vec<SystemEntry> {
    let mut out = Vec::new();
    let mut per_platform: Vec<(Platform, Vec<&Cart>)> = Vec::new();
    for p in Platform::ALL {
        if matches!(p, Platform::Apps | Platform::Ports) {
            continue;
        }
        let group: Vec<&Cart> = carts.iter().filter(|c| c.platform == p).collect();
        if !group.is_empty() {
            per_platform.push((p, group));
        }
    }
    if per_platform.len() > 1 {
        let custom = carts.iter().filter(|c| c.shell.is_some()).count();
        out.push(SystemEntry {
            platform: None,
            name: "All Systems".into(),
            count: carts.len(),
            custom,
            sample: carts[0].clone(),
        });
    }
    for (p, group) in per_platform {
        let custom = group.iter().filter(|c| c.shell.is_some()).count();
        let sample = group
            .iter()
            .find(|c| c.shell.is_some() || c.label.is_some())
            .copied()
            .unwrap_or(group[0])
            .clone();
        out.push(SystemEntry {
            platform: Some(p),
            name: p.name().into(),
            count: group.len(),
            custom,
            sample,
        });
    }
    out
}

/// Off-thread cart face loader for the Cart Studio Browser so Carousel/List/Grid
/// stay smooth without blocking the render thread on SD card PNG reads.
pub struct BrowserFaceWorker {
    tx: Sender<Vec<Cart>>,
    rx: Receiver<((Platform, String), CartFace)>,
    pending: HashSet<(Platform, String)>,
}

impl BrowserFaceWorker {
    pub fn spawn(root: Option<PathBuf>) -> Self {
        let (tx, inbox) = mpsc::channel::<Vec<Cart>>();
        let (outbox, rx) = mpsc::channel::<((Platform, String), CartFace)>();
        let _ = thread::Builder::new()
            .name("slot-studio-browse".into())
            .spawn(move || {
                while let Ok(mut batch) = inbox.recv() {
                    while let Ok(newer) = inbox.try_recv() {
                        batch = newer;
                    }
                    for cart in batch {
                        let face = match root.as_deref() {
                            Some(r) => crate::label_cache::face(r, &cart),
                            None => slot_ui::cart_face(&cart),
                        };
                        let key = (cart.platform, cart.stem.clone());
                        if outbox.send((key, face)).is_err() {
                            return;
                        }
                    }
                }
            });
        Self {
            tx,
            rx,
            pending: HashSet::new(),
        }
    }

    pub fn request(
        &mut self,
        carts: Vec<Cart>,
        have: &HashMap<(Platform, String), (slot_gfx::TexId, u32, u32, u64)>,
    ) {
        let missing: Vec<Cart> = carts
            .into_iter()
            .filter(|c| {
                let k = (c.platform, c.stem.clone());
                !have.contains_key(&k) && self.pending.insert(k)
            })
            .collect();
        if !missing.is_empty() {
            let _ = self.tx.send(missing);
        }
    }

    pub fn poll(&mut self) -> Vec<((Platform, String), CartFace)> {
        let mut out = Vec::new();
        while let Ok((k, face)) = self.rx.try_recv() {
            self.pending.remove(&k);
            out.push((k, face));
        }
        out
    }

    pub fn invalidate(&mut self, key: &(Platform, String)) {
        self.pending.remove(key);
    }
}

#[derive(Clone, Debug)]
pub enum BrowserItem {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
    },
    Cart {
        key: (Platform, String),
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        alpha: f32,
        turn: f32,
    },
    Text {
        text: String,
        style: crate::studio_view::Style,
        align: crate::studio_view::Align,
        x: f32,
        y: f32,
        alpha: f32,
    },
}

#[derive(Clone, Debug)]
pub struct BrowserView {
    pub items: Vec<BrowserItem>,
}

fn btext(
    text: impl Into<String>,
    style: crate::studio_view::Style,
    align: crate::studio_view::Align,
    x: f32,
    y: f32,
    alpha: f32,
) -> BrowserItem {
    BrowserItem::Text {
        text: text.into(),
        style,
        align,
        x,
        y,
        alpha,
    }
}

fn border_rect(
    items: &mut Vec<BrowserItem>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    b: f32,
    color: [f32; 4],
) {
    for (rx, ry, rw, rh) in [
        (x, y, w, b),
        (x, y + h - b, w, b),
        (x, y + b, b, h - 2.0 * b),
        (x + w - b, y + b, b, h - 2.0 * b),
    ] {
        items.push(BrowserItem::Rect {
            x: rx,
            y: ry,
            w: rw,
            h: rh,
            color,
        });
    }
}

/// Pure view-model for Cart Studio Browser across all screen sizes.
pub fn browser_view(canvas_w: f32, canvas_h: f32, b: &StudioBrowser) -> BrowserView {
    use crate::studio_view::{Align, Style, CART_TILT};
    let m = BrowserMetrics::for_canvas(canvas_w, canvas_h);
    let mut items = Vec::new();
    let accent = [0.42, 0.92, 0.72, 0.95];

    // Header bar
    items.push(BrowserItem::Rect {
        x: 0.0,
        y: 0.0,
        w: canvas_w,
        h: m.header_h,
        color: [0.05, 0.13, 0.10, 0.55],
    });
    items.push(BrowserItem::Rect {
        x: 0.0,
        y: m.header_h,
        w: canvas_w,
        h: 1.0,
        color: [0.76, 0.91, 0.85, 0.18],
    });

    // Footer bar
    let footer_y = canvas_h - m.footer_h;
    items.push(BrowserItem::Rect {
        x: 0.0,
        y: footer_y,
        w: canvas_w,
        h: m.footer_h,
        color: [0.05, 0.13, 0.10, 0.55],
    });
    items.push(BrowserItem::Rect {
        x: 0.0,
        y: footer_y,
        w: canvas_w,
        h: 1.0,
        color: [0.76, 0.91, 0.85, 0.18],
    });

    match b.stage {
        BrowserStage::Systems => {
            items.push(btext(
                "Cart Studio",
                Style::Heading,
                Align::Left,
                m.pad,
                13.0,
                0.96,
            ));
            let sys_count = b.systems.iter().filter(|s| s.platform.is_some()).count();
            let summary = format!("{} systems · {} games", sys_count, b.all_carts.len());
            items.push(btext(
                summary,
                Style::Detail,
                Align::Right,
                canvas_w - m.pad,
                18.0,
                0.70,
            ));

            let list_w = ((canvas_w - m.pad * 3.0) * 0.54).floor();
            let preview_x = m.pad * 2.0 + list_w;
            let preview_w = canvas_w - preview_x - m.pad;

            let row_h = 46.0;
            let max_chars = ((list_w - 116.0) / 14.0).floor().max(10.0) as usize;
            for (slot, entry) in b
                .systems
                .iter()
                .skip(b.sys_scroll)
                .take(m.sys_rows)
                .enumerate()
            {
                let idx = b.sys_scroll + slot;
                let selected = idx == b.system_at;
                let y = m.body_top + slot as f32 * row_h;
                if selected {
                    items.push(BrowserItem::Rect {
                        x: m.pad,
                        y,
                        w: list_w,
                        h: row_h - 4.0,
                        color: [1.0, 1.0, 1.0, 0.14],
                    });
                    items.push(BrowserItem::Rect {
                        x: m.pad,
                        y,
                        w: 4.0,
                        h: row_h - 4.0,
                        color: accent,
                    });
                }
                items.push(btext(
                    ellipsize(&entry.name, max_chars),
                    Style::Heading,
                    Align::Left,
                    m.pad + 14.0,
                    y + 7.0,
                    if selected { 1.0 } else { 0.55 },
                ));
                let badge = format!("{}", entry.count);
                let count_right = if entry.custom > 0 {
                    items.push(BrowserItem::Rect {
                        x: m.pad + list_w - 14.0,
                        y: y + (row_h - 4.0) / 2.0 - 3.0,
                        w: 6.0,
                        h: 6.0,
                        color: accent,
                    });
                    m.pad + list_w - 22.0
                } else {
                    m.pad + list_w - 10.0
                };
                items.push(btext(
                    badge,
                    Style::Detail,
                    Align::Right,
                    count_right,
                    y + 12.0,
                    if selected { 0.90 } else { 0.45 },
                ));
            }

            if b.systems.len() > m.sys_rows {
                let track_h = m.sys_rows as f32 * row_h - 4.0;
                let thumb_h = (track_h * (m.sys_rows as f32 / b.systems.len() as f32)).max(24.0);
                let frac = b.sys_scroll as f32 / (b.systems.len() - m.sys_rows).max(1) as f32;
                let track_x = m.pad + list_w + 6.0;
                items.push(BrowserItem::Rect {
                    x: track_x,
                    y: m.body_top,
                    w: 3.0,
                    h: track_h,
                    color: [1.0, 1.0, 1.0, 0.12],
                });
                items.push(BrowserItem::Rect {
                    x: track_x,
                    y: m.body_top + frac * (track_h - thumb_h),
                    w: 3.0,
                    h: thumb_h,
                    color: [1.0, 1.0, 1.0, 0.55],
                });
            }

            // Right preview pane: sample cart from highlighted system
            if let Some(sys) = b.current_system() {
                let box_w = (preview_w * 0.84).min(310.0);
                let box_h = (m.body_h * 0.62).min(290.0);
                let cx = preview_x + preview_w / 2.0;
                let cy = m.body_top + m.body_h * 0.43;
                items.push(BrowserItem::Cart {
                    key: (sys.sample.platform, sys.sample.stem.clone()),
                    x: cx - box_w / 2.0,
                    y: cy - box_h / 2.0,
                    w: box_w,
                    h: box_h,
                    alpha: 1.0,
                    turn: CART_TILT.to_radians(),
                });
                items.push(btext(
                    ellipsize(&sys.name, 22),
                    Style::Heading,
                    Align::Center,
                    cx,
                    (cy + box_h / 2.0 + 18.0).min(m.body_bottom - 48.0),
                    0.95,
                ));
                let sub = if sys.custom > 0 {
                    format!("{} games · {} custom", sys.count, sys.custom)
                } else if sys.count == 1 {
                    "1 game".into()
                } else {
                    format!("{} games", sys.count)
                };
                items.push(btext(
                    sub,
                    Style::Detail,
                    Align::Center,
                    cx,
                    (cy + box_h / 2.0 + 48.0).min(m.body_bottom - 22.0),
                    0.68,
                ));
            }
        }
        BrowserStage::Games => {
            let sys_name = b.current_system().map_or("Games", |s| s.name.as_str());
            let show_field = b.searching || !b.query.is_empty();
            // View mode selector pills on the top right: [Carousel] [List] [Grid]
            let pill_specs = [
                (ViewMode::Carousel, "Carousel", 84.0f32),
                (ViewMode::List, "List", 52.0f32),
                (ViewMode::Grid, "Grid", 54.0f32),
            ];
            let gap = 6.0;
            let total_pills: f32 = pill_specs.iter().map(|(_, _, w)| *w).sum::<f32>() + gap * 2.0;

            if show_field {
                let title_max = if canvas_w >= 900.0 { 16 } else { 11 };
                items.push(btext(
                    ellipsize(sys_name, title_max),
                    Style::Heading,
                    Align::Left,
                    m.pad,
                    13.0,
                    0.96,
                ));
                // Flat inline search field in the header.
                let field_x = (m.pad + if canvas_w >= 900.0 { 190.0 } else { 140.0 }).round();
                let field_right = canvas_w - m.pad - total_pills - 12.0;
                let field_w = (field_right - field_x).max(150.0);
                items.push(BrowserItem::Rect {
                    x: field_x,
                    y: 12.0,
                    w: field_w,
                    h: 30.0,
                    color: [0.0, 0.0, 0.0, 0.28],
                });
                border_rect(
                    &mut items,
                    field_x,
                    12.0,
                    field_w,
                    30.0,
                    1.0,
                    if b.searching {
                        accent
                    } else {
                        [1.0, 1.0, 1.0, 0.18]
                    },
                );
                let q_text = if b.searching {
                    format!("{}_", b.query)
                } else {
                    b.query.clone()
                };
                let max_q = ((field_w - 24.0) / 9.5).floor().max(8.0) as usize;
                items.push(btext(
                    if b.query.is_empty() && b.searching {
                        "Type to filter...".into()
                    } else {
                        ellipsize(&q_text, max_q)
                    },
                    Style::Detail,
                    Align::Left,
                    field_x + 12.0,
                    17.0,
                    if b.query.is_empty() && b.searching {
                        0.48
                    } else {
                        0.98
                    },
                ));
            } else {
                let title_max = if canvas_w >= 860.0 { 32 } else { 20 };
                items.push(btext(
                    ellipsize(sys_name, title_max),
                    Style::Heading,
                    Align::Left,
                    m.pad,
                    13.0,
                    0.96,
                ));
            }

            let mut px = canvas_w - m.pad - total_pills;
            for (mode, label, pw) in pill_specs {
                let active = b.view_mode == mode;
                items.push(BrowserItem::Rect {
                    x: px,
                    y: 13.0,
                    w: pw,
                    h: 28.0,
                    color: if active {
                        [1.0, 1.0, 1.0, 0.20]
                    } else {
                        [1.0, 1.0, 1.0, 0.06]
                    },
                });
                if active {
                    border_rect(&mut items, px, 13.0, pw, 28.0, 1.0, accent);
                }
                items.push(btext(
                    label,
                    Style::Detail,
                    Align::Center,
                    px + pw / 2.0,
                    17.0,
                    if active { 1.0 } else { 0.45 },
                ));
                px += pw + gap;
            }

            if b.games.is_empty() {
                let cy = m.body_top + m.body_h * 0.42;
                items.push(btext(
                    "No matching games",
                    Style::Heading,
                    Align::Center,
                    canvas_w / 2.0,
                    cy,
                    0.9,
                ));
                items.push(btext(
                    "Press X to search again or B to clear",
                    Style::Detail,
                    Align::Center,
                    canvas_w / 2.0,
                    cy + 34.0,
                    0.62,
                ));
            } else {
                match b.view_mode {
                    ViewMode::Carousel => {
                        let n = b.games.len();
                        let max_w = (canvas_w * 0.44).clamp(240.0, 360.0);
                        let max_h = (m.body_h * 0.66).clamp(200.0, 330.0);
                        let cy = m.body_top + m.body_h * 0.43;
                        let step_x = (max_w * 0.88).max(230.0);
                        let slots: &[i32] = match n {
                            1 => &[0],
                            2 => &[-1, 0, 1],
                            _ => &[-2, 2, -1, 1, 0],
                        };
                        for &off in slots {
                            let idx = (b.game_at as i32 + off).rem_euclid(n as i32) as usize;
                            let rel = (b.game_at as f32 + off as f32) - b.carousel_scroll;
                            let dist = rel.abs();
                            let scale = (1.0 - 0.26 * dist.min(1.0) - 0.10 * (dist - 1.0).max(0.0))
                                .max(0.55);
                            let alpha = if dist < 0.5 {
                                1.0
                            } else if dist < 1.5 {
                                0.82
                            } else {
                                0.48
                            };
                            let w = max_w * scale;
                            let h = max_h * scale;
                            let cx = canvas_w / 2.0 + rel * step_x;
                            if cx + w / 2.0 < 0.0 || cx - w / 2.0 > canvas_w {
                                continue;
                            }
                            let c = &b.games[idx];
                            items.push(BrowserItem::Cart {
                                key: (c.platform, c.stem.clone()),
                                x: cx - w / 2.0,
                                y: cy - h / 2.0,
                                w,
                                h,
                                alpha,
                                turn: 0.0,
                            });
                        }
                        if let Some(cur) = b.selected_game() {
                            let title_y = (cy + max_h / 2.0 + 18.0).min(m.body_bottom - 52.0);
                            items.push(btext(
                                ellipsize(&label_text(cur), 42),
                                Style::Heading,
                                Align::Center,
                                canvas_w / 2.0,
                                title_y,
                                0.98,
                            ));
                            let meta = format!(
                                "{} · {} · {} / {}",
                                cur.platform.short_name(),
                                cart_style_tag(cur),
                                b.game_at + 1,
                                n
                            );
                            items.push(btext(
                                meta,
                                Style::Detail,
                                Align::Center,
                                canvas_w / 2.0,
                                title_y + 30.0,
                                0.68,
                            ));
                        }
                    }
                    ViewMode::List => {
                        let left_w = ((canvas_w - m.pad * 3.0) * 0.42).floor();
                        let list_x = m.pad * 2.0 + left_w;
                        let list_w = canvas_w - list_x - m.pad - 8.0;

                        // Left tilted preview
                        if let Some(cur) = b.selected_game() {
                            let cx = m.pad + left_w / 2.0;
                            let cy = m.body_top + m.body_h * 0.44;
                            let bw = (left_w * 0.86).min(300.0);
                            let bh = (m.body_h * 0.60).min(280.0);
                            items.push(BrowserItem::Cart {
                                key: (cur.platform, cur.stem.clone()),
                                x: cx - bw / 2.0,
                                y: cy - bh / 2.0,
                                w: bw,
                                h: bh,
                                alpha: 1.0,
                                turn: CART_TILT.to_radians(),
                            });
                            let sub =
                                format!("{} · {}", cur.platform.short_name(), cart_style_tag(cur));
                            items.push(btext(
                                sub,
                                Style::Detail,
                                Align::Center,
                                cx,
                                (cy + bh / 2.0 + 18.0).min(m.body_bottom - 24.0),
                                0.78,
                            ));
                        }

                        // Right scrollable game list
                        let row_h = 40.0;
                        let max_chars = ((list_w - 38.0) / 9.0).floor().max(12.0) as usize;
                        for (slot, c) in b
                            .games
                            .iter()
                            .skip(b.list_scroll)
                            .take(m.list_rows)
                            .enumerate()
                        {
                            let idx = b.list_scroll + slot;
                            let selected = idx == b.game_at;
                            let y = m.body_top + slot as f32 * row_h;
                            if selected {
                                items.push(BrowserItem::Rect {
                                    x: list_x,
                                    y,
                                    w: list_w,
                                    h: row_h - 4.0,
                                    color: [1.0, 1.0, 1.0, 0.14],
                                });
                                items.push(BrowserItem::Rect {
                                    x: list_x,
                                    y,
                                    w: 4.0,
                                    h: row_h - 4.0,
                                    color: accent,
                                });
                            }
                            items.push(btext(
                                ellipsize(&label_text(c), max_chars),
                                if selected {
                                    Style::Heading
                                } else {
                                    Style::Detail
                                },
                                Align::Left,
                                list_x + 12.0,
                                if selected { y + 4.0 } else { y + 9.0 },
                                if selected { 1.0 } else { 0.70 },
                            ));
                            if c.shell.is_some() {
                                items.push(BrowserItem::Rect {
                                    x: list_x + list_w - 14.0,
                                    y: y + (row_h - 4.0) / 2.0 - 3.0,
                                    w: 6.0,
                                    h: 6.0,
                                    color: accent,
                                });
                            }
                        }

                        if b.games.len() > m.list_rows {
                            let track_h = m.list_rows as f32 * row_h - 4.0;
                            let thumb_h =
                                (track_h * (m.list_rows as f32 / b.games.len() as f32)).max(24.0);
                            let frac =
                                b.list_scroll as f32 / (b.games.len() - m.list_rows).max(1) as f32;
                            let track_x = list_x + list_w + 5.0;
                            items.push(BrowserItem::Rect {
                                x: track_x,
                                y: m.body_top,
                                w: 3.0,
                                h: track_h,
                                color: [1.0, 1.0, 1.0, 0.12],
                            });
                            items.push(BrowserItem::Rect {
                                x: track_x,
                                y: m.body_top + frac * (track_h - thumb_h),
                                w: 3.0,
                                h: thumb_h,
                                color: [1.0, 1.0, 1.0, 0.55],
                            });
                        }
                    }
                    ViewMode::Grid => {
                        let gap = 12.0;
                        let info_h = 40.0;
                        let grid_w = canvas_w - m.pad * 2.0 - 8.0;
                        let grid_h = (m.body_h - info_h - 6.0).max(140.0);
                        let cell_w = ((grid_w - gap * (m.grid_cols - 1) as f32)
                            / m.grid_cols as f32)
                            .floor();
                        let cell_h = ((grid_h - gap * (m.grid_rows - 1) as f32)
                            / m.grid_rows as f32)
                            .floor();

                        let start = b.grid_scroll * m.grid_cols;
                        let visible = m.grid_rows * m.grid_cols;
                        for (slot, c) in b.games.iter().skip(start).take(visible).enumerate() {
                            let idx = start + slot;
                            let col = slot % m.grid_cols;
                            let row = slot / m.grid_cols;
                            let x = m.pad + col as f32 * (cell_w + gap);
                            let y = m.body_top + row as f32 * (cell_h + gap);
                            let selected = idx == b.game_at;
                            items.push(BrowserItem::Rect {
                                x,
                                y,
                                w: cell_w,
                                h: cell_h,
                                color: if selected {
                                    [1.0, 1.0, 1.0, 0.14]
                                } else {
                                    [0.05, 0.14, 0.11, 0.45]
                                },
                            });
                            let inset = 10.0;
                            items.push(BrowserItem::Cart {
                                key: (c.platform, c.stem.clone()),
                                x: x + inset,
                                y: y + inset,
                                w: (cell_w - inset * 2.0).max(16.0),
                                h: (cell_h - inset * 2.0).max(16.0),
                                alpha: if selected { 1.0 } else { 0.88 },
                                turn: 0.0,
                            });
                            if c.shell.is_some() {
                                items.push(BrowserItem::Rect {
                                    x: x + cell_w - 12.0,
                                    y: y + 6.0,
                                    w: 6.0,
                                    h: 6.0,
                                    color: accent,
                                });
                            }
                            if selected {
                                border_rect(
                                    &mut items,
                                    x - 2.0,
                                    y - 2.0,
                                    cell_w + 4.0,
                                    cell_h + 4.0,
                                    2.0,
                                    [1.0, 1.0, 1.0, 0.95],
                                );
                            }
                        }

                        let total_rows = b.games.len().div_ceil(m.grid_cols);
                        if total_rows > m.grid_rows {
                            let thumb_h =
                                (grid_h * (m.grid_rows as f32 / total_rows as f32)).max(24.0);
                            let frac =
                                b.grid_scroll as f32 / (total_rows - m.grid_rows).max(1) as f32;
                            let track_x = m.pad + grid_w + 5.0;
                            items.push(BrowserItem::Rect {
                                x: track_x,
                                y: m.body_top,
                                w: 3.0,
                                h: grid_h,
                                color: [1.0, 1.0, 1.0, 0.12],
                            });
                            items.push(BrowserItem::Rect {
                                x: track_x,
                                y: m.body_top + frac * (grid_h - thumb_h),
                                w: 3.0,
                                h: thumb_h,
                                color: [1.0, 1.0, 1.0, 0.55],
                            });
                        }

                        if let Some(cur) = b.selected_game() {
                            let info_y = m.body_bottom - info_h + 8.0;
                            items.push(btext(
                                ellipsize(&label_text(cur), 38),
                                Style::Heading,
                                Align::Left,
                                m.pad,
                                info_y,
                                0.96,
                            ));
                            let meta = format!(
                                "{} · {} · {} / {}",
                                cur.platform.short_name(),
                                cart_style_tag(cur),
                                b.game_at + 1,
                                b.games.len()
                            );
                            items.push(btext(
                                meta,
                                Style::Detail,
                                Align::Right,
                                canvas_w - m.pad,
                                info_y + 5.0,
                                0.72,
                            ));
                        }
                    }
                }
            }
        }
    }

    // Compact inline tactile QWERTY drawer overlaid at the bottom of the cutting mat
    // while searching so the Carousel / List / Grid stays visible and filters live!
    if b.searching {
        let drawer_h = 196.0f32.min(m.body_h * 0.56);
        let drawer_y = footer_y - drawer_h - 4.0;
        let drawer_x = m.pad;
        let drawer_w = canvas_w - m.pad * 2.0;

        // Cast drop shadow & brushed dark chassis behind the keys
        items.push(BrowserItem::Rect {
            x: drawer_x - 4.0,
            y: drawer_y - 6.0,
            w: drawer_w + 8.0,
            h: drawer_h + 10.0,
            color: [0.02, 0.06, 0.05, 0.88],
        });
        border_rect(
            &mut items,
            drawer_x - 4.0,
            drawer_y - 6.0,
            drawer_w + 8.0,
            drawer_h + 10.0,
            1.5,
            [0.65, 0.82, 0.75, 0.35],
        );

        let rows = INLINE_KEYS.len();
        let kgap = 6.0;
        let kh = ((drawer_h - 14.0 - kgap * (rows - 1) as f32) / rows as f32).floor();
        for (r, row_keys) in INLINE_KEYS.iter().enumerate() {
            let cols = row_keys.len();
            let kw = ((drawer_w - 14.0 - kgap * (cols - 1) as f32) / cols as f32).floor();
            let ky = drawer_y + 7.0 + r as f32 * (kh + kgap);
            for (c, &label) in row_keys.iter().enumerate() {
                let kx = drawer_x + 7.0 + c as f32 * (kw + kgap);
                let active = r == b.key_row && c == b.key_col;
                let special = matches!(label, "SPC" | "DEL" | "OK");
                // Molded keycap base + top highlight bevel + bottom shadow lip
                let face_col = if active {
                    [0.20, 0.44, 0.36, 0.98]
                } else if special {
                    [0.10, 0.21, 0.17, 0.96]
                } else {
                    [0.07, 0.14, 0.12, 0.96]
                };
                items.push(BrowserItem::Rect {
                    x: kx,
                    y: ky,
                    w: kw,
                    h: kh,
                    color: face_col,
                });
                items.push(BrowserItem::Rect {
                    x: kx + 1.0,
                    y: ky + 1.0,
                    w: kw - 2.0,
                    h: 2.0,
                    color: [1.0, 1.0, 1.0, if active { 0.35 } else { 0.14 }],
                });
                items.push(BrowserItem::Rect {
                    x: kx + 1.0,
                    y: ky + kh - 2.0,
                    w: kw - 2.0,
                    h: 2.0,
                    color: [0.0, 0.0, 0.0, 0.45],
                });
                if active {
                    border_rect(&mut items, kx, ky, kw, kh, 2.0, accent);
                }
                items.push(btext(
                    label,
                    if special {
                        Style::Detail
                    } else {
                        Style::Heading
                    },
                    Align::Center,
                    kx + kw / 2.0,
                    ky + if special {
                        (kh - 20.0) / 2.0
                    } else {
                        (kh - 28.0) / 2.0
                    },
                    if active { 1.0 } else { 0.85 },
                ));
            }
        }
    }

    BrowserView { items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_store::{Outline, ShellChoice, ShellFinish};

    fn cart(platform: Platform, stem: &str) -> Cart {
        Cart {
            platform,
            stem: stem.into(),
            rom: PathBuf::from(format!("/tmp/{stem}.rom")),
            label: None,
            title: String::new(),
            code: String::new(),
            shell: None,
        }
    }

    #[test]
    fn system_picker_lists_all_systems_then_each_present_console() {
        let b = StudioBrowser::new(
            vec![
                cart(Platform::Gba, "Advance Wars"),
                cart(Platform::Gba, "Metroid Fusion"),
                cart(Platform::Snes, "Super Metroid"),
                cart(Platform::Apps, "Gallery"),
            ],
            Some(Platform::Gba),
        );
        assert_eq!(b.stage, BrowserStage::Systems);
        assert_eq!(b.systems.len(), 3); // All Systems, GBA, SNES (Apps excluded)
        assert_eq!(b.systems[0].name, "All Systems");
        assert_eq!(b.systems[0].count, 3);
        assert_eq!(b.current_system().unwrap().platform, Some(Platform::Gba));
    }

    #[test]
    fn view_mode_cycles_carousel_list_grid_and_grid_navigates_2d() {
        let carts: Vec<Cart> = (0..10)
            .map(|i| cart(Platform::Gba, &format!("Game {i:02}")))
            .collect();
        let mut b = StudioBrowser::new(carts, Some(Platform::Gba));
        let m = BrowserMetrics::for_canvas(720.0, 720.0);
        assert_eq!(b.press(Btn::A, m), None);
        assert_eq!(b.stage, BrowserStage::Games);
        assert_eq!(b.view_mode, ViewMode::Carousel);

        b.press(Btn::Right, m);
        assert_eq!(b.game_at, 1);

        // Cycle to List -> Grid, preserving selected game
        b.press(Btn::Y, m);
        assert_eq!(b.view_mode, ViewMode::List);
        assert_eq!(b.game_at, 1);
        b.press(Btn::Y, m);
        assert_eq!(b.view_mode, ViewMode::Grid);
        assert_eq!(b.game_at, 1);

        // Down in 4-column grid moves +4
        assert_eq!(m.grid_cols, 4);
        b.press(Btn::Down, m);
        assert_eq!(b.game_at, 5);
        b.press(Btn::Up, m);
        assert_eq!(b.game_at, 1);
    }

    #[test]
    fn search_filters_inline_across_all_systems_and_b_clears_search_first() {
        let mut b = StudioBrowser::new(
            vec![
                cart(Platform::Gba, "Advance Wars"),
                cart(Platform::Gba, "Metroid Fusion"),
                cart(Platform::Snes, "Super Metroid"),
            ],
            Some(Platform::Gba),
        );
        let m = BrowserMetrics::for_canvas(720.0, 720.0);
        // Trigger inline Search from System picker -> stays inline, switches to Games (All Systems)
        assert_eq!(b.press(Btn::X, m), None);
        assert!(b.searching);
        assert_eq!(b.stage, BrowserStage::Games);
        b.set_query("metroid");
        assert_eq!(b.games.len(), 2);

        // Press B to close inline keyboard drawer, keeping filtered games
        b.press(Btn::B, m);
        assert!(!b.searching);
        assert_eq!(b.games.len(), 2);

        // Next B clears search (stays in Games); next B returns to Systems
        b.press(Btn::B, m);
        assert_eq!(b.query, "");
        assert_eq!(b.stage, BrowserStage::Games);
        assert_eq!(b.games.len(), 3);
        b.press(Btn::B, m);
        assert_eq!(b.stage, BrowserStage::Systems);
    }

    #[test]
    fn update_cart_refreshes_custom_count_and_selection() {
        let mut b = StudioBrowser::new(
            vec![cart(Platform::Gba, "Advance Wars")],
            Some(Platform::Gba),
        );
        assert_eq!(b.systems[0].custom, 0);
        let mut edited = cart(Platform::Gba, "Advance Wars");
        edited.shell = Some(ShellChoice {
            outline: Outline::Auto,
            colour: [0xc0, 0x20, 0x20],
            finish: ShellFinish::Clear,
        });
        b.update_cart(&edited);
        assert_eq!(b.systems[0].custom, 1);
        assert!(b.games[0].shell.is_some());
    }
}
