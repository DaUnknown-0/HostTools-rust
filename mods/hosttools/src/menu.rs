//! Our entries in the lobby menu of TOR - Forgotten Fixes. Without that mod: a tile of our own in the lower left corner of the lobby, which
//! opens the same list.
use crate::prelude::*;
use crate::window::{self, Window};
use crate::{connections, panel, presets_ui, tools};
use il2::host::Managed;

struct Entry { id: &'static str, order: i32, color: Color, visible: fn() -> bool, label: fn() -> String, click: fn() }
static ENTRIES: [Entry; 6] = [
    Entry { id: "hosttools.panel", order: 5, color: ui::AMBER, visible: tools::in_lobby, label: panel::label, click: panel::toggle },
    Entry { id: "hosttools.rescue", order: 6, color: ui::GREEN, visible: || tools::rescue_offer().is_some() && tools::in_lobby(), label: || trf("hostfix.tools.rescue_button", &[&tools::rescue_offer().unwrap_or(0)]), click: tools::load_rescue },
    Entry { id: "hosttools.plan", order: 7, color: ui::GREEN, visible: || tools::plan_offer().is_some() && tools::in_lobby(), label: || trf("hostfix.tools.plan_button", &[&tools::plan_offer().unwrap_or_default()]), click: tools::load_plan },
    Entry { id: "hostfix.presets.offer", order: 14, color: ui::GREEN, visible: || presets_ui::offered() && presets_ui::possible(), label: presets_ui::offer_label, click: presets_ui::load_offered },
    Entry { id: "uts.presets", order: 15, color: ui::TEAL, visible: presets_ui::possible, label: || tr("hostfix.presets.button"), click: presets_ui::toggle },
    Entry { id: "uts.connections", order: 45, color: ui::BLUE, visible: connections::possible, label: connections::label, click: connections::toggle },
];
impl Entry {
    fn shown(&self) -> bool { guard(self.visible).unwrap_or(false) }
    fn text(&self) -> String { guard(self.label).unwrap_or_else(|_| self.id.into()) }
    fn run(&self) { if let Err(e) = guard(self.click) { warning!("[HostMenu] {}: {e}", self.id); } }
}
/// `next`: when to look for the other menu again. `since`: how long this lobby is there.
struct State { handed: Cell<bool>, next: Cell<f32>, since: Cell<Option<f32>>, tile: Held<GameObject> }
static S: MainCell<State> = MainCell::new(State { handed: Cell::new(false), next: Cell::new(0.0), since: Cell::new(None), tile: Held::new(GameObject::NULL) });
static LIST: Window = Window::new();

/// Its menu may come after us.
fn hand_over() {
    let add = host::data("UTS.LobbyMenu.Add");
    if add.is_null() { return; }
    for e in &ENTRIES {
        let visible = net_fn!("System.Func{bool}", | | -> bool { e.shown() });
        let label = net_fn!("System.Func{string}", | | -> Str { Str::new(&e.text()) });
        let click = net_fn!("System.Action", | | { e.run() });
        let done = guard(|| thunk!("call|System.Action{string,int,System.Func{bool},System.Func{string},System.Action,UnityEngine.Color}|Invoke" => (), &add => &Managed, Str::new(e.id) => Str, e.order => i32, &visible => &Managed, &label => &Managed, &click => &Managed, e.color => Color));
        if let Err(x) = done { warning!("[HostShared] lobby menu entry {}: {x}", e.id); }
    }
    S.handed.set(true);
}
every_frame! { TICK @8; {
    let t = engine::real_time();
    if !S.handed.get() && t >= S.next.get() { S.next.set(t + 1.0); hand_over(); }
    if S.handed.get() { if S.tile.get().alive() { hide(); } return; }
    if !now::am_host() || now::lobby_screen().is_none() { S.since.set(None); hide(); return; }
    let since = S.since.get().unwrap_or(t);
    S.since.set(Some(since));
    if t - since <= 3.0 || !ENTRIES.iter().any(Entry::shown) { hide(); return; }
    let mut tile = S.tile.get();
    if !tile.alive() {
        tile = ui::canvas("HostToolsMenuTile", 9000, false);
        ui::tile(tile, 76.0, ui::glyph_menu(), Color::WHITE, toggle).get::<RectTransform>().set_anchoredPosition(v2(20.0, 20.0));
        S.tile.set(tile);
    }
    if !engine::active_self(tile) { tile.SetActive(true); }
    if LIST.open() { stay(); if Input::GetKeyDown(KeyCode::Escape) { close(); } }
} }
fn hide() { let t = S.tile.get(); if t.alive() && engine::active_self(t) { t.SetActive(false); } close(); }
fn close() { LIST.close() }
fn toggle() {
    if LIST.open() { return close(); }
    let shown: Vec<&'static Entry> = ENTRIES.iter().filter(|e| e.shown()).collect();
    if shown.is_empty() { return; }
    const W: f32 = 460.0;
    const H: f32 = 54.0;
    const STEP: f32 = H + 10.0;
    LIST.show("HostToolsMenu", 9400, close, |root| {
        let panel = ui::panel(root, v2(W, 120.0 + shown.len() as f32 * STEP), Vector2::ZERO, Vector2::ZERO, v2(20.0, 110.0));
        let mut y = window::title(panel, &tr("hostfix.tools.title"), 12.0, 28.0, ui::TEAL) - 8.0;
        for e in shown { window::button(panel, &e.text(), ui::TOP_LEFT, v2(24.0, y), v2(W - 48.0, H), e.color, || { close(); e.run() }); y -= STEP; }
    });
    TICK.wake();
}
patch! { BEGIN = GameStartManager::M_BeginGame, (this: GameStartManager); postfix { close(); } }
