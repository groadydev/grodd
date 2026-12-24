//! Calls on macOS. It lets no app see the notifications of others.
use super::sound::listening;
use crate::notices::is_discord;

#[derive(Default)]
pub struct Listener;
impl Listener {
    pub fn new(&mut self) -> Result<Vec<String>, &'static str> { Ok(Vec::new()) }
}

/// 1 during a call. If it is muted, macOS does not tell.
pub fn calls() -> Result<u8, ()> { Ok(listening().iter().any(|exe| is_discord(exe)) as u8) }
