//! Bugs of The Other Roles 4.8.0 that only the host can and has to catch. The others need nothing.
use crate::prelude::*;
use tor::*;

// ---------------------------------------------------------------------------------------------- the role draft

// 1: isRunning stays true when a round breaks off in the draft, then the host's cooldowns stand still.
patch_tor! { RESET = RPCProcedure::M_resetVariables, (); postfix {
    let was = RoleDraft::isRunning();
    RoleDraft::set_isRunning(false);
    if was { warning!("[Fix1] isRunning was stuck, reset to false."); }
} }
// 2: an exception in one of these ends the coroutine of the draft for good. Somebody left, or no target was found.
macro_rules! caught { ($($n:ident $what:ident ($($a:ident : $t:ty)?);)*) => { $(patch_tor! { $n = RoleManagerSelectRolesPatch::$what, ($($a: $t)?); finalizer |e| {
    if let Some(e) = e {
        let name = &stringify!($what)[2..];
        error!("[Fix2] {name} crashed: {e}");
        warning!("[Fix2] Exception swallowed to protect RoleDraft coroutine.");
        let _ = guard(|| if let Some(n) = now::hud().and_then(|h| h.Notifier().live()) { n.AddDisconnectMessage(trf("hostfix.hud.assignment_failed", &[&name])); });
    }
    true
} })* }; }
caught! { TARGETS M_assignRoleTargets(data: RoleManagerSelectRolesPatch_RoleAssignmentData); GUESSER M_assignGuesserGamemode(); MODIFIERS M_assignModifiers(); }

// "Force Jackal/Thief Guesser" looks him up in the list of the neutrals and takes index -1 when he is not in it.
patch_tor! { FORCED = RoleManagerSelectRolesPatch::M_assignGuesserGamemodeToPlayers, (list: List_PlayerControl, count: i32, jackal: bool, thief: bool); prefix {
    if jackal && missing(Jackal::jackal(), &list, "Jackal") { jackal = false; }
    if thief && missing(Thief::thief(), &list, "Thief") { thief = false; }
    Run
} }
fn missing(p: PlayerControl, list: &List_PlayerControl, role: &str) -> bool {
    if !p.alive() || list.is_null() || list.to_vec().iter().any(|x| x.alive() && x.PlayerId() == p.PlayerId()) { return false; }
    let first = guard(|| RoleInfo::getRoleInfoForPlayer(p, false).to_vec().first().map_or("none".into(), |r| r.name().to_string())).unwrap_or_else(|_| "?".into());
    warning!("[GuesserForceGuard] forced {role} guesser skipped: {role} (player {}, disconnected={}, first role info '{first}') is not in TOR's neutral list.", p.PlayerId(), now::data(p).is_some_and(|d| d.Disconnected()));
    true
}

/// `head`: who picks now, since when, and whether we have picked for him.
struct Draft { empty: Cell<f32>, gone: Cell<f32>, warned: Cell<bool>, last: Cell<f32>, head: Cell<Option<(u8, f32, bool)>> }
static D: MainCell<Draft> = MainCell::new(Draft { empty: Cell::new(0.0), gone: Cell::new(0.0), warned: Cell::new(false), last: Cell::new(0.0), head: Cell::new(None) });
fn idle() { D.empty.set(0.0); D.gone.set(0.0); D.warned.set(false); D.head.set(None); }
fn left(id: u8) -> bool { now::player(id).and_then(now::data).is_none_or(|d| d.Disconnected()) }

// 3: nobody picks any more, but the draft still runs; or it waits for somebody who left or whose game does not answer.
every_frame! { WATCH @8; {
    let t = engine::time();
    let elapsed = (t - D.last.get()).max(0.0);
    if !now::am_host() || !now::started() || !RoleDraft::isRunning() { D.last.set(t); idle(); return; }
    if elapsed < 0.2 { return; }
    D.last.set(t);
    let order = RoleDraft::pickOrder();
    if order.is_null() { return; }
    let ids = order.to_vec();
    if ids.is_empty() {
        D.empty.set(D.empty.get() + elapsed);
        if D.empty.get() <= 15.0 { return; }
        RoleDraft::set_isRunning(false);
        if !D.warned.replace(true) { warning!("[Fix3] Safety net: isRunning stuck for {:.0}s with empty pickOrder, forced reset.", D.empty.get()); }
        D.empty.set(0.0);
        return;
    }
    D.empty.set(0.0);
    stalled(ids[0], elapsed);
    D.gone.set(D.gone.get() + elapsed);
    if D.gone.get() < 3.0 { return; }
    D.gone.set(0.0);
    let mut removed = false;
    for (i, id) in ids.iter().enumerate().rev().filter(|x| left(*x.1)) {
        order.remove_at(i);
        removed = true;
        warning!("[Fix3] Removed disconnected picker (ID {id}) from draft (position {i}).");
    }
    if !removed { return; }
    // the clients have a list of their own, and their timer runs on: 237 on the channel of Forgotten Fixes resets it
    let ids = order.to_vec();
    send(CustomRPC::DraftModePickOrder.0, |w| { w.Write_Byte(ids.len() as u8); for id in &ids { w.Write_Byte(*id); } });
    info!("[Fix3] cleaned pick order sent to every client ({} left).", ids.len());
    RoleDraft::set_timer(0.0);
    send(240, |w| w.Write_Byte(237));
} }
/// Only the game of the one who picks sends his pick. When it never comes, the host picks something plain for him.
fn stalled(head: u8, elapsed: f32) {
    const GRACE: f32 = 6.0;
    let Some((_, since, done)) = D.head.get().filter(|h| h.0 == head) else { return D.head.set(Some((head, 0.0, false))) };
    let since = since + elapsed;
    D.head.set(Some((head, since, done)));
    if done || since < guard(|| CustomOptionHolder::draftModeTimeToChoose().getFloat()).unwrap_or(5.0) + GRACE || left(head) { return; }
    D.head.set(Some((head, since, true)));
    let r = guard(|| {
        let data = now::player(head).and_then(now::data);
        let mut role = RoleId::Crewmate;
        if data.and_then(|d| d.Role().live()).is_some_and(|r| r.IsImpostor()) {
            let taken = RoleDraft::alreadyPicked().to_vec();
            role = RoleId::Impostor;
            if taken.contains(&(role.0 as u8)) {
                if let Some(free) = RoleInfo::allRoleInfos().to_vec().iter().find(|r| !r.is_null() && r.isImpostor() && !r.isModifier() && r.roleId() != RoleId::Impostor && !taken.contains(&(r.roleId().0 as u8))) { role = free.roleId(); }
            }
        }
        send(CustomRPC::DraftModePick.0, |w| { w.Write_Byte(head); w.Write_Byte(role.0 as u8); });
        RoleDraft::receivePick(head, role.0 as u8);
        warning!("[DraftStallGuard] {} (id {head}) did not pick for {since:.0}s, host picked role {} for them so the draft can go on.", data.map_or(String::new(), |d| d.PlayerName().to_string()), role.0);
    });
    if let Err(e) = r { warning!("[DraftStallGuard] stand-in pick failed: {e}"); }
}

// ---------------------------------------------------------------------------------------------- an evil host in the Snitch's list

il2::cfg! { pub SNITCH: bool = ("Fixes", "SnitchHostRoom", true, "Re-send the host's room after a meeting starts, so an evil host appears in the Snitch's meeting list."); }
// The host's own room goes out before the message of the meeting, and the others clear their list with that one: so once more after it.
patch! { MEETING = PlayerControl::M_StartMeeting, (this: PlayerControl, body: NetworkedPlayerInfo); prefix {
    if !SNITCH.get() || !now::am_host() || now::me().is_none() || !Snitch::snitch().alive() { return Run; }
    let Some(tracker) = now::hud().and_then(|h| h.roomTracker().live()) else { return Run };
    let room = tracker.LastRoom().live().map_or(0, |r| r.RoomId().0 as u8);
    let again = move || if let Some(me) = now::me().filter(|_| now::am_host()) { send(CustomRPC::ShareRoom.0, |w| { w.Write_Byte(me.PlayerId()); w.Write_Byte(room); }); };
    let end = engine::real_time() + 0.15;
    task::spawn(async move { task::next_frame().await; again(); task::until(move || engine::real_time() >= end).await; again(); });
    Run
} }
