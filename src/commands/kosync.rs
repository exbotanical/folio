use std::io::{self, BufRead, IsTerminal, Write};

use super::Context;
use super::error::Error;
use crate::formats::digest::kosync_key;
use crate::store::{self, kosync};

/// Adds a `KOReader` sync account named `name`, whose password is read without echo from the
/// terminal, or as the first line of standard input when that is not a terminal. The account
/// stores the key that `KOReader` derives from the password and sends in place of it.
///
/// # Errors
///
/// Returns [`Error::InvalidAccount`] for an empty name or password or one with a colon,
/// [`Error::Password`] when the password cannot be read, [`Error::Store`] when the name is taken
/// or the database fails, and [`Error::Stdout`] when writing fails.
pub async fn add_user(context: &Context, name: &str, out: &mut impl Write) -> Result<(), Error> {
    check_account("name", name)?;
    let stdin = io::stdin();
    let password = if stdin.is_terminal() {
        rpassword::prompt_password("password: ").map_err(Error::Password)?
    } else {
        first_line(stdin.lock())?
    };
    check_account("password", &password)?;
    let config = context.config()?;
    let pool = store::open(&config.archive.database, false).await?;
    kosync::add_user(&pool, name, &kosync_key(&password)).await?;
    pool.close().await;
    writeln!(out, "added {name}").map_err(Error::Stdout)
}

fn first_line(mut input: impl BufRead) -> Result<String, Error> {
    let mut line = String::new();
    input.read_line(&mut line).map_err(Error::Password)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

fn check_account(what: &'static str, value: &str) -> Result<(), Error> {
    if value.is_empty() || value.contains(':') {
        return Err(Error::InvalidAccount { what });
    }
    Ok(())
}
