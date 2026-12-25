//! Turns the times of the capture clock into times in the recording.

/// Seconds on the host clock in, seconds in the recording out. Paused time is
/// not part of the recording.
#[derive(Clone, Debug, Default)]
pub struct Timeline {
    start: Option<f64>,
    paused_at: Option<f64>,
    paused: f64,
}

impl Timeline {
    pub fn start(&mut self, now: f64) {
        self.start.get_or_insert(now);
    }

    pub fn is_started(&self) -> bool {
        self.start.is_some()
    }

    pub fn pause(&mut self, now: f64) {
        self.paused_at.get_or_insert(now);
    }

    pub fn resume(&mut self, now: f64) {
        if let Some(at) = self.paused_at.take() {
            self.paused += (now - at).max(0.0);
        }
    }

    /// The place in the recording, or `None` for anything that must not be in it.
    pub fn place(&self, time: f64) -> Option<f64> {
        let start = self.start?;
        if self.paused_at.is_some_and(|at| time >= at) {
            return None;
        }
        let place = time - start - self.paused;
        (place >= 0.0).then_some(place)
    }

    pub fn length(&self, now: f64) -> f64 {
        let end = self.paused_at.unwrap_or(now);
        self.start.map_or(0.0, |start| (end - start - self.paused).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paused_time_is_left_out() {
        let mut t = Timeline::default();
        assert_eq!(t.place(5.0), None);
        t.start(10.0);
        assert_eq!(t.place(9.0), None);
        assert_eq!(t.place(12.0), Some(2.0));
        t.pause(13.0);
        assert_eq!(t.place(14.0), None);
        // Late data from before the pause still belongs.
        assert_eq!(t.place(12.9), Some(12.9 - 10.0));
        assert_eq!(t.length(20.0), 3.0);
        t.resume(20.0);
        assert_eq!(t.place(21.0), Some(4.0));
        t.pause(22.0);
        t.resume(24.0);
        assert_eq!(t.length(25.0), 6.0);
    }
}
