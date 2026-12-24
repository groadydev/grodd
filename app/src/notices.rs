//! Notifications and calls. Of a notification it only takes which app it came from, never
//! what it says. Of a call it only sees that an app has the microphone open. It never
//! opens the microphone itself.
use crate::{os::{self, notices::{calls, Listener}}, settings::plain, watch::is_program, App};
use std::{thread::sleep, time::Duration};

/// Discord, and other programs for it.
const DISCORD: [&str; 8] = ["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe", "Vesktop.exe", "Equibop.exe", "Legcord.exe", "ArmCord.exe", "WebCord.exe"];

/// If this program is one of those.
pub fn is_discord(exe: &str) -> bool { DISCORD.iter().any(|d| is_program(d, exe)) }

/// What the system says about reading notifications: "", "asking", "no" or "broken".
#[derive(Default)]
pub struct Notices { pub trouble: &'static str }

pub fn run(app: &App) {
    os::ready();
    let (mut listener, mut before) = (Listener::default(), 0);
    loop {
        let s = app.settings();
        if s.on("notices.on") {
            match listener.new() {
                Ok(names) => {
                    app.notices.lock().unwrap().trouble = "";
                    if let Some(name) = names.iter().map(|n| tidy(n)).next_back() { app.notify(&name) }
                }
                Err(trouble) => { app.notices.lock().unwrap().trouble = trouble; }
            }
        } else {
            listener = Listener::default(); // the ones from now until it is on again are old news
        }
        let call = if s.on("discord.on") { calls().unwrap_or(0) } else { 0 };
        if call != before { before = call; *app.call.lock().unwrap() = call; app.wake() }
        sleep(Duration::from_secs(2));
    }
}

/// A name in letters the display has. Some apps have none of those.
fn tidy(name: &str) -> String {
    let name: String = plain(name).chars().take(24).collect();
    if name.trim().is_empty() { "Notification".into() } else { name.trim().into() }
}

#[cfg(test)]
#[test]
fn names_fit_the_sign() {
    for (name, want) in [("Vesktop", "Vesktop"), ("Kalender\u{a0}", "Kalender"), ("Caf\u{e9}", "Cafe"), ("\u{8a0a}\u{606f}", "Notification"), ("A name that is a good deal too long", "A name that is a good de")] {
        assert_eq!(tidy(name), want);
    }
}
