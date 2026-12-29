//! All options, of The Other Roles and of every mod. The list lives in .NET: ids and chosen values come with one call for all.
use crate::prelude::*;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use tor::{CustomOption, TheOtherRolesPlugin};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Row { pub id: i32, pub kind: i32, pub default: i32, pub chosen: i32 }
static ROWS: Rows<Row> = Rows::new("rows|TheOtherRoles.CustomOption|options|id,type,defaultSelection,selection");
/// In the order of the list.
pub fn rows() -> Vec<Row> { let mut rows = Vec::new(); ROWS.each(|r| rows.push(*r)); rows }
/// In the order of the list, together with the objects. Holes in the list are left out.
pub fn all() -> Vec<(CustomOption, Row)> {
    CustomOption::options().to_vec().into_iter().zip(rows()).filter(|(o, _)| !o.is_null()).collect()
}
pub fn count() -> usize { CustomOption::options().len() }
/// `selections[i].ToString()`
pub fn value(o: &CustomOption, i: i32) -> String {
    let v = usize::try_from(i).ok().and_then(|i| o.selections().to_vec().into_iter().nth(i));
    v.map_or(String::new(), |v| own_text(&v))
}
fn own_text(v: &Managed) -> String { if v.is_null() { String::new() } else { thunk!("call|System.Object|ToString" => Str, v => &Managed).to_string() } }
/// All values of an option, each through `text`. In one call when they are all strings, which most are.
fn read_values(o: &CustomOption, text: fn(&Managed) -> String) -> Vec<String> {
    let all = o.selections();
    let joined = thunk!("call|TorRust.Box|Joined" => Str, &all.0 => &Managed);
    if joined.is_null() { all.to_vec().iter().map(text).collect() } else { joined.to_string().split('|').map(String::from).collect() }
}
/// As the settings menu shows them.
pub fn values(o: &CustomOption) -> Vec<String> { read_values(o, own_text) }
/// Without colours and with a point in numbers, as the preset files have them. Options with the same values share one list; it is read again
/// after half a minute, other mods translate their options at any time.
pub fn plain_values(o: &CustomOption, id: i32) -> Rc<Vec<String>> {
    #[derive(Default)]
    struct Known { of: (usize, i32), at: f32, by_id: HashMap<i32, Rc<Vec<String>>>, pool: HashSet<Rc<Vec<String>>> }
    static K: MainCell<RefCell<Option<Known>>> = MainCell::new(RefCell::new(None));
    let (of, t) = ((count(), host::data("UTS.Loc.Epoch").as_int().unwrap_or(0)), engine::real_time());
    let mut k = K.borrow_mut();
    if k.as_ref().is_none_or(|k| k.of != of || t - k.at > 30.0) { *k = Some(Known { of, at: t, ..Known::default() }); }
    let k = k.as_mut().unwrap();
    if let Some(v) = k.by_id.get(&id) { return v.clone(); }
    let v = Rc::new(read_values(o, Managed::show).iter().map(|v| plain(v)).collect::<Vec<_>>());
    let v = k.pool.get(&v).cloned().unwrap_or(v);
    k.pool.insert(v.clone());
    k.by_id.insert(id, v.clone());
    v
}
/// Without tags (<..>) and the space around.
pub fn plain(s: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(s.len()), s);
    while let Some(i) = rest.find('<') {
        let Some(n) = rest[i..].find('>') else { break };
        if n == 1 { out += &rest[..i + 1]; rest = &rest[i + 1..]; continue; } // "<>" is no tag
        out += &rest[..i];
        rest = &rest[i + n + 1..];
    }
    (out + rest).trim().into()
}
pub fn set_entry(o: &CustomOption, v: i32) { let e = o.entry(); if !e.is_null() { thunk!("set|BepInEx.Configuration.ConfigEntry{int}|Value" => (), &e => &Managed, v => i32); } }
/// Runs `f` with a single write of the config file of The Other Roles at the end instead of one for each value.
pub fn saved_once(f: impl FnOnce()) -> Result<(), String> {
    let c = thunk!("get|BepInEx.Unity.IL2CPP.BasePlugin|Config" => Managed, &TheOtherRolesPlugin::Instance().0 => &Managed);
    let save = thunk!("get|BepInEx.Configuration.ConfigFile|SaveOnConfigSet" => bool, &c => &Managed);
    let set = |on: bool| thunk!("set|BepInEx.Configuration.ConfigFile|SaveOnConfigSet" => (), &c => &Managed, on => bool);
    set(false);
    let r = guard(|| { f(); if save { thunk!("call|BepInEx.Configuration.ConfigFile|Save|" => (), &c => &Managed); } });
    set(save);
    r
}

// ---------------------------------------------------------------------------------------------- whose option is it

/// The receiver of The Other Roles drops the rest of a message at the first id it does not know. So one message never mixes the options of
/// two mods: a mod somebody does not have costs him only its own options.
struct Owners { count: usize, group: HashMap<i32, i32>, next: i32 }
static OWNERS: MainCell<RefCell<Option<Owners>>> = MainCell::new(RefCell::new(None));
/// -1 The Other Roles, then one number for each mod. An option no mod keeps in a static field gets one of its own.
pub fn group(id: i32) -> i32 {
    let n = count();
    let mut s = OWNERS.borrow_mut();
    if s.as_ref().is_none_or(|o| o.count != n) {
        let group = if il2::own::active() { common::opt::owners().into_iter().zip(-1..).flat_map(|((_, ids), g)| ids.into_iter().map(move |id| (id, g))).collect() } else {
            parse(&guard(|| thunk!("call|HostFixPlugin.Bridge|Groups" => Str).to_string()).unwrap_or_else(|e| { warning!("[OptionGroups] {e}"); String::new() }))
        };
        *s = Some(Owners { count: n, next: group.values().max().map_or(0, |g| g + 1), group });
    }
    let o = s.as_mut().unwrap();
    *o.group.entry(id).or_insert_with(|| { o.next += 1; o.next - 1 })
}
fn parse(text: &str) -> HashMap<i32, i32> { text.split(',').filter_map(|p| p.split_once(':')).filter_map(|(id, g)| Some((id.parse().ok()?, g.parse().ok()?))).collect() }
/// Ids with their group, The Other Roles first, inside a group in the order of the list. "Preset" (id 0) stays out.
pub fn ordered(ids: impl Iterator<Item = i32>) -> Vec<(i32, i32)> {
    let mut v: Vec<(i32, i32)> = ids.filter(|id| *id != 0).map(|id| (group(id), id)).collect();
    v.sort_by_key(|x| x.0);
    v
}
/// An import can set a value the option does not have. Guests would turn it into another one, the host would throw on reading it.
pub fn repair_ranges() {
    for (o, r) in all() {
        let _ = guard(|| {
            let n = o.selections().len() as i32;
            if n == 0 || (0..n).contains(&r.chosen) { return; }
            let to = r.default.clamp(0, n - 1);
            o.set_selection(to);
            let _ = guard(|| set_entry(&o, to));
            warning!("[OptionGroups] option {} '{}': value {} outside its {n} choices, back to default {to}.", r.id, o.name(), r.chosen);
        });
    }
}

// ---------------------------------------------------------------------------------------------- the message

const MOST: usize = 200;
fn pack(out: &mut Vec<u8>, mut v: u32) { while v > 127 { out.push(v as u8 | 128); v >>= 7; } out.push(v as u8); }
/// The next message, and how many options are in it: [count][id][value].. of one group and at most `bytes` long.
pub fn packet(queue: &[(i32, i32)], bytes: usize, value: impl Fn(i32) -> i32) -> (Vec<u8>, usize) {
    let (mut b, mut n) = (vec![0], 0);
    for (group, id) in queue.iter().take(MOST) {
        let end = b.len();
        if *group != queue[0].0 { break; }
        pack(&mut b, *id as u32);
        pack(&mut b, value(*id).max(0) as u32);
        if b.len() > bytes && n > 0 { b.truncate(end); break; }
        n += 1;
    }
    b[0] = n as u8;
    (b, n)
}
pub fn send_packet(b: &[u8]) { send(tor::CustomRPC::ShareOptions.0, |w| w.Write_Array(bytes(b))) }

// The Other Roles sends its options in the order of the list, 200 at a time: one unknown option in the middle (our own 1378 is number 17)
// costs a guest without it all behind it. Forgotten Fixes has a sender of its own.
patch_tor! { SHARE = CustomOption::M_ShareOptionSelections, (); prefix {
    if uts::loaded() || !now::am_host() || now::me().is_none() || PlayerControl::AllPlayerControls().len() <= 1 { return Run; }
    let sent = guard(|| {
        repair_ranges();
        let now: HashMap<i32, i32> = all().iter().map(|(_, r)| (r.id, r.chosen)).collect();
        let list = ordered(all().iter().map(|(_, r)| r.id));
        let (mut left, mut packets) = (&list[..], 0);
        while !left.is_empty() { let (b, n) = packet(left, usize::MAX, |id| now.get(&id).copied().unwrap_or(0)); send_packet(&b); left = &left[n..]; packets += 1; }
        info!("[OptionGroups] sent {} option(s) in {packets} packet(s), one mod per packet.", list.len());
    });
    match sent { Ok(()) => Skip, Err(e) => { warning!("[OptionGroups] grouped send failed, TOR's own instead: {e}"); Run } }
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tags() { for (a, b) in [(" <color=#FF0000FF>On</color> ", "On"), ("a < b", "a < b"), ("<b>x", "x"), ("a<>b", "a<>b"), ("", "")] { assert_eq!(plain(a), b); } }
    #[test]
    fn groups() { let g = parse("1:-1,20:-1,300:0,"); assert_eq!((g.len(), g[&1], g[&300]), (3, -1, 0)); assert!(parse("").is_empty()); }
    #[test]
    fn bytes_on_the_wire() {
        let q = [(-1, 5), (-1, 300), (0, 7)];
        assert_eq!(packet(&q, 900, |id| if id == 300 { 200 } else { 3 }), (vec![2, 5, 3, 0xAC, 2, 0xC8, 1], 2));
        assert_eq!(packet(&q[2..], 900, |_| -4), (vec![1, 7, 0], 1));
        let many: Vec<_> = (1..=250).map(|i| (3, i)).collect();
        assert_eq!(packet(&many, 900, |_| 1).1, 200);
        let far: Vec<_> = (0..250).map(|i| (3, 70_000 + i)).collect();
        assert_eq!(packet(&far, 900, |_| 300).1, 179);
        assert_eq!(packet(&far, usize::MAX, |_| 300).1, 200);
    }
}
