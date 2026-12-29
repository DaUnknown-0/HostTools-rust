//! TOR - Forgotten Fixes, if it is there: in this DLL straight through `link`, in C# looked through by `Bridge.cs` of the loader.
use crate::prelude::*;
use common::link;
use tor::CustomOption;

fn ask<T>(other: T, f: impl FnOnce() -> T) -> T { guard(f).unwrap_or(other) }
pub fn loaded() -> bool { static L: MainCell<core::cell::OnceCell<bool>> = MainCell::new(core::cell::OnceCell::new()); *L.get_or_init(|| link::ff() || ask(false, || thunk!("call|HostFixPlugin.Bridge|Loaded" => bool))) }
/// It still has the presets and the web page itself.
pub fn old() -> bool { !link::ff() && ask(false, || thunk!("call|HostFixPlugin.Bridge|Old" => bool)) }
/// The player has answered its version check. Always true without it.
pub fn has_mod(client: i32) -> bool { if link::ff() { return link::ff_has_mod(client); } !loaded() || ask(true, || thunk!("call|HostFixPlugin.Bridge|HasMod" => bool, client => i32)) }
pub fn mismatch() -> String { if !loaded() { return String::new(); } if link::ff() { return link::ff_mismatch(); } ask(String::new(), || thunk!("call|HostFixPlugin.Bridge|Mismatch" => Str).to_string()) }
/// Closes one of its windows that would lie over ours.
pub fn close_panel(name: &str) { if link::ff() { link::ff_close_windows() } else if loaded() { let _ = guard(|| thunk!("call|HostFixPlugin.Bridge|ClosePanel" => (), Str::new(name) => Str)); } }
/// It still has option messages waiting.
pub fn sending() -> bool { if link::ff() { return link::ff_sending(); } loaded() && ask(false, || thunk!("call|HostFixPlugin.Bridge|Sending" => bool)) }
/// All options go out through its queue. False: it has none.
pub fn queue_full_sync() -> bool { if link::ff() { link::ff_queue_full_sync(); return true; } loaded() && ask(false, || thunk!("call|HostFixPlugin.Bridge|QueueFullSync" => bool)) }
/// The title comes from its tables and follows the language.
pub fn bind_title(o: &CustomOption, key: &str) { if link::ff() { link::ff_bind_title(o, key) } else if loaded() { let _ = guard(|| thunk!("call|HostFixPlugin.Bridge|BindTitle" => (), o => &CustomOption, Str::new(key) => Str)); } }
pub fn has_connections() -> bool { static H: MainCell<core::cell::OnceCell<bool>> = MainCell::new(core::cell::OnceCell::new()); *H.get_or_init(|| link::ff() || loaded() && ask(false, || thunk!("call|HostFixPlugin.Bridge|HasConnections" => bool))) }
/// Sends these options: through its queue, else with the full sync of The Other Roles. How many messages it takes.
pub fn send_paced(ids: &[i32]) -> i32 {
    let ids: Vec<i32> = ids.iter().copied().filter(|i| *i != 0).collect();
    if ids.is_empty() { return 0; }
    if link::ff() { return link::ff_send_paced(&ids); }
    let ids: Vec<String> = ids.iter().map(i32::to_string).collect();
    if loaded() {
        match guard(|| thunk!("call|HostFixPlugin.Bridge|SendPaced" => i32, Str::new(&ids.join(",")) => Str)) { Ok(n) if n >= 0 => return n, Ok(_) => {} Err(e) => warning!("[HostShared] Forgotten Fixes sync failed, TOR's own one instead: {e}") }
    }
    let _ = guard(CustomOption::ShareOptionSelections);
    1
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level { Grey, Green, Yellow, Red }
/// How a player answers its pings, in milliseconds; `median` is negative while nothing is known.
#[derive(Clone, Debug, PartialEq)]
pub struct Connection { pub name: String, pub level: Level, pub median: i32, pub worst: i32, pub lost: i32, pub asked: i32, pub drops: i32 }
pub fn connections() -> Vec<Connection> { if !has_connections() { return Vec::new(); } if link::ff() { return parse(&link::ff_connections()); } parse(&ask(String::new(), || thunk!("call|HostFixPlugin.Bridge|Connections" => Str).to_string())) }
fn parse(text: &str) -> Vec<Connection> {
    text.lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        let n = |i: usize, other: i32| f.get(i).and_then(|v| v.parse().ok()).unwrap_or(other);
        let level = match *f.get(1)? { "Red" => Level::Red, "Yellow" => Level::Yellow, "Green" => Level::Green, _ => Level::Grey };
        Some(Connection { name: if f[0].is_empty() { "?".into() } else { f[0].into() }, level, median: n(2, -1), worst: n(3, -1), lost: n(4, 0), asked: n(5, 0), drops: n(6, 0) })
    }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn rows() {
        let r = super::parse("Anna\tRed\t120\t900\t2\t30\t1\n\tx\t\t\t\t\t");
        assert_eq!((r.len(), r[0].level, r[0].worst, r[0].drops, r[1].name.as_str(), r[1].level, r[1].median, r[1].lost), (2, super::Level::Red, 900, 1, "?", super::Level::Grey, -1, 0));
    }
}
