//! Mermaid's figures that the board's charts already draw: pies, timelines and simple charts.

use figcraft_doc::{Chart, ChartKind};

use super::read::{Read, Row, clean, snippet, word, wrong};

/// The largest number drawn: sums of any beyond it could run out of range.
const LARGEST: f64 = 1e15;

fn number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.abs() <= LARGEST)
}

pub(super) fn pie(head: &str, rows: &[Row]) -> Read<Chart> {
    let mut chart = Chart { kind: ChartKind::Pie, cells: vec![vec![String::new(), String::new()]], ..Chart::default() };
    let mut last = 1;
    let head = head.trim().strip_prefix("showData").unwrap_or(head).trim();
    for (n, row) in std::iter::once(&(1, head)).chain(rows) {
        last = *n;
        let s = row.trim();
        let (first, rest) = word(s);
        match first {
            "" | "showData" | "accTitle:" | "accDescr:" => {}
            "title" => chart.title = clean(rest),
            _ => {
                let Some((name, value)) = s.rsplit_once(':').filter(|(_, v)| number(v).is_some_and(|v| v >= 0.0)) else {
                    return wrong(*n, format!("can't read {} (a slice is written like `\"Email\" : 40`)", snippet(s)));
                };
                chart.cells.push(vec![clean(name), value.trim().to_string()]);
            }
        }
    }
    if chart.cells.len() < 2 { wrong(last, "there is no slice in the pie yet") } else { Ok(chart.tidied()) }
}

pub(super) fn timeline(rows: &[Row]) -> Read<Chart> {
    let mut chart = Chart { kind: ChartKind::Timeline, cells: vec![["When", "What", "Note"].map(String::from).to_vec()], ..Chart::default() };
    let mut last = 1;
    for (n, row) in rows {
        last = *n;
        let s = row.trim();
        let (first, rest) = word(s);
        match first {
            "title" => chart.title = clean(rest),
            // A row per moment: its sections have nowhere to stand.
            "section" => return wrong(*n, "a timeline's sections can't be drawn yet; leave them out or use `gantt`"),
            "accTitle:" | "accDescr:" => {}
            _ => {
                let mut parts = s.split(" : ").flat_map(|p| p.split(": ")).map(|p| clean(p.trim_matches(':')));
                let when = parts.next().unwrap_or_default();
                let more: Vec<String> = parts.filter(|p| !p.is_empty()).collect();
                if when.is_empty() {
                    // `: another event` goes on with the moment above.
                    let Some(row) = chart.cells.last_mut().filter(|r| r.len() == 3 && r[0] != "When") else {
                        return wrong(*n, "an event needs its moment first");
                    };
                    let sep = if row[2].is_empty() { "" } else { ", " };
                    row[2] = format!("{}{sep}{}", row[2], more.join(", "));
                    continue;
                }
                let mut more = more.into_iter();
                let what = more.next().unwrap_or_default();
                chart.cells.push(vec![when, what, more.collect::<Vec<_>>().join(", ")]);
            }
        }
    }
    if chart.cells.len() < 2 { wrong(last, "there is no moment in the timeline yet") } else { Ok(chart.tidied()) }
}

/// `[a, "b c", d]` as its texts.
fn list(s: &str) -> Option<Vec<String>> {
    let inner = s.trim().strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.split(',').map(clean).collect())
}

pub(super) fn xy(head: &str, rows: &[Row]) -> Read<Chart> {
    let mut names: Vec<String> = Vec::new();
    let mut series: Vec<(bool, String, Vec<String>)> = Vec::new();
    let mut chart = Chart { kind: ChartKind::Column, ..Chart::default() };
    let mut last = 1;
    for (n, row) in rows {
        last = *n;
        let s = row.trim();
        let (first, rest) = word(s);
        match first {
            "title" => chart.title = clean(rest),
            "y-axis" | "accTitle:" | "accDescr:" => {}
            "x-axis" => {
                let from = rest.find('[').ok_or_else(|| format!("line {n}: only an x-axis with names (`x-axis [Jan, Feb]`) can be drawn"))?;
                names = list(&rest[from..]).ok_or_else(|| format!("line {n}: can't read {}", snippet(rest)))?;
            }
            "bar" | "line" => {
                let from = rest.find('[').unwrap_or(0);
                let values = list(&rest[from..]).filter(|v| v.iter().all(|v| number(v).is_some()));
                series.push((
                    first == "bar",
                    clean(&rest[..from]),
                    values.ok_or_else(|| format!("line {n}: can't read the numbers in {}", snippet(rest)))?,
                ));
            }
            _ => return wrong(*n, format!("can't read {}", snippet(s))),
        }
    }
    let Some(bars) = series.first().map(|s| s.0) else { return wrong(last, "there is no `bar` or `line` in the chart yet") };
    if series.iter().any(|s| s.0 != bars) {
        return wrong(last, "bars and lines in one chart can't be drawn yet; use one of them");
    }
    chart.kind = match (bars, head.trim() == "horizontal") {
        (true, true) => ChartKind::Bar,
        (true, false) => ChartKind::Column,
        _ => ChartKind::Line,
    };
    chart.cells = vec![std::iter::once(String::new()).chain(series.iter().map(|s| s.1.clone())).collect()];
    for i in 0..series.iter().map(|s| s.2.len()).max().unwrap_or(0) {
        let name = names.get(i).cloned().unwrap_or_else(|| (i + 1).to_string());
        chart.cells.push(std::iter::once(name).chain(series.iter().map(|s| s.2.get(i).cloned().unwrap_or_default())).collect());
    }
    Ok(chart.tidied())
}
