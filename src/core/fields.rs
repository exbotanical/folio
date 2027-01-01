//! User fields: definitions declared in the configuration, whose values are stored as a JSON
//! object on the owning work, edition, or item.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::Date;
use time::macros::format_description;
use utoipa::ToSchema;

/// The values of an entity's user fields, keyed by field name.
pub type FieldValues = serde_json::Map<String, Value>;

/// The entities a field can be defined on. `Item` covers every item and `Physical` only
/// physical items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AppliesTo {
    Work,
    Edition,
    Item,
    Physical,
}

/// The entity whose values are validated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldOwner {
    Work,
    Edition,
    Item { physical: bool },
}

impl FieldOwner {
    /// Whether a field defined on `applies_to` belongs to this owner.
    #[must_use]
    pub fn accepts(self, applies_to: AppliesTo) -> bool {
        matches!(
            (self, applies_to),
            (Self::Work, AppliesTo::Work)
                | (Self::Edition, AppliesTo::Edition)
                | (Self::Item { .. }, AppliesTo::Item)
                | (Self::Item { physical: true }, AppliesTo::Physical)
        )
    }
}

/// The type of a field's value. A money value is `{"amount": <integer minor units>,
/// "currency": "<ISO 4217 code>"}`, and a date is `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Integer,
    Decimal,
    Money,
    Boolean,
    Date,
    Enum(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDefinition {
    pub name: String,
    pub applies_to: AppliesTo,
    pub kind: FieldKind,
    pub label: Option<String>,
    /// A disabled field is listed but accepts no values.
    pub enabled: bool,
}

/// The type names of the configuration file's `type` key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldTypeName {
    Text,
    Integer,
    Decimal,
    Money,
    Boolean,
    Date,
    Enum,
}

/// A `[[fields]]` entry of the configuration file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldEntry {
    pub name: String,
    pub applies_to: AppliesTo,
    #[serde(rename = "type")]
    pub type_name: FieldTypeName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
}

fn enabled_by_default() -> bool {
    true
}

/// A `[[fields]]` entry that does not define a field.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum DefinitionError {
    #[error("the field name {name:?} does not match ^[a-z][a-z0-9_]*$")]
    InvalidName { name: String },

    #[error("two fields are named {name}")]
    DuplicateName { name: String },

    #[error("the enum field {name} has no values")]
    MissingValues { name: String },

    #[error("the field {name} has values but is not an enum")]
    UnexpectedValues { name: String },
}

/// A value that its field's definition does not accept.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FieldError {
    #[error("no enabled field {name} applies here")]
    Unknown { name: String },

    #[error("the value of {name} is not of its field's type")]
    WrongType { name: String },

    #[error("{value:?} is not one of the values of {name}")]
    NotAllowed { name: String, value: String },

    #[error("the value of {name} is not a date in the form YYYY-MM-DD")]
    InvalidDate { name: String },

    #[error("the value of {name} is not an integer amount with a three-letter currency code")]
    InvalidMoney { name: String },
}

/// The configured field definitions, with unique valid names.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FieldDefinitions(Vec<FieldDefinition>);

impl FieldDefinitions {
    /// # Errors
    ///
    /// Returns a [`DefinitionError`] for the first entry that does not define a field.
    pub fn from_entries(entries: Vec<FieldEntry>) -> Result<Self, DefinitionError> {
        let mut names = HashSet::new();
        let mut definitions = Vec::with_capacity(entries.len());
        for entry in entries {
            if !is_field_name(&entry.name) {
                return Err(DefinitionError::InvalidName { name: entry.name });
            }
            if !names.insert(entry.name.clone()) {
                return Err(DefinitionError::DuplicateName { name: entry.name });
            }
            definitions.push(definition(entry)?);
        }
        Ok(Self(definitions))
    }

    pub fn to_entries(&self) -> Vec<FieldEntry> {
        self.0.iter().map(entry).collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = &FieldDefinition> {
        self.0.iter()
    }

    /// Checks that each value names an enabled field that applies to `owner` and has the
    /// field's type.
    ///
    /// # Errors
    ///
    /// Returns a [`FieldError`] for the first value that its field does not accept.
    pub fn validate(&self, owner: FieldOwner, values: &FieldValues) -> Result<(), FieldError> {
        for (name, value) in values {
            let definition = self
                .0
                .iter()
                .find(|definition| {
                    definition.name == *name
                        && definition.enabled
                        && owner.accepts(definition.applies_to)
                })
                .ok_or_else(|| FieldError::Unknown { name: name.clone() })?;
            check_value(name, &definition.kind, value)?;
        }
        Ok(())
    }
}

fn is_field_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn definition(entry: FieldEntry) -> Result<FieldDefinition, DefinitionError> {
    let kind = match (entry.type_name, entry.values) {
        (FieldTypeName::Enum, Some(values)) if !values.is_empty() => FieldKind::Enum(values),
        (FieldTypeName::Enum, _) => {
            return Err(DefinitionError::MissingValues { name: entry.name });
        }
        (_, Some(_)) => return Err(DefinitionError::UnexpectedValues { name: entry.name }),
        (FieldTypeName::Text, None) => FieldKind::Text,
        (FieldTypeName::Integer, None) => FieldKind::Integer,
        (FieldTypeName::Decimal, None) => FieldKind::Decimal,
        (FieldTypeName::Money, None) => FieldKind::Money,
        (FieldTypeName::Boolean, None) => FieldKind::Boolean,
        (FieldTypeName::Date, None) => FieldKind::Date,
    };
    Ok(FieldDefinition {
        name: entry.name,
        applies_to: entry.applies_to,
        kind,
        label: entry.label,
        enabled: entry.enabled,
    })
}

fn entry(definition: &FieldDefinition) -> FieldEntry {
    let (type_name, values) = match &definition.kind {
        FieldKind::Text => (FieldTypeName::Text, None),
        FieldKind::Integer => (FieldTypeName::Integer, None),
        FieldKind::Decimal => (FieldTypeName::Decimal, None),
        FieldKind::Money => (FieldTypeName::Money, None),
        FieldKind::Boolean => (FieldTypeName::Boolean, None),
        FieldKind::Date => (FieldTypeName::Date, None),
        FieldKind::Enum(values) => (FieldTypeName::Enum, Some(values.clone())),
    };
    FieldEntry {
        name: definition.name.clone(),
        applies_to: definition.applies_to,
        type_name,
        values,
        label: definition.label.clone(),
        enabled: definition.enabled,
    }
}

fn check_value(name: &str, kind: &FieldKind, value: &Value) -> Result<(), FieldError> {
    let wrong_type = || FieldError::WrongType {
        name: name.to_owned(),
    };
    match kind {
        FieldKind::Text => value.as_str().map(drop).ok_or_else(wrong_type),
        FieldKind::Integer => value.as_i64().map(drop).ok_or_else(wrong_type),
        FieldKind::Decimal => value.as_f64().map(drop).ok_or_else(wrong_type),
        FieldKind::Boolean => value.as_bool().map(drop).ok_or_else(wrong_type),
        FieldKind::Date => check_date(name, value.as_str().ok_or_else(wrong_type)?),
        FieldKind::Money => check_money(name, value),
        FieldKind::Enum(values) => {
            let text = value.as_str().ok_or_else(wrong_type)?;
            if values.iter().any(|allowed| allowed == text) {
                Ok(())
            } else {
                Err(FieldError::NotAllowed {
                    name: name.to_owned(),
                    value: text.to_owned(),
                })
            }
        }
    }
}

fn check_date(name: &str, text: &str) -> Result<(), FieldError> {
    Date::parse(text, format_description!("[year repr:full]-[month]-[day]"))
        .map(drop)
        .map_err(|_| FieldError::InvalidDate {
            name: name.to_owned(),
        })
}

fn check_money(name: &str, value: &Value) -> Result<(), FieldError> {
    let valid = value.as_object().is_some_and(|money| {
        money.len() == 2
            && money.get("amount").and_then(Value::as_i64).is_some()
            && money
                .get("currency")
                .and_then(Value::as_str)
                .is_some_and(|code| code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase()))
    });
    if valid {
        Ok(())
    } else {
        Err(FieldError::InvalidMoney {
            name: name.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entry(name: &str, applies_to: AppliesTo, type_name: FieldTypeName) -> FieldEntry {
        FieldEntry {
            name: name.into(),
            applies_to,
            type_name,
            values: None,
            label: None,
            enabled: true,
        }
    }

    fn definitions() -> FieldDefinitions {
        let mut condition = entry("condition", AppliesTo::Physical, FieldTypeName::Enum);
        condition.values = Some(vec!["fine".into(), "good".into()]);
        let mut inscribed = entry("inscribed", AppliesTo::Physical, FieldTypeName::Boolean);
        inscribed.enabled = false;
        FieldDefinitions::from_entries(vec![
            entry("note", AppliesTo::Work, FieldTypeName::Text),
            entry("printing", AppliesTo::Edition, FieldTypeName::Integer),
            entry("weight", AppliesTo::Edition, FieldTypeName::Decimal),
            entry("price", AppliesTo::Item, FieldTypeName::Money),
            entry("signed", AppliesTo::Physical, FieldTypeName::Boolean),
            entry("acquired_at", AppliesTo::Physical, FieldTypeName::Date),
            condition,
            inscribed,
        ])
        .unwrap()
    }

    fn values(value: serde_json::Value) -> FieldValues {
        match value {
            serde_json::Value::Object(values) => values,
            other => panic!("{other} is not an object"),
        }
    }

    const PHYSICAL: FieldOwner = FieldOwner::Item { physical: true };
    const FILE: FieldOwner = FieldOwner::Item { physical: false };

    #[test]
    fn values_of_the_fields_type_are_accepted() {
        let cases = [
            (FieldOwner::Work, json!({})),
            (FieldOwner::Work, json!({"note": "first printing"})),
            (FieldOwner::Edition, json!({"printing": 3, "weight": 1.25})),
            (FieldOwner::Edition, json!({"weight": 2})),
            (FILE, json!({"price": {"amount": 1250, "currency": "USD"}})),
            (PHYSICAL, json!({"price": {"amount": 0, "currency": "EUR"}})),
            (
                PHYSICAL,
                json!({"signed": false, "acquired_at": "2024-02-29", "condition": "fine"}),
            ),
        ];
        for (owner, value) in cases {
            assert_eq!(
                definitions().validate(owner, &values(value.clone())),
                Ok(()),
                "{value}"
            );
        }
    }

    #[test]
    fn values_that_do_not_fit_their_field_are_errors() {
        let unknown = |name: &str| FieldError::Unknown { name: name.into() };
        let wrong = |name: &str| FieldError::WrongType { name: name.into() };
        let money = FieldError::InvalidMoney {
            name: "price".into(),
        };
        let date = FieldError::InvalidDate {
            name: "acquired_at".into(),
        };
        let cases = [
            (FieldOwner::Work, json!({"missing": 1}), unknown("missing")),
            (
                FieldOwner::Work,
                json!({"printing": 1}),
                unknown("printing"),
            ),
            (FILE, json!({"signed": true}), unknown("signed")),
            (PHYSICAL, json!({"inscribed": true}), unknown("inscribed")),
            (FieldOwner::Work, json!({"note": 1}), wrong("note")),
            (FieldOwner::Work, json!({"note": null}), wrong("note")),
            (
                FieldOwner::Edition,
                json!({"printing": 1.5}),
                wrong("printing"),
            ),
            (FieldOwner::Edition, json!({"weight": "1"}), wrong("weight")),
            (PHYSICAL, json!({"signed": "yes"}), wrong("signed")),
            (PHYSICAL, json!({"condition": 1}), wrong("condition")),
            (
                PHYSICAL,
                json!({"acquired_at": 20_240_101}),
                wrong("acquired_at"),
            ),
            (PHYSICAL, json!({"acquired_at": "2023-02-29"}), date.clone()),
            (PHYSICAL, json!({"acquired_at": "2024-1-5"}), date.clone()),
            (PHYSICAL, json!({"acquired_at": "2024-01-05T00:00"}), date),
            (
                PHYSICAL,
                json!({"condition": "poor"}),
                FieldError::NotAllowed {
                    name: "condition".into(),
                    value: "poor".into(),
                },
            ),
            (PHYSICAL, json!({"price": 12}), money.clone()),
            (
                PHYSICAL,
                json!({"price": {"amount": 1.5, "currency": "USD"}}),
                money.clone(),
            ),
            (
                PHYSICAL,
                json!({"price": {"amount": 1, "currency": "usd"}}),
                money.clone(),
            ),
            (
                PHYSICAL,
                json!({"price": {"amount": 1, "currency": "USDT"}}),
                money.clone(),
            ),
            (PHYSICAL, json!({"price": {"amount": 1}}), money.clone()),
            (
                PHYSICAL,
                json!({"price": {"amount": 1, "currency": "USD", "note": "x"}}),
                money,
            ),
        ];
        for (owner, value, expected) in cases {
            assert_eq!(
                definitions().validate(owner, &values(value.clone())),
                Err(expected),
                "{value}"
            );
        }
    }

    #[test]
    fn invalid_entries_are_definition_errors() {
        let mut enum_without_values = entry("binding", AppliesTo::Physical, FieldTypeName::Enum);
        let mut enum_with_no_values = enum_without_values.clone();
        enum_with_no_values.values = Some(Vec::new());
        let mut text_with_values = entry("note", AppliesTo::Work, FieldTypeName::Text);
        text_with_values.values = Some(vec!["a".into()]);
        let cases = [
            (
                vec![entry("Note", AppliesTo::Work, FieldTypeName::Text)],
                DefinitionError::InvalidName {
                    name: "Note".into(),
                },
            ),
            (
                vec![entry("", AppliesTo::Work, FieldTypeName::Text)],
                DefinitionError::InvalidName {
                    name: String::new(),
                },
            ),
            (
                vec![entry("1st", AppliesTo::Work, FieldTypeName::Text)],
                DefinitionError::InvalidName { name: "1st".into() },
            ),
            (
                vec![
                    entry("note", AppliesTo::Work, FieldTypeName::Text),
                    entry("note", AppliesTo::Item, FieldTypeName::Integer),
                ],
                DefinitionError::DuplicateName {
                    name: "note".into(),
                },
            ),
            (
                vec![enum_without_values.clone()],
                DefinitionError::MissingValues {
                    name: "binding".into(),
                },
            ),
            (
                vec![enum_with_no_values],
                DefinitionError::MissingValues {
                    name: "binding".into(),
                },
            ),
            (
                vec![text_with_values],
                DefinitionError::UnexpectedValues {
                    name: "note".into(),
                },
            ),
        ];
        for (entries, expected) in cases {
            assert_eq!(FieldDefinitions::from_entries(entries), Err(expected));
        }
        enum_without_values.values = Some(vec!["sewn".into()]);
        assert!(FieldDefinitions::from_entries(vec![enum_without_values]).is_ok());
    }

    #[test]
    fn entries_round_trip_through_definitions() {
        let entries = definitions().to_entries();
        assert_eq!(
            FieldDefinitions::from_entries(entries.clone())
                .unwrap()
                .to_entries(),
            entries
        );
    }
}
