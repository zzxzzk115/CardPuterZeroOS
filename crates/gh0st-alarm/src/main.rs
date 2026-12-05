mod app;
mod model;
mod playback;
#[cfg(target_os = "linux")]
mod service;
mod wheel;

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        Some("--preview") => preview(args.next().as_deref()),
        #[cfg(target_os = "linux")]
        Some("--service") => service::run(),
        _ => gh0st_app::run(app::PageAlarm::new()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("gh0st-alarm: {error}");
            ExitCode::FAILURE
        }
    }
}

fn preview(tone: Option<&str>) -> io::Result<()> {
    let tone = tone
        .and_then(model::Ringtone::parse)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unknown ringtone"))?;
    let files = model::Files::from_env()?;
    files.prepare()?;
    playback::Clip::new(tone).play(&files.runtime)?.wait()
}
