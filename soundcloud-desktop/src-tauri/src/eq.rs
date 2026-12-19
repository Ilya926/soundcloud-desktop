// Трёхполосный эквалайзер: low-shelf 120 Гц, peaking 1 кГц, high-shelf 6 кГц (биквады RBJ).
use rodio::{source::SeekError, Source};
use std::{
    f32::consts::PI,
    sync::{
        atomic::{AtomicI32, AtomicU32, Ordering::Relaxed},
        Arc,
    },
    time::Duration,
};

#[derive(Default)]
pub struct EqParams {
    gains: [AtomicI32; 3], // десятые доли дБ
    version: AtomicU32,
}

impl EqParams {
    pub fn set(&self, g: [f32; 3]) {
        for i in 0..3 {
            self.gains[i].store((g[i].clamp(-12.0, 12.0) * 10.0) as i32, Relaxed);
        }
        self.version.fetch_add(1, Relaxed);
    }

    fn get(&self) -> [f32; 3] {
        [
            self.gains[0].load(Relaxed) as f32 / 10.0,
            self.gains[1].load(Relaxed) as f32 / 10.0,
            self.gains[2].load(Relaxed) as f32 / 10.0,
        ]
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    c: [f32; 5], // b0 b1 b2 a1 a2 (нормированы на a0)
    z1: f32,
    z2: f32,
}

impl Biquad {
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.c[0] * x + self.z1;
        self.z1 = self.c[1] * x - self.c[3] * y + self.z2;
        self.z2 = self.c[2] * x - self.c[4] * y;
        y
    }
}

fn norm(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> [f32; 5] {
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

fn low_shelf(f0: f32, db: f32, fs: f32) -> [f32; 5] {
    let a = 10f32.powf(db / 40.0);
    let w = 2.0 * PI * f0 / fs;
    let (s, c) = (w.sin(), w.cos());
    let al = s / 2.0 * 2f32.sqrt();
    let t = 2.0 * a.sqrt() * al;
    norm(
        a * ((a + 1.0) - (a - 1.0) * c + t),
        2.0 * a * ((a - 1.0) - (a + 1.0) * c),
        a * ((a + 1.0) - (a - 1.0) * c - t),
        (a + 1.0) + (a - 1.0) * c + t,
        -2.0 * ((a - 1.0) + (a + 1.0) * c),
        (a + 1.0) + (a - 1.0) * c - t,
    )
}

fn high_shelf(f0: f32, db: f32, fs: f32) -> [f32; 5] {
    let a = 10f32.powf(db / 40.0);
    let w = 2.0 * PI * f0 / fs;
    let (s, c) = (w.sin(), w.cos());
    let al = s / 2.0 * 2f32.sqrt();
    let t = 2.0 * a.sqrt() * al;
    norm(
        a * ((a + 1.0) + (a - 1.0) * c + t),
        -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
        a * ((a + 1.0) + (a - 1.0) * c - t),
        (a + 1.0) - (a - 1.0) * c + t,
        2.0 * ((a - 1.0) - (a + 1.0) * c),
        (a + 1.0) - (a - 1.0) * c - t,
    )
}

fn peak(f0: f32, q: f32, db: f32, fs: f32) -> [f32; 5] {
    let a = 10f32.powf(db / 40.0);
    let w = 2.0 * PI * f0 / fs;
    let (s, c) = (w.sin(), w.cos());
    let al = s / (2.0 * q);
    norm(1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a)
}

pub struct Eq<S: Source<Item = f32>> {
    inner: S,
    params: Arc<EqParams>,
    version: u32,
    ch: usize,
    rate: f32,
    idx: usize,
    tick: u32,
    bypass: bool,
    filters: Vec<[Biquad; 3]>,
}

impl<S: Source<Item = f32>> Eq<S> {
    pub fn new(inner: S, params: Arc<EqParams>) -> Self {
        let ch = inner.channels().max(1) as usize;
        let rate = inner.sample_rate() as f32;
        let mut s = Self {
            inner,
            params,
            version: u32::MAX,
            ch,
            rate,
            idx: 0,
            tick: 0,
            bypass: true,
            filters: vec![[Biquad::default(); 3]; ch],
        };
        s.refresh();
        s
    }

    fn refresh(&mut self) {
        let v = self.params.version.load(Relaxed);
        if v == self.version {
            return;
        }
        self.version = v;
        let g = self.params.get();
        self.bypass = g.iter().all(|x| x.abs() < 0.05);
        let c = [low_shelf(120.0, g[0], self.rate), peak(1000.0, 0.8, g[1], self.rate), high_shelf(6000.0, g[2], self.rate)];
        for f in &mut self.filters {
            for i in 0..3 {
                f[i].c = c[i];
            }
        }
    }
}

impl<S: Source<Item = f32>> Iterator for Eq<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        let x = self.inner.next()?;
        self.tick = self.tick.wrapping_add(1);
        if self.tick % 2048 == 0 {
            self.refresh();
        }
        let c = self.idx;
        self.idx = (self.idx + 1) % self.ch;
        if self.bypass {
            return Some(x);
        }
        let mut y = x;
        for f in self.filters[c].iter_mut() {
            y = f.process(y);
        }
        Some(y.clamp(-1.0, 1.0))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S: Source<Item = f32>> Source for Eq<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.inner.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.idx = 0;
        self.inner.try_seek(pos)
    }
}
