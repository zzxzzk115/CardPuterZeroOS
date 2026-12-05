//! sudo's password prompt end to end (docs/isolation.md, Root apps): the
//! real shell under `--sim`, a root app that runs the real `gh0st-askpass`
//! as sudo would, and a fake `unix_chkpwd`. A sim has no sudo and no
//! cgroups, so `GH0ST_ASKPASS_SIM_APP` names the asking app; on a device
//! the shell reads it from the helper's cgroup. Linux only: the shell
//! learns the helper's pid from `SO_PEERCRED`.
#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Answers each call with the next code in `$CODES`, then 0.
const CHKPWD: &str = r#"#!/bin/sh
/bin/cat >/dev/null
n=$(/bin/cat "$SIM_DIR/n" 2>/dev/null || echo 0)
echo $((n + 1)) > "$SIM_DIR/n"
code=$(echo "$CODES" | /usr/bin/cut -d' ' -f$((n + 1)))
exit ${code:-0}
"#;

/// What sudo does with the helper: runs it and reads its line.
const APP: &str = r#"#!/bin/sh
"$SIM_DIR/gh0st-askpass" "[sudo] password for me: " > "$SIM_DIR/got"
echo "askpass exit $?" >> "$SIM_DIR/log"
sleep 3
"#;

const UNDECLARED_APP: &str = r#"#!/bin/bash
if [ "${GH0ST_ROOT_COMPAT:-}" = 1 ]; then
    echo compatibility >> "$SIM_DIR/log"
    cd "$SIM_DIR"
    exec -a sudo /usr/bin/python3 command.py
fi
echo normal >> "$SIM_DIR/log"
"$SIM_DIR/gh0st-root-request" /usr/bin/true
echo "discovery exit $?" >> "$SIM_DIR/log"
sleep 5
"#;

const SIMULATED_SUDO: &str = r#"import os
import subprocess
import time
with open("got", "w") as answer:
    result = subprocess.run([os.path.join(os.environ["SIM_DIR"], "gh0st-askpass")], stdout=answer)
with open("log", "a") as log:
    print(f"askpass exit {result.returncode}", file=log)
time.sleep(3)
"#;

struct Sim {
    dir: PathBuf,
}

impl Sim {
    /// One app on home. `exec_tail` with `sudo` in it makes it a root app.
    fn new(name: &str, exec_tail: &str) -> Sim {
        let dir = std::env::temp_dir().join(format!("gh0st-sudo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = dir.join("home/.config/cardputerzero");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("config.json"),
            "{\"gh0st\": {\"lock\": {\"password\": false}}}",
        )
        .unwrap();
        for d in ["frames", "ours", "stock", "icons", "run"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::set_permissions(dir.join("run"), std::fs::Permissions::from_mode(0o700)).unwrap();
        let exe = dir.join("rooty");
        std::fs::write(&exe, APP).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_gh0st"), dir.join("gh0st-askpass")).unwrap();
        let chk = dir.join("chkpwd");
        std::fs::write(&chk, CHKPWD).unwrap();
        std::fs::set_permissions(&chk, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(
            dir.join("ours/rooty.desktop"),
            format!(
                "[Desktop Entry]\nType=Application\nName=Rooty\nExec={} {exec_tail}\n",
                exe.display()
            ),
        )
        .unwrap();
        Sim { dir }
    }

    fn undeclared(name: &str, language: &str) -> Sim {
        let sim = Sim::new(name, "");
        std::fs::write(sim.dir.join("rooty"), UNDECLARED_APP).unwrap();
        std::fs::write(sim.dir.join("command.py"), SIMULATED_SUDO).unwrap();
        std::os::unix::fs::symlink(
            env!("CARGO_BIN_EXE_gh0st"),
            sim.dir.join("gh0st-root-request"),
        )
        .unwrap();
        std::fs::write(
            sim.dir.join("home/.config/cardputerzero/config.json"),
            format!(r#"{{"gh0st": {{"lock": {{"password": false}}, "language": "{language}"}}}}"#),
        )
        .unwrap();
        sim
    }

    /// Runs the shell over `keys`; returns what the helper printed, the
    /// app's log and the shell's.
    fn run(&self, keys: &str, codes: &str) -> (String, String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_gh0st"))
            .args(["shell", "--sim"])
            .arg(self.dir.join("frames"))
            .env("HOME", self.dir.join("home"))
            .env("XDG_CONFIG_HOME", self.dir.join("home/.config"))
            .env("XDG_RUNTIME_DIR", self.dir.join("run"))
            .env("GH0ST_APPS_OURS", self.dir.join("ours"))
            .env("GH0ST_APPS_STOCK", self.dir.join("stock"))
            .env("GH0ST_ICON_ROOT", self.dir.join("icons"))
            .env("GH0ST_CHKPWD", self.dir.join("chkpwd"))
            .env("GH0ST_ASKPASS_SIM_APP", "rooty")
            .env("GH0ST_ROOT_REQUEST_SIM_APP", "rooty")
            .env("GH0ST_LOG", "debug")
            .env("SIM_DIR", &self.dir)
            .env("CODES", codes)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        {
            use std::io::Write;
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(keys.as_bytes()).unwrap();
        }
        let out = child.wait_with_output().unwrap();
        let read = |f: &str| std::fs::read_to_string(self.dir.join(f)).unwrap_or_default();
        (
            read("got"),
            read("log"),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
}

impl Drop for Sim {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Open the app; the prompt comes up over it.
const OPEN: &str = "wait 600\nenter\nwait 1500\n";

#[test]
fn the_right_password_reaches_sudo() {
    let s = Sim::new("right", "sudo");
    let (got, log, shell) = s.run(&format!("{OPEN}type 1234\nenter\nwait 2000\n"), "0");
    assert_eq!(got, "1234\n", "{shell}");
    assert!(log.contains("askpass exit 0"), "{log}");
    assert!(shell.contains("askpass: answered"), "{shell}");
}

#[test]
fn esc_answers_no_and_sudo_hears_it() {
    let s = Sim::new("esc", "sudo");
    let (got, log, shell) = s.run(&format!("{OPEN}esc\nwait 1500\n"), "0");
    assert_eq!(got, "", "{shell}");
    assert!(log.contains("askpass exit 1"), "{log}");
    assert!(shell.contains("askpass: refused"), "{shell}");
}

#[test]
fn a_wrong_password_asks_again_and_never_reaches_sudo() {
    let s = Sim::new("wrong", "sudo");
    let keys = format!("{OPEN}type nope\nenter\nwait 800\ntype 1234\nenter\nwait 2000\n");
    let (got, log, shell) = s.run(&keys, "7 0");
    assert_eq!(got, "1234\n", "{shell}");
    assert!(log.contains("askpass exit 0"), "{log}");
}

#[test]
fn an_app_that_doesnt_run_as_root_is_refused_without_a_prompt() {
    let s = Sim::new("plain", "");
    let (got, log, shell) = s.run(&format!("{OPEN}wait 500\n"), "0");
    assert_eq!(got, "");
    assert!(log.contains("askpass exit 1"), "{log}");
    assert!(shell.contains("doesn't run as root"), "{shell}");
}

#[test]
fn an_undeclared_app_can_restart_once_and_then_request_a_command() {
    let s = Sim::undeclared("discover", "zh-CN");
    let keys = format!("{OPEN}enter\n7\nwait 300\n5\nwait 2200\ntype nope\nenter\nwait 800\ntype 1234\nenter\nwait 1200\n");
    let (got, log, shell) = s.run(&keys, "7 0");
    assert_eq!(got, "1234\n", "{shell}\n{log}");
    assert_eq!(log.lines().filter(|&line| line == "compatibility").count(), 1);
    assert!(log.contains("askpass exit 0"), "{log}");
    assert!(shell.contains("root compatibility restart approved for rooty"), "{shell}");
}

#[test]
fn an_undeclared_app_stays_in_its_original_launch_when_refused() {
    let s = Sim::undeclared("discover-refused", "en");
    let (got, log, shell) = s.run(&format!("{OPEN}esc\nwait 1600\n"), "0");
    assert!(got.is_empty(), "{got}");
    assert!(log.contains("discovery exit 1"), "{shell}\n{log}");
    assert!(!log.contains("compatibility"), "{log}");
    assert!(shell.contains("root compatibility restart declined"), "{shell}");
}

#[test]
fn a_blocked_app_cannot_ask_for_a_compatibility_restart() {
    let s = Sim::undeclared("discover-blocked", "en");
    let config = s.dir.join("home/.config/cardputerzero/config.json");
    let mut config = gh0st_core::config::Config::load(&config);
    config.set_bool(
        &gh0st_core::apps::app_key("rooty.desktop", "root_compat_blocked"),
        true,
    );
    config.save().unwrap();
    let (got, log, shell) = s.run(&format!("{OPEN}5\nwait 1000\n"), "0");
    assert!(got.is_empty(), "{got}");
    assert!(log.contains("discovery exit 1"), "{shell}\n{log}");
    assert!(!log.contains("compatibility"), "{log}");
    assert!(!shell.contains("root compatibility restart approved"), "{shell}");
}
