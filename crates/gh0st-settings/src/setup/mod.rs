//! First-boot setup (docs/setup.md): the welcome, a tour of the keys and the
//! design system, then the settings, and the hand-over to the shell. It runs
//! as root before any user session, as `gh0st-settings --setup`, and can't
//! be closed.

mod account;
mod clock;
mod finish;
mod language;
mod state;
pub mod tour;

use crate::app::{Embed, Settings};
use crate::model::PageId;
use gh0st_app::prelude::*;
use gh0st_app::run_setup;
use gh0st_core::backlight::Backlight;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub use language::LanguagePage;
pub use state::Answers;

/// What the steps share.
pub type Shared = Rc<RefCell<Answers>>;

/// The root helper, through pkexec as Settings calls it. Setup runs as
/// root, so its gated verbs ask no password.
use gh0st_app::helper::{PATH as HELPER, failure};

/// The account's step: welcome, the optional notice, the training intro and
/// lessons, then five settings. A resume never starts past it because the
/// password isn't saved.
const ACCOUNT: usize = 3 + tour::LESSONS + 5;

/// A system file setup reads or writes, under `$GH0ST_SETUP_ROOT` when set,
/// for a host run.
fn path(p: &str) -> PathBuf {
    match std::env::var_os("GH0ST_SETUP_ROOT") {
        Some(root) => PathBuf::from(root).join(p.trim_start_matches('/')),
        None => PathBuf::from(p),
    }
}

pub fn run() -> ! {
    light_up();
    let answers = Rc::new(RefCell::new(state::load()));
    run_setup(steps(answers))
}

/// Welcome with the language choice, then the training and settings.
pub fn steps(a: Shared) -> Steps {
    let at = {
        let answers = a.borrow();
        answers.language.map_or(0, |_| answers.step.min(ACCOUNT))
    };
    let language = a.clone();
    let training = a.clone();
    let mut s = Steps::new("")
        .step(move |_| LanguagePage::new(language.clone()))
        .optional(|_| tour::PRERELEASE.then_some(tour::Notice))
        .step(move |_| tour::TrainingIntro::new(training.clone()))
        .part("Training");
    for n in 0..tour::LESSONS {
        let a = a.clone();
        s = s.optional(move |label| {
            let tour = a.borrow().tour;
            tour.then(|| tour::Lesson::new(n, label, a.clone()))
        });
    }
    let (acct, fin, save) = (a.clone(), a.clone(), a);
    s.part("Setup")
        .step(embed(PageId::Country, true, false))
        .step(embed(PageId::CountryZones, true, false))
        .step(embed(PageId::Privacy, false, true))
        .step(embed(PageId::Wifi, true, false))
        .optional(|label| (!clock::synced()).then(|| clock::DateTime::new(label)))
        .step(move |label| account::Account::new(label, acct.clone()))
        .step(embed(PageId::Look, false, true))
        .step(move |label| finish::Finish::new(label, fin.clone()))
        .from(at)
        .on_step(move |i| {
            let mut a = save.borrow_mut();
            a.step = i;
            state::save(&a);
        })
}

fn embed(page: PageId, skip: bool, done: bool) -> impl FnMut(&str) -> Settings + 'static {
    move |label| {
        Settings::embedded(Embed {
            page: page.clone(),
            label: label.into(),
            skip,
            done,
        })
    }
}

/// No shell runs yet to light the panel.
fn light_up() {
    if let Some(bl) = Backlight::find(Path::new("/sys/class/backlight")) {
        if bl.get().is_none_or(|r| bl.percent(r) < 30) {
            let _ = bl.set(bl.raw(80));
        }
    }
}
