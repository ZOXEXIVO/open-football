/// Append only when the value is not already present. Event contexts
/// accumulate evidence from several gates, and duplicate evidence would
/// be rendered twice.
pub(crate) trait PushUnique<T> {
    fn push_unique(&mut self, value: T);

    fn extend_unique(&mut self, values: impl IntoIterator<Item = T>) {
        for value in values {
            self.push_unique(value);
        }
    }
}

impl<T: PartialEq> PushUnique<T> for Vec<T> {
    fn push_unique(&mut self, value: T) {
        if !self.contains(&value) {
            self.push(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_unique_keeps_each_value_once() {
        let mut values = vec![1, 2];
        values.push_unique(2);
        values.push_unique(3);
        assert_eq!(values, vec![1, 2, 3]);
    }
}
