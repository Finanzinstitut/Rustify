//! Funktionen rund ums Hören: Sleep-Timer, Schleife, gemerkte Stellen, Verlauf, Rückblick.

use crate::{config, memory::*, model::*, state::*};
use dioxus::{core::spawn_forever, document, prelude::*};
use rand::seq::SliceRandom;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sleep {
    At(Instant),
    /// Am Ende des Titels, der dann gerade läuft.
    TrackEnd,
}

impl Sleep {
    /// (Dauer des Ausblendens, so viel vor dem Ende wird pausiert), in Millisekunden.
    fn timing(self) -> (u64, u64) {
        match self {
            Sleep::At(_) => (15_000, 0),
            // Etwas früher, sonst beginnt schon der nächste Titel.
            Sleep::TrackEnd => (6_000, 700),
        }
    }
}

/// Lautstärke in Prozent der eingestellten, `left` Millisekunden vor der Pause.
fn fade_level(left: u64, fade: u64) -> u8 {
    (left * 100 / fade).min(100) as u8
}

/// Ein Abschnitt, der sich wiederholt. Ohne `to` fehlt noch das Ende.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub uri: String,
    pub from: u64,
    pub to: Option<u64>,
}

const CUT_MIN: u64 = 3000;

impl App {
    // ── Speichern ──────────────────────────────────────────────────────────
    /// Jedes Konto hat eigene Dateien. In der Demo bleibt alles nur im Speicher.
    fn memory_file(&self, kind: &str) -> Option<String> {
        if self.api().is_demo() {
            return None;
        }
        let user = self.user.peek();
        let id: String = user.as_ref()?.id.bytes().map(|b| format!("{b:02x}")).collect();
        Some(format!("{kind}-{id}.json"))
    }
    pub fn load_memory(mut self) {
        if let Some(f) = self.memory_file("memory") {
            self.memory.set(config::load(&f).unwrap_or_default());
        }
        if let Some(f) = self.memory_file("stats") {
            self.stats.set(config::load(&f).unwrap_or_default());
        }
    }
    fn save_memory(&self) {
        if let Some(f) = self.memory_file("memory") {
            config::save(&f, &*self.memory.peek());
        }
    }
    pub fn save_stats(&self) {
        if let Some(f) = self.memory_file("stats") {
            config::save(&f, &*self.stats.peek());
        }
    }

    // ── Suchverlauf ────────────────────────────────────────────────────────
    /// Merkt sich, was in der Suche angetippt wurde. Auf anderen Seiten passiert nichts.
    pub fn visited(mut self, r: impl Into<Recent>) {
        if *self.nav.peek().current() == Route::Search {
            self.memory.write().visit(r.into());
            self.save_memory();
        }
    }
    pub fn forget(mut self, uri: &str) {
        self.memory.write().recent.retain(|r| r.uri != uri);
        self.save_memory();
    }
    pub fn forget_all(mut self) {
        self.memory.write().recent.clear();
        self.save_memory();
    }

    // ── Gemerkte Stellen ───────────────────────────────────────────────────
    pub fn mark_moment(mut self) {
        let Some(t) = self.player.peek().as_ref().and_then(|p| p.item.clone()) else { return };
        let at = self.position();
        if self.memory.write().mark(&t, at) {
            self.save_memory();
            self.info(format!("Stelle bei {} gemerkt.", fmt_ms(at)));
        } else {
            self.info("Diese Stelle ist schon gemerkt.");
        }
    }
    pub fn drop_moment(mut self, m: &Moment) {
        self.memory.write().moments.retain(|o| o != m);
        self.save_memory();
    }
    pub fn play_moment(self, m: &Moment) {
        if self.now_uri.peek().as_ref() == Some(&m.track.uri) {
            self.seek(m.at);
            if !*self.playing.peek() {
                self.toggle();
            }
        } else {
            self.play_at(m.track.clone(), m.at);
        }
    }

    // ── Schleife ───────────────────────────────────────────────────────────
    /// Erster Druck setzt den Anfang, der zweite das Ende, der dritte schaltet aus.
    pub fn cut(mut self) {
        let Some(t) = self.player.peek().as_ref().and_then(|p| p.item.clone()) else { return };
        let pos = self.position();
        let old = self.cut.peek().clone().filter(|c| c.uri == t.uri);
        match old {
            None => {
                self.cut.set(Some(Cut { uri: t.uri, from: pos, to: None }));
                self.info("Anfang gesetzt. Tippe am Ende der Stelle noch einmal.");
            }
            Some(Cut { from, to: None, .. }) if pos < from + CUT_MIN => {
                self.info("Die Schleife braucht mindestens drei Sekunden.");
            }
            Some(c @ Cut { to: None, .. }) => {
                let to = pos.min(t.duration_ms.saturating_sub(1500)).max(c.from + 1);
                let c = Cut { to: Some(to), ..c };
                self.cut.set(Some(c.clone()));
                self.jump(c.from);
                spawn_forever(self.run_cut(c));
            }
            Some(_) => self.cut.set(None),
        }
    }

    async fn run_cut(mut self, c: Cut) {
        let Some(to) = c.to else { return };
        // Der Sprung braucht einen Moment, bis die Position stimmt.
        let settle = Duration::from_millis(1000);
        tokio::time::sleep(settle).await;
        while self.cut.peek().as_ref() == Some(&c) {
            if self.now_uri.peek().as_ref() != Some(&c.uri) {
                self.cut.set(None);
                return;
            }
            if *self.playing.peek() && self.position() >= to {
                self.jump(c.from);
                tokio::time::sleep(settle).await;
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
    }

    // ── Sleep-Timer ────────────────────────────────────────────────────────
    pub fn set_sleep(mut self, s: Option<Sleep>) {
        self.sleep.set(s);
        if s.is_some() && !*self.sleep_runs.peek() {
            self.sleep_runs.set(true);
            spawn_forever(self.run_sleep());
        }
    }
    pub fn sleep_in(self, minutes: u64) {
        self.set_sleep(Some(Sleep::At(Instant::now() + Duration::from_secs(minutes * 60))));
        self.info(format!("Musik geht in {} aus.", if minutes == 1 { "einer Minute".into() } else { format!("{minutes} Minuten") }));
    }
    pub fn sleep_longer(self, minutes: u64) {
        let timer = *self.sleep.peek();
        if let Some(Sleep::At(t)) = timer {
            self.set_sleep(Some(Sleep::At(t + Duration::from_secs(minutes * 60))));
        }
    }
    /// Millisekunden bis zur Pause.
    pub fn sleep_left(&self) -> Option<u64> {
        Some(match (*self.sleep.peek())? {
            Sleep::At(t) => t.saturating_duration_since(Instant::now()).as_millis() as u64,
            Sleep::TrackEnd => {
                let len = self.player.peek().as_ref().and_then(|p| Some(p.item.as_ref()?.duration_ms));
                len.map_or(u64::MAX, |l| l.saturating_sub(self.position()))
            }
        })
    }

    async fn run_sleep(mut self) {
        let mut base = None;
        loop {
            let mut level = 100;
            loop {
                // Erst kopieren: Sonst bliebe der Wert gesperrt, während er sich unten ändert.
                let timer = *self.sleep.peek();
                let (Some(s), Some(left)) = (timer, self.sleep_left()) else { break };
                let playing = *self.playing.peek();
                let (fade, early) = s.timing();
                if left <= early {
                    self.sleep.set(None);
                    if playing {
                        self.halt();
                        self.info("Schlaf gut. Rustify hat pausiert.");
                        // Erst wieder laut stellen, wenn wirklich Ruhe ist.
                        tokio::time::sleep(Duration::from_millis(1800)).await;
                    }
                    break;
                }
                let mut want = if playing { fade_level(left - early, fade) } else { 100 };
                if !self.web_active() {
                    // Jede Stufe ist eine Anfrage an Spotify, deshalb wenige.
                    want = want.div_ceil(20) * 20;
                }
                if want != level {
                    self.fade(want, &mut base).await;
                    level = want;
                }
                let near = left < fade + 1500;
                tokio::time::sleep(Duration::from_millis(if near { 200 } else { 1000 })).await;
            }
            if level != 100 {
                self.fade(100, &mut base).await;
                // Damit der Regler wieder die echte Lautstärke zeigt.
                *self.epoch.write() += 1;
                self.poke();
            }
            if self.sleep.peek().is_none() {
                break;
            }
        }
        self.sleep_runs.set(false);
    }

    async fn fade(&self, percent: u8, base: &mut Option<u8>) {
        if self.web_active() {
            document::eval(&format!("window.rustifyFade?.({})", f64::from(percent) / 100.0));
            return;
        }
        if base.is_none() {
            let p = self.player.peek();
            let d = p.as_ref().and_then(|p| p.device.as_ref()).filter(|d| d.supports_volume != Some(false));
            *base = d.and_then(|d| d.volume_percent);
        }
        if let Some(b) = *base {
            let api = self.api();
            if let Err(e) = api.volume((u32::from(b) * u32::from(percent) / 100) as u8).await {
                log::info!("Ausblenden: {e}");
            }
        }
        if percent == 100 {
            *base = None;
        }
    }

    // ── Überrasch mich ─────────────────────────────────────────────────────
    /// Mischt eine zufällige Ecke der Lieblingssongs, auch lange vergessene.
    pub fn surprise(self) {
        spawn_forever(async move {
            let api = self.api();
            let found = async {
                let first = api.liked_tracks(0).await?;
                let last = first.total.saturating_sub(first.fetched);
                let at = if last > 0 { rand::random_range(0..=last) } else { 0 };
                if at == 0 { Ok(first) } else { api.liked_tracks(at).await }
            };
            match found.await {
                Ok(p) => {
                    let mut tracks: Vec<Track> = p.items.into_iter().filter(|t| t.playable()).collect();
                    tracks.shuffle(&mut rand::rng());
                    if tracks.is_empty() {
                        return self.info("Dafür brauchst du erst ein paar Lieblingssongs.");
                    }
                    self.play(Source::Tracks, &tracks, 0);
                }
                Err(e) => self.fail(e),
            }
        });
    }

    // ── Rückblick ──────────────────────────────────────────────────────────
    pub fn today(&self) -> i64 {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        (now + *self.utc_offset.peek()).div_euclid(86_400)
    }

    /// Zählt mit, was läuft, solange Rustify offen ist.
    pub async fn count_listening(mut self) {
        if let Ok(v) = document::eval("return -60 * new Date().getTimezoneOffset()").await
            && let Some(s) = v.as_i64()
        {
            self.utc_offset.set(s);
        }
        let mut last = Instant::now();
        // (Titel, davon am Stück gehört, schon gezählt)
        let mut run = (String::new(), 0u64, false);
        let mut unsaved = 0u64;
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let ms = (last.elapsed().as_millis() as u64).min(15_000);
            last = Instant::now();
            let playing = *self.playing.peek();
            let item = self.player.peek().as_ref().and_then(|p| p.item.clone()).filter(|_| playing);
            if let Some(t) = item {
                if run.0 != t.uri {
                    run = (t.uri.clone(), 0, false);
                }
                run.1 += ms;
                // Wie üblich: gezählt wird nach 30 Sekunden, bei sehr kurzen Titeln nach der Hälfte.
                let played = !run.2 && run.1 >= 30_000.min(t.duration_ms / 2);
                run.2 |= played;
                let day = self.today();
                self.stats.write().hear(&t, day, ms, played);
                unsaved += ms;
            }
            if unsaved > 60_000 || (unsaved > 0 && !playing) {
                self.save_stats();
                unsaved = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_out_evenly() {
        assert_eq!(fade_level(60_000, 15_000), 100);
        assert_eq!(fade_level(7_500, 15_000), 50);
        assert_eq!(fade_level(0, 15_000), 0);
    }
}
