//! Diagrams on a board: what a [`crate::BoardItem::Diagram`] keeps. Pure data: the engine reads the
//! text and draws it as ordinary layers.

use serde::{Deserialize, Serialize};

/// The longest text a diagram keeps, in bytes.
pub const DIAGRAM_MAX_SOURCE: usize = 50_000;

/// A diagram: its text in Mermaid's syntax, and which chart colour its first colour is (the others
/// follow in order).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Diagram {
    pub source: String,
    #[serde(skip_serializing_if = "crate::node::is_default")]
    pub color: u8,
}

impl Diagram {
    /// The diagram with no more than it may hold.
    pub fn tidied(mut self) -> Self {
        let mut end = self.source.len().min(DIAGRAM_MAX_SOURCE);
        while !self.source.is_char_boundary(end) {
            end -= 1;
        }
        self.source.truncate(end);
        self
    }
}
