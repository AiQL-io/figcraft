//! `#join=`, `?control`, `?save=managed` and `?files=host` in the page's URL, and the server the page names for
//! itself.

use crate::query::{confirms_saves, control, host_files, join_link, offers, page_server};

#[test]
fn join_takes_the_rest_of_the_fragment() {
    let link = "figcraft://join?host=192.168.1.20:47900&file=abc&token=AbCdEfGhIjKlMnOpQrStUv";
    assert_eq!(join_link(&format!("#join={link}")), Some(link), "a pasted link keeps its own &s");
    assert_eq!(join_link(&format!("#x=1&join={link}")), Some(link), "after other entries");
    assert_eq!(join_link("#join=figcraft%3A%2F%2Fjoin%3Fhost%3Dh"), Some("figcraft%3A%2F%2Fjoin%3Fhost%3Dh"), "escaped, decoded later");
    assert_eq!(join_link("join=K7M-2QX-9TD"), Some("K7M-2QX-9TD"), "a join code, no leading #");
}

#[test]
fn no_join_without_the_entry() {
    assert_eq!(join_link(""), None);
    assert_eq!(join_link("#"), None);
    assert_eq!(join_link("#join="), None);
    assert_eq!(join_link("#rejoin=x"), None, "only the whole entry name");
    assert_eq!(join_link("#xjoin=x&a=1"), None);
    assert_eq!(join_link("?join=x"), None, "the query isn't read: it goes to the web host");
}

#[test]
fn an_overlong_link_is_ignored() {
    let long = format!("#join=figcraft://join?host=h&file=f&token={}", "a".repeat(7000));
    assert_eq!(join_link(&long), None);
    assert_eq!(join_link(&format!("#join={}", "é".repeat(4000))), None, "length counts bytes");
}

#[test]
fn control_is_opt_in() {
    assert!(control("?control", false));
    assert!(control("?webgl&control=1", false), "after other entries, with a value");
    assert!(control("control", false), "no leading ?");
    assert!(!control("", false));
    assert!(!control("?", false));
    assert!(!control("?webgl", false));
    assert!(!control("?nocontrol&controls", false), "only the whole entry name");
    assert!(control("", true), "the canvas asks for it: no query entry needed");
    assert!(control("?webgl", true));
}

#[test]
fn a_page_names_its_own_server_without_a_key() {
    assert_eq!(page_server(" wss://figcraft.example/ ").as_deref(), Some("wss://figcraft.example/"));
    assert_eq!(page_server("ws://127.0.0.1:47900/").as_deref(), Some("ws://127.0.0.1:47900/"));
    for bad in
        ["", "https://figcraft.example/", "wss://figcraft.example/?key=secret", "wss://a b/", "wss://x/#y", &format!("wss://{}/", "a".repeat(600))]
    {
        assert_eq!(page_server(bad), None, "{bad:?} is ignored");
    }
}

#[test]
fn a_page_ignores_invalid_server_endpoints() {
    for bad in [
        "ws://",
        "wss://",
        "wss:///figcraft/",
        "wss://:443/",
        "wss://figcraft.example:0/",
        "wss://figcraft.example:65536/",
        "wss://figcraft.example:port/",
        "wss://[::1/",
        "wss://figcraft.example/a@b/",
    ] {
        assert_eq!(page_server(bad), None, "{bad:?} must not replace the default server");
    }
}

#[test]
fn a_page_preserves_valid_server_endpoint_spelling() {
    for server in ["ws://localhost:47900/", "wss://figcraft.example/figcraft/", "wss://[::1]:47900/figcraft/"] {
        assert_eq!(page_server(server).as_deref(), Some(server), "{server}");
    }
}

#[test]
fn a_page_rejects_server_delimiters_that_endpoint_parsing_would_strip() {
    for suffix in ["'", "\"", "<", ">", "\"'>"] {
        let server = format!("wss://figcraft.example/{suffix}");
        assert!(figcraft_collab_net::Endpoint::parse(&server).is_ok(), "the parser cleans {server:?}");
        assert_eq!(page_server(&server), None, "{server:?} must not replace the default server");
    }
}

#[test]
fn confirmed_saves_are_opt_in() {
    assert!(confirms_saves("?host=parent&save=managed", None));
    assert!(confirms_saves("save=managed", None), "no leading ?");
    assert!(confirms_saves("", Some("managed")), "a page host's canvas attribute");
    for search in ["", "?host=parent", "?save", "?save=", "?save=auto", "?save=managedx", "?xsave=managed", "?save=Managed"] {
        assert!(!confirms_saves(search, None), "{search:?}");
    }
    assert!(!confirms_saves("?host=parent", Some("auto")));
}

#[test]
fn a_host_names_what_it_offers() {
    use figcraft_ui_egui::HostOffer::{Chart, StreetMap};
    assert_eq!(offers("?host=parent&offers=streetMap,chart", None), [Chart, StreetMap]);
    assert_eq!(offers("offers=chart%2CstreetMap&control", None), [Chart, StreetMap], "escaped");
    assert_eq!(offers("", Some("streetMap")), [StreetMap], "a page host's canvas attribute");
    for search in ["", "?host=parent", "?offers", "?offers=", "?offers=charts,StreetMap", "?xoffers=chart"] {
        assert_eq!(offers(search, None), [], "{search:?}");
    }
}

#[test]
fn a_page_keeps_the_files_only_when_it_says_so() {
    assert!(host_files("?host=parent&control&files=host"));
    for search in ["", "?host=parent", "?files", "?files=", "?files=hosted", "?xfiles=host"] {
        assert!(!host_files(search), "{search:?}");
    }
}
