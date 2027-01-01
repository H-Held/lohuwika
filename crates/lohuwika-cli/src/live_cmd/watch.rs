// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! When a board file has changed (LoHuWiKa#113). [`Disk`] looks at the file, [`Changes`] decides.
//! Both get the time from the caller and never wait.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// A change counts when the file stays the same for this long.
pub(super) const DEBOUNCE: Duration = Duration::from_millis(300);
/// A file that cannot be read is tried again so often, so long after the look before.
const RETRIES: u32 = 3;
const RETRY: Duration = Duration::from_millis(100);
/// File systems count the time of a file in steps of up to 2 s: a second change can leave it as it
/// is. So long after a new time every look reads the file.
const UNSURE: Duration = Duration::from_millis(2500);

/// Content of a board file.
pub(super) type Bytes = Arc<[u8]>;

/// What one look at the file gives.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Look {
    Board(Bytes),
    /// Why it cannot be read.
    Unreadable(String),
}

/// What the system tells about a file without reading it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stamp {
    length: u64,
    modified: Option<SystemTime>,
    /// Another file has taken its place, or its time was set back.
    #[cfg(unix)]
    node: (u64, i64, i64),
    #[cfg(not(unix))]
    created: Option<SystemTime>,
}

impl Stamp {
    fn of(path: &Path) -> Option<Self> {
        let m = std::fs::metadata(path).ok()?;
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Some(Self {
            length: m.len(),
            modified: m.modified().ok(),
            #[cfg(unix)]
            node: (m.ino(), m.ctime(), m.ctime_nsec()),
            #[cfg(not(unix))]
            created: m.created().ok(),
        })
    }
}

/// The file. Reads it only when it can have changed. It opens the path anew every time, so a file
/// that an editor puts in its place by a rename is found too.
pub(super) struct Disk {
    path: PathBuf,
    /// The last stamp and when it was new.
    stamp: Option<(Stamp, Duration)>,
    bytes: Option<Bytes>,
}

impl Disk {
    pub(super) fn new(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            stamp: None,
            bytes: None,
        }
    }

    pub(super) fn look(&mut self, now: Duration) -> Look {
        let stamp = Stamp::of(&self.path);
        let path = self.path.clone();
        self.look_with(now, stamp, || std::fs::read(path))
    }

    /// `stamp` is older than what `read` gives: a change between them shows in the next stamp.
    fn look_with(
        &mut self,
        now: Duration,
        stamp: Option<Stamp>,
        read: impl FnOnce() -> io::Result<Vec<u8>>,
    ) -> Look {
        let since = match (stamp, self.stamp) {
            (Some(new), Some((old, since))) if new == old => since,
            _ => now,
        };
        self.stamp = stamp.map(|s| (s, since));
        let sure = now.saturating_sub(since) > UNSURE;
        if let Some(bytes) = self.bytes.as_ref().filter(|_| sure) {
            return Look::Board(Arc::clone(bytes));
        }
        match read() {
            Ok(new) => {
                let bytes = match self.bytes.take() {
                    Some(old) if *old == *new => old,
                    _ => new.into(),
                };
                self.bytes = Some(Arc::clone(&bytes));
                Look::Board(bytes)
            }
            Err(e) => {
                self.bytes = None;
                Look::Unreadable(e.to_string())
            }
        }
    }
}

/// What follows from a look.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Event {
    Nothing,
    /// The content is another one: what runs for the state before is out of date.
    Changed,
    /// The new content stays: analyse it.
    Settled(Bytes),
    /// After [`Event::Changed`] the content of the newest state is back, for example because a
    /// program wrote the same file again and was seen in the middle of it.
    Back(Bytes),
    /// The file could not be read, also not after the retries.
    Failed(String),
}

fn same(a: &Bytes, b: &Bytes) -> bool {
    Arc::ptr_eq(a, b) || a == b
}

/// Decides from the looks at the file when there is a new state.
pub(super) struct Changes {
    /// Content of the newest state; `None`: it could not be read.
    current: Option<Bytes>,
    /// [`Event::Changed`] was told and nothing after it.
    told: bool,
    /// Content that is not settled, and when it was new.
    pending: Option<(Bytes, Duration)>,
    /// Retries so far and the time of the last look that counts.
    failed: Option<(u32, Duration)>,
}

impl Changes {
    /// `first`: the content that is analysed first.
    pub(super) fn new(first: Bytes) -> Self {
        Self {
            current: Some(first),
            told: false,
            pending: None,
            failed: None,
        }
    }

    /// Looks at the file with `read`, which gets the time of its start.
    pub(super) fn see(
        &mut self,
        clock: impl Fn() -> Duration,
        read: impl FnOnce(Duration) -> Look,
    ) -> Event {
        let start = clock();
        let event = self.look(start, read(start));
        // New content can be as new as the end of the look.
        if let Some((_, since)) = self.pending.as_mut().filter(|(_, since)| *since == start) {
            *since = clock();
        }
        event
    }

    fn look(&mut self, now: Duration, look: Look) -> Event {
        match look {
            Look::Board(new) => {
                self.failed = None;
                self.content(now, new)
            }
            Look::Unreadable(why) => self.unreadable(now, why),
        }
    }

    fn is_current(&self, new: &Bytes) -> bool {
        self.current.as_ref().is_some_and(|c| same(c, new))
    }

    fn content(&mut self, now: Duration, new: Bytes) -> Event {
        let current = self.is_current(&new);
        if let Some((old, since)) = &self.pending {
            if same(old, &new) {
                if now.saturating_sub(*since) < DEBOUNCE {
                    return Event::Nothing;
                }
                self.pending = None;
                self.told = false;
                if current {
                    return Event::Back(new);
                }
                self.current = Some(Arc::clone(&new));
                return Event::Settled(new);
            }
        } else if current {
            return Event::Nothing;
        }
        self.pending = Some((new, now));
        if current || self.told {
            return Event::Nothing;
        }
        self.told = true;
        Event::Changed
    }

    fn unreadable(&mut self, now: Duration, why: String) -> Event {
        let Some((retries, last)) = &mut self.failed else {
            self.failed = Some((0, now));
            return Event::Nothing;
        };
        if *retries == RETRIES || now.saturating_sub(*last) < RETRY {
            return Event::Nothing;
        }
        *retries += 1;
        *last = now;
        if *retries < RETRIES {
            return Event::Nothing;
        }
        // Whatever comes next is a new state, also the content from before.
        self.current = None;
        self.pending = None;
        self.told = false;
        Event::Failed(why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const fn ms(t: u64) -> Duration {
        Duration::from_millis(t)
    }

    fn bytes(text: &str) -> Bytes {
        text.as_bytes().into()
    }

    /// The events other than `Nothing` with their times. `at`: content from this time on, empty
    /// for a file that cannot be read. One look every 10 ms.
    fn events(at: &[(u64, &str)], end: u64) -> Vec<(u64, Event)> {
        let mut changes = Changes::new(bytes("a"));
        let mut out = Vec::new();
        for t in (0..=end).step_by(10) {
            let text = at.iter().rev().find(|(from, _)| *from <= t);
            let look = match text.map_or("a", |x| x.1) {
                "" => Look::Unreadable("locked".to_owned()),
                text => Look::Board(bytes(text)),
            };
            match changes.look(ms(t), look) {
                Event::Nothing => {}
                e => out.push((t, e)),
            }
        }
        out
    }

    fn settled(text: &str) -> Event {
        Event::Settled(bytes(text))
    }

    #[test]
    fn a_change_is_told_at_once_and_settles_after_300_ms() {
        let want = [(50, Event::Changed), (350, settled("b"))];
        assert_eq!(events(&[(50, "b")], 2000), want);
    }

    #[test]
    fn the_same_content_is_no_change() {
        assert_eq!(events(&[(50, "a"), (90, "a")], 2000), []);
    }

    /// Saves 100 ms apart are one change; 290 ms are still too short, 300 ms not.
    #[test]
    fn quick_saves_are_merged() {
        let want = [(50, Event::Changed), (550, settled("d"))];
        assert_eq!(events(&[(50, "b"), (150, "c"), (250, "d")], 2000), want);
        let want = [(50, Event::Changed), (640, settled("c"))];
        assert_eq!(events(&[(50, "b"), (340, "c")], 2000), want);
        let two = [
            (50, Event::Changed),
            (350, settled("b")),
            (360, Event::Changed),
            (660, settled("c")),
        ];
        assert_eq!(events(&[(50, "b"), (360, "c")], 2000), two);
    }

    #[test]
    fn a_change_and_back_is_told() {
        let want = [(50, Event::Changed), (450, Event::Back(bytes("a")))];
        assert_eq!(events(&[(50, "b"), (150, "a")], 2000), want);
    }

    /// The event of each look: its start, its length in ms, the content it finds.
    fn slow(looks: &[(u64, u64, &str)]) -> Vec<Event> {
        let (mut changes, clock) = (Changes::new(bytes("a")), Cell::new(ms(0)));
        let mut see = |&(start, length, text): &(u64, u64, &str)| {
            clock.set(ms(start));
            changes.see(
                || clock.get(),
                |now| {
                    assert_eq!(now, ms(start));
                    clock.set(ms(start + length));
                    Look::Board(bytes(text))
                },
            )
        };
        looks.iter().map(&mut see).collect()
    }

    /// The save can be newer than the start of the look that finds it (LoHuWiKa#412).
    #[test]
    fn t412_the_300_ms_count_from_the_end_of_a_slow_look() {
        let looks = [
            (1000, 50, "b"),
            (1300, 0, "b"),
            (1349, 0, "b"),
            (1350, 0, "b"),
        ];
        let want = [Event::Changed, Event::Nothing, Event::Nothing, settled("b")];
        assert_eq!(slow(&looks), want);
        // Also for a second change within them.
        let looks = [
            (1000, 50, "b"),
            (1200, 90, "c"),
            (1589, 0, "c"),
            (1590, 0, "c"),
        ];
        let want = [Event::Changed, Event::Nothing, Event::Nothing, settled("c")];
        assert_eq!(slow(&looks), want);
    }

    /// What a look finds can be as old as its start: 290 ms are too short, also when it ends after 340 ms.
    #[test]
    fn t412_a_slow_look_does_not_settle_early() {
        let looks = [(1000, 0, "b"), (1290, 50, "b"), (1340, 0, "b")];
        let want = [Event::Changed, Event::Nothing, settled("b")];
        assert_eq!(slow(&looks), want);
    }

    #[test]
    fn an_unreadable_file_fails_once_after_three_retries() {
        let failed = Event::Failed("locked".to_owned());
        assert_eq!(events(&[(50, "")], 5000), [(350, failed.clone())]);
        // Then every content is a new state, also the old one.
        for text in ["a", "b"] {
            let want = [
                (350, failed.clone()),
                (550, Event::Changed),
                (850, settled(text)),
            ];
            assert_eq!(events(&[(50, ""), (550, text)], 2000), want);
        }
    }

    /// Up to the last retry it is no error.
    #[test]
    fn a_file_that_is_back_in_time_is_no_error() {
        assert_eq!(events(&[(50, ""), (350, "a")], 2000), []);
        let want = [(350, Event::Changed), (650, settled("b"))];
        assert_eq!(events(&[(50, ""), (350, "b")], 2000), want);
        // Each time anew: two short gaps do not add up.
        let gaps = [(50, ""), (250, "a"), (300, ""), (500, "a")];
        assert_eq!(events(&gaps, 2000), []);
    }

    fn stamp(length: u64) -> Stamp {
        let mut s = Stamp::of(Path::new(env!("CARGO_MANIFEST_DIR"))).expect("folder");
        s.length = length;
        s
    }

    /// The time of a file can stay the same over a change: for 2.5 s the content counts.
    #[test]
    fn content_can_change_under_the_same_stamp() {
        let mut disk = Disk::new(Path::new("unused"));
        let mut look = |t, length, text: Option<&str>| {
            disk.look_with(ms(t), Some(stamp(length)), || match text {
                Some(t) => Ok(t.as_bytes().to_vec()),
                None => panic!("read at {t}"),
            })
        };
        assert_eq!(look(0, 1, Some("a")), Look::Board(bytes("a")));
        assert_eq!(look(2400, 1, Some("b")), Look::Board(bytes("b")));
        assert_eq!(look(2510, 1, None), Look::Board(bytes("b")));
        // Another stamp starts again.
        assert_eq!(look(9000, 2, Some("cc")), Look::Board(bytes("cc")));
        assert_eq!(look(11_400, 2, Some("dd")), Look::Board(bytes("dd")));
        assert_eq!(look(11_600, 2, None), Look::Board(bytes("dd")));
    }

    #[test]
    fn a_failed_look_reads_again() {
        let mut disk = Disk::new(Path::new("unused"));
        let locked = || Err(io::Error::other("locked"));
        let mut look =
            |t, read: &dyn Fn() -> io::Result<Vec<u8>>| disk.look_with(ms(t), Some(stamp(1)), read);
        assert_eq!(look(0, &|| Ok(vec![1])), Look::Board([1].into()));
        let failed = Look::Unreadable("locked".to_owned());
        assert_eq!(look(100, &locked), failed);
        assert_eq!(look(9000, &locked), failed);
        assert_eq!(look(9100, &|| Ok(vec![2])), Look::Board([2].into()));
    }

    /// As an editor that writes a new file and renames it; then no file at all.
    #[test]
    fn a_renamed_file_is_seen() {
        let dir = std::env::temp_dir().join(format!("lohuwika-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let (path, new) = (dir.join("b"), dir.join("b.new"));
        std::fs::write(&path, "a").expect("write");
        let mut disk = Disk::new(&path);
        assert_eq!(disk.look(ms(0)), Look::Board(bytes("a")));
        std::fs::write(&new, "b").expect("write");
        // As the clock of `look`: 9 s later. Windows gives the new file the creation time of the old
        // one, and both writes can fall into one tick of its clock.
        let later = SystemTime::now() + ms(9000);
        let file = std::fs::File::options().write(true).open(&new);
        file.and_then(|f| f.set_modified(later)).expect("time");
        std::fs::rename(&new, &path).expect("rename");
        assert_eq!(disk.look(ms(9000)), Look::Board(bytes("b")));
        std::fs::remove_file(&path).expect("remove");
        assert!(matches!(disk.look(ms(9001)), Look::Unreadable(_)));
        let _ = std::fs::remove_dir(&dir);
    }
}
