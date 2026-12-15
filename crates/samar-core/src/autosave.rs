use std::time::{Duration, Instant};

/// Debounce automatického ukládání: uloží se, až když se po poslední úpravě
/// `delay` nic nezměnilo. Čas dodává volající, takže jde testovat bez čekání.
#[derive(Debug, Clone, Copy)]
pub struct Autosave {
    delay: Duration,
    last_edit: Option<Instant>,
}

impl Autosave {
    pub const fn new(delay: Duration) -> Self {
        Self {
            delay,
            last_edit: None,
        }
    }

    /// Změní prodlevu; rozpracované čekání zůstane.
    pub fn set_delay(&mut self, delay: Duration) {
        self.delay = delay;
    }

    /// Zaznamená úpravu a odloží uložení.
    pub fn touch(&mut self, now: Instant) {
        self.last_edit = Some(now);
    }

    /// Čeká se na uložení?
    pub const fn is_pending(&self) -> bool {
        self.last_edit.is_some()
    }

    /// Je čas uložit? Po úpravě, na kterou už uplynulo `delay`.
    pub fn is_due(&self, now: Instant) -> bool {
        self.last_edit
            .is_some_and(|last| now.saturating_duration_since(last) >= self.delay)
    }

    /// Uloženo (nebo zahozeno): nic se nečeká.
    pub fn clear(&mut self) {
        self.last_edit = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_quiet_period_and_resets_on_each_edit() {
        let start = Instant::now();
        let mut autosave = Autosave::new(Duration::from_secs(1));
        assert!(!autosave.is_pending() && !autosave.is_due(start));

        autosave.touch(start);
        assert!(autosave.is_pending());
        assert!(!autosave.is_due(start + Duration::from_millis(999)));
        autosave.touch(start + Duration::from_millis(900));
        assert!(!autosave.is_due(start + Duration::from_millis(1500)));
        assert!(autosave.is_due(start + Duration::from_millis(1900)));

        autosave.clear();
        assert!(!autosave.is_pending() && !autosave.is_due(start + Duration::from_secs(60)));
    }
}
