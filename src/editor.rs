//! The editing model, without drawing: the score laid out as rows of cells, which cell
//! each cursor position edits, and the edits themselves. Every edit picks or steps a
//! value from the dictionary; nothing is typed.
use crate::dict::{self, Kind, NODES};
use crate::score::{self, Line, Node, Note, Score, Val};

/// What a cell on screen edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Bpm,
    LineName(usize),
    NodeName(usize, usize),
    /// line, node, argument
    Arg(usize, usize, usize),
    /// line, node, argument, element (step, or list item), note within the step
    Elem(usize, usize, usize, usize, usize),
    /// append a step / list item to this argument
    AddElem(usize, usize, usize),
    /// append a node to this line
    AddNode(usize),
    AddLine,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell { pub col: usize, pub text: String, pub color: u32, pub target: Option<Target> }

pub type Row = Vec<Cell>;

pub const DIM: u32 = 0xFF4A525A;
pub const TEXT: u32 = 0xFFE8ECF0;
pub const NUM: u32 = 0xFFFFFFFF;
pub const REF: u32 = 0xFFF0A040;
pub const REST: u32 = 0xFF6A747E;
pub const ADD: u32 = 0xFF3A8A5A;

/// Column where nodes start (line names are left of it).
pub const IND: usize = 8;

/// Lay the score out in rows at most `cols` characters wide.
pub fn layout(s: &Score, cols: usize) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    rows.push(vec![
        Cell { col: 0, text: "BPM".into(), color: DIM, target: None },
        Cell { col: IND, text: dict::fmt_num(s.bpm, true), color: NUM, target: Some(Target::Bpm) },
    ]);
    for (l, line) in s.lines.iter().enumerate() {
        let mut row: Row = vec![Cell { col: 0, text: format!("{}:", line.name), color: if line.name.starts_with('~') { REF } else { TEXT }, target: Some(Target::LineName(l)) }];
        for (n, node) in line.nodes.iter().enumerate() {
            if n > 0 {
                rows.push(std::mem::take(&mut row));
                row.push(Cell { col: IND - 3, text: ">>".into(), color: DIM, target: None });
            }
            let mut col = IND;
            let place = |row: &mut Row, rows: &mut Vec<Row>, col: &mut usize, text: String, color: u32, target: Option<Target>, gap: usize| {
                let w = text.chars().count();
                if *col + gap + w > cols && *col > IND + 2 { rows.push(std::mem::take(row)); *col = IND + 2; } else { *col += gap; }
                row.push(Cell { col: *col, text, color, target });
                *col += w;
            };
            let Some(d) = node.def else {
                place(&mut row, &mut rows, &mut col, node.raw.clone(), DIM, Some(Target::NodeName(l, n)), 0);
                continue;
            };
            place(&mut row, &mut rows, &mut col, NODES[d].name.into(), NODES[d].cat.color(), Some(Target::NodeName(l, n)), 0);
            for (a, (arg, v)) in NODES[d].args.iter().zip(&node.args).enumerate() {
                match v {
                    Val::Num(x) => place(&mut row, &mut rows, &mut col, dict::fmt_num(*x, matches!(arg.kind, Kind::Num { int: true, .. })), NUM, Some(Target::Arg(l, n, a)), 1),
                    Val::Ref(r) => place(&mut row, &mut rows, &mut col, r.clone(), REF, Some(Target::Arg(l, n, a)), 1),
                    Val::Steps(steps) => {
                        for (i, step) in steps.iter().enumerate() {
                            for (k, note) in step.iter().enumerate() {
                                if k > 0 && matches!((&step[k - 1], note), (Note::Midi(_), Note::Midi(_))) {
                                    place(&mut row, &mut rows, &mut col, "+".into(), DIM, None, 0);
                                }
                                let color = if matches!(note, Note::Rest) { REST } else { NUM };
                                place(&mut row, &mut rows, &mut col, score::note_text(note), color, Some(Target::Elem(l, n, a, i, k)), usize::from(k == 0));
                            }
                        }
                        place(&mut row, &mut rows, &mut col, "+".into(), ADD, Some(Target::AddElem(l, n, a)), 1);
                    }
                    Val::Refs(v) => {
                        for (i, r) in v.iter().enumerate() { place(&mut row, &mut rows, &mut col, r.clone(), REF, Some(Target::Elem(l, n, a, i, 0)), 1); }
                        place(&mut row, &mut rows, &mut col, "+".into(), ADD, Some(Target::AddElem(l, n, a)), 1);
                    }
                    Val::Ints(v) => {
                        for (i, x) in v.iter().enumerate() { place(&mut row, &mut rows, &mut col, x.to_string(), if *x == 0 { REST } else { NUM }, Some(Target::Elem(l, n, a, i, 0)), 1); }
                        place(&mut row, &mut rows, &mut col, "+".into(), ADD, Some(Target::AddElem(l, n, a)), 1);
                    }
                }
            }
        }
        // `>> +` (add a node) at the end of the chain's last row, or on a row of its own
        let end = row.last().map_or(IND, |c| c.col + c.text.chars().count());
        let col = if line.nodes.is_empty() { IND } else if end + 5 <= cols { end + 1 } else { rows.push(std::mem::take(&mut row)); IND - 3 };
        row.push(Cell { col, text: ">>".into(), color: DIM, target: None });
        row.push(Cell { col: col + 3, text: "+".into(), color: ADD, target: Some(Target::AddNode(l)) });
        rows.push(std::mem::take(&mut row));
    }
    rows.push(vec![Cell { col: 0, text: "+ LINE".into(), color: ADD, target: Some(Target::AddLine) }]);
    rows
}

/// The cursor: a row and a cell in it (only cells with a target).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Cursor { pub row: usize, pub cell: usize }

pub fn targets(row: &Row) -> Vec<usize> { row.iter().enumerate().filter(|(_, c)| c.target.is_some()).map(|(i, _)| i).collect() }

impl Cursor {
    pub fn target(&self, rows: &[Row]) -> Option<Target> { rows.get(self.row)?.get(self.cell)?.target }
    /// Keep the cursor on a cell with a target after the layout changed.
    pub fn fix(&mut self, rows: &[Row]) {
        self.row = self.row.min(rows.len().saturating_sub(1));
        let t = targets(&rows[self.row]);
        if !t.contains(&self.cell) {
            let col = rows[self.row].get(self.cell).map_or(0, |c| c.col);
            self.cell = nearest(&rows[self.row], &t, col).unwrap_or(0);
        }
    }
    /// Move left/right within the row, then to the previous / next row's end / start.
    pub fn horiz(&mut self, rows: &[Row], d: isize) {
        let t = targets(&rows[self.row]);
        let i = t.iter().position(|&c| c == self.cell).unwrap_or(0) as isize + d;
        if i >= 0 && (i as usize) < t.len() { self.cell = t[i as usize]; return; }
        let mut r = self.row as isize;
        loop {
            r += d.signum();
            if r < 0 || r as usize >= rows.len() { return; }
            let t = targets(&rows[r as usize]);
            if let Some(&c) = if d > 0 { t.first() } else { t.last() } { self.row = r as usize; self.cell = c; return; }
        }
    }
    /// Move up/down to the cell nearest this column, skipping rows without targets.
    pub fn vert(&mut self, rows: &[Row], d: isize) {
        let col = rows[self.row].get(self.cell).map_or(0, |c| c.col);
        let mut r = self.row as isize;
        loop {
            r += d;
            if r < 0 || r as usize >= rows.len() { return; }
            let t = targets(&rows[r as usize]);
            if let Some(c) = nearest(&rows[r as usize], &t, col) { self.row = r as usize; self.cell = c; return; }
        }
    }
    /// Put the cursor on this target if it is on screen.
    pub fn goto(&mut self, rows: &[Row], t: Target) -> bool {
        for (r, row) in rows.iter().enumerate() {
            if let Some(c) = row.iter().position(|c| c.target == Some(t)) { self.row = r; self.cell = c; return true; }
        }
        false
    }
}

fn nearest(row: &Row, t: &[usize], col: usize) -> Option<usize> { t.iter().copied().min_by_key(|&c| (row[c].col as isize - col as isize).unsigned_abs()) }

/// Whether an edit changed values only (applied live) or the structure (applied on START).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change { None, Value, Structure }

fn cycle<T: PartialEq + Clone>(list: &[T], cur: &T, d: i32) -> Option<T> {
    if list.is_empty() { return None; }
    let i = list.iter().position(|x| x == cur).map_or(0, |i| (i as i32 + d).rem_euclid(list.len() as i32) as usize);
    Some(list[i].clone())
}

fn node_mut(s: &mut Score, l: usize, n: usize) -> Option<&mut Node> { s.lines.get_mut(l)?.nodes.get_mut(n) }

/// Change the value under the cursor: d = -1/+1, `big` for up/down, `fine` with X.
/// `digit` keeps the digit numbers step by while the cursor stays on one.
pub fn adjust(s: &mut Score, t: Target, d: i32, big: bool, fine: bool, digit: &mut Option<(Target, u32)>) -> Change {
    let refs = s.refs();
    match t {
        Target::Bpm => {
            let v = (s.bpm + d as f32 * if big { 10.0 } else { 1.0 }).clamp(score::BPM_MIN, score::BPM_MAX);
            if v == s.bpm { return Change::None; }
            s.bpm = v;
            Change::Value
        }
        Target::LineName(l) => {
            let used: Vec<String> = s.lines.iter().enumerate().filter(|(i, _)| *i != l).map(|(_, x)| x.name.clone()).collect();
            let names: Vec<String> = score::line_names().into_iter().filter(|n| !used.contains(n)).collect();
            let old = s.lines[l].name.clone();
            let Some(new) = cycle(&names, &old, d * if big { 4 } else { 1 }) else { return Change::None };
            rename(s, &old, &new);
            Change::Structure
        }
        Target::NodeName(l, n) => {
            let Some(node) = node_mut(s, l, n) else { return Change::None };
            let Some(d0) = node.def else { return Change::None };
            let next = if big {
                // first node of the next / previous category
                let cats: Vec<dict::Cat> = NODES.iter().map(|x| x.cat).fold(Vec::new(), |mut v, c| { if !v.contains(&c) { v.push(c) } v });
                let c = cycle(&cats, &NODES[d0].cat, d).unwrap();
                NODES.iter().position(|x| x.cat == c).unwrap()
            } else {
                let same: Vec<usize> = (0..NODES.len()).filter(|&i| NODES[i].cat == NODES[d0].cat).collect();
                cycle(&same, &d0, d).unwrap()
            };
            if next == d0 { return Change::None; }
            *node = node.retype(next);
            Change::Structure
        }
        Target::Arg(l, n, a) => {
            let Some(node) = node_mut(s, l, n) else { return Change::None };
            let Some(def) = node.def else { return Change::None };
            let arg = NODES[def].args[a];
            match &mut node.args[a] {
                Val::Num(x) => {
                    let kept = digit.filter(|(dt, _)| *dt == t).map(|(_, n)| n);
                    let n = dict::step_digit(*x, &arg, kept, fine);
                    let v = dict::step(*x, &arg, d, big, fine, n);
                    // remember the digit, unless X made it finer only for this step
                    *digit = Some((t, if fine { kept.unwrap_or(0).max(dict::precision(v, &arg)) } else { n }));
                    if v == *x { return Change::None }
                    *x = v;
                    Change::Value
                }
                Val::Ref(r) => { let Some(v) = cycle(&refs, r, d) else { return Change::None }; if v == *r { return Change::None } *r = v; Change::Structure }
                _ => Change::None,
            }
        }
        Target::Elem(l, n, a, i, k) => {
            let Some(node) = node_mut(s, l, n) else { return Change::None };
            match &mut node.args[a] {
                Val::Steps(st) => match st.get_mut(i).and_then(|x| x.get_mut(k)) {
                    Some(Note::Midi(m)) => { let v = (*m + d * if big { 12 } else { 1 }).clamp(0, 127); if v == *m { return Change::None } *m = v; Change::Value }
                    _ => Change::None,
                },
                Val::Ints(v) => { let x = &mut v[i]; let nv = (*x + d * if big { 12 } else { 1 }).clamp(0, 127); if nv == *x { return Change::None } *x = nv; Change::Value }
                Val::Refs(v) => { let Some(nv) = cycle(&refs, &v[i], d) else { return Change::None }; if nv == v[i] { return Change::None } v[i] = nv; Change::Structure }
                _ => Change::None,
            }
        }
        _ => Change::None,
    }
}

/// Rename a line and every reference to it.
fn rename(s: &mut Score, old: &str, new: &str) {
    for line in &mut s.lines {
        if line.name == old { line.name = new.to_string(); }
        for node in &mut line.nodes {
            for v in &mut node.args {
                match v {
                    Val::Ref(r) if r == old => *r = new.to_string(),
                    Val::Refs(rs) => rs.iter_mut().filter(|r| *r == old).for_each(|r| *r = new.to_string()),
                    _ => {}
                }
            }
        }
    }
}

/// B + A: delete what is under the cursor (numbers go back to their default).
pub fn delete(s: &mut Score, t: Target) -> Change {
    match t {
        Target::Bpm => { s.bpm = 120.0; Change::Value }
        Target::LineName(l) => { s.lines.remove(l); Change::Structure }
        Target::NodeName(l, n) => {
            s.lines[l].nodes.remove(n);
            if s.lines[l].nodes.is_empty() { s.lines.remove(l); }
            Change::Structure
        }
        Target::Arg(l, n, a) => {
            let Some(node) = node_mut(s, l, n) else { return Change::None };
            let Some(def) = node.def else { return Change::None };
            node.args[a] = score::default_val(&NODES[def].args[a].kind);
            Change::Structure
        }
        Target::Elem(l, n, a, i, k) => {
            let Some(node) = node_mut(s, l, n) else { return Change::None };
            match &mut node.args[a] {
                Val::Steps(st) => {
                    if st[i].len() > 1 { st[i].remove(k); } else if st.len() > 1 { st.remove(i); } else { return Change::None }
                }
                Val::Ints(v) => { if v.len() < 2 { return Change::None } v.remove(i); }
                Val::Refs(v) => { if v.len() < 2 { return Change::None } v.remove(i); }
                _ => return Change::None,
            }
            Change::Structure
        }
        _ => Change::None,
    }
}

/// A on a note: rest <-> note (a rest becomes the note before it, or 60).
pub fn toggle_rest(s: &mut Score, t: Target) -> Change {
    let Target::Elem(l, n, a, i, k) = t else { return Change::None };
    let Some(Val::Steps(st)) = node_mut(s, l, n).map(|x| &mut x.args[a]) else { return Change::None };
    let prev = st.iter().flatten().take(st[..i].iter().map(|x| x.len()).sum::<usize>() + k)
        .filter_map(|x| if let Note::Midi(m) = x { Some(*m) } else { None }).last().unwrap_or(60);
    let cur = &mut st[i][k];
    *cur = match cur { Note::Rest => Note::Midi(prev), Note::Midi(_) => Note::Rest };
    Change::Structure
}

/// A on `+` after a list: add a step / item (a copy of the last one).
pub fn add_elem(s: &mut Score, t: Target) -> (Change, Option<Target>) {
    let Target::AddElem(l, n, a) = t else { return (Change::None, None) };
    let Some(node) = node_mut(s, l, n) else { return (Change::None, None) };
    let i = match &mut node.args[a] {
        Val::Steps(st) => { st.push(st.last().cloned().unwrap_or(vec![Note::Midi(60)])); st.len() - 1 }
        Val::Ints(v) => { v.push(*v.last().unwrap_or(&60)); v.len() - 1 }
        Val::Refs(v) => { v.push(v.last().cloned().unwrap_or("~a".into())); v.len() - 1 }
        _ => return (Change::None, None),
    };
    (Change::Structure, Some(Target::Elem(l, n, a, i, 0)))
}

/// SELECT + A on a note: divide its step (a copy of the note after it in the same step).
pub fn split(s: &mut Score, t: Target) -> (Change, Option<Target>) {
    let Target::Elem(l, n, a, i, k) = t else { return (Change::None, None) };
    let Some(Val::Steps(st)) = node_mut(s, l, n).map(|x| &mut x.args[a]) else { return (Change::None, None) };
    if st[i].len() >= 8 { return (Change::None, None); }
    let c = st[i][k].clone();
    st[i].insert(k + 1, c);
    (Change::Structure, Some(Target::Elem(l, n, a, i, k + 1)))
}

/// Where a node picked from the dictionary goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place { Replace(usize, usize), Insert(usize, usize), NewLine }

pub fn place_node(s: &mut Score, p: Place, def: usize) -> Target {
    match p {
        Place::Replace(l, n) => { let old = s.lines[l].nodes[n].clone(); s.lines[l].nodes[n] = old.retype(def); Target::NodeName(l, n) }
        Place::Insert(l, n) => { s.lines[l].nodes.insert(n, Node::new(def)); Target::NodeName(l, n) }
        Place::NewLine => {
            let name = s.free_name();
            s.lines.push(Line { name, nodes: vec![Node::new(def)] });
            Target::NodeName(s.lines.len() - 1, 0)
        }
    }
}

/// Set a reference argument / list item, or (`None`) turn a reference back into a number.
pub fn set_ref(s: &mut Score, t: Target, r: Option<String>) -> Change {
    match t {
        Target::Arg(l, n, a) => {
            let Some(node) = node_mut(s, l, n) else { return Change::None };
            let Some(def) = node.def else { return Change::None };
            node.args[a] = match r { Some(r) => Val::Ref(r), None => score::default_val(&NODES[def].args[a].kind) };
            Change::Structure
        }
        Target::Elem(l, n, a, i, _) => {
            let (Some(r), Some(Val::Refs(v))) = (r, node_mut(s, l, n).map(|x| &mut x.args[a])) else { return Change::None };
            v[i] = r;
            Change::Structure
        }
        _ => Change::None,
    }
}

/// A line of help for what is under the cursor, from the dictionary.
pub fn help(s: &Score, t: Option<Target>) -> String {
    let arg = |l: usize, n: usize, a: usize| -> String {
        let Some(d) = s.lines[l].nodes[n].def else { return String::new() };
        let def = &NODES[d];
        let ar = &def.args[a];
        let range = match ar.kind.range() {
            Some((lo, hi, _, _)) => format!(" {}..{}", dict::fmt_num(lo, lo.fract() == 0.0 && hi.fract() == 0.0), dict::fmt_num(hi, lo.fract() == 0.0 && hi.fract() == 0.0)),
            None => String::new(),
        };
        let or_ref = if matches!(ar.kind, Kind::NumOrRef { .. }) { "  A: USE A LINE" } else { "" };
        format!("{} {}{}{}", def.name, ar.name, range, or_ref)
    };
    match t {
        None => String::new(),
        Some(Target::Bpm) => "TEMPO, BEATS PER MINUTE".into(),
        Some(Target::LineName(l)) => if s.lines[l].name.starts_with('~') { "A LINE OTHERS USE AS ~NAME (NOT HEARD)".into() } else { "AN OUTPUT LINE (HEARD)".into() },
        Some(Target::NodeName(l, n)) => match s.lines[l].nodes[n].def {
            Some(d) => format!("{} {}: {}", NODES[d].cat.name(), NODES[d].name, NODES[d].desc),
            None => "NOT IN THE DICTIONARY: KEPT AS TEXT".into(),
        },
        Some(Target::Arg(l, n, a)) => arg(l, n, a),
        Some(Target::Elem(l, n, a, _, _)) => match &s.lines[l].nodes[n].args[a] {
            Val::Steps(_) => "NOTE (MIDI)  A: REST/NOTE  SELECT+A: DIVIDE STEP".into(),
            Val::Ints(_) => "NOTE (MIDI), 0 RESTS".into(),
            _ => arg(l, n, a),
        },
        Some(Target::AddElem(..)) => "A: ADD A STEP".into(),
        Some(Target::AddNode(_)) => "A: ADD A NODE FROM THE DICTIONARY".into(),
        Some(Target::AddLine) => "A: NEW LINE".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::DEFAULT;
    #[test] fn layout_and_cursor() {
        let s = Score::parse(DEFAULT);
        let rows = layout(&s, 55);
        assert!(rows.iter().all(|r| r.iter().all(|c| c.col + c.text.len() <= 55)));
        let mut c = Cursor::default();
        c.fix(&rows);
        assert_eq!(c.target(&rows), Some(Target::Bpm));
        c.vert(&rows, 1);
        assert_eq!(c.target(&rows), Some(Target::NodeName(0, 0))); // the nearest column
        c.horiz(&rows, -1);
        assert_eq!(c.target(&rows), Some(Target::LineName(0)));
        c.horiz(&rows, 1);
        assert_eq!(c.target(&rows), Some(Target::NodeName(0, 0)));
        c.horiz(&rows, 1);
        assert_eq!(c.target(&rows), Some(Target::Arg(0, 0, 0)));
        assert!(c.goto(&rows, Target::AddLine));
        c.horiz(&rows, 1); // at the end: stays
        assert_eq!(c.target(&rows), Some(Target::AddLine));
    }
    #[test] fn edits() {
        let mut s = Score::parse(DEFAULT);
        // kick: speed 4.0 >> seq 60 _ 60 _ >> bd 0.2
        assert_eq!(adjust(&mut s, Target::Elem(0, 1, 0, 0, 0), 1, true, false, &mut None), Change::Value);
        assert_eq!(toggle_rest(&mut s, Target::Elem(0, 1, 0, 1, 0)), Change::Structure);
        assert_eq!(s.lines[0].nodes[1].code(), "seq 72 72 60 _");
        split(&mut s, Target::Elem(0, 1, 0, 2, 0));
        assert_eq!(s.lines[0].nodes[1].code(), "seq 72 72 60+60 _");
        delete(&mut s, Target::Elem(0, 1, 0, 3, 0));
        assert_eq!(s.lines[0].nodes[1].code(), "seq 72 72 60+60");
        // next node in the category: bd -> sn
        adjust(&mut s, Target::NodeName(0, 2), 1, false, false, &mut None);
        assert_eq!(s.lines[0].nodes[2].code(), "sn 0.2");
        // renaming a line renames its uses
        adjust(&mut s, Target::LineName(0), 1, false, false, &mut None);
        let name = s.lines[0].name.clone();
        assert!(s.code().contains(&format!("mix {name} ")), "{}", s.code());
        let t = place_node(&mut s, Place::NewLine, dict::lookup("sin").unwrap());
        assert_eq!(t, Target::NodeName(4, 0));
        assert!(s.lines[4].name.starts_with('~'));
        set_ref(&mut s, Target::Arg(4, 0, 0), Some("~bass".into()));
        assert_eq!(s.lines[4].nodes[0].code(), "sin ~bass");
    }
}
