//! What the Store says, in one place.

use gh0st_app::Tone;
use gh0st_core::i18n::{tr, tr_arg, tr_args};
use gh0st_core::store::{Flags, Outcome};
use gh0st_core::update::size_text;

/// Help's About section.
const ABOUT: &str = "The apps and their list come from M5Stack. Gh0st \
signs a copy of the list so it arrives unchanged, but doesn't review the \
apps. Each runs in its own sandbox, apart from your secrets and other apps. \
An app's setup can run as root, and some apps ask for root as they run, \
outside any sandbox: the Store asks before installing one that does. No \
account, no device ID.";

pub fn about() -> &'static str {
    tr(ABOUT)
}

/// For a description the device can't draw.
pub fn unreadable_description() -> &'static str {
    tr("This app description contains characters the device can't display.")
}

/// The risks an app's package brings, short, then what it uses.
pub fn flags(f: Flags) -> (Vec<&'static str>, Vec<&'static str>) {
    let warn = [
        (Flags::SCRIPTS, "Setup runs as root"),
        (Flags::PATHS, "System files"),
        (Flags::SERVICE, "Service"),
        (Flags::ROOT, "Runs as root, outside its sandbox"),
        (Flags::KEYS, "Reads the keys of apps you allow"),
    ]
    .into_iter()
    .filter(|(b, _)| f.has(*b))
    .map(|(_, w)| tr(w))
    .collect();
    let uses = [
        (Flags::NETWORK, "network"),
        (Flags::CAMERA, "camera"),
        (Flags::MICROPHONE, "microphone"),
        (Flags::HARDWARE, "pins and Grove"),
        (Flags::DISPLAY, "external display"),
        (Flags::IMU, "motion sensor"),
    ]
    .into_iter()
    .filter(|(b, _)| f.has(*b))
    .map(|(_, w)| tr(w))
    .collect();
    (warn, uses)
}

/// The flags as pills for the app's page: risks first, in warning, then
/// what it uses.
pub fn pills(f: Flags) -> Vec<(&'static str, Tone)> {
    [
        (Flags::SCRIPTS, "Root setup", Tone::Warning),
        (Flags::PATHS, "System files", Tone::Warning),
        (Flags::SERVICE, "Service", Tone::Warning),
        (Flags::ROOT, "Root", Tone::Warning),
        (Flags::KEYS, "Keys", Tone::Warning),
        (Flags::NETWORK, "Network", Tone::Info),
        (Flags::CAMERA, "Camera", Tone::Info),
        (Flags::MICROPHONE, "Mic", Tone::Info),
        (Flags::HARDWARE, "Pins", Tone::Info),
        (Flags::DISPLAY, "Display", Tone::Info),
        (Flags::IMU, "Motion", Tone::Info),
    ]
    .into_iter()
    .filter(|(b, _, _)| f.has(*b))
    .map(|(_, w, t)| (tr(w), t))
    .collect()
}

/// A known catalog category's icon and label. Future categories keep their catalog name.
pub fn category(name: &str, compact: bool) -> (&'static str, &str) {
    let (icon, label) = match name {
        "Games" => ("gamepad-2", "Games"),
        "Radio & Comms" => ("radio-tower", "Radio"),
        "Hardware & IoT" => ("cpu", "Hardware"),
        "System Tools" => ("wrench", "Tools"),
        "Media" => ("music", "Media"),
        "Creative & Office" => ("palette", "Creative"),
        "Security" => ("shield", "Security"),
        "Lifestyle" => ("heart", "Lifestyle"),
        "AI" => ("sparkles", "AI"),
        "Development" => ("code-xml", "Dev"),
        "Education" => ("graduation-cap", "Learn"),
        "Emulators" => ("joystick", "Emulators"),
        other => return ("package", other),
    };
    (icon, tr(if compact { label } else { name }))
}

/// The risks as a sentence, for the install question: "It runs setup as
/// root and starts a service."
pub fn risks(f: Flags) -> String {
    let parts: Vec<&str> = [
        (Flags::SCRIPTS, "runs setup as root"),
        (Flags::PATHS, "changes system files"),
        (Flags::SERVICE, "starts a service"),
    ]
    .into_iter()
    .filter(|(b, _)| f.has(*b))
    .map(|(_, w)| tr(w))
    .collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => tr_arg("It {actions}.", "{actions}", one),
        [rest @ .., last] => tr_args(
            "It {actions} and {last}.",
            &[("{actions}", &rest.join(tr(", "))), ("{last}", last)],
        ),
    }
}

/// What installing an app adds besides it: "Also installs gpg and zstd,
/// which it uses."
pub fn adds(pkgs: &[String]) -> String {
    let list = match pkgs {
        [] => return String::new(),
        [one] => one.clone(),
        [rest @ .., last] => tr_args(
            "{items} and {last}",
            &[("{items}", &rest.join(tr(", "))), ("{last}", last)],
        ),
    };
    tr_arg("Also installs {items}, which it uses.", "{items}", list)
}

/// The question for an app that asks for root as it runs: its title and
/// line. Allow is stock's way; the other asks for the password each time.
pub fn root_question(title: &str) -> (String, String) {
    (
        tr_arg("{title} needs root", "{title}", title),
        tr("Allow it without your password, as on stock firmware? Settings > Apps can undo it.")
            .into(),
    )
}

/// "Uses network, camera".
pub fn uses(uses: &[&str]) -> String {
    if uses.is_empty() {
        String::new()
    } else {
        tr_arg("Uses {items}", "{items}", uses.join(tr(", ")))
    }
}

/// A failed run, for a toast: what went wrong, in a few words.
pub fn outcome(o: Outcome, op: &str, title: &str) -> String {
    match o {
        Outcome::Offline => tr("No network: join Wi-Fi in Settings").into(),
        Outcome::BadSignature => tr("The app list failed its signature check").into(),
        Outcome::Stale => tr("The app list is out of date. Try again later").into(),
        Outcome::Clock => tr("The clock is behind: set it in Settings").into(),
        Outcome::Checksum => tr_arg(
            "{title} didn't match the list. Nothing changed",
            "{title}",
            title,
        ),
        Outcome::Depends => tr_arg(
            "{title} needs a package ZeroPage OS lacks",
            "{title}",
            title,
        ),
        Outcome::Locked => tr("Another install is running. Try again soon").into(),
        Outcome::Space => tr("Not enough space").into(),
        Outcome::Battery => tr("Battery low: charge to install").into(),
        _ if op == "refresh" => tr("Couldn't get the app list").into(),
        _ if op == "remove" => tr_arg("Couldn't remove {title}", "{title}", title),
        _ => tr_arg("Couldn't install {title}", "{title}", title),
    }
}

/// "AcidZero · 0.2.0 · 58 KB".
pub fn line(author: &str, version: &str, size: u64) -> String {
    let mut parts = Vec::new();
    if !author.is_empty() {
        parts.push(author.to_string());
    }
    parts.push(version.to_string());
    parts.push(size_text(size));
    parts.join(" \u{b7} ")
}

pub fn apps(n: usize) -> String {
    match n {
        1 => tr("1 app").into(),
        n => tr_arg("{count} apps", "{count}", n),
    }
}

pub fn updates(n: usize) -> String {
    match n {
        1 => tr("1 app update").into(),
        n => tr_arg("{count} app updates", "{count}", n),
    }
}

/// How long ago the list was fetched: "today", "3 days ago".
pub fn age(secs: u64) -> String {
    match secs / 86_400 {
        0 => tr("today").into(),
        1 => tr("yesterday").into(),
        n => tr_arg("{count} days ago", "{count}", n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_split_risks_from_uses() {
        let (warn, uses_) = flags(Flags::parse("scripts,network,camera"));
        assert_eq!(warn, ["Setup runs as root"]);
        assert_eq!(uses(&uses_), "Uses network, camera");
        assert_eq!(uses(&[]), "");
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(adds(&p(&[])), "");
        assert_eq!(adds(&p(&["zstd"])), "Also installs zstd, which it uses.");
        assert_eq!(
            adds(&p(&["alsa-utils", "gpg", "zstd"])),
            "Also installs alsa-utils, gpg and zstd, which it uses."
        );
    }

    #[test]
    fn risks_read_as_a_sentence() {
        assert_eq!(risks(Flags::parse("network")), "");
        assert_eq!(risks(Flags::parse("service")), "It starts a service.");
        assert_eq!(
            risks(Flags::parse("scripts,paths,service")),
            "It runs setup as root, changes system files and starts a service."
        );
    }

    #[test]
    fn a_line_skips_a_missing_author() {
        assert_eq!(line("", "1.0", 2048), "1.0 \u{b7} 2 kB");
    }
}
