//! Each worker records the phases of its current match independently.

#[derive(Clone, Copy)]
pub enum MatchPhase {
    TickContext,
    Ball,
    Players,
    Events,
    Tactics,
    Coaching,
    Movement,
}

#[cfg(not(feature = "profile-match"))]
pub struct MatchProfiler;

#[cfg(not(feature = "profile-match"))]
impl MatchProfiler {
    #[inline]
    pub fn start(_: MatchPhase) -> Self {
        Self
    }

    #[inline]
    pub fn finish(self) {}

    #[inline]
    pub fn report() {}
}

#[cfg(all(test, not(feature = "profile-match")))]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn disabled_match_timer_has_no_state() {
        assert_eq!(size_of::<MatchProfiler>(), 0);
        MatchProfiler::start(MatchPhase::Players).finish();
        MatchProfiler::report();
    }
}

#[cfg(feature = "profile-match")]
pub use timing::MatchProfiler;

#[cfg(feature = "profile-match")]
mod timing {
    use super::MatchPhase;
    use std::cell::RefCell;
    use std::time::Instant;

    impl MatchPhase {
        const ALL: [Self; 7] = [
            Self::TickContext,
            Self::Ball,
            Self::Players,
            Self::Events,
            Self::Tactics,
            Self::Coaching,
            Self::Movement,
        ];

        fn name(self) -> &'static str {
            match self {
                Self::TickContext => "Update tick context",
                Self::Ball => "Ball and set pieces",
                Self::Players => "Player decisions",
                Self::Events => "Dispatch events and reset",
                Self::Tactics => "Refresh tactics",
                Self::Coaching => "Coach decisions",
                Self::Movement => "Movement between full ticks",
            }
        }
    }

    thread_local! {
        static TIMES: RefCell<[u64; MatchPhase::ALL.len()]> =
            const { RefCell::new([0; MatchPhase::ALL.len()]) };
    }

    pub struct MatchProfiler {
        phase: MatchPhase,
        started: Instant,
    }

    impl MatchProfiler {
        #[inline]
        pub fn start(phase: MatchPhase) -> Self {
            Self {
                phase,
                started: Instant::now(),
            }
        }

        #[inline]
        pub fn finish(self) {
            let elapsed = self.started.elapsed().as_nanos() as u64;
            TIMES.with_borrow_mut(|times| times[self.phase as usize] += elapsed);
        }

        pub fn report() {
            let times = TIMES.take();
            let total: u64 = times.iter().sum();
            if total == 0 {
                return;
            }
            eprintln!("\n[profile-match] tick phases {:.2} ms", total as f64 / 1e6);
            eprintln!("{:<30} {:>10} {:>8}", "Phase", "Time (ms)", "Share");
            for phase in MatchPhase::ALL {
                let elapsed = times[phase as usize];
                if elapsed > 0 {
                    eprintln!(
                        "{:<30} {:>10.2} {:>7.1}%",
                        phase.name(),
                        elapsed as f64 / 1e6,
                        elapsed as f64 / total as f64 * 100.0,
                    );
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn match_phases_have_unique_names_and_reset_between_reports() {
            for (index, phase) in MatchPhase::ALL.into_iter().enumerate() {
                assert_eq!(phase as usize, index);
                assert!(
                    MatchPhase::ALL[..index]
                        .iter()
                        .all(|other| other.name() != phase.name())
                );
            }
            TIMES.with_borrow_mut(|times| times.fill(1_000_000));
            let timer = MatchProfiler::start(MatchPhase::Players);
            timer.finish();
            MatchProfiler::report();
            assert_eq!(TIMES.take(), [0; MatchPhase::ALL.len()]);
        }
    }
}
