//! How much to send. OBS sends the same whatever becomes of it, so this looks at how much of it
//! gets lost on the way, and says when to send less or may again send more.
use std::time::{Duration, Instant};

/// Below this a picture is no longer worth having.
const LEAST: u32 = 800;
const TOO_MUCH: f32 = 0.06;
const HARDLY: f32 = 0.015;
const LESS_AFTER: Duration = Duration::from_secs(3);
const MORE_AFTER: Duration = Duration::from_secs(8);

pub struct Rate {
    most: u32,
    now: u32,
    since: Instant,
}

impl Rate {
    pub fn new(most: u32, now: Instant) -> Rate {
        Rate { most, now: most, since: now }
    }

    /// Told what part each who watches misses. The new rate, when it is another one.
    /// The upload everyone shares goes by most of them: one whose own connection is poor
    /// doesn't make it worse for the rest.
    pub fn look(&mut self, losses: &mut [f32], now: Instant) -> Option<u32> {
        if losses.is_empty() {
            return None;
        }
        losses.sort_by(f32::total_cmp);
        let middle = losses[(losses.len() - 1) / 2];
        let next = if middle > TOO_MUCH && now - self.since >= LESS_AFTER {
            // By as much as was lost and some, so that what waits on the way gets through.
            (self.now as f32 * (0.95 - middle).clamp(0.5, 0.85)) as u32
        } else if middle < HARDLY && now - self.since >= MORE_AFTER {
            self.now + self.now / 10
        } else {
            return None;
        };
        self.since = now;
        let next = next.clamp(LEAST.min(self.most), self.most);
        (next != self.now).then(|| {
            self.now = next;
            next
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn less_when_most_of_them_miss_much_and_more_again_later() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut r = Rate::new(8000, start);
        assert_eq!(r.look(&mut [0.3], at(1)), None);
        assert_eq!(r.look(&mut [0.3], at(3)), Some(5200));
        assert_eq!(r.look(&mut [0.3], at(4)), None);
        // One of three has a poor connection of their own.
        assert_eq!(r.look(&mut [0.0, 0.4, 0.0], at(10)), None);
        assert_eq!(r.look(&mut [0.0, 0.4, 0.0], at(11)), Some(5720));
        assert_eq!(r.look(&mut [], at(100)), None);
        for s in 0..20 {
            r.look(&mut [0.0], at(200 + s * 10));
        }
        assert_eq!(r.now, 8000);
        for s in 0..40 {
            r.look(&mut [0.9], at(1000 + s * 10));
        }
        assert_eq!(r.now, LEAST);
        assert_eq!(Rate::new(500, start).look(&mut [0.9], at(10)), None);
    }
}
