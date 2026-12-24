//! a deserializer of a request's parameters that keeps no text of them. it refuses a
//! name that the type does not take, and its refusal says what was wrong and where,
//! never what was there. serde's own messages repeat a wrong value and an unknown
//! name, so none of them is kept.
//!
//! a place holds object keys as they stand in the request, so no parameter may be a
//! map with keys of the caller's own. nor may a parameter type use `#[serde(flatten)]`,
//! or be an enum that is untagged or has its tag among its fields: serde then keeps an
//! unknown name to itself, and it is not refused here.

use std::fmt;

use serde::de::value::StrDeserializer;
use serde::de::{self, DeserializeSeed, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor};
use serde::forward_to_deserialize_any;
use serde_json::{Map, Value};

use crate::error::ReasonCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    UnknownParameter,
    UnknownWord,
    Invalid,
    /// the value of a name the type does not take, before the name is left behind.
    Ignored,
}

#[derive(Debug)]
enum Segment {
    Name(String),
    Index(usize),
}

#[derive(Debug)]
pub(crate) struct Refusal {
    kind: Kind,
    /// from the value outwards.
    path: Vec<Segment>,
}

impl Refusal {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            path: Vec::new(),
        }
    }

    /// the refusal as seen from what holds `segment`. the name of an ignored value
    /// is unknown, so it is not part of the place.
    fn inside(mut self, segment: Segment) -> Self {
        if self.kind == Kind::Ignored {
            self.kind = Kind::UnknownParameter;
        } else {
            self.path.push(segment);
        }
        self
    }

    pub(crate) fn reason(&self) -> ReasonCode {
        match self.kind {
            Kind::UnknownParameter | Kind::Ignored => ReasonCode::UnknownParameter,
            Kind::UnknownWord => ReasonCode::UnknownWord,
            Kind::Invalid => ReasonCode::InvalidParameter,
        }
    }

    pub(crate) fn place(&self) -> String {
        let mut place = "params".to_string();
        for segment in self.path.iter().rev() {
            match segment {
                Segment::Name(name) => {
                    place.push('.');
                    place.push_str(name);
                }
                Segment::Index(index) => place.push_str(&format!("[{index}]")),
            }
        }
        place
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} at {}", self.reason(), self.place())
    }
}

impl std::error::Error for Refusal {}

impl de::Error for Refusal {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self::new(Kind::Invalid)
    }

    fn unknown_field(_: &str, _: &'static [&'static str]) -> Self {
        Self::new(Kind::UnknownParameter)
    }

    fn unknown_variant(_: &str, _: &'static [&'static str]) -> Self {
        Self::new(Kind::UnknownWord)
    }

    fn missing_field(field: &'static str) -> Self {
        Self::new(Kind::Invalid).inside(Segment::Name(field.to_string()))
    }
}

/// a parameter's value.
pub(crate) struct Strict<'de>(pub(crate) &'de Value);

impl<'de> de::Deserializer<'de> for Strict<'de> {
    type Error = Refusal;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Refusal> {
        match self.0 {
            Value::Null => visitor.visit_unit(),
            Value::Bool(value) => visitor.visit_bool(*value),
            Value::Number(number) => {
                if let Some(value) = number.as_u64() {
                    visitor.visit_u64(value)
                } else if let Some(value) = number.as_i64() {
                    visitor.visit_i64(value)
                } else if let Some(value) = number.as_f64() {
                    visitor.visit_f64(value)
                } else {
                    Err(Refusal::new(Kind::Invalid))
                }
            }
            Value::String(value) => visitor.visit_borrowed_str(value),
            Value::Array(items) => visitor.visit_seq(Items {
                items: items.iter(),
                next: 0,
            }),
            Value::Object(members) => visit_members(members, visitor),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Refusal> {
        match self.0 {
            Value::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Refusal> {
        visitor.visit_newtype_struct(self)
    }

    /// parameters are named: a list does not stand for an object's fields.
    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Refusal> {
        self.deserialize_map(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Refusal> {
        match self.0 {
            Value::Object(members) => visit_members(members, visitor),
            _ => Err(Refusal::new(Kind::Invalid)),
        }
    }

    /// a word, or an object whose one name is a word.
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Refusal> {
        match self.0 {
            Value::String(word) => visitor.visit_enum(Variant { word, value: None }),
            Value::Object(members) => {
                let mut entries = members.iter();
                match (entries.next(), entries.next()) {
                    (Some((word, value)), None) => visitor.visit_enum(Variant {
                        word,
                        value: Some(value),
                    }),
                    _ if members.keys().any(|key| !variants.contains(&key.as_str())) => {
                        Err(Refusal::new(Kind::UnknownParameter))
                    }
                    _ => Err(Refusal::new(Kind::Invalid)),
                }
            }
            _ => Err(Refusal::new(Kind::Invalid)),
        }
    }

    /// serde reads the value of a name it does not know into nothing.
    fn deserialize_ignored_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Refusal> {
        Err(Refusal::new(Kind::Ignored))
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes
        byte_buf unit unit_struct seq tuple tuple_struct identifier
    }
}

fn visit_members<'de, V: Visitor<'de>>(
    members: &'de Map<String, Value>,
    visitor: V,
) -> Result<V::Value, Refusal> {
    visitor.visit_map(Members {
        members: members.iter(),
        current: None,
    })
}

struct Items<'de> {
    items: std::slice::Iter<'de, Value>,
    next: usize,
}

impl<'de> SeqAccess<'de> for Items<'de> {
    type Error = Refusal;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Refusal> {
        let Some(value) = self.items.next() else {
            return Ok(None);
        };
        let index = self.next;
        self.next += 1;
        seed.deserialize(Strict(value))
            .map(Some)
            .map_err(|refusal| refusal.inside(Segment::Index(index)))
    }
}

struct Members<'de> {
    members: serde_json::map::Iter<'de>,
    current: Option<(&'de String, &'de Value)>,
}

impl<'de> MapAccess<'de> for Members<'de> {
    type Error = Refusal;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Refusal> {
        self.current = self.members.next();
        self.current
            .map(|(name, _)| seed.deserialize(StrDeserializer::new(name)))
            .transpose()
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, Refusal> {
        let Some((name, value)) = self.current.take() else {
            return Err(Refusal::new(Kind::Invalid));
        };
        seed.deserialize(Strict(value))
            .map_err(|refusal| refusal.inside(Segment::Name(name.clone())))
    }
}

struct Variant<'de> {
    word: &'de String,
    value: Option<&'de Value>,
}

impl<'de> EnumAccess<'de> for Variant<'de> {
    type Error = Refusal;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), Refusal> {
        match seed.deserialize(StrDeserializer::<Refusal>::new(self.word)) {
            Ok(variant) => Ok((variant, self)),
            // as an object's name, an unknown word is an unknown parameter.
            Err(_) if self.value.is_some() => Err(Refusal::new(Kind::UnknownParameter)),
            Err(refusal) => Err(refusal),
        }
    }
}

impl<'de> VariantAccess<'de> for Variant<'de> {
    type Error = Refusal;

    fn unit_variant(self) -> Result<(), Refusal> {
        match self.value {
            None => Ok(()),
            Some(_) => Err(Refusal::new(Kind::Invalid)),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Refusal> {
        let Some(value) = self.value else {
            return Err(Refusal::new(Kind::Invalid));
        };
        seed.deserialize(Strict(value))
            .map_err(|refusal| refusal.inside(Segment::Name(self.word.clone())))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, _: V) -> Result<V::Value, Refusal> {
        Err(Refusal::new(Kind::Invalid))
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _: &'static [&'static str],
        _: V,
    ) -> Result<V::Value, Refusal> {
        Err(Refusal::new(Kind::Invalid))
    }
}
