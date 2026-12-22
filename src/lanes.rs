use std::collections::{BTreeSet, HashMap};

use crate::parse::Commit;

const NODE: char = '●';
const HEAD_NODE: char = '○';
const BLANK: char = ' ';

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub symbol: char,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Junction {
    pub column: u32,
    pub color: u32,
    pub opens: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LaneRow {
    pub node_column: u32,
    pub color: u32,
    pub keeps_lane: bool,
    pub junctions: Vec<Junction>,
}

type Columns = Vec<Option<u32>>;

const BLANK_CELL: Cell = Cell { symbol: BLANK, color: 0 };

#[derive(Default)]
pub struct Placer {
    columns: Columns,
    waiting: HashMap<String, Vec<u32>>,
    free: BTreeSet<u32>,
    next_color: u32,
}

fn column_index(column: u32) -> usize {
    column as usize
}

pub(crate) fn saturated_u32(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

impl Placer {
    pub fn lanes(&self) -> Columns {
        self.columns.clone()
    }

    fn take_color(&mut self) -> u32 {
        let color = self.next_color;
        self.next_color += 1;

        color
    }

    fn leftmost_free(&mut self) -> u32 {
        if let Some(column) = self.free.pop_first() {
            return column;
        }
        self.columns.push(None);

        saturated_u32(self.columns.len() - 1)
    }

    fn occupy(&mut self, column: u32, color: u32, expects: &str) {
        self.columns[column_index(column)] = Some(color);
        self.free.remove(&column);
        self.waiting.entry(expects.to_string()).or_default().push(column);
    }

    fn release(&mut self, column: u32) {
        self.columns[column_index(column)] = None;
        self.free.insert(column);
    }

    fn lane_color(&self, column: u32) -> u32 {
        self.columns[column_index(column)].unwrap_or(0)
    }

    fn trim(&mut self) {
        while self.columns.last().is_some_and(Option::is_none) {
            self.columns.pop();
            self.free.remove(&saturated_u32(self.columns.len()));
        }
    }

    fn node_lane(&mut self, joined: Option<u32>) -> (u32, u32) {
        match joined {
            Some(column) => (column, self.lane_color(column)),
            None => (self.leftmost_free(), self.take_color()),
        }
    }

    fn close_joining(&mut self, joining: &[u32]) -> Vec<Junction> {
        let mut junctions = Vec::new();
        for &column in joining.iter().skip(1) {
            junctions.push(Junction {
                column,
                color: self.lane_color(column),
                opens: false,
            });
            self.release(column);
        }

        junctions
    }

    fn open_parents(&mut self, parents: &[String]) -> Vec<Junction> {
        let mut junctions = Vec::new();
        for parent in parents.iter().skip(1) {
            let column = self.leftmost_free();
            let color = self.take_color();
            self.occupy(column, color, parent);
            junctions.push(Junction { column, color, opens: true });
        }

        junctions
    }

    pub fn place(&mut self, commit: &Commit) -> LaneRow {
        let mut joining = self.waiting.remove(&commit.hash).unwrap_or_default();
        joining.sort_unstable();

        let (node_column, color) = self.node_lane(joining.first().copied());
        let mut junctions = self.close_joining(&joining);

        let keeps_lane = !commit.parents.is_empty();
        match commit.parents.first() {
            Some(parent) => self.occupy(node_column, color, parent),
            None => self.release(node_column),
        }
        junctions.extend(self.open_parents(&commit.parents));

        self.trim();

        LaneRow {
            node_column,
            color,
            keeps_lane,
            junctions,
        }
    }
}

fn with_column(lanes: Columns, column: u32, color: Option<u32>) -> Columns {
    let mut lanes = lanes;
    let index = column_index(column);
    if index >= lanes.len() {
        lanes.resize(index + 1, None);
    }
    lanes[index] = color;

    lanes
}

pub fn advance(lanes: Columns, row: &LaneRow) -> Columns {
    let lanes = with_column(lanes, row.node_column, row.keeps_lane.then_some(row.color));
    let mut lanes = row.junctions.iter().fold(lanes, |lanes, junction| {
        with_column(lanes, junction.column, junction.opens.then_some(junction.color))
    });

    while lanes.last().is_some_and(Option::is_none) {
        lanes.pop();
    }

    lanes
}

fn end_symbol(row: &LaneRow, column: u32) -> Option<(char, u32)> {
    let ends = || row.junctions.iter().filter(move |junction| junction.column == column);
    let closes = ends().any(|junction| !junction.opens);
    let opening = ends().find(|junction| junction.opens);
    let toward_left = column < row.node_column;

    if let Some(junction) = opening {
        return Some((opening_symbol(closes, toward_left), junction.color));
    }

    let closing = ends().next()?;

    Some((closing_symbol(toward_left), closing.color))
}

fn opening_symbol(closes: bool, toward_left: bool) -> char {
    match (closes, toward_left) {
        (true, true) => '├',
        (true, false) => '┤',
        (false, true) => '╭',
        (false, false) => '╮',
    }
}

fn closing_symbol(toward_left: bool) -> char {
    if toward_left {
        return '╰';
    }

    '╯'
}

fn node_symbol(head: bool) -> char {
    if head {
        return HEAD_NODE;
    }

    NODE
}

fn crossing_color(row: &LaneRow, column: u32) -> Option<u32> {
    row.junctions
        .iter()
        .filter(|junction| row.node_column.min(junction.column) <= column && column < row.node_column.max(junction.column))
        .max_by_key(|junction| std::cmp::Reverse(junction.column.abs_diff(row.node_column)))
        .map(|junction| junction.color)
}

fn crossing_cell(row: &LaneRow, column: u32) -> Cell {
    let color = crossing_color(row, column);

    color.map_or(BLANK_CELL, |color| Cell { symbol: '─', color })
}

fn cell_at(before: &[Option<u32>], row: &LaneRow, head: bool, index: usize) -> Cell {
    let column = saturated_u32(index / 2);
    if index % 2 == 1 {
        return crossing_cell(row, column);
    }

    if column == row.node_column {
        return Cell {
            symbol: node_symbol(head),
            color: row.color,
        };
    }

    if let Some((symbol, color)) = end_symbol(row, column) {
        return Cell { symbol, color };
    }

    if let Some(Some(color)) = before.get(column_index(column)) {
        return Cell {
            symbol: '│', color: *color
        };
    }

    crossing_cell(row, column)
}

pub fn cells(before: &[Option<u32>], row: &LaneRow, head: bool, offset: usize, window: usize) -> Vec<Cell> {
    let start = offset * 2;

    (start..start + window).map(|index| cell_at(before, row, head, index)).collect()
}
