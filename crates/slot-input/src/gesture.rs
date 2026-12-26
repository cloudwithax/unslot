use crate::{Btn, Millis, RawEvent};

pub const SELECT_CHORD_MS: Millis = 600;

pub const SELECT_TAP_MS: Millis = 50;
pub const MENU_TAP_MS: Millis = 250;
pub const MENU_DOUBLE_TAP_MS: Millis = 350;
pub const MENU_HOLD_MS: Millis = 1000;
pub const FF_DOUBLE_TAP_MS: Millis = 250;
pub const MUTE_CHORD_MS: Millis = 200;
pub const POWER_HOLD_MS: Millis = 1000;

pub const VOLUME_REPEAT_DELAY_MS: Millis = 400;
pub const VOLUME_REPEAT_MS: Millis = 120;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Action {
    GbaDown(Btn),
    GbaUp(Btn),
    ShelfLeft,
    ShelfRight,
    Insert,
    Eject,
    Polaroids,
    SaveState,
    LoadState,
    RewindStart,
    RewindStop,
    FfStart,
    FfStop,
    BrightnessUp,
    BrightnessDown,
    BlueLightUp,
    BlueLightDown,
    VolumeUp,
    VolumeDown,
    QuickMenu,
    GameMenu,
    CoreOptions,
    MuteToggle,
    ColourCorrectionToggle,
    /// Select + Start: the D-pad moves the left stick, or goes back to being the D-pad.
    DpadStickToggle,
    PaletteNext,
    PalettePrev,
    ShaderNext,
    ShaderPrev,
    PowerPress,
    PowerTap,
    PowerHold,
    PowerOff,
    LidClose,
    LidOpen,
    /// Menu + R1: capture the current screen into the Pictures gallery.
    Screenshot,
}

#[derive(Copy, Clone, Default)]
enum Select {
    #[default]
    Idle,
    Held {
        since: Millis,
        chorded: bool,
        sent: Option<Millis>,
    },
    ReleaseDue(Millis),
}

/// The Menu button: let go (and when it last tapped), held, held long enough to eject, or held
/// while a display chord was made.
#[derive(Copy, Clone)]
enum Menu {
    Idle { last_tap: Option<Millis> },
    Held(Millis),
    Ejected,
    Chorded,
}

impl Default for Menu {
    fn default() -> Self {
        Menu::Idle { last_tap: None }
    }
}

/// The Power button: let go, held since a time, or held long enough to fire its hold.
#[derive(Copy, Clone, Default)]
enum PowerKey {
    #[default]
    Up,
    Held(Millis),
    Fired,
}

/// Fast forward: off, held on R2, latched on, or latched by the second press of a double tap
/// that is still down.
#[derive(Copy, Clone, Default, PartialEq)]
enum Ff {
    #[default]
    Off,
    Held,
    Latching,
    Latched,
}

#[derive(Default)]
pub struct Gestures {
    select: Select,
    menu_dpad_display: bool,
    chord_held: u16,
    menu: Menu,
    power: PowerKey,
    vol_up_at: Option<Millis>,
    vol_down_at: Option<Millis>,
    vol_up_ramp: Option<Millis>,
    vol_down_ramp: Option<Millis>,
    mute_fired: bool,
    ff: Ff,
    r2_refused: bool,
    r2_last_release: Option<Millis>,
    rewinding: bool,
    game_triggers: bool,
    game_menu_chord: bool,
}

fn ramp_due(down: Option<Millis>, last: Option<Millis>, now: Millis) -> bool {
    let down = match down {
        Some(d) => d,
        None => return false,
    };
    if now.saturating_sub(down) < VOLUME_REPEAT_DELAY_MS {
        return false;
    }
    match last {
        Some(l) => now.saturating_sub(l) >= VOLUME_REPEAT_MS,
        None => true,
    }
}

impl Gestures {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_menu_dpad_display(&mut self, enabled: bool) {
        self.menu_dpad_display = enabled;
    }

    /// Hands L2 and R2 to the game as buttons, for a system whose pad has them, instead of
    /// rewinding and fast forwarding.
    pub fn set_game_triggers(&mut self, on: bool) {
        self.game_triggers = on;
    }

    /// Hands Select + X to the game, for an emulator that opens its own menu on it, instead of
    /// opening the core's options.
    pub fn set_game_menu_chord(&mut self, on: bool) {
        self.game_menu_chord = on;
    }

    pub fn ff_latched(&self) -> bool {
        matches!(self.ff, Ff::Latching | Ff::Latched)
    }

    pub fn drop_ff_latch(&mut self) -> Vec<Action> {
        if !self.ff_latched() {
            return Vec::new();
        }
        self.ff_clear()
    }

    pub fn feed(&mut self, ev: RawEvent, now: Millis) -> Vec<Action> {
        match ev {
            RawEvent::Down(b) => self.down(b, now),
            RawEvent::Up(b) => self.up(b, now),
        }
    }

    pub fn tick(&mut self, now: Millis) -> Vec<Action> {
        let mut out = Vec::new();
        if let Select::ReleaseDue(due) = self.select {
            if now >= due {
                self.select = Select::Idle;
                out.push(Action::GbaUp(Btn::Select));
            }
        }
        if let Select::Held {
            since,
            chorded: false,
            sent: None,
        } = self.select
        {
            if now.saturating_sub(since) >= SELECT_CHORD_MS {
                out.extend(self.hand_over_select(now));
            }
        }
        if let Menu::Held(d) = self.menu {
            if now.saturating_sub(d) >= MENU_HOLD_MS {
                self.menu = Menu::Ejected;
                out.push(Action::Eject);
            }
        }
        if let PowerKey::Held(d) = self.power {
            if now.saturating_sub(d) >= POWER_HOLD_MS {
                self.power = PowerKey::Fired;
                out.push(Action::PowerHold);
            }
        }
        if !self.mute_fired {
            if ramp_due(self.vol_up_at, self.vol_up_ramp, now) {
                self.vol_up_ramp = Some(now);
                out.push(Action::VolumeUp);
            }
            if ramp_due(self.vol_down_at, self.vol_down_ramp, now) {
                self.vol_down_ramp = Some(now);
                out.push(Action::VolumeDown);
            }
        }
        out
    }

    fn down(&mut self, b: Btn, now: Millis) -> Vec<Action> {
        if let Some((bit, action)) = self.menu_chord(b) {
            self.menu = Menu::Chorded;
            self.chord_held |= bit;
            return vec![action];
        }
        if self.chording(now) {
            if let Some((bit, action)) = chord(b).filter(|_| !(b == Btn::X && self.game_menu_chord))
            {
                self.mark_chorded();
                self.chord_held |= bit;
                return vec![action];
            }
        }
        match b {
            Btn::Select => self.select_down(now),
            Btn::Menu => self.menu_down(now),
            Btn::Power => {
                self.power = PowerKey::Held(now);
                vec![Action::PowerPress]
            }
            Btn::Lid => vec![Action::LidClose],
            Btn::VolUp | Btn::VolDown => self.volume_press(b, now),
            Btn::L2 if !self.game_triggers => self.rewind_start(),
            Btn::R2 if !self.game_triggers => self.ff_down(now),
            _ => {
                let mut out = self.hand_over_select(now);
                out.push(Action::GbaDown(b));
                out
            }
        }
    }

    fn up(&mut self, b: Btn, now: Millis) -> Vec<Action> {
        if let Some((bit, _)) = chord(b) {
            if self.chord_held & bit != 0 {
                self.chord_held &= !bit;
                return Vec::new();
            }
        }
        match b {
            Btn::Select => self.select_up(now),
            Btn::Menu => self.menu_up(now),
            Btn::Power => self.power_up(),
            Btn::Lid => vec![Action::LidOpen],
            Btn::VolUp | Btn::VolDown => self.volume_release(b),
            Btn::L2 if !self.game_triggers => self.rewind_stop(),
            Btn::R2 if !self.game_triggers => self.ff_up(now),
            _ => vec![Action::GbaUp(b)],
        }
    }

    fn chording(&self, now: Millis) -> bool {
        match self.select {
            Select::Held { since, chorded, .. } => {
                chorded || now.saturating_sub(since) < SELECT_CHORD_MS
            }
            _ => false,
        }
    }

    fn mark_chorded(&mut self) {
        if let Select::Held { chorded, .. } = &mut self.select {
            *chorded = true;
        }
    }

    fn select_down(&mut self, now: Millis) -> Vec<Action> {
        let mut out = Vec::new();
        if matches!(self.select, Select::ReleaseDue(_)) {
            out.push(Action::GbaUp(Btn::Select));
        }
        if !matches!(self.select, Select::Held { .. }) {
            self.select = Select::Held {
                since: now,
                chorded: false,
                sent: None,
            };
        }
        out
    }

    fn hand_over_select(&mut self, now: Millis) -> Vec<Action> {
        match &mut self.select {
            Select::Held {
                chorded: false,
                sent: sent @ None,
                ..
            } => {
                *sent = Some(now);
                vec![Action::GbaDown(Btn::Select)]
            }
            _ => Vec::new(),
        }
    }

    fn select_up(&mut self, now: Millis) -> Vec<Action> {
        let (chorded, sent) = match std::mem::take(&mut self.select) {
            Select::Held { chorded, sent, .. } => (chorded, sent),
            _ => return Vec::new(),
        };
        match (sent, chorded) {
            (Some(at), _) if now.saturating_sub(at) >= SELECT_TAP_MS => {
                vec![Action::GbaUp(Btn::Select)]
            }
            (Some(at), _) => {
                self.select = Select::ReleaseDue(at + SELECT_TAP_MS);
                Vec::new()
            }
            (None, true) => Vec::new(),
            (None, false) => {
                self.select = Select::ReleaseDue(now + SELECT_TAP_MS);
                vec![Action::GbaDown(Btn::Select)]
            }
        }
    }

    fn menu_down(&mut self, now: Millis) -> Vec<Action> {
        if self.chording(now) {
            self.mark_chorded();
            self.menu = Menu::Idle { last_tap: None };
            return vec![Action::GameMenu];
        }
        if let Menu::Idle {
            last_tap: Some(tap),
        } = self.menu
        {
            if now.saturating_sub(tap) <= MENU_DOUBLE_TAP_MS {
                self.menu = Menu::Idle { last_tap: None };
                return vec![Action::Polaroids];
            }
        }
        self.menu = Menu::Held(now);
        Vec::new()
    }

    fn menu_up(&mut self, now: Millis) -> Vec<Action> {
        let d = match self.menu {
            Menu::Held(d) => d,
            Menu::Idle { .. } => return Vec::new(),
            Menu::Ejected | Menu::Chorded => {
                self.menu = Menu::Idle { last_tap: None };
                return Vec::new();
            }
        };
        let tapped = now.saturating_sub(d) < MENU_TAP_MS;
        self.menu = Menu::Idle {
            last_tap: if tapped { Some(now) } else { None },
        };
        if tapped {
            vec![Action::QuickMenu]
        } else {
            Vec::new()
        }
    }

    fn power_up(&mut self) -> Vec<Action> {
        let held = matches!(self.power, PowerKey::Fired);
        self.power = PowerKey::Up;
        vec![if held {
            Action::PowerOff
        } else {
            Action::PowerTap
        }]
    }

    fn volume_press(&mut self, b: Btn, now: Millis) -> Vec<Action> {
        let (mine, other, action) = match b {
            Btn::VolUp => (&mut self.vol_up_at, self.vol_down_at, Action::VolumeUp),
            _ => (&mut self.vol_down_at, self.vol_up_at, Action::VolumeDown),
        };
        *mine = Some(now);
        match b {
            Btn::VolUp => self.vol_up_ramp = None,
            _ => self.vol_down_ramp = None,
        }
        let mut out = vec![action];
        let paired = match other {
            Some(t) => now.abs_diff(t) <= MUTE_CHORD_MS,
            None => false,
        };
        if paired && !self.mute_fired {
            self.mute_fired = true;
            out.push(Action::MuteToggle);
        }
        out
    }

    fn volume_release(&mut self, b: Btn) -> Vec<Action> {
        match b {
            Btn::VolUp => {
                self.vol_up_at = None;
                self.vol_up_ramp = None;
            }
            _ => {
                self.vol_down_at = None;
                self.vol_down_ramp = None;
            }
        }
        if self.vol_up_at.is_none() && self.vol_down_at.is_none() {
            self.mute_fired = false;
        }
        Vec::new()
    }

    fn rewind_start(&mut self) -> Vec<Action> {
        if self.rewinding {
            return Vec::new();
        }
        let mut out = Vec::new();
        out.extend(self.ff_clear());
        self.rewinding = true;
        out.push(Action::RewindStart);
        out
    }

    fn rewind_stop(&mut self) -> Vec<Action> {
        if !self.rewinding {
            return Vec::new();
        }
        self.rewinding = false;
        vec![Action::RewindStop]
    }

    fn ff_down(&mut self, now: Millis) -> Vec<Action> {
        if self.rewinding {
            self.r2_refused = true;
            return Vec::new();
        }
        if self.ff_latched() {
            self.ff = Ff::Latched;
            return Vec::new();
        }
        let double = match self.r2_last_release {
            Some(rel) => now.saturating_sub(rel) <= FF_DOUBLE_TAP_MS,
            None => false,
        };
        let on = self.ff != Ff::Off;
        self.ff = if double { Ff::Latching } else { Ff::Held };
        if on {
            return Vec::new();
        }
        vec![Action::FfStart]
    }

    fn ff_up(&mut self, now: Millis) -> Vec<Action> {
        if self.r2_refused {
            self.r2_refused = false;
            return Vec::new();
        }
        self.r2_last_release = Some(now);
        if self.ff == Ff::Latching {
            self.ff = Ff::Latched;
            return Vec::new();
        }
        self.ff_clear()
    }

    fn ff_clear(&mut self) -> Vec<Action> {
        if self.ff == Ff::Off {
            return Vec::new();
        }
        self.ff = Ff::Off;
        vec![Action::FfStop]
    }
}

impl Gestures {
    fn menu_chord(&self, b: Btn) -> Option<(u16, Action)> {
        if !matches!(self.menu, Menu::Held(_) | Menu::Chorded) {
            return None;
        }
        if b == Btn::R1 {
            return Some((32, Action::Screenshot));
        }
        if self.menu_dpad_display {
            return display_chord(b);
        }
        None
    }
}

fn display_chord(b: Btn) -> Option<(u16, Action)> {
    Some(match b {
        Btn::Up => (1, Action::BrightnessUp),
        Btn::Down => (2, Action::BrightnessDown),
        Btn::Left => (4, Action::BlueLightDown),
        Btn::Right => (8, Action::BlueLightUp),
        _ => return None,
    })
}

fn chord(b: Btn) -> Option<(u16, Action)> {
    Some(match b {
        Btn::Up | Btn::Down | Btn::Left | Btn::Right => display_chord(b)?,
        Btn::L1 => (16, Action::LoadState),
        Btn::R1 => (32, Action::SaveState),
        Btn::Y => (64, Action::ColourCorrectionToggle),
        Btn::L2 => (128, Action::PalettePrev),
        Btn::R2 => (256, Action::PaletteNext),
        Btn::A => (512, Action::ShaderNext),
        Btn::B => (1024, Action::ShaderPrev),
        Btn::VolUp => (2048, Action::MuteToggle),
        Btn::VolDown => (4096, Action::MuteToggle),
        Btn::X => (8192, Action::CoreOptions),
        Btn::Start => (16384, Action::DpadStickToggle),
        _ => return None,
    })
}
