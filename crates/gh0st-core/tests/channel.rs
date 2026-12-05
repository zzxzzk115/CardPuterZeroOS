//! The displayed sources reflect whether the ZeroPage feed is configured.

use gh0st_core::update::State;

#[test]
fn the_channel_is_the_source_not_the_last_check() {
    let dir = std::env::temp_dir().join(format!("gh0st-channel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("state"), "checked=1\noutcome=ok\nchannel=edge\n").unwrap();
    let feed = dir.join("zeropage.sources");
    // SAFETY: this binary runs one test; nothing else reads the environment.
    unsafe {
        std::env::set_var("GH0ST_UPDATE_STATE", &dir);
        std::env::set_var("GH0ST_UPDATE_FEED", &feed);
    }
    assert_eq!(
        State::load().channel,
        "debian",
        "a previous Gh0st edge state does not enable an OS feed"
    );
    std::fs::write(&feed, "Suites: stable\n").unwrap();
    assert_eq!(State::load().channel, "zeropage");
    std::fs::remove_dir_all(&dir).unwrap();
}
