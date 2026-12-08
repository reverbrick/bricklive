//! A score: glicol code held as lines of nodes with typed values, so it can be edited
//! token by token and printed back as glicol text. Score files are plain glicol (with a
//! `// bpm 120` comment), so they also run in glicol's web editor.
use crate::dict::{self, Kind, NODES};

#[derive(Clone, Debug, PartialEq)]
pub enum Note { Midi(i32), Rest }

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(f32),
    Ref(String),
    /// steps of a seq; a step with several notes divides its time
    Steps(Vec<Vec<Note>>),
    Refs(Vec<String>),
    Ints(Vec<i32>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// index into dict::NODES, or None for text BrickLive doesn't know (kept as is)
    pub def: Option<usize>,
    pub args: Vec<Val>,
    pub raw: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub name: String, pub nodes: Vec<Node> }

#[derive(Clone, Debug, PartialEq)]
pub struct Score { pub bpm: f32, pub lines: Vec<Line> }

pub const BPM_MIN: f32 = 30.0;
pub const BPM_MAX: f32 = 300.0;

impl Node {
    pub fn new(def: usize) -> Node {
        let args = NODES[def].args.iter().map(|a| default_val(&a.kind)).collect();
        Node { def: Some(def), args, raw: String::new() }
    }
    pub fn name(&self) -> &str { self.def.map_or(self.raw.split_whitespace().next().unwrap_or("?"), |d| NODES[d].name) }

    /// The same node as another kind, keeping numbers that fit the new arguments.
    pub fn retype(&self, def: usize) -> Node {
        let mut n = Node::new(def);
        for (i, a) in NODES[def].args.iter().enumerate() {
            let Some(old) = self.args.get(i) else { break };
            let fits = matches!((&a.kind, old), (Kind::Num { .. }, Val::Num(_)) | (Kind::NumOrRef { .. }, Val::Num(_) | Val::Ref(_))
                | (Kind::Ref, Val::Ref(_)) | (Kind::Refs, Val::Refs(_)) | (Kind::Notes, Val::Steps(_)) | (Kind::Ints, Val::Ints(_)));
            if fits {
                n.args[i] = match (old, a.kind.range()) {
                    (Val::Num(v), Some((lo, hi, _, int))) => Val::Num(if int { v.clamp(lo, hi).round() } else { v.clamp(lo, hi) }),
                    _ => old.clone(),
                };
            }
        }
        n
    }

    pub fn code(&self) -> String {
        let Some(d) = self.def else { return self.raw.clone() };
        let def = &NODES[d];
        let mut s = def.name.to_string();
        for (a, v) in def.args.iter().zip(&self.args) {
            s.push(' ');
            s.push_str(&match v {
                Val::Num(x) => dict::fmt_num(*x, matches!(a.kind, Kind::Num { int: true, .. })),
                Val::Ref(r) => r.clone(),
                Val::Steps(st) => st.iter().map(|step| step_text(step)).collect::<Vec<_>>().join(" "),
                Val::Refs(r) => r.join(" "),
                Val::Ints(v) => v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" "),
            });
        }
        s
    }
}

pub fn note_text(n: &Note) -> String { match n { Note::Midi(m) => m.to_string(), Note::Rest => "_".into() } }

/// A step as glicol text: `60`, `_`, `60_62` (note, rest, note) or `60+62` (two notes:
/// glicol reads `+62` as a second integer, so adjacent notes need no rest between).
pub fn step_text(step: &[Note]) -> String {
    let mut s = String::new();
    for (i, n) in step.iter().enumerate() {
        if i > 0 && matches!((&step[i - 1], n), (Note::Midi(_), Note::Midi(_))) { s.push('+'); }
        s.push_str(&note_text(n));
    }
    s
}

pub fn default_val(k: &Kind) -> Val {
    match k {
        Kind::Num { def, .. } | Kind::NumOrRef { def, .. } => Val::Num(*def),
        Kind::Ref => Val::Ref("~a".into()),
        Kind::Refs => Val::Refs(vec!["~a".into()]),
        Kind::Notes => Val::Steps(vec![vec![Note::Midi(60)], vec![Note::Rest], vec![Note::Midi(67)], vec![Note::Rest]]),
        Kind::Ints => Val::Ints(vec![60, 63, 67, 0]),
    }
}

/// glicol reference / line names: lowercase letters, digits and _, optionally after ~.
fn is_ref(t: &str) -> bool {
    let b = t.strip_prefix('~').unwrap_or(t);
    b.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && b.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

fn parse_step(t: &str) -> Option<Vec<Note>> {
    // a compound like 60_62, _60 or 60+62: digits are a note, each _ a rest
    let mut out = Vec::new();
    let mut digits = String::new();
    let flush = |d: &mut String, out: &mut Vec<Note>| -> Option<()> {
        if !d.is_empty() { out.push(Note::Midi(d.parse().ok()?)); d.clear(); }
        Some(())
    };
    for c in t.chars() {
        match c {
            '0'..='9' => digits.push(c),
            '_' => { flush(&mut digits, &mut out)?; out.push(Note::Rest); }
            '+' => { flush(&mut digits, &mut out)?; }
            _ => return None,
        }
    }
    flush(&mut digits, &mut out)?;
    (!out.is_empty()).then_some(out)
}

/// One node from text; unknown or malformed text is kept as is (shown, not editable).
pub fn parse_node(text: &str) -> Node {
    let text = text.trim();
    let raw = Node { def: None, args: vec![], raw: text.to_string() };
    let toks: Vec<&str> = text.split(|c: char| c == ' ' || c == ',' || c == '|' || c == '\t').filter(|t| !t.is_empty()).collect();
    let Some(d) = toks.first().and_then(|n| dict::lookup(n)) else { return raw };
    let def = &NODES[d];
    let mut args = Vec::new();
    let mut rest = &toks[1..];
    for a in def.args {
        let v = match a.kind {
            Kind::Num { .. } => { let Some(t) = rest.first() else { return raw }; rest = &rest[1..]; match t.parse() { Ok(x) => Val::Num(x), Err(_) => return raw } }
            Kind::NumOrRef { .. } => {
                let Some(t) = rest.first() else { return raw }; rest = &rest[1..];
                if let Ok(x) = t.parse() { Val::Num(x) } else if t.starts_with('~') && is_ref(t) { Val::Ref(t.to_string()) } else { return raw }
            }
            Kind::Ref => { let Some(t) = rest.first().filter(|t| is_ref(t)) else { return raw }; rest = &rest[1..]; Val::Ref(t.to_string()) }
            Kind::Refs => { if rest.is_empty() || !rest.iter().all(|t| is_ref(t)) { return raw } let v = Val::Refs(rest.iter().map(|s| s.to_string()).collect()); rest = &[]; v }
            Kind::Ints => { let Ok(v) = rest.iter().map(|t| t.parse()).collect::<Result<Vec<i32>, _>>() else { return raw }; if v.is_empty() { return raw } rest = &[]; Val::Ints(v) }
            Kind::Notes => { let Some(v) = rest.iter().map(|t| parse_step(t)).collect::<Option<Vec<_>>>() else { return raw }; if v.is_empty() { return raw } rest = &[]; Val::Steps(v) }
        };
        args.push(v);
    }
    if !rest.is_empty() { return raw; }
    Node { def: Some(d), args, raw: String::new() }
}

impl Score {
    pub fn parse(text: &str) -> Score {
        let mut bpm = 120.0;
        let mut joined: Vec<String> = Vec::new();
        for l in text.lines() {
            let t = l.trim();
            if let Some(b) = t.strip_prefix("//").map(str::trim).and_then(|c| c.strip_prefix("bpm")) {
                if let Ok(v) = b.trim().parse::<f32>() { bpm = v.clamp(BPM_MIN, BPM_MAX); }
                continue;
            }
            let t = t.split("//").next().unwrap_or("").trim().trim_end_matches(';').trim();
            if t.is_empty() { continue; }
            // a chain continued on the next line starts with >>
            if t.starts_with(">>") { if let Some(last) = joined.last_mut() { last.push(' '); last.push_str(t); continue; } }
            joined.push(t.to_string());
        }
        let lines = joined.iter().filter_map(|l| {
            let (name, chain) = l.split_once(':')?;
            let name = name.trim();
            if !is_ref(name) { return None; }
            Some(Line { name: name.to_string(), nodes: chain.split(">>").map(parse_node).filter(|n| !n.raw.is_empty() || n.def.is_some()).collect() })
        }).collect();
        Score { bpm, lines }
    }

    /// glicol code for the engine (no comments).
    pub fn code(&self) -> String {
        self.lines.iter().filter(|l| !l.nodes.is_empty())
            .map(|l| format!("{}: {}", l.name, l.nodes.iter().map(Node::code).collect::<Vec<_>>().join(" >> ")))
            .collect::<Vec<_>>().join("\n")
    }
    /// The file text.
    pub fn text(&self) -> String { format!("// bpm {}\n{}\n", dict::fmt_num(self.bpm, true), self.code()) }

    /// Names of reference lines (~name), for picking.
    pub fn refs(&self) -> Vec<String> { self.lines.iter().map(|l| l.name.clone()).filter(|n| n.starts_with('~')).collect() }

    /// A name for a new line: `o` if there is no output line yet, else the next free ~letter.
    pub fn free_name(&self) -> String {
        if !self.lines.iter().any(|l| !l.name.starts_with('~')) { return "o".into(); }
        line_names().into_iter().find(|n| n.starts_with('~') && !self.lines.iter().any(|l| &l.name == n)).unwrap_or_else(|| "~x".into())
    }
}

/// The names a line can be given (cycled with the d-pad): outputs, then references.
pub fn line_names() -> Vec<String> {
    let mut v: Vec<String> = ["o", "out", "o2", "o3"].iter().map(|s| s.to_string()).collect();
    for c in 'a'..='z' { v.push(format!("~{c}")); }
    for w in ["~bass", "~lead", "~drum", "~kick", "~hat", "~snare", "~pad", "~lfo", "~mod", "~env", "~fx", "~amp"] { v.push(w.into()); }
    v
}

pub const DEFAULT: &str = "// bpm 120
~kick: speed 4.0 >> seq 60 _ 60 _ >> bd 0.2
~hat: speed 4.0 >> seq _ 60 _ 60+60 >> hh 0.03 >> mul 0.4
~bass: speed 2.0 >> seq 36 _ 36 39 _ 43 _ 34 >> sawsynth 0.01 0.2 >> lpf 600.0 2.0 >> mul 0.5
o: mix ~kick ~hat ~bass >> plate 0.1 >> mul 0.75
";

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn roundtrip() {
        let s = Score::parse(DEFAULT);
        assert_eq!(s.lines.len(), 4);
        assert!(s.lines.iter().all(|l| l.nodes.iter().all(|n| n.def.is_some())), "{s:?}");
        assert_eq!(Score::parse(&s.text()), s);
        assert_eq!(s.lines[1].nodes[1].args[0], Val::Steps(vec![vec![Note::Rest], vec![Note::Midi(60)], vec![Note::Rest], vec![Note::Midi(60), Note::Midi(60)]]));
        assert_eq!(s.free_name(), "~a");
        // unknown text survives
        let u = Score::parse("o: sin 440 >> meta `x` >> mul 0.1");
        assert_eq!(u.lines[0].nodes[1].def, None);
        assert_eq!(u.code(), "o: sin 440.0 >> meta `x` >> mul 0.1");
        // continued chains and aliases
        let c = Score::parse("// bpm 90\no: saw 110\n  >> rhpf 300 1.0 // hi\n");
        assert_eq!((c.bpm, c.code().as_str()), (90.0, "o: saw 110.0 >> hpf 300.0 1.0"));
    }
    #[test] fn retype_keeps_numbers() {
        let n = parse_node("lpf 800.0 3.0");
        let h = n.retype(dict::lookup("hpf").unwrap());
        assert_eq!(h.code(), "hpf 800.0 3.0");
        let s = n.retype(dict::lookup("sawsynth").unwrap());
        assert_eq!(s.code(), "sawsynth 4.0 3.0"); // clamped to attack's max
    }
}
