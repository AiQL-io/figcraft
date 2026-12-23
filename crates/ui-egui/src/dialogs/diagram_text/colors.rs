//! The colours of a diagram's text as it is typed: its words, labels, arrows, numbers and
//! comments, and the line that can't be read.

use std::ops::Range;

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Stroke};

use crate::theme::Tokens;

/// What a stretch of a diagram's text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// A word of the syntax.
    Keyword,
    /// Text the diagram shows.
    Label,
    Arrow,
    Number,
    Comment,
}

/// Words that start a line and mean something there.
const STARTS: &str = "sequenceDiagram classDiagram erDiagram gantt pie mindmap timeline participant actor autonumber activate deactivate create destroy box loop alt else opt par and critical option break rect end note Note subgraph class classDef style linkStyle click namespace state title section dateFormat axisFormat tickInterval excludes todayMarker x-axis y-axis line bar showData accTitle accDescr";
/// Kinds whose first line goes on with words of the syntax.
const HEADS: [&str; 6] = ["flowchart", "graph", "stateDiagram", "stateDiagram-v2", "xychart-beta", "xychart"];
/// Words that mean something further on in a line.
const WITHIN: &str = "as over left of right participant actor";
const TASK: &str = "done active crit milestone after until";

fn listed(list: &str, w: &str) -> bool {
    list.split(' ').any(|k| k == w)
}

fn in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// How the diagram's lines are read.
#[derive(Clone, Copy, Default)]
struct Kind {
    /// Brackets hold a shape's text.
    boxes: bool,
    /// Bars hold a link's text.
    bars: bool,
    /// What follows a colon is shown.
    after_colon: bool,
    /// Lines are tasks: what comes before the colon is shown.
    tasks: bool,
    /// Links are written with bars and braces.
    feet: bool,
}

fn kind(head: &str) -> Kind {
    let none = Kind::default();
    match head {
        "flowchart" | "graph" => Kind { boxes: true, bars: true, ..none },
        "mindmap" => Kind { boxes: true, ..none },
        "sequenceDiagram" | "classDiagram" | "stateDiagram" | "stateDiagram-v2" => Kind { after_colon: true, ..none },
        "erDiagram" => Kind { after_colon: true, feet: true, ..none },
        "gantt" => Kind { tasks: true, ..none },
        _ => none,
    }
}

/// The stretches of `source` with a colour of their own, in order and apart.
pub(crate) fn parts(source: &str) -> Vec<(Range<usize>, Part)> {
    let (mut out, mut at, mut is) = (Vec::new(), 0, None);
    for line in source.split_inclusive('\n') {
        let text = line.trim_end();
        let start = text.len() - text.trim_start().len();
        if text.trim_start().starts_with("%%") {
            out.push((at + start..at + text.len(), Part::Comment));
        } else if start < text.len() {
            let head = is.is_none();
            let k = *is.get_or_insert_with(|| kind(text.split_whitespace().next().unwrap_or_default()));
            let mut l = Line { text, at, k, head, out: &mut out };
            l.read(start);
        }
        at += line.len();
    }
    out
}

/// The stretches of a map's places with a colour of their own: where a place is, and its value.
fn places(text: &str) -> Vec<(Range<usize>, Part)> {
    let (mut out, mut at) = (Vec::new(), 0);
    for line in text.split_inclusive('\n') {
        let end = line.trim_end().len();
        let colon = line.rfind(':').unwrap_or(end);
        let open = line.get(..colon).and_then(|n| n.rfind('(')).unwrap_or(colon);
        out.extend([(at..at + open, Part::Label), (at + open..at + colon, Part::Arrow), (at + colon..at + end, Part::Number)]);
        at += line.len();
    }
    out.retain(|p| !p.0.is_empty());
    out
}

struct Line<'a> {
    text: &'a str,
    /// Where the line starts in the whole text.
    at: usize,
    k: Kind,
    /// It names the diagram's kind.
    head: bool,
    out: &'a mut Vec<(Range<usize>, Part)>,
}

impl Line<'_> {
    fn put(&mut self, from: usize, to: usize, part: Part) {
        if from < to {
            self.out.push((self.at + from..self.at + to, part));
        }
    }

    /// Where the run of characters `is` takes ends, from `i` on.
    fn run(&self, i: usize, is: impl Fn(char) -> bool) -> usize {
        let rest = self.text.get(i..).unwrap_or_default();
        i + rest.find(|c| !is(c)).unwrap_or(rest.len())
    }

    fn find(&self, from: usize, any: &[char]) -> usize {
        self.text.get(from..).and_then(|r| r.find(any)).map_or(self.text.len(), |j| from + j)
    }

    fn read(&mut self, start: usize) {
        let text = self.text;
        let mut i = start;
        let first = text.get(i..).unwrap_or_default().split_whitespace().next().unwrap_or_default();
        if (self.head && HEADS.contains(&first)) || listed(STARTS, first) {
            i += first.len();
            self.put(start, i, Part::Keyword);
        } else if self.k.tasks
            && let Some(colon) = text.find(':')
        {
            self.put(start, colon, Part::Label);
            i = colon;
        }
        if matches!(first, "title" | "section") {
            return self.put(i, text.len(), Part::Label);
        }
        while let Some(c) = text.get(i..).and_then(|r| r.chars().next()) {
            i = self.next(i, c);
        }
    }

    /// Reads what starts at `i` with `c`, and says where the next thing starts.
    fn next(&mut self, i: usize, c: char) -> usize {
        let (text, k) = (self.text, self.k);
        let after = i + c.len_utf8();
        let arrow = |c: char| "-=.<>~".contains(c) || (k.feet && "|{}".contains(c));
        if c == '"' || (c == '|' && k.bars) {
            let end = (self.find(after, &[c]) + 1).min(text.len());
            self.put(i, end, Part::Label);
            return end;
        }
        if k.boxes && "[({".contains(c) {
            let from = self.run(i, |c| "[({".contains(c));
            let to = self.find(from, &['[', ']', ')', '}']).max(from);
            self.put(from, to, Part::Label);
            return self.run(to, |c| "])}".contains(c)).max(from);
        }
        if arrow(c) {
            let end = self.run(i, |c| arrow(c) || (k.feet && c == 'o'));
            if end - i > 1 {
                self.put(i, end, Part::Arrow);
            }
            return end;
        }
        if c == ':' && k.after_colon && !text.get(i..).unwrap_or_default().starts_with("::") {
            self.put(after, text.len(), Part::Label);
            return text.len();
        }
        if c.is_ascii_digit() {
            let end = self.run(i, |c| in_word(c) || c == '-' || c == '.');
            self.put(i, end, Part::Number);
            return end;
        }
        if in_word(c) {
            let end = self.run(i, in_word);
            let w = text.get(i..end).unwrap_or_default();
            if self.head || (k.tasks && listed(TASK, w)) || (k.after_colon && listed(WITHIN, w)) {
                self.put(i, end, Part::Keyword);
            }
            return end;
        }
        // A colon of `:::` is no label's.
        if c == ':' { self.run(i, |c| c == ':') } else { after }
    }
}

pub(crate) fn color(part: Part, t: &Tokens) -> Color32 {
    match part {
        Part::Keyword => t.code_keyword,
        Part::Label => t.code_string,
        Part::Number => t.code_number,
        Part::Arrow => t.component,
        Part::Comment => t.text_secondary,
    }
}

/// `source`, a diagram's text or a `map`'s places, with its colours, for the field. `wrong` is the line that can't be read, counted from 1.
pub(crate) fn job(source: &str, map: bool, wrong: Option<usize>, t: &Tokens, wrap: f32) -> LayoutJob {
    let format = |color: Color32| TextFormat::simple(FontId::monospace(12.0), color);
    let mut job = LayoutJob::default();
    let bad: Range<usize> = wrong
        .and_then(|n| {
            let from = source.split_inclusive('\n').take(n.checked_sub(1)?).map(str::len).sum::<usize>();
            let line = source.get(from..)?.lines().next()?;
            Some(from + line.len() - line.trim_start().len()..from + line.trim_end().len())
        })
        .unwrap_or(0..0);
    let mut put = |range: Range<usize>, color: Color32| {
        // The line that is wrong is underlined, and only it.
        let (a, b) = (bad.start.clamp(range.start, range.end), bad.end.clamp(range.start, range.end));
        for (r, under) in [(range.start..a, false), (a..b, true), (b..range.end, false)] {
            let mut f = format(color);
            if under {
                f.underline = Stroke::new(1.0, t.danger);
            }
            if let Some(s) = source.get(r).filter(|s| !s.is_empty()) {
                job.append(s, 0.0, f);
            }
        }
    };
    let mut at = 0;
    for (r, part) in if map { places(source) } else { parts(source) } {
        put(at..r.start, t.text);
        at = r.end;
        put(r, color(part, t));
    }
    put(at..source.len(), t.text);
    job.wrap.max_width = wrap;
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(source: &str, part: Part) -> Vec<&str> {
        parts(source).into_iter().filter(|p| p.1 == part).map(|p| source[p.0].trim()).collect()
    }

    #[test]
    fn a_diagrams_text_is_coloured_by_what_it_means() {
        let s = "flowchart LR\n  %% our way\n  A([Idée]) -->|Yes| B{Worth it?}\n  B -.-> C[\"Go: now\"]\n";
        assert_eq!(of(s, Part::Keyword), ["flowchart", "LR"]);
        assert_eq!(of(s, Part::Label), ["Idée", "|Yes|", "Worth it?", "\"Go: now\""]);
        assert_eq!(of(s, Part::Arrow), ["-->", "-.->"]);
        assert_eq!(of(s, Part::Comment), ["%% our way"]);
        let s = "sequenceDiagram\n  participant A as Ann\n  A->>B: Hello -- there\n  Note over A,B: So 3";
        assert_eq!(of(s, Part::Keyword), ["sequenceDiagram", "participant", "as", "Note", "over"]);
        assert_eq!(of(s, Part::Label), ["Hello -- there", "So 3"]);
        let s = "gantt\n  title Plan 1\n  Research :done, a, 2026-01-05, 10d";
        assert_eq!(of(s, Part::Label), ["Plan 1", "Research"]);
        assert_eq!(of(s, Part::Number), ["2026-01-05", "10d"]);
        assert_eq!(of("erDiagram\n A ||--o{ B : has", Part::Arrow), ["||--o{"]);
    }

    #[test]
    fn colouring_never_changes_or_loses_the_text() {
        let whole = "flowchart TD\nA[(Ünï] --> {{\"\n|x\n\n  gantt :: : [é\r\nerDiagram ||";
        for end in (0..=whole.len()).filter(|e| whole.is_char_boundary(*e)) {
            for head in ["", "erDiagram\n", "gantt\n", "sequenceDiagram\n"] {
                let s = format!("{head}{}", &whole[..end]);
                for wrong in [None, Some(0), Some(2), Some(99)] {
                    assert!([true, false].iter().all(|map| job(&s, *map, wrong, &Tokens::dark(), 100.0).text == s), "{s:?}");
                }
                assert!(parts(&s).windows(2).all(|w| w[0].0.end <= w[1].0.start), "{s:?}");
            }
        }
    }

    #[test]
    fn only_the_line_that_is_wrong_is_underlined() {
        let s = "flowchart LR\n  A --> B\n  A --> [";
        let j = job(s, false, Some(3), &Tokens::light(), 100.0);
        let under: String =
            j.sections.iter().filter(|x| x.format.underline.width > 0.0).map(|x| &j.text[x.byte_range.start.0..x.byte_range.end.0]).collect();
        assert_eq!(under, "A --> [");
    }

    #[test]
    fn every_colour_reads_on_the_field() {
        let l = |c: Color32| figcraft_color::Color::from_rgb8_const(c.r(), c.g(), c.b());
        for t in [Tokens::dark(), Tokens::light()] {
            for p in [Part::Keyword, Part::Label, Part::Arrow, Part::Number, Part::Comment] {
                let r = l(color(p, &t)).contrast(l(t.field));
                assert!(r >= 4.5, "{p:?} in {}: {r}", if t.dark { "dark" } else { "light" });
            }
        }
    }
}
