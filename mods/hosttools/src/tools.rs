//! What the tools of the panel do. All of it is local: files in `config/HostTools`, lines in the host's own chat, entries of the lobby menu.
//! Only a loaded preset and the removal of a blocked player go out.
use crate::prelude::*;
use crate::presets::{self, Preset};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub fn dir() -> PathBuf { host::path(host::Dir::Config).join("HostTools") }
fn lines(name: &str) -> Vec<String> { std::fs::read(dir().join(name)).map_or(Vec::new(), |b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').lines().map(String::from).collect()) }
fn write(name: &str, lines: impl Iterator<Item = String>) {
    let text: String = lines.map(|l| l + "\r\n").collect();
    if let Err(e) = std::fs::create_dir_all(dir()).and_then(|_| std::fs::write(dir().join(name), text)) { warning!("[HostTools] {name}: {e}"); }
}
/// A text as one field of a file with tabs.
pub fn field(s: &str) -> String { s.replace(['\t', '\n', '\r'], " ").trim().into() }
pub fn in_lobby() -> bool { hosting() && now::lobby_screen().is_some() }
pub fn name_of(p: PlayerControl) -> String { let n = people::name(p); if n.is_empty() { "?".into() } else { n } }
/// Who that is, across lobbies and renames. None before anything is known.
pub fn key_of(p: PlayerControl) -> Option<String> { Some(people::key(p)).filter(|k| !k.is_empty()) }
fn clients() -> Vec<ClientData> { now::client().map_or(Vec::new(), |c| { let me = c.ClientId(); c.allClients().iter().filter(|x| !x.is_null() && x.Id() != me).collect() }) }
/// The other players of the lobby who have a character already: client id and character.
pub fn others() -> Vec<(i32, PlayerControl)> { clients().iter().filter_map(|c| Some((c.Id(), c.Character().live()?))).collect() }

// ---------------------------------------------------------------------------------------------- the start check

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind { Block, Warn, Info }
/// What stands in the way of the start, the worst first.
pub fn start_check() -> Vec<(Kind, String)> {
    let mut list: Vec<(Kind, String)> = Vec::new();
    let mut add = |kind: Kind, text: &str| { let t = options::plain(text); if !t.is_empty() && !list.iter().any(|x| x.1 == t) { list.push((kind, t)); } };
    let steps: [&dyn Fn(&mut dyn FnMut(Kind, &str)); 5] = [&connecting, &start_button, &mods, &lights, &hints];
    for s in steps { if let Err(e) = guard(|| s(&mut add)) { warning!("[StartCheck] {e}"); } }
    list.sort_by_key(|x| x.0);
    list
}
/// The same, at most a second old.
pub fn checked<R>(f: impl FnOnce(&[(Kind, String)]) -> R) -> R {
    static C: MainCell<RefCell<(f32, Vec<(Kind, String)>)>> = MainCell::new(RefCell::new((-10.0, Vec::new())));
    let t = engine::real_time();
    if t - C.borrow().0 > 1.0 { let list = start_check(); *C.borrow_mut() = (t, list); }
    f(&C.borrow().1)
}
fn connecting(add: &mut dyn FnMut(Kind, &str)) {
    for c in clients() { if !c.Character().alive() { let n = c.PlayerName().to_string(); add(Kind::Block, &trf("hostfix.tools.check_connecting", &[&if n.is_empty() { format!("#{}", c.Id()) } else { n }])); } }
}
/// The mods that lock the start say so above the button, Forgotten Fixes in Rust in a text of its own.
fn start_button(add: &mut dyn FnMut(Kind, &str)) {
    let Some(l) = now::lobby_screen().filter(|l| l.startState() != GameStartManager_StartingStates::Countdown) else { return };
    let above = l.GameStartText().live().filter(|_| l.GameStartTextParent().live().is_some_and(|p| p.activeInHierarchy()));
    for t in [above, GameObject::Find("UTSLobbyText").live().and_then(|g| g.get::<TextMeshPro>().live())].into_iter().flatten() { for line in obstacles(&t.text().to_string()) { add(Kind::Block, line); } }
    if l.StartButton().live().and_then(|b| b.get::<Collider2D>().live()).is_some_and(|c| !c.enabled()) && !panels::blocking() { add(Kind::Block, &tr("hostfix.tools.check_button_locked")); }
}
/// "All players match ✓" stands there too.
fn obstacles(text: &str) -> impl Iterator<Item = &str> { text.split('\n').filter(|l| !options::plain(l).ends_with('✓')) }
fn mods(add: &mut dyn FnMut(Kind, &str)) {
    if !uts::loaded() { return; }
    for (id, p) in others() { if !uts::has_mod(id) { add(Kind::Warn, &trf("hostfix.tools.check_no_mod", &[&name_of(p)])); } }
    for line in uts::mismatch().split('\n') { add(Kind::Warn, line); }
}
fn lights(add: &mut dyn FnMut(Kind, &str)) { for c in uts::connections() { if c.level == uts::Level::Red { add(Kind::Warn, &trf("hostfix.tools.check_connection", &[&c.name])); } } }
fn hints(add: &mut dyn FnMut(Kind, &str)) {
    let n = others().len() as i32 + 1;
    if let Some(p) = presets::fit_for(n) { let d = presets::differences(&p); if d > 0 { add(Kind::Info, &trf("hostfix.tools.check_preset", &[&p.name, &n, &d])); } }
    if let Some(name) = plan_offer() { add(Kind::Info, &trf("hostfix.tools.check_plan", &[&name])); }
}

// ---------------------------------------------------------------------------------------------- the settings of the last rounds

const KEEP: usize = 10;
fn round_dir() -> PathBuf { dir().join("rounds") }
fn is_round(name: &str) -> bool { name.starts_with("round-") }
/// The newest first.
pub fn rounds() -> Vec<Preset> { let mut v = presets::heads(&round_dir(), is_round); v.sort_by_key(|p| std::cmp::Reverse(p.saved)); v }
fn last_hosted() -> PathBuf { dir().join("last-hosted.preset") }
fn remember() { if let Err(e) = presets::snapshot(&[(&last_hosted(), "last hosted")]) { warning!("[SettingsRescue] remember failed: {e}"); } }
patch! { ROUND = ShipStatus::M_Start, (this: ShipStatus); postfix {
    static NUMBER: MainCell<Cell<i32>> = MainCell::new(Cell::new(0));
    if !hosting() { return; }
    NUMBER.set(NUMBER.get() + 1);
    let t = kit::Clock::now();
    let file = round_dir().join(format!("round-{}-{}.preset", t.date().replace('-', ""), t.time().replace(':', "")));
    let name = trf("hostfix.tools.log_round_name", &[&NUMBER.get(), &&t.time()[..5]]);
    if let Err(e) = presets::snapshot(&[(&file, &name), (&last_hosted(), "last hosted")]) { warning!("[SettingsLog] snapshot failed: {e}"); return; }
    let mut old: Vec<PathBuf> = std::fs::read_dir(round_dir()).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "preset") && p.file_name().is_some_and(|n| is_round(&n.to_string_lossy()))).collect();
    old.sort();
    old.reverse();
    for f in old.iter().skip(KEEP) { let _ = std::fs::remove_file(f); }
} }

// ---------------------------------------------------------------------------------------------- the settings this player hosted with last

/// `since`: since when he is host, infinite once the settings have been compared.
struct Rescue { offer: RefCell<Option<(Preset, usize)>>, since: Cell<Option<f32>> }
static RESCUE: MainCell<Rescue> = MainCell::new(Rescue { offer: RefCell::new(None), since: Cell::new(None) });
/// How many options differ, while they are offered.
pub fn rescue_offer() -> Option<usize> { RESCUE.offer.borrow().as_ref().map(|o| o.1) }
fn no_rescue() { RESCUE.since.set(None); *RESCUE.offer.borrow_mut() = None; }
patch! { LEAVE = AmongUsClient::M_ExitGame, (this: AmongUsClient, reason: DisconnectReasons); prefix {
    if RESCUE.since.get().is_some() && rescue_offer().is_none() && in_lobby() { remember(); }
    no_rescue();
    Run
} }
fn rescue_tick() {
    if !in_lobby() { return; }
    let t = engine::real_time();
    let Some(since) = RESCUE.since.get() else { return RESCUE.since.set(Some(t)) };
    if t - since < 6.0 || since == f32::INFINITY { return; } // the options of the lobby settle first
    RESCUE.since.set(Some(f32::INFINITY));
    let Some(p) = presets::read(&last_hosted()) else { return };
    let n = presets::differences(&p);
    if n == 0 { return; }
    let c = kit::Clock::at(p.saved);
    say(&trf("hostfix.tools.rescue_chat", &[&n, &format!("{:02}.{:02}. {}", c.day, c.month, &c.time()[..5])]));
    info!("[SettingsRescue] host again, {n} option(s) differ from the last hosted settings ({} {}): offered.", c.date(), &c.time()[..5]);
    *RESCUE.offer.borrow_mut() = Some((p, n));
}
pub fn load_rescue() {
    let Some((p, _)) = RESCUE.offer.borrow_mut().take() else { return };
    say(&match presets::load(&p) { Err(e) => trf("hostfix.presets.load_failed", &[&e]), Ok(r) => trf("hostfix.tools.rescue_loaded", &[&r.changed, &r.packets]) });
}

// ---------------------------------------------------------------------------------------------- the evening plan

#[derive(Clone, PartialEq, Debug)]
pub struct Step { pub rounds: i32, pub preset: String }
fn parse_steps(lines: &[String]) -> Vec<Step> { lines.iter().filter_map(|l| { let mut f = l.split('\t'); Some(Step { rounds: f.next()?.trim().parse::<i32>().ok()?.clamp(1, 20), preset: f.next()?.trim().into() }) }).collect() }
/// `at`: the step and how many of its rounds are over, while the plan runs. `offer`: the preset it wants loaded. `chat` waits until the host is
/// back in the lobby.
#[derive(Default)]
struct Plan { steps: Option<Vec<Step>>, at: Option<(usize, i32)>, offer: Option<String>, chat: Option<String> }
static PLAN: MainCell<RefCell<Plan>> = MainCell::new(RefCell::new(Plan { steps: None, at: None, offer: None, chat: None }));
fn plan<R>(f: impl FnOnce(&mut Plan) -> R) -> R {
    if PLAN.borrow().steps.is_none() { let s = parse_steps(&lines("evening-plan.txt")); PLAN.borrow_mut().steps = Some(s); }
    f(&mut PLAN.borrow_mut())
}
pub fn steps() -> Vec<Step> { plan(|p| p.steps.clone().unwrap()) }
pub fn set_steps(s: Vec<Step>) { write("evening-plan.txt", s.iter().map(|s| format!("{}\t{}", s.rounds, field(&s.preset)))); plan(|p| p.steps = Some(s)) }
pub fn plan_at() -> Option<(usize, i32)> { plan(|p| p.at) }
pub fn plan_offer() -> Option<String> { plan(|p| p.offer.clone()) }
pub fn start_plan() { if !steps().is_empty() { offer_step(0); } }
pub fn stop_plan() { plan(|p| (p.at, p.offer, p.chat) = (None, None, None)) }
fn offer_step(i: usize) {
    let s = steps()[i].clone();
    let (mut offer, no) = (None, i + 1);
    let chat = match presets::by_name(&s.preset) {
        None => trf("hostfix.tools.plan_missing", &[&no, &s.preset]),
        Some(p) => { if presets::differences(&p) > 0 { offer = Some(p.name); } trf(if offer.is_some() { "hostfix.tools.plan_next_chat" } else { "hostfix.tools.plan_next_same_chat" }, &[&no, &s.preset, &s.rounds]) }
    };
    plan(|p| { p.at = Some((i, 0)); p.offer = offer; p.chat = Some(chat); });
}
pub fn load_plan() {
    let Some(p) = plan(|p| p.offer.take()).and_then(|n| presets::by_name(&n)) else { return };
    say(&loaded_text(&p.name, presets::load(&p)));
}
pub fn loaded_text(name: &str, r: Result<presets::Loaded, String>) -> String {
    match r { Err(e) => trf("hostfix.presets.load_failed", &[&e]), Ok(r) if r.changed == 0 => trf("hostfix.presets.loaded_same", &[&name]), Ok(r) => trf("hostfix.presets.loaded", &[&name, &r.changed, &r.packets]) }
}
patch! { OVER = AmongUsClient::M_OnGameEnd, (this: AmongUsClient, result: EndGameResult); postfix {
    let Some((i, done)) = plan_at().filter(|_| hosting()) else { return };
    let steps = steps();
    if i < steps.len() && done + 1 < steps[i].rounds { return plan(|p| p.at = Some((i, done + 1))); }
    if i + 1 < steps.len() { return offer_step(i + 1); }
    plan(|p| { p.at = None; p.offer = None; p.chat = Some(tr("hostfix.tools.plan_done_chat")); });
} }

// ---------------------------------------------------------------------------------------------- notes on players and the block list

il2::cfg! {
    pub SHOW_NOTES: bool = ("HostTools", "Show Notes On Join", true, "Show your private note on a player in your own chat when that player joins your lobby (host only, nobody else sees it).");
    pub WARN_MISSING: bool = ("HostTools", "Warn About Players Without Forgotten Fixes", true, "Tell you in your own chat when a player has been in your lobby for 15 seconds without TOR - Forgotten Fixes, instead of only at the start.");
}
/// `notes`: key, name, note. `blocked`: key, name. `seen`: since when a client is here. The rest is what has been said or done already.
struct People { notes: Vec<[String; 3]>, blocked: Vec<[String; 2]>, told: HashSet<String>, seen: HashMap<i32, f32>, warned: HashSet<i32>, kicked: HashSet<i32> }
static PEOPLE: MainCell<RefCell<Option<People>>> = MainCell::new(RefCell::new(None));
fn people_of<R>(f: impl FnOnce(&mut People) -> R) -> R {
    f(PEOPLE.borrow_mut().get_or_insert_with(|| People { notes: parse_notes(&lines("notes.txt")), blocked: parse_blocked(&lines("blocklist.txt")), told: HashSet::new(), seen: HashMap::new(), warned: HashSet::new(), kicked: HashSet::new() }))
}
fn parse_notes(lines: &[String]) -> Vec<[String; 3]> {
    let mut v: Vec<[String; 3]> = Vec::new();
    for l in lines { let f: Vec<&str> = l.split('\t').collect(); if f.len() >= 3 && !f[0].is_empty() && !f[2].trim().is_empty() { v.retain(|n| n[0] != f[0]); v.push([f[0].into(), f[1].into(), f[2].trim().into()]); } }
    v
}
fn parse_blocked(lines: &[String]) -> Vec<[String; 2]> {
    let mut v: Vec<[String; 2]> = Vec::new();
    for l in lines { let (key, name) = l.split_once('\t').unwrap_or((l, "")); let key = key.trim(); if !key.is_empty() { v.retain(|n| n[0] != key); v.push([key.into(), name.split('\t').next().unwrap_or("").into()]); } }
    v
}
pub fn note(key: &str) -> String { people_of(|p| p.notes.iter().find(|n| n[0] == key).map_or(String::new(), |n| n[2].clone())) }
/// An empty note removes the entry.
pub fn set_note(key: &str, name: &str, note: &str) {
    let note = field(note);
    let all = people_of(|p| {
        match p.notes.iter().position(|n| n[0] == key) { Some(i) if note.is_empty() => { p.notes.remove(i); } Some(i) => p.notes[i] = [key.into(), field(name), note], None if note.is_empty() => {} None => p.notes.push([key.into(), field(name), note]) }
        p.told.insert(key.into());
        p.notes.clone()
    });
    write("notes.txt", all.iter().map(|n| n.join("\t")));
}
pub fn blocked() -> Vec<[String; 2]> { people_of(|p| p.blocked.clone()) }
fn save_blocked() { write("blocklist.txt", blocked().iter().map(|b| b.join("\t"))) }
pub fn block(client: i32, p: PlayerControl) {
    let Some(key) = key_of(p) else { return };
    let name = field(&name_of(p));
    people_of(|s| match s.blocked.iter_mut().find(|b| b[0] == key) { Some(b) => b[1] = name, None => s.blocked.push([key, name]) });
    save_blocked();
    kick(client, p);
}
pub fn unblock(key: &str) { if people_of(|p| { let n = p.blocked.len(); p.blocked.retain(|b| b[0] != key); p.blocked.len() < n }) { save_blocked(); } }
fn kick(client: i32, p: PlayerControl) {
    if !people_of(|s| s.kicked.insert(client)) { return; }
    let name = name_of(p);
    if let Some(c) = now::client() { c.KickPlayer(client, false); }
    say(&trf("hostfix.tools.guard_kicked_chat", &[&name]));
    info!("[LobbyGuard] {name} is on the host's block list and was removed from the lobby.");
}
patch! { JOINED = AmongUsClient::M_OnGameJoined, (this: AmongUsClient, code: Str); postfix { people_of(|p| { p.told.clear(); p.seen.clear(); p.warned.clear(); p.kicked.clear(); }) } }
fn people_tick() {
    let t = engine::real_time();
    let (notes, block) = people_of(|p| (!p.notes.is_empty() && SHOW_NOTES.get(), !p.blocked.is_empty()));
    for (id, p) in others() {
        let since = people_of(|s| *s.seen.entry(id).or_insert(t));
        let key = if notes || block { key_of(p) } else { None };
        if let Some(key) = key.as_ref().filter(|_| notes) { if people_of(|s| s.told.insert(key.clone())) { let n = note(key); if !n.is_empty() { say(&trf("hostfix.tools.note_chat", &[&name_of(p), &n])); } } }
        if block && key.is_some_and(|k| people_of(|s| s.blocked.iter().any(|b| b[0] == k))) { kick(id, p); continue; }
        if t - since >= 15.0 && uts::loaded() && WARN_MISSING.get() && people_of(|s| s.warned.insert(id)) && !uts::has_mod(id) { say(&trf("hostfix.tools.guard_no_mod_chat", &[&name_of(p)])); }
    }
}

every_frame! { TICK @16; {
    static NEXT: MainCell<Cell<f32>> = MainCell::new(Cell::new(0.0));
    let t = engine::unscaled_time();
    if t < NEXT.get() { return; }
    NEXT.set(t + 0.5);
    if !hosting() { if RESCUE.since.get().is_some() { no_rescue(); } return; }
    if now::lobby_screen().is_none() { return; }
    if let Err(e) = guard(rescue_tick) { warning!("[SettingsRescue] check failed: {e}"); }
    let text = PLAN.borrow_mut().chat.take();
    if let Some(text) = text { say(&text); }
    people_tick();
} }

#[cfg(test)]
mod tests {
    use super::*;
    fn l(s: &str) -> Vec<String> { s.lines().map(String::from).collect() }
    #[test]
    fn files() {
        assert_eq!(parse_steps(&l("3\tEvening \nx\ty\n99\tLate\n4")), [Step { rounds: 3, preset: "Evening".into() }, Step { rounds: 20, preset: "Late".into() }]);
        assert_eq!(parse_notes(&l("a\tAnna\told\nb\tBen\t \n\tx\ty\na\tAnna\tnew ")), [["a", "Anna", "new"].map(String::from)]);
        assert_eq!(parse_blocked(&l(" k \tName\nz\n\n")), [["k", "Name"].map(String::from), ["z", ""].map(String::from)]);
        assert_eq!(field(" a\tb\r\n"), "a b");
    }
    #[test]
    fn above_the_start_button() { assert_eq!(obstacles("Wait\n<color=#0F0>All players match ✓</color> \nAnna: old").collect::<Vec<_>>(), ["Wait", "Anna: old"]); }
}
