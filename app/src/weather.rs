//! The weather from Open-Meteo.com. It is only told the position of your town.
use crate::windows::fetch;
use serde_json::{json, Value};

pub const FRESH: f64 = 1200.0; // seconds between updates
const OLD: f64 = 3.0 * 3600.0; // after this the last reading is not shown any more

fn escape(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn towns(name: &str) -> Option<Value> {
    let found: Value = serde_json::from_str(&fetch("geocoding-api.open-meteo.com", &format!("/v1/search?count=6&language=en&name={}", escape(name)))?).ok()?;
    let near = |v: &Value| v.as_f64().map(|n| (n * 100.0).round() / 100.0);
    Some(found["results"].as_array().into_iter().flatten().map(|t| {
        let mut region: Vec<&str> = ["admin1", "country"].iter().filter_map(|k| t[*k].as_str()).collect();
        region.dedup();
        json!({"name": t["name"], "region": region.join(", "), "lat": near(&t["latitude"]), "lon": near(&t["longitude"])})
    }).collect())
}

/// The picture for a WMO weather code.
fn sky(code: i64, day: bool) -> &'static str {
    match code {
        ..=1 => if day { "sun" } else { "moon" },
        2 | 3 => "cloud",
        45 | 48 => "fog",
        71..=77 | 85 | 86 => "snow",
        95.. => "storm",
        _ => "rain",
    }
}

fn read(answer: &str) -> Option<(f64, &'static str)> {
    let now = &serde_json::from_str::<Value>(answer).ok()?["current"];
    Some((now["temperature_2m"].as_f64()?, sky(now["weather_code"].as_i64()?, now["is_day"].as_i64()? == 1)))
}

pub fn now(town: &Value) -> Option<(f64, &'static str)> {
    let path = format!("/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day", town["lat"], town["lon"]);
    read(&fetch("api.open-meteo.com", &path)?)
}

/// The last answer, and for which town.
#[derive(Default)]
pub struct Weather { pub town: Value, pub reading: Option<(f64, &'static str)>, pub at: f64, pub failed: bool }

impl Weather {
    /// The reading for this town, unless it is too old.
    pub fn current(&self, town: &Value, now: f64) -> Option<(f64, &'static str)> {
        self.reading.filter(|_| self.town == *town && now - self.at < OLD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_the_answer() {
        assert_eq!(read(r#"{"current": {"temperature_2m": 4.6, "weather_code": 0, "is_day": 0}}"#), Some((4.6, "moon")));
        assert_eq!(read(r#"{"error": true}"#), None);
        assert_eq!([0, 2, 45, 61, 80, 73, 86, 95].map(|c| sky(c, true)), ["sun", "cloud", "fog", "rain", "rain", "snow", "snow", "storm"]);
        assert_eq!(escape("Årjäng & co"), "%C3%85rj%C3%A4ng%20%26%20co");
    }

    #[test]
    fn never_shows_another_towns_weather() {
        let w = Weather { town: json!({"name": "X"}), reading: Some((1.0, "sun")), at: 100.0, failed: false };
        assert!(w.current(&json!({"name": "X"}), 200.0).is_some());
        assert!(w.current(&json!({"name": "Y"}), 200.0).is_none() && w.current(&Value::Null, 200.0).is_none());
        assert!(w.current(&json!({"name": "X"}), 20_000.0).is_none());
    }
}
