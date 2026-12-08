//! The audio thread: glicol renders blocks of 128 frames, written straight to the
//! codec (ALSA hw:0,0, 48 kHz, S16, stereo). No JACK and no system mixer. libasound
//! is loaded at run time (dlopen), so building needs no ALSA headers.
//!
//! Code updates arrive over a channel and are applied between blocks; glicol diffs the
//! new code against the playing graph, so unchanged chains keep running.
use glicol::Engine;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

pub const BLOCK: usize = 128;
pub const RATE: u32 = 48000;

pub enum Cmd {
    Code(String),
    Bpm(f32),
    #[allow(dead_code)] // for a level control
    Gain(f32),
}

/// What the audio thread reports back (read by the UI).
#[derive(Default)]
pub struct Meter {
    /// DSP time per block as per mille of the block's duration (smoothed)
    pub load: AtomicU32,
    pub xruns: AtomicU32,
    /// output peak, per mille of full scale (decays)
    pub peak: AtomicU32,
}

/// Run the engine; `done` gets the result of every code update (Ok or glicol's error).
pub fn run(cmds: Receiver<Cmd>, done: Sender<Result<(), String>>, meter: Arc<Meter>, device: &str, periods: u32) -> Result<(), String> {
    let mut out = Out::open(device, BLOCK as u64, periods)?;
    realtime();
    let mut engine = Engine::<BLOCK>::new();
    engine.set_sr(RATE as usize);
    engine.set_bpm(120.0);
    let mut last_good = String::new();
    let mut gain = 1.0f32;
    let mut buf = vec![0i16; BLOCK * 2];
    let block_secs = BLOCK as f32 / RATE as f32;
    let mut load = 0.0f32;
    let mut peak = 0.0f32;
    loop {
        while let Ok(c) = cmds.try_recv() {
            match c {
                Cmd::Code(code) => {
                    // a glicol panic must not end the sound: rebuild from the last good code
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.update_with_code(&code)));
                    let res = match r {
                        Ok(Ok(())) => { last_good = code; Ok(()) }
                        Ok(Err(e)) => Err(e.to_string()),
                        Err(_) => {
                            engine = Engine::<BLOCK>::new();
                            engine.set_sr(RATE as usize);
                            let _ = engine.update_with_code(&last_good);
                            Err("glicol could not build this (it panicked); kept the last code".into())
                        }
                    };
                    let _ = done.send(res);
                }
                Cmd::Bpm(b) => engine.set_bpm(b),
                Cmd::Gain(g) => gain = g,
            }
        }
        let t0 = Instant::now();
        let bufs = engine.next_block(vec![]);
        let (l, r) = (&bufs[0], &bufs[1.min(bufs.len() - 1)]);
        for i in 0..BLOCK {
            let (a, b) = (l[i] * gain, r[i] * gain);
            peak = peak.max(a.abs()).max(b.abs());
            buf[2 * i] = (a.clamp(-1.0, 1.0) * 32767.0) as i16;
            buf[2 * i + 1] = (b.clamp(-1.0, 1.0) * 32767.0) as i16;
        }
        let used = t0.elapsed().as_secs_f32() / block_secs;
        load = load * 0.95 + used * 0.05;
        meter.load.store((load * 1000.0) as u32, Relaxed);
        meter.peak.store((peak.min(9.999) * 1000.0) as u32, Relaxed);
        peak *= 0.97;
        if out.write(&buf) { meter.xruns.fetch_add(1, Relaxed); }
    }
}

/// SCHED_FIFO like jackd's -R -P 70, so drawing never starves the audio.
#[cfg(not(target_os = "linux"))]
fn realtime() {}
#[cfg(target_os = "linux")]
fn realtime() {
    unsafe {
        let p = libc::sched_param { sched_priority: 70 };
        if libc::sched_setscheduler(0, libc::SCHED_FIFO, &p) != 0 { eprintln!("audio: no realtime priority (running as normal)"); }
        libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE);
    }
}

// ---- ALSA via dlopen -------------------------------------------------------------
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CStr, CString};
type Pcm = *mut c_void;
type Hw = *mut c_void;

struct Alsa {
    open: unsafe extern "C" fn(*mut Pcm, *const c_char, c_int, c_int) -> c_int,
    hw_malloc: unsafe extern "C" fn(*mut Hw) -> c_int,
    hw_free: unsafe extern "C" fn(Hw),
    hw_any: unsafe extern "C" fn(Pcm, Hw) -> c_int,
    set_access: unsafe extern "C" fn(Pcm, Hw, c_int) -> c_int,
    set_format: unsafe extern "C" fn(Pcm, Hw, c_int) -> c_int,
    set_channels: unsafe extern "C" fn(Pcm, Hw, c_uint) -> c_int,
    set_rate_near: unsafe extern "C" fn(Pcm, Hw, *mut c_uint, *mut c_int) -> c_int,
    set_period_near: unsafe extern "C" fn(Pcm, Hw, *mut c_ulong, *mut c_int) -> c_int,
    set_buffer_near: unsafe extern "C" fn(Pcm, Hw, *mut c_ulong) -> c_int,
    hw_params: unsafe extern "C" fn(Pcm, Hw) -> c_int,
    prepare: unsafe extern "C" fn(Pcm) -> c_int,
    writei: unsafe extern "C" fn(Pcm, *const c_void, c_ulong) -> c_long,
    recover: unsafe extern "C" fn(Pcm, c_int, c_int) -> c_int,
    strerror: unsafe extern "C" fn(c_int) -> *const c_char,
}

impl Alsa {
    fn load() -> Result<Alsa, String> {
        unsafe {
            let lib = libc::dlopen(c"libasound.so.2".as_ptr(), libc::RTLD_NOW);
            if lib.is_null() { return Err("cannot load libasound.so.2".into()); }
            let sym = |n: &str| -> Result<*mut c_void, String> {
                let c = CString::new(n).unwrap();
                let p = libc::dlsym(lib, c.as_ptr());
                if p.is_null() { Err(format!("libasound has no {n}")) } else { Ok(p) }
            };
            macro_rules! f { ($n:expr) => { std::mem::transmute(sym($n)?) } }
            Ok(Alsa {
                open: f!("snd_pcm_open"), hw_malloc: f!("snd_pcm_hw_params_malloc"), hw_free: f!("snd_pcm_hw_params_free"),
                hw_any: f!("snd_pcm_hw_params_any"), set_access: f!("snd_pcm_hw_params_set_access"),
                set_format: f!("snd_pcm_hw_params_set_format"), set_channels: f!("snd_pcm_hw_params_set_channels"),
                set_rate_near: f!("snd_pcm_hw_params_set_rate_near"), set_period_near: f!("snd_pcm_hw_params_set_period_size_near"),
                set_buffer_near: f!("snd_pcm_hw_params_set_buffer_size_near"), hw_params: f!("snd_pcm_hw_params"),
                prepare: f!("snd_pcm_prepare"), writei: f!("snd_pcm_writei"), recover: f!("snd_pcm_recover"), strerror: f!("snd_strerror"),
            })
        }
    }
    fn err(&self, e: c_int) -> String { unsafe { CStr::from_ptr((self.strerror)(e)).to_string_lossy().into_owned() } }
}

pub struct Out { a: Alsa, pcm: Pcm }

const STREAM_PLAYBACK: c_int = 0;
const ACCESS_RW_INTERLEAVED: c_int = 3;
const FORMAT_S16_LE: c_int = 2;

impl Out {
    pub fn open(device: &str, period: u64, periods: u32) -> Result<Out, String> {
        let a = Alsa::load()?;
        unsafe {
            let mut pcm: Pcm = std::ptr::null_mut();
            let name = CString::new(device).unwrap();
            let e = (a.open)(&mut pcm, name.as_ptr(), STREAM_PLAYBACK, 0);
            if e < 0 { return Err(format!("open {device}: {}", a.err(e))); }
            let mut hw: Hw = std::ptr::null_mut();
            (a.hw_malloc)(&mut hw);
            let mut rate: c_uint = RATE;
            let mut per: c_ulong = period as c_ulong;
            let mut bufsize: c_ulong = per * periods as c_ulong;
            let steps: [(&str, c_int); 7] = [
                ("any", (a.hw_any)(pcm, hw)),
                ("access", (a.set_access)(pcm, hw, ACCESS_RW_INTERLEAVED)),
                ("format S16_LE", (a.set_format)(pcm, hw, FORMAT_S16_LE)),
                ("2 channels", (a.set_channels)(pcm, hw, 2)),
                ("rate", (a.set_rate_near)(pcm, hw, &mut rate, std::ptr::null_mut())),
                ("period", (a.set_period_near)(pcm, hw, &mut per, std::ptr::null_mut())),
                ("buffer", (a.set_buffer_near)(pcm, hw, &mut bufsize)),
            ];
            for (what, e) in steps { if e < 0 { (a.hw_free)(hw); return Err(format!("{device} {what}: {}", a.err(e))); } }
            let e = (a.hw_params)(pcm, hw);
            (a.hw_free)(hw);
            if e < 0 { return Err(format!("{device} hw_params: {}", a.err(e))); }
            (a.prepare)(pcm);
            eprintln!("audio: {device} {rate} Hz, period {per}, buffer {bufsize} ({:.1} ms)", bufsize as f32 * 1000.0 / rate as f32);
            Ok(Out { a, pcm })
        }
    }
    /// Write interleaved stereo frames (blocks while the buffer is full); true if an
    /// underrun had to be recovered.
    pub fn write(&mut self, buf: &[i16]) -> bool {
        let frames = (buf.len() / 2) as c_ulong;
        let mut xrun = false;
        let mut off = 0usize;
        while (off as c_ulong) < frames {
            let n = unsafe { (self.a.writei)(self.pcm, buf[off * 2..].as_ptr() as *const c_void, frames - off as c_ulong) };
            if n < 0 {
                xrun = true;
                if unsafe { (self.a.recover)(self.pcm, n as c_int, 1) } < 0 { return true; }
            } else {
                off += n as usize;
            }
        }
        xrun
    }
}

/// Render `code` for `secs` seconds without a sound card: how long glicol takes per
/// block on this CPU (`bricklive --bench`).
pub fn bench(code: &str, secs: f32) -> Result<String, String> {
    let mut engine = Engine::<BLOCK>::new();
    engine.set_sr(RATE as usize);
    engine.update_with_code(code).map_err(|e| e.to_string())?;
    let blocks = (secs * RATE as f32 / BLOCK as f32) as usize;
    let t0 = Instant::now();
    let mut worst = 0f32;
    for _ in 0..blocks {
        let t = Instant::now();
        let b = engine.next_block(vec![]);
        std::hint::black_box(b[0][0]);
        worst = worst.max(t.elapsed().as_secs_f32());
    }
    let total = t0.elapsed().as_secs_f32();
    let block = BLOCK as f32 / RATE as f32;
    Ok(format!("{blocks} blocks: average {:.1}% of real time, worst block {:.0}%", total / secs * 100.0, worst / block * 100.0))
}
