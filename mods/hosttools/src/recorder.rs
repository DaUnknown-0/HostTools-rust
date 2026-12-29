//! Watches a hosted round for the statistic: a clock of the playing time (from the end of the intro, meetings left out), who took part and how
//! they died. Hide and Seek, Prop Hunt, free play and rounds under 30 seconds are left out.
use crate::prelude::*;
use crate::stats::{self, Entry};
use tor::{DeadPlayer, DeadPlayer_CustomDeathReason as Reason};

/// Times are UTC in seconds since 1970, with fractions.
#[derive(Default)]
struct Clock { start: Option<f64>, meetings: Vec<(f64, f64)>, open: Option<f64> }
impl Clock {
    /// Playing time up to `t`.
    fn played(&self, t: f64) -> f64 {
        let Some(start) = self.start else { return 0.0 };
        let paused: f64 = self.meetings.iter().copied().chain(self.open.map(|o| (o, t))).map(|(a, b)| (b.min(t) - a.max(start)).max(0.0)).sum();
        (t - start - paused).max(0.0)
    }
}
struct Player { id: u8, code: String, name: String, meetings: i32 }
/// `seen`: since when this round runs. `done`: the round that is over and waits for its winners.
#[derive(Default)]
struct State { clock: Clock, players: Vec<Player>, seen: Option<f64>, intro_over: Option<f64>, done: Vec<Entry> }
static S: MainCell<RefCell<State>> = MainCell::new(RefCell::new(State { clock: Clock { start: None, meetings: Vec::new(), open: None }, players: Vec::new(), seen: None, intro_over: None, done: Vec::new() }));
fn utc() -> f64 { let c = kit::Clock::utc(); c.seconds() as f64 + c.milli as f64 / 1000.0 }
fn living(p: PlayerControl) -> bool { now::data(p).is_some_and(|d| !d.IsDead() && !d.Disconnected()) }

every_frame! { TICK @4; {
    // the clock stays until the round is taken over, the state of the game changes before that
    if !now::in_round() { if S.borrow().seen.is_some() { S.borrow_mut().seen = None; } return; }
    let t = utc();
    let mut s = S.borrow_mut();
    let Some(seen) = s.seen else { let done = std::mem::take(&mut s.done); *s = State { seen: Some(t), done, ..State::default() }; return };
    if s.clock.start.is_none() {
        let Some(start) = s.intro_over.or((t - seen >= 10.0).then_some(t)) else { return };
        s.clock.start = Some(start);
        s.players = now::players().into_iter().filter(|p| living(*p)).map(|p| Player { id: p.PlayerId(), code: people::key(p), name: people::name(p), meetings: 0 }).filter(|p| !p.code.is_empty()).collect();
        return;
    }
    let meeting = now::meeting_or_exile();
    match s.clock.open {
        None if meeting => s.clock.open = Some(t),
        Some(from) if !meeting => {
            s.clock.open = None;
            s.clock.meetings.push((from, t));
            for p in &mut s.players { p.meetings += now::player(p.id).is_some_and(living) as i32; }
        }
        _ => {}
    }
} }
patch! { INTRO = IntroCutscene::M_OnDestroy, (this: IntroCutscene); prefix { S.borrow_mut().intro_over.get_or_insert(utc()); Run } }
// Before The Other Roles empties its list of the dead.
patch! { GAME_END = AmongUsClient::M_OnGameEnd, (this: AmongUsClient, result: EndGameResult); prefix @FIRST { capture(); Run } }
patch! { END_SCREEN = EndGameManager::M_SetEverythingUp, (this: EndGameManager); prefix @FIRST { finish(); Run } }

struct Death { id: u8, reason: i32, at: f64, killer: Option<PlayerControl> }
fn death(d: &DeadPlayer) -> Option<Death> {
    const YEAR_1970: i64 = 621_355_968_000_000_000;
    let ticks = thunk!("get|System.DateTime|Ticks" => i64, &d.timeOfDeath() => &Managed);
    Some(Death { id: d.player().live()?.PlayerId(), reason: d.deathReason().0, at: (ticks - YEAR_1970) as f64 / 1e7, killer: d.killerIfExisting().live() })
}
fn capture() {
    let (clock, players) = { let mut s = S.borrow_mut(); (std::mem::take(&mut s.clock), std::mem::take(&mut s.players)) };
    let Some(start) = clock.start.filter(|_| !players.is_empty() && hosting()) else { return };
    if matches!(tor::TORMapOptions::gameMode(), tor::CustomGamemodes::HideNSeek | tor::CustomGamemodes::PropHunt) { return; }
    let end = utc();
    let length = clock.played(end);
    if length < 30.0 { return; }
    let mut deaths: Vec<Death> = Vec::new();
    for d in tor::GameHistory::deadPlayers().to_vec().iter().filter(|d| !d.is_null()).filter_map(death) { if !deaths.iter().any(|x| x.id == d.id) { deaths.push(d); } }
    let (map_id, map) = map();
    let count = players.len() as i32;
    let entries: Vec<Entry> = players.iter().filter_map(|p| {
        let body = now::player(p.id)?;
        let data = now::data(body)?;
        let (team, role) = team_and_role(body, data);
        let mine = deaths.iter().find(|d| d.id == p.id);
        let left = mine.map_or(data.Disconnected(), |d| d.reason == Reason::Disconnect.0);
        let at = mine.filter(|_| !left).map(|d| clock.played(d.at).clamp(0.0, length));
        Some(Entry {
            start: start as i64, end: end as i64, length: length as f32, map_id, map: map.clone(), players: count, code: p.code.clone(), name: p.name.clone(), team, role, meetings: p.meetings,
            reason: mine.map_or(if left { stats::DISCONNECT } else { stats::SURVIVED }, |d| d.reason),
            killer: mine.and_then(|d| d.killer).map_or(String::new(), |k| { let id = k.PlayerId(); players.iter().find(|p| p.id == id).map_or_else(|| people::key(k), |p| p.code.clone()) }),
            kills: deaths.iter().filter(|d| d.id != p.id && stats::is_kill(d.reason) && d.killer.is_some_and(|k| k.PlayerId() == p.id)).count() as i32,
            share: if left { -1.0 } else { at.map_or(1.0, |t| (t / length) as f32) }, death_at: at.map_or(-1.0, |t| t as f32), ..Entry::default()
        })
    }).collect();
    let n = entries.len() as i32;
    S.borrow_mut().done = entries.into_iter().map(|e| Entry { players: n, ..e }).collect();
}
fn team_and_role(p: PlayerControl, data: NetworkedPlayerInfo) -> (i32, String) {
    let role = guard(|| tor::RoleInfo::getRoleInfoForPlayer(p, false).to_vec().into_iter().find(|i| !i.is_null() && !i.isModifier()).map(|i| (if i.isImpostor() { 1 } else if i.isNeutral() { 2 } else { 0 }, i.name().to_string())));
    if let Ok(Some(r)) = role { return r; }
    if data.Role().live().is_some_and(|r| r.IsImpostor()) { (1, "Impostor".into()) } else { (0, "Crewmate".into()) }
}
/// The number the game gives the map, -1 for maps of mods. A random map overrides the one of the settings, so the ship itself is asked.
fn map() -> (i32, String) {
    if let Some(name) = common::maps::atlas_name() { return (-1, name); }
    let Some(ship) = ShipStatus::Instance().live() else { return (-1, "?".into()) };
    let class = ship.obj().class_name();
    let (id, name) = match class.as_str() {
        "SkeldShipStatus" => if ship.transform().localScale().x < 0.0 { (3, "dlekS") } else { (0, "The Skeld") },
        "MiraShipStatus" => (1, "MIRA HQ"),
        "PolusShipStatus" => (2, "Polus"),
        "AirshipStatus" => (4, "Airship"),
        "FungleShipStatus" => (5, "The Fungle"),
        _ => { let n = ship.gameObject().name().to_string().replace("(Clone)", ""); return (-1, if n.trim().is_empty() { class } else { n.trim().into() }); }
    };
    (id, name.into())
}
fn finish() {
    let mut round = std::mem::take(&mut S.borrow_mut().done);
    if round.is_empty() { return; }
    // the end screen of the Bug (Unknown's Collection) has two parts, only this key names the real winner
    let winners: Vec<String> = match host::data("UC.EndGame.SoleWinner").as_text().filter(|s| !s.is_empty()) {
        Some(w) => vec![w],
        None => EndGameResult::CachedWinners().iter().filter(|w| !w.is_null()).map(|w| w.PlayerName().to_string()).filter(|n| !n.is_empty()).collect(),
    };
    for e in &mut round { e.won = winners.contains(&e.name); }
    stats::add(round);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playing_time() {
        let mut c = Clock { start: Some(100.0), meetings: vec![(150.0, 170.0), (90.0, 105.0)], open: None };
        assert_eq!((c.played(100.0), c.played(140.0), c.played(160.0), c.played(200.0), c.played(50.0)), (0.0, 35.0, 45.0, 75.0, 0.0));
        c.open = Some(190.0);
        assert_eq!((c.played(200.0), c.played(180.0)), (65.0, 55.0));
        assert_eq!(Clock::default().played(5.0), 0.0);
    }
}
