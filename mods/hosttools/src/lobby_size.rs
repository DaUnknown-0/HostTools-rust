//! "/size" of The Other Roles above 15, up to 25 (option 1378, off at 15). The Other Roles and the game both hold it at 15; on a server the
//! limit is MaxPlayers of the settings the host has sent.
use crate::prelude::*;
use tor::{CustomOption, CustomOptionHolder, CustomOption_CustomOptionType as Kind, DynamicLobbies};

const VANILLA: i32 = 15;
const MOST: i32 = 25;
struct State { option: core::cell::OnceCell<CustomOption>, typed: Cell<i32>, check: Cell<f32>, fix: Cell<f32> }
static S: MainCell<State> = MainCell::new(State { option: core::cell::OnceCell::new(), typed: Cell::new(0), check: Cell::new(0.0), fix: Cell::new(0.0) });

fn max() -> i32 { S.option.get().and_then(|o| guard(|| o.getFloat().round_ties_even() as i32).ok()).map_or(VANILLA, |v| v.clamp(VANILLA, MOST)) }
pub fn create() {
    let o = CustomOption::Create_Int32_CustomOptionType_String_Single_Single_Single_Single_CustomOption_Boolean_Action_String_Boolean(1378, Kind::General, "Maximum Lobby Size (/size)", 15.0, 15.0, 25.0, 1.0, &CustomOption::NULL, false, &Managed::NULL, "", false);
    common::opt::made(1378);
    if !il2::own::active() { thunk!("sset|HostFixPlugin.LobbySizeLimit|OptionLimit" => (), &o => &CustomOption); }
    uts::bind_title(&o, "uts.lobbysize.limit_option");
    // Forgotten Fixes holds the size at 15 too and asks here
    common::link::slot::lobby_max.set(Some(|| Some(max())));
    if !il2::own::active() { host::set_data("HostTools.LobbySize.Max", &net_fn!("System.Func{int}", | | -> i32 { max() })); }
    let all = CustomOption::options();
    all.remove(&o);
    let next = CustomOptionHolder::crewmateRolesFill();
    let at = all.to_vec().iter().position(|x| x.0.same(&next.0)).map_or(all.len(), |i| i + 1);
    all.insert(at, &o);
    let _ = S.option.set(o);
    info!("[LobbySizeLimit] Option created.");
}

// The Other Roles clears the text field, so it is read before, and its own 15 is overruled afterwards.
patch! { CHAT = ChatController::M_SendChat, (this: ChatController);
    prefix @FIRST {
        S.typed.set(0);
        if max() <= VANILLA || !now::client().is_some_and(|c| c.HostId() == c.ClientId() && c.CanBan()) || now::started() { return Run; }
        if let Some(n) = size(&this.freeChatField().Text().to_string()) { S.typed.set(n); info!("[LobbySizeLimit] /size {n} seen (limit {}, LobbyLimit {}).", max(), DynamicLobbies::LobbyLimit()); }
        Run
    }
    postfix @LAST {
        let asked = S.typed.take();
        if asked > VANILLA { if let Err(e) = guard(|| apply(this, asked)) { error!("[LobbySizeLimit] applying size failed: {e}"); } }
    }
}
fn size(text: &str) -> Option<i32> { let t = text.to_lowercase(); t.strip_prefix("/size ")?.trim().parse().ok() }
fn sync() { if let Some(l) = GameManager::Instance().live().map(|g| g.LogicOptions()).filter(|l| !l.is_null()) { l.SyncOptions(); } }
fn apply(chat: ChatController, asked: i32) {
    let max = max();
    let n = asked.clamp(VANILLA + 1, max);
    let o = GameOptionsManager::Instance().currentNormalGameOptions();
    DynamicLobbies::set_LobbyLimit(n);
    if o.MaxPlayers() != n { o.set_MaxPlayers(n); }
    if let Some(l) = now::lobby_screen() { l.set_LastPlayerCount(n); }
    sync();
    if let Some(me) = now::me() { chat.AddChat(me, trf("hostfix.lobbysize.applied", &[&n, &max]), true); }
    info!("[LobbySizeLimit] Lobby size set to {n} (requested {asked}, limit {max}), MaxPlayers now {}.", o.MaxPlayers());
}
// The size stays in the saved settings, and this screen looks it up in a table that ends at 15.
patch! { CREATE_GAME = CreateOptionsPicker::M_Refresh, (this: CreateOptionsPicker); prefix {
    let o = this.GetTargetOptions();
    if !o.is_null() && o.MaxPlayers() > VANILLA {
        info!("[LobbySizeLimit] create-game screen: saved MaxPlayers {} reset to {VANILLA} (vanilla menu only knows 4..15).", o.MaxPlayers());
        o.SetInt(Int32OptionNames::MaxPlayers, VANILLA);
    }
    Run
} }
// The settings screen of the game writes the smaller number back.
every_frame! { WATCH @16; {
    let t = engine::unscaled_time();
    if t < S.check.get() || now::lobby_screen().is_none() { return; }
    S.check.set(t + 2.0);
    let limit = DynamicLobbies::LobbyLimit();
    if limit <= VANILLA || !now::am_host() { return; }
    let o = GameOptionsManager::Instance().currentNormalGameOptions();
    if o.MaxPlayers() == limit || t < S.fix.get() { return; }
    S.fix.set(t + 10.0);
    warning!("[LobbySizeLimit] MaxPlayers was {}, expected {limit}: re-applying.", o.MaxPlayers());
    o.set_MaxPlayers(limit);
    sync();
} }

#[cfg(test)]
mod tests {
    #[test]
    fn command() { for (t, n) in [("/size 20", Some(20)), ("/SIZE  7 ", Some(7)), ("/size", None), ("/size x", None), ("size 20", None)] { assert_eq!(super::size(t), n, "{t}"); } }
}
