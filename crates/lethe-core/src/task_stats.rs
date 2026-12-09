//! Task manager numbers (FR-TAB-15). Pure logic: the caller passes CPU time and `Instant`s.

use std::{collections::HashMap, time::Instant};

/// CPU use of a process between two samples, as a percentage of one core.
#[derive(Debug, Default)]
pub struct CpuMeter {
    previous: HashMap<i32, (u64, Instant)>,
}

impl CpuMeter {
    /// `None` on the first sample of a process, when there is nothing to compare with.
    pub fn percent(&mut self, pid: i32, cpu_ns: u64, now: Instant) -> Option<u32> {
        let (before_ns, before) = self.previous.insert(pid, (cpu_ns, now))?;
        let wall = now.saturating_duration_since(before).as_nanos();
        if wall == 0 {
            return None;
        }
        let used = u128::from(cpu_ns.saturating_sub(before_ns));
        Some(u32::try_from(used * 100 / wall).unwrap_or(u32::MAX))
    }

    /// Forget processes that are gone, so the map does not grow for ever.
    pub fn retain(&mut self, alive: &[i32]) {
        self.previous.retain(|pid, _| alive.contains(pid));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn cpu_percent_needs_two_samples() {
        let mut meter = CpuMeter::default();
        let start = Instant::now();
        assert_eq!(meter.percent(7, 1_000_000, start), None);
        let later = start + Duration::from_secs(2);
        assert_eq!(meter.percent(7, 501_000_000, later), Some(25));
        meter.retain(&[]);
        assert_eq!(meter.percent(7, 501_000_000, later), None);
    }
}
