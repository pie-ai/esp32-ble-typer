//! Typing job: one text at a time, typed on a worker thread with pause/resume/cancel.

use std::{
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

use typer_layout::{resolve, Class, Os, Special};

use crate::output::Output;

/// Maximum text size accepted for one job (bytes of UTF-8).
pub const MAX_TEXT: usize = 32 * 1024;

/// Time per HID report for the speed levels slow / normal / fast.
const HOLD_MS: [u64; 3] = [30, 10, 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Typing,
    /// Target link lost mid-job (BLE disconnect or USB unplugged); continues only on explicit resume.
    Paused,
    Done,
    Cancelled,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::Typing => "typing",
            Phase::Paused => "paused",
            Phase::Done => "done",
            Phase::Cancelled => "cancelled",
        }
    }

    fn running(self) -> bool {
        matches!(self, Phase::Typing | Phase::Paused)
    }
}

#[derive(Debug)]
pub enum StartError {
    Busy,
    NotConnected,
    TooLong,
}

struct Job {
    phase: Phase,
    text: String,
    /// Byte offset of the next character to type.
    pos: usize,
    done_chars: usize,
    total_chars: usize,
    skipped: usize,
    enter_at_end: bool,
    os: Os,
    hold: Duration,
}

/// Snapshot for the status endpoint.
pub struct Progress {
    pub phase: Phase,
    pub done: usize,
    pub total: usize,
    pub skipped: usize,
}

pub struct Typer {
    job: Mutex<Job>,
    wake: Condvar,
    kb: Arc<Output>,
}

pub fn hold_for(tempo: u8) -> Duration {
    Duration::from_millis(HOLD_MS[(tempo as usize).min(HOLD_MS.len() - 1)])
}

impl Typer {
    pub fn new(kb: Arc<Output>) -> anyhow::Result<Arc<Self>> {
        let typer = Arc::new(Self {
            job: Mutex::new(Job {
                phase: Phase::Idle,
                text: String::new(),
                pos: 0,
                done_chars: 0,
                total_chars: 0,
                skipped: 0,
                enter_at_end: false,
                os: Os::Windows,
                hold: hold_for(1),
            }),
            wake: Condvar::new(),
            kb,
        });
        let t = typer.clone();
        thread::Builder::new().name("typer".into()).stack_size(8192).spawn(move || t.run())?;
        Ok(typer)
    }

    pub fn start(&self, text: String, enter_at_end: bool, os: Os, tempo: u8) -> Result<(), StartError> {
        if text.len() > MAX_TEXT {
            return Err(StartError::TooLong);
        }
        if !self.kb.ready() {
            return Err(StartError::NotConnected);
        }
        let mut job = self.job.lock().unwrap();
        if job.phase.running() {
            return Err(StartError::Busy);
        }
        job.total_chars = text.chars().count();
        job.text = text;
        job.pos = 0;
        job.done_chars = 0;
        job.skipped = 0;
        job.enter_at_end = enter_at_end;
        job.os = os;
        job.hold = hold_for(tempo);
        job.phase = Phase::Typing;
        self.wake.notify_all();
        Ok(())
    }

    pub fn cancel(&self) {
        let mut job = self.job.lock().unwrap();
        if job.phase.running() {
            job.phase = Phase::Cancelled;
            job.text = String::new(); // free the memory right away
        }
    }

    /// Continues a paused job (only when the target is connected again).
    pub fn resume(&self) -> Result<(), StartError> {
        if !self.kb.ready() {
            return Err(StartError::NotConnected);
        }
        let mut job = self.job.lock().unwrap();
        if job.phase == Phase::Paused {
            job.phase = Phase::Typing;
            self.wake.notify_all();
        }
        Ok(())
    }

    /// Sends one special key immediately; refused while a job is running.
    pub fn key(&self, key: Special, os: Os, tempo: u8) -> Result<(), StartError> {
        if !self.kb.ready() {
            return Err(StartError::NotConnected);
        }
        if self.job.lock().unwrap().phase.running() {
            return Err(StartError::Busy);
        }
        self.send(&key.reports(os), hold_for(tempo));
        Ok(())
    }

    pub fn progress(&self) -> Progress {
        let job = self.job.lock().unwrap();
        Progress { phase: job.phase, done: job.done_chars, total: job.total_chars, skipped: job.skipped }
    }

    fn send(&self, reports: &[(u8, u8)], hold: Duration) {
        for &(m, k) in reports {
            self.kb.report(m, k);
            thread::sleep(hold);
        }
    }

    fn run(&self) {
        loop {
            // Wait for work, then take the next character while holding the lock briefly.
            let (c, os, hold) = {
                let mut job = self.job.lock().unwrap();
                while job.phase != Phase::Typing {
                    job = self.wake.wait(job).unwrap();
                }
                if !self.kb.ready() {
                    log::warn!("typer: target disconnected, pausing at {}/{}", job.done_chars, job.total_chars);
                    job.phase = Phase::Paused;
                    continue;
                }
                match job.text[job.pos..].chars().next() {
                    Some(c) => (Some(c), job.os, job.hold),
                    None => (None, job.os, job.hold),
                }
            };

            let Some(c) = c else {
                let enter = self.job.lock().unwrap().enter_at_end;
                if enter {
                    self.send(&Special::Enter.reports(os), hold);
                }
                let mut job = self.job.lock().unwrap();
                if job.phase == Phase::Typing {
                    job.phase = Phase::Done;
                    job.text = String::new();
                }
                continue;
            };

            let (class, reports) = resolve(c, os);
            self.send(&reports, hold);

            let mut job = self.job.lock().unwrap();
            // A cancel during sending leaves the job untouched from here on; a link lost during
            // sending keeps the character, so it is typed again after resume.
            if job.phase == Phase::Typing && self.kb.ready() {
                job.pos += c.len_utf8();
                job.done_chars += 1;
                if class == Class::Skip {
                    job.skipped += 1;
                }
            }
        }
    }
}
