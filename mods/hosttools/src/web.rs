//! All settings of the lobby in the host's own browser: http://127.0.0.1:<port>/, one page and a small JSON interface. Only this PC reaches it.
//! Reading always works, changing only for the host and only in the lobby. Requests come in on threads of their own, everything of the
//! game happens on the main thread: they put a job into the queue and wait for it.
use crate::prelude::*;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tor::{CustomOption, CustomOption_CustomOptionType as Kind};

il2::cfg! {
    pub ENABLED: bool = ("WebConfig", "Enabled", true, "Serve a local browser page (http://127.0.0.1:<port>/) for editing all lobby settings. Loopback-only (never exposed to the network); only the host can change values.");
    pub PORT: i32 = ("WebConfig", "Port", 32200, "TCP port for the local settings web page. If busy, the next few ports are tried.");
}

// ---------------------------------------------------------------------------------------------- the server

#[derive(Debug, PartialEq)]
struct Answer { status: u16, kind: &'static str, body: String }
fn plain(status: u16, body: &str) -> Answer { Answer { status, kind: "text/plain", body: body.into() } }
/// `State`: the version of the list the page has already.
enum Ask { State(Option<String>), Set(Vec<(String, String)>) }
struct Job { ask: Ask, given_up: Arc<AtomicBool>, reply: SyncSender<Answer> }
static JOBS: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
static WAITING: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicUsize = AtomicUsize::new(0);
static PAGE: Mutex<String> = Mutex::new(String::new());
/// 0 while the page does not run.
static AT: MainCell<Cell<u16>> = MainCell::new(Cell::new(0));

pub fn start() {
    if !ENABLED.get() { return; }
    let first = PORT.get();
    let found = (first..first + 5).filter_map(|p| u16::try_from(p).ok()).find_map(|p| TcpListener::bind(("127.0.0.1", p)).ok().map(|l| (p, l)));
    let Some((port, listener)) = found else { warning!("[WebConfig] no free port in {first}..{} - web config disabled.", first + 4); return };
    AT.set(port);
    build_page();
    // "localhost" may mean either address
    let both = [Some(listener), TcpListener::bind(("::1", port)).ok()];
    for l in both.into_iter().flatten() {
        let run = move || for c in l.incoming().flatten() {
            if OPEN.fetch_add(1, Relaxed) >= 16 { OPEN.fetch_sub(1, Relaxed); continue; }
            let started = std::thread::Builder::new().stack_size(256 << 10).spawn(move || { let _ = serve(c, port); OPEN.fetch_sub(1, Relaxed); });
            if started.is_err() { OPEN.fetch_sub(1, Relaxed); }
        };
        if let Err(e) = std::thread::Builder::new().name("UTS-WebConfig".into()).stack_size(256 << 10).spawn(run) { AT.set(0); error!("[WebConfig] start failed: {e}"); return; }
    }
    info!("[WebConfig] settings editor live at http://127.0.0.1:{port}/ (host-only, loopback).");
}
fn serve(mut c: TcpStream, port: u16) -> std::io::Result<()> {
    c.set_read_timeout(Some(Duration::from_secs(5)))?;
    c.set_write_timeout(Some(Duration::from_secs(5)))?;
    let Some(r) = read(&mut c)? else { return Ok(()) };
    let a = answer(&r, port);
    let reason = match a.status { 200 => "OK", 400 => "Bad Request", 403 => "Forbidden", 404 => "Not Found", 409 => "Conflict", 503 => "Service Unavailable", _ => "Error" };
    c.write_all(format!("HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", a.status, a.kind, a.body.len()).as_bytes())?;
    c.write_all(a.body.as_bytes())
}
#[derive(Debug, PartialEq)]
struct Request { method: String, path: String, query: String, headers: Vec<(String, String)>, body: Vec<u8> }
impl Request {
    /// None when it is there twice: nobody honest does that.
    fn header(&self, name: &str) -> Option<&str> { let mut all = self.headers.iter().filter(|h| h.0.eq_ignore_ascii_case(name)); let first = all.next()?; if all.next().is_some() { None } else { Some(&first.1) } }
    fn has(&self, name: &str) -> bool { self.headers.iter().any(|h| h.0.eq_ignore_ascii_case(name)) }
}
/// None for a connection that says nothing sensible, or too much.
fn read(c: &mut impl Read) -> std::io::Result<Option<Request>> {
    let (mut all, mut part) = (Vec::new(), [0u8; 2048]);
    let end = loop {
        if let Some(i) = all.windows(4).position(|w| w == b"\r\n\r\n") { break i; }
        let n = c.read(&mut part)?;
        if n == 0 || all.len() > 16 << 10 { return Ok(None); }
        all.extend(&part[..n]);
    };
    let head = String::from_utf8_lossy(&all[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(target)) = (first.next(), first.next()) else { return Ok(None) };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut r = Request { method: method.into(), path: path.into(), query: query.into(), headers: lines.filter_map(|l| l.split_once(':')).map(|(n, v)| (n.trim().into(), v.trim().into())).collect(), body: all[end + 4..].to_vec() };
    let length = r.header("Content-Length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    if length > 64 << 10 { return Ok(None); }
    while r.body.len() < length { let n = c.read(&mut part)?; if n == 0 { return Ok(None); } r.body.extend(&part[..n]); }
    r.body.truncate(length);
    Ok(Some(r))
}
/// Other pages in the same browser can send forms to this address, and a foreign name can be made to point here: so the Host has to be ours,
/// and for a change the Origin as well (tools without a browser send none).
fn allowed(r: &Request, port: u16) -> bool {
    let ours = |s: &str| s == format!("127.0.0.1:{port}") || s == format!("localhost:{port}");
    if !r.header("Host").is_some_and(ours) { return false; }
    if r.method != "POST" || !r.has("Origin") { return true; }
    r.header("Origin").is_some_and(|o| o.is_empty() || o.strip_prefix("http://").is_some_and(ours))
}
fn answer(r: &Request, port: u16) -> Answer {
    if !allowed(r, port) { return plain(403, "forbidden"); }
    match (r.path.as_str(), r.method.as_str()) {
        ("/" | "/index.html", _) => Answer { status: 200, kind: "text/html; charset=utf-8", body: PAGE.lock().unwrap().clone() },
        ("/api/state", "GET") => ask(Ask::State(form(&r.query).into_iter().find(|f| f.0 == "v").map(|f| f.1))),
        ("/api/set", "POST") => ask(Ask::Set(form(&String::from_utf8_lossy(&r.body)))),
        _ => plain(404, "not found"),
    }
}
fn form(s: &str) -> Vec<(String, String)> { s.split('&').filter(|p| !p.is_empty()).map(|p| { let (k, v) = p.split_once('=').unwrap_or((p, "")); (unescape(k), unescape(v)) }).collect() }
fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let hex = || Some((*b.get(i + 1)? as char).to_digit(16)? * 16 + (*b.get(i + 2)? as char).to_digit(16)?);
        match (b[i], hex()) { (b'%', Some(v)) => { out.push(v as u8); i += 2; } (b'+', _) => out.push(b' '), (c, _) => out.push(c) }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// Waits for the main thread, which only answers while a lobby or a round is there.
fn ask(what: Ask) -> Answer {
    let (reply, wait) = sync_channel(1);
    let given_up = Arc::new(AtomicBool::new(false));
    { let mut q = JOBS.lock().unwrap(); q.push_back(Job { ask: what, given_up: given_up.clone(), reply }); while q.len() > 64 { q.pop_front(); } WAITING.store(true, Relaxed); }
    wait.recv_timeout(Duration::from_secs(4)).unwrap_or_else(|_| { given_up.store(true, Relaxed); plain(503, "Game not ready - open a lobby first.") })
}
every_frame! { PUMP @4; {
    if !WAITING.load(Relaxed) || now::hud().is_none() { return; }
    let jobs = { WAITING.store(false, Relaxed); std::mem::take(&mut *JOBS.lock().unwrap()) };
    for j in jobs {
        // The page has its answer already. Doing it now could change a later lobby.
        if j.given_up.load(Relaxed) { continue; }
        let a = guard(|| match j.ask { Ask::State(known) => state(known), Ask::Set(f) => set(&f) }).unwrap_or_else(|e| { error!("[WebConfig] job failed: {e}"); plain(500, &format!("error: {e}")) });
        let _ = j.reply.try_send(a);
    }
} }
patch! { LOBBY = GameStartManager::M_Start, (this: GameStartManager); postfix {
    static TOLD: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
    if TOLD.get() || AT.get() == 0 || !now::am_host() || now::me().is_none() || now::hud().is_none() { return; }
    TOLD.set(true);
    say(&trf("hostfix.webconfig.port_hint", &[&format!("http://127.0.0.1:{}/", AT.get())]));
} }

// ---------------------------------------------------------------------------------------------- the page

const TEXTS: [&str; 18] = ["page_title", "header_title", "sub_connecting", "search_placeholder", "footer", "sub_waiting", "sub_host", "sub_connected_not_host", "sub_connected", "banner_readonly", "tab_vanilla_label",
    "empty_no_match", "empty_none", "flash_not_host", "flash_change_failed", "flash_applied", "flash_change_failed_generic", "stepper_infinite_suffix"];
fn text(key: &str) -> String { tr(&format!("hostfix.webconfig.{key}")) }
/// In the language of the game, so again with every change of it.
pub fn build_page() {
    if AT.get() == 0 { return; }
    let html = kit::zip::gunzip(include_bytes!("../res/webconfig.html.gz")).unwrap_or_default();
    let mut t = format!("{{\"lang\":{}", quoted(&loc::code()));
    for k in TEXTS { t += &format!(",\"{k}\":{}", quoted(&text(k)).replace('<', "\\u003c")); }
    *PAGE.lock().unwrap() = String::from_utf8_lossy(&html).replace("/*TEXTS*/{}", &(t + "}"));
}
fn quoted(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() { match c { '"' => o += "\\\"", '\\' => o += "\\\\", '\n' => o += "\\n", '\r' => o += "\\r", '\t' => o += "\\t", c if c < ' ' => o += &format!("\\u{:04x}", c as u32), c => o.push(c) } }
    o.push('"');
    o
}
/// "45", "2.5"
fn number(v: f32) -> String { crate::stats::short(v, 3) }

// ---------------------------------------------------------------------------------------------- what the page shows

/// Names and values of all options. The page gets them once, after that only what is chosen. `sent`: place in the list and number of values,
/// in the order of the page.
struct List { of: (usize, i32, i32), at: f32, version: i32, json: String, sent: Vec<(usize, i32)> }
static LIST: MainCell<RefCell<List>> = MainCell::new(RefCell::new(List { of: (0, 0, 0), at: 0.0, version: 0, json: String::new(), sent: Vec::new() }));

fn state(known: Option<String>) -> Answer {
    let round = now::ship();
    let of = (options::count(), loc::serial(), host::data("UTS.Loc.Epoch").as_int().unwrap_or(0));
    // Other mods may write new names at any time: looked at again every minute.
    let old = { let l = LIST.borrow(); l.of != of || (!round && engine::real_time() - l.at > 60.0) };
    if old {
        let (json, sent) = list();
        let mut l = LIST.borrow_mut();
        if l.json != json || l.sent != sent { l.version += 1; (l.json, l.sent) = (json, sent); }
        (l.of, l.at) = (of, engine::real_time());
    }
    let l = LIST.borrow();
    let full = known.as_deref() != Some(&l.version.to_string());
    let mut o = format!("{{\"host\":{},\"round\":{round},\"lang\":{},\"v\":{}", now::am_host(), quoted(&loc::code()), l.version);
    if full { o.push(','); o += &l.json; }
    // Nothing can be changed in a round
    if full || !round {
        let rows = options::rows();
        o += ",\"sel\":[";
        let chosen: Vec<String> = l.sent.iter().map(|(i, n)| rows.get(*i).map_or(0, |r| r.chosen).clamp(0, n - 1).to_string()).collect();
        o += &chosen.join(",");
        o += "],\"values\":{";
        if let Some(g) = game_options() { let v: Vec<String> = VANILLA.iter().filter_map(|v| Some(format!("\"{}\":{}", v.key, number(guard(|| v.get(g)).ok()?)))).collect(); o += &v.join(","); }
        o.push('}');
    }
    Answer { status: 200, kind: "application/json; charset=utf-8", body: o + "}" }
}
fn list() -> (String, Vec<(usize, i32)>) {
    let rows = options::rows();
    let all: Vec<(usize, options::Row, CustomOption)> = CustomOption::options().to_vec().into_iter().enumerate().filter(|(_, o)| !o.is_null()).filter_map(|(i, o)| Some((i, *rows.get(i)?, o))).collect();
    let mut kinds: Vec<i32> = Vec::new();
    for (_, r, _) in &all { if !kinds.contains(&r.kind) { kinds.push(r.kind); } }
    let mut sent = Vec::new();
    let tabs: Vec<String> = kinds.iter().map(|k| {
        let options: Vec<String> = all.iter().filter(|x| x.1.kind == *k).filter_map(|(i, r, o)| {
            let values = options::values(o);
            if values.is_empty() { return None; }
            sent.push((*i, values.len() as i32));
            let name = o.name().to_string();
            let color = first_color(&name).map_or(String::new(), |c| format!(",\"color\":\"#{c}\""));
            let parent = o.parent().some().map_or(-1, |p| p.id());
            let heading = o.heading();
            let heading = if heading.is_null() { String::new() } else { options::plain(&heading.to_string()) };
            let values: Vec<String> = values.iter().map(|v| quoted(&options::plain(v))).collect();
            Some(format!("{{\"id\":{},\"name\":{}{color},\"heading\":{},\"parent\":{parent},\"inverted\":{},\"selections\":[{}]}}", r.id, quoted(&options::plain(&name)), quoted(&heading), o.invertedParent(), values.join(",")))
        }).collect();
        format!("{{\"type\":{k},\"name\":{},\"options\":[{}]}}", quoted(&kind_name(*k)), options.join(","))
    }).collect();
    let vanilla: Vec<String> = VANILLA.iter().map(Vanilla::json).collect();
    (format!("\"tabs\":[{}],\"vanilla\":[{}]", tabs.join(","), vanilla.join(",")), sent)
}
fn kind_name(k: i32) -> String {
    const NAMES: [&str; 9] = ["tab_general", "tab_impostor", "tab_neutral", "tab_crewmate", "tab_modifier", "tab_guesser", "tab_hns_main", "tab_hns_roles", "tab_prophunt"];
    usize::try_from(k).ok().and_then(|k| NAMES.get(k)).map_or_else(|| Kind(k).name().map_or(k.to_string(), String::from), |n| text(n))
}
/// The first colour in a text with tags: <color=#RRGGBB>, <#RRGGBBAA>
fn first_color(s: &str) -> Option<&str> {
    s.split('<').skip(1).filter_map(|t| t.split_once('>')).find_map(|(t, _)| { let h = t.strip_prefix("color=").unwrap_or(t).strip_prefix('#')?; (matches!(h.len(), 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit())).then_some(h) })
}

// ---------------------------------------------------------------------------------------------- a change

fn set(f: &[(String, String)]) -> Answer {
    if !now::am_host() { return plain(403, "not host"); }
    // The Other Roles would also take it in a round, which runs with the old values.
    if !now::lobby() || now::ship() { return plain(409, "not in lobby"); }
    let field = |k: &str| f.iter().rev().find(|x| x.0 == k).map_or("", |x| x.1.trim());
    match field("scope") {
        "mod" => {
            let Ok(id) = field("id").parse::<i32>() else { return plain(400, "bad id") };
            let Ok(to) = field("sel").parse::<i32>() else { return plain(400, "bad sel") };
            let Some(o) = options::all().into_iter().find(|x| x.1.id == id).map(|x| x.0).filter(|o| o.selections().len() > 0) else { return plain(404, "unknown option") };
            let to = to.clamp(0, o.selections().len() as i32 - 1);
            // Its end redraws the menu and throws when that was never open; then the value is there already.
            if let Err(e) = guard(|| o.updateSelection(to, true)) { warning!("[WebConfig] updateSelection({id}) threw (harmless, menu closed): {e}"); o.set_selection(to); }
            let _ = guard(|| options::set_entry(&o, o.selection()));
            // Without its row in the menu nothing was sent. The preset (id 0) changes everything.
            if id == 0 { let _ = guard(CustomOption::ShareOptionSelections); } else { uts::send_paced(&[id]); }
            plain(200, "ok")
        }
        "vanilla" => {
            let Ok(to) = field("value").parse::<f32>() else { return plain(400, "bad value") };
            let Some(v) = VANILLA.iter().find(|v| v.key == field("key")) else { return plain(404, "unknown vanilla option") };
            let Some(g) = game_options() else { return plain(503, "no game options") };
            v.set(g, v.fit(to, v.get(g)));
            if let Err(e) = guard(|| GameManager::Instance().LogicOptions().SyncOptions()) { warning!("[WebConfig] SyncOptions failed: {e}"); }
            plain(200, "ok")
        }
        _ => plain(400, "bad scope"),
    }
}

// ---------------------------------------------------------------------------------------------- the settings of the game

fn game_options() -> Option<IGameOptions> { guard(|| { let l = GameManager::Instance().live()?.LogicOptions(); if l.is_null() { return None; } Some(l.currentGameOptions()).filter(|o| !o.is_null()) }).ok()? }
type B = BoolOptionNames;
type I = Int32OptionNames;
type F = FloatOptionNames;
#[derive(Clone, Copy)]
enum What { Bool(B), Int(I), Float(F), List(I, &'static [&'static str]) }
/// As in the settings menu of the game. `label` and `section` are keys of our texts, `range`: from, to, step.
struct Vanilla { key: &'static str, label: &'static str, section: &'static str, what: What, range: [f32; 3], suffix: &'static str }
const fn v(section: &'static str, key: &'static str, label: &'static str, what: What, range: [f32; 3], suffix: &'static str) -> Vanilla { Vanilla { key, label, section, what, range, suffix } }
const MEETINGS: &str = "section_meetings_voting";
const ROLES: &str = "section_roles_gameplay";
const TASKS: &str = "section_tasks";
const NONE: [f32; 3] = [0.0; 3];
static VANILLA: [Vanilla; 18] = [
    v(MEETINGS, "ConfirmImpostor", "vanilla_confirm_ejects", What::Bool(B::ConfirmImpostor), NONE, ""),
    v(MEETINGS, "NumEmergencyMeetings", "vanilla_emergency_meetings", What::Int(I::NumEmergencyMeetings), [0.0, 9.0, 1.0], ""),
    v(MEETINGS, "EmergencyCooldown", "vanilla_emergency_cooldown", What::Int(I::EmergencyCooldown), [0.0, 60.0, 5.0], "s"),
    v(MEETINGS, "DiscussionTime", "vanilla_discussion_time", What::Int(I::DiscussionTime), [0.0, 300.0, 15.0], "s"),
    v(MEETINGS, "VotingTime", "vanilla_voting_time", What::Int(I::VotingTime), [0.0, 300.0, 15.0], "s"),
    v(MEETINGS, "AnonymousVotes", "vanilla_anonymous_votes", What::Bool(B::AnonymousVotes), NONE, ""),
    v(ROLES, "NumImpostors", "vanilla_impostors", What::Int(I::NumImpostors), [1.0, 3.0, 1.0], ""),
    v(ROLES, "KillCooldown", "vanilla_kill_cooldown", What::Float(F::KillCooldown), [10.0, 60.0, 2.5], "s"),
    v(ROLES, "KillDistance", "vanilla_kill_distance", What::List(I::KillDistance, &["vanilla_kill_distance_short", "vanilla_kill_distance_medium", "vanilla_kill_distance_long"]), NONE, ""),
    v(ROLES, "PlayerSpeedMod", "vanilla_player_speed", What::Float(F::PlayerSpeedMod), [0.5, 3.0, 0.25], "x"),
    v(ROLES, "CrewLightMod", "vanilla_crew_vision", What::Float(F::CrewLightMod), [0.25, 5.0, 0.25], "x"),
    v(ROLES, "ImpostorLightMod", "vanilla_impostor_vision", What::Float(F::ImpostorLightMod), [0.25, 5.0, 0.25], "x"),
    v(TASKS, "TaskBarMode", "vanilla_task_bar_mode", What::List(I::TaskBarMode, &["vanilla_task_bar_always", "vanilla_task_bar_meetings", "vanilla_task_bar_never"]), NONE, ""),
    v(TASKS, "VisualTasks", "vanilla_visual_tasks", What::Bool(B::VisualTasks), NONE, ""),
    v(TASKS, "GhostsDoTasks", "vanilla_ghosts_do_tasks", What::Bool(B::GhostsDoTasks), NONE, ""),
    v(TASKS, "NumCommonTasks", "vanilla_common_tasks", What::Int(I::NumCommonTasks), [0.0, 2.0, 1.0], ""),
    v(TASKS, "NumLongTasks", "vanilla_long_tasks", What::Int(I::NumLongTasks), [0.0, 15.0, 1.0], ""),
    v(TASKS, "NumShortTasks", "vanilla_short_tasks", What::Int(I::NumShortTasks), [0.0, 23.0, 1.0], ""),
];
impl Vanilla {
    fn get(&self, o: IGameOptions) -> f32 { match self.what { What::Bool(n) => o.GetBool(n) as i32 as f32, What::Int(n) | What::List(n, _) => o.GetInt(n) as f32, What::Float(n) => o.GetFloat(n) } }
    fn set(&self, o: IGameOptions, v: f32) {
        match self.what {
            What::Bool(n) => o.obj().cast::<NormalGameOptionsV08>().SetBool(n, v > 0.5),
            What::Int(n) | What::List(n, _) => o.SetInt(n, v.round_ties_even() as i32),
            What::Float(n) => o.SetFloat(n, v),
        }
    }
    /// On a step and inside the range. A value the game has set outside of it only moves towards the range.
    fn fit(&self, to: f32, now: f32) -> f32 {
        if !matches!(self.what, What::Int(_) | What::Float(_)) { return to; }
        let [min, max, step] = self.range;
        let to = (to / step).round_ties_even() * step;
        if now > max && to >= max { to.min(now) } else if now < min && to <= min { to.max(now) } else { to.clamp(min, max) }
    }
    fn json(&self) -> String {
        let kind = match self.what { What::Bool(_) => "bool", What::Int(_) => "int", What::Float(_) => "float", What::List(..) => "enum" };
        let mut o = format!("{{\"key\":\"{}\",\"label\":{},\"section\":{},\"kind\":\"{kind}\"", self.key, quoted(&text(self.label)), quoted(&text(self.section)));
        match self.what {
            What::Int(_) | What::Float(_) => { o += &format!(",\"min\":{},\"max\":{},\"step\":{},\"suffix\":\"{}\"", number(self.range[0]), number(self.range[1]), number(self.range[2]), self.suffix); if self.key == "VotingTime" { o += ",\"zeroInf\":true"; } }
            What::List(_, l) => o += &format!(",\"labels\":[{}]", l.iter().map(|l| quoted(&text(l))).collect::<Vec<_>>().join(",")),
            What::Bool(_) => {}
        }
        o + "}"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn req(text: &str) -> Option<Request> { read(&mut std::io::Cursor::new(text.replace('\n', "\r\n"))).unwrap() }
    #[test]
    fn requests() {
        let r = req("POST /api/set?x=1 HTTP/1.1\nHost: localhost:32200\norigin: http://127.0.0.1:32200\nContent-Length: 9\n\nid=1&s=+%C3%A4rest").unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str(), r.query.as_str(), r.body.len()), ("POST", "/api/set", "x=1", 9));
        assert_eq!(form("id=1&s=+%C3%A4&z&%4=1"), [("id", "1"), ("s", " ä"), ("z", ""), ("%4", "1")].map(|(a, b)| (a.to_string(), b.to_string())));
        assert!(req("GET / HTTP/1.1\nHost: x").is_none() && req("POST / HTTP/1.1\nContent-Length: 99999\n\n").is_none());
    }
    #[test]
    fn who_may() {
        let ok = |t: &str| allowed(&req(&format!("{t}\n\n")).unwrap(), 32200);
        assert!(ok("GET / HTTP/1.1\nHost: 127.0.0.1:32200") && ok("GET / HTTP/1.1\nHost: localhost:32200\nOrigin: http://evil.example"));
        for bad in ["GET / HTTP/1.1", "GET / HTTP/1.1\nHost: evil.example:32200", "GET / HTTP/1.1\nHost: 127.0.0.1", "GET / HTTP/1.1\nHost: 127.0.0.1:32200\nHost: evil.example"] { assert!(!ok(bad), "{bad}"); }
        let post = |o: &str| ok(&format!("POST /api/set HTTP/1.1\nHost: localhost:32200{o}"));
        assert!(post("") && post("\nOrigin: http://localhost:32200") && post("\nOrigin: http://127.0.0.1:32200"));
        for bad in ["http://evil.example", "https://localhost:32200", "http://localhost:80", "null", "http://localhost:32200.evil.example"] { assert!(!post(&format!("\nOrigin: {bad}")), "{bad}"); }
    }
    #[test]
    fn routes() {
        let a = |t: &str| answer(&req(&format!("{t} HTTP/1.1\nHost: 127.0.0.1:1\n\n")).unwrap(), 1);
        assert_eq!((a("GET /").status, a("GET /nothing").status, a("GET /api/set").status, a("POST /api/state").status), (200, 404, 404, 404));
    }
    #[test]
    fn texts() {
        assert_eq!(quoted("a\"\\\n\u{1}ä"), "\"a\\\"\\\\\\n\\u0001ä\"");
        assert_eq!((first_color("<b><color=#FF00AA>x</color><#112233>"), first_color("<#11223344>x"), first_color("<color=red>x"), first_color("#112233")), (Some("FF00AA"), Some("11223344"), None, None));
        assert_eq!((number(45.0), number(2.5), number(0.25)), ("45".into(), "2.5".into(), "0.25".into()));
    }
    #[test]
    fn steps() {
        let v = VANILLA.iter().find(|v| v.key == "VotingTime").unwrap();
        assert_eq!((v.fit(52.0, 45.0), v.fit(999.0, 45.0), v.fit(-5.0, 0.0)), (45.0, 300.0, 0.0));
        assert_eq!((v.fit(450.0, 420.0), v.fit(405.0, 420.0), v.fit(100.0, 420.0)), (420.0, 405.0, 105.0));
        assert!(v.json().contains("\"zeroInf\":true") && VANILLA[0].json().ends_with("\"kind\":\"bool\"}"));
    }
}
