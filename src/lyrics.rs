//! Mitlaufende Songtexte vom freien Dienst LRCLIB (https://lrclib.net).
//!
//! Rustify enthält selbst keine Songtexte, sie werden nur zum laufenden Titel geladen.
//! LRCLIB liefert Zeiten pro Zeile, für manche Titel auch pro Wort. Innerhalb davon
//! werden die Buchstaben geschätzt verteilt, siehe [`Line::char_times`].

use crate::model::Track;
use serde::Deserialize;
use std::time::Duration;

const BASE: &str = "https://lrclib.net/api";

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub start: u64,
    /// Ende des Gesangs in dieser Zeile, spätestens der Beginn der nächsten.
    pub end: u64,
    pub text: String,
    /// (Zeichenposition, Startzeit) je Wort, falls bekannt.
    pub words: Vec<(usize, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Lyrics {
    Synced(Vec<Line>),
    Plain(String),
    Instrumental,
    Missing,
}

/// Wie lange ein Zeichen beim Singen ungefähr klingt, relativ zueinander.
fn weight(c: char) -> f64 {
    match c.to_ascii_lowercase() {
        'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'ä' | 'ö' | 'ü' | 'é' | 'è' | 'á' | 'à' => 1.6,
        c if c.is_whitespace() => 0.3,
        ',' | '.' | '!' | '?' | ';' | ':' | '–' | '-' => 0.6,
        _ => 0.9,
    }
}

/// Geschätzte Obergrenze pro Zeichen. Ohne sie würden Zeilen vor langen
/// Instrumentalteilen im Zeitlupentempo durchlaufen.
const MAX_CHAR_MS: f64 = 190.0;

impl Line {
    /// Für jedes Zeichen (Start, Dauer) in Millisekunden.
    pub fn char_times(&self) -> Vec<(u64, u64)> {
        let chars: Vec<char> = self.text.chars().collect();
        let whole = [(0, self.start)];
        let marks: &[(usize, u64)] = if self.words.is_empty() { &whole } else { &self.words };
        let mut out = Vec::with_capacity(chars.len());
        for (i, &(from, start)) in marks.iter().enumerate() {
            let (to, end) = marks.get(i + 1).copied().unwrap_or((chars.len(), self.end));
            let part = &chars[from.min(chars.len())..to.clamp(from, chars.len())];
            let sum: f64 = part.iter().copied().map(weight).sum();
            let span = (end.saturating_sub(start) as f64).min(part.len() as f64 * MAX_CHAR_MS).max(1.0);
            let mut t = start as f64;
            for &c in part {
                let d = span * weight(c) / sum;
                out.push((t.round() as u64, d.round().max(1.0) as u64));
                t += d;
            }
        }
        out
    }
}

/// Index der Zeile, die gerade dran ist.
pub fn active_line(lines: &[Line], pos: u64) -> Option<usize> {
    lines.partition_point(|l| l.start <= pos).checked_sub(1)
}

/// Klassisches LRC: `[mm:ss.xx] Text`, auch mit mehreren Zeitstempeln pro Zeile
/// und Wortzeiten in spitzen Klammern.
pub fn parse_lrc(src: &str, duration: u64) -> Vec<Line> {
    let mut lines = vec![];
    for raw in src.lines() {
        let mut rest = raw.trim();
        let mut stamps = vec![];
        while let Some((tag, tail)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(t) = stamp(tag) else { break };
            stamps.push(t);
            rest = tail.trim_start();
        }
        let (text, words) = split_words(rest);
        lines.extend(stamps.into_iter().map(|start| Line { start, end: 0, text: text.clone(), words: words.clone() }));
    }
    finish(lines, duration)
}

fn stamp(s: &str) -> Option<u64> {
    let (m, s) = s.trim().split_once(':')?;
    let s: f64 = s.replace(':', ".").parse().ok()?;
    Some(m.parse::<u64>().ok()? * 60_000 + (s * 1000.0).round() as u64)
}

fn split_words(s: &str) -> (String, Vec<(usize, u64)>) {
    let mut text = String::new();
    let mut words = vec![];
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        text.push_str(&rest[..i]);
        match rest[i + 1..].split_once('>') {
            Some((tag, tail)) if stamp(tag).is_some() => {
                words.push((text.chars().count(), stamp(tag).unwrap()));
                rest = tail.strip_prefix(' ').filter(|_| text.is_empty() || text.ends_with(' ')).unwrap_or(tail);
            }
            _ => {
                text.push('<');
                rest = &rest[i + 1..];
            }
        }
    }
    text.push_str(rest);
    let text = text.trim_end().to_string();
    let len = text.chars().count();
    words.retain(|w| w.0 < len);
    (text, words)
}

/// Sortiert und ergänzt fehlende Endzeiten.
fn finish(mut lines: Vec<Line>, duration: u64) -> Vec<Line> {
    lines.sort_by_key(|l| l.start);
    for i in 0..lines.len() {
        let next = lines.get(i + 1).map_or(duration.max(lines[i].start + 3000), |n| n.start);
        let l = &mut lines[i];
        l.end = if l.end > l.start { l.end.min(next.max(l.start + 1)) } else { next };
        // Beginnt das erste Wort nicht am Zeilenanfang, gehört der Anfang zum ersten Wort.
        if let Some(first) = l.words.first_mut() {
            first.0 = 0;
        }
    }
    lines
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    lines: Vec<FileLine>,
}
#[derive(Deserialize)]
struct FileLine {
    #[serde(default)]
    text: String,
    start_ms: u64,
    #[serde(default)]
    end_ms: u64,
    #[serde(default)]
    words: Vec<FileWord>,
}
#[derive(Deserialize)]
struct FileWord {
    #[serde(default)]
    text: String,
    start_ms: u64,
}

/// Das neuere Format von LRCLIB mit genauen End- und Wortzeiten.
pub fn parse_file(yaml: &str, duration: u64) -> Vec<Line> {
    let Ok(f) = serde_yaml_ng::from_str::<File>(yaml) else { return vec![] };
    let lines = f
        .lines
        .into_iter()
        .map(|l| {
            let mut words = vec![];
            let mut at = 0; // Byte-Position in der Zeile
            for w in &l.words {
                let t = w.text.trim();
                if let Some(i) = l.text[at..].find(t).filter(|_| !t.is_empty()) {
                    words.push((l.text[..at + i].chars().count(), w.start_ms));
                    at += i + t.len();
                }
            }
            Line { start: l.start_ms, end: l.end_ms, text: l.text, words }
        })
        .collect();
    finish(lines, duration)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Entry {
    duration: Option<f64>,
    instrumental: Option<bool>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
    // Heißt in der Antwort wirklich so, ohne Großbuchstaben.
    #[serde(rename = "lyricsfile")]
    file: Option<String>,
}

impl Entry {
    fn read(self, duration: u64) -> Lyrics {
        if self.instrumental == Some(true) {
            return Lyrics::Instrumental;
        }
        let file = self.file.map(|f| parse_file(&f, duration)).unwrap_or_default();
        let lines = if file.is_empty() {
            self.synced_lyrics.map(|s| parse_lrc(&s, duration)).unwrap_or_default()
        } else {
            file
        };
        if !lines.is_empty() {
            return Lyrics::Synced(lines);
        }
        self.plain_lyrics.filter(|p| !p.trim().is_empty()).map_or(Lyrics::Missing, Lyrics::Plain)
    }
}

/// `Titel - Remastered 2011` oder `Titel (feat. X)` → `Titel`
fn plain_title(t: &str) -> &str {
    let cut = [" - ", " (feat", " [feat", " (with ", " (Remaster"].iter().filter_map(|m| t.find(m)).min();
    t[..cut.unwrap_or(t.len())].trim()
}

/// Übertragen werden nur Titel, Künstler, Album und Länge.
pub async fn fetch(http: &reqwest::Client, t: &Track) -> Result<Lyrics, String> {
    let Some(artist) = t.artists.first().map(|a| a.name.clone()) else { return Ok(Lyrics::Missing) };
    let album = t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default();
    let secs = t.duration_ms as f64 / 1000.0;
    let get = |path: &'static str, q: Vec<(&'static str, String)>| async move {
        let r = http.get(format!("{BASE}/{path}")).query(&q).timeout(Duration::from_secs(15)).send().await;
        r.map_err(|_| "Der Dienst für Songtexte ist nicht erreichbar.".to_string())
    };
    let exact = get(
        "get",
        vec![
            ("track_name", t.name.clone()),
            ("artist_name", artist.clone()),
            ("album_name", album),
            ("duration", secs.round().to_string()),
        ],
    )
    .await?;
    let mut best = Lyrics::Missing;
    if exact.status().is_success() {
        best = exact.json::<Entry>().await.unwrap_or_default().read(t.duration_ms);
        if matches!(best, Lyrics::Synced(_) | Lyrics::Instrumental) {
            return Ok(best);
        }
    }
    // Andere Fassung desselben Titels: nur mit fast gleicher Länge, sonst passen die Zeiten nicht.
    let found = get("search", vec![("track_name", plain_title(&t.name).into()), ("artist_name", artist)]).await?;
    let off = |e: &Entry| (e.duration.unwrap_or(0.0) - secs).abs();
    let mut hits: Vec<Entry> = found.json().await.unwrap_or_default();
    hits.retain(|e| off(e) <= 3.0);
    hits.sort_by(|a, b| off(a).total_cmp(&off(b)));
    for h in hits {
        match h.read(t.duration_ms) {
            s @ Lyrics::Synced(_) => return Ok(s),
            p @ Lyrics::Plain(_) if best == Lyrics::Missing => best = p,
            _ => {}
        }
    }
    Ok(best)
}

/// Eigene Zeilen für den Demo-Modus, passend zu den erfundenen Songs.
pub fn demo(t: &Track) -> Lyrics {
    const LINES: [&str; 12] = [
        "Das Licht im Treppenhaus geht an",
        "Ich zähl die Stufen bis nach oben",
        "Der Aufzug summt in Kupferblau",
        "Und irgendwer hat Staub gewoben",
        "",
        "Dreh die Schrauben an der Nacht",
        "Bis der ganze Himmel klingt",
        "Wer hat das Radio wach gemacht",
        "Das von Zahnrädern singt",
        "",
        "Morgen rosten wir im Regen",
        "Heute drehen wir uns noch",
    ];
    let mut at = 1500;
    let lines = (0..)
        .map(|i| {
            let start = at;
            at += if LINES[i % 12].is_empty() { 5000 } else { 3600 + (i as u64 * 37 % 5) * 150 };
            Line { start, end: 0, text: LINES[i % 12].into(), words: vec![] }
        })
        .take_while(|l| l.start + 4000 < t.duration_ms)
        .collect();
    Lyrics::Synced(finish(lines, t.duration_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrc_lines_and_repeats() {
        let l = parse_lrc("[ti:Test]\n[00:10.50] Hallo Welt\n[00:02.00][00:20.00]Wieder da\n", 25_000);
        let s: Vec<_> = l.iter().map(|l| (l.start, l.end, l.text.as_str())).collect();
        assert_eq!(s, [(2000, 10_500, "Wieder da"), (10_500, 20_000, "Hallo Welt"), (20_000, 25_000, "Wieder da")]);
        assert_eq!(active_line(&l, 0), None);
        assert_eq!(active_line(&l, 10_500), Some(1));
        assert_eq!(active_line(&l, 99_000), Some(2));
    }

    #[test]
    fn letters_follow_word_times() {
        let l = parse_lrc("[00:01.00] <00:01.00> Oh <00:02.00> süßer <00:04.00> Rost", 5000);
        assert_eq!(l[0].text, "Oh süßer Rost");
        let t = l[0].char_times();
        assert_eq!(t.len(), l[0].text.chars().count());
        assert_eq!((t[0].0, t[3].0, t[9].0), (1000, 2000, 4000));
        assert!(t.windows(2).all(|w| w[0].0 <= w[1].0));
        assert!(t.last().unwrap().0 + t.last().unwrap().1 <= 5001);
    }

    #[test]
    fn short_line_before_long_break_is_not_stretched() {
        let l = parse_lrc("[00:00.00] Rost\n[01:00.00] Regen", 70_000);
        let t = l[0].char_times();
        assert!(t[3].0 + t[3].1 <= 4 * MAX_CHAR_MS as u64 + 2);
    }

    #[test]
    fn file_format_with_words() {
        let y = "version: '1.0'\nlines:\n- text: Rost und Regen\n  start_ms: 1000\n  end_ms: 2500\n  words:\n  - text: 'Rost '\n    start_ms: 1000\n  - text: 'und '\n    start_ms: 1400\n  - text: Regen\n    start_ms: 1800\n- text: Ende\n  start_ms: 3000\n";
        let l = parse_file(y, 9000);
        assert_eq!(l[0].words, [(0, 1000), (5, 1400), (9, 1800)]);
        assert_eq!((l[0].end, l[1].end), (2500, 9000));
        assert!(parse_file("kein: [yaml", 1).is_empty());
    }

    #[test]
    fn titles() {
        assert_eq!(plain_title("Lied - Remastered 2011"), "Lied");
        assert_eq!(plain_title("Lied (feat. Wer)"), "Lied");
        assert_eq!(plain_title("Lied"), "Lied");
    }
}
