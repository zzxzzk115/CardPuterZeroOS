//! BlueZ's errors in words. `crate::bluez` talks to BlueZ; this only says
//! what went wrong.

/// A failed pair, connect, disconnect or forget of `name`, from BlueZ's
/// error name and text: what to do next, where there is something to do.
use gh0st_core::i18n::{tr, tr_arg};
pub fn explain(err: &str, name: &str) -> String {
    let has = |words: &[&str]| words.iter().any(|w| err.contains(w));
    if has(&[
        "ConnectionAttemptFailed",
        "page-timeout",
        "Page Timeout",
        "Host is down",
        "DoesNotExist",
    ]) {
        tr_arg(
            "{name} didn't answer. Is it on and in pairing mode?",
            "{name}",
            name,
        )
    } else if has(&["AuthenticationFailed", "AuthenticationRejected", "Rejected"]) {
        tr_arg("{name} refused to pair", "{name}", name)
    } else if has(&["AuthenticationCanceled", "AuthenticationTimeout"]) {
        tr_arg("{name} stopped pairing. Try again", "{name}", name)
    } else if has(&["profile-unavailable"]) {
        tr_arg("{name} has nothing this device can use", "{name}", name)
    } else if has(&["InProgress", "Busy"]) {
        tr("Bluetooth is busy. Try again").into()
    } else if has(&["NotReady"]) {
        tr("Bluetooth is off").into()
    } else {
        tr_arg("Couldn't reach {name}", "{name}", &name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_pairing_error_preserves_the_device_name() {
        use gh0st_core::i18n::{set_language, Language};
        set_language(Language::SimplifiedChinese);
        assert_eq!(
            explain("org.bluez.Error.AuthenticationRejected", "JBL"),
            "JBL 拒绝配对"
        );
        set_language(Language::English);
    }

    #[test]
    fn failures_say_what_to_do() {
        let say = |err| explain(err, "JBL");
        assert_eq!(
            say("org.bluez.Error.ConnectionAttemptFailed: Page Timeout"),
            "JBL didn't answer. Is it on and in pairing mode?"
        );
        assert_eq!(
            say("org.bluez.Error.Failed: br-connection-page-timeout"),
            "JBL didn't answer. Is it on and in pairing mode?"
        );
        assert_eq!(
            say("org.bluez.Error.AuthenticationRejected: Authentication Rejected"),
            "JBL refused to pair"
        );
        assert_eq!(
            say("org.bluez.Error.Failed: br-connection-profile-unavailable"),
            "JBL has nothing this device can use"
        );
        assert_eq!(
            say("org.bluez.Error.Failed: Input/output error"),
            "Couldn't reach JBL"
        );
    }
}
