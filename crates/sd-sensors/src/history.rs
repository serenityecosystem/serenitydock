//! Fixed-size history for small graphs. Never allocates after creation.

#[derive(Debug, Clone)]
pub struct History<const N: usize> {
    values: [f32; N],
    len: usize,
    head: usize,
}

impl<const N: usize> Default for History<N> {
    fn default() -> Self {
        History {
            values: [0.0; N],
            len: 0,
            head: 0,
        }
    }
}

impl<const N: usize> History<N> {
    /// Append a value; `None` (sensor gone) is not stored.
    pub fn push(&mut self, value: Option<f32>) {
        let Some(v) = value.filter(|v| v.is_finite()) else {
            return;
        };
        if N == 0 {
            return;
        }
        self.values[self.head] = v;
        self.head = (self.head + 1) % N;
        self.len = (self.len + 1).min(N);
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Oldest first.
    pub fn iter(&self) -> impl Iterator<Item = f32> + '_ {
        let start = (self.head + N - self.len) % N.max(1);
        (0..self.len).map(move |i| self.values[(start + i) % N])
    }

    pub fn max(&self) -> Option<f32> {
        self.iter().reduce(f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_n_in_order() {
        let mut h = History::<3>::default();
        assert!(h.is_empty());
        for v in 1..=5 {
            h.push(Some(v as f32));
        }
        assert_eq!(h.iter().collect::<Vec<_>>(), vec![3.0, 4.0, 5.0]);
        assert_eq!(h.len(), 3);
        assert_eq!(h.max(), Some(5.0));
    }

    #[test]
    fn ignores_missing_and_non_finite() {
        let mut h = History::<4>::default();
        h.push(None);
        h.push(Some(f32::NAN));
        h.push(Some(1.0));
        assert_eq!(h.iter().collect::<Vec<_>>(), vec![1.0]);
    }
}
