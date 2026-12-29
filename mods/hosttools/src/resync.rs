//! The host sends every setting once more when he presses Start: a player who lost a message in the lobby would play with other values.
//! Spread over the countdown, which cannot end before the last message is out.
use crate::prelude::*;
use std::collections::HashMap;

il2::cfg! { pub ENABLED: bool = ("HostTools", "Resync Settings On Start", true, "As host, send all settings to every player once more when you press Start (spread over a moment), so nobody plays the round with values he missed in the lobby."); }
const BYTES: usize = 900;
const GAP: f32 = 0.15;
/// The countdown waits here while messages are left, but never longer than this.
const HOLD_AT: f32 = 0.6;
const MAX_HOLD: f32 = 12.0;

/// Our own queue is only for a host without Forgotten Fixes. `hold`: the game whose countdown waits, and until when.
struct State { queue: RefCell<Vec<(i32, i32)>>, game: Cell<i32>, next: Cell<f32>, sent: Cell<(usize, i32)>, hold: Cell<Option<(i32, f32)>> }
static S: MainCell<State> = MainCell::new(State { queue: RefCell::new(Vec::new()), game: Cell::new(0), next: Cell::new(0.0), sent: Cell::new((0, 0)), hold: Cell::new(None) });

fn game() -> i32 { now::client().map_or(0, |c| c.GameId()) }
fn can_send() -> bool { hosting() && now::me().is_some() && PlayerControl::AllPlayerControls().len() > 1 }
fn stop() { S.queue.borrow_mut().clear(); S.hold.set(None); }

patch! { BEGIN = GameStartManager::M_BeginGame, (this: GameStartManager); state (fresh: bool);
    prefix { fresh = this.startState() == GameStartManager_StartingStates::NotStarting; Run }
    // Only a start that went through, others can refuse it.
    postfix {
        if !fresh || this.startState() != GameStartManager_StartingStates::Countdown || !ENABLED.get() || !can_send() { return; }
        if let Err(e) = guard(begin) { stop(); warning!("[StartResync] start: {e}"); }
    }
}
fn begin() {
    let _ = guard(|| GameManager::Instance().LogicOptions().SyncOptions());
    if uts::queue_full_sync() { info!("[StartResync] start: full sync of {} option(s) handed to Forgotten Fixes' queue.", options::count()); } else { queue(); }
    S.hold.set(Some((game(), engine::real_time() + MAX_HOLD)));
    WATCH.wake();
}
fn queue() {
    let t = engine::real_time();
    if !S.queue.borrow().is_empty() && S.game.get() == game() && t - S.next.get() < 1.0 { return; }
    options::repair_ranges();
    let q = options::ordered(options::all().iter().map(|(_, r)| r.id));
    if q.is_empty() { return; }
    info!("[StartResync] start: full sync of {} option(s) queued (own pacing).", q.len());
    *S.queue.borrow_mut() = q;
    S.game.set(game());
    S.sent.set((0, 0));
    S.next.set(t);
}
fn send_next() {
    let now: HashMap<i32, i32> = options::all().iter().map(|(_, r)| (r.id, r.chosen)).collect();
    let mut q = S.queue.borrow_mut();
    let (b, n) = options::packet(&q, BYTES, |id| now.get(&id).copied().unwrap_or(0));
    options::send_packet(&b);
    q.drain(..n);
    let (o, p) = S.sent.get();
    S.sent.set((o + n, p + 1));
    if q.is_empty() { info!("[StartResync] sent {} option(s) in {} packet(s).", o + n, p + 1); }
}
every_frame! { WATCH @16; {
    let waiting = !S.queue.borrow().is_empty();
    if !waiting && S.hold.get().is_none() { return; }
    stay();
    let r = guard(|| {
        let t = engine::real_time();
        if waiting {
            if !can_send() || game() != S.game.get() { S.queue.borrow_mut().clear(); }
            else if t >= S.next.get() { send_next(); S.next.set(t + GAP); }
        }
        let Some((id, until)) = S.hold.get() else { return };
        let Some(this) = now::lobby_screen().filter(|s| s.startState() == GameStartManager_StartingStates::Countdown && t <= until && game() == id) else { S.hold.set(None); return };
        // Watched for the whole countdown: a player who joins late gets the join sync of Forgotten Fixes.
        if this.countDownTimer() < HOLD_AT && (!S.queue.borrow().is_empty() || uts::sending()) { this.set_countDownTimer(HOLD_AT); }
    });
    if let Err(e) = r { stop(); warning!("[StartResync] send failed: {e}"); }
} }
patch! { JOINED = AmongUsClient::M_OnGameJoined, (this: AmongUsClient, code: Str); postfix { stop(); } }
