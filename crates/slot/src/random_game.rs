//! Picking a game at random for the player, never the one picked just before.

/// A small generator, enough to choose among a card's games; seeded from the clock on the
/// handheld and by the test in a test.
pub struct RandomGame {
    state: u64,
}

impl RandomGame {
    pub fn new(seed: u64) -> Self {
        // xorshift never leaves zero.
        RandomGame { state: seed | 1 }
    }

    fn next(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// An index into `n` choices, other than `avoid` unless that is the only one.
    pub fn pick(&mut self, n: usize, avoid: Option<usize>) -> Option<usize> {
        let avoid = avoid.filter(|&a| a < n && n > 1);
        let mut i = (self.next() % (n - usize::from(avoid.is_some())).max(1) as u64) as usize;
        if avoid.is_some_and(|a| i >= a) {
            i += 1;
        }
        (i < n).then_some(i)
    }
}
