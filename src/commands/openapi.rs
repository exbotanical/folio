use std::io::Write;

use super::error::Error;
use crate::interfaces::web;

/// Prints the `OpenAPI` document of the API as JSON.
///
/// # Errors
///
/// Returns [`Error::OpenApi`] when the document does not serialize, and [`Error::Stdout`] when
/// writing fails.
pub fn run(out: &mut impl Write) -> Result<(), Error> {
    let document = web::openapi().to_pretty_json().map_err(Error::OpenApi)?;
    writeln!(out, "{document}").map_err(Error::Stdout)
}
