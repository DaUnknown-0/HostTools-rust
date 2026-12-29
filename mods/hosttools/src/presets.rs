//! Named presets: every option of every mod and the settings of the game in one file, `config/UTS-Presets/<name>.preset`:
//! "name=", "saved=", "tor=", "vanilla=" (base64 of the game's own bytes), "players=4-6" (optional), then one line per option: id, chosen
//! index, text of the value, name, with tabs between. The text counts, the index is only for a value that is no longer there.
use crate::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tor::{CustomOption, GameOptionsMenuStartPatch, CustomOption_CustomOptionType as Kind, TheOtherRolesPlugin};

pub const MAX_NAME: usize = 40;
#[derive(Clone, Debug, PartialEq)]
pub struct Entry { pub id: i32, pub chosen: i32, pub value: Option<String>, pub name: String }
/// `saved`: seconds of the local clock. `players`: the lobby sizes it is meant for, (0, 0) for none. `count`: how many options; `options`
/// itself is only filled by `open`. `stamp` changes with the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preset { pub path: PathBuf, pub name: String, pub saved: i64, pub vanilla: Option<String>, pub players: (i32, i32), pub count: usize, pub options: Vec<Entry>, stamp: u64 }
impl Preset { pub fn has_players(&self) -> bool { self.players.0 > 0 && self.players.1 >= self.players.0 } }

struct State { last: RefCell<Option<String>>, heads: RefCell<Vec<Preset>>, compared: RefCell<Vec<(PathBuf, u64, u64, usize)>> }
static S: MainCell<State> = MainCell::new(State { last: RefCell::new(None), heads: RefCell::new(Vec::new()), compared: RefCell::new(Vec::new()) });
/// The preset loaded or saved last in this session.
pub fn last_name() -> Option<String> { S.last.borrow().clone() }

// ---------------------------------------------------------------------------------------------- the files

pub fn folder() -> PathBuf { host::path(host::Dir::Config).join("UTS-Presets") }
/// The newest first, without their options. Only files that have changed are read again.
pub fn list() -> Vec<Preset> { let mut v = heads(&folder(), |_| true); v.sort_by(|a, b| b.saved.cmp(&a.saved).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))); v }
/// The files of a folder that end in ".preset".
pub fn heads(dir: &Path, wanted: impl Fn(&str) -> bool) -> Vec<Preset> {
    let mut known = S.heads.borrow_mut();
    let mut found = Vec::new();
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = f.path();
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("preset")) || !wanted(&f.file_name().to_string_lossy()) { continue; }
        let stamp = f.metadata().map_or(0, |m| stamp(&m));
        let p = match known.iter().find(|p| p.path == path && p.stamp == stamp) { Some(p) => p.clone(), None => match read(&path) { Some(mut p) => { p.options = Vec::new(); p } None => continue } };
        found.push(p);
    }
    known.retain(|p| p.path.parent() != Some(dir));
    known.extend(found.iter().cloned());
    found
}
fn stamp(m: &std::fs::Metadata) -> u64 { written(m) as u64 ^ m.len() << 40 }
fn written(m: &std::fs::Metadata) -> i64 { m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64) }
/// With all options.
pub fn read(path: &Path) -> Option<Preset> {
    let load = || -> std::io::Result<Preset> {
        let m = std::fs::metadata(path)?;
        let local = kit::Clock::now().seconds() - kit::Clock::utc().seconds();
        let mut p = Preset { path: path.into(), name: stem(path), saved: written(&m) / 1000 + local, stamp: stamp(&m), ..Preset::default() };
        p.parse(&String::from_utf8_lossy(&std::fs::read(path)?));
        if p.name.trim().is_empty() { p.name = stem(path); }
        Ok(p)
    };
    if !path.exists() { return None; }
    match load() { Ok(p) => Some(p), Err(e) => { warning!("[Presets] {} unreadable: {e}", stem(path)); None } }
}
fn stem(p: &Path) -> String { p.file_stem().map_or(String::new(), |s| s.to_string_lossy().into()) }
impl Preset {
    fn parse(&mut self, text: &str) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            if line.is_empty() || line.starts_with('#') || line.starts_with("tor=") { continue; }
            if let Some(v) = line.strip_prefix("name=") { self.name = v.trim().into(); }
            else if let Some(v) = line.strip_prefix("saved=") { if let Some(t) = read_time(v.trim()) { self.saved = t; } }
            else if let Some(v) = line.strip_prefix("vanilla=") { self.vanilla = Some(v.trim().into()); }
            else if let Some(v) = line.strip_prefix("players=") { if let Some(r) = parse_players(v) { self.players = r; } }
            else {
                let f: Vec<&str> = line.split('\t').collect();
                let (Some(id), Some(chosen)) = (f[0].trim().parse().ok(), f.get(1).and_then(|v| v.trim().parse().ok())) else { continue };
                self.options.push(Entry { id, chosen, value: f.get(2).map(|v| v.to_string()), name: f.get(3).unwrap_or(&"").to_string() });
            }
        }
        self.count = self.options.len();
    }
    fn text(&self, tor: &str) -> String {
        let mut o = format!("# UTS settings preset (TOR - Forgotten Fixes). One option per line: id, selection, value, name.\nname={}\nsaved={}\ntor={tor}\n", clean_name(&self.name), write_time(self.saved));
        if let Some(v) = self.vanilla.as_ref().filter(|v| !v.is_empty()) { o += &format!("vanilla={v}\n"); }
        if self.has_players() { o += &format!("players={}-{}\n", self.players.0, self.players.1); }
        for e in &self.options { o += &format!("{}\t{}\t{}\t{}\n", e.id, e.chosen, field(e.value.as_deref().unwrap_or("")), field(&e.name)); }
        o
    }
    fn write(&self) -> std::io::Result<()> {
        if let Some(d) = self.path.parent() { std::fs::create_dir_all(d)?; }
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        std::fs::write(&tmp, self.text(&TheOtherRolesPlugin::VersionString.to_string()))?;
        std::fs::rename(&tmp, &self.path)
    }
    /// Everything as it is set now.
    fn fill(&mut self) {
        let mut rows = options::all();
        rows.retain(|(_, r)| r.id != 0);
        rows.sort_by_key(|(_, r)| r.id);
        rows.dedup_by_key(|(_, r)| r.id);
        self.options = rows.iter().filter_map(|(o, r)| {
            let values = options::plain_values(o, r.id);
            if values.is_empty() { return None; }
            Some(Entry { id: r.id, chosen: r.chosen, value: Some(usize::try_from(r.chosen).ok().and_then(|i| values.get(i)).cloned().unwrap_or_default()), name: options::plain(&o.name().to_string()) })
        }).collect();
        self.count = self.options.len();
        self.vanilla = vanilla_now();
        self.saved = kit::Clock::now().seconds();
    }
}
fn field(s: &str) -> String { s.replace(['\t', '\n', '\r'], " ") }
fn write_time(t: i64) -> String { let c = kit::Clock::at(t); format!("{}T{}", c.date(), c.time()) }
/// "2026-12-27T13:05:09"
fn read_time(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 19 || !s.is_ascii() || (b[4], b[7], b[10], b[13], b[16]) != (b'-', b'-', b'T', b':', b':') { return None; }
    let n = |a: usize, z: usize| s[a..z].parse::<u16>().ok();
    let c = kit::Clock { year: n(0, 4)?, month: n(5, 7)?, day: n(8, 10)?, hour: n(11, 13)?, minute: n(14, 16)?, second: n(17, 19)?, milli: 0 };
    (kit::Clock::at(c.seconds()) == c).then(|| c.seconds())
}
/// Single spaces, nothing invisible, at most 40 characters.
pub fn clean_name(name: &str) -> String {
    let one: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).collect();
    let mut n = 0;
    one.chars().take_while(|c| { n += c.len_utf16(); n <= MAX_NAME }).collect::<String>().trim().into()
}
fn file_stem(name: &str) -> String {
    let s: String = clean_name(name).chars().map(|c| if c < ' ' || "\"<>|:*?\\/".contains(c) { '_' } else { c }).collect();
    let s = s.trim_matches([' ', '.']);
    if s.is_empty() { "preset".into() } else { s.into() }
}
fn same_path(a: &Path, b: &Path) -> bool { a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase() }
/// A free file for this name; `keep` counts as free.
fn file_for(name: &str, keep: Option<&Path>) -> PathBuf {
    let stem = file_stem(name);
    let mut path = folder().join(format!("{stem}.preset"));
    let mut i = 2;
    while path.exists() && !keep.is_some_and(|k| same_path(&path, k)) { path = folder().join(format!("{stem} ({i}).preset")); i += 1; }
    path
}
pub fn by_name(name: &str) -> Option<Preset> { let n = name.to_lowercase(); list().into_iter().find(|p| p.name.to_lowercase() == n) }
pub fn name_taken(name: &str, except: &Path) -> bool { let n = clean_name(name).to_lowercase(); list().iter().any(|p| !same_path(&p.path, except) && p.name.to_lowercase() == n) }

fn report<T>(what: &str, r: Result<T, String>) -> Option<T> { r.map_err(|e| warning!("[Presets] {what} failed: {e}")).ok() }
fn file_name(p: &Path) -> String { p.file_name().map_or(String::new(), |n| n.to_string_lossy().into()) }
fn made(mut p: Preset) -> Result<Preset, String> { guard(|| { p.fill(); p.write().map_err(|e| e.to_string())?; Ok(p) }).and_then(|r| r) }
/// The settings as they are now, under a new name.
pub fn save_new(name: &str) -> Option<Preset> {
    let name = clean_name(name);
    if name.is_empty() { return None; }
    let p = report(&format!("save '{name}'"), made(Preset { path: file_for(&name, None), name: name.clone(), ..Preset::default() }))?;
    info!("[Presets] saved '{name}': {} option(s){} -> {}", p.count, if p.vanilla.is_some() { " + game options" } else { "" }, file_name(&p.path));
    *S.last.borrow_mut() = Some(name);
    Some(p)
}
pub fn overwrite(p: &Preset) -> Option<Preset> {
    let new = report(&format!("overwrite '{}'", p.name), made(p.clone()))?;
    info!("[Presets] overwrote '{}': {} option(s)", new.name, new.count);
    *S.last.borrow_mut() = Some(new.name.clone());
    Some(new)
}
pub fn rename(p: &Preset, name: &str) -> bool {
    let name = clean_name(name);
    let Some(mut full) = read(&p.path).filter(|_| !name.is_empty()) else { return false };
    full.name = name.clone();
    full.path = file_for(&name, Some(&p.path));
    if report(&format!("rename '{}'", p.name), full.write().map_err(|e| e.to_string())).is_none() { return false; }
    if !same_path(&full.path, &p.path) { let _ = std::fs::remove_file(&p.path); }
    if last_name().as_ref() == Some(&p.name) { *S.last.borrow_mut() = Some(name.clone()); }
    info!("[Presets] renamed '{}' -> '{name}'", p.name);
    true
}
pub fn delete(p: &Preset) -> bool {
    if report(&format!("delete '{}'", p.name), std::fs::remove_file(&p.path).map_err(|e| e.to_string())).is_none() { return false; }
    if last_name().as_ref() == Some(&p.name) { *S.last.borrow_mut() = None; }
    info!("[Presets] deleted '{}'", p.name);
    true
}
pub fn open_folder() {
    let _ = std::fs::create_dir_all(folder());
    if let Err(e) = std::process::Command::new("explorer").arg(folder()).spawn() { warning!("[Presets] open folder: {e}"); }
}
/// The settings as they are now in a file of another tool. It is not listed among the presets.
pub fn snapshot(paths: &[(&Path, &str)]) -> Result<(), String> {
    guard(|| {
        let mut p = Preset::default();
        p.fill();
        for (path, name) in paths { p.path = path.to_path_buf(); p.name = name.to_string(); p.write().map_err(|e| e.to_string())?; }
        Ok(())
    }).and_then(|r| r)
}

// ---------------------------------------------------------------------------------------------- lobby sizes

/// The steps of the players button.
pub const BANDS: [(i32, i32); 5] = [(4, 6), (7, 9), (10, 12), (13, 15), (16, 25)];
/// "10-15", "10 - 15" or "10".
pub fn parse_players(text: &str) -> Option<(i32, i32)> {
    let n = |s: &str| { let s = s.trim(); (matches!(s.len(), 1 | 2) && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<i32>().unwrap()) };
    let (a, b) = match text.split_once('-') { Some((a, b)) => (n(a)?, n(b)?), None => { let a = n(text)?; (a, a) } };
    (a >= 1 && b >= a).then_some((a, b))
}
/// (0, 0) clears them. Options and date stay.
pub fn set_players(p: &Preset, players: (i32, i32)) -> bool {
    let Some(mut full) = read(&p.path) else { return false };
    full.players = players;
    if report(&format!("player range of '{}'", p.name), full.write().map_err(|e| e.to_string())).is_none() { return false; }
    info!("[Presets] '{}' is now meant for {}", p.name, if full.has_players() { format!("{}-{} players", players.0, players.1) } else { "no particular lobby size".into() });
    true
}
/// The narrowest range that holds this lobby size, the newest among equals.
pub fn fit_for(players: i32) -> Option<Preset> { list().into_iter().filter(|p| p.has_players() && (p.players.0..=p.players.1).contains(&players)).min_by_key(|p| p.players.1 - p.players.0) }

// ---------------------------------------------------------------------------------------------- comparing and loading

/// Which value the entry stands for.
fn resolve(values: &[String], e: &Entry) -> i32 {
    let last = values.len() as i32 - 1;
    if let Some(want) = &e.value {
        if usize::try_from(e.chosen).ok().and_then(|i| values.get(i)) == Some(want) { return e.chosen; }
        if let Some(i) = values.iter().position(|v| v == want) { return i as i32; }
        // The steps of The Other Roles add up to 1.6000003, a little different after a change of the steps.
        if let Ok(want) = want.trim().parse::<f32>() {
            let near = values.iter().enumerate().filter_map(|(i, v)| Some((i, (v.parse::<f32>().ok()? - want).abs()))).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = near.filter(|n| n.1 < 0.01) { return i as i32; }
        }
    }
    e.chosen.clamp(0, last)
}
type Now = HashMap<i32, (CustomOption, i32)>;
fn now_set() -> Now { let mut m = HashMap::new(); for (o, r) in options::all() { if r.id != 0 { m.entry(r.id).or_insert((o, r.chosen)); } } m }
/// The options of the preset that are set to something else now: option, now, then.
fn different(p: &Preset, now: &Now) -> Vec<(CustomOption, i32, i32, i32)> {
    p.options.iter().filter_map(|e| {
        let (o, chosen) = now.get(&e.id)?;
        let values = options::plain_values(o, e.id);
        if values.is_empty() { return None; }
        let then = resolve(&values, e);
        (then != *chosen).then(|| (o.clone(), e.id, *chosen, then))
    }).collect()
}
/// How many options differ from what is set now. The answer is kept until the file or a setting changes.
pub fn differences(p: &Preset) -> usize {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    for (_, r) in options::all() { (r.id, r.chosen).hash(&mut h); }
    host::data("UTS.Loc.Epoch").as_int().hash(&mut h);
    let now = h.finish();
    if let Some(k) = S.compared.borrow().iter().find(|k| k.0 == p.path && k.1 == p.stamp && k.2 == now) { return k.3; }
    let n = read(&p.path).map_or(0, |full| different(&full, &now_set()).len());
    let mut c = S.compared.borrow_mut();
    c.retain(|k| k.0 != p.path);
    if c.len() > 30 { c.remove(0); }
    c.push((p.path.clone(), p.stamp, now, n));
    n
}
/// "name: then -> now" for at most `most` options, and how many more.
pub fn diff_lines(p: &Preset, most: usize) -> Vec<String> {
    let Some(full) = read(&p.path) else { return Vec::new() };
    let all = different(&full, &now_set());
    let mut lines: Vec<String> = all.iter().take(most).map(|(o, id, now, then)| {
        let v = options::plain_values(o, *id);
        let text = |i: i32| usize::try_from(i).ok().and_then(|i| v.get(i)).map_or("", |s| s);
        format!("{}: {} -> {}", options::plain(&o.name().to_string()), text(*then), text(*now))
    }).collect();
    if full.vanilla.is_some() && full.vanilla != vanilla_now() && lines.len() < most { lines.push(tr("hostfix.tools.log_vanilla")); }
    if all.len() > most { lines.push(trf("hostfix.tools.more", &[&(all.len() - most)])); }
    lines
}
fn vanilla_now() -> Option<String> {
    let bytes = guard(|| {
        let logic = GameManager::Instance().live()?.LogicOptions();
        if logic.is_null() { return None; }
        Some(encode(GameOptionsManager::Instance().gameOptionsFactory().ToBytes(logic.currentGameOptions(), false).slice()))
    });
    bytes.unwrap_or_else(|e| { warning!("[Presets] game options not readable: {e}"); None })
}
pub fn can_load() -> bool { now::am_host() && GameManager::Instance().alive() && now::lobby_screen().is_some() }

pub struct Loaded { pub changed: usize, pub unknown: usize, pub packets: i32 }
/// Sets what differs and sends only that.
pub fn load(p: &Preset) -> Result<Loaded, String> {
    if !can_load() { return Err("host only, in the lobby".into()); }
    let full = read(&p.path).ok_or("file unreadable")?;
    let now = now_set();
    let unknown = full.options.iter().filter(|e| e.id != 0 && !now.contains_key(&e.id)).count();
    let rows = different(&full, &now);
    if !rows.is_empty() {
        let set = options::saved_once(|| for (o, _, _, to) in &rows { o.set_selection(*to); let _ = guard(|| options::set_entry(o, *to)); });
        if let Err(e) = set { warning!("[Presets] TOR config save: {e}"); }
        for (o, _, _, to) in &rows { show_row(o, *to); let _ = guard(|| { let f = o.onChange(); if !f.is_null() { il2::own::call(&f); } }); }
    }
    let vanilla = full.vanilla.as_ref().filter(|v| !v.is_empty()).is_some_and(|v| guard(|| set_vanilla(v)).unwrap_or_else(|e| { warning!("[Presets] game options not applied: {e}"); false }));
    let _ = guard(refresh_menu);
    let packets = uts::send_paced(&rows.iter().map(|r| r.1).collect::<Vec<_>>());
    *S.last.borrow_mut() = Some(full.name.clone());
    info!("[Presets] loaded '{}': {} changed, {} unchanged, {unknown} unknown (mod not installed){}, {packets} packet(s) to send.", full.name, rows.len(), full.options.len() - unknown - rows.len(), if vanilla { ", game options applied" } else { "" });
    Ok(Loaded { changed: rows.len(), unknown, packets })
}
/// The row of an open settings menu follows.
pub fn show_row(o: &CustomOption, to: i32) {
    let _ = guard(|| {
        let Some(row) = o.optionBehaviour().live().map(|b| b.obj().cast::<StringOption>()).filter(|b| b.alive()) else { return };
        row.set_Value(to);
        row.set_oldValue(to);
        if let Some(t) = row.ValueText().live() { t.set_text(options::value(o, to)); }
    });
}
fn set_vanilla(text: &str) -> bool {
    let m = GameOptionsManager::Instance();
    let o = m.gameOptionsFactory().FromBytes(bytes(&decode(text).expect("not base64")));
    if o.is_null() || o.Version() < 8 { return false; }
    m.set_GameHostOptions(o);
    m.set_CurrentGameOptions(o);
    let logic = GameManager::Instance().LogicOptions();
    logic.SetGameOptions(o);
    logic.SyncOptions();
    let _ = guard(CustomOption::saveVanillaOptions);
    true
}
/// The Other Roles builds all tabs of an open menu again, as when its preset is switched.
fn refresh_menu() { for (kind, menu) in GameOptionsMenuStartPatch::currentGOMs().to_vec() { if menu.alive() { let _ = guard(|| GameOptionsMenuStartPatch::updateGameOptionsMenu(Kind(kind as i32), menu)); } } }

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn encode(b: &[u8]) -> String {
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { out.push(if i <= c.len() { LETTERS[(v >> (18 - 6 * i)) as usize & 63] as char } else { '=' }); }
    }
    out
}
fn decode(s: &str) -> Option<Vec<u8>> {
    let s: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    if s.len() % 4 != 0 { return None; }
    let pad = s.iter().rev().take_while(|c| **c == b'=').count();
    if pad > 2 { return None; }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    for c in s[..s.len() - pad].chunks(4) {
        let mut v = 0;
        for x in c { v = v << 6 | LETTERS.iter().position(|l| l == x)? as u32; }
        out.extend(&(v << (6 * (4 - c.len()))).to_be_bytes()[1..c.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_format() {
        let text = "# UTS settings preset (TOR - Forgotten Fixes). One option per line: id, selection, value, name.\nname=Evening\nsaved=2026-12-27T13:05:09\ntor=4.8.0\nvanilla=CQg=\nplayers=10-15\n1\t2\tOn\tSheriff\n300\t0\t\t\n";
        let mut p = Preset::default();
        p.parse(text);
        assert_eq!((p.name.as_str(), p.players, p.count, p.vanilla.as_deref(), write_time(p.saved).as_str()), ("Evening", (10, 15), 2, Some("CQg="), "2026-12-27T13:05:09"));
        assert_eq!(p.text("4.8.0"), text);
        p.parse("name=Other\r\nsaved=yesterday\r\nplayers=x\r\nx\t1\r\n7\r\n8\t1\r\n");
        assert_eq!((p.name.as_str(), p.players, p.count, p.options[2].value.clone()), ("Other", (10, 15), 3, None));
    }
    #[test]
    fn names() {
        assert_eq!(clean_name("  a \t b\u{7}c\n"), "a bc");
        assert_eq!(clean_name(&"x".repeat(60)).len(), 40);
        for (a, b) in [("a/b:c", "a_b_c"), (" .. ", "preset"), ("x.", "x")] { assert_eq!(file_stem(a), b); }
    }
    #[test]
    fn players() { for (t, r) in [("10-15", Some((10, 15))), (" 10 - 15 ", Some((10, 15))), ("7", Some((7, 7))), ("15-10", None), ("0", None), ("100", None), ("a", None), ("", None), ("3-", None)] { assert_eq!(parse_players(t), r, "{t}"); } }
    #[test]
    fn values() {
        let v: Vec<String> = ["0.5", "1.6000003", "Off"].map(String::from).to_vec();
        let e = |chosen, value: Option<&str>| Entry { id: 1, chosen, value: value.map(String::from), name: String::new() };
        for (x, r) in [(e(1, Some("1.6000003")), 1), (e(0, Some("Off")), 2), (e(0, Some("1.6")), 1), (e(2, Some("9")), 2), (e(9, Some("x")), 2), (e(-1, None), 0)] { assert_eq!(resolve(&v, &x), r, "{x:?}"); }
    }
    #[test]
    fn base64() { for (b, t) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foobar", "Zm9vYmFy")] { assert_eq!((encode(b.as_bytes()), decode(t).unwrap()), (t.to_string(), b.as_bytes().to_vec())); } assert!(decode("Zg").is_none() && decode("Zm9$").is_none()); }
    #[test]
    fn times() { assert_eq!(read_time("2026-02-30T00:00:00"), None); assert_eq!(read_time("1970-01-02T00:00:01"), Some(86401)); }
}
