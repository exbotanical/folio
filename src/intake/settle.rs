//! The stable-file guard of the inbox scan: a file is recorded only after its size and
//! modification time have stayed unchanged for `intake.settle_seconds`, so that a file that a
//! download is still writing is never recorded.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A file's size and modification time, and the earliest time they are known to have held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct State {
    size: u64,
    modified: SystemTime,
    since: SystemTime,
}

/// The states of the files that earlier scans found unsettled.
#[derive(Debug, Default)]
pub struct Observations(HashMap<PathBuf, State>);

impl Observations {
    /// Whether the file at `path`, whose size and modification time are `size` and `modified`
    /// at `now`, has kept them for `interval`. A file first seen has kept them since its
    /// modification time; a file whose state differs from the one last seen has kept it since
    /// `now`. The file's state is kept while it is unsettled and forgotten once it settles.
    pub fn settled(
        &mut self,
        path: &Path,
        size: u64,
        modified: SystemTime,
        now: SystemTime,
        interval: Duration,
    ) -> bool {
        let since = match self.0.get(path) {
            Some(seen) if (seen.size, seen.modified) == (size, modified) => seen.since,
            Some(_) => now,
            None => modified.min(now),
        };
        let settled = now
            .duration_since(since)
            .is_ok_and(|unchanged| unchanged >= interval);
        if settled {
            self.0.remove(path);
        } else {
            let state = State {
                size,
                modified,
                since,
            };
            self.0.insert(path.to_owned(), state);
        }
        settled
    }

    /// Forgets every file that `is_present` rejects, such as one that a scan no longer finds.
    pub fn retain(&mut self, is_present: impl Fn(&Path) -> bool) {
        self.0.retain(|path, _| is_present(path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVAL: Duration = Duration::from_secs(30);

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 + seconds)
    }

    #[test]
    fn a_file_settles_once_its_size_and_modification_time_keep_for_the_interval() {
        type Observation = (u64, SystemTime, SystemTime);
        let cases: [(&str, &[Observation], bool); 7] = [
            ("old on first sight", &[(10, at(0), at(30))], true),
            ("new on first sight", &[(10, at(0), at(29))], false),
            (
                "unchanged later",
                &[(10, at(0), at(5)), (10, at(0), at(30))],
                true,
            ),
            ("grown", &[(10, at(0), at(5)), (20, at(0), at(40))], false),
            ("touched", &[(10, at(0), at(5)), (10, at(6), at(40))], false),
            (
                "grown then unchanged",
                &[(10, at(0), at(5)), (20, at(0), at(40)), (20, at(0), at(70))],
                true,
            ),
            (
                "modified in the future",
                &[(10, at(100), at(0)), (10, at(100), at(30))],
                true,
            ),
        ];
        for (name, observations, expected) in cases {
            let mut seen = Observations::default();
            let path = Path::new("/inbox/a.epub");
            let last = observations
                .iter()
                .map(|&(size, modified, now)| seen.settled(path, size, modified, now, INTERVAL))
                .last();
            assert_eq!(last, Some(expected), "{name}");
        }
    }

    #[test]
    fn a_zero_interval_settles_every_file() {
        let mut seen = Observations::default();
        assert!(seen.settled(Path::new("/a"), 1, at(0), at(0), Duration::ZERO));
    }

    #[test]
    fn retain_forgets_the_rejected_files() {
        let mut seen = Observations::default();
        for path in ["/a", "/b"] {
            assert!(!seen.settled(Path::new(path), 1, at(0), at(1), INTERVAL));
        }
        seen.retain(|path| path == Path::new("/a"));
        assert_eq!(seen.0.keys().collect::<Vec<_>>(), [Path::new("/a")]);
    }
}
