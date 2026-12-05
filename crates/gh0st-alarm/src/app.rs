use crate::model::{Alarm, Book, Files, Receipts, Repeat, Ringtone, MAX_ALARMS};
use crate::wheel::Wheel;
use gh0st_app::prelude::*;
use gh0st_core::i18n::{tr, tr_arg};
use gh0st_core::{notify, rt, status};

const DELETE: u32 = 1;

enum View {
    Home,
    Editor,
    Time(Wheel),
    Ringtones,
}

pub struct PageAlarm {
    files: Option<Files>,
    book: Book,
    receipts: Receipts,
    ringing: bool,
    readable: bool,
    list: List,
    editor: List,
    ringtones: List,
    view: View,
    draft: Alarm,
    initial_enabled: bool,
    preview: Option<Job>,
    watch: Option<(status::Watch, Watch)>,
}

impl PageAlarm {
    pub fn new() -> Self {
        Self {
            files: Files::from_env().ok(),
            book: Book::default(),
            receipts: Receipts::new(),
            ringing: false,
            readable: false,
            list: List::new(),
            editor: List::new(),
            ringtones: List::new(),
            view: View::Home,
            draft: Alarm::default(),
            initial_enabled: false,
            preview: None,
            watch: None,
        }
    }

    fn refresh(&mut self) {
        let Some(files) = &self.files else { return };
        self.ringing = files.active();
        match (files.load(), files.receipts()) {
            (Ok(book), Ok(receipts)) => {
                self.book = book;
                self.receipts = receipts;
                self.readable = true;
            }
            (Err(error), _) | (_, Err(error)) => {
                self.readable = false;
                eprintln!("gh0st-alarm: settings: {error}");
            }
        }
    }

    fn select(&mut self, id: u64) {
        if let Some(i) = self.book.alarms.iter().position(|alarm| alarm.id == id) {
            self.list.select(i);
        }
    }

    fn save(&mut self, alarm: Alarm, set_enabled: bool, cx: &mut Cx) -> bool {
        let Some(files) = &self.files else {
            return false;
        };
        let id = match files.save(alarm, set_enabled, notify::now_secs()) {
            Ok(id) => id,
            Err(error) => {
                eprintln!("gh0st-alarm: save: {error}");
                cx.toast_tone(Tone::Critical, "Could not save the alarm");
                return false;
            }
        };
        self.refresh();
        self.select(id);
        cx.redraw();
        true
    }

    fn add(&mut self, cx: &mut Cx) {
        if self.book.alarms.len() >= MAX_ALARMS {
            cx.toast(&tr_arg(
                "You can set up to {count} alarms",
                "{count}",
                MAX_ALARMS,
            ));
            return;
        }
        let local = rt::local_at(notify::now_secs() as i64);
        let next_minute = ((local.hour * 60 + local.minute + 1) % 1440) as u16;
        self.draft = Alarm::default();
        self.draft.minutes = next_minute;
        self.draft.enabled = true;
        self.editor = List::new();
        self.view = View::Time(Wheel::new(next_minute, true));
    }

    fn selected(&self) -> Option<Alarm> {
        self.book.alarms.get(self.list.selected()).copied()
    }

    fn preview_tone(&self) -> Option<Ringtone> {
        match self.view {
            View::Home => self.selected().map(|alarm| alarm.ringtone),
            View::Editor => Some(self.draft.ringtone),
            View::Ringtones => Ringtone::ALL.get(self.ringtones.selected()).copied(),
            View::Time(_) => None,
        }
    }

    fn preview_or_stop(&mut self, cx: &mut Cx) {
        self.refresh();
        if self.ringing {
            if let Some(files) = &self.files
                && let Err(error) = files.stop_ring()
            {
                eprintln!("gh0st-alarm: stop: {error}");
                cx.toast_tone(Tone::Critical, "Could not stop the alarm");
                return;
            }
            self.refresh();
            cx.redraw();
        } else if self.preview.is_none()
            && let Some(tone) = self.preview_tone()
        {
            if let Ok(program) = std::env::current_exe()
                && let Some(program) = program.to_str()
            {
                self.preview = Some(cx.spawn(&[program, "--preview", tone.id()]));
            } else {
                cx.toast_tone(Tone::Warning, "Could not preview the ringtone");
            }
        }
    }

    fn home_key(&mut self, key: Key, cx: &mut Cx) {
        if key == Key::Soft(7) || (key == Key::Enter && self.book.alarms.is_empty()) {
            self.add(cx);
            return;
        }
        match self.list.key(key) {
            Some(Action::Open(i)) => {
                if let Some(alarm) = self.book.alarms.get(i) {
                    self.draft = *alarm;
                    self.draft.enabled = alarm.armed(self.receipts.get(&alarm.id));
                    self.initial_enabled = self.draft.enabled;
                    self.editor = List::new();
                    self.view = View::Editor;
                }
            }
            Some(Action::Change(i, _)) => {
                if let Some(mut alarm) = self.book.alarms.get(i).copied() {
                    alarm.enabled = !alarm.armed(self.receipts.get(&alarm.id));
                    self.save(alarm, true, cx);
                }
            }
            _ => {}
        }
    }

    fn editor_key(&mut self, key: Key, cx: &mut Cx) {
        match key {
            Key::Soft(7) => {
                let set_enabled = self.draft.id == 0 || self.draft.enabled != self.initial_enabled;
                if self.save(self.draft, set_enabled, cx) {
                    self.view = View::Home;
                    cx.toast("Alarm set");
                }
                return;
            }
            Key::Soft(5) if self.draft.id != 0 => {
                let time = tr_arg("Remove the {time} alarm?", "{time}", self.draft.time());
                cx.ask(
                    DELETE,
                    Dialog::confirm("Delete alarm?", &time).yes("delete").hold(),
                );
                return;
            }
            _ => {}
        }
        match self.editor.key(key) {
            Some(Action::Open(0)) => self.view = View::Time(Wheel::new(self.draft.minutes, false)),
            Some(Action::Open(1) | Action::Change(1, _)) => {
                self.draft.enabled = !self.draft.enabled
            }
            Some(Action::Open(2)) => self.draft.repeat = self.draft.repeat.step(1),
            Some(Action::Change(2, direction)) => {
                self.draft.repeat = self.draft.repeat.step(direction)
            }
            Some(Action::Open(3)) => {
                let index = Ringtone::ALL
                    .iter()
                    .position(|&tone| tone == self.draft.ringtone);
                self.ringtones = List::new();
                self.ringtones.select(index.unwrap_or(0));
                self.view = View::Ringtones;
            }
            _ => {}
        }
    }

    fn draw_home(&self, ui: &mut Ui) {
        if self.book.alarms.is_empty() {
            return ui.notice(
                "bell",
                None,
                "No alarms yet",
                "Add your first alarm.",
                &[("Enter", "add")],
            );
        }
        let times: Vec<String> = self.book.alarms.iter().map(|a| a.time()).collect();
        let labels: Vec<String> = self
            .book
            .alarms
            .iter()
            .map(|a| {
                let repeat = repeat_label(a.repeat);
                if a.armed(self.receipts.get(&a.id)) {
                    repeat.into()
                } else {
                    tr_arg("{repeat} · Off", "{repeat}", repeat)
                }
            })
            .collect();
        let rows: Vec<Row> = times
            .iter()
            .zip(&labels)
            .map(|(time, label)| Row::link(time).value(label).icon("bell"))
            .collect();
        ui.list(&self.list, &rows);
    }

    fn draw_editor(&self, ui: &mut Ui) {
        let time = self.draft.time();
        let rows = [
            Row::link(tr("Alarm time")).icon("clock").value(&time),
            Row::toggle(tr("Alarm enabled"), self.draft.enabled).icon("bell"),
            Row::choice(tr("Alarm repeat"), repeat_label(self.draft.repeat)).icon("repeat"),
            Row::link(tr("Ringtone"))
                .icon("music")
                .value(ringtone_label(self.draft.ringtone)),
        ];
        ui.list(&self.editor, &rows);
    }
}

impl Page for PageAlarm {
    fn title(&self) -> &str {
        tr(match self.view {
            View::Home => "Alarm",
            View::Editor if self.draft.id == 0 => "New alarm",
            View::Editor => "Edit alarm",
            View::Time(_) => "Set alarm time",
            View::Ringtones => "Ringtones",
        })
    }

    fn icon(&self) -> &str {
        "bell"
    }

    fn status(&self) -> Option<(&str, Tone)> {
        self.ringing.then(|| (tr("Ringing"), Tone::Warning))
    }

    fn about(&self) -> &str {
        tr(match self.view {
            View::Time(_) => "Use F and X to scroll. Use Z, C or Tab to switch columns. Press Enter to keep the selected time.",
            _ => "Set separate alarms for one day, every day, weekdays or weekends. Alarms sound while the system is running, even with the screen off.",
        })
    }

    fn start(&mut self, cx: &mut Cx) {
        if let Some(files) = &self.files
            && let Err(error) = files.prepare()
        {
            eprintln!("gh0st-alarm: setup: {error}");
        }
        self.refresh();
        #[cfg(target_os = "linux")]
        if let Some(files) = &self.files
            && let Ok(watch) = status::Watch::dirs(&[&files.state, &files.runtime])
        {
            let id = cx.watch(watch.fd());
            self.watch = Some((watch, id));
        }
    }

    fn front(&mut self, front: bool, cx: &mut Cx) {
        if front {
            #[cfg(target_os = "linux")]
            if let (Some((watch, _)), Some(files)) = (&self.watch, &self.files) {
                watch.add(&files.runtime);
            }
            self.refresh();
            cx.redraw();
        }
    }

    fn ready(&mut self, id: Watch, cx: &mut Cx) {
        if let Some((watch, key)) = &self.watch
            && *key == id
            && watch.drain()
        {
            self.refresh();
            cx.redraw();
        }
    }

    fn stop(&mut self, cx: &mut Cx) {
        if let Some((_, id)) = self.watch.take() {
            cx.unwatch(id);
        }
    }

    fn bars(&self) -> Bars {
        let mut bars = Bars::top();
        if self.readable {
            bars = match self.view {
                View::Home => bars.chip(7, Chip::new("plus", "Add").main()),
                View::Editor => {
                    if self.draft.id != 0 {
                        bars = bars.chip(5, Chip::new("trash-2", "Delete").danger());
                    }
                    bars.chip(7, Chip::new("check", "Save").main())
                }
                View::Time(_) => bars.chip(7, Chip::new("check", "Select").main()),
                View::Ringtones => bars,
            };
        }
        if self.ringing {
            bars.chip(6, Chip::new("square", "Stop").main())
        } else if self.readable && self.preview_tone().is_some() {
            bars.chip(6, Chip::new("play", "Preview").busy(self.preview.is_some()))
        } else {
            bars
        }
    }

    fn back(&mut self, cx: &mut Cx) -> bool {
        self.view = match &self.view {
            View::Home => return true,
            View::Editor => View::Home,
            View::Time(wheel) if wheel.adding => View::Home,
            View::Time(_) | View::Ringtones => View::Editor,
        };
        cx.redraw();
        false
    }

    fn key(&mut self, key: Key, cx: &mut Cx) {
        if key == Key::Soft(6) {
            self.preview_or_stop(cx);
            return;
        }
        if !self.readable {
            return;
        }
        match &mut self.view {
            View::Home => self.home_key(key, cx),
            View::Editor => self.editor_key(key, cx),
            View::Time(wheel) => {
                if matches!(key, Key::Enter | Key::Soft(7)) {
                    self.draft.minutes = wheel.minutes();
                    self.view = View::Editor;
                } else {
                    wheel.key(key);
                }
            }
            View::Ringtones => {
                if let Some(Action::Open(index)) = self.ringtones.key(key) {
                    self.draft.ringtone = Ringtone::ALL[index];
                    self.view = View::Editor;
                }
            }
        }
    }

    fn click(&mut self, from: (i32, i32), to: (i32, i32), cx: &mut Cx) {
        if !self.readable {
            return;
        }
        let list = match self.view {
            View::Home if !self.book.alarms.is_empty() => &mut self.list,
            View::Editor => &mut self.editor,
            View::Ringtones => &mut self.ringtones,
            _ => return,
        };
        if let Some(index) = list.clicked(from, to) {
            list.select(index);
            self.key(Key::Enter, cx);
        }
    }

    fn answer(&mut self, id: u32, answer: Answer, cx: &mut Cx) {
        if let (DELETE, Answer::Yes(_), Some(files)) = (id, answer, &self.files) {
            if let Err(error) = files.delete(self.draft.id) {
                eprintln!("gh0st-alarm: delete: {error}");
                cx.toast_tone(Tone::Critical, "Could not delete the alarm");
                return;
            }
            self.refresh();
            self.view = View::Home;
            cx.toast("Alarm deleted");
            cx.redraw();
        }
    }

    fn job(&mut self, job: Job, event: JobEvent, cx: &mut Cx) {
        if self.preview == Some(job) {
            match event {
                JobEvent::Line(line) => eprintln!("gh0st-alarm: preview: {line}"),
                JobEvent::Done(code) => {
                    self.preview = None;
                    if code != Some(0) {
                        cx.toast_tone(Tone::Warning, "Could not preview the ringtone");
                    }
                    cx.redraw();
                }
            }
        }
    }

    fn draw(&self, ui: &mut Ui) {
        if !self.readable {
            return ui.message("triangle-alert", "Could not read alarm settings");
        }
        match &self.view {
            View::Home => self.draw_home(ui),
            View::Editor => self.draw_editor(ui),
            View::Time(wheel) => wheel.draw(ui),
            View::Ringtones => {
                let rows = Ringtone::ALL.map(|tone| {
                    Row::pick(ringtone_label(tone), self.draft.ringtone == tone).icon("music")
                });
                ui.list(&self.ringtones, &rows);
            }
        }
    }
}

fn repeat_label(repeat: Repeat) -> &'static str {
    tr(match repeat {
        Repeat::Once => "Once only",
        Repeat::Daily => "Every day",
        Repeat::Weekdays => "Weekdays",
        Repeat::Weekends => "Weekends",
    })
}

fn ringtone_label(tone: Ringtone) -> &'static str {
    tr(match tone {
        Ringtone::TwinBell => "Twin bell",
        Ringtone::Digital => "Digital beep",
        Ringtone::Westminster => "Westminster chimes",
        Ringtone::FurElise => "Für Elise",
    })
}
