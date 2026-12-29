//! The long-term statistic: every hosted round, one line per player in `config/HostTools/stats.tsv`. An early death is being killed by
//! somebody else before the first meeting; it is only counted over rounds the player was not Impostor, those almost never die early.
use crate::prelude::*;
use std::collections::HashMap;
use std::io::Write;

/// A player who lived to the end; other values are the reasons of The Other Roles.
pub const SURVIVED: i32 = -1;
pub const DISCONNECT: i32 = 2;
/// Kill, Guess, WitchExile, Bomb, Arson
pub fn is_kill(reason: i32) -> bool { matches!(reason, 1 | 3 | 7 | 8 | 9) }
/// One player in one round. `end` (seconds since 1970, UTC) stands for the round, `team`: 0 crew, 1 Impostor, 2 neutral. `share` is the
/// survived part of the playing time, `death_at` its second; negative when there is none.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Entry {
    pub start: i64, pub end: i64, pub length: f32, pub map_id: i32, pub map: String, pub players: i32, pub code: String, pub name: String, pub team: i32, pub role: String,
    pub won: bool, pub reason: i32, pub killer: String, pub meetings: i32, pub kills: i32, pub share: f32, pub death_at: f32, pub first: bool,
}
impl Entry {
    fn killed(&self) -> bool { is_kill(self.reason) && !self.killer.is_empty() && self.killer != self.code }
    fn early(&self) -> bool { self.killed() && self.meetings == 0 }
    fn line(&self) -> String {
        use crate::tools::field;
        let bit = |b: bool| if b { "1" } else { "0" };
        [self.start.to_string(), self.end.to_string(), short(self.length, 1), self.map_id.to_string(), field(&self.map), self.players.to_string(), field(&self.code), field(&self.name), self.team.to_string(), field(&self.role),
            bit(self.won).into(), self.reason.to_string(), field(&self.killer), self.meetings.to_string(), self.kills.to_string(), short(self.share, 3), short(self.death_at, 1), bit(self.first).into()].join("\t")
    }
    fn read(line: &str) -> Option<Entry> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 18 { return None; }
        let i = |n: usize| f[n].trim().parse::<i32>().unwrap_or(0);
        let x = |n: usize| f[n].trim().parse::<f32>().unwrap_or(-1.0);
        Some(Entry { start: f[0].trim().parse().ok()?, end: f[1].trim().parse().unwrap_or(0), length: x(2), map_id: i(3), map: f[4].into(), players: i(5), code: f[6].into(), name: f[7].into(), team: i(8), role: f[9].into(),
            won: f[10] == "1", reason: i(11), killer: f[12].into(), meetings: i(13), kills: i(14), share: x(15), death_at: x(16), first: f[17] == "1" })
    }
}
/// ToString("0.###")
pub fn short(v: f32, digits: usize) -> String { let t = format!("{v:.digits$}"); let t = if digits > 0 { t.trim_end_matches('0').trim_end_matches('.') } else { &t }; if t == "-0" { "0".into() } else { t.into() } }

#[derive(Default)]
struct Store { all: Vec<Entry> }
static S: MainCell<RefCell<Option<Store>>> = MainCell::new(RefCell::new(None));
fn store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    f(S.borrow_mut().get_or_insert_with(|| {
        let text = std::fs::read(crate::tools::dir().join("stats.tsv")).map_or(String::new(), |b| String::from_utf8_lossy(&b).into_owned());
        let all: Vec<Entry> = text.trim_start_matches('\u{feff}').lines().filter_map(Entry::read).collect();
        if !all.is_empty() { info!("[HostStats] loaded {} round(s).", rounds(&all)); }
        Store { all }
    }))
}
/// Takes a finished round over. The same round twice counts once.
pub fn add(mut round: Vec<Entry>) {
    let Some(end) = round.first().map(|e| e.end) else { return };
    if store(|s| s.all.iter().any(|e| e.end == end)) { return; }
    mark_first(&mut round);
    let dir = crate::tools::dir();
    let text: String = round.iter().map(|e| e.line() + "\r\n").collect();
    let saved = std::fs::create_dir_all(&dir).and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(dir.join("stats.tsv"))).and_then(|mut f| f.write_all(text.as_bytes()));
    if let Err(e) = saved { warning!("[HostStats] save failed: {e}"); }
    info!("[HostStats] round kept: {} player(s), map {}, {} early death(s), first victim {}.", round.len(), round[0].map, round.iter().filter(|e| e.early()).count(), round.iter().find(|e| e.first).map_or("-", |e| &e.name));
    store(|s| s.all.append(&mut round));
}
/// The first victim: killed first, by time or else by share.
fn mark_first(round: &mut [Entry]) { if let Some(e) = round.iter_mut().filter(|e| e.killed()).min_by(|a, b| { let t = |e: &Entry| if e.death_at >= 0.0 { e.death_at } else { e.share * 100_000.0 }; t(a).total_cmp(&t(b)) }) { e.first = true; } }

// ---------------------------------------------------------------------------------------------- the evaluation

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Period { Today, Week, Month, All }
/// Since when the period runs, in seconds of the local clock. "Today" starts at six in the morning: an evening past midnight stays one evening.
fn since(p: Period, now: i64) -> i64 {
    const DAY: i64 = 86400;
    match p { Period::Today => { let six = now.div_euclid(DAY) * DAY + 6 * 3600; if now >= six { six } else { six - DAY } } Period::Week => now - 7 * DAY, Period::Month => now - 30 * DAY, Period::All => i64::MIN }
}
pub fn within(p: Period) -> Vec<Entry> {
    let (local, utc) = (kit::Clock::now().seconds(), kit::Clock::utc().seconds());
    let from = since(p, local).saturating_sub(local - utc);
    store(|s| s.all.iter().filter(|e| p == Period::All || e.end >= from).cloned().collect())
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person { pub code: String, pub name: String, pub rounds: i32, pub impostor: i32, pub early: i32, pub first: i32, pub wins: i32, pub kills: i32, pub share: (f64, i32), pub death_at: (f64, i32) }
impl Person {
    pub fn others(&self) -> i32 { self.rounds - self.impostor }
    pub fn early_rate(&self) -> f32 { part(self.early, self.others()) }
    pub fn win_rate(&self) -> f32 { part(self.wins, self.rounds) }
}
fn part(n: i32, of: i32) -> f32 { if of == 0 { 0.0 } else { n as f32 / of as f32 } }
/// None without a value.
pub fn mean(v: (f64, i32)) -> Option<f32> { (v.1 > 0).then(|| (v.0 / v.1 as f64) as f32) }
pub fn people(list: &[Entry]) -> Vec<Person> {
    let mut all: Vec<Person> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    let mut sorted: Vec<&Entry> = list.iter().filter(|e| !e.code.is_empty()).collect();
    sorted.sort_by_key(|e| e.end);
    for e in sorted {
        let i = *at.entry(&e.code).or_insert_with(|| { all.push(Person { code: e.code.clone(), ..Person::default() }); all.len() - 1 });
        let p = &mut all[i];
        p.name = e.name.clone(); // the newest one
        p.rounds += 1;
        p.impostor += (e.team == 1) as i32;
        p.early += (e.early() && e.team != 1) as i32;
        p.first += e.first as i32;
        p.wins += e.won as i32;
        p.kills += e.kills;
        if e.share >= 0.0 && e.reason != DISCONNECT { p.share.0 += e.share as f64; p.share.1 += 1; }
        if e.killed() && e.death_at >= 0.0 { p.death_at.0 += e.death_at as f64; p.death_at.1 += 1; }
    }
    all
}
fn by_round(list: &[Entry]) -> Vec<Vec<&Entry>> {
    let (mut all, mut at): (Vec<Vec<&Entry>>, HashMap<i64, usize>) = (Vec::new(), HashMap::new());
    for e in list { let i = *at.entry(e.end).or_insert_with(|| { all.push(Vec::new()); all.len() - 1 }); all[i].push(e); }
    all
}
pub fn rounds(list: &[Entry]) -> usize { by_round(list).len() }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map { pub name: String, pub rounds: i32, seats: i32, early: i32, length: f64 }
impl Map { pub fn early_rate(&self) -> f32 { part(self.early, self.seats) } pub fn mean_length(&self) -> f32 { (self.length / self.rounds.max(1) as f64) as f32 } }
/// The one played most first.
pub fn maps(list: &[Entry]) -> Vec<Map> {
    let mut all: Vec<Map> = Vec::new();
    for r in by_round(list) {
        let i = all.iter().position(|m| m.name == r[0].map).unwrap_or_else(|| { all.push(Map { name: r[0].map.clone(), ..Map::default() }); all.len() - 1 });
        let m = &mut all[i];
        m.rounds += 1;
        m.length += r[0].length.max(0.0) as f64;
        for e in r.iter().filter(|e| e.team != 1) { m.seats += 1; m.early += e.early() as i32; }
    }
    all.sort_by_key(|m| std::cmp::Reverse(m.rounds));
    all
}
/// `wins`: crew, Impostors, neutral, as shares of the rounds. The team of most winners has won.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overall { pub rounds: i32, pub early: f32, pub wins: [f32; 3], pub length: f32 }
pub fn overall(list: &[Entry]) -> Overall {
    let (mut seats, mut early, mut wins, mut length) = (0, 0, [0; 3], 0.0);
    let all = by_round(list);
    for r in &all {
        length += r[0].length.max(0.0) as f64;
        for e in r.iter().filter(|e| e.team != 1) { seats += 1; early += e.early() as i32; }
        let mut n = [0; 3];
        for e in r.iter().filter(|e| e.won) { n[e.team.clamp(0, 2) as usize] += 1; }
        if let Some(t) = (0..3).filter(|t| n[*t] > 0).max_by_key(|t| (n[*t], std::cmp::Reverse(*t))) { wins[t] += 1; }
    }
    let n = all.len() as i32;
    Overall { rounds: n, early: part(early, seats), wins: wins.map(|w| part(w, n)), length: if n == 0 { 0.0 } else { (length / n as f64) as f32 } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(end: i64, code: &str, team: i32, won: bool, reason: i32, killer: &str, death_at: f32) -> Entry {
        Entry { start: end - 700, end, length: 600.0, map_id: 0, map: "The Skeld".into(), players: 3, code: code.into(), name: code.to_uppercase(), team, role: "R".into(), won, reason, killer: killer.into(), share: if reason == SURVIVED { 1.0 } else { death_at / 600.0 }, death_at, ..Entry::default() }
    }
    fn round(end: i64) -> Vec<Entry> { vec![e(end, "a", 1, true, SURVIVED, "", -1.0), e(end, "b", 0, false, 1, "a", 90.0), e(end, "c", 2, false, 3, "a", 45.5), e(end, "d", 0, false, DISCONNECT, "", -1.0)] }
    #[test]
    fn file_format() {
        let mut x = round(1_800_000_000).remove(2);
        (x.first, x.share, x.kills) = (true, 0.075_84, 2);
        let line = "1799999300\t1800000000\t600\t0\tThe Skeld\t3\tc\tC\t2\tR\t0\t3\ta\t0\t2\t0.076\t45.5\t1";
        assert_eq!(x.line(), line);
        x.share = 0.076;
        assert_eq!(Entry::read(line).unwrap(), x);
        assert!(Entry::read("1\t2").is_none() && Entry::read(&line.replacen("1799999300", "x", 1)).is_none());
        for (v, d, t) in [(-1.0, 1, "-1"), (612.34, 1, "612.3"), (0.0, 3, "0"), (-0.0001, 3, "0"), (100.0, 1, "100")] { assert_eq!(short(v, d), t); }
    }
    #[test]
    fn evaluation() {
        let mut all = round(1000);
        mark_first(&mut all);
        assert_eq!(all.iter().filter(|e| e.first).map(|e| e.code.as_str()).collect::<Vec<_>>(), ["c"]);
        all.extend(round(2000).into_iter().map(|mut e| { e.map = "Polus".into(); e.meetings = 1; e.won = e.team == 0; e }));
        all.push(e(3000, "a", 0, true, SURVIVED, "", -1.0));
        let p = people(&all);
        let b = p.iter().find(|p| p.code == "b").unwrap();
        assert_eq!((b.rounds, b.others(), b.early, b.first, b.wins, mean(b.death_at)), (2, 2, 1, 0, 1, Some(90.0)));
        assert_eq!((p[0].rounds, p[0].impostor, p[0].early, mean(p[0].share), mean(p[0].death_at)), (3, 2, 0, Some(1.0), None));
        assert_eq!((rounds(&all), maps(&all)[0].name.as_str(), maps(&all)[0].early_rate(), maps(&all)[1].early_rate()), (3, "The Skeld", 0.5, 0.0));
        let o = overall(&all);
        assert_eq!((o.rounds, o.wins, o.length), (3, [2.0 / 3.0, 1.0 / 3.0, 0.0], 600.0));
        assert_eq!(overall(&[]), Overall::default());
    }
    #[test]
    fn today() {
        let d = 20_000 * 86400;
        assert_eq!((since(Period::Today, d + 7 * 3600), since(Period::Today, d + 3 * 3600)), (d + 6 * 3600, d - 18 * 3600));
        assert_eq!(since(Period::Week, d), d - 7 * 86400);
    }
}
