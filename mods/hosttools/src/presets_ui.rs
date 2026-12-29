//! The window of the presets: save, load, update, rename, delete, and for how many players a preset is meant. While it is closed, the preset
//! that fits the number of players is suggested once.
use crate::prelude::*;
use crate::presets::{self, Preset};
use crate::window::{self, Key, Window, RIGHT_MIDDLE};
use std::path::PathBuf;

const W: f32 = 1300.0;
const INSET: f32 = 34.0;
const ROW: f32 = 66.0;
const STEP: f32 = 74.0;
const BUTTON: f32 = 138.0;
const GAP: f32 = 10.0;
const PAGE: usize = 8;

#[derive(Clone, PartialEq)]
enum Ask { Save(PathBuf), Update(PathBuf), Delete(PathBuf) }
/// `confirm`: what a second press of the same button does, and until when. `field`: the text typed so far, on the screen.
struct State { typed: String, renaming: Option<Preset>, list: Vec<(Preset, usize)>, page: usize, confirm: Option<(Ask, f32)>, status: (String, Color), field: Gc<TextMeshProUGUI>, next: f32 }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
static WINDOW: Window = Window::new();
fn with<R>(f: impl FnOnce(&mut State) -> R) -> R { f(S.borrow_mut().get_or_insert_with(|| State { typed: String::new(), renaming: None, list: Vec::new(), page: 0, confirm: None, status: (String::new(), ui::MUTED), field: Gc::new(TextMeshProUGUI::NULL), next: 0.0 })) }

pub fn possible() -> bool { now::lobby_screen().is_some() && now::am_host() }
every_frame! { TICK @16; {
    if !WINDOW.open() { suggest(); return; }
    stay();
    let t = engine::real_time();
    if with(|s| s.confirm.as_ref().is_some_and(|c| t > c.1)) { with(|s| s.confirm = None); return draw(); }
    if let Some(p) = window::pasted() { with(|s| { s.typed.push_str(&p); s.typed = s.typed.chars().take(presets::MAX_NAME).collect(); }); return show_typed(); }
    match with(|s| window::typing(&mut s.typed, presets::MAX_NAME)) {
        Key::Escape => { if with(|s| { let had = s.renaming.is_some() || !s.typed.is_empty(); s.renaming = None; s.typed.clear(); had }) { draw() } else { close() } return; }
        Key::Enter => return commit(),
        Key::Typed => return show_typed(),
        Key::None => {}
    }
    if t < with(|s| s.next) { return; }
    with(|s| s.next = t + 0.5);
    if possible() { show_typed() } else { close() }
} }
pub fn toggle() {
    if WINDOW.open() { return close(); }
    uts::close_panel("NewcomerShieldUI");
    uts::close_panel("EarlyDeathShieldUI");
    with(|s| { s.typed.clear(); (s.renaming, s.confirm, s.page) = (None, None, 0); });
    reload();
    draw();
    TICK.wake();
}
fn close() { WINDOW.close(); with(|s| (s.renaming, s.confirm) = (None, None)); }
patch! { JOINED = AmongUsClient::M_OnGameJoined, (this: AmongUsClient, code: Str); postfix { if WINDOW.open() { close(); } } }
fn reload() { OFFER.borrow_mut().seen = false; let list = presets::list().into_iter().map(|p| { let n = presets::differences(&p); (p, n) }).collect(); with(|s| s.list = list) }
fn show_typed() {
    let (t, typed, renaming) = with(|s| (s.field.get(), s.typed.clone(), s.renaming.is_some()));
    window::show_input(t, &typed, &tr(if renaming { "hostfix.presets.rename_placeholder" } else { "hostfix.presets.name_placeholder" }));
}
fn say_status(text: String, color: Color) { with(|s| s.status = (text, color)); draw() }
/// `ok`: whether it worked.
fn result(ok: bool, text: String) { if ok { say_status(text, ui::GOOD) } else { say_status(tr("hostfix.presets.failed"), ui::BAD) } }
/// True at the second press of the same button.
fn sure(ask: Ask) -> bool { with(|s| { if s.confirm.as_ref().is_some_and(|c| c.0 == ask) { s.confirm = None; true } else { s.confirm = Some((ask, engine::real_time() + 3.0)); false } }) }

// ---------------------------------------------------------------------------------------------- what the buttons do

/// Enter, or the button next to the field.
fn commit() {
    let (mut name, renaming) = with(|s| (presets::clean_name(&s.typed), s.renaming.clone()));
    if let Some(p) = renaming {
        if name.is_empty() { return say_status(tr("hostfix.presets.need_name"), ui::WARN); }
        if presets::name_taken(&name, &p.path) { return say_status(trf("hostfix.presets.name_taken", &[&name]), ui::WARN); }
        let ok = presets::rename(&p, &name);
        with(|s| { s.renaming = None; s.typed.clear(); });
        reload();
        return result(ok, trf("hostfix.presets.renamed", &[&p.name, &name]));
    }
    let known = |n: &str| with(|s| s.list.iter().find(|p| p.0.name.to_lowercase() == n.to_lowercase()).map(|p| p.0.clone()));
    if name.is_empty() { let stem = tr("hostfix.presets.default_name"); name = (1..).map(|i| format!("{stem} {i}")).find(|n| known(n).is_none()).unwrap(); }
    let (ok, text) = match known(&name) {
        Some(p) => {
            if !sure(Ask::Save(p.path.clone())) { return say_status(trf("hostfix.presets.name_exists", &[&name]), ui::WARN); }
            let new = presets::overwrite(&p);
            (new.is_some(), trf("hostfix.presets.updated", &[&p.name, &new.map_or(0, |n| n.count)]))
        }
        None => { let new = presets::save_new(&name); (new.is_some(), new.map_or(String::new(), |p| trf("hostfix.presets.saved", &[&p.name, &p.count]))) }
    };
    with(|s| { s.typed.clear(); s.page = 0; });
    reload();
    result(ok, text);
}
fn load(p: &Preset) {
    match presets::load(p) {
        Err(e) => say_status(trf("hostfix.presets.load_failed", &[&e]), ui::BAD),
        Ok(r) => {
            let unknown = if r.unknown > 0 { format!(" {}", trf("hostfix.presets.unknown", &[&r.unknown])) } else { String::new() };
            reload();
            say_status(crate::tools::loaded_text(&p.name, Ok(r)) + &unknown, ui::GOOD);
        }
    }
}
fn update(p: &Preset) {
    if !sure(Ask::Update(p.path.clone())) { return draw(); }
    let new = presets::overwrite(p);
    reload();
    result(new.is_some(), trf("hostfix.presets.updated", &[&p.name, &new.map_or(0, |n| n.count)]));
}
fn delete(p: &Preset) {
    if !sure(Ask::Delete(p.path.clone())) { return draw(); }
    let ok = presets::delete(p);
    with(|s| if s.renaming.as_ref().is_some_and(|r| r.path == p.path) { s.renaming = None; s.typed.clear(); });
    reload();
    result(ok, trf("hostfix.presets.deleted", &[&p.name]));
}
fn rename(p: &Preset) { with(|s| { s.typed = p.name.clone(); s.renaming = Some(p.clone()); s.confirm = None; }); draw() }
/// The range typed in the field, else the next of the fixed ones; after the last one, and after a typed one, none.
fn next_players(p: &Preset, typed: Option<(i32, i32)>) -> (i32, i32) {
    if let Some(t) = typed { return t; }
    if !p.has_players() { return presets::BANDS[0]; }
    presets::BANDS.iter().position(|b| *b == p.players).and_then(|i| presets::BANDS.get(i + 1)).copied().unwrap_or((0, 0))
}
fn players(p: &Preset) {
    let typed = presets::parse_players(&with(|s| s.typed.clone()));
    let to = next_players(p, typed);
    let ok = presets::set_players(p, to);
    if typed.is_some() { with(|s| s.typed.clear()); }
    OFFER.borrow_mut().fits = None;
    reload();
    result(ok, if to.0 > 0 { trf("hostfix.presets.players_set", &[&p.name, &to.0, &to.1]) } else { trf("hostfix.presets.players_cleared", &[&p.name]) });
}

// ---------------------------------------------------------------------------------------------- the preset that fits the lobby

/// `seen`: looked for with this number of players and these presets. `fits`: the preset for the last number of players that has held for a
/// while. `offer`: it waits in the lobby menu, for so many players.
struct Offer { next: f32, count: i32, since: f32, seen: bool, fits: Option<String>, offer: Option<(Preset, i32)> }
static OFFER: MainCell<RefCell<Offer>> = MainCell::new(RefCell::new(Offer { next: 0.0, count: -1, since: 0.0, seen: false, fits: None, offer: None }));
pub fn offered() -> bool { OFFER.borrow().offer.is_some() }
pub fn offer_label() -> String { OFFER.borrow().offer.as_ref().map_or(String::new(), |(p, n)| trf("hostfix.presets.offer_button", &[&p.name, n])) }
pub fn load_offered() { let o = OFFER.borrow_mut().offer.take(); if let Some((p, _)) = o { say(&crate::tools::loaded_text(&p.name, presets::load(&p))); } }
/// Joining players change the number every few seconds, so it has to hold for a while. One hint per preset, again only after another one, or
/// none, has fitted in between.
fn suggest() {
    let t = engine::real_time();
    let mut o = OFFER.borrow_mut();
    if t < o.next { return; }
    o.next = t + 2.0;
    if !possible() { (o.count, o.fits, o.offer) = (-1, None, None); return; }
    let n = now::players().into_iter().filter(|p| p.Data().live().is_some_and(|d| !d.Disconnected())).count() as i32;
    if n != o.count { (o.count, o.since, o.seen) = (n, t, false); return; }
    if o.seen || t - o.since < 15.0 { return; }
    o.seen = true;
    if o.offer.as_ref().is_some_and(|(p, _)| !(p.players.0..=p.players.1).contains(&n)) { o.offer = None; }
    let fit = presets::fit_for(n);
    let name = fit.as_ref().map_or(String::new(), |p| p.name.clone());
    if o.fits.as_ref() == Some(&name) { return; }
    o.fits = Some(name);
    let Some(p) = fit else { return };
    let d = presets::differences(&p);
    if d == 0 { o.offer = None; return; }
    let text = trf("hostfix.presets.suggest_chat", &[&n, &p.name, &d]);
    info!("[Presets] {n} players: '{}' ({}-{}) suggested, {d} option(s) differ", p.name, p.players.0, p.players.1);
    o.offer = Some((p, n));
    drop(o);
    say(&text);
}

// ---------------------------------------------------------------------------------------------- the window

fn draw() {
    let (pages, page, shown, renaming, confirm, status) = with(|s| {
        let pages = s.list.len().div_ceil(PAGE).max(1);
        s.page = s.page.min(pages - 1);
        (pages, s.page, s.list.iter().skip(s.page * PAGE).take(PAGE).cloned().collect::<Vec<_>>(), s.renaming.clone(), s.confirm.as_ref().map(|c| c.0.clone()), s.status.clone())
    });
    const H: f32 = 262.0 + PAGE as f32 * STEP + 120.0;
    const FIELD: f32 = -168.0;
    const FIELD_H: f32 = 58.0;
    const WIDE: f32 = BUTTON + 40.0;
    WINDOW.show("UTSSettingsPresetsUI", 9500, close, |root| {
        let panel = ui::center_panel(root, v2(W, H));
        let y = window::title(panel, &tr("hostfix.presets.title"), 16.0, 34.0, ui::TEAL);
        ui::subtitle(panel, &tr("hostfix.presets.subtitle"), y - 6.0);
        ui::close_button(panel, close);

        let t = window::input(panel, v2(INSET + 5.0, FIELD), v2(W - 2.0 * INSET - 10.0 - 2.0 * WIDE - GAP, FIELD_H), 22.0);
        with(|s| s.field = Gc::new(t));
        show_typed();
        let top = |key: &str, x: f32, color: Color, click: fn()| window::button(panel, &tr(key), ui::TOP_RIGHT, v2(-INSET - 5.0 - x, FIELD - 2.0), v2(WIDE, FIELD_H - 4.0), color, click);
        if renaming.is_some() {
            top("hostfix.presets.rename_do", WIDE + GAP, ui::AMBER, commit);
            top("hostfix.presets.cancel", 0.0, ui::GREY, || { with(|s| { s.renaming = None; s.typed.clear(); }); draw() });
        } else {
            let sure = matches!(confirm, Some(Ask::Save(_)));
            top(if sure { "hostfix.presets.sure" } else { "hostfix.presets.save" }, 0.0, if sure { ui::RED } else { ui::GREEN }, commit);
            top("hostfix.presets.folder", WIDE + GAP, ui::BLUE, presets::open_folder);
        }

        let mut y = FIELD - FIELD_H - 26.0;
        if shown.is_empty() { window::italic(ui::text(panel, &tr("hostfix.presets.none"), 18.0, ui::MUTED, v2(INSET + 10.0, y - 10.0), v2(W - 2.0 * INSET - 20.0, 80.0))); }
        for (p, n) in shown { row(panel, p, n, y, renaming.as_ref(), confirm.as_ref()); y -= STEP; }

        ui::label(panel, &status.0, 17.0, status.1, [Vector2::ZERO, v2(1.0, 0.0), Vector2::ZERO], v2(INSET + 10.0, 30.0), v2(-2.0 * INSET - 20.0 - if pages > 1 { 260.0 } else { 0.0 }, 56.0), TextAlignmentOptions::Left);
        if pages == 1 { return; }
        let corner: Anchor = [v2(1.0, 0.0); 3];
        let step = |text: &str, x: f32, to: Option<usize>| window::button(panel, text, corner, v2(x, 30.0), v2(60.0, 50.0), if to.is_some() { ui::BLUE } else { ui::GREY }, move || if let Some(to) = to { with(|s| s.page = to); draw() });
        step("<", -INSET - 170.0, page.checked_sub(1));
        window::bold(ui::label(panel, &format!("{} / {pages}", page + 1), 18.0, Color::WHITE, corner, v2(-INSET - 70.0, 30.0), v2(100.0, 50.0), TextAlignmentOptions::Center));
        step(">", -INSET, Some(page + 1).filter(|p| *p < pages));
    });
}
fn row(panel: GameObject, p: Preset, different: usize, y: f32, renaming: Option<&Preset>, confirm: Option<&Ask>) {
    let last = presets::last_name().is_some_and(|n| n.to_lowercase() == p.name.to_lowercase());
    let editing = renaming.is_some_and(|r| r.path == p.path);
    let row = ui::row(panel, y, ROW, INSET, if last || editing { ui::FIELD_LIGHT } else { ui::FIELD });
    let tag = if last { format!("  <color=#5FE0D2><size=70%>{}</size></color>", tr("hostfix.presets.current_tag")) } else { String::new() };
    let left = v2(0.0, 0.5);
    window::bold(ui::label(row, &format!("{}{tag}", p.name), 20.0, Color::WHITE, [left, v2(0.0, 1.0), left], v2(18.0, -2.0), v2(560.0, 0.0), TextAlignmentOptions::Left));
    let c = kit::Clock::at(p.saved);
    let mut about = trf("hostfix.presets.meta", &[&format!("{:02}.{:02}.{}  {}", c.day, c.month, c.year, &c.time()[..5]), &p.count]);
    if p.vanilla.is_none() { about += &format!(" {}", tr("hostfix.presets.no_vanilla")); }
    about += &format!("  ·  {}", if different == 0 { tr("hostfix.presets.matches") } else { trf("hostfix.presets.differ", &[&different]) });
    ui::label(row, &about, 14.0, if different == 0 { ui::GOOD } else { ui::MUTED }, [Vector2::ZERO, left, left], v2(18.0, 2.0), v2(560.0, 0.0), TextAlignmentOptions::Left);

    let asked = |a: Ask| confirm == Some(&a);
    let (delete_sure, update_sure) = (asked(Ask::Delete(p.path.clone())), asked(Ask::Update(p.path.clone())));
    let text = |sure: bool, key: &str| tr(if sure { "hostfix.presets.sure" } else { key });
    let range = if p.has_players() { trf("hostfix.presets.players_range", &[&p.players.0, &p.players.1]) } else { tr("hostfix.presets.players_none") };
    let list: [(String, Color, fn(&Preset)); 5] = [
        (text(delete_sure, "hostfix.presets.delete"), ui::RED, delete),
        (tr("hostfix.presets.rename"), if editing { ui::AMBER } else { ui::GREY }, rename),
        (text(update_sure, "hostfix.presets.update"), if update_sure { ui::RED } else { ui::BLUE }, update),
        (tr("hostfix.presets.load"), if different == 0 { ui::GREY } else { ui::GREEN }, load),
        (range, if p.has_players() { ui::TEAL } else { ui::GREY }, players),
    ];
    let p = std::rc::Rc::new(p);
    for (i, (text, color, click)) in list.into_iter().enumerate() {
        let p = p.clone();
        window::button(row, &text, RIGHT_MIDDLE, v2(-10.0 - i as f32 * (BUTTON + GAP), 0.0), v2(if i == 4 { 110.0 } else { BUTTON }, ROW - 18.0), color, move || click(&p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        let p = |players| { let mut p = Preset::default(); p.players = players; p };
        assert_eq!((next_players(&p((0, 0)), None), next_players(&p((4, 6)), None), next_players(&p((16, 25)), None)), ((4, 6), (7, 9), (0, 0)));
        assert_eq!((next_players(&p((5, 8)), None), next_players(&p((4, 6)), Some((2, 3)))), ((0, 0), (2, 3)));
    }
}
