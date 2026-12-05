//! What Files says, in one place.

use gh0st_core::i18n::{language, tr, tr_arg, tr_args, Language};

/// Help's About section.
pub const ABOUT: &str = "Copy or Cut, open another folder, then Paste. Mark \
(4 or Space) takes more than one. Tab flips between two places, A and B. Server \
passwords stay in the keyring; deleted files wait in the Trash.";

/// "1 item", "3 items".
pub fn items(n: usize) -> String {
    if n == 1 {
        tr("1 item").into()
    } else {
        tr_arg("{n} items", "{n}", n)
    }
}

/// "“notes.txt”" for one, "3 items" for more.
pub fn what(names: &[String]) -> String {
    match names {
        [one] => format!("\u{201c}{one}\u{201d}"),
        _ => items(names.len()),
    }
}

/// Worker errors use stable English text on the wire, including in root mode.
pub fn failure(detail: &str) -> String {
    if language() == Language::English {
        return detail.to_owned();
    }
    for (prefix, suffix, template) in [
        ("Can't find ", "", "Can't find {detail}"),
        ("Can't run ssh: ", "", "Can't run ssh: {detail}"),
        (
            "",
            " refused the connection",
            "{detail} refused the connection",
        ),
        ("", " didn't answer", "{detail} didn't answer"),
        ("The server said: ", "", "The server said: {detail}"),
        ("No server named ", "", "No server named {detail}"),
        ("curl failed (", ")", "curl failed ({detail})"),
        ("ssh-keygen failed: ", "", "ssh-keygen failed: {detail}"),
        ("“", "” is taken", "“{detail}” is taken"),
        (
            "“",
            "” isn't there any more",
            "“{detail}” isn't there any more",
        ),
        (
            "Replacing “",
            "” would delete what moves",
            "Replacing “{detail}” would delete what moves",
        ),
        (
            "Replacing “",
            "” would delete what is copied",
            "Replacing “{detail}” would delete what is copied",
        ),
    ] {
        if let Some(value) = detail
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(suffix))
        {
            return tr_arg(template, "{detail}", value);
        }
    }
    if let Some(sizes) = detail
        .strip_prefix("Not enough space: it needs ")
        .and_then(|rest| rest.strip_suffix(" is free"))
        .and_then(|rest| rest.split_once(", "))
    {
        return tr_args(
            "Not enough space: it needs {need}, {free} is free",
            &[("{need}", sizes.0), ("{free}", sizes.1)],
        );
    }
    tr(detail).to_owned()
}

/// A fingerprint in groups of four, so a dialog can wrap it: the hash's
/// name goes, "SHA256:eV9BNqsF" gives "eV9B NqsF".
pub fn grouped(fp: &str) -> String {
    let body = fp.split_once(':').map_or(fp, |(_, b)| b);
    body.chars()
        .collect::<Vec<_>>()
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_errors_preserve_names_and_external_details() {
        use gh0st_core::i18n::set_language;
        set_language(Language::SimplifiedChinese);
        assert_eq!(failure("No permission"), "没有权限");
        assert_eq!(failure("Can't find nas.local"), "找不到 nas.local");
        assert_eq!(failure("“Draft” is taken"), "名称「Draft」已被占用");
        assert_eq!(
            failure("Not enough space: it needs 10 MB, 5 MB is free"),
            "空间不足：需要 10 MB，剩余 5 MB"
        );
        assert_eq!(failure("raw detail"), "raw detail");
        set_language(Language::English);
        assert_eq!(failure("“Draft” is taken"), "“Draft” is taken");
    }

    #[test]
    fn counts_and_names() {
        assert_eq!(items(1), "1 item");
        assert_eq!(what(&["a.txt".into()]), "\u{201c}a.txt\u{201d}");
        assert_eq!(what(&["a".into(), "b".into()]), "2 items");
        assert_eq!(grouped("SHA256:abcdefghi"), "abcd efgh i");
    }
}
