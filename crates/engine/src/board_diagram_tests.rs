//! Diagrams: drawn from their text as layers that follow it, the size and the theme.

use figcraft_doc::{Document, NodeId};
use figcraft_geom::Rect;
use serde_json::{Value, json};

use crate::Session;
use crate::board_diagram::{KINDS, check, diagram_of};
use crate::board_tests::{board, id, node};
use crate::board_theme::THEMES;

fn diagram(s: &mut Session, source: &str) -> NodeId {
    id(&s.execute("board.diagram", &json!({"source": source})).unwrap(), "id")
}

/// Each text in it and its box on the page.
fn texts(doc: &Document, of: NodeId) -> Vec<(String, Rect)> {
    let all = doc.node(of).unwrap().children.iter();
    all.filter_map(|c| Some((doc.node(*c)?.kind.text()?.characters.clone(), doc.world_bounds(*c)?))).collect()
}

fn place(doc: &Document, of: NodeId, text: &str) -> Rect {
    texts(doc, of).into_iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("{text} isn't in {:?}", texts(doc, of))).1
}

/// Every layer is on the card, and no text lies on another.
fn assert_clear(doc: &Document, of: NodeId, what: &str) {
    let card = doc.world_bounds(of).unwrap().inflate(1.0, 1.0);
    let all = texts(doc, of);
    assert!(!all.is_empty(), "{what}: nothing said");
    for (i, (a, ra)) in all.iter().enumerate() {
        assert!(card.contains_rect(*ra), "{what}: {a} at {ra:?} is off its card {card:?}");
        for (b, rb) in &all[i + 1..] {
            let over = ra.intersect(*rb);
            assert!(over.width() < 2.0 || over.height() < 2.0, "{what}: {a} {ra:?} lies on {b} {rb:?}");
        }
    }
}

/// As assistants write them: every kind, with the shorthands they like.
const WRITTEN: &[(&str, &str)] = &[
    (
        "groups",
        "```mermaid\nflowchart LR\n  subgraph web[\"Web app\"]\n    direction TB\n    A[Browser] --> B{Signed in?}\n  end\n  subgraph cloud[Cloud]\n    C[(Database)]\n    D[[Worker]]\n    subgraph deep[Private]\n      E((Key))\n    end\n  end\n  B -->|yes| C\n  B -- \"no, ask\" --> A\n  D <--> C\n  D -.-> E\n  A & B ==> D\n  E ~~~ C\n  classDef hot fill:#f96,stroke:#333\n  class D,E hot\n  C:::hot\n  style A fill:#fff\n  linkStyle 0 stroke:red\n```",
    ),
    (
        "loops",
        "graph TD;\n  A[\"One<br/>two **bold**\"]-->B;\n  B-->C; C-->A;\n  C-->|again|C\n  B-->A\n  D@{ shape: diam, label: \"New way\" } --> A\n  user-service --> D",
    ),
    (
        "joined groups",
        "flowchart TB\n  subgraph one\n    a1-->a2\n  end\n  subgraph two\n    b1-->b2\n  end\n  one --> two\n  two --> c[Done]\n  c --> a1",
    ),
    (
        "sequence",
        "sequenceDiagram\n  autonumber\n  box rgb(200,220,255) Ours\n  participant S as Shop\n  participant W as Warehouse\n  end\n  actor U as Customer\n  U->>+S: Place an order with quite a lot to say about it\n  S->>+W: Reserve\n  alt in stock\n    W-->>S: Reserved\n    loop every hour\n      S->>S: Check again\n    end\n  else sold out\n    W-->>-S: Back order\n  end\n  Note over S,W: Checked every hour\n  Note right of U: Waits\n  S--x-U: Sorry",
    ),
    (
        "class",
        "classDiagram\n  direction LR\n  class Animal {\n    <<abstract>>\n    +String name\n    +List~Leg~ legs\n    +eat(food) bool*\n  }\n  class Duck\n  Duck : +swim()\n  Animal <|-- Duck : is a\n  Animal \"1\" *-- \"0..*\" Leg : has\n  Duck ..> Pond\n  Pond o-- Water\n  note for Duck \"Can swim\"\n  namespace Places {\n    class Pond\n  }",
    ),
    (
        "state",
        "stateDiagram-v2\n  [*] --> Draft\n  Draft --> Review : submit\n  Review --> Draft : changes\n  state Review {\n    [*] --> Legal\n    Legal --> Finance : ok\n    Finance --> [*]\n  }\n  state pick <<choice>>\n  Review --> pick\n  pick --> Live : yes\n  pick --> Draft : no\n  Live : Out in the open\n  note right of Draft : Only you see it\n  Live --> [*]",
    ),
    (
        "er",
        "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  ORDER ||--|{ LINE-ITEM : contains\n  CUSTOMER }|..|{ ADDRESS : uses\n  CUSTOMER {\n    string name PK \"their name\"\n    string email UK\n  }\n  ORDER {\n    int id PK, FK\n  }",
    ),
    (
        "gantt",
        "gantt\n  title A plan\n  dateFormat YYYY-MM-DD\n  axisFormat %d %b\n  excludes weekends\n  section Design of everything\n  Research :done, crit, a1, 2026-01-05, 10d\n  Sketches :active, a2, after a1, 7d\n  section Build\n  First version with a long name :b1, after a1 a2, 2026-03-20\n  Test : 5d\n  Launch :milestone, m1, after b1, 0d",
    ),
    (
        "mindmap",
        "mindmap\n  root((The launch))\n    Product\n      Price\n      id1[Free trial]\n        Two weeks\n    Market\n      Ads\n      ::icon(fa fa-book)\n      Events\n    Team",
    ),
    ("timeline", "timeline\n  title Us\n  2024 : Founded\n  2025 : First customer : Ten people\n  2026 : Launch"),
    ("pie", "pie showData title Where time goes\n  \"Meetings\" : 40\n  \"Work\" : 60"),
    ("xychart", "xychart-beta\n  title \"Sales\"\n  x-axis [jan, feb, mar]\n  y-axis \"Revenue\" 0 --> 100\n  bar [50, 60, 75]"),
];

#[test]
fn diagrams_as_assistants_write_them_are_drawn_with_nothing_lying_on_anything() {
    let examples = KINDS.iter().map(|k| (k.0, k.2));
    for (what, source) in WRITTEN.iter().copied().chain(examples) {
        let mut s = board();
        let d = diagram(&mut s, source);
        assert_clear(s.doc().unwrap(), d, what);
        for t in [THEMES[1].id, THEMES[4].id] {
            s.execute("board.theme", &json!({"name": t})).unwrap();
            assert_clear(s.doc().unwrap(), d, &format!("{what} in {t}"));
        }
    }
}

#[test]
fn what_cannot_be_drawn_is_refused_with_its_line() {
    for (source, line) in [
        ("", ""),
        ("hello", "`hello`"),
        ("flowchart TD\n  A -->\n", "line 2"),
        ("flowchart TD\n  A[open --> B", "line 2"),
        ("flowchart TD\n  subgraph a\n  b", "line 3"),
        ("flowchart TD\n  subgraph a\n  b\n  end\n  a --> b", "inside"),
        ("sequenceDiagram\n  A->>B: hi\n  deactivate A", "line 3"),
        ("sequenceDiagram\n  alt x\n  A->>B: hi", "never closed"),
        ("classDiagram\n  class A {\n  +x", "never closed"),
        ("stateDiagram-v2\n  a --> b\n  --", "line 3"),
        ("erDiagram\n  A knows B well", "line 2"),
        ("gantt\n  A : 5d", "line 2"),
        ("gantt\n  A : a, 2026-02-31, 5d", "line 2"),
        ("mindmap\n  a\n  b", "line 3"),
        ("gitGraph\n  commit", "gitGraph"),
        ("pie\n  \"a\" : 1e308", "line 2"),
    ] {
        let why = check(source).unwrap_err();
        assert!(why.contains(line), "{source:?}: {why}");
        let mut s = board();
        assert!(s.execute("board.diagram", &json!({"source": source})).is_err() || source.is_empty(), "{source:?}");
    }
}

#[test]
fn any_cut_of_a_diagram_is_read_or_refused_and_never_breaks() {
    for (_, source) in WRITTEN {
        for end in (0..source.len()).filter(|e| source.is_char_boundary(*e)) {
            let _ = check(&source[..end]);
            let _ = check(&format!("{}\n{}", source.lines().take(2).collect::<Vec<_>>().join("\n"), &source[end..]));
        }
    }
    // Drawn too: a text that is read can always be laid out.
    for (_, source) in WRITTEN {
        for n in 2..source.lines().count() {
            let cut = source.lines().take(n).collect::<Vec<_>>().join("\n");
            if check(&cut).is_ok() {
                diagram(&mut board(), &cut);
            }
        }
    }
}

#[test]
fn a_flow_goes_its_way_and_groups_hold_their_own() {
    let mut s = board();
    let d = diagram(&mut s, "flowchart TD\n  A --> B\n  B --> C\n  C --> A");
    let doc = s.doc().unwrap();
    assert!(place(doc, d, "A").y1 < place(doc, d, "B").y0 && place(doc, d, "B").y1 < place(doc, d, "C").y0);
    s.execute("board.diagramEdit", &json!({"id": d, "source": "flowchart LR\n  A --> B"})).unwrap();
    let doc = s.doc().unwrap();
    assert!(place(doc, d, "A").x1 < place(doc, d, "B").x0);
    assert_eq!(texts(doc, d).len(), 2, "what the new text doesn't say is gone");
}

#[test]
fn an_entity_is_one_box_however_often_it_is_named() {
    let mut s = board();
    let d = diagram(&mut s, "erDiagram\n  A ||--o{ B : has\n  B ||--|{ C : holds\n  B {\n    int id PK\n  }");
    let said: Vec<String> = texts(s.doc().unwrap(), d).into_iter().map(|t| t.0).collect();
    for name in ["A", "B", "C", "has", "holds"] {
        assert_eq!(said.iter().filter(|t| *t == name).count(), 1, "{name} in {said:?}");
    }
}

#[test]
fn a_diagram_keeps_its_scale_when_its_text_changes_and_fits_its_card() {
    let mut s = board();
    let d = diagram(&mut s, "flowchart TD\n  A --> B");
    let (w, h) = (node(&s, d).width, node(&s, d).height);
    s.execute("node.set", &json!({"ids": [d], "props": {"width": w * 2.0, "height": h * 2.0}})).unwrap();
    let tall = place(s.doc().unwrap(), d, "A").height();
    s.execute("board.diagramEdit", &json!({"id": d, "source": "flowchart TD\n  A --> B --> C --> D"})).unwrap();
    assert!(node(&s, d).height > h * 2.5, "the card grows with its text");
    assert!((place(s.doc().unwrap(), d, "A").height() - tall).abs() < 1.0, "letters stay as large as they were");
    assert_clear(s.doc().unwrap(), d, "grown");
}

#[test]
fn new_diagrams_and_charts_cover_nothing() {
    let mut s = board();
    for i in 0..6 {
        let made = if i % 2 == 0 { s.execute("board.chart", &json!({})) } else { s.execute("board.diagram", &json!({"kind": "er"})) };
        made.unwrap();
    }
    let doc = s.doc().unwrap();
    let page = s.page().unwrap();
    let all: Vec<Rect> = doc.node(page).unwrap().children.iter().map(|c| doc.world_bounds(*c).unwrap()).collect();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert!(a.intersect(*b).area() < 1.0, "{a:?} covers {b:?}");
        }
    }
}

#[test]
fn a_diagram_comes_back_from_undo_and_a_file_as_it_was() {
    let mut s = board();
    let d = diagram(&mut s, WRITTEN[0].1);
    let before = texts(s.doc().unwrap(), d);
    s.execute("board.diagramEdit", &json!({"id": d, "source": "flowchart TD\n  X"})).unwrap();
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(texts(s.doc().unwrap(), d), before);
    let kept: Value = serde_json::to_value(s.doc().unwrap().node(d).unwrap()).unwrap();
    let back: figcraft_doc::Node = serde_json::from_value(kept).unwrap();
    assert_eq!(back.board, s.doc().unwrap().node(d).unwrap().board);
    assert!(diagram_of(s.doc().unwrap(), d).unwrap().source.contains("subgraph"));
}

/// Text no command let in, as a file or another person's copy can hold it, is drawn (or says why
/// not) however deep or long it is, in the small stack a browser gives.
#[test]
fn hostile_text_from_a_file_never_breaks_the_board() {
    let deep = |head: &str, open: &str, n: usize| {
        let body = (0..n).map(|i| format!("{}\n", open.replace('#', &i.to_string()))).collect::<String>();
        format!("{head}\n{body}")
    };
    let closed = |head: &str, open: &str, shut: &str, n: usize| format!("{}x\n{}", deep(head, open, n), format!("{shut}\n").repeat(n));
    let indented = |n: usize| (0..n).map(|i| format!("{}t{i}\n", " ".repeat(i + 1))).collect::<String>();
    let dense = (0..399).map(|i| format!("n{} --> n{}\n", i % 40, (i * 7 + 3) % 40)).collect::<String>();
    let texts = [
        closed("flowchart TD", "subgraph g#", "end", 390),
        closed("flowchart TD", "subgraph g#", "end", 3000),
        closed("stateDiagram-v2", "state s# {", "}", 390),
        closed("stateDiagram-v2", "state s# {", "}", 3000),
        closed("sequenceDiagram\nA->>B: x", "loop l#", "end", 390),
        format!("mindmap\n{}", indented(300)),
        format!("mindmap\n root\n{}", "  a\n".repeat(390)),
        format!("flowchart LR\n{dense}"),
        format!("flowchart TD\n{}", "[(".repeat(20_000)),
        format!("flowchart TD\nA{}", " --> A".repeat(5000)),
        format!("gantt\nsection a\n t: a, 0001-01-01, 9999999999999d\n{}", "u: after a, 99999999d\n".repeat(200)),
        "pie\n \"a\" : 1e308\n \"b\" : 1e308".into(),
    ];
    for text in texts {
        let what: String = text.chars().take(40).collect();
        let run = move || {
            let mut s = board();
            let d = diagram(&mut s, "flowchart TD\n  A");
            let mut doc = s.doc().unwrap().clone();
            let before = doc.clone();
            doc.get_mut(d).unwrap().board = Some(figcraft_doc::BoardItem::Diagram(figcraft_doc::Diagram { source: text, color: 0 }.tidied()));
            doc.mark_dirty([d]);
            crate::normalize(&mut doc, &before);
            assert!(!doc.node(d).unwrap().children.is_empty());
        };
        std::thread::Builder::new().stack_size(1 << 20).spawn(run).unwrap().join().unwrap_or_else(|_| panic!("{what}"));
    }
}
