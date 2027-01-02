//! The text that `ClamAV`'s scanners print: the findings of a scan and the version line with the
//! date of the signatures.

use std::collections::HashMap;

use time::macros::format_description;
use time::{OffsetDateTime, PrimitiveDateTime};

const FOUND_SUFFIX: &str = " FOUND";

/// The signature that `ClamAV` names for each of `paths` it reported, read from lines of the form
/// `PATH: SIGNATURE FOUND`. Longer paths match first, so that a path that extends another path
/// with `": "` is attributed to itself; a path may contain a newline.
#[must_use]
pub fn findings(output: &str, paths: &[String]) -> HashMap<String, String> {
    let mut remaining = format!("\n{output}");
    let mut sorted: Vec<&String> = paths.iter().collect();
    sorted.sort_by_key(|path| std::cmp::Reverse(path.len()));
    sorted.dedup();
    let mut found = HashMap::new();
    for path in sorted {
        if let Some((start, end, signature)) = finding_of(&remaining, path) {
            found.insert(path.clone(), signature);
            remaining.replace_range(start..end, "");
        }
    }
    found
}

/// The name of the scanner in a `clamscan --version` line, the text before its first `/`, such
/// as `ClamAV 1.5.4`.
#[must_use]
pub fn version_name(line: &str) -> &str {
    line.trim().split('/').next().unwrap_or_default()
}

/// The age in whole days at `now` of the signatures that a `clamscan --version` line reports,
/// such as `ClamAV 1.5.4/28194/Tue Nov 24 22:26:59 2026`; `None` when the line has no date.
#[must_use]
pub fn signature_age_days(line: &str, now: OffsetDateTime) -> Option<i64> {
    let (_, built) = line.trim().rsplit_once('/')?;
    // The weekday is redundant with the date, and `ClamAV` pads the day of the month with a space.
    let words: Vec<&str> = built.split_whitespace().skip(1).collect();
    let format = format_description!(
        "[month repr:short] [day padding:none] [hour]:[minute]:[second] [year]"
    );
    let built = PrimitiveDateTime::parse(&words.join(" "), format).ok()?;
    Some((now - built.assume_utc()).whole_days())
}

/// The warning about signatures that are `age_days` old.
#[must_use]
pub fn old_signatures(age_days: i64) -> String {
    format!("the ClamAV signatures are {age_days} days old; run sudo freshclam")
}

/// The byte range of the first finding of `path` in `output`, and its signature.
fn finding_of(output: &str, path: &str) -> Option<(usize, usize, String)> {
    let prefix = format!("\n{path}: ");
    let mut from = 0;
    while let Some(offset) = output[from..].find(&prefix) {
        let start = from + offset;
        let rest = &output[start + prefix.len()..];
        let line = rest.split('\n').next().unwrap_or_default();
        if let Some(signature) = line.strip_suffix(FOUND_SUFFIX) {
            let end = start + prefix.len() + line.len();
            return Some((start, end, signature.to_owned()));
        }
        from = start + 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn fixture(name: &str) -> String {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/clamav/");
        std::fs::read_to_string(format!("{path}{name}")).unwrap()
    }

    /// A recorded output, the paths scanned, and each path's expected signature.
    type Case = (
        &'static str,
        &'static [&'static str],
        &'static [(&'static str, &'static str)],
    );

    #[test]
    fn findings_are_read_from_the_recorded_outputs() {
        let cases: [Case; 5] = [
            ("clean.txt", &["/inbox/a.pdf"], &[]),
            (
                "one-finding.txt",
                &["/inbox/a.pdf", "/inbox/b.epub"],
                &[("/inbox/b.epub", "Eicar-Test-Signature")],
            ),
            (
                "several-findings.txt",
                &["/inbox/a.pdf", "/inbox/b.epub", "/inbox/c.pdf"],
                &[
                    ("/inbox/a.pdf", "Win.Test.EICAR_HDB-1"),
                    ("/inbox/c.pdf", "Pdf.Exploit.CVE_2018_4990-1"),
                ],
            ),
            (
                "colon-path.txt",
                &["/inbox/a: b.pdf", "/inbox/a"],
                &[("/inbox/a: b.pdf", "Eicar-Test-Signature")],
            ),
            (
                "newline-path.txt",
                &["/inbox/two\nlines.pdf", "/inbox/lines.pdf"],
                &[("/inbox/two\nlines.pdf", "Eicar-Test-Signature")],
            ),
        ];
        for (name, paths, expected) in cases {
            let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
            let expected: HashMap<String, String> = expected
                .iter()
                .map(|(path, signature)| ((*path).to_owned(), (*signature).to_owned()))
                .collect();
            assert_eq!(findings(&fixture(name), &paths), expected, "{name}");
        }
    }

    #[test]
    fn a_line_without_the_found_suffix_is_no_finding() {
        let paths = vec!["/inbox/a.pdf".to_owned()];
        assert_eq!(
            findings("/inbox/a.pdf: Access denied. ERROR\n", &paths),
            HashMap::new()
        );
    }

    #[test]
    fn the_signature_age_is_read_from_the_version_line() {
        let now = datetime!(2026-11-28 12:00 UTC);
        let cases = [
            (fixture("version.txt"), Some(3)),
            (
                "ClamAV 1.5.4/28194/Wed Nov  4 22:26:59 2026".to_owned(),
                Some(23),
            ),
            ("ClamAV 1.5.4".to_owned(), None),
            ("ClamAV 1.5.4/28194/yesterday".to_owned(), None),
        ];
        for (line, expected) in cases {
            assert_eq!(signature_age_days(&line, now), expected, "{line}");
        }
        assert_eq!(version_name(&fixture("version.txt")), "ClamAV 1.5.4");
    }
}
