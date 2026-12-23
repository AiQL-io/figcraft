//! The sets board shapes come in, which the More shapes panel shows and searches, and the outlines
//! only those sets have: architecture and network symbols, UML activity and state symbols, and
//! journey and site map blocks, all drawn for FigCraft.

use figcraft_geom::kurbo::{Ellipse, RoundedRect};
use figcraft_geom::{BezPath, Rect, Shape};

use crate::BoardShape;
use crate::board::{circle, with_lines};

/// A set of board shapes, as the More shapes panel groups them. A shape can be in more than one
/// (the database is a flowchart symbol and an architecture one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShapeSet {
    Basic,
    Flowchart,
    Architecture,
    Uml,
    Journey,
    Icons,
}

impl ShapeSet {
    pub const ALL: [ShapeSet; 6] = [ShapeSet::Basic, ShapeSet::Flowchart, ShapeSet::Architecture, ShapeSet::Uml, ShapeSet::Journey, ShapeSet::Icons];

    /// The id used in commands, and the English name shown in the UI.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            ShapeSet::Basic => ("basic", "Basic shapes"),
            ShapeSet::Flowchart => ("flowchart", "Flowchart"),
            ShapeSet::Architecture => ("architecture", "Architecture and network"),
            ShapeSet::Uml => ("uml", "UML activity and state"),
            ShapeSet::Journey => ("journey", "Journey and site map"),
            ShapeSet::Icons => ("icons", "Icons"),
        }
    }

    pub fn id(self) -> &'static str {
        self.names().0
    }

    pub fn label(self) -> &'static str {
        self.names().1
    }

    pub fn from_id(s: &str) -> Option<ShapeSet> {
        ShapeSet::ALL.into_iter().find(|k| k.id().eq_ignore_ascii_case(s))
    }

    /// Its shapes, in the order they show.
    pub fn shapes(self) -> &'static [BoardShape] {
        use BoardShape::*;
        match self {
            ShapeSet::Basic => &[
                Rectangle,
                RoundedRectangle,
                Ellipse,
                Diamond,
                Triangle,
                TriangleDown,
                ParallelogramRight,
                ParallelogramLeft,
                Trapezoid,
                Pentagon,
                Hexagon,
                Octagon,
                Star,
                Plus,
                ArrowLeft,
                ArrowRight,
                Chevron,
                SpeechBubble,
            ],
            ShapeSet::Flowchart => &[
                Database,
                Queue,
                Document,
                MultipleDocuments,
                File,
                Folder,
                PredefinedProcess,
                ManualInput,
                InternalStorage,
                Shield,
                SummingJunction,
                Or,
            ],
            ShapeSet::Architecture => &[Server, Database, Cloud, User, Queue, Firewall, Browser, MobileDevice],
            ShapeSet::Uml => &[Action, Diamond, State, FinalNode, SendSignal, ReceiveSignal],
            ShapeSet::Journey => &[User, Page, PageGroup, Milestone, Chevron, SpeechBubble, ArrowRight],
            ShapeSet::Icons => &BoardShape::ICONS,
        }
    }

    /// The sets with the shapes in them that `query` finds ([`ShapeSet::finds`]), in order,
    /// leaving out sets with none; every set, whole, for an empty query.
    pub fn search(query: &str) -> Vec<(ShapeSet, Vec<BoardShape>)> {
        ShapeSet::ALL
            .into_iter()
            .map(|set| (set, set.shapes().iter().copied().filter(|b| set.finds(*b, query)).collect::<Vec<_>>()))
            .filter(|(_, shapes)| !shapes.is_empty())
            .collect()
    }

    /// Whether search `query` finds `shape` in this set: every word of it is part of the shape's
    /// English name or its other words, or of this set's name (not another set's, so a set's name
    /// finds only the shapes under it), ignoring case. An empty query finds every shape.
    pub fn finds(self, shape: BoardShape, query: &str) -> bool {
        let hay = format!("{} {} {}", shape.label(), shape.keywords(), self.label()).to_lowercase();
        query.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
    }
}

impl BoardShape {
    /// Other English words it is searched by, besides its name and its set's name.
    fn keywords(self) -> &'static str {
        match self {
            BoardShape::Database => "data storage sql store table",
            BoardShape::Queue => "messages buffer stream topic",
            BoardShape::Server => "host computer machine backend service",
            BoardShape::Cloud => "internet hosting provider network",
            BoardShape::User => "person actor persona customer people",
            BoardShape::Firewall => "security wall network",
            BoardShape::Browser => "web website window app",
            BoardShape::MobileDevice => "phone tablet app",
            BoardShape::Action => "activity task step",
            BoardShape::State => "status",
            BoardShape::FinalNode => "end stop final",
            BoardShape::SendSignal => "message event output",
            BoardShape::ReceiveSignal => "message event accept input",
            BoardShape::Page => "screen website",
            BoardShape::PageGroup => "section pages screens",
            BoardShape::Milestone => "flag goal",
            BoardShape::Diamond => "decision choice",
            BoardShape::Chevron => "stage step phase",
            BoardShape::Lightbulb => "idea insight",
            BoardShape::Heart => "love like favorite health",
            BoardShape::Check => "done yes success approved",
            BoardShape::Clock => "time hour deadline schedule",
            BoardShape::Target => "goal aim objective focus",
            BoardShape::Calendar => "date schedule month",
            BoardShape::Mail => "email envelope message letter",
            BoardShape::Lock => "security private password",
            BoardShape::Trophy => "award win prize success",
            BoardShape::Gear => "settings process machine",
            BoardShape::Growth => "chart increase bars results",
            BoardShape::Pin => "location place address",
            BoardShape::SpeechBubble => "quote comment thought",
            _ => "",
        }
    }
}

/// A circle of radius `r` about (`x`, `y`), closed so lines can follow it in the same path.
fn dot(x: f64, y: f64, r: f64) -> BezPath {
    let mut p = Ellipse::from_rect(Rect::new(x - r, y - r, x + r, y + r)).to_path(0.1);
    p.close_path();
    p
}

/// A rack unit: a box with a band at the top holding two drive slots and a light.
pub(crate) fn server(w: f64, h: f64) -> BezPath {
    let mut p = with_lines(Rect::new(0.0, 0.0, w, h).to_path(0.1), w, h, &[[0.0, 0.24, 1.0, 0.24], [0.1, 0.09, 0.55, 0.09], [0.1, 0.16, 0.55, 0.16]]);
    p.extend(dot(w * 0.82, h * 0.12, (w.min(h) * 0.04).min(h * 0.08)));
    p
}

/// A cloud: a flat base under a big lobe and a smaller one each side.
pub(crate) fn cloud(w: f64, h: f64) -> BezPath {
    let at = |x: f64, y: f64| (x * w, y * h);
    let mut p = BezPath::new();
    // Each side's middle, where connectors attach, is on the outline: the side lobes reach the
    // box's edges at half its height and the big lobe its top at half its width.
    p.move_to(at(0.2, 1.0));
    p.curve_to(at(0.08, 1.0), at(0.0, 0.8), at(0.0, 0.5));
    p.curve_to(at(0.0, 0.38), at(0.1, 0.3), at(0.24, 0.32));
    p.curve_to(at(0.26, 0.12), at(0.38, 0.0), at(0.5, 0.0));
    p.curve_to(at(0.66, 0.0), at(0.78, 0.12), at(0.8, 0.3));
    p.curve_to(at(0.92, 0.3), at(1.0, 0.4), at(1.0, 0.5));
    p.curve_to(at(1.0, 0.8), at(0.92, 1.0), at(0.8, 1.0));
    p.close_path();
    p
}

/// A person: a round head over rounded shoulders, the text on the body. The shoulders reach the
/// box's sides at half its height, where connectors attach.
pub(crate) fn user(w: f64, h: f64) -> BezPath {
    let r = (w * 0.2).min(h * 0.2);
    let mut p = Ellipse::from_rect(Rect::new(w / 2.0 - r, 0.0, w / 2.0 + r, 2.0 * r)).to_path(0.1);
    p.close_path();
    let at = |x: f64, y: f64| (x * w, y * h);
    p.move_to(at(0.0, 1.0));
    p.line_to(at(0.0, 0.5));
    p.curve_to(at(0.0, 0.46), at(0.2, 0.42), at(0.5, 0.42));
    p.curve_to(at(0.8, 0.42), at(1.0, 0.46), at(1.0, 0.5));
    p.line_to(at(1.0, 1.0));
    p.close_path();
    p
}

/// A box with two rows of bricks along its top.
pub(crate) fn firewall(w: f64, h: f64) -> BezPath {
    with_lines(
        Rect::new(0.0, 0.0, w, h).to_path(0.1),
        w,
        h,
        &[
            [0.0, 0.14, 1.0, 0.14],
            [0.0, 0.28, 1.0, 0.28],
            [0.33, 0.0, 0.33, 0.14],
            [0.67, 0.0, 0.67, 0.14],
            [0.17, 0.14, 0.17, 0.28],
            [0.5, 0.14, 0.5, 0.28],
            [0.83, 0.14, 0.83, 0.28],
        ],
    )
}

/// A window with a title bar holding three buttons.
pub(crate) fn browser(w: f64, h: f64) -> BezPath {
    let mut p = with_lines(RoundedRect::new(0.0, 0.0, w, h, w.min(h) * 0.04).to_path(0.1), w, h, &[[0.0, 0.16, 1.0, 0.16]]);
    let r = (w * 0.025).min(h * 0.04);
    for i in 0..3 {
        p.extend(dot(w * 0.06 + f64::from(i) * 3.2 * r, h * 0.08, r));
    }
    p
}

/// A phone: a rounded body with a speaker slot at the top and a button at the bottom.
pub(crate) fn mobile_device(w: f64, h: f64) -> BezPath {
    let mut p = with_lines(RoundedRect::new(0.0, 0.0, w, h, w.min(h) * 0.14).to_path(0.1), w, h, &[[0.4, 0.07, 0.6, 0.07]]);
    p.extend(dot(w * 0.5, h * 0.91, (w.min(h) * 0.04).min(h * 0.05)));
    p
}

/// The end of an activity: a ring around a circle.
pub(crate) fn final_node(w: f64, h: f64) -> BezPath {
    let mut p = circle(w, h);
    let mut inner = Ellipse::from_rect(Rect::new(w * 0.2, h * 0.2, w * 0.8, h * 0.8)).to_path(0.1);
    inner.close_path();
    p.extend(inner);
    p
}

/// Two pages, one behind the other up and to the right, filled as one; the front page's top and
/// right edges show across the one behind.
pub(crate) fn page_group(w: f64, h: f64) -> BezPath {
    let d = w.min(h) * 0.1;
    let mut p = BezPath::new();
    p.move_to((0.0, d));
    p.line_to((d, d));
    p.line_to((d, 0.0));
    p.line_to((w, 0.0));
    p.line_to((w, h - d));
    p.line_to((w - d, h - d));
    p.line_to((w - d, h));
    p.line_to((0.0, h));
    p.close_path();
    p.move_to((d, d));
    p.line_to((w - d, d));
    p.line_to((w - d, h - d));
    p
}

/// A banner with a notched end on a post standing on a short base, the text on the banner. Each
/// side's middle, where connectors attach, is on the outline: the banner's left edge and its
/// notch's point on the right, its top, and the foot of the post in the middle of the bottom.
pub(crate) fn milestone(w: f64, h: f64) -> BezPath {
    let at = |x: f64, y: f64| (x * w, y * h);
    let mut p = BezPath::new();
    p.move_to(at(0.0, 0.0));
    p.line_to(at(1.0, 0.0));
    p.line_to(at(0.86, 0.25));
    p.line_to(at(1.0, 0.5));
    p.line_to(at(1.0, 0.6));
    p.line_to(at(0.0, 0.6));
    p.close_path();
    p.move_to(at(0.5, 0.6));
    p.line_to(at(0.5, 1.0));
    p.move_to(at(0.35, 1.0));
    p.line_to(at(0.65, 1.0));
    p
}

/// The outline `d` (closed SVG path data in a box of 100 × 100) in a `w` × `h` box, with the closed
/// outlines `holes` cut out of it: what is behind shows through, so they are seen on every colour.
fn picture(w: f64, h: f64, d: &str, holes: &str) -> BezPath {
    let outline = BezPath::from_svg(d).unwrap_or_default();
    let mut p = outline.clone();
    for hole in BezPath::from_svg(holes).unwrap_or_default().elements().split_inclusive(|e| *e == figcraft_geom::kurbo::PathEl::ClosePath) {
        let hole = BezPath::from_vec(hole.to_vec());
        // Turning the other way round from the outline is what makes it a hole.
        p.extend(if hole.area() * outline.area() > 0.0 { hole.reverse_subpaths() } else { hole });
    }
    figcraft_geom::Affine::scale_non_uniform(w / 100.0, h / 100.0) * p
}

/// A circle about the middle of the box of 100, as path data.
fn disc(r: f64) -> String {
    let k = r * 0.552_284_75;
    let (a, b, c, d) = (50.0 - r, 50.0 - k, 50.0 + k, 50.0 + r);
    format!("M50 {a}C{c} {a} {d} {b} {d} 50C{d} {c} {c} {d} 50 {d}C{b} {d} {a} {c} {a} 50C{a} {b} {b} {a} 50 {a}Z")
}

/// A bulb over its screw thread.
pub(crate) fn lightbulb(w: f64, h: f64) -> BezPath {
    let bulb = "M34 72C34 60 2 58 2 34C2 14 24 0 50 0C76 0 98 14 98 34C98 58 66 60 66 72L66 90C66 96 60 100 50 100C40 100 34 96 34 90Z";
    picture(w, h, bulb, "M33 73L67 73L67 77L33 77ZM33 84L67 84L67 88L33 88Z")
}

pub(crate) fn heart(w: f64, h: f64) -> BezPath {
    picture(w, h, "M50 100C20 74 0 56 0 30C0 12 13 0 28 0C38 0 46 5 50 14C54 5 62 0 72 0C87 0 100 12 100 30C100 56 80 74 50 100Z", "")
}

/// A disc with a tick.
pub(crate) fn check(w: f64, h: f64) -> BezPath {
    picture(w, h, &disc(50.0), "M22 51L30 43L43 56L70 28L78 36L43 72Z")
}

/// A disc with two hands.
pub(crate) fn clock(w: f64, h: f64) -> BezPath {
    picture(w, h, &disc(50.0), "M46 16L54 16L54 46L74 46L74 54L46 54Z")
}

/// Rings about a middle.
pub(crate) fn target(w: f64, h: f64) -> BezPath {
    let mut p = picture(w, h, &disc(50.0), &disc(37.0));
    p.extend(picture(w, h, &disc(25.0), &disc(12.0)));
    p
}

/// A page of a wall calendar, its two rings over the top.
pub(crate) fn calendar(w: f64, h: f64) -> BezPath {
    let page = "M6 10L22 10L22 0L32 0L32 10L68 10L68 0L78 0L78 10L94 10C97 10 100 13 100 16L100 94C100 97 97 100 94 100L6 100C3 100 0 97 0 94L0 16C0 13 3 10 6 10Z";
    picture(w, h, page, "M8 28L92 28L92 34L8 34Z")
}

/// An envelope with its flap.
pub(crate) fn mail(w: f64, h: f64) -> BezPath {
    picture(
        w,
        h,
        "M5 8L95 8C98 8 100 10 100 13L100 87C100 90 98 92 95 92L5 92C2 92 0 90 0 87L0 13C0 10 2 8 5 8Z",
        "M8 18L50 50L92 18L92 26L50 58L8 26Z",
    )
}

/// A padlock with its keyhole.
pub(crate) fn lock(w: f64, h: f64) -> BezPath {
    let body = "M18 42L18 32C18 12 32 0 50 0C68 0 82 12 82 32L82 42L94 42C97 42 100 45 100 48L100 94C100 97 97 100 94 100L6 100C3 100 0 97 0 94L0 48C0 45 3 42 6 42Z";
    picture(w, h, body, "M32 42L32 32C32 21 40 14 50 14C60 14 68 21 68 32L68 42ZM42 62L58 62L55 82L45 82Z")
}

/// A cup with two handles on a foot.
pub(crate) fn trophy(w: f64, h: f64) -> BezPath {
    let cup = "M20 0L80 0L80 8L100 8C100 32 92 44 76 47C71 57 64 63 57 65L57 84L76 84L76 100L24 100L24 84L43 84L43 65C36 63 29 57 24 47C8 44 0 32 0 8L20 8Z";
    picture(w, h, cup, "M8 15L20 15C20 24 21 32 22 38C14 35 9 27 8 15ZM92 15L80 15C80 24 79 32 78 38C86 35 91 27 92 15Z")
}

/// A wheel with eight teeth about its hub.
pub(crate) fn gear(w: f64, h: f64) -> BezPath {
    let mut d = String::new();
    for i in 0..8_u8 {
        // A tooth: up its side, along its top, down, and to the next one's foot.
        for (turn, r) in [(-0.3, 37.0), (-0.2, 50.0), (0.2, 50.0), (0.3, 37.0)] {
            let a = (f64::from(i) + turn) * std::f64::consts::FRAC_PI_4;
            let (x, y) = (50.0 + r * a.sin(), 50.0 - r * a.cos());
            d.push_str(&format!("{}{x} {y}", if d.is_empty() { "M" } else { "L" }));
        }
    }
    picture(w, h, &format!("{d}Z"), &disc(16.0))
}

/// Four bars, each taller than the last.
pub(crate) fn growth(w: f64, h: f64) -> BezPath {
    picture(w, h, "M0 72L22 72L22 100L0 100ZM26 50L48 50L48 100L26 100ZM52 26L74 26L74 100L52 100ZM78 0L100 0L100 100L78 100Z", "")
}

/// A map's pin.
pub(crate) fn pin(w: f64, h: f64) -> BezPath {
    let hole = "M50 20C61 20 68 26 68 34C68 42 61 48 50 48C39 48 32 42 32 34C32 26 39 20 50 20Z";
    picture(w, h, "M50 100C28 70 2 56 2 34C2 14 22 0 50 0C78 0 98 14 98 34C98 56 72 70 50 100Z", hole)
}
