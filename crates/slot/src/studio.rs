//! Onboard Cart Studio state machine, adapted from upstream `BrandonKowalski/slot` for all 56
//! unslot systems and ScreenScraper cart renders vs custom coloured shells & labels.

use slot_input::Btn;
use slot_store::{Cart, Outline, Platform, ShellChoice, ShellFinish};
use slot_ui::palette::{chip_grid, step, Chip, Dir, Placed};
use slot_ui::{label_colour, label_text, mould_of, shell_for, shell_presets, Finish, Shell};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// Switch between ScreenScraper's real cart render and a custom coloured shell + label.
    Style,
    /// Choose the label printed on the custom shell.
    Label,
    /// Recolour a Logo + Gradient or Text label's background.
    LabelColor,
    /// Choose the custom shell plastic colour (presets, Auto, RGB sliders, Hex).
    Color,
    /// Cycle plastic finish (Solid / Clear / Glitter).
    Finish,
    /// Cycle Game Boy / GBC shell outline (Automatic / Notched / Rounded).
    Shape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Shell,
    Label,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabelKind {
    Existing,
    Real,
    Logo,
    BoxArt,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    List {
        row: usize,
    },
    Label {
        at: usize,
        saved: LabelKind,
    },
    Chips {
        target: Target,
        at: usize,
    },
    Custom {
        target: Target,
        rgb: [u8; 3],
        start: [u8; 3],
        channel: usize,
    },
    Hex {
        target: Target,
        digits: [u8; 6],
        pos: usize,
        start: [u8; 3],
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Close,
    Fetch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Legend {
    Back,
    Open,
    Change,
    ChangeVertical,
    Apply,
    Move,
    Reset,
    Hex,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Studio {
    pub cart: Cart,
    pub screen: Screen,
    pub wearing: LabelKind,
    pub shell: Option<ShellChoice>,
    pub ground: Option<[u8; 3]>,
    pub has_render: bool,
    pub label_choices: Vec<LabelKind>,
    pub wifi: bool,
    pub fetching: bool,
    pub art_ready: bool,
    pub art_failed: bool,
    /// The fetch came back with nothing new to offer.
    pub art_empty: bool,
    /// Why ScreenScraper or libretro gave nothing, one short line each.
    pub art_problems: Vec<String>,
    pub has_wheel: bool,
    pub auto: ShellChoice,
    pub opened_ground: Option<[u8; 3]>,
    pub label_changed: bool,
    before_custom: (Option<ShellChoice>, Option<[u8; 3]>),
    logo_worn: bool,
    text_worn: bool,
}

fn finish_of(shell: Shell) -> ShellFinish {
    match shell.finish {
        Finish::Solid => ShellFinish::Solid,
        Finish::Translucent => ShellFinish::Clear,
        Finish::Glitter => ShellFinish::Glitter,
    }
}

fn digits_of(rgb: [u8; 3]) -> [u8; 6] {
    [
        rgb[0] >> 4,
        rgb[0] & 15,
        rgb[1] >> 4,
        rgb[1] & 15,
        rgb[2] >> 4,
        rgb[2] & 15,
    ]
}

fn rgb_of(d: [u8; 6]) -> [u8; 3] {
    [d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5]]
}

impl Studio {
    pub fn new(cart: Cart, wifi: bool, has_render: bool, tag: Option<slot_ui::LabelTag>) -> Studio {
        let mut plain = cart.clone();
        plain.shell = None;
        let auto = shell_for(&plain);
        let auto_choice = ShellChoice {
            outline: Outline::Auto,
            colour: auto.colour,
            finish: finish_of(auto),
        };
        let (logo_worn, text_worn, opened_ground) = match tag {
            Some(slot_ui::LabelTag::Logo(c)) => (true, false, Some(c)),
            Some(slot_ui::LabelTag::Text(c)) => (false, true, Some(c)),
            None => (false, cart.label.is_none(), None),
        };
        let mut label_choices = Vec::new();
        if cart.label.is_some() {
            label_choices.push(LabelKind::Existing);
        }
        label_choices.push(LabelKind::Text);
        let wearing = if cart.label.is_some() {
            LabelKind::Existing
        } else {
            LabelKind::Text
        };
        let cart_shell = cart.shell;
        Studio {
            shell: cart_shell,
            cart,
            screen: Screen::List { row: 0 },
            wearing,
            ground: opened_ground,
            has_render,
            label_choices,
            wifi,
            fetching: false,
            art_ready: false,
            art_failed: false,
            art_empty: false,
            art_problems: Vec::new(),
            has_wheel: false,
            auto: auto_choice,
            opened_ground,
            label_changed: false,
            before_custom: (cart_shell, opened_ground),
            logo_worn,
            text_worn,
        }
    }

    /// True when the ScreenScraper real-cart cutout is currently active (no custom shell set).
    pub fn using_render(&self) -> bool {
        self.has_render && self.shell.is_none()
    }

    /// Whether the mould supports translucent clear plastic (GB/GBC/GBA).
    pub fn has_clear(&self) -> bool {
        mould_of(&self.shaped()).has_clear()
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if self.has_render {
            rows.push(Row::Style);
        }
        if self.using_render() {
            return rows;
        }
        rows.push(Row::Label);
        if self.can_recolor_label() {
            rows.push(Row::LabelColor);
        }
        rows.extend([Row::Color, Row::Finish]);
        if matches!(self.cart.platform, Platform::Gb | Platform::Gbc) {
            rows.push(Row::Shape);
        }
        rows
    }

    pub fn can_recolor_label(&self) -> bool {
        matches!(self.wearing, LabelKind::Text | LabelKind::Logo)
            || (self.wearing == LabelKind::Existing
                && (self.text_worn || (self.logo_worn && self.has_wheel)))
    }

    pub fn recolored(&self) -> bool {
        self.can_recolor_label() && self.ground != self.opened_ground
    }

    pub fn shaped(&self) -> Cart {
        Cart {
            shell: self.shell,
            ..self.cart.clone()
        }
    }

    pub fn current_shell(&self) -> ShellChoice {
        self.shell.unwrap_or(self.auto)
    }

    pub fn current_ground(&self) -> [u8; 3] {
        self.ground
            .unwrap_or_else(|| label_colour(&label_text(&self.cart)))
    }

    pub fn art_arrived(
        &mut self,
        has_render: bool,
        has_real: bool,
        has_logo: bool,
        has_box: bool,
        problems: Vec<String>,
    ) {
        self.fetching = false;
        self.art_ready = true;
        self.art_failed = false;
        self.art_empty = !(has_render || has_real || has_logo || has_box);
        self.art_problems = problems;
        if has_render {
            self.has_render = true;
        }
        self.has_wheel = has_logo;
        let mut choices = Vec::new();
        if self.cart.label.is_some() {
            choices.push(LabelKind::Existing);
        }
        if has_real {
            choices.push(LabelKind::Real);
        }
        if has_logo {
            choices.push(LabelKind::Logo);
        }
        if has_box {
            choices.push(LabelKind::BoxArt);
        }
        choices.push(LabelKind::Text);
        self.label_choices = choices;
        if let Screen::Label { at, .. } = &mut self.screen {
            *at = (*at).min(self.label_choices.len().saturating_sub(1));
        }
        self.clamp_row();
    }

    pub fn art_error(&mut self, why: String) {
        self.fetching = false;
        self.art_ready = true;
        self.art_failed = true;
        self.art_problems = vec![why];
    }

    /// What to shout about the art fetch, if anything: whether it is an error rather than a
    /// warning, a headline, and the lines saying why.
    pub fn art_alert(&self) -> Option<(bool, &'static str, Vec<String>)> {
        if self.fetching {
            return None;
        }
        if self.art_failed {
            return Some((true, "ART DOWNLOAD FAILED", self.art_problems.clone()));
        }
        if self.art_ready && self.art_empty {
            return Some((true, "NO ART FOUND", self.art_problems.clone()));
        }
        if self.art_ready && !self.art_problems.is_empty() {
            return Some((false, "SOME ART MISSING", self.art_problems.clone()));
        }
        if !self.wifi && !self.art_ready {
            return Some((
                false,
                "OFFLINE",
                vec!["Connect to Wi-Fi to fetch labels".to_string()],
            ));
        }
        None
    }

    fn clamp_row(&mut self) {
        let len = self.rows().len().max(1);
        if let Screen::List { row } = &mut self.screen {
            *row = (*row).min(len - 1);
        }
    }

    pub fn legends(&self) -> Vec<Legend> {
        match self.screen {
            Screen::List { row } => {
                let rows = self.rows();
                match rows.get(row).copied() {
                    Some(Row::Style | Row::Finish | Row::Shape) => {
                        vec![Legend::Back, Legend::Change]
                    }
                    _ => vec![Legend::Back, Legend::Open],
                }
            }
            Screen::Label { .. } => vec![Legend::Back, Legend::Apply],
            Screen::Chips { .. } => vec![Legend::Back, Legend::Move, Legend::Open],
            Screen::Custom { .. } => {
                vec![Legend::Back, Legend::Change, Legend::Reset, Legend::Hex]
            }
            Screen::Hex { .. } => vec![Legend::Back, Legend::ChangeVertical, Legend::Reset],
        }
    }

    pub fn press(&mut self, btn: Btn) -> Option<Effect> {
        match self.screen {
            Screen::List { row } => self.press_list(row, btn),
            Screen::Label { at, saved } => self.press_label(at, saved, btn),
            Screen::Chips { target, at } => self.press_chips(target, at, btn),
            Screen::Custom {
                target,
                rgb,
                start,
                channel,
            } => self.press_custom(target, rgb, start, channel, btn),
            Screen::Hex {
                target,
                digits,
                pos,
                start,
            } => self.press_hex(target, digits, pos, start, btn),
        }
    }

    fn press_list(&mut self, row: usize, btn: Btn) -> Option<Effect> {
        let rows = self.rows();
        let n = rows.len().max(1);
        let row = row.min(n - 1);
        let current = rows[row];
        match btn {
            Btn::B => return Some(Effect::Close),
            Btn::Up => {
                self.screen = Screen::List {
                    row: (row + n - 1) % n,
                };
            }
            Btn::Down => {
                self.screen = Screen::List { row: (row + 1) % n };
            }
            Btn::Left | Btn::Right => {
                let delta = if btn == Btn::Right { 1 } else { -1 };
                self.cycle_row(current, delta);
            }
            Btn::A => match current {
                Row::Style => self.cycle_row(Row::Style, 1),
                Row::Label => {
                    let at = self
                        .label_choices
                        .iter()
                        .position(|&k| k == self.wearing)
                        .unwrap_or(0);
                    self.screen = Screen::Label {
                        at,
                        saved: self.wearing,
                    };
                    if self.wifi && !self.art_ready && !self.fetching {
                        self.fetching = true;
                        return Some(Effect::Fetch);
                    }
                }
                Row::LabelColor => {
                    self.open_chips(Target::Label);
                }
                Row::Color => {
                    self.open_chips(Target::Shell);
                }
                Row::Finish => self.cycle_row(Row::Finish, 1),
                Row::Shape => self.cycle_row(Row::Shape, 1),
            },
            _ => {}
        }
        None
    }

    fn cycle_row(&mut self, row: Row, delta: i32) {
        match row {
            Row::Style => {
                if self.using_render() {
                    // Switch from ScreenScraper render to Custom Cart (starting from platform auto shell).
                    self.shell = Some(self.auto);
                } else if self.has_render {
                    // Switch back to ScreenScraper render.
                    self.shell = None;
                    self.clamp_row();
                }
            }
            Row::Finish => {
                let finishes: &[ShellFinish] = if self.has_clear() {
                    &[ShellFinish::Solid, ShellFinish::Clear, ShellFinish::Glitter]
                } else {
                    &[ShellFinish::Solid, ShellFinish::Glitter]
                };
                let cur = self.current_shell();
                let idx = finishes.iter().position(|&f| f == cur.finish).unwrap_or(0) as i32;
                let next = finishes[(idx + delta).rem_euclid(finishes.len() as i32) as usize];
                self.shell = Some(ShellChoice {
                    finish: next,
                    ..cur
                });
            }
            Row::Shape => {
                let shapes = [Outline::Auto, Outline::Notched, Outline::Rounded];
                let cur = self.current_shell();
                let idx = shapes.iter().position(|&o| o == cur.outline).unwrap_or(0) as i32;
                let next = shapes[(idx + delta).rem_euclid(shapes.len() as i32) as usize];
                self.shell = Some(ShellChoice {
                    outline: next,
                    ..cur
                });
            }
            _ => {}
        }
    }

    fn press_label(&mut self, at: usize, saved: LabelKind, btn: Btn) -> Option<Effect> {
        let n = self.label_choices.len().max(1);
        let at = at.min(n - 1);
        match btn {
            Btn::Up => {
                let next = (at + n - 1) % n;
                self.wearing = self.label_choices[next];
                self.screen = Screen::Label { at: next, saved };
            }
            Btn::Down => {
                let next = (at + 1) % n;
                self.wearing = self.label_choices[next];
                self.screen = Screen::Label { at: next, saved };
            }
            Btn::A => {
                let picked = self.label_choices[at];
                self.wearing = picked;
                if picked != saved {
                    self.label_changed = true;
                }
                if matches!(picked, LabelKind::Text | LabelKind::Logo) && self.ground.is_none() {
                    self.ground = Some(self.current_ground());
                }
                let row = self
                    .rows()
                    .iter()
                    .position(|&r| r == Row::Label)
                    .unwrap_or(0);
                self.screen = Screen::List { row };
            }
            Btn::B => {
                self.wearing = saved;
                let row = self
                    .rows()
                    .iter()
                    .position(|&r| r == Row::Label)
                    .unwrap_or(0);
                self.screen = Screen::List { row };
            }
            _ => {}
        }
        None
    }

    fn open_chips(&mut self, target: Target) {
        self.before_custom = (self.shell, self.ground);
        let grid = chip_grid(0.0, 0.0);
        let at = self.find_chip(target, &grid);
        self.screen = Screen::Chips { target, at };
    }

    fn find_chip(&self, target: Target, grid: &[Placed]) -> usize {
        let presets = shell_presets();
        match target {
            Target::Shell => match self.shell {
                None => grid.iter().position(|p| p.chip == Chip::Auto).unwrap_or(0),
                Some(s) => grid
                    .iter()
                    .position(|p| match p.chip {
                        Chip::Preset(i) => {
                            presets[i].1.colour == s.colour && finish_of(presets[i].1) == s.finish
                        }
                        _ => false,
                    })
                    .unwrap_or(0),
            },
            Target::Label => match self.ground {
                None => grid.iter().position(|p| p.chip == Chip::Auto).unwrap_or(0),
                Some(rgb) => grid
                    .iter()
                    .position(|p| matches!(p.chip, Chip::Preset(i) if presets[i].1.colour == rgb))
                    .unwrap_or(0),
            },
        }
    }

    fn apply_chip(&mut self, target: Target, chip: Chip) {
        let presets = shell_presets();
        match (target, chip) {
            (Target::Shell, Chip::Current) => self.shell = self.before_custom.0,
            (Target::Shell, Chip::Auto) => {
                // Keep custom shell mode when a ScreenScraper render exists, resetting colour/finish to auto.
                self.shell = if self.has_render {
                    Some(self.auto)
                } else {
                    None
                };
            }
            (Target::Shell, Chip::Preset(i)) => {
                let preset = presets[i].1;
                let outline = self.current_shell().outline;
                let finish = if self.has_clear() {
                    finish_of(preset)
                } else if preset.finish == Finish::Glitter {
                    ShellFinish::Glitter
                } else {
                    ShellFinish::Solid
                };
                self.shell = Some(ShellChoice {
                    outline,
                    colour: preset.colour,
                    finish,
                });
            }
            (Target::Shell, Chip::Custom) => {}
            (Target::Label, Chip::Current) => self.ground = self.before_custom.1,
            (Target::Label, Chip::Auto) => self.ground = None,
            (Target::Label, Chip::Preset(i)) => self.ground = Some(presets[i].1.colour),
            (Target::Label, Chip::Custom) => {}
        }
    }

    fn press_chips(&mut self, target: Target, at: usize, btn: Btn) -> Option<Effect> {
        let grid = chip_grid(0.0, 0.0);
        let at = at.min(grid.len().saturating_sub(1));
        let dir = match btn {
            Btn::Left => Some(Dir::Left),
            Btn::Right => Some(Dir::Right),
            Btn::Up => Some(Dir::Up),
            Btn::Down => Some(Dir::Down),
            _ => None,
        };
        if let Some(d) = dir {
            let next = step(&grid, at, d);
            if next != at {
                self.screen = Screen::Chips { target, at: next };
                self.apply_chip(target, grid[next].chip);
            }
            return None;
        }
        match btn {
            Btn::A => {
                if grid[at].chip == Chip::Custom {
                    let start = match target {
                        Target::Shell => self.current_shell().colour,
                        Target::Label => self.current_ground(),
                    };
                    self.screen = Screen::Custom {
                        target,
                        rgb: start,
                        start,
                        channel: 0,
                    };
                } else {
                    self.apply_chip(target, grid[at].chip);
                    self.return_to_list(target);
                }
            }
            Btn::B => {
                self.shell = self.before_custom.0;
                self.ground = self.before_custom.1;
                self.return_to_list(target);
            }
            _ => {}
        }
        None
    }

    fn set_custom_rgb(&mut self, target: Target, rgb: [u8; 3]) {
        match target {
            Target::Shell => {
                let cur = self.current_shell();
                self.shell = Some(ShellChoice { colour: rgb, ..cur });
            }
            Target::Label => self.ground = Some(rgb),
        }
    }

    pub fn nudge(&mut self, delta: i32) {
        if let Screen::Custom {
            target,
            mut rgb,
            start,
            channel,
        } = self.screen
        {
            rgb[channel] = (rgb[channel] as i32 + delta).clamp(0, 255) as u8;
            self.set_custom_rgb(target, rgb);
            self.screen = Screen::Custom {
                target,
                rgb,
                start,
                channel,
            };
        }
    }

    fn press_custom(
        &mut self,
        target: Target,
        mut rgb: [u8; 3],
        start: [u8; 3],
        channel: usize,
        btn: Btn,
    ) -> Option<Effect> {
        match btn {
            Btn::Up => {
                self.screen = Screen::Custom {
                    target,
                    rgb,
                    start,
                    channel: (channel + 2) % 3,
                };
            }
            Btn::Down => {
                self.screen = Screen::Custom {
                    target,
                    rgb,
                    start,
                    channel: (channel + 1) % 3,
                };
            }
            Btn::Left => self.nudge(-4),
            Btn::Right => self.nudge(4),
            Btn::X => {
                rgb = start;
                self.set_custom_rgb(target, rgb);
                self.screen = Screen::Custom {
                    target,
                    rgb,
                    start,
                    channel,
                };
            }
            Btn::Y => {
                self.screen = Screen::Hex {
                    target,
                    digits: digits_of(rgb),
                    pos: 0,
                    start,
                };
            }
            Btn::A => {
                self.set_custom_rgb(target, rgb);
                self.return_to_list(target);
            }
            Btn::B => {
                let grid = chip_grid(0.0, 0.0);
                let at = grid
                    .iter()
                    .position(|p| p.chip == Chip::Custom)
                    .unwrap_or(0);
                self.screen = Screen::Chips { target, at };
            }
            _ => {}
        }
        None
    }

    fn press_hex(
        &mut self,
        target: Target,
        mut digits: [u8; 6],
        pos: usize,
        start: [u8; 3],
        btn: Btn,
    ) -> Option<Effect> {
        match btn {
            Btn::Left => {
                self.screen = Screen::Hex {
                    target,
                    digits,
                    pos: (pos + 5) % 6,
                    start,
                };
            }
            Btn::Right => {
                self.screen = Screen::Hex {
                    target,
                    digits,
                    pos: (pos + 1) % 6,
                    start,
                };
            }
            Btn::Up => {
                digits[pos] = (digits[pos] + 1) & 15;
                self.set_custom_rgb(target, rgb_of(digits));
                self.screen = Screen::Hex {
                    target,
                    digits,
                    pos,
                    start,
                };
            }
            Btn::Down => {
                digits[pos] = (digits[pos] + 15) & 15;
                self.set_custom_rgb(target, rgb_of(digits));
                self.screen = Screen::Hex {
                    target,
                    digits,
                    pos,
                    start,
                };
            }
            Btn::X => {
                digits = digits_of(start);
                self.set_custom_rgb(target, start);
                self.screen = Screen::Hex {
                    target,
                    digits,
                    pos,
                    start,
                };
            }
            Btn::A => {
                self.set_custom_rgb(target, rgb_of(digits));
                self.return_to_list(target);
            }
            Btn::B => {
                self.screen = Screen::Custom {
                    target,
                    rgb: rgb_of(digits),
                    start,
                    channel: 0,
                };
            }
            _ => {}
        }
        None
    }

    fn return_to_list(&mut self, target: Target) {
        let want = match target {
            Target::Shell => Row::Color,
            Target::Label => Row::LabelColor,
        };
        let row = self.rows().iter().position(|&r| r == want).unwrap_or(0);
        self.screen = Screen::List { row };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cart(platform: Platform) -> Cart {
        Cart {
            platform,
            stem: "Super Metroid".into(),
            rom: PathBuf::from("Games/SNES/Super Metroid.sfc"),
            label: Some(PathBuf::from("Labels/SNES/Super Metroid.png")),
            title: "Super Metroid".into(),
            code: String::new(),
            shell: None,
        }
    }

    #[test]
    fn switching_style_toggles_between_screenscraper_render_and_custom_shell() {
        let mut s = Studio::new(cart(Platform::Snes), false, true, None);
        assert!(s.using_render());
        assert_eq!(s.rows(), vec![Row::Style]);

        // Toggle to Custom Cart -> shell becomes Some(auto) and custom rows appear.
        s.press(Btn::Right);
        assert!(!s.using_render());
        assert!(s.shell.is_some());
        assert_eq!(
            s.rows(),
            vec![Row::Style, Row::Label, Row::Color, Row::Finish]
        );

        // Toggle back to ScreenScraper -> shell clears back to None.
        s.press(Btn::Left);
        assert!(s.using_render());
        assert_eq!(s.shell, None);
    }

    #[test]
    fn a_fetch_that_finds_nothing_or_fails_raises_an_alert_saying_why() {
        let mut s = Studio::new(cart(Platform::Snes), true, false, None);
        s.fetching = true;
        assert_eq!(s.art_alert(), None, "an alert while still fetching");

        let why = vec!["libretro has no logo or box art for this game".to_string()];
        s.art_arrived(false, false, false, false, why.clone());
        assert_eq!(s.art_alert(), Some((true, "NO ART FOUND", why)));

        s.art_arrived(
            false,
            false,
            true,
            false,
            vec!["ScreenScraper has no art".into()],
        );
        assert_eq!(
            s.art_alert(),
            Some((
                false,
                "SOME ART MISSING",
                vec!["ScreenScraper has no art".into()]
            ))
        );

        s.art_arrived(false, false, true, true, Vec::new());
        assert_eq!(s.art_alert(), None);

        s.art_error("curl: not found".into());
        assert_eq!(
            s.art_alert(),
            Some((true, "ART DOWNLOAD FAILED", vec!["curl: not found".into()]))
        );
    }

    #[test]
    fn being_offline_is_said_plainly() {
        let s = Studio::new(cart(Platform::Snes), false, false, None);
        assert!(matches!(s.art_alert(), Some((false, "OFFLINE", _))));
    }

    #[test]
    fn custom_rgb_and_hex_live_update_shell_colour() {
        let mut s = Studio::new(cart(Platform::Gb), false, false, None);
        assert!(s.rows().contains(&Row::Shape));
        // Move to Shell Color and open Chips.
        let color_row = s.rows().iter().position(|&r| r == Row::Color).unwrap();
        s.screen = Screen::List { row: color_row };
        s.press(Btn::A);
        let grid = chip_grid(0.0, 0.0);
        let custom_at = grid.iter().position(|p| p.chip == Chip::Custom).unwrap();
        s.screen = Screen::Chips {
            target: Target::Shell,
            at: custom_at,
        };
        s.press(Btn::A);
        assert!(matches!(s.screen, Screen::Custom { .. }));
        s.press(Btn::Y);
        assert!(matches!(s.screen, Screen::Hex { .. }));
        s.press(Btn::Up);
        assert!(s.shell.is_some());
    }
}
