use std::io::Write;

use super::Context;
use super::error::Error;
use crate::core::fields::{AppliesTo, FieldDefinition, FieldDefinitions, FieldKind};

const HEADER: [&str; 6] = ["NAME", "APPLIES TO", "TYPE", "ENABLED", "LABEL", "VALUES"];

/// Prints each configured user field as a row of an aligned table.
///
/// # Errors
///
/// Returns [`Error::Config`] when the configuration does not load, and [`Error::Stdout`] when
/// writing fails.
pub fn run(context: &Context, out: &mut impl Write) -> Result<(), Error> {
    write_fields(&context.config()?.fields, out)
}

fn write_fields(fields: &FieldDefinitions, out: &mut impl Write) -> Result<(), Error> {
    let rows: Vec<[String; 6]> = fields.iter().map(row).collect();
    let header = HEADER.map(String::from);
    let mut widths = [0; 6];
    for cells in std::iter::once(&header).chain(&rows) {
        for (width, cell) in widths.iter_mut().zip(cells) {
            *width = (*width).max(cell.chars().count());
        }
    }
    for cells in std::iter::once(&header).chain(&rows) {
        let line: Vec<String> = cells
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:width$}"))
            .collect();
        writeln!(out, "{}", line.join("  ").trim_end()).map_err(Error::Stdout)?;
    }
    Ok(())
}

fn row(field: &FieldDefinition) -> [String; 6] {
    let applies_to = match field.applies_to {
        AppliesTo::Work => "work",
        AppliesTo::Edition => "edition",
        AppliesTo::Item => "item",
        AppliesTo::Physical => "physical",
    };
    let (kind, values) = match &field.kind {
        FieldKind::Text => ("text", String::new()),
        FieldKind::Integer => ("integer", String::new()),
        FieldKind::Decimal => ("decimal", String::new()),
        FieldKind::Money => ("money", String::new()),
        FieldKind::Boolean => ("boolean", String::new()),
        FieldKind::Date => ("date", String::new()),
        FieldKind::Enum(values) => ("enum", values.join(", ")),
    };
    [
        field.name.clone(),
        applies_to.to_owned(),
        kind.to_owned(),
        (if field.enabled { "yes" } else { "no" }).to_owned(),
        field.label.clone().unwrap_or_else(|| "-".to_owned()),
        values,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fields::{FieldEntry, FieldTypeName};

    #[test]
    fn fields_print_as_an_aligned_table() {
        let fields = FieldDefinitions::from_entries(vec![
            FieldEntry {
                name: "binding".into(),
                applies_to: AppliesTo::Physical,
                type_name: FieldTypeName::Enum,
                values: Some(vec!["hardcover".into(), "paperback".into()]),
                label: Some("Binding".into()),
                enabled: true,
            },
            FieldEntry {
                name: "read".into(),
                applies_to: AppliesTo::Work,
                type_name: FieldTypeName::Boolean,
                values: None,
                label: None,
                enabled: false,
            },
        ])
        .unwrap();
        let mut out = Vec::new();
        write_fields(&fields, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "NAME     APPLIES TO  TYPE     ENABLED  LABEL    VALUES\n\
             binding  physical    enum     yes      Binding  hardcover, paperback\n\
             read     work        boolean  no       -\n"
        );
    }
}
