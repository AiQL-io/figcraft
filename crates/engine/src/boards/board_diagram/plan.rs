//! Plans over time (Gantt charts): tasks as bars on a line of days, by section.

use std::collections::HashMap;

use chrono::{Datelike as _, Duration, NaiveDate, NaiveDateTime, Weekday};
use figcraft_geom::{BezPath, Point, Rect};

use super::boxes::{BOLD, SMALL, lines, rounded};
use super::read::{Read, Row, clean, snippet, word, wrong};
use crate::board_chart::draw::{COLORS, Draw, Ink, Pen, Type};

#[derive(Clone, Debug)]
struct Task {
    name: String,
    section: usize,
    from: NaiveDateTime,
    to: NaiveDateTime,
    done: bool,
    active: bool,
    urgent: bool,
    milestone: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Plan {
    title: String,
    sections: Vec<String>,
    tasks: Vec<Task>,
}

/// How Mermaid names a date's parts, and how chrono does. Longer ones first.
const DATE_PARTS: &[(&str, &str)] =
    &[("YYYY", "%Y"), ("YY", "%y"), ("MMMM", "%B"), ("MMM", "%b"), ("MM", "%m"), ("DD", "%d"), ("HH", "%H"), ("mm", "%M"), ("ss", "%S")];

fn date_format(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    'next: while let Some(c) = rest.chars().next() {
        for (theirs, ours) in DATE_PARTS {
            if let Some(r) = rest.strip_prefix(theirs) {
                out.push_str(ours);
                rest = r;
                continue 'next;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

struct Reader {
    out: Plan,
    format: String,
    /// Days nobody works.
    off: Vec<Weekday>,
    ends: HashMap<String, (NaiveDateTime, NaiveDateTime)>,
}

impl Reader {
    fn date(&self, s: &str) -> Option<NaiveDateTime> {
        NaiveDateTime::parse_from_str(s, &self.format).ok().or_else(|| NaiveDate::parse_from_str(s, &self.format).ok()?.and_hms_opt(0, 0, 0))
    }

    /// When something that starts at `from` and takes `s` ("10d", "2w", "4h") ends.
    fn after(&self, from: NaiveDateTime, s: &str) -> Option<NaiveDateTime> {
        let unit = s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let n: f64 = s.strip_suffix(unit)?.parse().ok()?;
        let hours = match unit {
            "m" | "min" => n / 60.0,
            "h" => n,
            "d" => n * 24.0,
            "w" => n * 168.0,
            "M" => n * 730.0,
            "y" => n * 8760.0,
            _ => return None,
        };
        if !(0.0..=2.0e6).contains(&hours) {
            return None;
        }
        let mut end = from;
        if self.off.is_empty() || hours < 24.0 {
            return end.checked_add_signed(Duration::minutes((hours * 60.0).round() as i64));
        }
        // Whole days, over the ones that don't count.
        let mut left = (hours / 24.0).round() as i64;
        while left > 0 {
            if !self.off.contains(&end.weekday()) {
                left -= 1;
            }
            end = end.checked_add_signed(Duration::days(1))?;
        }
        Some(end)
    }

    fn task(&mut self, (n, s): Row) -> Read<()> {
        let Some((name, rest)) = s.split_once(':') else {
            return wrong(n, format!("can't read {} (a task is written like `Design :a1, 2026-01-05, 10d`)", snippet(s)));
        };
        let mut words: Vec<&str> = rest.split(',').map(str::trim).filter(|w| !w.is_empty()).collect();
        let section = self.out.sections.len().saturating_sub(1);
        let before = self.out.tasks.last().map(|t| t.to);
        let zero = NaiveDateTime::default();
        let mut t = Task { name: clean(name), section, from: zero, to: zero, done: false, active: false, urgent: false, milestone: false };
        while let Some(w) = words.first() {
            match *w {
                "done" => t.done = true,
                "active" => t.active = true,
                "crit" => t.urgent = true,
                "milestone" => t.milestone = true,
                "vert" => return wrong(n, "vertical markers (`vert`) can't be drawn yet"),
                _ => break,
            }
            words.remove(0);
        }
        // [id,] [start,] end or how long
        let id = if words.len() > 2 { Some(words.remove(0)) } else { None };
        let start = if words.len() > 1 { Some(words.remove(0)) } else { None };
        let Some(end) = words.first() else { return wrong(n, format!("{} says neither when it ends nor how long it takes", snippet(name))) };
        // `a1, 5d`: an id rather than a start, where it is no date.
        let (id, start) = match start {
            Some(w) if id.is_none() && !w.starts_with("after ") && self.date(w).is_none() => (Some(w), None),
            s => (id, s),
        };
        t.from = match start {
            None => before.ok_or_else(|| format!("line {n}: the first task needs a date to start on"))?,
            Some(w) => match w.strip_prefix("after ") {
                Some(ids) => {
                    let mut latest = None;
                    for i in ids.split_whitespace() {
                        let end = self.ends.get(i).ok_or_else(|| format!("line {n}: no task above is called {}", snippet(i)))?.1;
                        latest = latest.max(Some(end));
                    }
                    latest.ok_or_else(|| format!("line {n}: `after` needs a task's id"))?
                }
                None => self.date(w).ok_or_else(|| format!("line {n}: {} isn't a date like the diagram's `dateFormat`", snippet(w)))?,
            },
        };
        let until = end.strip_prefix("until ").map(|i| self.ends.get(i.trim()).map(|e| e.0));
        t.to = match until {
            Some(e) => e,
            None => self.date(end).or_else(|| self.after(t.from, end)),
        }
        .ok_or_else(|| format!("line {n}: {} is neither a date nor a length like `5d`", snippet(end)))?;
        if t.to < t.from {
            return wrong(n, format!("{} ends before it starts", snippet(name)));
        }
        if let Some(id) = id {
            self.ends.insert(id.to_string(), (t.from, t.to));
        }
        if self.out.sections.is_empty() {
            self.out.sections.push(String::new());
        }
        self.out.tasks.push(t);
        Ok(())
    }
}

pub(super) fn read(rows: &[Row]) -> Read<Plan> {
    let mut r = Reader { out: Plan::default(), format: date_format("YYYY-MM-DD"), off: Vec::new(), ends: HashMap::new() };
    let mut last = 1;
    for (n, row) in rows {
        last = *n;
        let s = row.trim();
        let (head, rest) = word(s);
        match head {
            "" | "axisFormat" | "tickInterval" | "todayMarker" | "weekday" | "inclusiveEndDates" | "topAxis" | "click" | "accTitle:"
            | "accDescr:" => {}
            "title" => r.out.title = clean(rest),
            "dateFormat" => r.format = date_format(rest),
            "excludes" => {
                for w in rest.split([',', ' ']).filter(|w| !w.is_empty()) {
                    match w.to_ascii_lowercase().as_str() {
                        "weekends" => r.off.extend([Weekday::Sat, Weekday::Sun]),
                        w => r.off.push(w.parse().map_err(|_| format!("line {n}: only weekends and weekdays can be excluded, not {}", snippet(w)))?),
                    }
                }
                if [Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat, Weekday::Sun]
                    .iter()
                    .all(|d| r.off.contains(d))
                {
                    return wrong(*n, "every day is excluded");
                }
            }
            "section" => r.out.sections.push(clean(rest)),
            _ => r.task((*n, s))?,
        }
    }
    if r.out.tasks.is_empty() {
        return wrong(last, "there is no task in the plan yet");
    }
    Ok(r.out)
}

const WIDE: f64 = 760.0;
const ROW: f64 = 30.0;

/// The days an axis marks between two times, and how each is written.
fn ticks(from: NaiveDateTime, to: NaiveDateTime) -> Vec<(NaiveDateTime, String)> {
    let hours = (to - from).num_hours().max(1);
    if hours <= 48 {
        let step = [1, 2, 3, 6, 12].into_iter().find(|s| hours / s <= 8).unwrap_or(12);
        return (0..=hours / step)
            .filter_map(|i| from.checked_add_signed(Duration::hours(i * step)))
            .map(|t| (t, t.format("%H:%M").to_string()))
            .collect();
    }
    let days = hours / 24;
    let day = |d: NaiveDate| d.and_hms_opt(0, 0, 0);
    if days <= 100 {
        let step = [1, 2, 7, 14].into_iter().find(|s| days / s <= 8).unwrap_or(14);
        return (0..=days / step)
            .filter_map(|i| day(from.date().checked_add_signed(Duration::days(i * step))?))
            .filter(|t| *t >= from)
            .map(|t| (t, t.format("%-d %b").to_string()))
            .collect();
    }
    let months = days / 30;
    let step = [1, 2, 3, 6, 12, 24, 60, 120].into_iter().find(|s| months / s <= 9).unwrap_or(240);
    let first = i64::from(from.year()) * 12 + i64::from(from.month0());
    (0..=months / step + 1)
        .filter_map(|i| {
            let m = first + i * step;
            day(NaiveDate::from_ymd_opt(i32::try_from(m.div_euclid(12)).ok()?, m.rem_euclid(12) as u32 + 1, 1)?)
        })
        .filter(|t| *t >= from && *t <= to)
        .map(|t| (t, t.format(if step >= 12 { "%Y" } else { "%b %Y" }).to_string()))
        .collect()
}

impl Plan {
    pub fn draw(&self, d: &mut Draw) -> (f64, f64) {
        let mut top = 0.0;
        if !self.title.is_empty() {
            d.text(self.title.clone(), Type { size: 18.0, bold: true, heading: true }, Ink::Text, Point::ZERO, (0.0, 0.0));
            top = 36.0;
        }
        let (Some(from), Some(to)) = (self.tasks.iter().map(|t| t.from).min(), self.tasks.iter().map(|t| t.to).max()) else { return (WIDE, top) };
        let span = (to - from).num_minutes().max(1) as f64;
        let side = self.sections.iter().map(|s| lines(d, s, BOLD, 150.0)).flat_map(|l| l.into_iter().map(|l| d.width(&l, BOLD))).fold(0.0, f64::max);
        let left = if side > 0.0 { side + 28.0 } else { 0.0 };
        let x = |t: NaiveDateTime| left + (t - from).num_minutes() as f64 / span * (WIDE - left);
        let marks = ticks(from, to);
        let bottom = top + 24.0 + self.tasks.len() as f64 * ROW;
        let mut y = top + 24.0;
        // Sections' bands, then the days over them, then the tasks.
        for (i, name) in self.sections.iter().enumerate() {
            let rows = self.tasks.iter().filter(|t| t.section == i).count() as f64;
            if rows == 0.0 {
                continue;
            }
            let r = Rect::new(0.0, y + 1.0, WIDE, y + rows * ROW - 1.0);
            d.fill(rounded(r, 6.0), Ink::Series(d.color(i) % COLORS), 0.08);
            let said: Vec<String> = lines(d, name, BOLD, 150.0).into_iter().take(((rows * ROW) / 18.0).max(1.0) as usize).collect();
            let h = said.len() as f64 * BOLD.size * 1.3;
            d.lines(said, BOLD, Ink::Text, Point::new(12.0, r.center().y - h / 2.0), 0.0);
            y += rows * ROW;
        }
        let mut grid = BezPath::new();
        let mut taken = f64::MIN;
        for (t, said) in marks {
            let at = x(t);
            grid.move_to((at, top + 20.0));
            grid.line_to((at, bottom));
            let w = d.width(&said, SMALL);
            let place = at.clamp(left + w / 2.0, WIDE - w / 2.0);
            if place - w / 2.0 > taken {
                d.text(said, SMALL, Ink::Weak, Point::new(place, top + 8.0), (0.5, 0.5));
                taken = place + w / 2.0 + 8.0;
            }
        }
        d.pen(grid, Pen { ink: Ink::Edge, width: 1.0, dash: false });
        let mut y = top + 24.0;
        for i in 0..self.sections.len() {
            for t in self.tasks.iter().filter(|t| t.section == i) {
                self.task(d, t, (x(t.from), x(t.to)), y);
                y += ROW;
            }
        }
        (WIDE, bottom)
    }

    fn task(&self, d: &mut Draw, t: &Task, (x0, x1): (f64, f64), y: f64) {
        let color = d.color(t.section) % COLORS;
        let middle = y + ROW / 2.0;
        let r = if t.milestone {
            let (c, h) = ((x0 + x1) / 2.0, 9.0);
            let mut p = BezPath::new();
            p.move_to((c, middle - h));
            p.line_to((c + h, middle));
            p.line_to((c, middle + h));
            p.line_to((c - h, middle));
            p.close_path();
            d.fill(p, Ink::Series(color), 1.0);
            Rect::new(c - h, y, c + h, y)
        } else {
            let r = Rect::new(x0, y + 4.0, x1.max(x0 + 4.0), y + ROW - 4.0);
            // What is done steps back; what is urgent has an outline.
            d.fill(rounded(r, 5.0), Ink::Card, 1.0);
            d.fill(rounded(r, 5.0), Ink::Series(color), if t.done { 0.35 } else { 1.0 });
            if t.urgent || t.active {
                d.pen(rounded(r.inset(1.5), 6.0), Pen { ink: if t.urgent { Ink::Text } else { Ink::Series(color) }, width: 1.5, dash: false });
            }
            r
        };
        let w = d.width(&t.name, SMALL);
        if !t.milestone && w + 14.0 <= r.width() {
            let ink = if t.done { Ink::Text } else { Ink::On(color) };
            d.text(t.name.clone(), SMALL, ink, Point::new(r.x0 + 8.0, middle), (0.0, 0.5));
        } else if r.x1 + 8.0 + w <= WIDE {
            d.text(t.name.clone(), SMALL, Ink::Text, Point::new(r.x1 + 7.0, middle), (0.0, 0.5));
        } else {
            let said = d.fit(&t.name, SMALL, r.x0 - 8.0);
            d.text(said, SMALL, Ink::Text, Point::new(r.x0 - 7.0, middle), (1.0, 0.5));
        }
    }
}
