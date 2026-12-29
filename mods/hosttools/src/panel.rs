//! The host's window for the tools: start check, settings of the last rounds, evening plan, players (notes and block list), statistics.
use crate::prelude::*;
use crate::stats::{self, Period, Person};
use crate::tools::{self, Kind, Step};
use crate::window::{self, Key, Window, LEFT_BOTTOM, LEFT_MIDDLE, RIGHT_MIDDLE};
use crate::presets;
use common::ui_game;

const INSET: f32 = 34.0;
const ROW: f32 = 46.0;
const STEP: f32 = 52.0;
const MAX_NOTE: usize = 90;
const LIGHT_RED: Color = Color::rgb(1.0, 0.42, 0.42);
const LIGHT_YELLOW: Color = Color::rgb(1.0, 0.86, 0.3);
const SMALL_PRINT: Color = Color::rgb(0.8, 0.8, 0.8);

#[derive(Clone, Copy, PartialEq)]
enum Tab { Check, Log, Plan, Players, Stats }
const TABS: [(Tab, &str); 5] = [(Tab::Check, "check"), (Tab::Log, "log"), (Tab::Plan, "plan"), (Tab::Players, "players"), (Tab::Stats, "stats")];
const PERIODS: [(Period, &str); 4] = [(Period::Today, "stats_today"), (Period::Week, "stats_week"), (Period::Month, "stats_month"), (Period::All, "stats_all")];
const SORTS: [&str; 4] = ["stats_sort_early", "stats_sort_rounds", "stats_sort_wins", "stats_sort_kills"];

/// `confirm`: the button that wants a second press, and until when. `edit`: whose note is written, key and name. `next`: when to look again.
#[derive(Clone)]
struct State { tab: Tab, confirm: Option<(String, f32)>, status: String, show_blocked: bool, edit: Option<(String, String)>, typed: String, field: TextMeshProUGUI, next: f32, period: Period, sort: usize, page: usize }
static S: MainCell<RefCell<State>> = MainCell::new(RefCell::new(State { tab: Tab::Check, confirm: None, status: String::new(), show_blocked: false, edit: None, typed: String::new(), field: TextMeshProUGUI::NULL, next: 0.0, period: Period::Today, sort: 0, page: 0 }));
static WINDOW: Window = Window::new();
fn with<R>(f: impl FnOnce(&mut State) -> R) -> R { f(&mut S.borrow_mut()) }
fn t(key: &str) -> String { tr(&format!("hostfix.tools.{key}")) }
fn tf(key: &str, args: &[&dyn std::fmt::Display]) -> String { trf(&format!("hostfix.tools.{key}"), args) }

/// The entry of the lobby menu, with the number of things in the way of the start.
pub fn label() -> String {
    let n = tools::checked(|l| l.iter().filter(|i| i.0 == Kind::Block).count());
    if n > 0 { format!("{} {}", t("button"), tf("button_blocked", &[&n])) } else { t("button") }
}
every_frame! { TICK @16; {
    if !WINDOW.open() { return; }
    stay();
    if !tools::in_lobby() { return close(); }
    let time = engine::real_time();
    if with(|s| s.confirm.as_ref().is_some_and(|c| time > c.1)) { with(|s| s.confirm = None); return draw(); }
    if with(|s| s.edit.is_some()) {
        match with(|s| window::typing(&mut s.typed, MAX_NOTE)) {
            Key::Escape => { with(|s| { s.edit = None; s.typed.clear(); }); return draw(); }
            Key::Enter => return save_note(),
            Key::Typed => return show_typed(),
            Key::None => {}
        }
    } else if Input::GetKeyDown(KeyCode::Escape) { return close(); }
    if time < with(|s| s.next) { return; }
    let (editing, tab) = with(|s| (s.edit.is_some(), s.tab));
    if editing { with(|s| s.next = time + 0.5); show_typed() } else if matches!(tab, Tab::Check | Tab::Players) { draw() } else { with(|s| s.next = time + 2.0) }
} }
pub fn toggle() { if WINDOW.open() { return close(); } with(|s| { (s.confirm, s.edit) = (None, None); s.status.clear(); }); draw(); TICK.wake(); }
fn close() { WINDOW.close(); with(|s| (s.confirm, s.edit) = (None, None)); }
patch! { JOINED = AmongUsClient::M_OnGameJoined, (this: AmongUsClient, code: Str); postfix { if WINDOW.open() { close(); } } }
patch! { BEGIN = GameStartManager::M_BeginGame, (this: GameStartManager); postfix { if WINDOW.open() { close(); } } }
/// Changes something and draws the window again.
fn change(f: impl FnOnce(&mut State)) { with(f); draw() }
/// True at the second press of the same button.
fn sure(key: &str) -> bool {
    if with(|s| s.confirm.as_ref().is_some_and(|c| c.0 == key)) { with(|s| s.confirm = None); return true; }
    change(|s| s.confirm = Some((key.into(), engine::real_time() + 3.0)));
    false
}
fn show_typed() { let (field, typed, name) = with(|s| (s.field, s.typed.clone(), s.edit.clone().map_or(String::new(), |e| e.1))); window::show_input(field, &typed, &tf("note_placeholder", &[&name])); }
fn save_note() {
    let (Some((key, name)), typed) = with(|s| (s.edit.take(), std::mem::take(&mut s.typed))) else { return };
    tools::set_note(&key, &name, &typed);
    change(|s| s.status = tf(if typed.trim().is_empty() { "note_removed" } else { "note_saved" }, &[&name]));
}

// ---------------------------------------------------------------------------------------------- the frame

struct Page { panel: GameObject, w: f32, h: f32, s: State }
fn draw() {
    let mut s = with(|s| { s.next = engine::real_time() + 1.5; s.clone() });
    let game = ui_game::ready(); // always in the lobby
    let (w, h) = if game { (1640.0, 860.0) } else { (1300.0, 900.0) };
    WINDOW.show("HostToolsUI", 9500, close, |root| {
        let go = |tab| move || change(|s| { (s.tab, s.confirm, s.edit, s.show_blocked, s.page) = (tab, None, None, false, 0); s.status.clear(); });
        let (panel, y);
        if game {
            panel = ui_game::window(root, v2(w, h), &t("title"), close);
            ui_game::tab_strip(panel, -120.0, 66.0);
            let step = (w - 150.0) / TABS.len() as f32;
            for (i, (tab, key)) in TABS.into_iter().enumerate() { ui_game::tab(panel, &t(&format!("tab_{key}")), v2(60.0 + i as f32 * step, -125.0), v2(step - 10.0, 56.0), s.tab == tab, 30.0, go(tab)); }
            y = -206.0;
        } else {
            panel = ui::center_panel(root, v2(w, h));
            window::title(panel, &t("title"), 16.0, 34.0, ui::AMBER);
            ui::close_button(panel, close);
            for (i, (tab, key)) in TABS.into_iter().enumerate() { window::button(panel, &t(&format!("tab_{key}")), ui::TOP_LEFT, v2(INSET + 5.0 + i as f32 * 245.0, -104.0), v2(235.0, 50.0), if s.tab == tab { ui::TEAL_BRIGHT } else { ui::GREY }, go(tab)); }
            y = -176.0;
        }
        let status = std::mem::take(&mut s.status);
        let p = Page { panel, w, h, s };
        match p.s.tab { Tab::Check => p.check(y), Tab::Log => p.log(y), Tab::Plan => p.plan(y), Tab::Players => p.players(y), Tab::Stats if game => p.stats_game(y), Tab::Stats => p.stats(y) }
        ui::label(panel, &status, 17.0, ui::GOOD, [Vector2::ZERO, v2(1.0, 0.0), Vector2::ZERO], v2(INSET + 10.0, 26.0), v2(-2.0 * INSET - 20.0, 50.0), TextAlignmentOptions::Left);
    });
}
impl Page {
    fn hint(&self, text: &str, y: f32) { window::italic(ui::text(self.panel, text, 17.0, ui::MUTED, v2(INSET + 10.0, y), v2(self.w - 2.0 * INSET - 20.0, 60.0))); }
    fn heading(&self, text: &str, color: Color, y: f32, size: f32) { window::bold(ui::text(self.panel, text, size, color, v2(INSET + 10.0, y), v2(self.w - 2.0 * INSET - 20.0, 30.0))); }
    fn row(&self, y: f32, light: bool) -> GameObject { ui::row(self.panel, y, ROW, INSET, if light { ui::FIELD_LIGHT } else { ui::FIELD }) }
    /// The key of the button that wants a second press.
    fn asked(&self, key: &str) -> bool { self.s.confirm.as_ref().is_some_and(|c| c.0 == key) }

    fn check(&self, mut y: f32) {
        let dot = |row, color| { ui::field_in(row, v2(14.0, -(ROW - 22.0) / 2.0), v2(22.0, 22.0), color, 11); };
        let list = tools::start_check();
        if list.is_empty() {
            let row = self.row(y, false);
            dot(row, ui::GREEN);
            window::bold(window::cell(row, &t("check_ready"), 50.0, 1100.0, 19.0, Color::WHITE));
            return;
        }
        for (kind, text) in list.iter().take(12) {
            let row = self.row(y, false);
            dot(row, match kind { Kind::Block => ui::RED, Kind::Warn => ui::YELLOW, Kind::Info => ui::BLUE });
            window::cell(row, text, 50.0, 1140.0, 17.0, Color::WHITE);
            y -= STEP;
        }
        if list.len() > 12 { self.hint(&tf("more", &[&(list.len() - 12)]), y - 4.0); }
        self.hint(&t("check_legend"), 150.0 - self.h);
    }

    fn log(&self, mut y: f32) {
        let rounds = tools::rounds();
        let Some(last) = rounds.first() else { return self.hint(&t("log_none"), y - 6.0) };
        let lines = presets::diff_lines(last, 8);
        self.heading(&tf(if lines.is_empty() { "log_same" } else { "log_changed" }, &[&last.name]), if lines.is_empty() { ui::GOOD } else { Color::WHITE }, y, 19.0);
        y -= 34.0;
        for l in lines { window::one_line(ui::text(self.panel, &l, 16.0, ui::MUTED, v2(INSET + 30.0, y), v2(self.w - 2.0 * INSET - 60.0, 26.0))); y -= 26.0; }
        y -= 18.0;
        for p in rounds.into_iter().take(6) {
            let row = self.row(y, false);
            let d = presets::differences(&p);
            window::bold(window::cell(row, &p.name, 18.0, 420.0, 19.0, Color::WHITE));
            window::cell(row, &if d == 0 { tr("hostfix.presets.matches") } else { trf("hostfix.presets.differ", &[&d]) }, 450.0, 420.0, 15.0, if d == 0 { ui::GOOD } else { ui::MUTED });
            let key = format!("restore:{}", p.path.display());
            let asked = self.asked(&key);
            window::button(row, &if asked { tr("hostfix.presets.sure") } else { t("log_restore") }, RIGHT_MIDDLE, v2(-10.0, 0.0), v2(210.0, ROW - 12.0), if d == 0 { ui::GREY } else if asked { ui::RED } else { ui::GREEN }, move || if sure(&key) {
                let text = match presets::load(&p) { Err(e) => trf("hostfix.presets.load_failed", &[&e]), Ok(r) => tf("log_restored", &[&p.name, &r.changed, &r.packets]) };
                change(|s| s.status = text)
            });
            y -= STEP;
        }
    }

    fn plan(&self, mut y: f32) {
        let (steps, at) = (tools::steps(), tools::plan_at());
        self.heading(&match at { None => t("plan_idle"), Some((i, done)) => tf("plan_where", &[&(i + 1), &steps.len(), &(done + 1), &steps.get(i).map_or(0, |s| s.rounds)]) }, if at.is_some() { ui::GOOD } else { ui::MUTED }, y, 19.0);
        y -= 40.0;
        let mut names: Vec<String> = presets::list().into_iter().map(|p| p.name).collect();
        names.sort_by_key(|n| n.to_lowercase());
        if names.is_empty() { return self.hint(&t("plan_no_presets"), y - 4.0); }
        /// Changes one step, saves the plan and shows it.
        fn edit(i: usize, f: impl FnOnce(&mut Step)) { let mut s = tools::steps(); if let Some(x) = s.get_mut(i) { f(x); } tools::set_steps(s); draw() }
        let names = std::rc::Rc::new(names);
        for (i, s) in steps.iter().enumerate().take(9) {
            let row = self.row(y, at.is_some_and(|a| a.0 == i));
            window::bold(window::cell(row, &tf("plan_step", &[&(i + 1)]), 18.0, 130.0, 19.0, Color::WHITE));
            let known = names.iter().position(|n| n.to_lowercase() == s.preset.to_lowercase());
            let next = names.clone();
            window::button(row, if s.preset.is_empty() { "?" } else { &s.preset }, LEFT_MIDDLE, v2(160.0, 0.0), v2(520.0, ROW - 12.0), if known.is_some() { ui::TEAL } else { ui::RED }, move || edit(i, |s| s.preset = next[known.map_or(0, |k| k + 1) % next.len()].clone()));
            let small = |text: &str, x: f32, color: Color, click: Box<dyn Fn()>| window::button(row, text, RIGHT_MIDDLE, v2(x, 0.0), v2(60.0, ROW - 12.0), color, click);
            small("X", -10.0, ui::RED, Box::new(move || { let mut s = tools::steps(); if i < s.len() { s.remove(i); } tools::stop_plan(); tools::set_steps(s); draw() }));
            small("+", -80.0, ui::BLUE, Box::new(move || edit(i, |s| s.rounds = (s.rounds + 1).min(20))));
            window::bold(ui::label(row, &tf("plan_rounds", &[&s.rounds]), 18.0, Color::WHITE, RIGHT_MIDDLE, v2(-150.0, 0.0), v2(170.0, ROW), TextAlignmentOptions::Center));
            small("-", -330.0, ui::BLUE, Box::new(move || edit(i, |s| s.rounds = (s.rounds - 1).max(1))));
            y -= STEP;
        }
        y -= 10.0;
        if steps.len() < 9 { window::button(self.panel, &t("plan_add"), ui::TOP_LEFT, v2(INSET + 5.0, y), v2(300.0, 52.0), ui::BLUE, move || { let mut s = tools::steps(); s.push(Step { rounds: 3, preset: names[0].clone() }); tools::set_steps(s); draw() }); }
        if !steps.is_empty() { window::button(self.panel, &t(if at.is_some() { "plan_stop" } else { "plan_start" }), ui::TOP_LEFT, v2(INSET + 320.0, y), v2(300.0, 52.0), if at.is_some() { ui::RED } else { ui::GREEN }, || { if tools::plan_at().is_some() { tools::stop_plan() } else { tools::start_plan() } draw() }); }
        self.hint(&t("plan_legend"), 150.0 - self.h);
    }

    fn players(&self, mut y: f32) {
        let s = &self.s;
        if s.edit.is_some() {
            let field = window::input(self.panel, v2(INSET + 5.0, y), v2(self.w - 2.0 * INSET - 10.0, 54.0), 20.0);
            with(|s| s.field = field);
            show_typed();
            y -= 70.0;
        }
        let blocked = tools::blocked();
        let count = blocked.len();
        if s.show_blocked {
            if blocked.is_empty() { self.hint(&t("guard_none"), y - 4.0); }
            for [key, name] in blocked.into_iter().take(10) {
                let row = self.row(y, false);
                window::bold(window::cell(row, if name.is_empty() { &key } else { &name }, 18.0, 700.0, 19.0, Color::WHITE));
                window::button(row, &t("guard_unblock"), RIGHT_MIDDLE, v2(-10.0, 0.0), v2(220.0, ROW - 12.0), ui::BLUE, move || { tools::unblock(&key); draw() });
                y -= STEP;
            }
        } else {
            let others = tools::others();
            if others.is_empty() { self.hint(&tr("hostfix.connections.alone"), y - 4.0); }
            for (client, p) in others.into_iter().take(if s.edit.is_some() { 10 } else { 11 }) {
                let (key, name) = (tools::key_of(p).unwrap_or_default(), tools::name_of(p));
                let note = tools::note(&key);
                let row = self.row(y, s.edit.as_ref().is_some_and(|e| e.0 == key));
                window::bold(window::cell(row, &name, 18.0, 270.0, 19.0, Color::WHITE));
                window::cell(row, &if note.is_empty() { t("note_empty") } else { note }, 300.0, 520.0, 15.0, if tools::note(&key).is_empty() { ui::MUTED } else { Color::WHITE });
                let ask = format!("block:{client}");
                let asked = self.asked(&ask);
                let who = name.clone();
                window::button(row, &if asked { tr("hostfix.presets.sure") } else { t("guard_block") }, RIGHT_MIDDLE, v2(-10.0, 0.0), v2(170.0, ROW - 12.0), ui::RED, move || if sure(&ask) {
                    if p.alive() { tools::block(client, p); }
                    change(|s| s.status = tf("guard_blocked", &[&who]))
                });
                window::button(row, &t("note_button"), RIGHT_MIDDLE, v2(-190.0, 0.0), v2(170.0, ROW - 12.0), ui::BLUE, move || change(|s| { s.typed = tools::note(&key); s.edit = Some((key.clone(), name.clone())); s.confirm = None; }));
                y -= STEP;
            }
        }
        window::button(self.panel, &if s.show_blocked { t("guard_back") } else { tf("guard_list", &[&count]) }, LEFT_BOTTOM, v2(INSET + 5.0, 84.0), v2(360.0, 50.0), ui::GREY, || change(|s| { s.show_blocked = !s.show_blocked; (s.edit, s.confirm) = (None, None); }));
    }

    /// The statistics in the look of the game's settings.
    fn stats_game(&self, mut y: f32) {
        const L: f32 = 60.0;
        const W: f32 = 1520.0;
        const ROWS: usize = 6;
        let (win, s) = (self.panel, &self.s);
        for (i, (p, key)) in PERIODS.into_iter().enumerate() { ui_game::tab(win, &t(key), v2(L + i as f32 * 205.0, y), v2(195.0, 48.0), s.period == p, 26.0, move || change(|s| (s.period, s.page) = (p, 0))); }
        ui_game::tab(win, &t(SORTS[s.sort]), v2(L + W - 360.0, y), v2(360.0, 48.0), false, 26.0, next_sort);
        y -= 66.0;
        let list = stats::within(s.period);
        let Some(line) = overall(&list) else { ui_game::note(win, &t("stats_none"), v2(L, y - 10.0), v2(W, 60.0), 22.0, SMALL_PRINT); return };
        ui_game::note(win, &line, v2(L, y), v2(W, 30.0), 21.0, Color::WHITE);
        y -= 44.0;

        let people = sorted(&list, s.sort);
        let pages = people.len().div_ceil(ROWS).max(1);
        let page = s.page.min(pages - 1);
        ui_game::section(win, &t("stats_col_player"), v2(L, y), W - if pages > 1 { 250.0 } else { 0.0 }, 340.0);
        if pages > 1 {
            ui_game::tab(win, "<", v2(L + W - 230.0, y - 2.0), v2(64.0, 46.0), false, 28.0, move || change(|s| s.page = page.saturating_sub(1)));
            ui_game::value(win, &format!("{}/{pages}", page + 1), v2(L + W - 160.0, y - 2.0), v2(86.0, 46.0), Color::WHITE, 24.0);
            ui_game::tab(win, ">", v2(L + W - 66.0, y - 2.0), v2(64.0, 46.0), false, 28.0, move || change(|s| s.page = (page + 1).min(pages - 1)));
        }
        y -= 54.0;

        const COLUMNS: [(&str, f32); 7] = [("rounds", 150.0), ("early", 210.0), ("first", 150.0), ("deathat", 175.0), ("alive", 160.0), ("wins", 150.0), ("kills", 130.0)];
        let name_w = W - COLUMNS.iter().map(|c| c.1 + 12.0).sum::<f32>();
        let mut x = L + name_w + 12.0;
        let at = COLUMNS.map(|(key, w)| {
            let c = ui_game::text(win, &t(&format!("stats_col_{key}")), ui_game::BARLOW_ITALIC, 18.0, Color::rgb(0.78, 0.78, 0.78), TextAlignmentOptions::Bottom);
            c.set_fontStyle(FontStyles::UpperCase);
            c.set_enableAutoSizing(true);
            c.set_fontSizeMin(11.0);
            c.set_fontSizeMax(18.0);
            ui::place(c.gameObject(), ui::TOP_LEFT, v2(x, y), v2(w, 26.0));
            x += w + 12.0;
            x - w - 12.0
        });
        y -= 32.0;
        for p in people.iter().skip(page * ROWS).take(ROWS) {
            let early = match danger(p) { None => Color::rgb(0.7, 0.7, 0.7), Some(2) => LIGHT_RED, Some(1) => LIGHT_YELLOW, _ => Color::rgb(0.55, 1.0, 0.6) };
            ui_game::label(win, &p.name, v2(L, y), v2(name_w, 46.0), Color::WHITE, TextAlignmentOptions::Right, 24.0);
            let mut v = values(p);
            if p.impostor > 0 { v[0] = format!("{} <size=70%><color=#FF6B6B>({})</color></size>", p.rounds, p.impostor); }
            for (i, v) in v.iter().enumerate() { ui_game::value(win, v, v2(at[i], y), v2(COLUMNS[i].1, 46.0), match i { 1 => early, 2 if p.first > 0 => LIGHT_YELLOW, _ => Color::WHITE }, 24.0); }
            y -= 52.0;
        }
        ui_game::note(win, &maps(&list, "    ·    "), v2(L, 104.0 - self.h), v2(W, 28.0), 19.0, Color::WHITE);
        ui_game::note(win, &t("stats_legend"), v2(L, 72.0 - self.h), v2(W, 50.0), 15.0, SMALL_PRINT);
    }

    fn stats(&self, mut y: f32) {
        const ROWS: usize = 9;
        let (panel, s, wide) = (self.panel, &self.s, self.w - 2.0 * INSET);
        for (i, (p, key)) in PERIODS.into_iter().enumerate() { window::button(panel, &t(key), ui::TOP_LEFT, v2(INSET + 5.0 + i as f32 * 200.0, y), v2(190.0, 44.0), if s.period == p { ui::TEAL } else { ui::GREY }, move || change(|s| (s.period, s.page) = (p, 0))); }
        window::button(panel, &t(SORTS[s.sort]), ui::TOP_RIGHT, v2(-INSET - 5.0, y), v2(330.0, 44.0), ui::BLUE, next_sort);
        y -= 58.0;
        let list = stats::within(s.period);
        let Some(line) = overall(&list) else { return self.hint(&t("stats_none"), y - 6.0) };
        self.heading(&line, Color::WHITE, y, 18.0);
        y -= 40.0;

        const COLUMNS: [(&str, f32, f32); 8] = [("player", 18.0, 260.0), ("rounds", 285.0, 110.0), ("early", 400.0, 190.0), ("first", 595.0, 130.0), ("deathat", 730.0, 150.0), ("alive", 885.0, 130.0), ("wins", 1020.0, 110.0), ("kills", 1135.0, 90.0)];
        let head = ui::row(panel, y, 34.0, INSET, ui::FIELD_LIGHT);
        for (key, x, w) in COLUMNS { window::bold(window::cell(head, &t(&format!("stats_col_{key}")), x, w, 15.0, ui::MUTED)); }
        y -= 40.0;
        let people = sorted(&list, s.sort);
        let pages = people.len().div_ceil(ROWS).max(1);
        let page = s.page.min(pages - 1);
        for p in people.iter().skip(page * ROWS).take(ROWS) {
            let row = ui::row(panel, y, ROW - 4.0, INSET, ui::FIELD);
            let early = match danger(p) { None => ui::MUTED, Some(2) => ui::RED, Some(1) => ui::YELLOW, _ => ui::GOOD };
            window::bold(window::cell(row, &p.name, COLUMNS[0].1, COLUMNS[0].2, 18.0, Color::WHITE));
            for (i, v) in values(p).iter().enumerate() {
                let c = window::cell(row, v, COLUMNS[i + 1].1, COLUMNS[i + 1].2, 17.0, match i { 1 => early, 2 if p.first > 0 => ui::YELLOW, _ => Color::WHITE });
                if i == 1 { window::bold(c); }
            }
            y -= STEP - 4.0;
        }
        ui::text(panel, &maps(&list, "   ·   "), 16.0, ui::MUTED, v2(INSET + 10.0, 160.0 - self.h), v2(wide - 20.0, 30.0));
        if pages > 1 {
            window::button(panel, "<", LEFT_BOTTOM, v2(INSET + 5.0, 84.0), v2(70.0, 50.0), ui::GREY, move || change(|s| s.page = page.saturating_sub(1)));
            window::bold(ui::label(panel, &format!("{}/{pages}", page + 1), 18.0, Color::WHITE, LEFT_BOTTOM, v2(INSET + 85.0, 84.0), v2(90.0, 50.0), TextAlignmentOptions::Center));
            window::button(panel, ">", LEFT_BOTTOM, v2(INSET + 185.0, 84.0), v2(70.0, 50.0), ui::GREY, move || change(|s| s.page = (page + 1).min(pages - 1)));
        }
        window::italic(ui::text(panel, &t("stats_legend"), 15.0, ui::MUTED, v2(INSET + 280.0, 130.0 - self.h), v2(wide - 300.0, 60.0)));
    }
}

// ---------------------------------------------------------------------------------------------- the numbers of the statistics

fn next_sort() { change(|s| (s.sort, s.page) = ((s.sort + 1) % SORTS.len(), 0)) }
fn percent(v: f32) -> String { format!("{} %", (v * 100.0).round_ties_even() as i32) }
/// Minutes and seconds.
fn clock(seconds: Option<f32>) -> String { seconds.filter(|s| *s >= 0.0).map_or("-".into(), |s| format!("{}:{:02}", (s / 60.0) as i32, (s % 60.0) as i32)) }
/// How often he dies early: 0 seldom, 1, 2 often, None before a few rounds.
fn danger(p: &Person) -> Option<i32> { (p.others() >= 3).then(|| if p.early_rate() >= 0.3 { 2 } else { (p.early_rate() >= 0.15) as i32 }) }
fn sorted(list: &[stats::Entry], sort: usize) -> Vec<Person> {
    let mut v = stats::people(list);
    match sort {
        1 => v.sort_by_key(|p| -p.rounds),
        2 => v.sort_by(|a, b| b.win_rate().total_cmp(&a.win_rate()).then(b.rounds.cmp(&a.rounds))),
        3 => v.sort_by_key(|p| -p.kills),
        _ => { let rate = |p: &Person| if p.others() >= 3 { p.early_rate() } else { -1.0 }; v.sort_by(|a, b| rate(b).total_cmp(&rate(a)).then(b.early.cmp(&a.early))) }
    }
    v
}
/// The columns behind the name.
fn values(p: &Person) -> [String; 7] {
    [
        if p.impostor > 0 { format!("{} <color=#FF6B6B>({})</color>", p.rounds, p.impostor) } else { p.rounds.to_string() },
        format!("{}/{}  {}", p.early, p.others(), percent(p.early_rate())), p.first.to_string(), clock(stats::mean(p.death_at)),
        stats::mean(p.share).map_or("-".into(), percent), percent(p.win_rate()), p.kills.to_string(),
    ]
}
/// The line above the table, None without a round.
fn overall(list: &[stats::Entry]) -> Option<String> {
    let o = stats::overall(list);
    let [crew, impostor, neutral] = o.wins.map(percent);
    (o.rounds > 0).then(|| tf("stats_overall", &[&o.rounds, &percent(o.early), &impostor, &crew, &neutral, &clock(Some(o.length))]))
}
fn maps(list: &[stats::Entry], between: &str) -> String { stats::maps(list).iter().take(4).map(|m| tf("stats_map", &[&m.name, &m.rounds, &percent(m.early_rate()), &clock(Some(m.mean_length()))])).collect::<Vec<_>>().join(between) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers() {
        assert_eq!((clock(Some(125.9)), clock(Some(-1.0)), clock(None), percent(0.125)), ("2:05".into(), "-".into(), "-".into(), "12 %".into()));
        let p = |rounds, impostor, early| Person { rounds, impostor, early, ..Default::default() };
        assert_eq!((danger(&p(3, 1, 2)), danger(&p(10, 0, 1)), danger(&p(10, 0, 2)), danger(&p(10, 0, 3))), (None, Some(0), Some(1), Some(2)));
        assert_eq!(values(&p(4, 1, 1)), ["4 <color=#FF6B6B>(1)</color>", "1/3  33 %", "0", "-", "-", "0 %", "0"].map(String::from));
    }
}
