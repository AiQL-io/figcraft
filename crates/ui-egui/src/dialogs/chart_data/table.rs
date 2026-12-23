//! What can be done to a chart's table in its window, apart from how it is drawn: cells typed,
//! pasted and cleared, rows and columns put in, taken out, moved, sorted and swapped, and the cell
//! and range that are selected. The first row names the columns, the first column the rows.

use figcraft_doc::{CHART_MAX_COLUMNS, CHART_MAX_ROWS, figure};

/// A cell: its row and column.
pub type At = (usize, usize);

/// A table being edited and what of it is selected.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub cells: Vec<Vec<String>>,
    /// The cell the keyboard is in, and the other end of the selected range.
    pub cursor: At,
    pub anchor: At,
}

/// Something to do with the selected rows or columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    RowAbove,
    RowBelow,
    ColumnBefore,
    ColumnAfter,
    RemoveRows,
    RemoveColumns,
    MoveUp,
    MoveDown,
    /// Sort the rows by the cursor's column.
    Ascending,
    Descending,
    /// Rows become columns.
    Swap,
    Clear,
}

impl Table {
    pub fn new(cells: &[Vec<String>]) -> Self {
        let mut t = Self { cells: cells.to_vec(), cursor: (1, 1), anchor: (1, 1) };
        t.square();
        t
    }

    pub fn rows(&self) -> usize {
        self.cells.len()
    }

    pub fn columns(&self) -> usize {
        self.cells.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// The rows and columns shown: a free one after the last, while it may still grow.
    pub fn shown(&self) -> (usize, usize) {
        ((self.rows() + 1).min(CHART_MAX_ROWS + 1), (self.columns() + 1).min(CHART_MAX_COLUMNS))
    }

    pub fn cell(&self, (row, col): At) -> &str {
        self.cells.get(row).and_then(|r| r.get(col)).map_or("", String::as_str)
    }

    /// Text `t` in cell `at`, the table growing to hold it. False past what a chart holds.
    pub fn set(&mut self, (row, col): At, t: String) -> bool {
        if row > CHART_MAX_ROWS || col >= CHART_MAX_COLUMNS {
            return false;
        }
        if t.is_empty() && self.cell((row, col)).is_empty() {
            return true;
        }
        if self.cells.len() <= row {
            self.cells.resize_with(row + 1, Vec::new);
        }
        let columns = self.columns().max(col + 1);
        self.cells.iter_mut().for_each(|r| r.resize_with(columns, String::new));
        if let Some(c) = self.cells.get_mut(row).and_then(|r| r.get_mut(col)) {
            *c = t;
        }
        true
    }

    /// Every row as long as the longest.
    fn square(&mut self) {
        let columns = self.columns();
        self.cells.iter_mut().for_each(|r| r.resize_with(columns, String::new));
    }

    /// The selected range: its first and last cell.
    pub fn range(&self) -> (At, At) {
        let ((a, b), (c, d)) = (self.cursor, self.anchor);
        ((a.min(c), b.min(d)), (a.max(c), b.max(d)))
    }

    pub fn is_selected(&self, (row, col): At) -> bool {
        let (from, to) = self.range();
        (from.0..=to.0).contains(&row) && (from.1..=to.1).contains(&col)
    }

    fn one(&self) -> bool {
        self.cursor == self.anchor
    }

    /// The keyboard goes to `at` (`extend`: the range reaches from where it was started).
    pub fn go(&mut self, at: At, extend: bool) {
        let (rows, columns) = self.shown();
        self.cursor = (at.0.min(rows.saturating_sub(1)), at.1.min(columns.saturating_sub(1)));
        if !extend {
            self.anchor = self.cursor;
        }
    }

    /// The cell `by` rows and columns from the cursor (`far`: at the table's edge that way).
    pub fn step(&mut self, by: (isize, isize), far: bool, extend: bool) {
        let go = |v: usize, by: isize, last: usize| match (by, far) {
            (0, _) => v,
            (b, true) if b > 0 => last,
            (_, true) => 0,
            _ => v.saturating_add_signed(by),
        };
        let at = (go(self.cursor.0, by.0, self.rows().saturating_sub(1)), go(self.cursor.1, by.1, self.columns().saturating_sub(1)));
        self.go(at, extend);
    }

    /// The next cell to fill in, right then down (`back`: the one before).
    pub fn next(&mut self, back: bool) {
        let columns = self.columns().max(self.cursor.1 + 1).max(2);
        let (row, col) = self.cursor;
        let at = match (back, col) {
            (false, c) if c + 1 < columns => (row, c + 1),
            (false, _) => (row + 1, 0),
            (true, 0) if row > 0 => (row - 1, columns - 1),
            (true, c) => (row, c.saturating_sub(1)),
        };
        self.go(at, false);
    }

    pub fn select_all(&mut self) {
        self.cursor = (0, 0);
        self.anchor = (self.rows().saturating_sub(1), self.columns().saturating_sub(1));
    }

    fn all_selected(&self) -> bool {
        self.range() == ((0, 0), (self.rows().saturating_sub(1), self.columns().saturating_sub(1)))
    }

    /// The selected cells as a spreadsheet takes them.
    pub fn copied(&self) -> String {
        let (from, to) = self.range();
        let quoted = |t: &str| if t.contains(['\t', '\n', '"']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_string() };
        let row = |r: usize| (from.1..=to.1).map(|c| quoted(self.cell((r, c)))).collect::<Vec<_>>().join("\t");
        (from.0..=to.0).map(row).collect::<Vec<_>>().join("\n")
    }

    /// `block` goes in from the selection's first cell on; one cell fills the whole selection.
    /// `fresh`: the table is an example nobody typed in yet, so a pasted table takes its place, as it
    /// does when all of it is selected. False when some of it didn't fit.
    pub fn paste(&mut self, block: Vec<Vec<String>>, fresh: bool) -> bool {
        let ((top, left), last) = self.range();
        let size = (block.len(), block.iter().map(Vec::len).max().unwrap_or(0));
        if let ([row], true) = (block.as_slice(), size == (1, 1)) {
            let text = row.first().cloned().unwrap_or_default();
            for r in top..=last.0 {
                for c in left..=last.1 {
                    self.set((r, c), text.clone());
                }
            }
            return true;
        }
        let whole = size.0 > 1 && size.1 > 1 && (fresh || (self.all_selected() && !self.one()));
        let (top, left) = if whole { (0, 0) } else { (top, left) };
        if whole {
            self.cells.clear();
        }
        let mut fits = true;
        for (r, line) in block.into_iter().enumerate() {
            for (c, t) in line.into_iter().enumerate() {
                fits &= self.set((top + r, left + c), t);
            }
        }
        let (rows, columns) = self.shown();
        self.cursor = (top, left);
        self.anchor = ((top + size.0).saturating_sub(1).min(rows - 1), (left + size.1).saturating_sub(1).min(columns - 1));
        fits
    }

    /// The selected cells emptied.
    pub fn clear(&mut self) {
        let (from, to) = self.range();
        for r in from.0..=to.0 {
            for c in from.1..=to.1 {
                self.set((r, c), String::new());
            }
        }
    }

    /// Whether `edit` can be done now: a chart keeps a row of names, one of values and as many columns.
    pub fn can(&self, edit: Edit) -> bool {
        let ((top, left), (bottom, right)) = self.range();
        let (rows, columns) = (self.rows(), self.columns());
        match edit {
            Edit::RowAbove => rows <= CHART_MAX_ROWS && (1..rows).contains(&self.cursor.0),
            Edit::RowBelow => rows <= CHART_MAX_ROWS,
            Edit::ColumnBefore => columns < CHART_MAX_COLUMNS && (1..columns).contains(&self.cursor.1),
            Edit::ColumnAfter => columns < CHART_MAX_COLUMNS,
            Edit::RemoveRows => bottom >= 1 && top.max(1) < rows && rows - (bottom.min(rows - 1) + 1 - top.max(1)) >= 2,
            Edit::RemoveColumns => right >= 1 && left.max(1) < columns && columns - (right.min(columns - 1) + 1 - left.max(1)) >= 2,
            Edit::MoveUp => top >= 2 && bottom < rows,
            Edit::MoveDown => top >= 1 && bottom + 1 < rows,
            Edit::Ascending | Edit::Descending => rows > 2 && self.cursor.1 < columns,
            Edit::Swap => rows <= CHART_MAX_COLUMNS,
            Edit::Clear => true,
        }
    }

    pub fn edit(&mut self, edit: Edit) {
        if !self.can(edit) {
            return;
        }
        let ((top, left), (bottom, right)) = self.range();
        let (rows, columns) = (self.rows(), self.columns());
        match edit {
            Edit::RowAbove | Edit::RowBelow => {
                let at = if edit == Edit::RowAbove { self.cursor.0 } else { (bottom + 1).clamp(1, rows) };
                self.cells.insert(at, vec![String::new(); columns]);
                self.cursor = (at, 0);
                self.anchor = self.cursor;
            }
            Edit::ColumnBefore | Edit::ColumnAfter => {
                let at = if edit == Edit::ColumnBefore { self.cursor.1 } else { (right + 1).clamp(1, columns) };
                self.cells.iter_mut().for_each(|r| r.insert(at, String::new()));
                self.cursor = (0, at);
                self.anchor = self.cursor;
            }
            Edit::RemoveRows => {
                self.cells.drain(top.max(1)..=bottom.min(rows - 1));
                self.go((top.clamp(1, self.rows().saturating_sub(1).max(1)), self.cursor.1), false);
            }
            Edit::RemoveColumns => {
                self.cells.iter_mut().for_each(|r| drop(r.drain(left.max(1)..=right.min(columns - 1))));
                self.go((self.cursor.0, left.clamp(1, self.columns().saturating_sub(1).max(1))), false);
            }
            Edit::MoveUp => {
                let row = self.cells.remove(top - 1);
                self.cells.insert(bottom, row);
                (self.cursor.0, self.anchor.0) = (self.cursor.0 - 1, self.anchor.0 - 1);
            }
            Edit::MoveDown => {
                let row = self.cells.remove(bottom + 1);
                self.cells.insert(top, row);
                (self.cursor.0, self.anchor.0) = (self.cursor.0 + 1, self.anchor.0 + 1);
            }
            Edit::Ascending | Edit::Descending => self.sort(self.cursor.1, edit == Edit::Descending),
            Edit::Swap => {
                self.cells = (0..columns).map(|c| (0..rows).map(|r| self.cell((r, c)).to_string()).collect()).collect();
                self.cursor = (self.cursor.1, self.cursor.0);
                self.anchor = self.cursor;
            }
            Edit::Clear => self.clear(),
        }
    }

    /// The rows in the order of column `col`: numbers by size, then texts by letter, empty ones last
    /// either way. The names of the columns stay on top.
    fn sort(&mut self, col: usize, down: bool) {
        let Some(rows) = self.cells.get_mut(1..) else { return };
        let key = |r: &Vec<String>| {
            let t = r.get(col).map_or("", String::as_str).trim();
            (figure(t).map(|f| f.value), t.to_lowercase())
        };
        rows.sort_by(|a, b| {
            let ((na, ta), (nb, tb)) = (key(a), key(b));
            let empty = ta.is_empty().cmp(&tb.is_empty());
            let order = match (na, nb) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => ta.cmp(&tb),
            };
            empty.then(if down { order.reverse() } else { order })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Edit, Table};

    fn table(rows: &[&[&str]]) -> Table {
        Table::new(&rows.iter().map(|r| r.iter().map(ToString::to_string).collect()).collect::<Vec<_>>())
    }

    fn sales() -> Table {
        table(&[&["", "A", "B"], &["x", "10", "$2K"], &["y", "9", ""], &["z", "n/a", "300"]])
    }

    fn column(t: &Table, c: usize) -> Vec<&str> {
        (0..t.rows()).map(|r| t.cell((r, c))).collect()
    }

    #[test]
    fn the_keyboard_walks_the_table_and_its_free_cells() {
        let mut t = sales();
        t.next(false);
        assert_eq!(t.cursor, (1, 2));
        t.next(false);
        assert_eq!(t.cursor, (2, 0), "past the last column: the next row");
        t.next(true);
        assert_eq!(t.cursor, (1, 2));
        t.step((1, 0), true, false);
        assert_eq!(t.cursor, (3, 2));
        t.step((1, 0), false, false);
        t.step((1, 0), false, false);
        assert_eq!(t.cursor, (4, 2), "one free row, no more");
        t.step((-9, 0), false, true);
        assert_eq!((t.cursor, t.range()), ((0, 2), ((0, 2), (4, 2))));
    }

    #[test]
    fn pasting_grows_fills_or_replaces() {
        let block = |rows: &[&[&str]]| table(rows).cells;
        let mut t = sales();
        t.go((3, 2), false);
        assert!(t.paste(block(&[&["1", "2"], &["3", "4"]]), false));
        assert_eq!((t.rows(), t.columns(), t.cell((4, 3)), t.cell((3, 1))), (5, 4, "4", "n/a"));
        assert_eq!(t.copied(), "1\t2\n3\t4", "what was pasted is selected");
        // One cell fills the range.
        t.go((1, 1), false);
        t.go((2, 2), true);
        t.paste(vec![vec!["7".into()]], false);
        assert_eq!(t.copied(), "7\t7\n7\t7");
        // A table over all of it, or over an example, takes its place.
        for fresh in [true, false] {
            let mut t = sales();
            if !fresh {
                t.select_all();
            }
            t.paste(block(&[&["", "n"], &["a", "1"]]), fresh);
            assert_eq!(t.cells, block(&[&["", "n"], &["a", "1"]]));
        }
        // More than a chart holds is said.
        let wide = vec![vec!["1".to_string(); 30]; 2];
        assert!(!sales().paste(wide, false));
        let mut t = table(&[&["", "a\tb"], &["say \"x\"", "1"]]);
        t.select_all();
        assert_eq!(figcraft_engine::board_chart::pasted_cells(&t.copied()).unwrap(), t.cells, "copied and pasted back");
    }

    #[test]
    fn rows_and_columns_come_go_and_move() {
        let mut t = sales();
        t.edit(Edit::RowBelow);
        assert_eq!((column(&t, 0), t.cursor), (vec!["", "x", "", "y", "z"], (2, 0)));
        t.edit(Edit::RemoveRows);
        assert_eq!(column(&t, 0), ["", "x", "y", "z"]);
        t.go((3, 1), false);
        t.edit(Edit::MoveUp);
        assert_eq!((column(&t, 0), t.cursor), (vec!["", "x", "z", "y"], (2, 1)));
        t.edit(Edit::MoveDown);
        assert_eq!(column(&t, 0), ["", "x", "y", "z"]);
        assert!(!t.can(Edit::MoveDown));
        t.go((1, 1), false);
        t.edit(Edit::ColumnAfter);
        assert_eq!((t.columns(), t.cursor, t.cell((1, 3))), (4, (0, 2), "$2K"));
        t.edit(Edit::RemoveColumns);
        assert_eq!(t.cells, sales().cells);
        // The names stay, and something of the values.
        t.select_all();
        assert!(!t.can(Edit::RemoveRows) && !t.can(Edit::RemoveColumns));
        t.edit(Edit::RemoveRows);
        assert_eq!(t.cells, sales().cells);
        t.edit(Edit::Swap);
        assert_eq!((t.rows(), t.columns(), t.cell((2, 1)), t.cell((0, 3))), (3, 4, "$2K", "z"));
        t.edit(Edit::Swap);
        assert_eq!(t.cells, sales().cells);
    }

    #[test]
    fn sorting_reads_numbers_and_leaves_empty_cells_last() {
        let mut t = sales();
        t.go((2, 1), false);
        t.edit(Edit::Ascending);
        assert_eq!(column(&t, 1), ["A", "9", "10", "n/a"]);
        t.go((2, 2), false);
        t.edit(Edit::Descending);
        assert_eq!(column(&t, 2), ["B", "$2K", "300", ""]);
    }
}
