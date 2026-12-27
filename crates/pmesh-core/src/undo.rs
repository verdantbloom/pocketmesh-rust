/// Memory that the history may hold.
const BUDGET: usize = 256 << 20;

/// A state worth going back to.
pub trait Snapshot: Clone {
    /// Memory that this state needs and `newer` does not share, in bytes.
    fn bytes_beyond(&self, newer: &Self) -> usize;
}

struct Step<S> {
    label: &'static str,
    state: S,
    bytes: usize,
}

/// Whole states, which share whatever did not change. Forgets the oldest ones when it grows too large.
pub struct History<S> {
    past: Vec<Step<S>>,
    future: Vec<Step<S>>,
    budget: usize,
}

impl<S: Snapshot> Default for History<S> {
    fn default() -> Self {
        Self::with_budget(BUDGET)
    }
}

impl<S: Snapshot> History<S> {
    pub fn with_budget(budget: usize) -> Self {
        Self { past: vec![], future: vec![], budget }
    }

    /// Adds the state from before a change.
    pub fn record(&mut self, label: &'static str, before: S, now: &S) {
        self.future.clear();
        let bytes = before.bytes_beyond(now);
        self.past.push(Step { label, state: before, bytes });
        let mut total: usize = self.past.iter().map(|s| s.bytes).sum();
        // The latest step always stays.
        let mut drop = 0;
        while total > self.budget && drop + 1 < self.past.len() {
            total -= self.past[drop].bytes;
            drop += 1;
        }
        self.past.drain(..drop);
    }

    /// Goes back one step and gives its name.
    pub fn undo(&mut self, now: &mut S) -> Option<&'static str> {
        Self::go(&mut self.past, &mut self.future, now)
    }

    pub fn redo(&mut self, now: &mut S) -> Option<&'static str> {
        Self::go(&mut self.future, &mut self.past, now)
    }

    fn go(from: &mut Vec<Step<S>>, to: &mut Vec<Step<S>>, now: &mut S) -> Option<&'static str> {
        let step = from.pop()?;
        let state = std::mem::replace(now, step.state);
        let bytes = state.bytes_beyond(now);
        to.push(Step { label: step.label, state, bytes });
        Some(step.label)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct S(usize);
    impl Snapshot for S {
        fn bytes_beyond(&self, _: &Self) -> usize {
            10
        }
    }

    #[test]
    fn the_oldest_steps_go_first() {
        let mut h = History::with_budget(30);
        for i in 0..10 {
            h.record("step", S(i), &S(i + 1));
        }
        let mut now = S(10);
        while h.undo(&mut now).is_some() {}
        assert_eq!(now, S(7));
        while h.redo(&mut now).is_some() {}
        assert_eq!(now, S(10));
    }
}
