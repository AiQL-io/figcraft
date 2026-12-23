//! Board themes: colours, fonts and corners a whole board takes at once, so it reads as an
//! infographic. A theme is a mode of one variable collection with fixed ids, chosen on the pages:
//! layers with the board's own colours are bound to its variables and follow it, anything given
//! another colour, font or corner by hand is not bound and stays. A board nobody chose a theme on
//! has no such collection and is left exactly as it is.

use std::collections::{BTreeMap, BTreeSet};

use figcraft_color::{Color, Paint};
use figcraft_doc::{
    BOARD_COLORS, BOARD_PAGE, BoardItem, Collection, Document, FileKind, Mode, Node, NodeId, NodeKind, SECTION_COLORS, TABLE_GRID, TABLE_HEADER,
    Variable, VariableType, VariableValue,
};
use serde_json::{Value, json};

use crate::board::{AUTHOR_INK, INK, LINE, line_shade, require};
use crate::cmd::CommandSpec;
use crate::cmd::lists::paint_binding_key;
use crate::cmd::styles::{rebind_paint_alpha, unbind_slot};
use crate::params::req_string;
use crate::{Result, Session, bad, spec};

/// The collection's id. Fixed, as its modes' and variables' are: two people who choose a theme at
/// once make the same ones, and layers copied to another board find that board's own.
const COLLECTION: &str = "board-theme";
/// The mode with the board's own look, first so it is the collection's default.
const PLAIN: &str = "plain";
/// Text at least this big takes the theme's heading font.
const HEADING_SIZE: f64 = 24.0;
/// The contrast text keeps with what it stands on, and lines and outlines with the page (WCAG AA).
const TEXT_CONTRAST: f32 = 4.5;
const LINE_CONTRAST: f32 = 3.0;

/// A theme a board can take.
pub struct BoardTheme {
    pub id: &'static str,
    pub name: &'static str,
    /// The page's text and the page.
    text: Color,
    page: Color,
    /// Sections, tables and cards on the page.
    surface: Color,
    /// Its colours in the order of [`BOARD_COLORS`]; the last one, gray, is mixed from the page.
    colors: [Color; 7],
    pub heading_font: &'static str,
    pub body_font: &'static str,
    /// How round stickies are, and tables, cards and sections.
    corners: [f64; 2],
}

const fn hex(v: u32) -> Color {
    Color::from_rgb8_const((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const fn palette(v: [u32; 7]) -> [Color; 7] {
    [hex(v[0]), hex(v[1]), hex(v[2]), hex(v[3]), hex(v[4]), hex(v[5]), hex(v[6])]
}

/// The themes, the ones presentations and analyses come in.
pub static THEMES: &[BoardTheme] = &[
    BoardTheme {
        id: "harbor",
        name: "Harbor",
        text: hex(0x0B1F2A),
        page: hex(0xE4EEF2),
        surface: hex(0xFFFFFF),
        colors: palette([0x1B7FA6, 0x36B3A8, 0xF2C14E, 0xF78154, 0x5D576B, 0x8AA29E, 0x12384D]),
        heading_font: "Merriweather",
        body_font: "Open Sans",
        corners: [4.0, 6.0],
    },
    BoardTheme {
        id: "ember",
        name: "Ember",
        text: hex(0x1A1A1A),
        page: hex(0xFFFCF7),
        surface: hex(0xF6EDE3),
        colors: palette([0xD9480F, 0xF59F00, 0xA61E4D, 0x5C940D, 0x1971C2, 0x862E9C, 0x3D2B1F]),
        heading_font: "Montserrat",
        body_font: "Lato",
        corners: [0.0, 0.0],
    },
    BoardTheme {
        id: "meadow",
        name: "Meadow",
        text: hex(0x14281D),
        page: hex(0xEEF5EE),
        surface: hex(0xFFFFFF),
        colors: palette([0x4C9A2A, 0xA4C639, 0x2F6F4E, 0xE9B44C, 0x9B2915, 0x50A2A7, 0x2D4A37]),
        heading_font: "Merriweather",
        body_font: "Open Sans",
        corners: [14.0, 14.0],
    },
    BoardTheme {
        id: "nocturne",
        name: "Nocturne",
        text: hex(0xFFFFFF),
        page: hex(0x121826),
        surface: hex(0x1E2638),
        colors: palette([0x7C5CFF, 0x00C2A8, 0xFF6B9A, 0xFFC53D, 0x4DA3FF, 0xB2F35F, 0xFF9F5A]),
        heading_font: "Inter",
        body_font: "Inter",
        corners: [10.0, 12.0],
    },
    BoardTheme {
        id: "paper",
        name: "Paper",
        text: hex(0x262626),
        page: hex(0xFFFFFF),
        surface: hex(0xF2F2F2),
        colors: palette([0x4F81BD, 0xC0504D, 0x9BBB59, 0xF79646, 0x8064A2, 0x4BACC6, 0x2C4D75]),
        heading_font: "Playfair Display",
        body_font: "Lato",
        corners: [0.0, 2.0],
    },
    BoardTheme {
        id: "coralReef",
        name: "Coral Reef",
        text: hex(0x0F2A33),
        page: hex(0xFDF1EC),
        surface: hex(0xFFFFFF),
        colors: palette([0xFF6F59, 0x254441, 0x43AA8B, 0x3F88C5, 0xEF3054, 0xB2B09B, 0x0E4D64]),
        heading_font: "Poppins",
        body_font: "Nunito Sans",
        corners: [16.0, 16.0],
    },
    BoardTheme {
        id: "slate",
        name: "Slate",
        text: hex(0x111827),
        page: hex(0xF3F4F6),
        surface: hex(0xFFFFFF),
        colors: palette([0x6366F1, 0x0EA5E9, 0x10B981, 0xF59E0B, 0xEF4444, 0x8B5CF6, 0x374151]),
        heading_font: "Roboto",
        body_font: "Roboto",
        corners: [8.0, 8.0],
    },
];

/// `c` mixed towards `to` in small steps until `ok`.
fn until(c: Color, to: Color, ok: impl Fn(Color) -> bool) -> Color {
    (0..=20).map(|i| c.lerp(to, i as f32 / 20.0)).find(|c| ok(*c)).unwrap_or(to)
}

/// What the theme's variables hold.
impl BoardTheme {
    pub fn is_dark(&self) -> bool {
        self.page.is_dark()
    }
    pub fn page(&self) -> Color {
        self.page
    }
    pub fn surface(&self) -> Color {
        self.surface
    }
    pub fn text(&self) -> Color {
        self.text
    }
    /// Colour `i` and the text on it. A colour white nearly reads on is deepened until it does;
    /// lighter ones take dark text.
    fn pair(&self, i: usize) -> (Color, Color) {
        let c = self.colors.get(i).copied().unwrap_or_else(|| self.page.lerp(self.text, 0.14));
        if c.contrast(Color::WHITE) >= LINE_CONTRAST {
            return (until(c, Color::BLACK, |c| c.contrast(Color::WHITE) >= TEXT_CONTRAST), Color::WHITE);
        }
        let dark = if self.is_dark() { self.page } else { self.text };
        (c, until(dark, Color::BLACK, |ink| ink.contrast(c) >= TEXT_CONTRAST))
    }
    /// Board colour `i` (in the order of [`BOARD_COLORS`]) in this theme.
    pub fn color(&self, i: usize) -> Color {
        self.pair(i).0
    }
    /// The colour of text on [`Self::color`] `i`.
    pub fn ink(&self, i: usize) -> Color {
        self.pair(i).1
    }
    /// Colour `i` for a line on the page.
    fn line(&self, i: usize) -> Color {
        until(self.color(i), self.text, |c| c.contrast(self.page).min(c.contrast(self.surface)) >= LINE_CONTRAST)
    }
    /// Colour `i` for the marks of a chart: the theme's own ones as they are, its gray as strong as a line.
    fn mark(&self, i: usize) -> Color {
        if i < self.colors.len() { self.color(i) } else { self.line(i) }
    }
    fn weak(&self) -> Color {
        let ground = |c: Color| c.contrast(self.page).min(c.contrast(self.surface));
        until(self.text.lerp(self.page, 0.4), self.text, |c| ground(c) >= TEXT_CONTRAST)
    }
    fn section(&self, i: usize) -> Color {
        // Sections' presets are white, gray and tints named as the board colours are.
        let color = match SECTION_BOARD_COLOR.get(i) {
            Some(Some(c)) => self.color(*c),
            _ if i == 0 => return self.surface,
            _ => self.text,
        };
        self.tint(color)
    }

    /// The surface with a little of `color`, as much as text still reads on.
    fn tint(&self, color: Color) -> Color {
        until(self.surface.lerp(color, 0.2), self.surface, |c| c.contrast(self.text) >= TEXT_CONTRAST && c.contrast(self.weak()) >= LINE_CONTRAST)
    }
}

/// The board colour each section preset is a tint of: white and gray are none, then red, orange,
/// yellow, green, blue, violet.
const SECTION_BOARD_COLOR: [Option<usize>; 8] = [None, None, Some(2), Some(1), Some(0), Some(6), Some(5), Some(4)];

/// The paler tints the templates' sections have, and the board colour of the stickies in them.
const TEMPLATE_TINTS: [(Color, usize); 3] =
    [(Color::from_rgb8_const(0xEA, 0xF6, 0xE1), 6), (Color::from_rgb8_const(0xFC, 0xE8, 0xEF), 3), (Color::from_rgb8_const(0xE6, 0xF0, 0xFC), 5)];

/// The colours of charts with no theme, in the order series take them: ones that stand out on white and
/// from their neighbours for the colour blind too. Each with the board colour it goes by.
pub(crate) const CHART_COLORS: [(usize, Color); 8] = [
    (5, Color::from_rgb8_const(0x25, 0x7D, 0xE0)),
    (1, Color::from_rgb8_const(0xF4, 0x72, 0x30)),
    (6, Color::from_rgb8_const(0x00, 0xB8, 0x94)),
    (0, Color::from_rgb8_const(0xF2, 0xA6, 0x00)),
    (3, Color::from_rgb8_const(0xEE, 0x7F, 0xAC)),
    (4, Color::from_rgb8_const(0x6A, 0x4C, 0xE2)),
    (2, Color::from_rgb8_const(0xEC, 0x46, 0x47)),
    (7, Color::from_rgb8_const(0x8A, 0x8F, 0x98)),
];

/// The better of white and `dark` on `c`.
fn on(c: Color, dark: Color) -> Color {
    if c.contrast(Color::WHITE) >= c.contrast(dark) { Color::WHITE } else { dark }
}

/// What a variable holds: a colour, a corner radius or a font.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Slot {
    Page,
    Surface,
    Card,
    Header,
    Edge,
    /// Sections' borders, and text written on the board itself: made in colours of their own.
    Border,
    Plain,
    Text,
    Weak,
    Line,
    /// Mind maps' branches.
    Branch,
    /// Board colour `i`: as a fill, for a line, for text on it and quieter text on it.
    Note(usize),
    Shade(usize),
    On(usize),
    Soft(usize),
    Section(usize),
    /// Template tint `i`.
    Tint(usize),
    /// Chart colour `i`, and text on it.
    Chart(usize),
    OnChart(usize),
    NoteCorner,
    TableCorner,
    CardCorner,
    SectionCorner,
    Heading,
    Body,
}

impl Slot {
    fn all() -> impl Iterator<Item = Slot> {
        let one = [
            Self::Page,
            Self::Surface,
            Self::Card,
            Self::Header,
            Self::Edge,
            Self::Border,
            Self::Plain,
            Self::Text,
            Self::Weak,
            Self::Line,
            Self::Branch,
        ];
        let rest = [Self::NoteCorner, Self::TableCorner, Self::CardCorner, Self::SectionCorner, Self::Heading, Self::Body];
        let each = (0..BOARD_COLORS.len()).flat_map(|i| [Self::Note(i), Self::Shade(i), Self::On(i), Self::Soft(i)]);
        one.into_iter()
            .chain(each)
            .chain((1..SECTION_COLORS.len()).map(Self::Section))
            .chain((0..TEMPLATE_TINTS.len()).map(Self::Tint))
            .chain((0..CHART_COLORS.len()).flat_map(|i| [Self::Chart(i), Self::OnChart(i)]))
            .chain(rest)
    }

    /// The variable's name; its id is this under the collection's.
    fn name(self) -> String {
        let named = |group: &str, i: usize| format!("{group}/{}", i + 1);
        match self {
            Self::Page => "page".into(),
            Self::Surface => "surface".into(),
            Self::Card => "card".into(),
            Self::Header => "header".into(),
            Self::Edge => "edge".into(),
            Self::Border => "section border".into(),
            Self::Plain => "board text".into(),
            Self::Text => "text".into(),
            Self::Weak => "weak text".into(),
            Self::Line => "line".into(),
            Self::Branch => "branch".into(),
            Self::Note(i) => named("color", i),
            Self::Shade(i) => named("line", i),
            Self::On(i) => named("text on color", i),
            Self::Soft(i) => named("weak text on color", i),
            Self::Section(i) => named("section", i),
            Self::Tint(i) => named("template section", i),
            Self::Chart(i) => named("chart", i),
            Self::OnChart(i) => named("text on chart", i),
            Self::NoteCorner => "corner/sticky".into(),
            Self::TableCorner => "corner/table".into(),
            Self::CardCorner => "corner/card".into(),
            Self::SectionCorner => "corner/section".into(),
            Self::Heading => "font/heading".into(),
            Self::Body => "font/body".into(),
        }
    }

    fn id(self) -> String {
        format!("{COLLECTION}:{}", self.name().replace(' ', "-"))
    }

    /// The value with no theme: what boards are made with.
    fn plain(self) -> VariableValue {
        let tint = |i: usize| BOARD_COLORS.get(i).map_or(Color::WHITE, |c| c.1);
        let color = match self {
            Self::Page => BOARD_PAGE,
            Self::Surface | Self::Card => Color::WHITE,
            Self::Header => TABLE_HEADER,
            Self::Edge => TABLE_GRID,
            Self::Border => figcraft_doc::SECTION_BORDER.0,
            Self::Plain => Color::BLACK,
            Self::Text | Self::On(_) => INK,
            Self::Weak | Self::Soft(_) => AUTHOR_INK,
            Self::Line => LINE,
            Self::Branch => crate::board::BRANCH,
            Self::Note(i) => tint(i),
            Self::Shade(i) => line_shade(tint(i)),
            Self::Section(i) => SECTION_COLORS.get(i).map_or(Color::WHITE, |c| c.0),
            Self::Tint(i) => TEMPLATE_TINTS.get(i).map_or(Color::WHITE, |c| c.0),
            Self::Chart(i) => CHART_COLORS.get(i).map_or(INK, |c| c.1),
            Self::OnChart(i) => on(CHART_COLORS.get(i).map_or(INK, |c| c.1), INK),
            Self::NoteCorner | Self::SectionCorner => return VariableValue::Number(2.0),
            Self::TableCorner => return VariableValue::Number(4.0),
            Self::CardCorner => return VariableValue::Number(8.0),
            Self::Heading | Self::Body => return VariableValue::String(figcraft_doc::DEFAULT_FONT.into()),
        };
        VariableValue::Color(color)
    }

    fn themed(self, t: &BoardTheme) -> VariableValue {
        let [note, card] = t.corners;
        let color = match self {
            Self::Page => t.page,
            Self::Surface | Self::Card => t.surface,
            Self::Header => t.section(1),
            Self::Edge | Self::Border => t.surface.lerp(t.text, 0.22),
            Self::Text | Self::Plain => t.text,
            Self::Weak => t.weak(),
            Self::Line | Self::Branch => t.text.lerp(t.page, 0.25),
            Self::Note(i) => t.color(i),
            Self::Shade(i) => t.line(i),
            Self::On(i) => t.ink(i),
            Self::Soft(i) => until(t.ink(i).lerp(t.color(i), 0.25), t.ink(i), |c| c.contrast(t.color(i)) >= TEXT_CONTRAST),
            Self::Section(i) => t.section(i),
            Self::Tint(i) => TEMPLATE_TINTS.get(i).map_or(t.surface, |c| t.tint(t.color(c.1))),
            Self::Chart(i) => t.mark(i),
            Self::OnChart(i) => on(t.mark(i), if t.is_dark() { t.page } else { t.text }),
            Self::NoteCorner => return VariableValue::Number(note),
            Self::TableCorner | Self::CardCorner | Self::SectionCorner => return VariableValue::Number(card),
            Self::Heading => return VariableValue::String(t.heading_font.into()),
            Self::Body => return VariableValue::String(t.body_font.into()),
        };
        VariableValue::Color(color)
    }
}

fn theme_of(cmd: &str, name: &str) -> Result<Option<&'static BoardTheme>> {
    if ["none", PLAIN].iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return Ok(None);
    }
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    THEMES.iter().find(|t| plain(t.id) == plain(name)).map(Some).ok_or_else(|| {
        let known: Vec<&str> = THEMES.iter().map(|t| t.id).collect();
        bad(cmd, format!("unknown theme `{name}` (none|{})", known.join("|")))
    })
}

/// The theme board `doc` has on `page`, if any.
pub fn current(doc: &Document, page: NodeId) -> Option<&'static BoardTheme> {
    let mode = doc.node(page)?.var_modes.get(COLLECTION)?;
    THEMES.iter().find(|t| t.id == mode)
}

/// The board colours as the theme on the active page has them: what the swatches show.
pub fn swatches(s: &Session) -> [Color; 8] {
    let theme = s.page().ok().and_then(|p| current(s.doc().ok()?, p));
    let mut out = BOARD_COLORS.map(|c| c.1);
    if let Some(t) = theme {
        for (i, c) in out.iter_mut().enumerate() {
            *c = t.color(i);
        }
    }
    out
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "board.theme",
            "Board theme",
            "{name (none|harbor|ember|meadow|nocturne|paper|coralReef|slate)} → {theme (null for none)}  gives the whole board that theme's colours, fonts and corners; what was given a colour or font of its own by hand keeps it. The board colours (yellow, blue…) then name the theme's colours, in the same order",
            true,
            theme_cmd
        ),
        spec!(
            "board.themes",
            "List board themes",
            "{} → {theme (the board's now, or null), themes: [{id, name, dark, page, surface, text, colors (in the order of yellow, orange, red, pink, violet, blue, green, gray), headingFont, bodyFont}]}",
            false,
            |s, _| {
                let theme = s.page().ok().and_then(|p| current(s.doc().ok()?, p));
                let themes: Vec<Value> = THEMES
                    .iter()
                    .map(|t| {
                        let colors: Vec<String> = (0..BOARD_COLORS.len()).map(|i| t.color(i).to_css_hex()).collect();
                        json!({
                            "id": t.id, "name": t.name, "dark": t.is_dark(), "page": t.page.to_css_hex(), "surface": t.surface.to_css_hex(),
                            "text": t.text.to_css_hex(), "colors": colors, "headingFont": t.heading_font, "bodyFont": t.body_font,
                        })
                    })
                    .collect();
                Ok(json!({"theme": theme.map(|t| t.id), "themes": themes}))
            }
        ),
    ]
}

fn theme_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.theme";
    require(s, cmd)?;
    let theme = theme_of(cmd, &req_string(cmd, p, "name")?)?;
    let mode = theme.map_or(PLAIN, |t| t.id);
    if theme.is_none() && s.doc()?.variables.collection_by_id(COLLECTION).is_none() {
        // Already the board's own look: nothing to add to the file.
        return Ok(json!({"theme": null}));
    }
    let doc = s.doc_mut()?;
    add_variables(doc);
    for page in doc.pages.clone() {
        let n = doc.get_mut(page)?;
        n.var_modes.insert(COLLECTION.into(), mode.into());
        // The page is what a theme's text is made to read on, so it takes the theme's colour even
        // where it had one of its own.
        n.bound.insert("background".into(), Slot::Page.id());
    }
    let all: BTreeSet<NodeId> = doc.nodes().map(|n| n.id).collect();
    bind_layers(doc, &all, |_| true);
    // Charts and diagrams are laid out in the theme's fonts.
    let charts = crate::board_chart::all(doc);
    doc.mark_dirty(charts);
    Ok(json!({"theme": theme.map(|t| t.id)}))
}

/// The variables a file with a theme lacks, made by a version that had fewer.
pub(crate) fn complete(doc: &mut Document) {
    if doc.variables.collection_by_id(COLLECTION).is_some() && Slot::all().any(|s| doc.variables.variables.iter().all(|v| v.id != s.id())) {
        add_variables(doc);
    }
}

/// How a page looks, for what is made in the theme's look from the start.
pub(crate) struct Look {
    theme: Option<&'static BoardTheme>,
    /// Whether the board has the theme's variables to follow.
    bound: bool,
}

impl Look {
    pub(crate) fn of(doc: &Document, page: NodeId) -> Self {
        Self { theme: current(doc, page), bound: doc.variables.collection_by_id(COLLECTION).is_some() }
    }
    pub(crate) fn value(&self, slot: Slot) -> VariableValue {
        self.theme.map_or_else(|| slot.plain(), |t| slot.themed(t))
    }
    pub(crate) fn color(&self, slot: Slot) -> Color {
        if let VariableValue::Color(c) = self.value(slot) { c } else { Color::BLACK }
    }
    /// The variable what is made in `slot`'s look is bound to.
    pub(crate) fn binding(&self, slot: Slot) -> Option<String> {
        self.bound.then(|| slot.id())
    }
}

/// The collection, its modes and its variables, each added where the file has none (an older
/// version's file can have fewer).
fn add_variables(doc: &mut Document) {
    let modes = || std::iter::once((PLAIN, "None")).chain(THEMES.iter().map(|t| (t.id, t.name)));
    let vars = &mut doc.variables;
    if vars.collection_by_id(COLLECTION).is_none() {
        vars.collections.push(Collection { id: COLLECTION.into(), name: "Board theme".into(), modes: Vec::new(), extends: None });
    }
    if let Some(c) = vars.collections.iter_mut().find(|c| c.id == COLLECTION) {
        for (id, name) in modes() {
            if c.mode_by_id(id).is_none() {
                c.modes.push(Mode { id: id.into(), name: name.into() });
            }
        }
    }
    for slot in Slot::all() {
        let id = slot.id();
        let i = vars.variables.iter().position(|v| v.id == id).unwrap_or_else(|| {
            let kind = slot.plain().type_of().unwrap_or(VariableType::Color);
            vars.variables.push(Variable {
                id,
                name: slot.name(),
                collection: COLLECTION.into(),
                kind,
                values: BTreeMap::new(),
                description: String::new(),
                scopes: None,
                hidden_from_publishing: true,
                extends: None,
                overrides: BTreeSet::new(),
                code_syntax: BTreeMap::new(),
            });
            vars.variables.len() - 1
        });
        if let Some(v) = vars.variables.get_mut(i) {
            v.values.entry(PLAIN.into()).or_insert_with(|| slot.plain());
            for t in THEMES {
                v.values.entry(t.id.into()).or_insert_with(|| slot.themed(t));
            }
        }
    }
}

/// The normalize pass, before bindings are applied: on a board with themes, what was just made
/// takes the theme and what was just coloured by hand leaves it. `touched` are the layers edited.
pub(crate) fn settle(doc: &mut Document, before: &Document, touched: &BTreeSet<NodeId>) {
    if doc.kind != FileKind::Board || doc.variables.collection_by_id(COLLECTION).is_none() {
        return;
    }
    for &page in touched {
        // A page added to a board has the theme of the others.
        if before.contains(page) || !doc.node(page).is_some_and(|n| n.is_page() && !n.var_modes.contains_key(COLLECTION)) {
            continue;
        }
        let mode = doc.pages.iter().find_map(|p| doc.node(*p)?.var_modes.get(COLLECTION).cloned());
        if let Some(mode) = mode
            && let Some(n) = doc.node_mut(page)
        {
            n.var_modes.insert(COLLECTION.into(), mode);
            n.bound.insert("background".into(), Slot::Page.id());
        }
    }
    bind_layers(doc, touched, |id| !before.contains(id));
}

type Rgba = [u8; 4];
/// The colours each theme variable has, by the variable's id.
type Known = BTreeMap<String, BTreeSet<Rgba>>;

fn rgba(c: Color) -> Rgba {
    c.with_alpha(1.0).to_rgba8()
}

/// The colours each theme variable has, over all themes: a layer showing one of them follows it
/// (also one an edit from a live session brought, made under another theme).
fn known_colors(doc: &Document) -> Known {
    let of = |v: &Variable| v.values.values().filter_map(|v| if let VariableValue::Color(c) = v { Some(rgba(*c)) } else { None }).collect();
    doc.variables.variables.iter().filter(|v| v.collection == COLLECTION).map(|v| (v.id.clone(), of(v))).collect()
}

/// Bind the layers `ids` and what is in the board objects among them to the theme's variables:
/// colours that are the board's own follow the theme, others leave it. Fonts and corners join only
/// where `fresh` (they are not told apart from ones chosen by hand later).
fn bind_layers(doc: &mut Document, ids: &BTreeSet<NodeId>, fresh: impl Fn(NodeId) -> bool) {
    let known = known_colors(doc);
    let theme = doc.pages.iter().find_map(|p| current(doc, *p));
    let mut layers = BTreeSet::new();
    for &id in ids {
        let Some(n) = doc.node(id) else { continue };
        layers.insert(id);
        // Text follows what it stands on: all of an object is looked at when any of it changed.
        let object = std::iter::once(id).chain(doc.ancestors(id)).find(|i| doc.node(*i).is_some_and(|n| n.board.is_some()));
        if let Some(object) = object.filter(|_| !n.is_page()) {
            layers.extend(doc.subtree(object));
        }
    }
    let (texts, others): (Vec<NodeId>, Vec<NodeId>) =
        layers.into_iter().partition(|i| doc.node(*i).is_some_and(|n| matches!(n.kind, NodeKind::Text(_))));
    for id in others {
        if doc.node(id).is_some_and(Node::is_page) {
            unbind_page(doc, id, &known);
            continue;
        }
        let Some(place) = place_of(doc, id) else { continue };
        bind_paint(doc, id, true, place, theme, &known);
        bind_paint(doc, id, false, place, theme, &known);
        if fresh(id) {
            bind_corner(doc, id);
        }
    }
    for id in texts {
        if place_of(doc, id).is_none() {
            continue;
        }
        bind_text(doc, id, &known);
        bind_font(doc, id, fresh(id));
    }
}

/// What kind of board layer one is, for the colours it is made with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Note,
    Line,
    Ink,
    Table,
    Card,
    Section,
    Text,
}

/// Where layer `id` belongs: `None` for layers themes leave alone (stamps, stickers, tape, code
/// and anything drawn as in a design file).
fn place_of(doc: &Document, id: NodeId) -> Option<Place> {
    let n = doc.node(id)?;
    let owner = std::iter::once(id).chain(doc.ancestors(id)).find_map(|i| doc.node(i)?.board.as_ref());
    match owner {
        Some(BoardItem::Sticky { .. } | BoardItem::Shape { .. }) => Some(Place::Note),
        Some(BoardItem::Connector(_)) => Some(Place::Line),
        Some(BoardItem::Ink) => Some(Place::Ink),
        Some(BoardItem::Table) => Some(Place::Table),
        Some(BoardItem::Link { .. } | BoardItem::Label { .. }) => Some(Place::Card),
        Some(BoardItem::MindNode { .. }) => Some(Place::Text),
        // Its drawing is made in the theme's look.
        Some(BoardItem::Chart(_) | BoardItem::Diagram(_) | BoardItem::Map(_)) => n.board.is_some().then_some(Place::Card),
        Some(_) => None,
        None => {
            let open = |i: &NodeId| doc.node(*i).is_some_and(|n| n.is_page() || matches!(n.kind, NodeKind::Section { .. }));
            match n.kind {
                _ if !doc.ancestors(id).iter().all(open) => None,
                NodeKind::Section { .. } => Some(Place::Section),
                NodeKind::Text(_) => Some(Place::Text),
                _ => None,
            }
        }
    }
}

fn board_color_at(c: Rgba, shade: bool) -> Option<usize> {
    BOARD_COLORS.iter().position(|(_, b)| rgba(if shade { line_shade(*b) } else { *b }) == c)
}

fn fill_slot(place: Place, c: Rgba) -> Option<Slot> {
    let is = |b: Color| rgba(b) == c;
    match place {
        Place::Note => board_color_at(c, false).map(Slot::Note),
        Place::Table if is(Color::WHITE) => Some(Slot::Card),
        Place::Table if is(TABLE_HEADER) => Some(Slot::Header),
        Place::Table if is(TABLE_GRID) => Some(Slot::Edge),
        Place::Table => board_color_at(c, false).map(Slot::Note),
        Place::Card if is(Color::WHITE) => Some(Slot::Card),
        Place::Section => SECTION_COLORS
            .iter()
            .position(|(b, _)| is(*b))
            .map(|i| if i == 0 { Slot::Surface } else { Slot::Section(i) })
            .or_else(|| TEMPLATE_TINTS.iter().position(|(b, _)| is(*b)).map(Slot::Tint)),
        _ => None,
    }
}

fn stroke_slot(place: Place, c: Rgba) -> Option<Slot> {
    let is = |b: Color| rgba(b) == c;
    match place {
        Place::Line if is(LINE) => Some(Slot::Line),
        Place::Line if is(crate::board::BRANCH) => Some(Slot::Branch),
        Place::Ink if is(INK) => Some(Slot::Text),
        Place::Note | Place::Line | Place::Ink => board_color_at(c, true).map(Slot::Shade),
        Place::Table | Place::Card if is(TABLE_GRID) => Some(Slot::Edge),
        Place::Section if is(figcraft_doc::SECTION_BORDER.0) => Some(Slot::Border),
        _ => None,
    }
}

/// The only paint of a layer's fills or strokes, when it is one plain colour.
fn only_color(paints: &[Paint]) -> Option<Rgba> {
    match paints {
        [p] => p.solid_color().map(rgba),
        _ => None,
    }
}

/// The theme variable a layer's first fill or stroke is bound to.
fn bound_to<'n>(n: &'n Node, fills: bool, known: &Known) -> Option<&'n str> {
    let var = n.bound.get(paint_binding_key(n, fills, 0)?)?;
    known.contains_key(var).then_some(var.as_str())
}

/// Bind (or with `None` unbind) a layer's first fill or stroke.
fn set_slot(doc: &mut Document, id: NodeId, fills: bool, slot: Option<Slot>) {
    let Some(n) = doc.node_mut(id) else { return };
    let field = if fills { "fills/0/color" } else { "strokes/0/color" };
    let had = unbind_slot(n, fills, 0);
    if let Some(slot) = slot {
        if !had {
            rebind_paint_alpha(&mut n.fills, &mut n.strokes, field, true);
        }
        n.bound.insert(field.into(), slot.id());
    } else if had {
        rebind_paint_alpha(&mut n.fills, &mut n.strokes, field, false);
    }
}

/// The board colour theme `t` shows as `c`: something made in the colour of another (the next
/// sticky, a connected shape) takes the colour it shows, as a fill or a line.
fn themed_slot(t: Option<&BoardTheme>, place: Place, fills: bool, c: Rgba) -> Option<Slot> {
    let t = t?;
    let i = (0..BOARD_COLORS.len()).find(|i| rgba(t.color(*i)) == c || (!fills && rgba(t.line(*i)) == c))?;
    match place {
        Place::Note | Place::Table if fills => Some(Slot::Note(i)),
        Place::Note | Place::Line | Place::Ink if !fills => Some(Slot::Shade(i)),
        _ => None,
    }
}

fn bind_paint(doc: &mut Document, id: NodeId, fills: bool, place: Place, theme: Option<&BoardTheme>, known: &Known) {
    let Some(n) = doc.node(id) else { return };
    let paints = if fills { &n.fills } else { &n.strokes };
    let (var, color) = (bound_to(n, fills, known), only_color(paints));
    // Bound to something else: somebody's own variable stays.
    if var.is_none() && paint_binding_key(n, fills, 0).is_some() {
        return;
    }
    let slot = color.and_then(|c| if fills { fill_slot(place, c) } else { stroke_slot(place, c) });
    let follows = var.zip(color).is_some_and(|(v, c)| known.get(v).is_some_and(|k| k.contains(&c)));
    if slot.is_none() && follows {
        return;
    }
    let slot = slot.or_else(|| themed_slot(theme, place, fills, color?));
    if var != slot.map(Slot::id).as_deref() {
        set_slot(doc, id, fills, slot);
    }
}

/// A page given a colour of its own keeps it.
fn unbind_page(doc: &mut Document, id: NodeId, known: &Known) {
    let Some(n) = doc.node(id) else { return };
    let NodeKind::Page { background, .. } = &n.kind else { return };
    let var = n.bound.get("background").and_then(|v| known.get(v));
    if var.is_some_and(|k| !k.contains(&rgba(*background)))
        && let Some(n) = doc.node_mut(id)
    {
        n.bound.remove("background");
    }
}

/// The colour text `id` has where it stands: `None` on a colour given by hand.
fn ink_slot(doc: &Document, id: NodeId, weak: bool) -> Option<Slot> {
    let filled = |i: NodeId| doc.node(i).filter(|n| !n.fills.is_empty());
    let mut ground = None;
    for a in doc.ancestors(id) {
        let Some(n) = doc.node(a) else { break };
        // A shape's colour is its outline's, beside its text.
        let shape = matches!(n.board, Some(BoardItem::Shape { .. }));
        ground = if shape { n.children.first().copied().and_then(filled) } else { filled(a) };
        if ground.is_some() || n.is_page() || matches!(n.kind, NodeKind::Section { .. }) || shape {
            break;
        }
    }
    let plain = if weak { Slot::Weak } else { Slot::Text };
    let Some(ground) = ground else { return Some(plain) };
    let var = ground.bound.get(paint_binding_key(ground, true, 0)?)?;
    let note = (0..BOARD_COLORS.len()).find(|i| Slot::Note(*i).id() == *var);
    Some(match note {
        Some(i) if weak => Slot::Soft(i),
        Some(i) => Slot::On(i),
        None => plain,
    })
}

fn bind_text(doc: &mut Document, id: NodeId, known: &Known) {
    let Some(n) = doc.node(id) else { return };
    let Some(color) = only_color(&n.fills) else { return };
    let var = bound_to(n, true, known);
    if var.is_none() && paint_binding_key(n, true, 0).is_some() {
        return;
    }
    // A mind map node's or a text's own board colour, as `board.setColor` gives it.
    if let Some(i) = board_color_at(color, true) {
        return set_slot(doc, id, true, Some(Slot::Shade(i)));
    }
    let is = |v: &str, slots: &dyn Fn(usize) -> Slot| (0..BOARD_COLORS.len()).any(|i| slots(i).id() == v);
    let weak = match var {
        None if color == rgba(Color::BLACK) && doc.node(id).is_some_and(|n| n.board.is_none()) && place_of(doc, id) == Some(Place::Text) => {
            return set_slot(doc, id, true, Some(Slot::Plain));
        }
        None if color == rgba(INK) => false,
        None if color == rgba(AUTHOR_INK) => true,
        None => return,
        Some(v) if !known.get(v).is_some_and(|k| k.contains(&color)) => return set_slot(doc, id, true, None),
        Some(v) if v == Slot::Text.id() || is(v, &Slot::On) => false,
        Some(v) if v == Slot::Weak.id() || is(v, &Slot::Soft) => true,
        Some(_) => return,
    };
    let slot = ink_slot(doc, id, weak);
    if var.map(str::to_string) == slot.map(Slot::id) {
        return;
    }
    set_slot(doc, id, true, slot);
    if slot.is_none()
        && let Some(n) = doc.node_mut(id)
    {
        // On a colour of its own a note reads as it does with no theme.
        n.fills = vec![Paint::solid(if weak { AUTHOR_INK } else { INK })];
    }
}

fn bind_font(doc: &mut Document, id: NodeId, fresh: bool) {
    let Some(NodeKind::Text(t)) = doc.node(id).map(|n| &n.kind) else { return };
    let slot = if t.style.font_size >= HEADING_SIZE { Slot::Heading } else { Slot::Body };
    let now = doc.node(id).and_then(|n| n.bound.get("fontFamily"));
    let ours = now.is_some_and(|v| *v == Slot::Heading.id() || *v == Slot::Body.id());
    let own = |f: &str| f == figcraft_doc::DEFAULT_FONT;
    let default = own(&t.style.font_family) && t.runs.iter().all(|r| own(&r.style.font_family));
    let join = now.is_none() && fresh && default;
    let moves = ours && now != Some(&slot.id());
    if (moves || join)
        && let Some(n) = doc.node_mut(id)
    {
        n.bound.insert("fontFamily".into(), slot.id());
    }
}

fn bind_corner(doc: &mut Document, id: NodeId) {
    let Some(n) = doc.node(id) else { return };
    let slot = match &n.board {
        Some(BoardItem::Sticky { .. }) => Slot::NoteCorner,
        Some(BoardItem::Table) => Slot::TableCorner,
        Some(BoardItem::Link { .. } | BoardItem::Chart(_) | BoardItem::Diagram(_) | BoardItem::Map(_)) => Slot::CardCorner,
        None if matches!(n.kind, NodeKind::Section { .. }) => Slot::SectionCorner,
        _ => return,
    };
    let own = matches!(slot.plain(), VariableValue::Number(r) if n.corners.radii == [r; 4]);
    let bound = n.bound.keys().any(|k| k.ends_with("Radius"));
    if own
        && !bound
        && let Some(n) = doc.node_mut(id)
    {
        n.bound.insert("cornerRadius".into(), slot.id());
    }
}
