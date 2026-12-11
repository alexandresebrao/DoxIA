// The DoxMail events the clock's calendar shows: bin/omarchy-calendar-events
// reads them from evolution-data-server (recurrences expanded) as JSON; this
// turns that into spans of Unix time and answers which fall on a day.

use gtk::gdk;
use gtk::glib;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
  pub start: i64,
  pub end: i64,
  pub all_day: bool,
  pub summary: String,
  pub location: String,
  pub calendar: String,
  pub color: Option<gdk::RGBA>,
}

// [midnight, next midnight): a DST day is 23 or 25 hours long.
pub fn day_bounds(y: i32, m: i32, d: i32) -> (i64, i64) {
  let start = glib::DateTime::from_local(y, m, d, 0, 0, 0.0).unwrap();
  let next = start.add_days(1).unwrap();
  (start.to_unix(), next.to_unix())
}

// "2026-12-11" (an all-day date, local midnight) or an ISO 8601 stamp.
fn stamp(text: &str) -> Option<i64> {
  if text.len() == 10 {
    let mut parts = text.split('-').map(|p| p.parse::<i32>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    return glib::DateTime::from_local(y, m, d, 0, 0, 0.0).ok().map(|t| t.to_unix());
  }
  glib::DateTime::from_iso8601(text, Some(&glib::TimeZone::local())).ok().map(|t| t.to_unix())
}

pub fn parse(json: &str) -> Option<Vec<Event>> {
  let Value::Array(items) = serde_json::from_str::<Value>(json).ok()? else { return None };
  let str_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
  let events = items
    .iter()
    .filter_map(|v| {
      let start = stamp(v.get("start")?.as_str()?)?;
      let end = v.get("end").and_then(Value::as_str).and_then(stamp).unwrap_or(start).max(start);
      let color = v.get("color").and_then(Value::as_str).filter(|c| !c.is_empty()).and_then(|c| gdk::RGBA::parse(c).ok());
      Some(Event {
        start,
        end,
        all_day: v.get("allDay").and_then(Value::as_bool).unwrap_or(false),
        summary: str_of(v, "summary"),
        location: str_of(v, "location"),
        calendar: str_of(v, "calendar"),
        color,
      })
    })
    .collect();
  Some(events)
}

// Whether an event touches [from, to); one with no length, if it starts there.
pub fn overlaps(e: &Event, from: i64, to: i64) -> bool {
  if e.end == e.start { e.start >= from && e.start < to } else { e.start < to && e.end > from }
}

pub fn on_day(events: &[Event], y: i32, m: i32, d: i32) -> Vec<&Event> {
  let (from, to) = day_bounds(y, m, d);
  events.iter().filter(|e| overlaps(e, from, to)).collect()
}

fn hm(t: i64) -> String {
  glib::DateTime::from_unix_local(t).ok().and_then(|t| t.format("%H:%M").ok()).map(|s| s.to_string()).unwrap_or_default()
}

// The time column of a day's list: the whole day, a span, or the part of a
// longer event that falls on it.
pub fn time_text(e: &Event, from: i64, to: i64) -> String {
  let starts = e.start >= from;
  let ends = e.end <= to;
  if e.all_day || (!starts && !ends) || (e.start == from && e.end == to) {
    return "Dia inteiro".into();
  }
  match (starts, ends) {
    (true, true) if e.end == e.start => hm(e.start),
    (true, true) => format!("{} – {}", hm(e.start), hm(e.end)),
    (true, false) => format!("{} →", hm(e.start)),
    _ => format!("até {}", hm(e.end)),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn reads_the_helper_output_and_finds_a_days_events() {
    let json = r##"[
      {"start": "2026-12-11", "end": "2026-12-13", "allDay": true, "summary": "Férias", "color": "#16a765"},
      {"start": "2026-12-11T09:00:00", "end": "2026-12-11T10:30:00", "allDay": false, "summary": "Daily", "location": "Sala 2", "color": ""},
      {"start": "2026-12-11T23:00:00", "end": "2026-12-12T01:00:00", "allDay": false, "summary": "Deploy"},
      {"start": "bad"}
    ]"##;
    let events = parse(json).unwrap();
    assert_eq!(events.len(), 3);
    assert!(events[0].color.is_some());
    assert!(events[1].color.is_none());
    assert_eq!(events[1].location, "Sala 2");
    assert_eq!(parse("{}"), None);

    let (y, m) = (2026, 12);
    assert_eq!(on_day(&events, y, m, 10).len(), 0);
    assert_eq!(on_day(&events, y, m, 11).len(), 3);
    assert_eq!(on_day(&events, y, m, 12).len(), 2);
    assert_eq!(on_day(&events, y, m, 13).len(), 0);
  }

  #[test]
  fn time_text_follows_the_day() {
    let (from, to) = day_bounds(2026, 12, 11);
    let timed = |start: i64, end: i64| Event { start, end, all_day: false, summary: String::new(), location: String::new(), calendar: String::new(), color: None };
    let h = 3600;
    let nine = hm(from + 9 * h);
    assert_eq!(time_text(&timed(from + 9 * h, from + 10 * h), from, to), format!("{nine} – {}", hm(from + 10 * h)));
    assert_eq!(time_text(&timed(from + 9 * h, from + 9 * h), from, to), nine);
    assert_eq!(time_text(&timed(from + 23 * h, to + h), from, to), format!("{} →", hm(from + 23 * h)));
    assert_eq!(time_text(&timed(from - h, from + h), from, to), format!("até {}", hm(from + h)));
    assert_eq!(time_text(&timed(from - h, to + h), from, to), "Dia inteiro");
    assert_eq!(time_text(&timed(from, to), from, to), "Dia inteiro");
  }
}
