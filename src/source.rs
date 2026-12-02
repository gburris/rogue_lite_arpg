use bevy::prelude::*;

use crate::interval::Spread;

/// How far an action or motion source reaches: the farthest target distance at which an AI holder
/// starts it, and the radius of effects that read it, such as a rally, a bite or a breath.
#[derive(Component, Clone, Copy, Debug, Deref)]
pub struct Reach(pub f32);

/// A wait after each use of an action or motion source before the next use can start, measured in
/// virtual time. The source's owner decides when a use starts the wait.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Cooldown {
    seconds: f32,
    jitter: Spread,
    ready_at: f32,
}

impl Cooldown {
    /// Waits `seconds` after each use.
    pub fn new(seconds: f32) -> Self {
        Self {
            seconds,
            ..Self::default()
        }
    }

    /// Varies each wait by up to `jitter` seconds either way, so cooldowns started together do not
    /// stay in sync.
    pub fn with_jitter(self, jitter: f32) -> Self {
        Self {
            jitter: Spread::new(jitter),
            ..self
        }
    }

    /// Seconds left at virtual time `now` before the next use can start.
    pub fn remaining_seconds(&self, now: f32) -> f32 {
        (self.ready_at - now).max(0.0)
    }

    /// The length of each wait before jitter.
    #[cfg(feature = "dev")]
    pub fn seconds(&self) -> f32 {
        self.seconds
    }

    /// The share of the wait left at virtual time `now`, from 1 just after a use to 0 once ready.
    /// A wait lengthened by jitter or a lock-out counts as full until it shortens past `seconds`.
    #[cfg(feature = "dev")]
    pub fn fraction_remaining(&self, now: f32) -> f32 {
        let remaining_seconds = self.remaining_seconds(now);
        if remaining_seconds <= 0.0 {
            return 0.0;
        }
        if self.seconds <= 0.0 {
            return 1.0;
        }
        (remaining_seconds / self.seconds).min(1.0)
    }

    /// Whether the wait is over at virtual time `now`.
    pub fn is_ready(&self, now: f32) -> bool {
        now >= self.ready_at
    }

    /// Starts a wait at virtual time `now`.
    pub fn start(&mut self, now: f32) {
        let offset = self.jitter.pick_random_value();
        self.ready_at = now + (self.seconds + offset).max(0.0);
    }

    /// Delays readiness until at least `seconds` after `now`, keeping any longer wait.
    pub fn lock_out(&mut self, now: f32, seconds: f32) {
        self.ready_at = self.ready_at.max(now + seconds);
    }
}
