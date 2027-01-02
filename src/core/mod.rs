//! Domain types and the logic that needs no database: configuration, user fields, naming,
//! titles, ISBNs, genre rules, path patterns, error reports, and the XML element tree that the
//! file formats and sources parse.

pub mod config;
pub mod fields;
pub mod genre;
pub mod isbn;
pub mod model;
pub mod naming;
pub mod paths;
pub mod pattern;
pub mod report;
pub mod theme;
pub mod title;
pub mod xml;
