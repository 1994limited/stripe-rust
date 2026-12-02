//! Port of `Stripe\Util\CaseInsensitiveArray`: a string-keyed map whose keys
//! are case-insensitive, used for HTTP headers.

use indexmap::IndexMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaseInsensitiveArray {
    container: IndexMap<String, String>,
}

impl CaseInsensitiveArray {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_pairs<K: AsRef<str>, V: Into<String>>(initial: impl IntoIterator<Item = (K, V)>) -> Self {
        let mut c = Self::new();
        for (k, v) in initial {
            c.set(k.as_ref(), v);
        }
        c
    }

    pub fn count(&self) -> usize {
        self.container.len()
    }
    pub fn len(&self) -> usize {
        self.container.len()
    }
    pub fn is_empty(&self) -> bool {
        self.container.is_empty()
    }

    /// Iterates over `(lowercased key, value)` pairs.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.container.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn set(&mut self, offset: &str, value: impl Into<String>) {
        self.container.insert(offset.to_lowercase(), value.into());
    }

    pub fn exists(&self, offset: &str) -> bool {
        self.container.contains_key(&offset.to_lowercase())
    }

    pub fn unset(&mut self, offset: &str) {
        self.container.shift_remove(&offset.to_lowercase());
    }

    pub fn get(&self, offset: &str) -> Option<&str> {
        self.container.get(&offset.to_lowercase()).map(String::as_str)
    }
}

impl<K: AsRef<str>, V: Into<String>> FromIterator<(K, V)> for CaseInsensitiveArray {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Self::from_pairs(iter)
    }
}
