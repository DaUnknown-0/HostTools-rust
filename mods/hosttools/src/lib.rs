//! TOR - Host Tools, ported from 1.3.0. Only the host needs it.
// Based on The Other Roles (https://github.com/TheOtherRolesAU/TheOtherRoles), GPL-3.0.
#![allow(clippy::type_complexity)]
mod connections;
mod fixes;
mod loc;
mod lobby_size;
mod menu;
mod options;
mod panel;
mod presets;
mod presets_ui;
mod recorder;
mod resync;
mod share;
mod stats;
mod tools;
mod uts;
mod web;
mod window;

mod prelude {
    pub use crate::loc::{tr, trf};
    pub(crate) use crate::{loc, options, uts};
    pub use common::{now, panels, people, ui, ui_game};
    pub use game::{engine, *};
    pub use il2::prelude::*;
    pub use common::ui::Anchor;
    pub use il2::{host, net_fn, task};
    /// A line in the host's own chat, nobody else sees it.
    pub fn say(text: &str) { let _ = guard(|| if let (Some(h), Some(me)) = (now::hud(), now::me()) { if let Some(c) = h.Chat().live() { c.AddChat(me, text, true); } }); }
    /// Hosting a lobby or a round, not in free play.
    pub fn hosting() -> bool { now::client().is_some_and(|c| c.HostId() == c.ClientId() && c.NetworkMode() != NetworkModes::FreePlay) }
    /// One message of ours on a call id, to everybody.
    pub fn send(call: i32, write: impl FnOnce(MessageWriter)) {
        let (Some(c), Some(me)) = (now::client(), now::me()) else { return };
        let w = c.StartRpcImmediately(me.NetId(), call as u8, SendOption::Reliable, -1);
        write(w);
        c.FinishRpcImmediately(w);
    }
}
use prelude::*;

pub const NAME: &str = "TOR - Host Tools";
/// What the page and the version line call themselves.
pub const VERSION: &str = include_str!("../version.txt").trim_ascii_end();

/// The patches of `common` that belong to its windows. Its other parts are those of TOR - Forgotten Fixes and stay asleep
/// when it is not there.
const PARTS: [&str; 5] = ["hosttools::", "common::modal::", "common::panels::", "common::ui_game::", "common::now::"];
/// With an old Forgotten Fixes, which still has the tools itself.
const FIXES: [&str; 2] = ["hosttools::fixes::", "hosttools::loc::"];

pub fn load() {
    info!("{NAME} v{VERSION} loading...");
    let enabled = Setting::bind("General", "Enabled", true, "Enable this mod");
    loc::apply("initial load");
    let on = enabled.get();
    host::register_in_manager(&enabled, on, Color::rgb(0.0, 1.0, 1.0), "DaUnknown-0", "TOR-Host-Fix", il2::version(VERSION));
    if !on { info!("{NAME} is disabled in config, skipping load."); return; }
    fixes::SNITCH.setting();
    let old = uts::old();
    if old { warning!("[HostTools] TOR - Forgotten Fixes is older than this mod expects: the tools stay off (that version still has the presets and the web page itself). Update Forgotten Fixes."); }
    else if let Err(e) = guard(tools) { error!("[HostTools] start failed: {e}"); }
    il2::hook::only(if old { &FIXES } else { &PARTS });
    il2::hook::install_all();
    info!("{NAME} v{VERSION} loaded.");
}
fn tools() {
    web::ENABLED.setting();
    web::PORT.setting();
    lobby_size::create();
    tools::SHOW_NOTES.setting();
    tools::WARN_MISSING.setting();
    resync::ENABLED.setting();
    web::start();
    info!("[HostTools] tools started ({} TOR - Forgotten Fixes).", if uts::loaded() { "with" } else { "without" });
}

#[cfg(test)]
mod tests {
    #[test]
    fn parts() {
        use il2::hook::Entry;
        let names: Vec<&str> = il2::hook::all().filter_map(|e| match e { Entry::Game(p) => Some(p.name), Entry::Net(p) => Some(p.name), Entry::Frame(p) => Some(p.name), _ => None }).collect();
        for p in super::PARTS.iter().chain(&super::FIXES) { assert!(names.iter().any(|n| n.starts_with(p)), "nothing starts with {p}: {names:?}"); }
    }
}
