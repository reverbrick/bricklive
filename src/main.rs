//! BrickLive: a glicol livecoding instrument for the TrimUI Brick. The score is glicol
//! code, entered from a dictionary of nodes and stepped with the d-pad, so nothing is
//! typed letter by letter. glicol (Rust) renders the audio straight to the codec.
//!
//!   bricklive [--dir BUNDLE] [--device hw:0,0] [--periods 3]   the editor (on the Brick)
//!   bricklive --check FILE                                      does glicol accept the score?
//!   bricklive --bench FILE [SECONDS]                            DSP time of a score
mod audio;
mod browser;
mod dict;
mod editor;
mod fb;
mod font;
mod input;
mod score;

use editor::{Change, Cursor, Place, Row, Target};
use score::Score;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SCALE: f32 = 3.5;
const SMALL: f32 = 2.5; // help line, meter, panel text
const CW: usize = 21; // character advance at SCALE
const X0: usize = 12;
const HEAD_H: usize = 56;
const ROW_H: usize = 40;
const ROWS_Y: usize = 60;
const HELP_Y: usize = 700;
const VIS: usize = (HELP_Y - ROWS_Y) / ROW_H;
const COLS: usize = (1024 - 2 * X0) / CW;
const ROWS_PER_FRAME: usize = 6;

const BG: u32 = 0xFF0E1013;
const HEAD_BG: u32 = 0xFF15181C;
const CYAN: u32 = 0xFF40C8F0;
const GREEN: u32 = 0xFF40D070;
const YELLOW: u32 = 0xFFF0C040;
const RED: u32 = 0xFFF05050;
const DIM: u32 = editor::DIM;
const TEXT: u32 = editor::TEXT;

const DPAD_DELAY: Duration = Duration::from_millis(350);
const DPAD_REPEAT: Duration = Duration::from_millis(80);
const LIVE_SEND: Duration = Duration::from_millis(40);

enum Ev { Pad(u16, i32), Done(Result<(), String>), AudioFailed(String) }

#[derive(Clone, Debug, PartialEq)]
enum Pick { Node(usize), Ref(String), Number, File(PathBuf), NewFile }

#[derive(Clone, Copy, Debug, PartialEq)]
enum For { Node(Place), Ref(Target), File }

struct Lister { list: browser::List, items: Vec<Pick>, purpose: For, title: String }

struct App {
    score: Score,
    dir: PathBuf,
    path: PathBuf,
    rows: Vec<Row>,
    cur: Cursor,
    top: usize,
    /// the code (and bpm) the engine plays; None = stopped
    playing: Option<(String, f32)>,
    sent: Option<String>,
    error: Option<String>,
    live_due: Option<Instant>,
    last_send: Instant,
    tx: Sender<audio::Cmd>,
    meter: Arc<audio::Meter>,
    lister: Option<Lister>,
    drawn: Vec<Option<Vec<(usize, String, u32, bool)>>>,
    head_drawn: String,
    help_drawn: String,
    gap_dirty: bool,
    /// the digit numbers step by on the cell being changed
    digit: Option<(Target, u32)>,
    held: Held,
    dpad: Option<(u16, Instant)>,
    hw_vol: Option<i32>,
}

#[derive(Default)]
struct Held { a: bool, b: bool, x: bool, sel: bool, a_used: bool, sel_used: bool }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    if let Some(f) = opt("--check") {
        let s = Score::parse(&std::fs::read_to_string(&f).unwrap_or_else(|e| die(&format!("{f}: {e}"))));
        match check(&s.code()) { Ok(()) => println!("{f}: ok ({} lines)", s.lines.len()), Err(e) => die(&format!("{f}: {e}")) }
        return;
    }
    if let Some(f) = opt("--bench") {
        let s = Score::parse(&std::fs::read_to_string(&f).unwrap_or_else(|e| die(&format!("{f}: {e}"))));
        let secs = args.iter().position(|a| a == "--bench").and_then(|i| args.get(i + 2)).and_then(|v| v.parse().ok()).unwrap_or(10.0);
        match audio::bench(&s.code(), secs) { Ok(r) => println!("{f}: {r}"), Err(e) => die(&e) }
        return;
    }
    let bundle = opt("--dir").map(PathBuf::from).unwrap_or_else(|| {
        std::env::current_exe().ok().and_then(|p| Some(p.parent()?.parent()?.to_path_buf())).unwrap_or_else(|| PathBuf::from("."))
    });
    let device = opt("--device").unwrap_or_else(|| "hw:0,0".into());
    let periods: u32 = opt("--periods").and_then(|v| v.parse().ok()).unwrap_or(3);
    run(&bundle, &device, periods);
}

fn die(msg: &str) -> ! { eprintln!("{msg}"); std::process::exit(1) }

/// Does glicol build this code?
fn check(code: &str) -> Result<(), String> {
    let mut e = glicol::Engine::<{ audio::BLOCK }>::new();
    e.set_sr(audio::RATE as usize);
    e.update_with_code(code).map_err(|e| e.to_string())
}

fn run(bundle: &Path, device: &str, periods: u32) {
    let dir = bundle.join("scores");
    let _ = std::fs::create_dir_all(&dir);
    // example scores from the bundle, copied once (deploys never overwrite your scores)
    for e in std::fs::read_dir(bundle.join("examples")).into_iter().flatten().flatten() {
        let to = dir.join(e.file_name());
        if e.path().extension().is_some_and(|x| x == "glicol") && !to.exists() { let _ = std::fs::copy(e.path(), to); }
    }
    let demo = dir.join("demo.glicol");
    if !demo.exists() { let _ = std::fs::write(&demo, score::DEFAULT); }
    let path = std::fs::read_to_string(dir.join("last.txt")).ok().map(|n| dir.join(n.trim())).filter(|p| p.exists()).unwrap_or(demo);

    let (ev_tx, ev_rx) = mpsc::channel::<Ev>();
    let (cmd_tx, cmd_rx) = mpsc::channel::<audio::Cmd>();
    let meter = Arc::new(audio::Meter::default());
    {
        let (done_tx, done_rx) = mpsc::channel();
        let ev = ev_tx.clone();
        std::thread::spawn(move || { for r in done_rx { if ev.send(Ev::Done(r)).is_err() { break } } });
        let (ev, m, dev) = (ev_tx.clone(), meter.clone(), device.to_string());
        std::thread::Builder::new().name("audio".into()).spawn(move || {
            if let Err(e) = audio::run(cmd_rx, done_tx, m, &dev, periods) { eprintln!("audio: {e}"); let _ = ev.send(Ev::AudioFailed(e)); }
        }).unwrap();
    }
    for (name, filter_vol) in [("TRIMUI Player1", false), ("sunxi-keyboard", true)] {
        let path = input::find(name).or_else(|| (!filter_vol).then(|| "/dev/input/event3".into()));
        let Some(path) = path else { continue };
        let tx = ev_tx.clone();
        std::thread::spawn(move || {
            let r = input::run(&path, |c, v| {
                if !filter_vol || c == input::KEY_VOLUMEUP || c == input::KEY_VOLUMEDOWN { let _ = tx.send(Ev::Pad(c, v)); }
            });
            if let Err(e) = r { eprintln!("buttons: {path}: {e}"); }
        });
    }
    let mut fb = fb::Fb::open().unwrap_or_else(|e| die(&format!("framebuffer: {e}")));
    fb.rect(0, 0, fb.w, fb.h, BG);
    let mut app = App::new(dir, path, cmd_tx, meter);
    app.hw_vol = read_hw_volume();
    app.main_loop(&ev_rx, &mut fb);
    app.save();
    fb.rect(0, 0, fb.w, fb.h, 0xFF000000);
    fb.flush();
}

impl App {
    fn new(dir: PathBuf, path: PathBuf, tx: Sender<audio::Cmd>, meter: Arc<audio::Meter>) -> App {
        let score = load(&path);
        let mut a = App {
            score, dir, path, rows: vec![], cur: Cursor::default(), top: 0, playing: None, sent: None, error: None,
            live_due: None, last_send: Instant::now(), tx, meter, lister: None, drawn: vec![None; VIS], head_drawn: String::new(),
            help_drawn: String::new(), gap_dirty: true, digit: None, held: Held::default(), dpad: None, hw_vol: None,
        };
        a.relayout(None);
        a
    }

    fn relayout(&mut self, go: Option<Target>) {
        self.rows = editor::layout(&self.score, COLS);
        if let Some(t) = go { self.cur.goto(&self.rows, t); }
        self.cur.fix(&self.rows);
        self.scroll();
    }
    fn scroll(&mut self) {
        let r = self.cur.row;
        if r < self.top || r >= self.top + VIS {
            self.top = r.saturating_sub(VIS / 2).min(self.rows.len().saturating_sub(VIS));
        }
    }
    fn target(&self) -> Option<Target> { self.cur.target(&self.rows) }

    // ---- running ----
    fn code(&self) -> String { self.score.code() }
    fn status(&self) -> (&'static str, u32) {
        if self.error.is_some() { return ("ERROR", RED); }
        match &self.playing {
            None => ("STOPPED", DIM),
            Some((c, b)) if *c == self.code() && *b == self.score.bpm => ("LIVE", GREEN),
            Some(_) => ("EDITED", YELLOW),
        }
    }
    fn send(&mut self, code: String) {
        self.sent = Some(code.clone());
        let _ = self.tx.send(audio::Cmd::Bpm(self.score.bpm));
        let _ = self.tx.send(audio::Cmd::Code(code));
        self.last_send = Instant::now();
        self.live_due = None;
    }
    /// START: run the score, or stop if it is already playing unchanged.
    fn run_or_stop(&mut self) {
        if self.status().0 == "LIVE" { self.send(String::new()); } else { self.error = None; self.send(self.code()); self.save(); }
    }
    fn on_done(&mut self, r: Result<(), String>) {
        let code = self.sent.take().unwrap_or_default();
        match r {
            Ok(()) => { self.error = None; self.playing = (!code.is_empty()).then(|| (code, self.score.bpm)); }
            Err(e) => self.error = Some(short_error(&e)),
        }
    }
    /// After an edit: values change the sound at once while it is live; structure waits for START.
    fn changed(&mut self, c: Change, was_live: bool, go: Option<Target>) {
        if c == Change::None { return; }
        self.relayout(go);
        if c == Change::Value && was_live { self.live_due = Some(self.last_send + LIVE_SEND); }
    }

    // ---- files ----
    fn save(&self) {
        let text = self.score.text();
        if std::fs::read_to_string(&self.path).ok().as_deref() != Some(&text) { let _ = write_atomic(&self.path, &text); }
        if let Some(n) = self.path.file_name() { let _ = write_atomic(&self.dir.join("last.txt"), &n.to_string_lossy()); }
    }
    fn files(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "glicol")).collect();
        v.sort();
        v
    }
    fn open_file(&mut self, p: PathBuf) {
        self.save();
        self.score = load(&p);
        self.path = p;
        self.cur = Cursor::default();
        self.top = 0;
        self.error = None;
        self.relayout(None);
        self.save();
    }
    fn new_file(&mut self) {
        let n = (1..1000).map(|i| self.dir.join(format!("score-{i:02}.glicol"))).find(|p| !p.exists()).unwrap();
        let _ = write_atomic(&n, "// bpm 120\no: saw 110.0 >> lpf 800.0 1.0 >> mul 0.2\n");
        self.open_file(n);
    }
    fn step_file(&mut self, d: isize) {
        let f = self.files();
        if f.is_empty() { return; }
        let i = f.iter().position(|p| *p == self.path).map_or(0, |i| (i as isize + d).rem_euclid(f.len() as isize) as usize);
        self.open_file(f[i].clone());
    }

    // ---- lists ----
    fn open_list(&mut self, title: &str, items: Vec<(Pick, browser::Item)>, sel: usize, purpose: For) {
        let (picks, its): (Vec<_>, Vec<_>) = items.into_iter().unzip();
        let rows = (HELP_Y + 60 - HEAD_H) / browser::ROW_H;
        self.lister = Some(Lister { list: browser::List::new(its, sel, rows * browser::ROW_H), items: picks, purpose, title: title.into() });
        self.head_drawn.clear();
        self.help_drawn.clear();
    }
    fn close_list(&mut self) {
        self.lister = None;
        self.drawn = vec![None; VIS];
        self.head_drawn.clear();
        self.help_drawn.clear();
        self.gap_dirty = true;
    }
    fn pick_node(&mut self, place: Place, cur: Option<usize>) {
        let items = dict::NODES.iter().enumerate()
            .map(|(i, n)| (Pick::Node(i), browser::Item { label: n.name.into(), note: n.cat.name().into(), tag: None })).collect();
        self.open_list("DICTIONARY", items, cur.unwrap_or(0), For::Node(place));
    }
    fn pick_ref(&mut self, t: Target, number: bool) {
        let mut items: Vec<(Pick, browser::Item)> = self.score.refs().into_iter()
            .map(|r| (Pick::Ref(r.clone()), browser::Item { label: r, note: String::new(), tag: None })).collect();
        if number { items.insert(0, (Pick::Number, browser::Item { label: "A NUMBER".into(), note: String::new(), tag: None })); }
        if items.is_empty() { self.error = Some("NO ~LINES YET: ADD A LINE AND NAME IT ~...".into()); return; }
        self.open_list("LINES", items, 0, For::Ref(t));
    }
    fn pick_file(&mut self) {
        self.save();
        let files = self.files();
        let sel = files.iter().position(|p| *p == self.path).unwrap_or(0);
        let mut items: Vec<(Pick, browser::Item)> = files.into_iter().map(|p| {
            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let tag = (p == self.path).then(|| ("OPEN".to_string(), GREEN));
            (Pick::File(p), browser::Item { label: name, note: String::new(), tag })
        }).collect();
        items.push((Pick::NewFile, browser::Item { label: "+ NEW SCORE".into(), note: String::new(), tag: None }));
        self.open_list("SCORES", items, sel, For::File);
    }
    fn chose(&mut self) {
        let Some(l) = self.lister.take() else { return };
        let pick = l.items[l.list.sel].clone();
        self.close_list();
        let was_live = self.status().0 == "LIVE";
        match (l.purpose, pick) {
            (For::Node(place), Pick::Node(d)) => { let t = editor::place_node(&mut self.score, place, d); self.changed(Change::Structure, was_live, Some(t)); }
            (For::Ref(t), Pick::Ref(r)) => { let c = editor::set_ref(&mut self.score, t, Some(r)); self.changed(c, was_live, Some(t)); }
            (For::Ref(t), Pick::Number) => { let c = editor::set_ref(&mut self.score, t, None); self.changed(c, was_live, Some(t)); }
            (For::File, Pick::File(p)) => { if p != self.path { self.open_file(p) } }
            (For::File, Pick::NewFile) => self.new_file(),
            _ => {}
        }
    }

    // ---- input ----
    fn on_pad(&mut self, code: u16, v: i32) -> bool {
        use input::*;
        let down = v != 0;
        match code {
            KEY_VOLUMEUP | KEY_VOLUMEDOWN if down => {
                let raw = self.hw_vol.unwrap_or(20);
                let raw = (raw + if code == KEY_VOLUMEUP { -3 } else { 3 }).clamp(0, 63);
                self.hw_vol = Some(raw);
                apply_hw_volume(raw);
                return false;
            }
            DPAD_UP | DPAD_DOWN | DPAD_LEFT | DPAD_RIGHT => {
                if down { self.dpad = Some((code, Instant::now() + DPAD_DELAY)); self.dir_key(code); }
                else if self.dpad.is_some_and(|(c, _)| c == code) { self.dpad = None; }
                return false;
            }
            BTN_SELECT => { self.held.sel = down; if down { self.held.sel_used = false; } }
            BTN_A => self.held.a = down,
            BTN_B => self.held.b = down,
            BTN_X => self.held.x = down,
            _ => {}
        }
        if self.lister.is_some() {
            match (code, down) {
                (BTN_A, true) => self.chose(),
                (BTN_B, true) | (BTN_SELECT, true) => { self.held.sel_used = true; self.close_list(); }
                (BTN_L1, true) => { self.lister.as_mut().unwrap().list.page(-1); }
                (BTN_R1, true) => { self.lister.as_mut().unwrap().list.page(1); }
                _ => {}
            }
            return false;
        }
        let t = self.target();
        let was_live = self.status().0 == "LIVE";
        match (code, down) {
            (BTN_START, true) => {
                if self.held.sel { return true; } // SELECT + START: quit
                self.run_or_stop();
            }
            (BTN_A, true) => {
                self.held.a_used = false;
                if self.held.b {
                    // B + A: delete
                    self.held.a_used = true;
                    if let Some(t) = t { let c = editor::delete(&mut self.score, t); self.changed(c, was_live, None); }
                } else if self.held.sel {
                    self.held.a_used = true;
                    self.held.sel_used = true;
                    match t {
                        Some(Target::NodeName(l, n)) => self.pick_node(Place::Insert(l, n), None),
                        Some(e @ Target::Elem(..)) => { let (c, go) = editor::split(&mut self.score, e); self.changed(c, was_live, go); }
                        _ => {}
                    }
                }
            }
            (BTN_A, false) if !self.held.a_used => self.tap(t, was_live),
            (BTN_SELECT, false) if !self.held.sel_used => self.pick_file(),
            (BTN_L1, true) => self.step_file(-1),
            (BTN_R1, true) => self.step_file(1),
            _ => {}
        }
        false
    }

    /// A pressed and released on its own.
    fn tap(&mut self, t: Option<Target>, was_live: bool) {
        let Some(t) = t else { return };
        match t {
            Target::NodeName(l, n) => { let d = self.score.lines[l].nodes[n].def; self.pick_node(Place::Replace(l, n), d) }
            Target::AddNode(l) => { let n = self.score.lines[l].nodes.len(); self.pick_node(Place::Insert(l, n), None) }
            Target::AddLine => self.pick_node(Place::NewLine, None),
            Target::Arg(l, n, a) => {
                let Some(d) = self.score.lines[l].nodes[n].def else { return };
                match dict::NODES[d].args[a].kind {
                    dict::Kind::NumOrRef { .. } => self.pick_ref(t, true),
                    dict::Kind::Ref => self.pick_ref(t, false),
                    _ => {}
                }
            }
            Target::Elem(l, n, a, ..) => match &self.score.lines[l].nodes[n].args[a] {
                score::Val::Steps(_) => { let c = editor::toggle_rest(&mut self.score, t); self.changed(c, was_live, Some(t)); }
                score::Val::Refs(_) => self.pick_ref(t, false),
                _ => {}
            },
            Target::AddElem(..) => { let (c, go) = editor::add_elem(&mut self.score, t); self.changed(c, was_live, go); }
            _ => {}
        }
    }

    fn dir_key(&mut self, code: u16) {
        use input::*;
        let (dx, dy) = match code { DPAD_LEFT => (-1, 0), DPAD_RIGHT => (1, 0), DPAD_UP => (0, -1), _ => (0, 1) };
        if let Some(l) = &mut self.lister {
            if dy != 0 { l.list.step(dy); } else { l.list.page(dx); }
            return;
        }
        if self.held.a {
            // A held: change the value (left/right small, up/down big)
            self.held.a_used = true;
            let Some(t) = self.target() else { return };
            let was_live = self.status().0 == "LIVE";
            let (d, big) = if dx != 0 { (dx as i32, false) } else { (-dy as i32, true) };
            let c = editor::adjust(&mut self.score, t, d, big, self.held.x, &mut self.digit);
            if t == Target::Bpm && c != Change::None && self.playing.is_some() {
                let _ = self.tx.send(audio::Cmd::Bpm(self.score.bpm));
                if let Some(p) = &mut self.playing { if was_live { p.1 = self.score.bpm; } }
            }
            self.changed(c, was_live, Some(t));
            return;
        }
        if dx != 0 { self.cur.horiz(&self.rows, dx); } else { self.cur.vert(&self.rows, dy); }
        self.scroll();
    }

    fn main_loop(&mut self, rx: &Receiver<Ev>, fb: &mut fb::Fb) {
        loop {
            let first = rx.recv_timeout(Duration::from_millis(16));
            for ev in first.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) {
                match ev {
                    Ev::Pad(c, v) => { if self.on_pad(c, v) { return; } }
                    Ev::Done(r) => self.on_done(r),
                    Ev::AudioFailed(e) => self.error = Some(format!("AUDIO: {e}")),
                }
            }
            if let Some((c, at)) = self.dpad {
                if Instant::now() >= at { self.dpad = Some((c, at + DPAD_REPEAT)); self.dir_key(c); }
            }
            if self.live_due.is_some_and(|t| Instant::now() >= t) && self.sent.is_none() { self.send(self.code()); }
            self.draw(fb);
            fb.flush();
        }
    }

    // ---- drawing ----
    fn draw(&mut self, fb: &mut fb::Fb) {
        let head = self.head_text();
        if head != self.head_drawn {
            fb.rect(0, 0, fb.w, HEAD_H, HEAD_BG);
            let (title, file, status, scol, meter) = self.head_parts();
            fb.text(X0, 16, SCALE, GREEN, &title);
            fb.text(X0 + 11 * CW, 16, SCALE, TEXT, &file);
            fb.text(X0 + 26 * CW, 16, SCALE, scol, status);
            fb.text(fb.w - X0 - meter.len() * 15, 20, SMALL, DIM, &meter);
            self.head_drawn = head;
            return; // one region per frame
        }
        if let Some(l) = &mut self.lister {
            if l.list.needs_rows() {
                l.list.draw_rows(fb, 0, HEAD_H, browser::LIST_W, 3);
            } else if l.list.panel_dirty {
                l.list.panel_dirty = false;
                let x = browser::LIST_W;
                fb.rect(x, HEAD_H, fb.w - x, fb.h - HEAD_H, BG);
                let rows_end = HEAD_H + l.list.len().min((HELP_Y + 60 - HEAD_H) / browser::ROW_H) * browser::ROW_H;
                fb.rect(0, rows_end, x, fb.h.saturating_sub(rows_end), BG);
                let pick = l.items[l.list.sel].clone();
                draw_panel(fb, x + 24, HEAD_H + 24, &pick, &self.score);
            }
            return;
        }
        if self.gap_dirty {
            self.gap_dirty = false;
            // everything under the header: rows past the end of the score are never
            // drawn, so a closed list would otherwise stay visible there
            fb.rect(0, HEAD_H, fb.w, fb.h - HEAD_H, BG);
            self.help_drawn.clear();
            return;
        }
        let mut n = 0;
        for i in 0..VIS {
            let r = self.top + i;
            let sig: Option<Vec<(usize, String, u32, bool)>> = self.rows.get(r).map(|row| {
                row.iter().enumerate().map(|(c, cell)| (cell.col, cell.text.clone(), cell.color, r == self.cur.row && c == self.cur.cell)).collect()
            });
            if self.drawn[i] == sig { continue; }
            let y = ROWS_Y + i * ROW_H;
            fb.rect(0, y, fb.w, ROW_H, BG);
            for (col, text, color, sel) in sig.iter().flatten() {
                let x = X0 + col * CW;
                let w = text.chars().count() * CW;
                if *sel {
                    fb.rect(x.saturating_sub(4), y + 3, w + 6, ROW_H - 6, CYAN);
                    fb.text(x, y + 8, SCALE, BG, text);
                } else {
                    fb.text(x, y + 8, SCALE, *color, text);
                }
            }
            self.drawn[i] = sig;
            n += 1;
            if n >= ROWS_PER_FRAME { return; }
        }
        if n > 0 { return; }
        let help = self.help_text();
        if help != self.help_drawn {
            fb.rect(0, HELP_Y, fb.w, fb.h - HELP_Y, HEAD_BG);
            let (l1, l2) = help.split_once('\n').unwrap_or((&help, ""));
            fb.text(X0, HELP_Y + 11, SMALL, TEXT, l1);
            fb.text(X0, HELP_Y + 40, SMALL, if self.error.is_some() { RED } else { DIM }, l2);
            self.help_drawn = help;
        }
    }
    fn head_parts(&self) -> (String, String, &'static str, u32, String) {
        let load = self.meter.load.load(Relaxed);
        let vol = self.hw_vol.map_or(String::new(), |r| format!("  VOL {}%", hw_percent(r)));
        let xr = self.meter.xruns.load(Relaxed);
        let meter = format!("DSP {}%{}{}", (load + 5) / 10, if xr > 0 { format!("  XRUN {xr}") } else { String::new() }, vol);
        if let Some(l) = &self.lister {
            let pos = format!("{} OF {}", l.list.sel + 1, l.list.len());
            return (l.title.clone(), pos, "", DIM, meter);
        }
        let file = self.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let (st, c) = self.status();
        ("BRICKLIVE".into(), file.chars().take(15).collect(), st, c, meter)
    }
    fn head_text(&self) -> String { let (a, b, c, _, d) = self.head_parts(); format!("{a}|{b}|{c}|{d}") }
    fn help_text(&self) -> String {
        let h = editor::help(&self.score, self.target()).to_uppercase();
        let l2 = match &self.error {
            Some(e) => e.clone(),
            None => "A+ARROWS CHANGE  A PICK  B+A DELETE  START RUN/STOP  SELECT SCORES".into(),
        };
        format!("{}\n{}", h.chars().take(66).collect::<String>(), l2.chars().take(66).collect::<String>())
    }
}

/// The panel beside a list: what the selected entry is.
fn draw_panel(fb: &mut fb::Fb, x: usize, y: usize, pick: &Pick, s: &Score) {
    let wrap = |fb: &mut fb::Fb, y0: usize, text: &str, color: u32, max: usize| -> usize {
        let mut y = y0;
        let mut line = String::new();
        for w in text.split_whitespace() {
            if line.len() + w.len() + 1 > 26 && !line.is_empty() { fb.text(x, y, SMALL, color, &line); y += 26; line.clear(); if y > max { return y } }
            if !line.is_empty() { line.push(' '); }
            line.push_str(w);
        }
        if !line.is_empty() { fb.text(x, y, SMALL, color, &line); y += 26; }
        y
    };
    match pick {
        Pick::Node(d) => {
            let n = &dict::NODES[*d];
            fb.text(x, y, 4.5, n.cat.color(), n.name);
            fb.text(x, y + 48, SMALL, DIM, n.cat.name());
            let mut yy = wrap(fb, y + 86, n.desc, TEXT, 600) + 16;
            for a in n.args {
                let what = match a.kind {
                    dict::Kind::Num { min, max, .. } => format!("{} {}..{}", a.name, dict::fmt_num(min, false), dict::fmt_num(max, false)),
                    dict::Kind::NumOrRef { min, max, .. } => format!("{} {}..{} OR ~LINE", a.name, dict::fmt_num(min, false), dict::fmt_num(max, false)),
                    dict::Kind::Ref => format!("{} ~LINE", a.name),
                    dict::Kind::Refs => format!("{} ~LINES", a.name),
                    dict::Kind::Notes => format!("{} NOTES, _ RESTS", a.name),
                    dict::Kind::Ints => format!("{} NOTES, 0 RESTS", a.name),
                };
                yy = wrap(fb, yy, &what, CYAN, 600);
            }
            yy += 16;
            fb.text(x, yy, SMALL, DIM, "EXAMPLE");
            wrap(fb, yy + 30, &score::Node::new(*d).code(), TEXT, 700);
        }
        Pick::Ref(r) => {
            fb.text(x, y, 4.5, editor::REF, r);
            if let Some(l) = s.lines.iter().find(|l| &l.name == r) {
                wrap(fb, y + 64, &l.nodes.iter().map(|n| n.code()).collect::<Vec<_>>().join(" >> "), TEXT, 700);
            }
        }
        Pick::Number => { fb.text(x, y, 4.5, TEXT, "NUMBER"); wrap(fb, y + 64, "back to a number (its default)", DIM, 700); }
        Pick::File(p) => {
            let sc = load(p);
            fb.text(x, y, SCALE, TEXT, &p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
            fb.text(x, y + 38, SMALL, DIM, &format!("BPM {}  {} LINES", dict::fmt_num(sc.bpm, true), sc.lines.len()));
            let mut yy = y + 76;
            for l in &sc.lines {
                yy = wrap(fb, yy, &format!("{}: {}", l.name, l.nodes.iter().map(|n| n.name().to_string()).collect::<Vec<_>>().join(" >> ")), TEXT, 640) + 6;
                if yy > 640 { break; }
            }
        }
        Pick::NewFile => { fb.text(x, y, SCALE, editor::ADD, "NEW SCORE"); wrap(fb, y + 54, "a new score with one line to start from", DIM, 700); }
    }
    fb.text(x, 706, SMALL, DIM, "A CHOOSE   B BACK");
}

fn load(p: &Path) -> Score { Score::parse(&std::fs::read_to_string(p).unwrap_or_default()) }

/// glicol's errors are multi-line pest reports: keep the gist on one line.
fn short_error(e: &str) -> String {
    let flat: Vec<&str> = e.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('|') && !l.starts_with('=')).collect();
    let s = flat.join(" ");
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

/// Hardware volume: amixer "digital volume" 0..63, inverted (0 loudest).
fn read_hw_volume() -> Option<i32> {
    let out = std::process::Command::new("amixer").args(["-c", "0", "cget", "name=digital volume"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().find_map(|l| l.trim().strip_prefix(": values=")).and_then(|v| v.trim().parse().ok())
}
fn hw_percent(raw: i32) -> i32 { ((63 - raw.clamp(0, 63)) as f32 * 100.0 / 63.0).round() as i32 }
fn apply_hw_volume(raw: i32) {
    std::thread::spawn(move || {
        let _ = std::process::Command::new("amixer").args(["-q", "-c", "0", "cset", "name=digital volume", &raw.to_string()])
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Every node of the dictionary, with its defaults, is code glicol accepts.
    #[test] fn dictionary_is_valid_glicol() {
        for (i, n) in dict::NODES.iter().enumerate() {
            let node = score::Node::new(i).code();
            let code = match n.cat {
                dict::Cat::Synth | dict::Cat::Drum => format!("~a: sin 1.0\no: seq 60 _ 62 >> {node}"),
                dict::Cat::Envelope => format!("~a: sin 1.0\no: imp 2.0 >> {node} >> mul 0.1"),
                dict::Cat::Mix => format!("~a: sin 220.0\n~b: sin 330.0\no: {node}"),
                dict::Cat::Sequence => format!("~a: sin 1.0\no: {node} >> sawsynth 0.01 0.1"),
                dict::Cat::Source => format!("~a: sin 1.0\no: {node} >> mul 0.1"),
                _ => format!("~a: sin 1.0\no: saw 110.0 >> {node}"),
            };
            assert_eq!(check(&code), Ok(()), "{code}");
        }
    }
    #[test] fn demo_runs() {
        let s = Score::parse(score::DEFAULT);
        assert_eq!(check(&s.code()), Ok(()), "{}", s.code());
        // and makes sound
        let mut e = glicol::Engine::<{ audio::BLOCK }>::new();
        e.set_sr(48000);
        e.update_with_code(&s.code()).unwrap();
        let mut peak = 0f32;
        for _ in 0..400 { let b = e.next_block(vec![]); for x in b[0].iter() { peak = peak.max(x.abs()); } }
        assert!(peak > 0.01, "silent: {peak}");
        // a reference to a missing line is an error, not a crash
        assert!(check("o: mix ~nope").is_err());
        assert_eq!(check(""), Ok(()));
    }
}

#[cfg(test)]
mod timing {
    /// Onsets (seconds) of `code` over `secs`: where the level jumps after quiet.
    pub fn onsets(code: &str, secs: f32) -> Vec<f32> {
        let mut e = glicol::Engine::<{ crate::audio::BLOCK }>::new();
        e.set_sr(48000);
        e.update_with_code(code).unwrap();
        let mut out = vec![];
        let mut env = 0f32;
        let mut quiet = 99999usize;
        let blocks = (secs * 48000.0 / 128.0) as usize;
        for b in 0..blocks {
            let buf = e.next_block(vec![]);
            for (i, x) in buf[0].iter().enumerate() {
                let a = x.abs();
                if a > 0.05 && quiet > 2400 { out.push((b * 128 + i) as f32 / 48000.0); }
                if a > 0.05 { quiet = 0 } else { quiet += 1 }
                env = env.max(a);
            }
        }
        out
    }
    fn near(got: &[f32], want: &[f32]) -> bool {
        let got: Vec<f32> = got.iter().copied().filter(|&t| t > 0.01).collect(); // skip the start transient
        got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01)
    }
    /// Steps fall at their place in the bar (glicol's parser gives step numbers; the
    /// vendored copy gives fractions of the bar, which the sequencer expects).
    #[test] fn seq_steps_spread_over_the_bar() {
        // 120 bpm: a bar is 2 s, so 4 steps are 0.5 s apart
        let o = onsets("o: seq 60 60 60 60 >> bd 0.05", 2.0);
        assert!(near(&o, &[0.5, 1.0, 1.5]), "{o:?}");
        let o = onsets("o: seq _ _ 60 _ >> sawsynth 0.001 0.05", 4.0);
        assert!(near(&o, &[1.0, 3.0]), "{o:?}");
        let o = onsets("o: speed 2.0 >> seq 60 _ 60 _ >> bd 0.05", 2.0);
        assert!(near(&o, &[0.5, 1.0, 1.5]), "{o:?}");
        // a divided step: 60_60 = note, rest, note in the first quarter (0.5 s / 3)
        let o = onsets("o: seq 60_60 _ _ _ >> sawsynth 0.001 0.02", 2.0);
        assert!(near(&o, &[0.333]), "{o:?}");
    }
}

#[cfg(test)]
mod resync {
    /// Onsets (s) of `code`, switching to `code2` at `at` seconds.
    fn onsets2(code: &str, code2: &str, at: f32, secs: f32) -> Vec<f32> {
        let mut e = glicol::Engine::<{ crate::audio::BLOCK }>::new();
        e.set_sr(48000);
        e.update_with_code(code).unwrap();
        let (mut out, mut quiet) = (vec![], 99999usize);
        let blocks = (secs * 48000.0 / 128.0) as usize;
        for b in 0..blocks {
            if b == (at * 48000.0 / 128.0) as usize { e.update_with_code(code2).unwrap(); }
            for (i, x) in e.next_block(vec![])[0].iter().enumerate() {
                let a = x.abs();
                if a > 0.05 && quiet > 2400 { out.push(((b * 128 + i) as f32 / 48000.0 * 100.0).round() / 100.0); }
                if a > 0.05 { quiet = 0 } else { quiet += 1 }
            }
        }
        out
    }
    /// Every hit between `from` and `to` on the grid (multiples of `grid` seconds),
    /// none missing or extra.
    fn on_grid(o: &[f32], grid: f32, from: f32, to: f32) -> bool {
        let got: Vec<f32> = o.iter().copied().filter(|&t| t >= from && t < to).collect();
        let want: Vec<f32> = (0..).map(|k| k as f32 * grid).take_while(|&t| t < to - 0.01).filter(|&t| t >= from).collect();
        got.len() == want.len() && got.iter().zip(&want).all(|(a, b)| (a - b).abs() < 0.015)
    }
    /// Editing while it plays keeps every line in time (the vendored engine updates
    /// changed values in place, and starts a rebuilt seq on the engine's clock).
    #[test] fn edits_stay_in_time() {
        let a = "o: seq 60 60 60 60 >> sawsynth 0.001 0.05";
        for (b, grid) in [
            ("o: seq 72 60 60 60 >> sawsynth 0.001 0.05", 0.5),        // a note
            ("o: seq 60 60 60 60 >> sawsynth 0.001 0.04", 0.5),        // a synth value
            ("o: seq 60 60 60 60 60 60 60 60 >> sawsynth 0.001 0.05", 0.25), // more steps
            ("o: seq 60 60 60 60 >> squsynth 0.001 0.05", 0.5),        // another synth
            ("o: speed 1.0 >> seq 72 60 60 60 >> sawsynth 0.001 0.05", 0.5), // seq rebuilt
        ] {
            let o = onsets2(a, b, 0.7, 3.0);
            assert!(on_grid(&o, 0.5, 0.0, 0.7) && on_grid(&o, grid, 0.7, 3.0), "{b}: {o:?}");
        }
    }
}

#[cfg(test)]
mod examples {
    use crate::score::Score;
    /// Peak of either channel over `secs`.
    fn peak(code: &str, bpm: f32, secs: f32) -> f32 {
        let mut e = glicol::Engine::<{ crate::audio::BLOCK }>::new();
        e.set_sr(48000);
        e.set_bpm(bpm);
        e.update_with_code(code).unwrap();
        let mut p = 0f32;
        for _ in 0..(secs * 48000.0 / 128.0) as usize {
            let b = e.next_block(vec![]);
            for ch in b.iter().take(2) { for x in ch.iter() { p = p.max(x.abs()); } }
        }
        p
    }
    /// Every bundled score: editable, stable through a save, accepted by glicol, and
    /// audible without clipping, also with every muted part brought in.
    #[test] fn all_play() {
        let mut files: Vec<_> = std::fs::read_dir("examples").unwrap().flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "glicol")).collect();
        files.sort();
        assert!(files.len() >= 20);
        let mut bad = vec![];
        for f in files {
            let name = f.file_stem().unwrap().to_string_lossy().into_owned();
            assert!(name.len() <= 15, "{name}: the header shows 15 characters");
            let s = Score::parse(&std::fs::read_to_string(&f).unwrap());
            for l in &s.lines { for n in &l.nodes { assert!(n.def.is_some(), "{name}: {} is not editable", n.code()); } }
            assert_eq!(Score::parse(&s.text()).code(), s.code(), "{name}: changes when saved");
            assert_eq!(super::check(&s.code()), Ok(()), "{name}");
            let p = peak(&s.code(), s.bpm, 8.0);
            let all_in = s.code().replace("mul 0.0", "mul 0.4");
            let q = peak(&all_in, s.bpm, 8.0);
            println!("{name:16} peak {p:.2}  all in {q:.2}");
            if p <= 0.05 { bad.push(format!("{name}: nearly silent ({p})")); }
            if p >= 1.0 || q >= 1.0 { bad.push(format!("{name}: clips ({p:.2}, all in {q:.2})")); }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
