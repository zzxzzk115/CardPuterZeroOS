//! What the app says: group names, short versions, times, and the line
//! under each group. Pure, so the tests read like the screen.

use gh0st_core::i18n::{tr, tr_arg, tr_args};
use gh0st_core::update::{is_kernel_set, Group, Outcome, Package, State};

/// The root update engine writes a language-independent state file.
pub fn failure(outcome: Outcome, detail: &str) -> String {
    match outcome {
        Outcome::Battery => {
            if let Some(percent) = detail
                .strip_prefix("Battery at ")
                .and_then(|text| text.strip_suffix("%: charge it first"))
                .and_then(|text| text.parse::<u8>().ok())
            {
                return tr_arg("Battery at {percent}%: charge it first", "{percent}", percent);
            }
        }
        Outcome::Space => {
            if let Some((needed, free)) = detail
                .strip_prefix("Needs ")
                .and_then(|text| text.strip_suffix(" is"))
                .and_then(|text| text.split_once(" free, "))
            {
                return tr_args(
                    "Needs {needed} free, {free} is",
                    &[("{needed}", needed), ("{free}", free)],
                );
            }
        }
        _ => {}
    }
    tr(detail).into()
}

#[cfg(test)]
#[test]
fn failure_details_translate_using_the_existing_engine_state() {
    use gh0st_core::i18n::{Language, set_language};

    let battery = "Battery at 27%: charge it first";
    let space = "Needs 50 MB free, 20 MB is";
    set_language(Language::English);
    assert_eq!(failure(Outcome::Battery, battery), battery);
    assert_eq!(failure(Outcome::Space, space), space);
    set_language(Language::SimplifiedChinese);
    assert_eq!(failure(Outcome::Battery, battery), "当前电量为 27%，请先充电");
    assert_eq!(failure(Outcome::Space, space), "需要 50 MB 可用空间，当前仅剩 20 MB");
    assert_eq!(failure(Outcome::Error, "E: external detail"), "E: external detail");
    set_language(Language::English);
}

pub fn group_name(g: Group) -> &'static str {
    tr(match g {
        Group::Gh0st => gh0st_core::OS_NAME,
        Group::Security => "Security",
        Group::System => "System",
    })
}

pub fn group_icon(g: Group) -> &'static str {
    match g {
        Group::Gh0st => "gh0st-components",
        Group::Security => "shield",
        Group::System => "package",
    }
}

/// "0.5.0" from our "0.5.0+202611221733.35a14dd" (the build stamp goes),
/// "6.18.60" from a kernel set's "6.18.60-1+rpt1+m5.a3fd3e8+gh0st1". Any
/// other version stays whole: a security fix often differs only in its
/// Debian revision.
pub fn short_version(v: &str) -> &str {
    if let Some((head, stamp)) = v.split_once('+') {
        if stamp.len() > 12 && stamp.as_bytes()[..12].iter().all(u8::is_ascii_digit) {
            return head;
        }
    }
    if v.contains("+rpt") {
        return v.split('-').next().unwrap_or(v);
    }
    v
}

/// The line under a group: what is in it, the important ones first.
pub fn group_note(packages: &[&Package]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for p in packages {
        if p.name == "gh0st" {
            parts.insert(
                0,
                format!(
                    "{} {} → {}",
                    tr(gh0st_core::OS_NAME),
                    short_version(&p.from),
                    short_version(&p.to)
                ),
            );
        } else if p.name == "gh0st-kernel" {
            parts.push(tr_arg(
                "kernel {version}",
                "{version}",
                short_version(&p.to),
            ));
        } else if !is_kernel_set(&p.name) {
            parts.push(p.name.clone());
        }
    }
    parts.join(", ")
}

/// What a package's versions read as: "0.4.1 → 0.5.0", "new 1.2".
pub fn versions(p: &Package) -> String {
    if p.from.is_empty() {
        tr_arg("new {version}", "{version}", short_version(&p.to))
    } else {
        format!("{} → {}", short_version(&p.from), short_version(&p.to))
    }
}

/// "today at 09:12", "yesterday at 21:40", "on 3 Nov".
pub fn when(epoch: u64, now: u64, h24: bool) -> String {
    use gh0st_core::rt;
    let t = rt::local_at(epoch as i64);
    let day = |l: rt::Local| (l.year, l.yday);
    let today = day(rt::local_at(now as i64));
    let yesterday = day(rt::local_at(now as i64 - 86_400));
    let clock = rt::clock_format(t.hour, t.minute, h24);
    if day(t) == today {
        tr_arg("today at {time}", "{time}", clock)
    } else if day(t) == yesterday {
        tr_arg("yesterday at {time}", "{time}", clock)
    } else {
        tr_args(
            "on {day} {month}",
            &[("{day}", &t.day.to_string()), ("{month}", tr(rt::month_short(t.month)))],
        )
    }
}

/// "12 updates", "1 update".
pub fn updates(n: usize) -> String {
    if n == 1 {
        tr("1 update").into()
    } else {
        tr_arg("{count} updates", "{count}", n)
    }
}

/// "a, b and 3 more": a few names, then a count.
pub fn names(n: &[&str]) -> String {
    match n {
        [] => String::new(),
        [one] => one.to_string(),
        [a, b] => tr_args("{a} and {b}", &[("{a}", a), ("{b}", b)]),
        [a, b, rest @ ..] => tr_args(
            "{a}, {b} and {count} more",
            &[("{a}", a), ("{b}", b), ("{count}", &rest.len().to_string())],
        ),
    }
}

/// "2 unused packages": what Remove unused in the menu takes.
pub fn unused(n: usize) -> String {
    if n == 1 {
        tr("1 unused package").into()
    } else {
        tr_arg("{count} unused packages", "{count}", n)
    }
}

/// The caption of the up-to-date screen: the version and the last check.
pub fn current_note(st: &State, gh0st: &str, now: u64, h24: bool) -> String {
    let mut s = format!(
        "{} {} · {}",
        gh0st_core::i18n::tr(gh0st_core::OS_NAME),
        short_version(gh0st),
        channel_name(&st.channel)
    );
    if st.checked > 0 {
        s.push('\n');
        s.push_str(&tr_arg(
            "Checked {time}",
            "{time}",
            when(st.checked, now, h24),
        ));
    }
    if let Some(note) = skipped(st) {
        s.push_str(&format!("\n{note}"));
    }
    s
}

/// "Skipped www.kismetwireless.net, which failed": a source someone else
/// added that the check went on without.
pub fn skipped(st: &State) -> Option<String> {
    match st.skipped.as_slice() {
        [] => None,
        [one] => Some(tr_arg("Skipped {name}, which failed", "{name}", one)),
        [first, rest @ ..] => Some(tr_args(
            "Skipped {first} and {count} more, which failed",
            &[("{first}", first), ("{count}", &rest.len().to_string())],
        )),
    }
}

pub use gh0st_core::update::channel_name;

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, from: &str, to: &str) -> Package {
        Package {
            name: name.into(),
            from: from.into(),
            to: to.into(),
            ..Package::default()
        }
    }

    #[test]
    fn versions_read_short() {
        assert_eq!(short_version("0.5.0+202611221733.35a14dd"), "0.5.0");
        assert_eq!(short_version("6.18.60-1+rpt1+m5.a3fd3e8+gh0st1"), "6.18.60");
        assert_eq!(short_version("2.41-12+deb13u5"), "2.41-12+deb13u5");
        assert_eq!(short_version("1:9.2p1-2"), "1:9.2p1-2");
        assert_eq!(versions(&pkg("x", "", "1.2-3")), "new 1.2-3");
    }

    #[test]
    fn a_group_says_gh0st_first_and_the_kernel_once() {
        let g = pkg(
            "gh0st",
            "0.4.1+202611201200.1a2b3c4",
            "0.5.0+202611221733.35a14dd",
        );
        let k = pkg("gh0st-kernel", "", "6.18.60-1+rpt1+m5.a3+gh0st2");
        let m = pkg("gh0st-panel-modules", "", "6.18.60-1");
        let t = pkg("gh0st-term", "", "0.5.0");
        assert_eq!(
            group_note(&[&t, &k, &m, &g]),
            "ZeroPage OS 0.4.1 → 0.5.0, gh0st-term, kernel 6.18.60"
        );
    }

    #[test]
    fn counts_read_as_words() {
        assert_eq!(updates(1), "1 update");
        assert_eq!(updates(12), "12 updates");
    }
}
