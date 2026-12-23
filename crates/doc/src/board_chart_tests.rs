//! What a chart's cells mean: which texts are numbers, and that a table is kept in bounds.

use crate::{CHART_MAX_COLUMNS, CHART_MAX_ROWS, Chart, figure};

#[test]
fn numbers_are_read_as_people_write_them() {
    let value = |s: &str| figure(s).map(|f| f.value);
    for (s, v) in [
        ("12", 12.0),
        (" 1,204.5 ", 1204.5),
        ("1 204", 1204.0),
        ("$4.2M", 4_200_000.0),
        ("€ 3k", 3000.0),
        ("-3 %", -3.0),
        ("\u{2212}7", -7.0),
        ("(12)", -12.0),
        ("+5%", 5.0),
        (".5", 0.5),
        ("4 months", 4.0),
        ("US$ 10", 10.0),
    ] {
        assert_eq!(value(s), Some(v), "{s}");
    }
    for s in ["", "n/a", "Q1", "Q1 2026", "12 May 2026", "January 5", "-", "$"] {
        assert_eq!(value(s), None, "{s}");
    }
    let f = figure("$1,200.50 net").unwrap();
    assert_eq!((f.before.as_str(), f.after.as_str(), f.decimals), ("$", " net", 2));
}

#[test]
fn a_table_is_kept_in_bounds_and_even() {
    let rows = |r: usize, c: usize| Chart { cells: vec![vec!["1".to_string(); c]; r], ..Chart::default() }.tidied();
    let big = rows(5000, 40);
    assert_eq!((big.rows(), big.series()), (CHART_MAX_ROWS, CHART_MAX_COLUMNS - 1));
    let none = Chart::default().tidied();
    assert_eq!((none.rows(), none.series(), none.value(0, 0)), (1, 1, None));
    let ragged = Chart { cells: vec![vec!["a".into()], vec!["b".into(), "1".into(), " ".into()], vec![]], ..Chart::default() }.tidied();
    assert_eq!(ragged.cells, [["a", ""], ["b", "1"]]);
    // Nothing more to do the second time, and what a file holds reads back.
    assert_eq!(ragged.clone().tidied(), ragged);
    assert_eq!(serde_json::from_value::<Chart>(serde_json::to_value(&ragged).unwrap()).unwrap(), ragged);
}
