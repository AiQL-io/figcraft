//! A link on a board element: a web address, or another element or page of the same board, shown as
//! a circle on the element.
//!
//! It is one entry of the element's own [`Node::plugin_data`], so it goes wherever the element goes
//! (moved, copied, undone, saved, shared live), and an editor that knows nothing of it keeps it.
//! What is there may be anyone's (a file, a peer, a plugin): [`link_of`] reads only what may be
//! followed.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Node, NodeId};

/// The key of a link in [`Node::plugin_data`].
pub const ELEMENT_LINK_KEY: &str = "aiql.link";
/// The longest address a link has, in bytes.
pub const MAX_LINK_URL: usize = 2048;
/// How far outside its element a circle may sit, in page units.
pub const LINK_REACH: f64 = 48.0;

/// Where a link goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkTo {
    /// A web or mail address.
    Url(String),
    /// An element, or a page, of the same board. It may have been deleted since.
    Node(NodeId),
    /// An element of the board this one was copied from, which isn't here.
    Lost,
}

/// Where a circle sits on its element, in shares of its box (0 to 1 from the left and the top), and
/// how far from there in the element's own units. On a connector `u` is the share of its line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkAt {
    pub u: f64,
    pub v: f64,
    #[serde(default, skip_serializing_if = "crate::node::is_default")]
    pub dx: f64,
    #[serde(default, skip_serializing_if = "crate::node::is_default")]
    pub dy: f64,
}

impl LinkAt {
    /// The same within what a circle may have; `None` when a number isn't one.
    pub fn bounded(self) -> Option<Self> {
        let Self { u, v, dx, dy } = self;
        if ![u, v, dx, dy].iter().all(|n| n.is_finite()) {
            return None;
        }
        Some(Self { u: u.clamp(0.0, 1.0), v: v.clamp(0.0, 1.0), dx: dx.clamp(-LINK_REACH, LINK_REACH), dy: dy.clamp(-LINK_REACH, LINK_REACH) })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ElementLink {
    pub to: LinkTo,
    /// `None`: where the editor puts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<LinkAt>,
}

/// The link on `n`, when it has one that may be followed.
pub fn link_of(n: &Node) -> Option<ElementLink> {
    let kept = n.plugin_data.get(ELEMENT_LINK_KEY)?;
    // Longer than any link written here: not worth reading.
    if kept.len() > 2 * MAX_LINK_URL + 512 {
        return None;
    }
    let mut link: ElementLink = serde_json::from_str(kept).ok()?;
    if let LinkTo::Url(url) = &link.to
        && !followable(url)
    {
        return None;
    }
    link.at = link.at.and_then(LinkAt::bounded);
    Some(link)
}

/// Put `link` on `n`, or take its link off.
pub fn set_link(n: &mut Node, link: Option<&ElementLink>) {
    match link.and_then(|l| serde_json::to_string(l).ok()) {
        Some(l) => n.plugin_data.insert(ELEMENT_LINK_KEY.into(), l),
        None => n.plugin_data.remove(ELEMENT_LINK_KEY),
    };
}

/// Whether a link may go to `url`: a web address with a host, or a mail address, written so that
/// what is shown is what is opened (no spaces, control characters, or marks that turn or hide text).
pub fn followable(url: &str) -> bool {
    let hidden = |c: char| matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{00AD}');
    if url.len() > MAX_LINK_URL || url.chars().any(|c| c.is_whitespace() || c.is_control() || hidden(c) || "|<>\"`\\^".contains(c)) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once(':') else { return false };
    if scheme.eq_ignore_ascii_case("mailto") {
        return rest.split('?').next().is_some_and(|who| who.contains('@') && who.len() > 2);
    }
    (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")) && !link_host(url).is_empty()
}

/// The host a web address goes to (without a user name, which can look like one, and the port);
/// for a mail address, who it writes to.
pub fn link_host(url: &str) -> &str {
    let Some((scheme, rest)) = url.split_once(':') else { return "" };
    if scheme.eq_ignore_ascii_case("mailto") {
        return rest.split('?').next().unwrap_or("");
    }
    let Some(rest) = rest.strip_prefix("//") else { return "" };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    // An IPv6 address has colons of its own.
    if host.starts_with('[') { host } else { host.split(':').next().unwrap_or("") }
}

/// Copies of elements (`map`: each original → its copy; `originals`: the links the originals had):
/// a link between two of them joins the copies. From another board (`foreign`), one to an element
/// that wasn't copied has lost it, whatever has its id here.
pub fn relink(doc: &mut crate::Document, originals: &[(NodeId, ElementLink)], map: &BTreeMap<NodeId, NodeId>, foreign: bool) {
    for (copy, link) in originals {
        let LinkTo::Node(to) = &link.to else { continue };
        let to = match map.get(to) {
            Some(copied) => LinkTo::Node(*copied),
            None if foreign => LinkTo::Lost,
            None => continue,
        };
        if let Some(n) = doc.node_mut(*copy) {
            set_link(n, Some(&ElementLink { to, at: link.at }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_mail_addresses_are_followed() {
        for ok in
            ["https://example.com", "HTTP://example.com:8080/a?b=c#d", "https://пример.рф/", "https://[::1]:80/", "mailto:ann@example.com?subject=Hi"]
        {
            assert!(followable(ok), "{ok}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_LINK_URL));
        for bad in [
            "javascript:alert(1)",
            "java\tscript:alert(1)",
            " https://example.com",
            "data:text/html,x",
            "file:///etc/passwd",
            "vbscript:x",
            "example.com",
            "//example.com",
            "https:example.com",
            "https://",
            "https://user@",
            "https:///path",
            "https://a.com/\u{202E}moc.elgoog",
            "https://goo\u{200B}gle.com",
            "https://example.com/\\evil",
            "mailto:",
            "",
            &long,
        ] {
            assert!(!followable(bad), "{bad}");
        }
        assert_eq!(link_host("https://google.com@evil.example:443/x"), "evil.example");
        assert_eq!(link_host("mailto:ann@example.com?subject=x"), "ann@example.com");
    }

    #[test]
    fn what_a_file_says_is_checked_as_it_is_read() {
        let mut n = Node::new(NodeId(1), crate::NodeKind::Rectangle, "", 10.0, 10.0);
        let mut read = |s: &str| {
            n.plugin_data.insert(ELEMENT_LINK_KEY.into(), s.into());
            link_of(&n)
        };
        for junk in [
            "",
            "{}",
            "null",
            "[]",
            r#"{"to":{"url":"javascript:alert(1)"}}"#,
            r#"{"to":{"url":5}}"#,
            r#"{"to":{"node":-1}}"#,
            r#"{"to":"elsewhere"}"#,
        ] {
            assert_eq!(read(junk), None, "{junk}");
        }
        assert_eq!(
            read(r#"{"to":{"url":"https://a.b"},"at":{"u":7,"v":-3,"dx":1e300}}"#).unwrap().at,
            Some(LinkAt { u: 1.0, v: 0.0, dx: LINK_REACH, dy: 0.0 })
        );
        assert_eq!(read(r#"{"to":"lost"}"#).unwrap().to, LinkTo::Lost);
    }
}
