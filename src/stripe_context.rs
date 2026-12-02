//! Port of `Stripe\StripeContext`.

use crate::error::{Error, Result};
use crate::stripe::IntoOptString;
use crate::value::Value;
use std::fmt;

/// An immutable container and convenience methods for interacting with the
/// `Stripe-Context` header. All methods return a new instance.
///
/// You can use it whenever you're initializing a `StripeClient` or sending
/// `stripe_context` with a request. It's also found in the
/// `EventNotification.context` property.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct StripeContext {
    segments: Vec<String>,
}

impl StripeContext {
    /// Creates a new context with the given segments. Pass `()` or `None`
    /// for PHP's omitted/`null` argument.
    pub fn new(segments: impl IntoSegments) -> Self {
        StripeContext { segments: segments.into_segments() }
    }

    /// Returns a new context with the given segment added to the end.
    /// A `null` segment (`()` or `None`) is an `Error::InvalidArgument`.
    pub fn push(&self, segment: impl IntoOptString) -> Result<StripeContext> {
        let Some(segment) = segment.into_opt_string() else {
            return Err(Error::invalid_argument("segment cannot be null"));
        };
        let mut segments = self.segments.clone();
        segments.push(segment);
        Ok(StripeContext { segments })
    }

    /// Returns a new context with the last segment removed.
    pub fn pop(&self) -> Result<StripeContext> {
        if self.segments.is_empty() {
            return Err(Error::bad_method_call("Cannot pop from an empty context"));
        }
        Ok(StripeContext { segments: self.segments[..self.segments.len() - 1].to_vec() })
    }

    /// Parses a context string (segments separated by `/`). `null` and the
    /// empty string give an empty context.
    pub fn parse(context_str: impl IntoOptString) -> StripeContext {
        match context_str.into_opt_string() {
            None => StripeContext::default(),
            Some(s) if s.is_empty() => StripeContext::default(),
            Some(s) => StripeContext { segments: s.split('/').map(String::from).collect() },
        }
    }

    /// The segments of the context.
    pub fn get_segments(&self) -> &[String] {
        &self.segments
    }
}

/// Joins the segments with `/` (PHP `__toString`).
impl fmt::Display for StripeContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.segments.join("/"))
    }
}

/// A context used as a `stripe_context` option is sent as its string form.
impl From<StripeContext> for Value {
    fn from(c: StripeContext) -> Value {
        Value::String(c.to_string())
    }
}
impl From<&StripeContext> for Value {
    fn from(c: &StripeContext) -> Value {
        Value::String(c.to_string())
    }
}

/// Accepted by [`StripeContext::new`]: a list of segments, or `()`/`None`.
pub trait IntoSegments {
    fn into_segments(self) -> Vec<String>;
}
impl IntoSegments for () {
    fn into_segments(self) -> Vec<String> {
        Vec::new()
    }
}
impl<T: IntoSegments> IntoSegments for Option<T> {
    fn into_segments(self) -> Vec<String> {
        self.map(IntoSegments::into_segments).unwrap_or_default()
    }
}
impl<S: Into<String>> IntoSegments for Vec<S> {
    fn into_segments(self) -> Vec<String> {
        self.into_iter().map(Into::into).collect()
    }
}
impl<S: Into<String>, const N: usize> IntoSegments for [S; N] {
    fn into_segments(self) -> Vec<String> {
        self.into_iter().map(Into::into).collect()
    }
}
impl<S: Clone + Into<String>> IntoSegments for &[S] {
    fn into_segments(self) -> Vec<String> {
        self.iter().cloned().map(Into::into).collect()
    }
}
