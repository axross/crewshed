//! reading fields from the parsed tree and recording what is wrong with them:
//! [`required`] reports `null` as a missing field, and a caller matching on
//! [`Field::get`] gets a type error for it, as for a field read directly; see
//! `docs/core/json-validation.md`.

use std::fmt;

use serde::Deserialize;
use serde::de::{self, DeserializeOwned, Visitor};

use crate::de::Deserializer;
use crate::json::Value;

use super::problem::{KeyPath, Kind, Problem};
use super::reader::Reader;

/// one member of an object as the validator reads it: absent, an explicit `null`,
/// or a value, so a missing member, a `null` and a wrong type never stop the read.
#[derive(Debug, Default)]
pub enum Field {
    #[default]
    Absent,
    Null,
    Value(Value),
}

static NULL: Value = Value::Null;

impl Field {
    /// returns the member's value, `null` included, or `None` when it is absent.
    #[must_use]
    pub fn get(&self) -> Option<&Value> {
        match self {
            Self::Absent => None,
            Self::Null => Some(&NULL),
            Self::Value(value) => Some(value),
        }
    }
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_option(FieldVisitor)
    }
}

struct FieldVisitor;

impl<'de> Visitor<'de> for FieldVisitor {
    type Value = Field;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any value")
    }

    fn visit_none<E: de::Error>(self) -> Result<Field, E> {
        Ok(Field::Null)
    }

    fn visit_some<D: de::Deserializer<'de>>(self, deserializer: D) -> Result<Field, D::Error> {
        Value::deserialize(deserializer).map(Field::Value)
    }
}

/// the problems found so far, in the order they were found.
#[derive(Debug, Default)]
pub struct Errors {
    items: Vec<Problem>,
    limit: Option<usize>,
    pub(super) omitted: u32,
}

impl Errors {
    const MAX_PROBLEMS: usize = 100;

    pub(super) fn bounded() -> Self {
        Self {
            limit: Some(Self::MAX_PROBLEMS),
            ..Self::default()
        }
    }

    pub fn add(&mut self, path: KeyPath, kind: Kind) {
        self.add_with(|| (path, kind));
    }

    pub(super) fn full(&self) -> bool {
        self.limit == Some(self.items.len())
    }

    pub(super) fn is_bounded(&self) -> bool {
        self.limit.is_some()
    }

    pub fn add_with(&mut self, problem: impl FnOnce() -> (KeyPath, Kind)) {
        if self.full() {
            self.omitted += 1;
            return;
        }
        let (path, kind) = problem();
        self.items.push(Problem {
            path,
            kind,
            location: None,
        });
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// places each problem with the reader and renders it as one line.
    #[must_use]
    pub fn render(self, reader: &dyn Reader) -> Vec<String> {
        self.located(reader)
            .map(|problem| reader.render(&problem))
            .collect()
    }

    pub(super) fn located(self, reader: &dyn Reader) -> impl Iterator<Item = Problem> {
        self.items.into_iter().map(|mut problem| {
            problem.location = reader.locate(&problem.path, &problem.kind);
            problem
        })
    }
}

/// returns the field's value, or records that it is missing; a `null` is missing.
pub fn required<'a>(field: &'a Field, path: &KeyPath, errors: &mut Errors) -> Option<&'a Value> {
    match field.get() {
        None | Some(Value::Null) => {
            errors.add(path.clone(), Kind::Missing);
            None
        }
        Some(value) => Some(value),
    }
}

/// returns the string field when `accepts` passes it, or records why not.
pub fn string<'a>(
    field: &'a Field,
    path: &KeyPath,
    errors: &mut Errors,
    accepts: fn(&str) -> bool,
    expectation: &'static str,
) -> Option<&'a str> {
    let value = required(field, path, errors)?;
    match value {
        Value::String(text) => accepted_text(text, path, errors, accepts, expectation),
        _ => {
            errors.add(path.clone(), Kind::MustBe(expectation));
            None
        }
    }
}

/// returns the text when `accepts` passes it, or records that it is not what
/// `expectation` describes.
pub fn accepted_text<'a>(
    text: &'a str,
    path: &KeyPath,
    errors: &mut Errors,
    accepts: fn(&str) -> bool,
    expectation: &'static str,
) -> Option<&'a str> {
    if accepts(text) {
        return Some(text);
    }
    errors.add(path.clone(), Kind::MustBe(expectation));
    None
}

/// reads an object's members into `T`, or records that the node is not an object;
/// the members the reader does not define are recorded first, in document order.
pub fn read_object<T: DeserializeOwned>(
    value: &Value,
    path: &KeyPath,
    reader: &dyn Reader,
    errors: &mut Errors,
) -> Option<T> {
    let Value::Object(object) = value else {
        errors.add(path.clone(), Kind::MustBe("an object"));
        return None;
    };
    reader.visit_undefined_keys(object, path, &mut |name| {
        errors.add_with(|| (path.clone(), Kind::UnknownField(name.to_string())));
    });
    match T::deserialize(Deserializer::new(value).ignoring_field_case()) {
        Ok(fields) => Some(fields),
        Err(error) => {
            errors.add(path.clone(), Kind::Unreadable(error.to_string()));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_errors_only_build_the_first_hundred_problems() {
        let mut errors = Errors::bounded();
        for _ in 0..100 {
            errors.add(KeyPath::root(), Kind::Missing);
        }
        assert_eq!(errors.items.len(), 100);
        assert_eq!(errors.omitted, 0);
        errors.add_with(|| panic!("built an omitted collision"));
        assert_eq!(errors.items.len(), 100);
        assert_eq!(errors.omitted, 1);
    }
}
