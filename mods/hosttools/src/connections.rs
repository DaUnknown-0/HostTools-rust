//! The host's window for the traffic light of the connections. TOR - Forgotten Fixes measures: every player has to answer the host, and only
//! that mod is installed for everybody. Without it there is nothing to show.
use crate::prelude::*;
use crate::uts::{connections, Connection, Level};
use crate::window::{self, Window};

static WINDOW: Window = Window::new();
/// Red at the last look, and when a player was announced last.
struct Red { now: Vec<String>, said: Vec<(String, f32)>, next: f32, refresh: f32 }
static RED: MainCell<RefCell<Red>> = MainCell::new(RefCell::new(Red { now: Vec::new(), said: Vec::new(), next: 0.0, refresh: 0.0 }));

pub fn possible() -> bool { uts::has_connections() && crate::tools::in_lobby() }
pub fn label() -> String {
    let s = tr("hostfix.connections.button");
    let rows = connections();
    let count = |l| rows.iter().filter(|r| r.level == l).count();
    let (red, yellow) = (count(Level::Red), count(Level::Yellow));
    if red + yellow > 0 { s + " " + &trf("hostfix.connections.button_counts", &[&red, &yellow]) } else { s }
}
every_frame! { TICK @8; {
    let t = engine::real_time();
    if t >= RED.borrow().next { RED.borrow_mut().next = t + 5.0; if let Err(e) = guard(|| watch(t)) { warning!("[Connections] watch failed: {e}"); } }
    if !WINDOW.open() { return; }
    stay();
    if Input::GetKeyDown(KeyCode::Escape) || !possible() { return close(); }
    if t >= RED.borrow().refresh { draw(); }
} }
/// Warns the host before somebody drops: one line per player who has turned red, at most every three minutes.
fn watch(t: f32) {
    if !uts::has_connections() || !hosting() || now::client().is_none_or(|c| c.allClients().len() < 2) { RED.borrow_mut().now.clear(); return; }
    let red: Vec<Connection> = connections().into_iter().filter(|r| r.level == Level::Red).collect();
    for r in &red {
        {
            let mut s = RED.borrow_mut();
            if s.now.contains(&r.name) || s.said.iter().any(|x| x.0 == r.name && t - x.1 < 180.0) { continue; }
            s.said.retain(|x| x.0 != r.name);
            s.said.push((r.name.clone(), t));
        }
        let text = detail(r);
        if let Some(n) = now::hud().and_then(|h| h.Notifier().live()) { n.AddDisconnectMessage(trf("hostfix.connections.warn_red", &[&r.name.replace(['<', '>'], ""), &text]).as_str()); }
        info!("[Connections] {} turned red: {text}", r.name);
    }
    RED.borrow_mut().now = red.into_iter().map(|r| r.name).collect();
}
fn detail(r: &Connection) -> String {
    let mut parts = vec![if r.median >= 0 { trf("hostfix.connections.times", &[&r.median, &r.worst]) } else { tr(if r.asked > 0 { "hostfix.connections.no_answer" } else { "hostfix.connections.measuring" }) }];
    if r.lost > 0 && r.median >= 0 { parts.push(trf("hostfix.connections.lost", &[&r.lost, &r.asked])); }
    if r.drops > 0 { parts.push(trf("hostfix.connections.drops", &[&r.drops])); }
    parts.join("  ·  ")
}
pub fn toggle() { if WINDOW.open() { close() } else { draw(); TICK.wake(); } }
fn close() { WINDOW.close() }
patch! { BEGIN = GameStartManager::M_BeginGame, (this: GameStartManager); postfix { close(); } }
fn draw() {
    const W: f32 = 980.0;
    const INSET: f32 = 30.0;
    const ROW: f32 = 40.0;
    const STEP: f32 = 44.0;
    RED.borrow_mut().refresh = engine::real_time() + 2.0;
    let rows = connections();
    let shown = rows.len().min(16);
    let more = rows.len() - shown;
    WINDOW.show("UTSConnectionLightUI", 9500, close, |root| {
        let panel = ui::center_panel(root, v2(W, 240.0 + shown.max(1) as f32 * STEP + if more > 0 { 40.0 } else { 0.0 }));
        let y = window::title(panel, &tr("hostfix.connections.title"), 16.0, 34.0, ui::BLUE);
        ui::subtitle(panel, &tr("hostfix.connections.subtitle"), y - 6.0);
        ui::close_button(panel, close);
        let small = |text: &str, size: f32, y: f32, h: f32| window::italic(ui::text(panel, text, size, ui::MUTED, v2(INSET + 10.0, y), v2(W - 2.0 * INSET - 20.0, h)));
        let mut y = -150.0;
        if rows.is_empty() { small(&tr("hostfix.connections.alone"), 18.0, y - 6.0, 60.0); }
        for r in &rows[..shown] {
            let row = ui::row(panel, y, ROW, INSET, ui::FIELD);
            let color = match r.level { Level::Red => ui::RED, Level::Yellow => ui::YELLOW, Level::Green => ui::GREEN, Level::Grey => ui::GREY };
            ui::field_in(row, v2(14.0, -(ROW - 22.0) / 2.0), v2(22.0, 22.0), color, 11);
            window::bold(window::cell(row, &r.name, 50.0, 260.0, 19.0, Color::WHITE));
            ui::label(row, &detail(r), 15.0, if r.level == Level::Green { ui::MUTED } else { Color::WHITE }, [Vector2::ZERO, Vector2::ONE, v2(0.0, 0.5)], v2(320.0, 0.0), v2(-340.0, 0.0), TextAlignmentOptions::Left);
            y -= STEP;
        }
        if more > 0 { small(&trf("hostfix.connections.more", &[&more]), 15.0, y - 4.0, 30.0); }
    });
}
