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

/// The fine step of an argument (A + left/right). Coarse (A + up/down) is always
/// ten times it, and holding X makes either a hundred times bigger. Fixed per
/// argument, so a number always moves the same way whatever it shows.
pub fn fine_step(a: &Arg) -> f32 {
    let Some((_, max, _, int)) = a.kind.range() else { return 0.0 };
    if int { return 1.0; }
    match a.name {
        "freq" => 0.01,
        "cutoff" | "ms" => 0.1,
        "attack" | "decay" | "release" => 0.001,
        "rate" if max < 1.0 => 0.001, // onepole
        _ => 0.01,
    }
}

/// Step a number by its fine step (`big`: coarse; `fast`: X held). Crossing zero
/// stops at zero.
pub fn step(v: f32, a: &Arg, d: i32, big: bool, fast: bool) -> f32 {
    let Some((min, max, _, int)) = a.kind.range() else { return v };
    let s = fine_step(a) * if big { 10.0 } else { 1.0 } * if fast { 100.0 } else { 1.0 };
    let out = v + d as f32 * s;
    let out = if v != 0.0 && out != 0.0 && (out > 0.0) != (v > 0.0) { 0.0 } else { out };
    let out = out.clamp(min, max);
    if int { out.round() } else { tidy(out) }
}

/// The steps as the help line shows them: "STEP 0.01/0.1  X 1/10".
pub fn step_text(a: &Arg) -> String {
    let f = fine_step(a);
    if f == 0.0 { return String::new(); }
    let n = |x: f32| fmt_num(x, x >= 1.0);
    format!("STEP {}/{}  X {}/{}", n(f), n(f * 10.0), n(f * 100.0), n(f * 1000.0))
}

/// Round to the finest step (0.001), so stepped numbers stay exact.
pub fn tidy(v: f32) -> f32 { (v * 1000.0).round() / 1000.0 }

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
        let freq = arg("sin", 0);
        assert_eq!(step(440.0, &freq, 1, false, false), 440.01);
        assert_eq!(step(440.0, &freq, 1, true, false), 440.1);
        assert_eq!(step(440.0, &freq, 1, false, true), 441.0);
        assert_eq!(step(440.0, &freq, -1, true, true), 430.0);
        assert_eq!(step(0.25, &freq, 1, false, false), 0.26); // an LFO
        let cut = arg("lpf", 0);
        assert_eq!(step(4400.0, &cut, 1, false, false), 4400.1); // not rounded away
        assert_eq!(step(4400.0, &cut, 1, true, true), 4500.0);
        assert_eq!(step(19990.0, &cut, 1, true, true), 20000.0); // clamped
        let decay = arg("sawsynth", 1);
        assert_eq!(step(0.125, &decay, 1, false, false), 0.126);
        assert_eq!(step(0.125, &decay, -1, true, false), 0.115);
        assert_eq!(step(0.129, &decay, 1, false, false), 0.13);
        assert_eq!(step(0.13, &decay, 1, false, false), 0.131); // the same step on
        let by = arg("mul", 0);
        let mut v = 0.4;
        for _ in 0..4 { v = step(v, &by, -1, true, false); }
        assert_eq!(v, 0.0); // 0.4 -> 0.3 -> 0.2 -> 0.1 -> 0.0
        assert_eq!(step(0.05, &by, -1, true, false), 0.0); // stops at zero
        assert_eq!(step(0.0, &by, 1, true, false), 0.1);
        assert_eq!(step(0.4, &by, 1, false, false), 0.41);
        assert_eq!(step(40.0, &by, 1, false, false), 40.01);
        assert_eq!(step(250.0, &arg("delayms", 0), 1, false, false), 250.1);
        assert_eq!(step(0.9, &arg("onepole", 0), 1, false, false), 0.901);
        let seed = arg("noise", 0);
        assert_eq!(step(42.0, &seed, -1, true, false), 32.0);
        assert_eq!(step_text(&freq), "STEP 0.01/0.1  X 1/10");
        assert_eq!(step_text(&decay), "STEP 0.001/0.01  X 0.1/1");
        assert_eq!(fmt_num(440.0, false), "440.0");
        assert_eq!(fmt_num(0.0123, false), "0.012");
        assert_eq!(fmt_num(-0.5, false), "-0.5");
        assert_eq!(fmt_num(7.0, true), "7");
        assert_eq!(lookup("rhpf"), lookup("hpf"));
    }
}
