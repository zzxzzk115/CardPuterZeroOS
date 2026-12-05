use crate::model::Ringtone;
use gh0st_core::sound::RATE;
use std::fs::OpenOptions;
use std::io::{self, Seek, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Clip {
    pcm: Vec<u8>,
}

impl Clip {
    pub fn new(tone: Ringtone) -> Self {
        Self {
            pcm: tone
                .render()
                .into_iter()
                .flat_map(i16::to_le_bytes)
                .collect(),
        }
    }

    pub fn duration_ms(&self) -> u64 {
        self.pcm.len() as u64 * 1000 / u64::from(RATE * 2)
    }

    pub fn play(&self, runtime: &Path) -> io::Result<Playback> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = runtime.join(format!(".audio-{}-{nonce}", std::process::id()));
        let mut pcm = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        // A regular file on tmpfs lets pacat read at its own pace. Unlink it
        // now so a killed player never leaves a file behind.
        std::fs::remove_file(path)?;
        pcm.write_all(&self.pcm)?;
        pcm.rewind()?;
        let child = Command::new("/usr/bin/pacat")
            .args([
                "--playback",
                "--raw",
                "--format=s16le",
                "--channels=1",
                &format!("--rate={RATE}"),
                "--latency-msec=120",
                "--client-name=ZeroPage",
                "--stream-name=Alarm",
            ])
            .stdin(Stdio::from(pcm))
            .stdout(Stdio::null())
            .spawn()?;
        Ok(Playback(child))
    }
}

pub struct Playback(Child);

impl Playback {
    pub fn finished(&mut self) -> bool {
        !matches!(self.0.try_wait(), Ok(None))
    }

    pub fn wait(&mut self) -> io::Result<()> {
        let result = self.0.wait()?;
        if result.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("pacat exited with {result}")))
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        if !self.finished() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
