//! A table whose columns are allotted from a measured width, so that no column overflows
//! and no row falls out of line.
//!
//! Each column is as wide as its widest value, its header and its declared minimum. Given a
//! budget, the columns that may give way do so in the order they declare (`shrink`, lowest
//! first, the widest first among equals), each down to its `floor`, and a value cut to fit
//! ends with the ellipsis. Without a budget nothing is cut: a pipe gets every value whole.
//! Every value is sanitised before it is measured, and measured in columns
//! ([`crate::environment::text::width`]), never in bytes.
//!
//! ```
//! use majordomus_cli::terminal::table::{Column, Table};
//! let mut t = Table::new(vec![Column::new("ID").min(6), Column::new("TITLE").flex()]);
//! t.push(vec!["a-very-long-milestone-id".into(), "A title".into()]);
//! t.push(vec!["M000".into(), "Another".into()]);
//! let lines = t.lines(None, "…");
//! assert_eq!(lines[0], "ID                       TITLE");
//! assert_eq!(lines[2], "M000                     Another");
//! // fitted to 20 columns, the title gives way first, then the id, and nothing is wider
//! for line in t.lines(Some(20), "…") {
//!     assert!(majordomus_cli::environment::text::width(&line) <= 20, "{line:?}");
//! }
//! ```

use crate::environment::text::{sanitise, truncate_with, width};

/// How a column's values sit in their cells: a number reads against the right edge so that
/// its digits line up, everything else against the left.
///
/// ```
/// use majordomus_cli::terminal::table::{Align, Column, Table};
/// let mut t = Table::new(vec![Column::new("N").min(3).right(), Column::new("X")]).headless();
/// t.push(vec!["12".into(), "x".into()]);
/// assert_eq!(t.columns[0].align, Align::Right);
/// assert_eq!(t.lines(None, "…"), [" 12 x"]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// Against the left edge.
    Left,
    /// Against the right edge.
    Right,
}

/// One column: its header, the width it keeps while the budget allows, the width it may be
/// squeezed to, and when it gives way relative to the others.
///
/// ```
/// use majordomus_cli::terminal::table::Column;
/// // the identifier keeps the old fixed six columns, then gives way after the title
/// let id = Column::new("ID").min(6).yielding().floor(6);
/// assert_eq!((id.min, id.floor, id.shrink), (6, 6, 1));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// The header.
    pub header: String,
    /// Never narrower than this while the budget allows: the width the column had when every
    /// value was short, so that output of short values is unchanged.
    pub min: usize,
    /// The narrowest it is squeezed to before the budget is given up on.
    pub floor: usize,
    /// How its values sit.
    pub align: Align,
    /// When it gives way: lower first.
    pub shrink: u8,
}

impl Column {
    /// A left-aligned column as wide as its header at least, squeezed last, to four columns.
    ///
    /// ```
    /// use majordomus_cli::terminal::table::{Align, Column};
    /// let c = Column::new("STATUS");
    /// assert_eq!((c.min, c.floor, c.align, c.shrink), (6, 4, Align::Left, 2));
    /// ```
    pub fn new(header: impl Into<String>) -> Self {
        let header = sanitise(&header.into());
        Column {
            min: width(&header),
            header,
            floor: 4,
            align: Align::Left,
            shrink: 2,
        }
    }

    /// At least `n` columns while the budget allows.
    ///
    /// ```
    /// assert_eq!(majordomus_cli::terminal::table::Column::new("ID").min(7).min, 7);
    /// ```
    pub fn min(mut self, n: usize) -> Self {
        self.min = n;
        self
    }

    /// Squeezed to no fewer than `n` columns.
    ///
    /// ```
    /// assert_eq!(majordomus_cli::terminal::table::Column::new("ID").floor(6).floor, 6);
    /// ```
    pub fn floor(mut self, n: usize) -> Self {
        self.floor = n;
        self
    }

    /// Right-aligned, padded on the left: for counts, whose digits then line up.
    ///
    /// ```
    /// use majordomus_cli::terminal::table::{Column, Table};
    /// let mut t = Table::new(vec![Column::new("N").min(3).right(), Column::new("X")]);
    /// t.push(vec!["7".into(), "x".into()]);
    /// assert_eq!(t.lines(None, "…")[1], "  7 x");
    /// ```
    pub fn right(mut self) -> Self {
        self.align = Align::Right;
        self
    }

    /// The column that gives way first, to eight columns: free text such as a title.
    ///
    /// ```
    /// let c = majordomus_cli::terminal::table::Column::new("TITLE").flex();
    /// assert_eq!((c.shrink, c.floor), (0, 8));
    /// ```
    pub fn flex(mut self) -> Self {
        self.shrink = 0;
        self.floor = 8;
        self
    }

    /// Gives way after the free text and before everything else: a long identifier.
    ///
    /// ```
    /// assert_eq!(majordomus_cli::terminal::table::Column::new("ID").yielding().shrink, 1);
    /// ```
    pub fn yielding(mut self) -> Self {
        self.shrink = 1;
        self
    }
}

/// A table: its columns, its rows and the gap between columns. Each column is as wide as its
/// widest value (and its `min`); given a budget, the columns give way in their shrink order
/// down to their floors, and a line that is still too wide is cut, so no line is wider.
///
/// ```
/// use majordomus_cli::terminal::table::{Column, Table};
/// let mut t = Table::new(vec![Column::new("ID").min(6), Column::new("TITLE").flex()]);
/// t.push(vec!["a-long-milestone-id".into(), "its title".into()]);
/// t.push(vec!["M000".into(), "another".into()]);
/// let lines = t.lines(None, "…");
/// // the long id widens its column: every title starts in one column
/// assert_eq!(lines[1].find("its"), lines[2].find("another"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// The columns.
    pub columns: Vec<Column>,
    /// The rows, one value per column; a short row is padded with empty values.
    pub rows: Vec<Vec<String>>,
    /// Spaces between two columns.
    pub gap: usize,
    /// Whether the header row is drawn.
    pub header: bool,
}

impl Table {
    /// A table of these columns, with a header row and one space between columns.
    ///
    /// ```
    /// use majordomus_cli::terminal::table::{Column, Table};
    /// let t = Table::new(vec![Column::new("ID"), Column::new("TITLE")]);
    /// assert_eq!(t.lines(None, "…"), ["ID TITLE"]);
    /// ```
    pub fn new(columns: Vec<Column>) -> Self {
        Table {
            columns,
            rows: Vec::new(),
            gap: 1,
            header: true,
        }
    }

    /// Without the header row, for a table whose columns a caller already names.
    ///
    /// ```
    /// use majordomus_cli::terminal::table::{Column, Table};
    /// let mut t = Table::new(vec![Column::new("ID")]).headless();
    /// t.push(vec!["I1".into()]);
    /// assert_eq!(t.lines(None, "…"), ["I1"]);
    /// ```
    pub fn headless(mut self) -> Self {
        self.header = false;
        self
    }

    /// Add a row; every value is sanitised.
    ///
    /// ```
    /// use majordomus_cli::terminal::table::{Column, Table};
    /// let mut t = Table::new(vec![Column::new("TITLE")]).headless();
    /// t.push(vec!["a\u{1b}[31mb".into()]);
    /// assert!(!t.lines(None, "…")[0].contains('\u{1b}'), "no escape reaches the terminal");
    /// ```
    pub fn push(&mut self, row: Vec<String>) {
        self.rows
            .push(row.into_iter().map(|v| sanitise(&v)).collect());
    }

    fn value<'a>(&'a self, row: &'a [String], i: usize) -> &'a str {
        row.get(i).map_or("", String::as_str)
    }

    /// The width of every column: natural without a budget, fitted to it with one.
    ///
    /// ```
    /// use majordomus_cli::terminal::table::{Column, Table};
    /// let mut t = Table::new(vec![Column::new("A").min(3), Column::new("B").flex()]);
    /// t.push(vec!["x".into(), "a long value of twenty".into()]);
    /// assert_eq!(t.widths(None), vec![3, 22]);
    /// assert_eq!(t.widths(Some(16)), vec![3, 12]);
    /// ```
    pub fn widths(&self, budget: Option<usize>) -> Vec<usize> {
        let mut widths: Vec<usize> = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let header = if self.header { width(&c.header) } else { 0 };
                self.rows
                    .iter()
                    .map(|r| width(self.value(r, i)))
                    .fold(c.min.max(header), usize::max)
            })
            .collect();
        let Some(budget) = budget else {
            return widths;
        };
        let gaps = self.gap * self.columns.len().saturating_sub(1);
        loop {
            let total: usize = widths.iter().sum::<usize>() + gaps;
            if total <= budget {
                break;
            }
            let excess = total - budget;
            // the column that gives way next: the lowest `shrink`, the widest among equals
            let next = (0..widths.len())
                .filter(|&i| widths[i] > self.columns[i].floor)
                .min_by_key(|&i| (self.columns[i].shrink, usize::MAX - widths[i]));
            let Some(i) = next else { break };
            let room = widths[i] - self.columns[i].floor;
            widths[i] -= room.min(excess);
        }
        widths
    }

    /// The header and every row, as cells already cut and padded to their column, in the
    /// order drawn. The last column is cut and never padded, so a line ends with its value.
    ///
    /// ```
    /// use majordomus_cli::terminal::table::{Column, Table};
    /// let mut t = Table::new(vec![Column::new("ID").min(4), Column::new("TITLE")]);
    /// t.push(vec!["I1".into(), "a title".into()]);
    /// assert_eq!(t.cells(None, "…")[1], ["I1  ", "a title"]);
    /// ```
    pub fn cells(&self, budget: Option<usize>, ellipsis: &str) -> Vec<Vec<String>> {
        let widths = self.widths(budget);
        let last = widths.len().saturating_sub(1);
        let header: Vec<String> = self.columns.iter().map(|c| c.header.clone()).collect();
        let rows = self.header.then_some(&header).into_iter().chain(&self.rows);
        rows.map(|row| {
            widths
                .iter()
                .enumerate()
                .map(|(i, &w)| {
                    let cut = truncate_with(self.value(row, i), w, ellipsis);
                    let room = " ".repeat(w.saturating_sub(width(&cut)));
                    match (self.columns[i].align, i == last) {
                        (Align::Right, _) => format!("{room}{cut}"),
                        (Align::Left, true) => cut,
                        (Align::Left, false) => format!("{cut}{room}"),
                    }
                })
                .collect()
        })
        .collect()
    }

    /// The table as lines, each no wider than the budget when one is given.
    ///
    /// ```
    /// use majordomus_cli::terminal::table::{Column, Table};
    /// let mut t = Table::new(vec![Column::new("ID"), Column::new("TITLE").flex()]);
    /// t.push(vec!["I0001".into(), "a title far longer than the window".into()]);
    /// let lines = t.lines(Some(20), "…");
    /// assert!(lines.iter().all(|l| l.chars().count() <= 20));
    /// assert!(lines[1].ends_with('…'));
    /// ```
    pub fn lines(&self, budget: Option<usize>, ellipsis: &str) -> Vec<String> {
        let gap = " ".repeat(self.gap);
        self.cells(budget, ellipsis)
            .into_iter()
            .map(|cells| {
                let line = cells.join(&gap).trim_end().to_string();
                // the floors themselves may be wider than a very narrow budget
                match budget {
                    Some(b) if width(&line) > b => truncate_with(&line, b, ellipsis),
                    _ => line,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan_list() -> Table {
        let mut t = Table::new(vec![
            Column::new("ID").min(7),
            Column::new("STATUS").min(9),
            Column::new("WAVE").min(4),
            Column::new("MSTONE").min(6).yielding(),
            Column::new("TITLE").flex(),
        ]);
        t.push(vec![
            "I0001".into(),
            "DONE".into(),
            "0".into(),
            "M000".into(),
            "Audit what actually plans work".into(),
        ]);
        t.push(vec![
            "I5100".into(),
            "READY".into(),
            "12".into(),
            "a-bounded-task-is-carried-to-accepted-work".into(),
            "A long title that wants every column there is and some more".into(),
        ]);
        t
    }

    /// Short values print exactly as the fixed-width tables printed them, so a reader that
    /// greps `^M000   DONE` or splits on whitespace reads the same thing.
    #[test]
    fn short_values_keep_the_widths_they_always_had() {
        let mut t = Table::new(vec![
            Column::new("ID").min(6),
            Column::new("STATUS").min(8),
            Column::new("DONE").min(5),
            Column::new("TITLE").flex(),
        ]);
        t.push(vec![
            "M000".into(),
            "VERIFY".into(),
            " 1/1 ".into(),
            "A title".into(),
        ]);
        let lines = t.lines(None, "…");
        assert_eq!(lines[0], "ID     STATUS   DONE  TITLE");
        assert_eq!(lines[1], "M000   VERIFY    1/1  A title");
    }

    #[test]
    fn a_long_id_widens_its_column_and_every_row_stays_aligned() {
        let t = plan_list();
        let cells = t.cells(None, "…");
        for row in &cells {
            let starts: Vec<usize> = row[..4].iter().map(|c| width(c)).collect();
            assert_eq!(
                starts,
                vec![7, 9, 4, 42],
                "every row puts every column at one place: {cells:#?}"
            );
        }
        assert!(t.lines(None, "…")[2].contains("a-bounded-task-is-carried-to-accepted-work "));
    }

    #[test]
    fn no_line_is_wider_than_any_budget_and_the_title_gives_way_first() {
        let t = plan_list();
        for budget in 1..=140 {
            for line in t.lines(Some(budget), "…") {
                assert!(width(&line) <= budget, "{budget}: {line:?}");
            }
        }
        let w = t.widths(Some(100));
        assert_eq!(
            w[3], 42,
            "the milestone stays whole while the title can give way"
        );
        assert!(w[4] < 60);
        let w = t.widths(Some(60));
        assert_eq!(
            w[4], 8,
            "the title is at its floor before the milestone gives way"
        );
        assert!(w[3] < 42);
    }

    #[test]
    fn hostile_values_are_sanitised_and_right_alignment_pads_on_the_left() {
        let mut t = Table::new(vec![Column::new("N").right().min(3), Column::new("V")]).headless();
        t.push(vec!["7".into(), "a\u{1b}[31mred".into()]);
        t.push(vec!["12".into()]);
        let lines = t.lines(None, "...");
        assert_eq!(lines, vec!["  7 ared".to_string(), " 12".to_string()]);
        assert_eq!(t.cells(None, "...")[1][1], "");
    }
}
