// «Моя волна»: related-треки от лайков и недавних прослушиваний + подписки (/stream) + локальный скоринг по жанрам
// и anti-repeat. Состояние (просмотренное, дизлайки, вкусы) хранится в wave.json между сессиями.
// TODO(wave): /stations и /me/activities — недокументированы, пока не используются.
use crate::api::{Api, Track};
use rand::{seq::SliceRandom, Rng};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    seen: Vec<u64>,
    disliked: Vec<u64>,
    liked: Vec<u64>,
    genres: HashMap<String, f32>,
}

pub enum Fb {
    Like,
    Dislike,
    Skip,
}

pub struct Wave {
    path: PathBuf,
    seen: VecDeque<u64>,
    disliked: HashSet<u64>,
    liked: Vec<u64>,
    genres: HashMap<String, f32>,
    taste_loaded: bool,
}

fn gkey(t: &Track) -> String {
    t.genre.as_deref().unwrap_or("").trim().to_lowercase()
}

impl Wave {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("wave.json");
        let s: Saved = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self {
            path,
            taste_loaded: !s.liked.is_empty(),
            seen: s.seen.into_iter().collect(),
            disliked: s.disliked.into_iter().collect(),
            liked: s.liked,
            genres: s.genres,
        }
    }

    fn save(&self) {
        let s = Saved {
            seen: self.seen.iter().copied().collect(),
            disliked: self.disliked.iter().copied().collect(),
            liked: self.liked.clone(),
            genres: self.genres.clone(),
        };
        if let Ok(t) = serde_json::to_string(&s) {
            let _ = fs::write(&self.path, t);
        }
    }

    pub fn feedback(&mut self, t: &Track, fb: Fb) {
        let g = gkey(t);
        let bump = |m: &mut HashMap<String, f32>, d: f32| {
            if !g.is_empty() {
                *m.entry(g.clone()).or_insert(0.0) += d;
            }
        };
        match fb {
            Fb::Like => {
                bump(&mut self.genres, 1.0);
                self.liked.retain(|x| *x != t.id);
                self.liked.insert(0, t.id);
                self.liked.truncate(300);
                self.disliked.remove(&t.id);
            }
            Fb::Dislike => {
                bump(&mut self.genres, -1.0);
                self.disliked.insert(t.id);
                self.liked.retain(|x| *x != t.id);
            }
            Fb::Skip => bump(&mut self.genres, -0.25),
        }
        self.save();
    }

    fn pick_seeds(&self, recent: &[u64]) -> Vec<u64> {
        let mut rng = rand::thread_rng();
        let mut seeds: Vec<u64> = recent.iter().rev().take(2).copied().collect();
        let pool: Vec<u64> = self.liked.iter().take(150).copied().collect();
        for _ in 0..3 {
            if let Some(s) = pool.choose(&mut rng) {
                if !seeds.contains(s) {
                    seeds.push(*s);
                }
            }
        }
        seeds
    }

    fn rank(&mut self, cands: Vec<Track>, n: usize) -> Vec<Track> {
        let mut rng = rand::thread_rng();
        let mut scored: Vec<(f32, Track)> = cands
            .into_iter()
            .filter(|t| {
                !self.seen.contains(&t.id)
                    && !self.disliked.contains(&t.id)
                    && t.policy.as_deref() != Some("BLOCK")
                    && t.duration >= 45_000
                    && t.duration <= 15 * 60_000
            })
            .map(|t| {
                let g = self.genres.get(&gkey(&t)).copied().unwrap_or(0.0).clamp(-3.0, 5.0);
                (rng.gen::<f32>() * 0.8 + g * 0.12, t)
            })
            .collect();
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let out: Vec<Track> = scored.into_iter().take(n).map(|x| x.1).collect();
        for t in &out {
            self.seen.push_back(t.id);
        }
        while self.seen.len() > 600 {
            self.seen.pop_front();
        }
        self.save();
        out
    }

    pub async fn next_batch(&mut self, api: &Api, recent: &[u64], n: usize) -> Vec<Track> {
        if !self.taste_loaded {
            let mut seeds = api.likes(None).await.map(|p| p.items).unwrap_or_default();
            let weight = if seeds.is_empty() {
                seeds = api.charts().await.map(|p| p.items).unwrap_or_default();
                0.3
            } else {
                1.0
            };
            for t in &seeds {
                let g = gkey(t);
                if !g.is_empty() {
                    *self.genres.entry(g).or_insert(0.0) += weight;
                }
                if !self.liked.contains(&t.id) {
                    self.liked.push(t.id);
                }
            }
            self.taste_loaded = true;
        }
        let mut cand: HashMap<u64, Track> = HashMap::new();
        for s in self.pick_seeds(recent) {
            for t in api.related(s, 20).await {
                cand.entry(t.id).or_insert(t);
            }
        }
        if cand.len() < n * 2 {
            if let Ok(p) = api.feed(None).await {
                for t in p.items {
                    cand.entry(t.id).or_insert(t);
                }
            }
        }
        if cand.is_empty() {
            if let Ok(p) = api.charts().await {
                for t in p.items {
                    cand.entry(t.id).or_insert(t);
                }
            }
        }
        self.rank(cand.into_values().collect(), n)
    }
}
