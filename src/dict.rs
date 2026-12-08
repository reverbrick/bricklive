//! The dictionary: every glicol node BrickLive can enter, with its arguments. The editor
//! never asks for letters. Node names are picked from this list, and numbers, notes and
//! references are stepped with the d-pad within the ranges given here.
//!
//! Glicol's grammar: `rs/parser/src/glicol.pest` in chaosprint/glicol.

/// What one argument holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A number. `exp`: steps are musical (a semitone, an octave), for frequencies and
    /// times. `int`: whole numbers.
    Num { def: f32, min: f32, max: f32, exp: bool, int: bool },
    /// A number, or a reference to another line (`~mod`), which glicol reads as a signal.
    NumOrRef { def: f32, min: f32, max: f32, exp: bool },
    /// One reference (`balance ~l ~r`).
    Ref,
    /// One or more references (`mix ~a ~b`).
    Refs,
    /// A sequence of steps of MIDI notes and rests (`seq 60 _ 62_64 _`).
    Notes,
    /// A list of whole numbers (`choose 60 62 0`).
    Ints,
}

#[derive(Clone, Copy, Debug)]
pub struct Arg { pub name: &'static str, pub kind: Kind }

#[derive(Clone, Copy, Debug)]
pub struct NodeDef { pub name: &'static str, pub cat: Cat, pub desc: &'static str, pub args: &'static [Arg] }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cat { Source, Sequence, Synth, Drum, Filter, Envelope, Math, Effect, Mix }

impl Cat {
    pub fn name(self) -> &'static str {
        match self {
            Cat::Source => "SOURCE", Cat::Sequence => "SEQUENCE", Cat::Synth => "SYNTH", Cat::Drum => "DRUM",
            Cat::Filter => "FILTER", Cat::Envelope => "ENVELOPE", Cat::Math => "MATH", Cat::Effect => "EFFECT", Cat::Mix => "MIX",
        }
    }
    /// Colour of node names of this category on screen.
    pub fn color(self) -> u32 {
        match self {
            Cat::Source => 0xFF40C8F0, Cat::Sequence => 0xFFF0C040, Cat::Synth => 0xFF60E080, Cat::Drum => 0xFFF07850,
            Cat::Filter => 0xFFB090F0, Cat::Envelope => 0xFFE0A0D0, Cat::Math => 0xFFA8B2BC, Cat::Effect => 0xFF50D0C0,
            Cat::Mix => 0xFFF0F0A0,
        }
    }
}

const fn num(name: &'static str, def: f32, min: f32, max: f32) -> Arg { Arg { name, kind: Kind::Num { def, min, max, exp: false, int: false } } }
const fn exp(name: &'static str, def: f32, min: f32, max: f32) -> Arg { Arg { name, kind: Kind::Num { def, min, max, exp: true, int: false } } }
const fn int(name: &'static str, def: f32, min: f32, max: f32) -> Arg { Arg { name, kind: Kind::Num { def, min, max, exp: false, int: true } } }
const fn sig(name: &'static str, def: f32, min: f32, max: f32) -> Arg { Arg { name, kind: Kind::NumOrRef { def, min, max, exp: false } } }
const fn sige(name: &'static str, def: f32, min: f32, max: f32) -> Arg { Arg { name, kind: Kind::NumOrRef { def, min, max, exp: true } } }
const fn of(name: &'static str, kind: Kind) -> Arg { Arg { name, kind } }

pub static NODES: &[NodeDef] = &[
    NodeDef { name: "sin", cat: Cat::Source, desc: "sine oscillator", args: &[sige("freq", 440.0, 0.1, 20000.0)] },
    NodeDef { name: "saw", cat: Cat::Source, desc: "sawtooth oscillator", args: &[sige("freq", 110.0, 0.1, 20000.0)] },
    NodeDef { name: "squ", cat: Cat::Source, desc: "square oscillator", args: &[sige("freq", 110.0, 0.1, 20000.0)] },
    NodeDef { name: "tri", cat: Cat::Source, desc: "triangle oscillator", args: &[sige("freq", 220.0, 0.1, 20000.0)] },
    NodeDef { name: "noise", cat: Cat::Source, desc: "white noise (seed)", args: &[int("seed", 42.0, 0.0, 999.0)] },
    NodeDef { name: "imp", cat: Cat::Source, desc: "impulses: a click train at freq", args: &[exp("freq", 2.0, 0.1, 100.0)] },
    NodeDef { name: "sig", cat: Cat::Source, desc: "a constant signal", args: &[num("value", 1.0, -1000.0, 1000.0)] },

    NodeDef { name: "seq", cat: Cat::Sequence, desc: "steps of midi notes per bar; _ rests; feed a synth or drum", args: &[of("steps", Kind::Notes)] },
    NodeDef { name: "speed", cat: Cat::Sequence, desc: "speed of the seq after it (2 = twice as fast)", args: &[num("rate", 2.0, 0.125, 16.0)] },
    NodeDef { name: "choose", cat: Cat::Sequence, desc: "picks one of these notes at random; 0 rests", args: &[of("notes", Kind::Ints)] },

    NodeDef { name: "sawsynth", cat: Cat::Synth, desc: "saw synth played by a seq", args: &[exp("attack", 0.01, 0.001, 4.0), exp("decay", 0.1, 0.001, 8.0)] },
    NodeDef { name: "squsynth", cat: Cat::Synth, desc: "square synth played by a seq", args: &[exp("attack", 0.01, 0.001, 4.0), exp("decay", 0.1, 0.001, 8.0)] },
    NodeDef { name: "trisynth", cat: Cat::Synth, desc: "triangle synth played by a seq", args: &[exp("attack", 0.01, 0.001, 4.0), exp("decay", 0.1, 0.001, 8.0)] },

    NodeDef { name: "bd", cat: Cat::Drum, desc: "bass drum, triggered by a seq", args: &[exp("decay", 0.3, 0.01, 4.0)] },
    NodeDef { name: "sn", cat: Cat::Drum, desc: "snare drum, triggered by a seq", args: &[exp("decay", 0.15, 0.01, 4.0)] },
    NodeDef { name: "hh", cat: Cat::Drum, desc: "hi-hat, triggered by a seq", args: &[exp("decay", 0.05, 0.005, 2.0)] },

    NodeDef { name: "lpf", cat: Cat::Filter, desc: "resonant low-pass filter", args: &[sige("cutoff", 1000.0, 20.0, 20000.0), num("q", 1.0, 0.1, 10.0)] },
    NodeDef { name: "hpf", cat: Cat::Filter, desc: "resonant high-pass filter", args: &[sige("cutoff", 300.0, 20.0, 20000.0), num("q", 1.0, 0.1, 10.0)] },
    NodeDef { name: "onepole", cat: Cat::Filter, desc: "one-pole smoothing filter", args: &[sig("rate", 0.9, 0.0, 0.999)] },

    NodeDef { name: "envperc", cat: Cat::Envelope, desc: "percussive envelope, triggered by imp", args: &[exp("attack", 0.001, 0.0005, 4.0), exp("decay", 0.2, 0.001, 8.0)] },
    NodeDef { name: "adsr", cat: Cat::Envelope, desc: "attack decay sustain release", args: &[exp("attack", 0.01, 0.001, 4.0), exp("decay", 0.1, 0.001, 4.0), num("sustain", 0.5, 0.0, 1.0), exp("release", 0.3, 0.001, 8.0)] },

    NodeDef { name: "mul", cat: Cat::Math, desc: "multiply: volume, or a signal (~lfo)", args: &[sig("by", 0.5, -100.0, 100.0)] },
    NodeDef { name: "add", cat: Cat::Math, desc: "add a number or a signal", args: &[sig("value", 0.0, -1000.0, 1000.0)] },

    NodeDef { name: "plate", cat: Cat::Effect, desc: "plate reverb (mix)", args: &[num("mix", 0.1, 0.0, 1.0)] },
    NodeDef { name: "delayms", cat: Cat::Effect, desc: "delay in milliseconds", args: &[sige("ms", 250.0, 1.0, 4000.0)] },
    NodeDef { name: "delayn", cat: Cat::Effect, desc: "delay in samples", args: &[int("samples", 480.0, 1.0, 96000.0)] },
    NodeDef { name: "apfmsgain", cat: Cat::Effect, desc: "all-pass filter (delay ms, gain)", args: &[sige("ms", 10.0, 0.1, 1000.0), num("gain", 0.5, 0.0, 0.99)] },
    NodeDef { name: "pan", cat: Cat::Effect, desc: "stereo position, -1 left to 1 right", args: &[sig("pos", 0.0, -1.0, 1.0)] },

    NodeDef { name: "mix", cat: Cat::Mix, desc: "sum of other lines", args: &[of("lines", Kind::Refs)] },
    NodeDef { name: "balance", cat: Cat::Mix, desc: "left line and right line as stereo", args: &[of("left", Kind::Ref), of("right", Kind::Ref)] },
];

/// Other names glicol accepts for the same node.
pub fn lookup(name: &str) -> Option<usize> {
    let name = match name { "rhpf" => "hpf", "noiz" => "noise", "constsig" | "const_sig" => "sig", "apfgain" => "apfmsgain", n => n };
    NODES.iter().position(|n| n.name == name)
}

impl Kind {
    pub fn range(&self) -> Option<(f32, f32, bool, bool)> {
        match *self {
            Kind::Num { min, max, exp, int, .. } => Some((min, max, exp, int)),
            Kind::NumOrRef { min, max, exp, .. } => Some((min, max, exp, false)),
            _ => None,
        }
    }
}

/// Frequencies step by pitch, everything else by digits.
pub fn is_pitch(a: &Arg) -> bool { matches!(a.name, "freq" | "cutoff") }

/// Decimals the number shows (0.125: 3, 0.4: 1, 40.0: 0).
pub fn decimals(v: f32) -> u32 {
    let s = fmt_num(v, false);
    match s.split_once('.') { Some((_, "0")) | None => 0, Some((_, f)) => f.len() as u32 }
}

/// The most decimals `tidy` keeps at this size.
fn max_decimals(v: f32) -> u32 {
    let a = v.abs();
    if a >= 1000.0 { 0 } else if a >= 100.0 { 1 } else if a >= 10.0 { 2 } else { 3 }
}

/// The digit a step changes when the cursor arrives on `v`: its last shown digit,
/// or for zero the default's.
pub fn precision(v: f32, a: &Arg) -> u32 {
    let def = match a.kind { Kind::Num { def, .. } | Kind::NumOrRef { def, .. } => def, _ => 0.0 };
    decimals(if v == 0.0 { def } else { v })
}

/// Step a number. Whole numbers move by 1 (big: 10). Frequencies move a semitone
/// (big: an octave; fine: a tenth of one). Other numbers turn one digit: the one
/// `dec` places after the point (small), or the one before it (big), so 0.125 moves
/// by 0.001 and 0.01. Crossing zero stops at zero.
pub fn step(v: f32, a: &Arg, d: i32, big: bool, fine: bool, dec: u32) -> f32 {
    let Some((min, max, exp, int)) = a.kind.range() else { return v };
    let d = d as f32;
    let out = if int {
        v.round() + d * if big { 10.0 } else { 1.0 }
    } else if exp && is_pitch(a) {
        let semis = if big { 12.0 } else if fine { 0.1 } else { 1.0 };
        let base = if v.abs() < min.max(1e-6) { min.max(1e-6) } else { v };
        base * 2f32.powf(d * semis / 12.0)
    } else {
        let unit = 10f32.powi(-(dec as i32));
        let out = v + d * if big { unit * 10.0 } else { unit };
        let out = (out / unit).round() * unit;
        if v != 0.0 && out != 0.0 && (out > 0.0) != (v > 0.0) { 0.0 } else { out }
    };
    let out = out.clamp(min, max);
    if int { out.round() } else { tidy(out) }
}

/// The digit to step: what the value shows, kept while the cursor stays on it (so
/// 0.129 + 0.001 = 0.13 still moves by 0.001), one more with X held.
pub fn step_digit(v: f32, a: &Arg, kept: Option<u32>, fine: bool) -> u32 {
    let d = precision(v, a).max(kept.unwrap_or(0)) + fine as u32;
    d.min(max_decimals(v))
}

/// Round to a precision that suits the size, so stepped numbers stay readable.
pub fn tidy(v: f32) -> f32 {
    let a = v.abs();
    let p = if a >= 1000.0 { 1.0 } else if a >= 100.0 { 10.0 } else if a >= 10.0 { 100.0 } else { 1000.0 };
    (v * p).round() / p
}

/// A number as glicol text: integers stay integers, others get a point.
pub fn fmt_num(v: f32, int: bool) -> String {
    if int { return format!("{}", v.round() as i64); }
    let s = format!("{:.3}", tidy(v));
    let s = s.trim_end_matches('0');
    if s.ends_with('.') { format!("{s}0") } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn steps() {
        let arg = |n: &str, i: usize| NODES[lookup(n).unwrap()].args[i];
        let st = |v: f32, a: &Arg, d: i32, big: bool| step(v, a, d, big, false, step_digit(v, a, None, false));
        let f = arg("lpf", 0);
        assert_eq!(step(1000.0, &f, 12, false, false, 0), 2000.0); // 12 semitones
        assert_eq!(step(1000.0, &f, 1, true, false, 0), 2000.0); // an octave
        assert_eq!(step(19000.0, &f, 1, true, false, 0), 20000.0); // clamped
        let decay = arg("sawsynth", 1);
        assert_eq!(st(0.125, &decay, 1, false), 0.126); // the last digit
        assert_eq!(st(0.125, &decay, -1, true), 0.115); // the one before
        assert_eq!(step(0.129, &decay, 1, false, false, step_digit(0.129, &decay, None, false)), 0.13);
        assert_eq!(step(0.13, &decay, 1, false, false, step_digit(0.13, &decay, Some(3), false)), 0.131); // kept
        assert_eq!(step_digit(0.4, &decay, None, true), 2); // X: one digit finer
        let by = arg("mul", 0);
        let mut v = 0.4;
        for _ in 0..4 { v = st(v, &by, -1, false); }
        assert_eq!(v, 0.0); // 0.4 -> 0.3 -> 0.2 -> 0.1 -> 0.0
        assert_eq!(st(0.05, &by, -1, true), 0.0); // stops at zero
        assert_eq!(st(0.0, &by, 1, false), 0.1); // zero steps like the default (0.5)
        assert_eq!(st(40.0, &by, 1, false), 41.0);
        assert_eq!(st(40.0, &by, 1, true), 50.0);
        assert_eq!(st(250.0, &arg("delayms", 0), 1, false), 251.0);
        assert_eq!(st(1.0, &arg("lpf", 1), 1, false), 2.0);
        assert_eq!(step(1.0, &arg("lpf", 1), 1, false, false, step_digit(1.0, &arg("lpf", 1), None, true)), 1.1);
        let seed = arg("noise", 0);
        assert_eq!(st(42.0, &seed, -1, true), 32.0);
        assert_eq!(fmt_num(440.0, false), "440.0");
        assert_eq!(fmt_num(0.0123, false), "0.012");
        assert_eq!(fmt_num(-0.5, false), "-0.5");
        assert_eq!(fmt_num(7.0, true), "7");
        assert_eq!(lookup("rhpf"), lookup("hpf"));
    }
}
