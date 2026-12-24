//! How the PC is doing: processor, graphics card, memory, and frames per second in a
//! game. It only looks while somebody can see it, and keeps nothing.
use crate::{os::health::{stop, Frames, Meter}, App};
use serde::Serialize;
use std::{thread, time::Duration};

/// Percent and degrees Celsius. None is for what this PC does not tell.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Health { pub cpu: i32, pub cpu_temp: Option<i32>, pub gpu: Option<i32>, pub gpu_temp: Option<i32>, pub memory: i32, pub fps: Option<i32> }

/// What is asked for, and what came out.
#[derive(Default)]
pub struct Watch {
    pub now: Option<Health>,
    /// Until when somebody looks at it, and the game to count frames of.
    until: f64,
    game: Option<u32>,
    /// Windows does not let this account count frames.
    pub barred: bool,
}
impl Watch {
    pub fn want(&mut self, now: f64) { self.until = now + 3.0 }
    pub fn play(&mut self, game: Option<u32>) { self.game = game }
}

pub fn run(app: &App) {
    stop(); // it goes on without Grodd, after a crash
    let (mut meter, mut frames) = (Meter::default(), None::<Frames>);
    loop {
        let (wanted, game) = { let h = app.health.lock().unwrap(); (app.now() < h.until, h.game) };
        if !wanted {
            frames = None;
            meter.rest();
            app.health.lock().unwrap().now = None;
            thread::sleep(Duration::from_millis(300));
            continue;
        }
        match game {
            None => frames = None,
            Some(id) if frames.as_ref().is_none_or(|f| f.game != id) => {
                drop(frames.take()); // the last one has to stop first
                let started = Frames::start(id);
                app.health.lock().unwrap().barred = matches!(started, Err(5)); // access denied
                frames = started.ok();
            }
            _ => {}
        }
        let Some(now) = meter.look() else { // it takes two looks to know anything
            thread::sleep(Duration::from_millis(250));
            continue;
        };
        let now = Health { fps: frames.as_mut().and_then(Frames::look), ..now };
        app.health.lock().unwrap().now = Some(now);
        app.wake();
        thread::sleep(Duration::from_millis(1000));
    }
}

