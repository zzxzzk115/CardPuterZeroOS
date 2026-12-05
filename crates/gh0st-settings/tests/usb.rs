//! Settings > USB: Enter on Auto-mount drives turns the shell's mounting
//! on insert off and on again.

use gh0st_app::testing::Driver;
use gh0st_core::config::{Config, key};
use gh0st_settings::app::{Embed, Settings};
use gh0st_settings::model::PageId;

mod common;
use common::stub_tools;

#[test]
fn enter_turns_mounting_on_insert_off_and_on() {
    stub_tools();
    let mut d = Driver::new(Settings::embedded(Embed {
        page: PageId::Usb,
        label: "USB".into(),
        skip: false,
        done: false,
    }));
    d.wait(5_000);
    let path = d.home().with_file_name("config.json");
    assert!(Config::load(&path).drive_automount());
    d.keys("enter");
    let c = Config::load(&path);
    assert_eq!(c.get_bool(key::DRIVE_AUTOMOUNT), Some(false));
    assert!(!c.drive_automount());
    d.keys("enter");
    assert!(Config::load(&path).drive_automount());
}
