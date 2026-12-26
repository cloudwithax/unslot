use std::path::PathBuf;
use std::time::Duration;

use slot_ftrace::{self as ft, ev};
use slot_input::{Action, Gestures, Millis, RawEvent};
use slot_retro::Rumble;
use slot_ui::FfState;

pub const RUMBLE_MIN_MS: Millis = 100;
pub const RUMBLE_MAX_MS: Millis = 150;

use crate::app::{App, Buzz, Phase};
use crate::audio::{opened_sink, AudioSink, Ring, Sfx};
use crate::core::open_core;
use crate::emu::{CoreState, EmuHandle, LinkPlay, Speed};
use crate::frames::FrameRef;
use crate::input::{dpad_as_stick, Pad};
use crate::persist;
use crate::prefetch::Prefetch;

pub struct Session {
    root: PathBuf,
    app: App,
    emu: Option<EmuHandle>,
    /// Why the last core would not open, for the shelf to say.
    open_failure: Option<String>,
    sink: Box<dyn AudioSink>,
    gestures: Gestures,
    pad: Pad,
    /// The sticks as the input last read them.
    sticks: [i16; 4],
    held_input: u32,
    rewinding: bool,
    fast: bool,
    motor: u16,
    pulse: Option<(Millis, u16)>,
    /// The menus' nudge of the motor, run alongside whatever the game asks.
    buzz: Option<Buzz>,
    prefetch: Prefetch,
    driven: bool,
    fps: crate::fps::Meter,
    /// The patched copy of the game the core is running, kept until the core is done with it.
    patched: Option<crate::patch::Patched>,
}

impl Session {
    pub fn boot(root: PathBuf) -> Self {
        Self::boot_with(root, opened_sink())
    }

    pub fn boot_with(root: PathBuf, sink: Box<dyn AudioSink>) -> Self {
        let mut session = Session {
            app: App::boot(&root),
            root,
            emu: None,
            open_failure: None,
            sink,
            gestures: Gestures::new(),
            pad: Pad::default(),
            sticks: [0; 4],
            held_input: 0,
            rewinding: false,
            fast: false,
            motor: 0,
            pulse: None,
            buzz: None,
            prefetch: Prefetch::default(),
            driven: false,
            fps: crate::fps::Meter::default(),
            patched: None,
        };
        session.sink.ring().set_idle(true);
        // A game left running comes straight back. Its core loads on its own thread, so start it
        // now and let the card read overlap the rest of the boot. Waiting for the first update
        // left a cold boot (after a power off) idle on the slot for the whole load.
        if session.inserting() {
            session.sync_core();
        }
        session
    }

    pub fn play_sfx(&mut self, sfx: Sfx) {
        let ring = self.sink.ring();
        let rate = ring.sample_rate();
        if rate == 0 {
            return;
        }
        let mut samples = sfx.render(rate);
        crate::audio::volume::apply(&mut samples, self.app.output_volume());
        ring.mix(&samples);
    }

    pub fn audio_queued(&self) -> usize {
        self.sink.ring().queued_frames()
    }

    pub fn audio_ring(&self) -> std::sync::Arc<Ring> {
        self.sink.ring()
    }

    pub fn close_audio(&mut self) {
        self.sink.close();
    }

    pub fn rumble(&mut self, strength: u16) {
        if strength == self.motor {
            return;
        }
        self.motor = strength;
        ft::instant(ev::RUMBLE_SET, i64::from(strength));
        self.app.set_rumble(strength);
    }

    pub fn prefetching(&self) -> Option<&std::path::Path> {
        self.prefetch.reading()
    }

    pub fn core_rumble(&self) -> Option<&Rumble> {
        self.emu.as_ref().map(EmuHandle::rumble)
    }

    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    pub fn emu(&self) -> Option<&EmuHandle> {
        self.emu.as_ref()
    }

    pub fn set_driven(&mut self, driven: bool) {
        self.driven = driven;
        if let Some(emu) = &self.emu {
            emu.set_driven(driven);
        }
    }

    pub fn step_emulator(&self, present: Duration, timeout: Duration) -> bool {
        self.emu.as_ref().is_some_and(|emu| {
            emu.tick(present);
            ft::begin(ev::PRESENT_WAIT_FRAME, 0);
            let done = emu.wait_frame(timeout);
            ft::end(ev::PRESENT_WAIT_FRAME, i64::from(done));
            done
        })
    }

    pub fn frame(&self) -> Option<FrameRef> {
        self.emu.as_ref().and_then(|e| e.latest_frame())
    }

    /// Tells the emulator's thread what the frontend made of the newest picture, when it was one
    /// left in a buffer the core's own process shares: drawn where it is, or not.
    pub fn picture_drawn(&self, generation: u64, outcome: slot_gfx::SharedGame) {
        if let Some(emu) = &self.emu {
            emu.picture_drawn(generation, outcome);
        }
    }

    pub fn core_settling(&self) -> bool {
        self.emu
            .as_ref()
            .is_some_and(|e| e.state() == CoreState::Loading)
    }

    pub fn has_core(&self) -> bool {
        self.emu.is_some()
    }

    pub fn frame_ready(&self) -> bool {
        self.emu.as_ref().is_some_and(EmuHandle::frame_ready)
    }

    pub fn frames_published(&self) -> u64 {
        self.emu.as_ref().map_or(0, EmuHandle::published_count)
    }

    pub fn observed_speed(&self) -> Option<Speed> {
        self.emu.as_ref().map(EmuHandle::observed_speed)
    }

    pub fn frames_taken(&self) -> u64 {
        self.emu.as_ref().map_or(0, EmuHandle::frames_taken)
    }

    pub fn game_visible(&self) -> bool {
        self.app.game_visible()
    }

    pub fn feed(&mut self, events: impl IntoIterator<Item = RawEvent>, now: Millis) {
        let mut actions = Vec::new();
        let latched = self.gestures.ff_latched();
        self.gestures.set_game_triggers(self.app.game_triggers());
        self.gestures
            .set_game_menu_chord(self.app.game_menu_chord());
        for ev in events {
            self.app.note_input(now);
            match ev {
                RawEvent::Down(btn) if btn != slot_input::Btn::Lid => {
                    self.held_input |= 1 << btn as u32
                }
                RawEvent::Up(btn) => self.held_input &= !(1 << btn as u32),
                _ => {}
            }
            actions.extend(self.gestures.feed(ev, now));
        }
        if self.held_input != 0 || self.sticks.iter().any(|v| *v != 0) {
            self.app.note_input(now);
        }
        actions.extend(self.gestures.tick(now));
        if !latched && (self.app.in_game_menu().is_some() || self.app.game_page_open()) {
            actions.extend(self.gestures.drop_ff_latch());
        }
        for action in actions {
            self.act(action);
        }
        self.sync_pad();
    }

    /// Takes the sticks as they stand, for `sync_pad` to hand to the game.
    pub fn set_sticks(&mut self, sticks: [i16; 4]) {
        self.sticks = sticks;
        self.app.update_reactive_stick_led(sticks);
    }

    pub fn set_menu_dpad_display(&mut self, enabled: bool) {
        self.gestures.set_menu_dpad_display(enabled);
    }

    fn sync_pad(&mut self) {
        for btn in self.app.taken_buttons() {
            self.pad.apply(Action::GbaUp(*btn));
        }
        if self.emu.is_none() {
            return;
        }
        let held = self.app.remap().apply(self.pad.mask());
        let (mask, sticks) = match self.app.dpad_stick() {
            true => dpad_as_stick(held, self.sticks),
            false => (held, self.sticks),
        };
        let Some(emu) = &self.emu else {
            return;
        };
        emu.set_input(mask);
        // The sticks rest while a menu is over the game.
        let to_game = self.playing() && self.app.in_game_menu().is_none();
        let to_game = to_game && !self.app.game_page_open();
        emu.set_sticks(if to_game { sticks } else { [0; 4] });
    }

    fn bridge_link(&mut self, f: impl FnOnce(&mut App)) {
        let had_link = self.app.link_active();
        f(&mut self.app);
        if had_link && !self.app.link_active() {
            if let Some(emu) = &self.emu {
                emu.end_link();
            }
        }
    }

    fn act(&mut self, action: Action) {
        if trace() {
            eprintln!("slot: {action:?} in {:?}", self.app.phase());
        }
        let menu_open = self.app.in_game_menu().is_some() || self.app.game_page_open();
        match action {
            Action::RewindStart if !menu_open => self.rewinding = true,
            Action::RewindStop => self.rewinding = false,
            Action::FfStart if !menu_open => self.fast = true,
            Action::FfStop => self.fast = false,
            _ => {}
        }
        let menu = self.overlaid();
        self.bridge_link(|app| app.apply(action));
        if matches!(
            action,
            Action::VolumeUp | Action::VolumeDown | Action::MuteToggle
        ) {
            if let Some(emu) = &self.emu {
                emu.set_volume(self.app.output_volume());
            }
        }
        if menu || self.overlaid() {
            self.pad.clear();
        } else if self.app.takes_from_the_game(action) {
            if let Action::GbaDown(btn) | Action::GbaUp(btn) = action {
                self.pad.apply(Action::GbaUp(btn));
            }
        } else {
            self.pad.apply(action);
        }
        self.sync_rumble();
    }

    pub fn update(&mut self, dt: f32) {
        let app_update = ft::span(ev::SESSION_APP_UPDATE, 0);
        self.bridge_link(|app| app.update(dt));
        drop(app_update);
        self.sink.hold_open(self.app.headphones());
        if let Some(emu) = &self.emu {
            emu.set_volume(self.app.output_volume());
        }
        if let Some((client_id, transport)) = self.app.take_link_transport() {
            match &self.emu {
                Some(emu) => match self.app.link_play(client_id) {
                    LinkPlay::CoreLink => emu.begin_link(client_id, transport),
                    play => emu.begin_cable(play, transport),
                },
                None => eprintln!("slot: link: a transport arrived with no core to run it"),
            }
        }
        let mut recoloured = false;
        if let Some(p) = self.app.take_gb_palette() {
            if let Some(emu) = &self.emu {
                emu.set_option("mgba_gb_colors", p.core_name());
                recoloured = true;
            }
        }
        if self.app.take_core_options_wanted() {
            let options = self.emu.as_ref().and_then(|emu| {
                emu.request_options()
                    .recv_timeout(std::time::Duration::from_secs(1))
                    .ok()
            });
            self.app.show_core_options(options.unwrap_or_default());
        }
        if let Some((key, value)) = self.app.take_core_option() {
            if let Some(emu) = &self.emu {
                emu.set_option(&key, &value);
            }
            let file = crate::core::options_file(self.app.core());
            if let Err(e) = slot_store::ini::write(&self.root, &file, &key, &value) {
                eprintln!("slot: {file}: {e}");
            }
        }
        if let Some(cheats) = self.app.take_cheats_changed() {
            if let Some(emu) = &self.emu {
                emu.set_cheats(crate::cheats::for_core(&cheats));
            }
            if let Some(cart) = self.app.seated_cart() {
                crate::cheats::write_enabled(&self.root, cart.platform, &cart.stem, &cheats);
            }
        }
        if let Some(on) = self.app.take_colour_correction() {
            if let Some((key, value)) =
                crate::core::colour_option(self.app.core(), self.app.playing_platform(), on)
            {
                if let Some(emu) = &self.emu {
                    emu.set_option(key, value);
                    recoloured = true;
                }
            }
        }
        if recoloured && self.held() && !self.app.link_active() {
            if let Some(emu) = &self.emu {
                emu.refresh();
            }
        }
        if let Some(emu) = &self.emu {
            for notice in emu.take_cheevos() {
                self.app.on_cheevo(&notice);
            }
            if let Some(disc) = self.app.take_disc() {
                emu.set_disk(disc);
            }
            if self.app.take_softcore() {
                emu.cheevos_softcore();
            }
            self.app.set_disks(emu.disk_count(), emu.disk_index());
        }
        let counted = self
            .emu
            .as_ref()
            .map(|emu| (emu.frames_run(), emu.core_fps()));
        let line = self.fps.line(self.app.show_fps(), counted, self.app.now());
        self.app.set_fps_text(line);
        if let Some((stem, serial)) = self.app.take_link_reload() {
            self.reload_for_link(&stem, serial);
        }
        if self.app.take_restart_core() {
            self.restart_core();
        }
        if self.app.link_active() {
            if let Some(fail) = self.emu.as_ref().and_then(EmuHandle::netplay_fail) {
                self.bridge_link(|app| app.netplay_refused(fail));
            } else if self.emu.as_ref().is_some_and(EmuHandle::bios_mismatch) {
                self.bridge_link(|app| app.bios_mismatch());
            } else if self.emu.as_ref().is_some_and(EmuHandle::peer_ended) {
                self.bridge_link(|app| app.peer_ended());
            } else if self.emu.as_ref().is_some_and(EmuHandle::link_lost) {
                self.app.peer_lost();
            }
        }
        if let Some(sfx) = self.app.take_sfx() {
            self.play_sfx(sfx);
        }
        self.sync_core();
        self.sync_reload();
        if !self.has_core() {
            for action in self.gestures.drop_ff_latch() {
                self.act(action);
            }
        }
        let ready = self.emu.as_ref().is_some_and(EmuHandle::has_published);
        if ready && !self.app.game_ready() {
            launch("first frame shown");
        }
        self.app.set_game_ready(ready);
        self.sync_speed();
        self.sync_rewind_hud();
        self.sync_ff_hud();
        self.sync_rumble();
        self.sync_pad();
        let now = self.app.now();
        self.prefetch.browse(self.app.browsed_rom(), now);
    }

    fn sync_rumble(&mut self) {
        let now = self.app.now();
        if let Some(buzz) = self.app.take_buzz() {
            self.buzz = Some(buzz);
        }
        if self.buzz.is_some_and(|b| now >= b.at + b.ms) {
            self.buzz = None;
        }
        let buzzing = match self.buzz {
            Some(b) if now >= b.at => u16::MAX,
            _ => 0,
        };
        let asked = match &self.emu {
            Some(emu) if self.playing() && self.app.rumble_enabled() => emu.rumble().strength(),
            _ => {
                self.pulse = None;
                return self.rumble(buzzing);
            }
        };
        let want = match (asked, self.pulse) {
            (0, Some((at, strength))) if now.saturating_sub(at) < RUMBLE_MIN_MS => strength,
            (0, _) => {
                self.pulse = None;
                0
            }
            (asked, Some((at, _))) => {
                self.pulse = Some((at, asked));
                if now.saturating_sub(at) < RUMBLE_MAX_MS {
                    asked
                } else {
                    0
                }
            }
            (asked, None) => {
                self.pulse = Some((now, asked));
                asked
            }
        };
        self.rumble(want.max(buzzing));
    }

    fn sync_ff_hud(&mut self) {
        let ff = match (self.actually_fast_forwarding(), self.gestures.ff_latched()) {
            (false, _) => FfState::Off,
            (true, false) => FfState::Held,
            (true, true) => FfState::Latched,
        };
        self.app.set_ff(ff);
    }

    fn sync_rewind_hud(&mut self) {
        let fill = self
            .actually_rewinding()
            .then(|| self.emu.as_ref().map(EmuHandle::rewind_fill))
            .flatten();
        match fill {
            Some(fill) => self.app.show_rewind(fill),
            None => self.app.hide_rewind(),
        }
    }

    fn actually_rewinding(&self) -> bool {
        self.rewinding && self.playing() && self.app.may_rewind()
    }

    fn actually_fast_forwarding(&self) -> bool {
        self.fast && self.playing() && self.app.may_fast_forward()
    }

    fn inserting(&self) -> bool {
        matches!(self.app.phase(), Phase::Inserting { .. })
    }

    fn showing_polaroids(&self) -> bool {
        matches!(self.app.phase(), Phase::Polaroids { .. })
    }

    fn overlaid(&self) -> bool {
        self.showing_polaroids() || self.held()
    }

    fn playing(&self) -> bool {
        matches!(self.app.phase(), Phase::Playing { .. }) && !self.held()
    }

    fn held(&self) -> bool {
        self.app.game_menu_open()
            || self.app.in_game_menu().is_some()
            || self.app.game_page_open()
            || self.app.shutting_down()
    }

    pub fn dozing(&self) -> bool {
        matches!(self.app.phase(), Phase::Doze { .. })
    }

    fn ejecting(&self) -> bool {
        matches!(self.app.phase(), Phase::Ejecting { .. })
    }

    fn sync_speed(&self) {
        if let Some(emu) = &self.emu {
            emu.set_fast_quarters(u32::from(self.app.ff_speed()));
            emu.set_ff_sound(self.app.ff_sound());
            emu.set_runahead(self.app.runahead_in_play());
            emu.set_speed(
                if self.inserting()
                    || self.ejecting()
                    || self.showing_polaroids()
                    || self.dozing()
                    || (self.held() && !self.app.link_active())
                {
                    Speed::Paused
                } else if self.actually_fast_forwarding() {
                    Speed::Fast
                } else {
                    Speed::Normal
                },
            );
            emu.set_rewinding(self.actually_rewinding());
            emu.set_turbo(self.app.turbo());
            emu.set_rewind_recording(self.app.records_rewind());
        }
    }

    fn no_core() -> bool {
        std::env::var_os("SLOT_NO_CORE").is_some_and(|v| v != "0")
    }

    fn sync_core(&mut self) {
        if Self::no_core() {
            return;
        }
        let stem = match self.app.phase() {
            Phase::Shelf => {
                self.emu = None;
                // A hung core's thread is still running it, so slot starts again to be rid of it.
                if crate::emu::abandoned() {
                    self.app.begin_reload();
                }
                return;
            }
            Phase::Inserting { cart, .. } => cart.clone(),
            Phase::Playing { .. } => {
                let died = !self.app.link_reloading()
                    && match &self.emu {
                        Some(e) => e.state() == CoreState::Failed,
                        // A game started again over its menu that would not open.
                        None => self.open_failure.is_some(),
                    };
                if died {
                    let why = self
                        .emu
                        .as_ref()
                        .and_then(EmuHandle::failure)
                        .or_else(|| self.open_failure.take());
                    self.emu = None;
                    self.app.on_core_died();
                    self.app
                        .launch_failed(why.unwrap_or_else(|| "The core stopped".into()));
                }
                return;
            }
            _ => return,
        };
        if self.emu.is_none() {
            if !self.app.may_spawn_core() {
                return;
            }
            let (_, serial) = self.app.link_mode(&stem);
            self.spawn_core(&stem, serial);
        }
        match self.emu.as_ref().map(EmuHandle::state) {
            Some(CoreState::Loading) => {}
            Some(CoreState::Ready) => {
                if let (true, Some(p), Some(emu)) =
                    (self.app.palette_live(), self.app.gb_palette(), &self.emu)
                {
                    emu.set_option("mgba_gb_colors", p.core_name());
                }
                self.app.on_core_ready()
            }
            Some(CoreState::Failed) | None => {
                let why = self
                    .emu
                    .as_ref()
                    .and_then(EmuHandle::failure)
                    .or_else(|| self.open_failure.take());
                self.emu = None;
                self.app.on_core_failed();
                self.app.launch_failed(
                    why.unwrap_or_else(|| "The core stopped before the game started".into()),
                );
            }
        }
    }

    fn spawn_core(&mut self, stem: &str, serial: &'static str) {
        self.open_failure = None;
        let Some((rom, platform, native)) =
            self.app.seated_cart().filter(|c| c.stem == stem).map(|c| {
                (
                    c.rom.clone(),
                    c.platform,
                    crate::pico8::runs_native(&self.root, c),
                )
            })
        else {
            return;
        };
        // Splore is the owner's PICO-8's whichever core the PICO-8 shelf is set to.
        let choice = match native {
            true => slot_store::CoreChoice::Builtin(slot_store::Core::Pico8),
            false => slot_store::core_choice_for_platform(&self.root, stem, platform),
        };
        let core = choice
            .builtin()
            .unwrap_or_else(|| slot_store::Core::default_for(platform));
        launch(&format!("opening {stem} on {}", choice.id()));
        self.app.set_core(core);
        self.app.set_platform(platform);
        self.app
            .set_video_mode(crate::video_mode::video_mode_for(&self.root, stem));
        self.app.set_link_loaded(serial);
        // An eject's state may still be on its way to the card.
        self.app.settle_saves();
        let player = self.app.link_player();
        let account = self.app.cheevos_account();
        let console = crate::cheevos::console_for(platform).filter(|_| player.is_none());
        // A hardcore game starts from power on: no state may be put under it.
        let hardcore = self.app.wants_hardcore() && account.is_some() && console.is_some();
        self.app.set_hardcore_game(hardcore);
        let resume = (!self.app.starting_clean() && !hardcore)
            .then(|| persist::read_resume(&self.root, platform, core, stem))
            .flatten();
        launch("resume state read");
        let palette = crate::core::palette_for(self.app.gb_palette(), platform, &rom, player);
        self.app.set_palette_live(palette.is_some());
        let opened = match &choice {
            slot_store::CoreChoice::Custom(custom) => {
                crate::core::open_custom_core(&self.root, custom, platform)
            }
            slot_store::CoreChoice::Builtin(c) => open_core(
                &self.root,
                *c,
                platform,
                serial,
                self.app.colour_correction_for(platform),
                palette,
                player,
            ),
        };
        self.app.set_named_core(opened.named);
        launch("core opened");
        if cfg!(feature = "device") && !opened.named {
            // Its log line says why. The cart comes out with the alert of a game that would not
            // open, where a test pattern and a tone made it look as if the game ran.
            self.open_failure = Some(match &choice {
                slot_store::CoreChoice::Custom(c) => format!(
                    "The custom core {} could not be opened from {}/{}",
                    c.name,
                    slot_store::CORES_DIR,
                    c.file
                ),
                slot_store::CoreChoice::Builtin(_) => format!(
                    "The {} core is missing or broken. Download it again from Cores in the menu.",
                    choice.name()
                ),
            });
            return;
        }
        // The last game's patched copy goes before this game's is made.
        self.patched = None;
        let mut rom = rom;
        match crate::patch::prepare(&rom, platform) {
            Ok(Some(patched)) => {
                rom = patched.path.clone();
                self.patched = Some(patched);
            }
            Ok(None) => {}
            Err(e) => {
                self.open_failure = Some(e.to_string());
                return;
            }
        }
        launch("patch");
        let (sav, sav_unread) = match persist::read_sav(&self.root, platform, stem) {
            Ok(sav) => (sav, false),
            Err(e) => {
                eprintln!("slot: save: {stem}'s could not be read, it will not be written: {e}");
                (None, true)
            }
        };
        if let Some(sav) = &sav {
            crate::save_backups::keep(&self.root, platform, stem, sav);
        }
        launch("save read");
        let ring = self.sink.ring();
        let emu = match player.filter(|_| platform.spec().link) {
            Some(p) => EmuHandle::spawn_linked(opened.core, rom, ring, sav, resume, p),
            None => EmuHandle::spawn(opened.core, rom, ring, sav, resume),
        };
        emu.set_volume(self.app.output_volume());
        emu.set_driven(self.driven);
        if sav_unread {
            emu.refuse_save_ram();
        }
        if let (Some(console), Some(account)) = (console, account) {
            emu.start_cheevos(crate::cheevos::Start {
                account,
                console,
                http: crate::cheevos::http(&self.root),
                hardcore,
            });
        }
        // Hardcore allows no cheats; a linked game has a second machine that would not have them.
        let cheats = match hardcore || player.is_some() {
            true => Vec::new(),
            false => crate::cheats::load(&self.root, platform, stem),
        };
        if cheats.iter().any(|c| c.enabled) {
            emu.set_cheats(crate::cheats::for_core(&cheats));
        }
        self.app.set_cheats(cheats);
        self.app.set_snapshot(Box::new(emu.snapshot()));
        self.emu = Some(emu);
    }

    fn reload_for_link(&mut self, stem: &str, serial: &'static str) {
        eprintln!("slot: link: loading {stem} again with gpsp_serial={serial}");
        if self.emu.is_some() {
            self.app.flush_resume();
        }
        self.emu = None;
        self.spawn_core(stem, serial);
    }

    /// Starts the game again from power on, as a save put back is read when a game loads. What
    /// the running core holds is dropped without being written, or it would undo the restore.
    fn restart_core(&mut self) {
        let Some(stem) = self.app.seated_cart().map(|c| c.stem.clone()) else {
            return;
        };
        self.emu = None;
        let (_, serial) = self.app.link_mode(&stem);
        self.spawn_core(&stem, serial);
    }

    fn sync_reload(&mut self) {
        if !self.app.link_reloading() {
            return;
        }
        match self.emu.as_ref().map(EmuHandle::state) {
            Some(CoreState::Loading) => {}
            Some(CoreState::Ready) => {
                self.app.link_reload_done();
            }
            Some(CoreState::Failed) | None => {
                self.emu = None;
                self.app.link_reload_failed();
                if let Some((stem, serial)) = self.app.take_link_reload() {
                    self.reload_for_link(&stem, serial);
                }
            }
        }
    }
}

pub(crate) fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SLOT_TRACE").is_some())
}

fn launch(step: &str) {
    eprintln!("slot: launch: {step} at {:.1} ms", crate::boot_time::ms());
}
