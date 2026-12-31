#![forbid(unsafe_code)]
//! Display-only cursor motion. No timers, allocations or input buffering.
use std::time::{Duration, Instant};
type Pixel = (i32, i32);

#[derive(Default)]
pub struct Glide {
    target: Option<Pixel>,
    flight: Option<Flight>,
}
struct Flight {
    origin: (f32, f32),
    started: Instant,
    duration: Duration,
}
impl Glide {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn moving(&self) -> bool {
        self.flight.is_some()
    }

    fn sample(&mut self, now: Instant) -> (f32, f32) {
        let (x, y) = self.target.unwrap_or_default();
        let end = (x as f32, y as f32);
        let Some(f) = &self.flight else { return end };
        let elapsed = now.saturating_duration_since(f.started);
        if elapsed >= f.duration {
            self.flight = None;
            return end;
        }
        let u = elapsed.as_secs_f32() / f.duration.as_secs_f32();
        // Hermite interpolation with zero endpoint velocities.
        let mix = u * u * (3.0 - 2.0 * u);
        let axis = |from: f32, to: f32| from + mix * (to - from);
        (axis(f.origin.0, end.0), axis(f.origin.1, end.1))
    }

    pub fn update(&mut self, pixel: Pixel, ms: u16, now: Instant) -> Pixel {
        if ms == 0 || self.target.is_none() {
            self.flight = None;
            self.target = Some(pixel);
            return pixel;
        }
        // A second key press redirects the same flight from its current position.
        let (x, y) = self.sample(now);
        if self.target != Some(pixel) {
            self.flight = Some(Flight {
                origin: (x, y),
                started: now,
                duration: Duration::from_millis(ms.into()),
            });
            self.target = Some(pixel)
        }
        (x.round() as i32, y.round() as i32)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn newline_and_rapid_navigation() {
        let mut g = Glide::default();
        let at = Instant::now();
        let t = |ms| at + Duration::from_millis(ms);
        assert_eq!(g.update((200, 0), 90, at), (200, 0));
        assert_eq!(g.update((0, 20), 90, at), (200, 0));
        assert_eq!(g.update((0, 20), 90, t(45)), (100, 10));
        assert_eq!(g.update((40, 60), 90, t(45)), (100, 10));
        assert_eq!(g.update((40, 60), 90, t(90)), (70, 35));
        assert!(g.moving());
        assert_eq!(g.update((40, 60), 90, t(135)), (40, 60));
        assert!(!g.moving());
    }
    #[test]
    fn disabled_or_new_pane_snaps() {
        let mut g = Glide::default();
        let at = Instant::now();
        g.update((0, 0), 90, at);
        g.update((400, 100), 90, at);
        assert_eq!(g.update((10, 20), 0, at), (10, 20));
        assert!(!g.moving());
        g.reset();
        assert_eq!(g.update((30, 60), 90, at), (30, 60));
        assert!(!g.moving());
    }
}
