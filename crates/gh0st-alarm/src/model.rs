pub use gh0st_core::sound::AlarmTone as Ringtone;
use gh0st_core::{config, rt};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

pub const MAX_ALARMS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Once,
    Daily,
    Weekdays,
    Weekends,
}

impl Repeat {
    pub const ALL: [Self; 4] = [Self::Once, Self::Daily, Self::Weekdays, Self::Weekends];

    fn code(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Daily => "daily",
            Self::Weekdays => "weekdays",
            Self::Weekends => "weekends",
        }
    }

    fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|repeat| repeat.code() == code)
    }

    fn includes(self, weekday: u32) -> bool {
        match self {
            Self::Once | Self::Daily => true,
            Self::Weekdays => (1..=5).contains(&weekday),
            Self::Weekends => matches!(weekday, 0 | 6),
        }
    }

    pub fn step(self, direction: i32) -> Self {
        let index = Self::ALL.iter().position(|&repeat| repeat == self).unwrap();
        let size = Self::ALL.len() as i32;
        Self::ALL[(index as i32 + direction).rem_euclid(size) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alarm {
    pub id: u64,
    pub minutes: u16,
    pub ringtone: Ringtone,
    pub repeat: Repeat,
    pub enabled: bool,
    revision: u64,
    /// An alarm saved during its own minute starts with the next occurrence.
    armed_minute: u64,
}

impl Default for Alarm {
    fn default() -> Self {
        Self {
            id: 0,
            minutes: 7 * 60,
            ringtone: Ringtone::TwinBell,
            repeat: Repeat::Once,
            enabled: false,
            revision: 0,
            armed_minute: 0,
        }
    }
}

impl Alarm {
    pub fn time(self) -> String {
        format!("{:02}:{:02}", self.minutes / 60, self.minutes % 60)
    }

    fn arm(&mut self, now: u64) {
        self.enabled = true;
        self.revision = self.revision.wrapping_add(1);
        self.armed_minute = now / 60;
    }

    pub fn armed(self, last: Option<&Fired>) -> bool {
        self.enabled
            && (self.repeat != Repeat::Once || last.is_none_or(|f| self.revision != f.revision))
    }

    pub fn due(self, now: u64, local: rt::Local, last: Option<&Fired>) -> Option<Fired> {
        let day = local.year * 1000 + local.yday;
        (self.armed(last)
            && self.repeat.includes(local.weekday)
            && now / 60 != self.armed_minute
            && local.hour * 60 + local.minute == u32::from(self.minutes)
            && last.is_none_or(|f| f.revision != self.revision || f.day != day))
        .then_some(Fired {
            revision: self.revision,
            day,
        })
    }

    pub fn same_schedule(self, other: Alarm) -> bool {
        self.id == other.id && self.revision == other.revision
    }

    fn parse(line: &str, legacy: bool) -> Option<Self> {
        let [id, time, tone, repeat, enabled, revision, armed] =
            line.split('\t').collect::<Vec<_>>().try_into().ok()?;
        let repeat = if legacy {
            if id != "1" {
                return None;
            }
            match repeat {
                "0" => Repeat::Once,
                "1" => Repeat::Daily,
                _ => return None,
            }
        } else {
            Repeat::parse(repeat)?
        };
        Some(Self {
            id: id.parse().ok()?,
            minutes: parse_time(time)?,
            ringtone: Ringtone::parse(tone)?,
            repeat,
            enabled: match enabled {
                "0" => false,
                "1" => true,
                _ => return None,
            },
            revision: revision.parse().ok()?,
            armed_minute: armed.parse().ok()?,
        })
    }
}

fn parse_time(text: &str) -> Option<u16> {
    let (h, m) = text.split_once(':')?;
    if h.len() != 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub struct Book {
    pub alarms: Vec<Alarm>,
    next_id: u64,
}

impl Default for Book {
    fn default() -> Self {
        // Reserve 1 for the old single alarm and its receipt.
        Self {
            alarms: Vec::new(),
            next_id: 2,
        }
    }
}

impl Book {
    pub fn get(&self, id: u64) -> Option<Alarm> {
        self.alarms.iter().copied().find(|alarm| alarm.id == id)
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let (version, next_id) = lines.next()?.split_once('\t')?;
        if version != "2" {
            return None;
        }
        let mut book = Self {
            next_id: next_id.parse().ok()?,
            ..Self::default()
        };
        if book.next_id < 2 {
            return None;
        }
        for line in lines {
            let alarm = Alarm::parse(line, false)?;
            if book.alarms.len() == MAX_ALARMS
                || alarm.id == 0
                || alarm.id >= book.next_id
                || book.get(alarm.id).is_some()
            {
                return None;
            }
            book.alarms.push(alarm);
        }
        book.sort();
        Some(book)
    }

    fn format(&self) -> String {
        use std::fmt::Write;
        let mut data = format!("2\t{}\n", self.next_id);
        for alarm in &self.alarms {
            let _ = writeln!(
                data,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                alarm.id,
                alarm.time(),
                alarm.ringtone.id(),
                alarm.repeat.code(),
                u8::from(alarm.enabled),
                alarm.revision,
                alarm.armed_minute,
            );
        }
        data
    }

    fn sort(&mut self) {
        self.alarms.sort_by_key(|alarm| (alarm.minutes, alarm.id));
    }

    fn put(
        &mut self,
        mut draft: Alarm,
        set_enabled: bool,
        receipts: &Receipts,
        now: u64,
    ) -> io::Result<u64> {
        if draft.id == 0 {
            if self.alarms.len() == MAX_ALARMS {
                return Err(io::Error::other("alarm limit reached"));
            }
            draft.id = self.next_id;
            self.next_id = self
                .next_id
                .checked_add(1)
                .ok_or_else(|| io::Error::other("alarm ids exhausted"))?;
            if draft.enabled {
                draft.arm(now);
            }
            self.alarms.push(draft);
        } else {
            let old = self
                .alarms
                .iter_mut()
                .find(|alarm| alarm.id == draft.id)
                .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "alarm no longer exists"))?;
            draft.revision = old.revision;
            draft.armed_minute = old.armed_minute;
            let armed = old.armed(receipts.get(&draft.id));
            if !set_enabled {
                draft.enabled = armed;
            }
            // Retain the occurrence when editing only the tone of a finished
            // one-shot. An explicit toggle or a new schedule starts afresh.
            if draft.enabled
                && (!armed || old.minutes != draft.minutes || old.repeat != draft.repeat)
            {
                draft.arm(now);
            }
            *old = draft;
        }
        self.sort();
        Ok(draft.id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fired {
    revision: u64,
    day: i32,
}

impl Fired {
    fn parse(text: &str) -> Option<Self> {
        let (revision, day) = text.split_once('\t')?;
        Some(Self {
            revision: revision.parse().ok()?,
            day: day.parse().ok()?,
        })
    }
}

pub type Receipts = BTreeMap<u64, Fired>;

fn parse_receipts(text: &str) -> Option<Receipts> {
    let mut receipts = Receipts::new();
    for line in text.lines() {
        let (id, entry) = line.split_once('\t')?;
        let id = id.parse().ok()?;
        if id == 0
            || receipts.len() == MAX_ALARMS
            || receipts.insert(id, Fired::parse(entry)?).is_some()
        {
            return None;
        }
    }
    Some(receipts)
}

pub struct Files {
    pub state: PathBuf,
    pub runtime: PathBuf,
}

impl Files {
    pub fn from_env() -> io::Result<Self> {
        let path = |env| {
            std::env::var_os(env)
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
        };
        let state = path("XDG_STATE_HOME").or_else(|| path("HOME").map(|p| p.join(".local/state")));
        let runtime = path("XDG_RUNTIME_DIR");
        let (Some(state), Some(runtime)) = (state, runtime) else {
            return Err(io::Error::new(
                ErrorKind::NotFound,
                "no alarm state or runtime directory",
            ));
        };
        Ok(Self {
            state: state.join("gh0st-alarm"),
            runtime: runtime.join("gh0st-alarm"),
        })
    }

    pub fn prepare(&self) -> io::Result<()> {
        std::fs::create_dir_all(&self.state)?;
        std::fs::create_dir_all(&self.runtime)
    }

    pub fn load(&self) -> io::Result<Book> {
        if let Some(book) = load(&self.state.join("alarms"), Book::parse)? {
            return Ok(book);
        }
        let mut book = Book::default();
        if let Some(old) = load(&self.state.join("alarm"), |text| {
            Alarm::parse(text.trim_end(), true)
        })? {
            book.alarms.push(old);
        }
        Ok(book)
    }

    pub fn receipts(&self) -> io::Result<Receipts> {
        if let Some(new) = load(&self.state.join("occurrences"), parse_receipts)? {
            return Ok(new);
        }
        Ok(load(&self.state.join("fired"), |text| {
            Fired::parse(text.trim_end())
        })?
        .map(|one| (1, one))
        .into_iter()
        .collect())
    }

    fn change<T>(&self, edit: impl FnOnce(&mut Book) -> io::Result<T>) -> io::Result<T> {
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.state.join("edit.lock"))?;
        // SAFETY: this fd stays open throughout the read, edit and atomic write.
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut book = self.load()?;
        let result = edit(&mut book)?;
        config::write_atomic(&self.state.join("alarms"), book.format().as_bytes())?;
        Ok(result)
    }

    pub fn save(&self, alarm: Alarm, set_enabled: bool, now: u64) -> io::Result<u64> {
        self.change(|book| book.put(alarm, set_enabled, &self.receipts()?, now))
    }

    pub fn delete(&self, id: u64) -> io::Result<()> {
        self.change(|book| {
            book.alarms.retain(|alarm| alarm.id != id);
            Ok(())
        })
    }

    pub fn save_receipts(&self, receipts: &Receipts) -> io::Result<()> {
        use std::fmt::Write;
        let mut data = String::new();
        for (id, fired) in receipts {
            let _ = writeln!(data, "{id}\t{}\t{}", fired.revision, fired.day);
        }
        config::write_atomic(&self.state.join("occurrences"), data.as_bytes())
    }

    pub fn active(&self) -> bool {
        self.runtime.join("ringing").is_file()
    }

    pub fn start_ring(&self) -> io::Result<()> {
        std::fs::write(self.runtime.join("ringing"), b"")
    }

    pub fn stop_ring(&self) -> io::Result<()> {
        match std::fs::remove_file(self.runtime.join("ringing")) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

fn load<T>(path: &Path, parse: impl FnOnce(&str) -> Option<T>) -> io::Result<Option<T>> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text)
            .map(Some)
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "invalid alarm state")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn morning(yday: i32, weekday: u32) -> rt::Local {
        rt::Local {
            year: 2026,
            yday,
            weekday,
            month: 0,
            day: yday as u32 + 1,
            hour: 7,
            minute: 0,
        }
    }

    #[test]
    fn weekdays_and_weekends_follow_local_calendar_days() {
        let mut work = Alarm {
            repeat: Repeat::Weekdays,
            ..Alarm::default()
        };
        let mut weekend = Alarm {
            repeat: Repeat::Weekends,
            ..Alarm::default()
        };
        work.arm(0);
        weekend.arm(0);
        for (day, weekday) in [(0, 5), (1, 6), (2, 0), (3, 1)] {
            let local = morning(day, weekday);
            assert_eq!(
                work.due(600, local, None).is_some(),
                (1..=5).contains(&weekday)
            );
            assert_eq!(
                weekend.due(600, local, None).is_some(),
                matches!(weekday, 0 | 6)
            );
        }
        let sunday = morning(2, 0);
        let first = weekend.due(600, sunday, None).unwrap();
        assert_eq!(weekend.due(4200, sunday, Some(&first)), None);
    }

    #[test]
    fn more_than_one_alarm_can_ring_without_sharing_receipts() {
        let mut book = Book::default();
        let draft = Alarm {
            enabled: true,
            ..Alarm::default()
        };
        let mut receipts = Receipts::new();
        let a = book.put(draft, true, &receipts, 570).unwrap();
        let b = book.put(draft, true, &receipts, 570).unwrap();
        let local = morning(0, 5);
        assert_eq!(book.get(a).unwrap().due(599, local, None), None);
        receipts.insert(a, book.get(a).unwrap().due(600, local, None).unwrap());
        assert!(!book.get(a).unwrap().armed(receipts.get(&a)));
        assert!(book
            .get(b)
            .unwrap()
            .due(600, local, receipts.get(&b))
            .is_some());
        let mut edited = book.get(a).unwrap();
        edited.ringtone = Ringtone::Digital;
        book.put(edited, false, &receipts, 1200).unwrap();
        assert!(!book.get(a).unwrap().armed(receipts.get(&a)));
        book.put(edited, true, &receipts, 1200).unwrap();
        assert!(book.get(a).unwrap().armed(receipts.get(&a)));
    }

    #[test]
    fn first_edit_migrates_old_settings_and_preserves_fired_once_alarms() {
        let path =
            std::env::temp_dir().join(format!("gh0st-alarm-migration-{}", std::process::id()));
        let files = Files {
            state: path.join("state"),
            runtime: path.join("run"),
        };
        files.prepare().unwrap();
        let old = "1\t07:45\tfur-elise\t0\t1\t12\t40\n";
        std::fs::write(files.state.join("alarm"), old).unwrap();
        std::fs::write(files.state.join("fired"), "12\t2026320\n").unwrap();
        let (book, receipts) = (files.load().unwrap(), files.receipts().unwrap());
        let original = book.get(1).unwrap();
        assert_eq!(
            (original.minutes, original.ringtone),
            (465, Ringtone::FurElise)
        );
        assert!(!original.armed(receipts.get(&1)));

        let second = files
            .save(
                Alarm {
                    repeat: Repeat::Weekdays,
                    enabled: true,
                    ..Alarm::default()
                },
                true,
                3600,
            )
            .unwrap();
        let reread = files.load().unwrap();
        assert_eq!(reread.get(1), Some(original));
        assert_eq!(reread.get(second).unwrap().repeat, Repeat::Weekdays);
        assert_eq!(
            std::fs::read_to_string(files.state.join("alarm")).unwrap(),
            old
        );
        files.delete(1).unwrap();
        assert!(files.load().unwrap().get(1).is_none());
        assert_eq!(files.load().unwrap().get(second), reread.get(second));
        assert!(files.save(Alarm::default(), true, 3600).unwrap() > second);
        std::fs::remove_dir_all(path).unwrap();
    }
}
