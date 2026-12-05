use std::process::Command;

fn render(name: &str, mode: Option<&str>, language: &str, animate: bool) -> Vec<Vec<u8>> {
    let temp = std::env::temp_dir().join(format!("gh0st-splash-{name}-{}", std::process::id()));
    let config = temp.join("home/.config/cardputerzero");
    let output = temp.join("frames");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("config.json"),
        format!(r#"{{"gh0st":{{"language":"{language}","animations":{animate}}}}}"#),
    )
    .unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_gh0st"));
    command.arg("splash").args(mode).arg("--sim").arg(&output);
    assert!(command
        .env("HOME", temp.join("home"))
        .status()
        .unwrap()
        .success());
    let mut frames: Vec<_> = std::fs::read_dir(output)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    frames.sort();
    let result = frames
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect();
    std::fs::remove_dir_all(temp).unwrap();
    result
}

#[test]
fn boot_shutdown_and_restart_each_loop_and_keep_their_text() {
    let mut first_frames = Vec::new();
    for (name, mode) in [
        ("boot", None),
        ("shutdown", Some("--shutdown")),
        ("restart", Some("--restart")),
    ] {
        let en = render(name, mode, "en", true);
        assert_eq!(en.len(), 16);
        assert!(en[0] != en[1]);
        assert!(en[..8] == en[8..]);
        let zh = render(&format!("{name}-zh"), mode, "zh-CN", true);
        assert_eq!(zh.len(), 16);
        assert!(zh[..8] == zh[8..]);
        assert!(en[0] != zh[0]);
        first_frames.push(en.into_iter().next().unwrap());
    }
    assert!(first_frames[0] != first_frames[1] && first_frames[1] != first_frames[2]);
}

#[test]
fn disabling_animations_keeps_one_shutdown_frame() {
    let frames = render("static", Some("--shutdown"), "zh-CN", false);
    assert_eq!(frames.len(), 1);
}
