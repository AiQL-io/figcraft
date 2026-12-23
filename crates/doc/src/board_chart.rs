//! Charts and figures on a board: what a [`crate::BoardItem::Chart`] keeps. It is a small table of
//! texts as typed or pasted (the first row names the columns, the first column the rows) and how
//! to show it. Pure data: the engine draws it as ordinary layers.

use serde::{Deserialize, Serialize};

/// What a chart is drawn as. From [`ChartKind::Number`] on they show figures and texts rather than
/// plot a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChartKind {
    #[default]
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Donut,
    Scatter,
    /// A figure in large type with its name, and a note under it.
    Number,
    /// A bar per row, filled as far as its value goes.
    Progress,
    /// The same as rings.
    Ring,
    /// Rows as moments along a line: when, what, and a note.
    Timeline,
    /// Rows as numbered steps: a name and what happens.
    Steps,
    /// Columns as cards side by side, a line for each row.
    Compare,
}

impl ChartKind {
    /// In menu order.
    pub const ALL: [ChartKind; 13] = [
        ChartKind::Column,
        ChartKind::Bar,
        ChartKind::Line,
        ChartKind::Area,
        ChartKind::Pie,
        ChartKind::Donut,
        ChartKind::Scatter,
        ChartKind::Number,
        ChartKind::Progress,
        ChartKind::Ring,
        ChartKind::Timeline,
        ChartKind::Steps,
        ChartKind::Compare,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ChartKind::Column => "column",
            ChartKind::Bar => "bar",
            ChartKind::Line => "line",
            ChartKind::Area => "area",
            ChartKind::Pie => "pie",
            ChartKind::Donut => "donut",
            ChartKind::Scatter => "scatter",
            ChartKind::Number => "number",
            ChartKind::Progress => "progress",
            ChartKind::Ring => "ring",
            ChartKind::Timeline => "timeline",
            ChartKind::Steps => "steps",
            ChartKind::Compare => "compare",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id().eq_ignore_ascii_case(id.trim()))
    }

    /// The name menus show (an English catalog key).
    pub fn label(self) -> &'static str {
        match self {
            ChartKind::Column => "Column chart",
            ChartKind::Bar => "Bar chart",
            ChartKind::Line => "Line chart",
            ChartKind::Area => "Area chart",
            ChartKind::Pie => "Pie chart",
            ChartKind::Donut => "Donut chart",
            ChartKind::Scatter => "Scatter chart",
            ChartKind::Number => "Big number",
            ChartKind::Progress => "Progress bars",
            ChartKind::Ring => "Progress rings",
            ChartKind::Timeline => "Timeline",
            ChartKind::Steps => "Steps",
            ChartKind::Compare => "Comparison",
        }
    }

    /// Whether its series can stand on one another.
    pub fn stacks(self) -> bool {
        matches!(self, ChartKind::Column | ChartKind::Bar | ChartKind::Area)
    }

    /// Whether it shows parts of a whole: one series, a colour per row.
    pub fn is_round(self) -> bool {
        matches!(self, ChartKind::Pie | ChartKind::Donut)
    }

    /// Whether it plots its table (so its marks can carry values and its series a legend), rather
    /// than showing figures or texts.
    pub fn plots(self) -> bool {
        !matches!(self, ChartKind::Number | ChartKind::Progress | ChartKind::Ring | ChartKind::Timeline | ChartKind::Steps | ChartKind::Compare)
    }
}

/// The most of a table a chart keeps, and the longest text in a cell.
pub const CHART_MAX_ROWS: usize = 200;
pub const CHART_MAX_COLUMNS: usize = 9;
pub const CHART_MAX_CELL: usize = 200;

/// A chart: its table and how it is shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Chart {
    pub kind: ChartKind,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Rows of cells: the first names the columns, the first cell of each other names the row.
    pub cells: Vec<Vec<String>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stacked: bool,
    /// Whether values are written on the marks, and whether a legend names the series; `None`: where
    /// it helps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legend: Option<bool>,
    /// Which chart colour the first series has; the others follow in order.
    #[serde(skip_serializing_if = "crate::node::is_default")]
    pub color: u8,
    /// Where the app around the editor got the table, in its own words (it can then offer newer
    /// numbers); empty for a table typed here.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
}

/// A number as it is written in a cell: its value, and what stands before and after its digits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figure {
    pub value: f64,
    pub before: String,
    pub after: String,
    /// Digits after the decimal point.
    pub decimals: usize,
}

/// The number text `s` says ("1,204.5", "$4.2M", "-3 %", "(12)"), if it says one. Spaces and commas
/// between digits only group them.
pub fn figure(s: &str) -> Option<Figure> {
    let s = s.trim();
    let (s, bracketed) = s.strip_prefix('(').and_then(|r| r.strip_suffix(')')).map_or((s, false), |r| (r, true));
    let first = s.find(|c: char| c.is_ascii_digit())?;
    // ".5" starts at its point.
    let first = if s.get(..first).is_some_and(|b| b.ends_with('.')) { first - 1 } else { first };
    let (head, rest) = s.split_at_checked(first)?;
    let end = rest
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_digit() || matches!(c, ',' | '.' | ' ' | '\u{a0}' | '\u{202f}')))
        .map_or(rest.len(), |(i, _)| i);
    let (digits, tail) = rest.split_at_checked(end)?;
    // "Q1 2026" and "12 May 2026" are names, not numbers.
    if tail.chars().any(|c| c.is_ascii_digit()) || head.chars().filter(|c| c.is_alphabetic()).count() > 3 || tail.trim().chars().count() > 12 {
        return None;
    }
    let number = digits.trim_end_matches([',', '.', ' ', '\u{a0}', '\u{202f}']);
    let tail = rest.get(number.len()..)?.trim_start_matches([',', '.']);
    let digits: String = number.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let value: f64 = digits.parse().ok().filter(|v: &f64| v.is_finite())?;
    let mut before = head.trim_start().to_string();
    let mut negative = bracketed;
    for sign in ['-', '\u{2212}'] {
        if let Some(at) = before.find(sign) {
            before.remove(at);
            negative = true;
        }
    }
    if before.chars().last().is_some_and(char::is_alphabetic) {
        // "Q1": a letter right before the digits makes it a name.
        return None;
    }
    before = before.trim_start_matches('+').to_string();
    let scale = match tail.trim_start().chars().next() {
        Some('K' | 'k') if ends_word(tail) => 1.0e3,
        Some('M' | 'm') if ends_word(tail) => 1.0e6,
        Some('B' | 'b') if ends_word(tail) => 1.0e9,
        _ => 1.0,
    };
    let after = if scale > 1.0 { tail.trim_start().chars().skip(1).collect() } else { tail.trim_end().to_string() };
    let decimals = if scale > 1.0 { 0 } else { digits.split_once('.').map_or(0, |(_, d)| d.len()) };
    Some(Figure { value: if negative { -value * scale } else { value * scale }, before, after, decimals })
}

/// Whether the letter `tail` starts with stands alone ("4.2M", not "4 months").
fn ends_word(tail: &str) -> bool {
    !tail.trim_start().chars().nth(1).is_some_and(char::is_alphabetic)
}

impl Chart {
    /// The chart with no more than it may hold, rows as long as the longest and no empty rows or
    /// columns at the end (at least a name row and column with one value).
    pub fn tidied(mut self) -> Self {
        self.title = clip(&self.title);
        self.source = clip(&self.source);
        self.cells.truncate(CHART_MAX_ROWS + 1);
        for r in &mut self.cells {
            r.truncate(CHART_MAX_COLUMNS);
            for c in r.iter_mut() {
                *c = clip(c);
            }
        }
        while self.cells.len() > 2 && self.cells.last().is_some_and(|r| r.iter().all(String::is_empty)) {
            self.cells.pop();
        }
        let used = self.cells.iter().map(|r| r.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1)).max().unwrap_or(0);
        let columns = used.max(2);
        self.cells.resize_with(self.cells.len().max(2), Vec::new);
        for r in &mut self.cells {
            r.resize_with(columns, String::new);
        }
        self
    }

    pub fn rows(&self) -> usize {
        self.cells.len().saturating_sub(1)
    }

    /// How many columns of values there are.
    pub fn series(&self) -> usize {
        self.cells.first().map_or(0, |r| r.len().saturating_sub(1))
    }

    /// What names row `row`, and column of values `series`.
    pub fn row_name(&self, row: usize) -> &str {
        self.cells.get(row + 1).and_then(|r| r.first()).map_or("", String::as_str)
    }
    /// What the first column holds.
    pub fn row_name_header(&self) -> &str {
        self.cells.first().and_then(|r| r.first()).map_or("", String::as_str)
    }
    pub fn series_name(&self, series: usize) -> &str {
        self.cells.first().and_then(|r| r.get(series + 1)).map_or("", String::as_str)
    }

    pub fn cell(&self, row: usize, series: usize) -> &str {
        self.cells.get(row + 1).and_then(|r| r.get(series + 1)).map_or("", String::as_str)
    }

    pub fn value(&self, row: usize, series: usize) -> Option<f64> {
        figure(self.cell(row, series)).map(|f| f.value)
    }
}

/// One line of at most [`CHART_MAX_CELL`] characters.
fn clip(s: &str) -> String {
    s.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(CHART_MAX_CELL).collect()
}
