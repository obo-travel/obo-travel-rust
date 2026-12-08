//! Tolerant reading of result fields.
//!
//! The result types of this crate read every field through [`field`]: a
//! value whose JSON type does not fit the field (a string where a number was
//! expected, an object where a list was expected) leaves the field at its
//! default (`None`, an empty list or map) instead of failing the whole
//! result. A whole number written as `3.0` still reads into an integer field.
//!
//! You can use the same helper on your own types, for example with
//! [`ToolResult::decode`](crate::ToolResult::decode):
//!
//! ```
//! use serde::Deserialize;
//!
//! #[derive(Debug, Default, Deserialize)]
//! #[serde(default)]
//! struct MyIdeas {
//!     #[serde(deserialize_with = "obo_travel::lenient::field")]
//!     theme: Option<String>,
//!     #[serde(deserialize_with = "obo_travel::lenient::field")]
//!     available_themes: Vec<String>,
//! }
//!
//! let ideas: MyIdeas =
//!     serde_json::from_value(serde_json::json!({"theme": 7, "available_themes": ["beach", 1]}))
//!         .unwrap();
//! assert_eq!(ideas.theme, None);
//! assert_eq!(ideas.available_themes, vec!["beach".to_string()]);
//! ```

use std::collections::BTreeMap;

use serde::de::{DeserializeOwned, Deserializer};
use serde::Deserialize;
use serde_json::Value;

/// A field type that can be read from any JSON value without failing.
pub trait Loose: Sized {
    /// Reads `value`, falling back to the default when it does not fit.
    fn from_loose(value: Value) -> Self;
}

/// `None` for `null` and for a value that does not fit `T`.
impl<T: DeserializeOwned> Loose for Option<T> {
    fn from_loose(value: Value) -> Self {
        if value.is_null() {
            None
        } else {
            read(value)
        }
    }
}

/// The items of a JSON array that fit `T`; empty for anything else.
impl<T: DeserializeOwned> Loose for Vec<T> {
    fn from_loose(value: Value) -> Self {
        match value {
            Value::Array(items) => items.into_iter().filter_map(read).collect(),
            _ => Vec::new(),
        }
    }
}

/// The members of a JSON object whose values fit `T`; empty for anything else.
impl<T: DeserializeOwned> Loose for BTreeMap<String, T> {
    fn from_loose(value: Value) -> Self {
        match value {
            Value::Object(members) => members
                .into_iter()
                .filter_map(|(name, value)| read(value).map(|v| (name, v)))
                .collect(),
            _ => BTreeMap::new(),
        }
    }
}

/// A `deserialize_with` function for fields of a [`Loose`] type: it never
/// fails on the value itself.
pub fn field<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Loose,
{
    Ok(T::from_loose(Value::deserialize(deserializer)?))
}

/// Reads `value` as `T`, or `None` when it does not fit.
fn read<T: DeserializeOwned>(value: Value) -> Option<T> {
    let whole = whole_number(&value);
    match serde_json::from_value(value) {
        Ok(v) => Some(v),
        Err(_) => whole.and_then(|n| serde_json::from_value(Value::from(n)).ok()),
    }
}

/// The integer of a JSON number such as `3.0`, for integer fields.
fn whole_number(value: &Value) -> Option<i64> {
    let n = value.as_f64().filter(|_| value.is_f64())?;
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        Some(n as i64)
    } else {
        None
    }
}
