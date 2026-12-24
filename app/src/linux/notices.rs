//! Notifications and calls on Linux. It hears the message that an app sends to show one,
//! and only takes the name of the app.
use super::pulse;
use crate::notices::is_discord;
use std::{collections::HashMap, sync::{mpsc::{channel, Receiver}, OnceLock}, thread::spawn};
use zbus::{blocking::{Connection, MessageIterator}, message::Type, zvariant::Value, Message};

/// The line that programs on a desktop talk over.
pub fn bus() -> zbus::Result<&'static Connection> {
    static BUS: OnceLock<Connection> = OnceLock::new();
    if let Some(b) = BUS.get() { return Ok(b) }
    let new = Connection::session()?;
    Ok(BUS.get_or_init(|| new))
}

#[derive(Default)]
pub struct Listener { from: Option<Receiver<String>> }
impl Listener {
    /// The apps with a notification since the last time, oldest first.
    pub fn new(&mut self) -> Result<Vec<String>, &'static str> {
        if self.from.is_none() { self.from = Some(listen().map_err(|_| "broken")?) }
        let from = self.from.as_ref().unwrap();
        let mut out = Vec::new();
        loop {
            match from.try_recv() {
                Ok(name) => out.push(name),
                Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(out),
                Err(_) => { self.from = None; return if out.is_empty() { Err("broken") } else { Ok(out) } }
            }
        }
    }
}

fn listen() -> zbus::Result<Receiver<String>> {
    let to = Connection::session()?; // one of its own, as it can only listen after this
    let only = ["type='method_call',interface='org.freedesktop.Notifications',member='Notify'", "type='method_call',interface='org.gtk.Notifications',member='AddNotification'"];
    to.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus.Monitoring"), "BecomeMonitor", &(&only[..], 0u32))?;
    let (tell, out) = channel();
    spawn(move || for m in MessageIterator::from(to) {
        let Ok(m) = m else { break };
        if let Some(name) = who(&m) { if tell.send(name).is_err() { break } }
    });
    Ok(out)
}

/// Whose notification this is. None for one that only changes, such as the volume.
fn who(m: &Message) -> Option<String> {
    let h = m.header();
    if h.message_type() != Type::MethodCall { return None }
    let body = m.body();
    // "org.gnome.Nautilus" is Nautilus.
    let last = |id: &str| id.trim_end_matches(".desktop").rsplit('.').next().unwrap_or("").to_string();
    match h.member()?.as_str() {
        "Notify" => {
            let (name, replaces, _, _, _, _, hints, _): (String, u32, String, String, String, Vec<String>, HashMap<String, Value>, i32) = body.deserialize().ok()?;
            if replaces != 0 || hints.keys().any(|k| k.ends_with("synchronous")) { return None }
            let entry = match hints.get("desktop-entry") { Some(Value::Str(s)) => last(s), _ => String::new() };
            Some(if name.trim().is_empty() { entry } else { name })
        }
        "AddNotification" => body.deserialize::<(String, String, HashMap<String, Value>)>().ok().map(|b| last(&b.0)),
        _ => None,
    }
}

/// 1 during a call, or 2 when the microphone is muted by the system.
pub fn calls() -> Result<u8, ()> {
    let all = pulse::listening();
    let own = || all.iter().filter(|s| is_discord(&s.exe));
    Ok(if own().any(|s| s.open) { 1 } else if own().any(|s| s.muted) { 2 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_name() {
        let message = |name: &str, replaces: u32, hints: HashMap<&str, Value>| Message::method_call("/org/freedesktop/Notifications", "Notify").unwrap().interface("org.freedesktop.Notifications").unwrap()
            .build(&(name, replaces, "icon", "A title", "A secret", Vec::<&str>::new(), hints, -1i32)).unwrap();
        assert_eq!(who(&message("Vesktop", 0, HashMap::new())).as_deref(), Some("Vesktop"));
        assert_eq!(who(&message("", 0, HashMap::from([("desktop-entry", Value::from("org.kde.kmail"))]))).as_deref(), Some("kmail"));
        assert_eq!(who(&message("Volume", 5, HashMap::new())), None);
        assert_eq!(who(&message("Volume", 0, HashMap::from([("x-canonical-private-synchronous", Value::from("volume"))]))), None);
    }

    /// Needs a desktop, or dbus-run-session: cargo test hears_a_notification -- --ignored
    #[test]
    #[ignore]
    fn hears_a_notification() {
        let mut l = Listener::default();
        assert!(l.new().unwrap().is_empty());
        std::thread::sleep(std::time::Duration::from_millis(300));
        let _ = bus().unwrap().call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "Notify",
            &("Vesktop", 0u32, "", "Hi", "", Vec::<&str>::new(), HashMap::<&str, Value>::new(), -1i32));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(l.new().unwrap(), ["Vesktop"]);
    }
}
