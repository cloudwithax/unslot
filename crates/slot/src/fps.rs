//! The FPS counter's numbers: frames the core ran, counted over about half a second at a time.

use slot_input::Millis;

/// How often the counter is re-read, so it is steady enough to read.
const EVERY_MS: Millis = 500;

#[derive(Default)]
pub struct Meter {
    /// When the count was last taken, and the frames run by then.
    last: Option<(Millis, u64)>,
    line: Option<String>,
}

impl Meter {
    /// The line to show at `now`, given the core's total frames run so far and the rate it aims
    /// for, or none when the counter is off or there is no core to count. It reads the count
    /// again only every half second, and does nothing at all while off.
    pub fn line(&mut self, on: bool, frames: Option<(u64, f64)>, now: Millis) -> Option<String> {
        let Some((frames, target)) = frames.filter(|_| on) else {
            *self = Meter::default();
            return None;
        };
        match self.last {
            None => self.last = Some((now, frames)),
            Some((then, before)) if now.saturating_sub(then) >= EVERY_MS => {
                let secs = (now - then) as f64 / 1000.0;
                let fps = frames.saturating_sub(before) as f64 / secs;
                self.line = Some(text(fps, target));
                self.last = Some((now, frames));
            }
            Some(_) => {}
        }
        self.line.clone()
    }
}

/// "59.9 / 60": the rate reached, and the one the core aims for.
pub fn text(fps: f64, target: f64) -> String {
    let aim = format!("{target:.1}");
    let aim = aim.strip_suffix(".0").unwrap_or(&aim);
    format!("{fps:.1} / {aim}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_nothing_while_off() {
        let mut m = Meter::default();
        assert_eq!(m.line(false, Some((0, 60.0)), 0), None);
        assert_eq!(m.line(false, Some((600, 60.0)), 1000), None);
    }

    #[test]
    fn it_counts_frames_over_half_a_second() {
        let mut m = Meter::default();
        assert_eq!(m.line(true, Some((0, 60.0)), 0), None);
        assert_eq!(m.line(true, Some((10, 60.0)), 200), None);
        assert_eq!(
            m.line(true, Some((30, 60.0)), 500).as_deref(),
            Some("60.0 / 60")
        );
        // Not read again until another half second has passed.
        assert_eq!(
            m.line(true, Some((40, 60.0)), 700).as_deref(),
            Some("60.0 / 60")
        );
        assert_eq!(
            m.line(true, Some((90, 60.0)), 1000).as_deref(),
            Some("120.0 / 60")
        );
    }

    #[test]
    fn the_target_keeps_its_decimals_only_when_it_has_them() {
        assert_eq!(text(59.7, 59.7275), "59.7 / 59.7");
        assert_eq!(text(50.0, 50.0), "50.0 / 50");
    }

    #[test]
    fn turning_it_off_starts_the_count_afresh() {
        let mut m = Meter::default();
        m.line(true, Some((0, 60.0)), 0);
        m.line(true, Some((30, 60.0)), 500);
        assert_eq!(m.line(false, Some((60, 60.0)), 600), None);
        assert_eq!(m.line(true, Some((60, 60.0)), 700), None);
    }
}
