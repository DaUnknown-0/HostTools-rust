//! Our texts (hostfix.*) in the language TOR - Forgotten Fixes has chosen (AppDomain "UTS.Loc.ActiveCode"), else in that of the game.
//! Single texts can be replaced in `BepInEx/config/UTSLocalization/<code>.json`.
use crate::prelude::*;
use std::collections::HashMap;
use std::fmt::Display;

macro_rules! tables { ($($code:literal)*) => {
    const CODES: &[&str] = &[$($code),*];
    fn packed(code: &str) -> &'static [u8] { match code { $($code => include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/res/loc/", $code, ".gz")),)* _ => &[] } }
}; }
// the first sixteen in the order of the game
tables! { "en" "latam" "brazilian" "portuguese" "korean" "russian" "dutch" "filipino" "french" "german" "italian" "japanese" "spanish" "schinese" "tchinese" "irish" "tr" "pl" "cs" "hu" "ro" "sv" "fi" "uk" "id" "vi" }

#[derive(Default)]
struct State { texts: HashMap<String, String>, code: String, epoch: i32, serial: i32 }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));

fn add(texts: &mut HashMap<String, String>, json: &str, code: &str) {
    match kit::Json::parse(json.trim_start_matches('\u{feff}')) {
        Ok(j) => for (k, v) in j.map() { if let (true, Some(v)) = (k.starts_with("hostfix.") && !k.starts_with("hostfix.updater."), v.text()) { if !v.is_empty() { texts.insert(k.clone(), v.into()); } } },
        Err(e) => warning!("[HFLoc] table {code} failed: {e}"),
    }
}
fn table(code: &str, own: Option<String>) -> HashMap<String, String> {
    let mut t = HashMap::new();
    for c in ["en", code] { if let Ok(d) = kit::zip::gunzip(packed(c)) { add(&mut t, &String::from_utf8_lossy(&d), c); } }
    if let Some(o) = own { add(&mut t, &o, code); }
    t
}
fn resolve() -> &'static str {
    if let Some(c) = host::data("UTS.Loc.ActiveCode").as_text() { if let Some(c) = CODES.iter().find(|k| **k == c) { return c; } }
    let i = guard(|| DataManager::Settings().Language().CurrentLanguage().0).unwrap_or(0);
    CODES[..16].get(i as usize).copied().unwrap_or("en")
}
fn epoch() -> i32 { host::data("UTS.Loc.Epoch").as_int().unwrap_or(-1) }
pub fn apply(reason: &str) {
    let code = resolve();
    let texts = table(code, std::fs::read_to_string(host::path(host::Dir::Config).join("UTSLocalization").join(format!("{code}.json"))).ok());
    info!("[HFLoc] language \"{code}\" applied ({} keys, {reason})", texts.len());
    let serial = serial() + 1;
    *S.borrow_mut() = Some(State { texts, code: code.into(), epoch: epoch(), serial });
    crate::web::build_page();
}
fn check() {
    let epoch = epoch();
    // Forgotten Fixes raises it with every language it applies
    if epoch >= 0 && S.borrow().as_ref().is_some_and(|s| s.epoch == epoch) { return; }
    let code = resolve();
    let (same_code, same) = S.borrow().as_ref().map_or((false, false), |s| (s.code == code, s.epoch == epoch));
    if !same_code || !same { apply(if same_code { "epoch change" } else { "language change" }); }
}
static NEXT: MainCell<Cell<f32>> = MainCell::new(Cell::new(0.0));
every_frame! { POLL @16; { let t = engine::unscaled_time(); if t >= NEXT.get() && now::hud().is_some() { NEXT.set(t + 0.5); check(); } } }
patch! { MENU = MainMenuManager::M_Start, (this: MainMenuManager); postfix { check(); } }

/// The text of a key: this language, else English, else the key itself.
pub fn tr(key: &str) -> String { S.borrow().as_ref().and_then(|s| s.texts.get(key).cloned()).unwrap_or_else(|| key.into()) }
/// With values for {0}, {1}, ...: `trf("hostfix.x", &[&name, &count])`
pub fn trf(key: &str, args: &[&dyn Display]) -> String { fill(&tr(key), args) }
/// The texts have plain numbers in braces only. A value with braces stays as it is.
fn fill(text: &str, args: &[&dyn Display]) -> String {
    let mut parts = text.split('{');
    let mut out = String::from(parts.next().unwrap_or(""));
    for part in parts {
        match part.split_once('}').and_then(|(n, rest)| Some((args.get(n.parse::<usize>().ok()?)?, rest))) { Some((a, rest)) => { out += &a.to_string(); out += rest; } None => { out.push('{'); out += part; } }
    }
    out
}
pub fn code() -> String { S.borrow().as_ref().map_or("en".into(), |s| s.code.clone()) }
/// Goes up with every change of the texts.
pub fn serial() -> i32 { S.borrow().as_ref().map_or(0, |s| s.serial) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tables() {
        let en = table("en", None);
        assert!(en.len() > 150);
        for c in CODES { assert_eq!(table(c, None).len(), en.len(), "{c}"); }
        let own = table("german", Some("{\"hostfix.tools.title\":\"X\",\"uts.x\":\"1\",\"hostfix.presets.load\":\"\"}".into()));
        assert_eq!((own["hostfix.tools.title"].as_str(), own.contains_key("uts.x"), own["hostfix.presets.load"].is_empty()), ("X", false, false));
        assert_eq!(fill("{1}: {0} {2}{x} {", &[&"{1}", &7]), "7: {1} {2}{x} {");
    }
}
