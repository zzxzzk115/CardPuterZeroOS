use crate::model::{Alarm, Book, Files};
use crate::playback::{Clip, Playback};
use gh0st_core::i18n::{set_language, tr, tr_arg, Language};
use gh0st_core::{config, notify, rt, status};
use std::fs::OpenOptions;
use std::io;
use std::os::fd::AsRawFd;

const RING_LIMIT_MS: u64 = 60_000;
const SILENCE_MS: u64 = 700;

struct Ring {
    alarms: Vec<Alarm>,
    clip: Clip,
    playing: Option<Playback>,
    next: u64,
    until: u64,
}

impl Ring {
    fn new(alarms: Vec<Alarm>, now: u64) -> Self {
        let clip = Clip::new(alarms[0].ringtone);
        Self {
            alarms,
            clip,
            playing: None,
            next: now,
            until: now + RING_LIMIT_MS,
        }
    }

    fn exists_in(&self, book: &Book) -> bool {
        self.alarms.iter().any(|&alarm| {
            book.get(alarm.id)
                .is_some_and(|a| a.enabled && a.same_schedule(alarm))
        })
    }

    fn play_if_due(&mut self, files: &Files, now: u64) {
        if now < self.next {
            return;
        }
        if self.playing.as_mut().is_some_and(|p| !p.finished()) {
            self.next = now + SILENCE_MS;
            return;
        }
        self.playing = match self.clip.play(&files.runtime) {
            Ok(player) => Some(player),
            Err(error) => {
                eprintln!("gh0st-alarm: sound: {error}");
                None
            }
        };
        self.next = now + self.clip.duration_ms() + SILENCE_MS;
    }
}

fn announce(alarms: &[Alarm], epoch: u64) {
    set_language(Language::of(&config::Config::load(&config::default_path())));
    let time = alarms[0].time();
    let title = if alarms.len() == 1 {
        tr("Alarm ringing").into()
    } else {
        tr_arg("{count} alarms ringing", "{count}", alarms.len())
    };
    if let Err(error) = notify::post(
        &notify::user_dir(),
        &notify::Notice {
            app: "alarm".into(),
            tag: "ringing".into(),
            title,
            body: tr_arg("Alarm set for {time}", "{time}", time),
            tone: notify::Tone::Warning,
            time: epoch,
            ..Default::default()
        },
    ) {
        eprintln!("gh0st-alarm: notification: {error}");
    }
}

fn clear(files: &Files) -> io::Result<()> {
    files.stop_ring()?;
    notify::remove(&notify::user_dir(), "alarm", "ringing")
}

pub fn run() -> io::Result<()> {
    let files = Files::from_env()?;
    files.prepare()?;
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(files.runtime.join("service.lock"))?;
    // SAFETY: lock is an owned fd and stays open for the service's lifetime.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(io::Error::last_os_error());
    }
    clear(&files)?;
    let watch = status::Watch::dirs(&[&files.state, &files.runtime])?;
    let signals = rt::Signals::install(&[libc::SIGTERM, libc::SIGINT])?;
    let mut fds = [rt::pollfd(watch.fd()), rt::pollfd(signals.fd())];
    let result = run_loop(&files, &watch, &signals, &mut fds);
    result.and(clear(&files))
}

fn run_loop(
    files: &Files,
    watch: &status::Watch,
    signals: &rt::Signals,
    fds: &mut [libc::pollfd; 2],
) -> io::Result<()> {
    let mut ringing: Option<Ring> = None;
    loop {
        let epoch = notify::now_secs();
        let now = rt::now_ms();
        let book = files.load();
        if ringing.as_ref().is_some_and(|r| {
            now >= r.until || !files.active() || book.as_ref().is_ok_and(|b| !r.exists_in(b))
        }) {
            ringing = None;
            clear(files)?;
        }
        let armed = match (book, files.receipts()) {
            (Ok(book), Ok(mut receipts)) => {
                let local = rt::local_at(epoch as i64);
                let mut due = Vec::new();
                for alarm in &book.alarms {
                    if let Some(fired) = alarm.due(epoch, local, receipts.get(&alarm.id)) {
                        due.push(*alarm);
                        receipts.insert(alarm.id, fired);
                    }
                }
                if !due.is_empty() {
                    // One audio stream for alarms in the same minute.
                    // Save every receipt together before starting the stream.
                    receipts.retain(|id, _| book.get(*id).is_some());
                    files.save_receipts(&receipts)?;
                    files.start_ring()?;
                    announce(&due, epoch);
                    ringing = Some(Ring::new(due, now));
                }
                book.alarms.iter().any(|a| a.armed(receipts.get(&a.id)))
            }
            (Err(error), _) | (_, Err(error)) => {
                eprintln!("gh0st-alarm: settings: {error}");
                false
            }
        };
        let deadline = match &mut ringing {
            Some(ring) => {
                ring.play_if_due(files, now);
                Some(ring.next.min(ring.until))
            }
            None => armed.then_some(now + (60 - epoch % 60) * 1000),
        };
        rt::wait(fds, deadline)?;
        if rt::readable(&fds[1]) && !signals.drain().is_empty() {
            return Ok(());
        }
        if rt::readable(&fds[0]) {
            watch.drain();
        }
    }
}
