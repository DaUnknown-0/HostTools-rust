//! More for the copy and paste of the settings by The Other Roles: the copy takes the settings of the game as they are now, every copy is
//! also kept as a file in `config/TOR-SettingsExports`, and a third button reads such a file or a text back in. Before that the current
//! settings are saved as well.
use crate::prelude::*;
use crate::window::{self, Key};
use std::path::{Path, PathBuf};
use tor::CustomOption;

const BACKUP: &str = "settings-backup-";
const KEEP: usize = 5;
fn folder() -> PathBuf { host::path(host::Dir::Config).join("TOR-SettingsExports") }
fn t(key: &str) -> String { tr(&format!("hostfix.settingsshare.{key}")) }

// ---------------------------------------------------------------------------------------------- files

static BACKING_UP: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
patch_tor! { COPY = CustomOption::M_copyToClipboard, ();
    prefix {
        let fresh = guard(|| if GameManager::Instance().live().is_some_and(|g| !g.LogicOptions().is_null()) { CustomOption::saveVanillaOptions() });
        if let Err(e) = fresh { warning!("[SettingsShare] current game settings not taken: {e}"); }
        Run
    }
    postfix { if let Err(e) = keep() { error!("[SettingsShare] file export failed: {e}"); } }
}
fn keep() -> std::io::Result<()> {
    let c = GUIUtility::systemCopyBuffer();
    let data = if c.is_null() { String::new() } else { c.to_string() };
    if data.trim().is_empty() { return Ok(()); }
    // When the copy has failed, the clipboard still holds something else, a password maybe.
    if !is_settings(&data) { warning!("[SettingsShare] clipboard holds no TOR settings after the copy - nothing saved."); return Ok(()); }
    let dir = folder();
    std::fs::create_dir_all(&dir)?;
    let now = kit::Clock::now();
    let stamp = format!("{}-{}.txt", now.date().replace('-', ""), now.time()[..8].replace(':', ""));
    if BACKING_UP.get() {
        std::fs::write(dir.join(format!("{BACKUP}{stamp}")), data)?;
        for old in files().into_iter().filter(|f| f.starts_with(BACKUP)).skip(KEEP) { let _ = std::fs::remove_file(dir.join(old)); }
        return Ok(());
    }
    // The same settings again: no second file, it would push others out of the list.
    if !files().iter().find(|f| f.starts_with("settings-") && !f.starts_with(BACKUP)).is_some_and(|f| std::fs::read_to_string(dir.join(f)).is_ok_and(|old| old == data)) {
        let file = format!("settings-{stamp}");
        std::fs::write(dir.join(&file), data)?;
        info!("[SettingsShare] settings exported to {file}.");
    }
    say(&t("export_ok_chat"));
    Ok(())
}
/// "<version>!<options>!<settings of the game>"
fn is_settings(data: &str) -> bool {
    let p: Vec<&str> = data.trim().split('!').collect();
    let version = |v: &str| { let n: Vec<&str> = v.split('.').collect(); (2..=4).contains(&n.len()) && n.iter().all(|n| n.trim().parse::<i32>().is_ok_and(|n| n >= 0)) };
    p.len() == 3 && version(p[0]) && !p[1].is_empty()
}
/// The names of all exports, the newest first.
fn files() -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|f| { let n = f.file_name().into_string().ok()?; n.to_lowercase().ends_with(".txt").then_some((f.metadata().ok()?.modified().ok()?, n)) }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|f| f.1).collect()
}
/// Five rows, one of them for the newest backup.
fn listed(all: Vec<String>) -> Vec<String> {
    let backup = all.iter().position(|f| f.starts_with(BACKUP));
    let mut left = if backup.is_some() { 4 } else { 5 };
    all.into_iter().enumerate().filter(|(i, f)| if f.starts_with(BACKUP) { Some(*i) == backup } else { left -= 1; left >= 0 }).map(|f| f.1).collect()
}
/// "settings-20260704-000904.txt" as "04.07.2026  00:09:04"
fn shown_name(file: &str) -> String {
    let name = Path::new(file).file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
    if let Some(d) = name.strip_prefix(BACKUP).and_then(date) { return trf("hostfix.settingsshare.backup_name", &[&d]); }
    name.strip_prefix("settings-").and_then(date).unwrap_or(file.into())
}
fn date(s: &str) -> Option<String> {
    let (d, t) = s.split_once('-')?;
    if d.len() != 8 || t.len() != 6 || !s.bytes().all(|b| b.is_ascii_digit() || b == b'-') { return None; }
    Some(format!("{}.{}.{}  {}:{}:{}", &d[6..], &d[4..6], &d[..4], &t[..2], &t[2..4], &t[4..]))
}
/// Reads settings in with the paste of The Other Roles, after a copy of the current ones. 3: everything, 0: nothing. The clipboard of the user stays.
fn import(data: &str) -> Result<i32, String> {
    let clip = GUIUtility::systemCopyBuffer();
    BACKING_UP.set(true);
    if let Err(e) = guard(CustomOption::copyToClipboard) { warning!("[SettingsShare] backup failed: {e}"); }
    BACKING_UP.set(false);
    say(&t("backup_chat"));
    GUIUtility::set_systemCopyBuffer(data);
    let r = guard(CustomOption::pasteFromClipboard);
    GUIUtility::set_systemCopyBuffer(clip);
    r
}
fn color(result: &Result<i32, String>) -> Color { match result { Ok(3) => Color::GREEN, Ok(0) | Err(_) => Color::RED, _ => YELLOW } }

// ---------------------------------------------------------------------------------------------- the button in the settings

const YELLOW: Color = Color::rgb(1.0, 0.92, 0.016);
const PANEL: Color = Color::new(0.05, 0.065, 0.11, 0.98);
const SOFT_RED: Color = Color::rgb(1.0, 0.5, 0.5);
/// `list` and `paste`: the two panels, objects of the menu that go with it. `shown` and `status`: the texts of the second one.
struct State { list: Held<GameObject>, paste: Held<GameObject>, typed: RefCell<String>, shown: Held<TextMeshPro>, status: Held<TextMeshPro>, camera: Held<Camera> }
static S: MainCell<State> = MainCell::new(State { list: Held::new(GameObject::NULL), paste: Held::new(GameObject::NULL), typed: RefCell::new(String::new()), shown: Held::new(TextMeshPro::NULL), status: Held::new(TextMeshPro::NULL), camera: Held::new(Camera::NULL) });

fn holder() -> Option<GameObject> { GameObject::Find("copyPasteButtonParent").live() }
fn template() -> Option<GameObject> { Some(GameObject::Find("PlayerOptionsMenu(Clone)").live()?.transform().Find("CloseButton").live()?.gameObject()) }
// After The Other Roles, which makes its two buttons here
patch! { MENU = GameSettingMenu::M_Start, (this: GameSettingMenu); postfix @LOW { if let Err(e) = guard(button) { error!("[SettingsShare] import button failed: {e}"); } } }
fn button() {
    close();
    let (Some(holder), Some(template)) = (holder(), template()) else { return }; // not in hide and seek
    let b = instantiate(template, holder.transform());
    b.set_name("UTSImportFileButton");
    b.transform().set_localPosition(v3(0.9, 0.02, -2.0));
    let look = b.get_in_children::<SpriteRenderer>(false);
    if !b.get::<PassiveButton>().alive() || !look.alive() { return; }
    const CYAN: Color = Color::rgb(0.45, 0.85, 1.0);
    look.set_sprite(tor::Helpers::loadSpriteFromResources("TheOtherRoles.Resources.Paste.png", 100.0, true));
    look.set_color(CYAN);
    if let Some(over) = (b.transform().childCount() > 1).then(|| b.transform().GetChild(1).get::<SpriteRenderer>()).and_then(|r| r.live()) {
        over.set_sprite(tor::Helpers::loadSpriteFromResources("TheOtherRoles.Resources.PasteActive.png", 100.0, true));
        over.transform().set_localPosition(Vector3::ZERO);
        over.set_color(CYAN);
    }
    on_click(b, || if S.list.get().alive() || S.paste.get().alive() { close() } else { open(draw_list) });
}
fn on_click(b: GameObject, click: impl Fn() + 'static) {
    let p = b.get::<PassiveButton>();
    p.OnClick().RemoveAllListeners();
    p.set_OnClick(Button_ButtonClickedEvent::new());
    UnityEvent(p.OnClick().0).AddListener(unity_action(click));
}
fn close() {
    for p in [&S.list, &S.paste] { if p.get().alive() { UObject::Destroy(p.get()); } p.set(GameObject::NULL); }
    S.typed.borrow_mut().clear();
}
fn open(draw: fn(GameObject, GameObject)) {
    close();
    let (Some(holder), Some(template)) = (holder(), template()) else { return };
    if let Err(e) = guard(|| draw(holder, template)) { error!("[SettingsShare] panel failed: {e}"); close(); }
    TICK.wake();
}

// ---------------------------------------------------------------------------------------------- panels in the world of the menu

const LIST_W: f32 = 4.9;
const PASTE_W: f32 = 5.6;
fn panel(holder: GameObject, name: &str, size: Vector2, line: Color) -> GameObject {
    let p = GameObject::named(name);
    p.set_layer(holder.layer());
    p.transform().SetParent_Transform_Boolean(holder.transform(), false);
    p.transform().set_localPosition(v3(0.0, 0.0, -10.0));
    plate(p, Vector3::ZERO, size, PANEL);
    plate(p, v3(0.0, size.y / 2.0 - 0.02, -0.01), v2(size.x, 0.04), line);
    p
}
fn plate(parent: GameObject, at: Vector3, size: Vector2, color: Color) {
    static WHITE: MainCell<Held<Sprite>> = MainCell::new(Held::new(Sprite::NULL));
    if !WHITE.get().alive() {
        let t = Texture2D::new_Int32_Int32_TextureFormat_Boolean(1, 1, TextureFormat::ARGB32, false);
        t.SetPixel(0, 0, Color::WHITE);
        t.Apply();
        t.set_hideFlags(HideFlags::HideAndDontSave);
        let s = Sprite::Create_Texture2D_Rect_Vector2_Single(t, Rect::new(0.0, 0.0, 1.0, 1.0), v2(0.5, 0.5), 1.0);
        s.set_hideFlags(HideFlags::HideAndDontSave);
        WHITE.set(s);
    }
    let go = GameObject::named("UTSRect");
    go.set_layer(parent.layer());
    let tr = go.transform();
    tr.SetParent_Transform_Boolean(parent.transform(), false);
    tr.set_localPosition(at);
    tr.set_localScale(v3(size.x, size.y, 1.0));
    let r = go.add::<SpriteRenderer>();
    r.set_sprite(WHITE.get());
    r.set_color(color);
    r.set_sortingOrder(600);
}
/// A copy of the text on the kill button. That text lies inside a box, this one starts at `x`, `y`, or is centred there.
fn text(parent: GameObject, s: &str, size: f32, color: Color, center: bool, x: f32, y: f32) -> TextMeshPro {
    let t = instantiate(now::hud().unwrap().KillButton().cooldownTimerText(), parent.transform());
    t.gameObject().SetActive(true);
    t.gameObject().set_layer(parent.layer());
    t.transform().set_localScale(Vector3::ONE);
    let r = t.rectTransform();
    r.set_pivot(v2(0.5, 0.5));
    r.set_sizeDelta(Vector2::ZERO);
    t.set_margin(Vector4::ZERO);
    t.set_overflowMode(TextOverflowModes::Overflow);
    t.set_text(s);
    t.set_enableAutoSizing(false);
    t.set_fontSize(size);
    t.set_enableWordWrapping(false);
    t.set_alignment(if center { TextAlignmentOptions::Center } else { TextAlignmentOptions::Left });
    t.set_color(color);
    if let Some(m) = t.get::<MeshRenderer>().live() { m.set_sortingOrder(601); }
    t.transform().set_localPosition(v3(x, y, -0.1));
    t
}
/// A place to click, an invisible copy of the close button of the menu.
fn area(template: GameObject, parent: GameObject, at: Vector3, size: Vector2, click: impl Fn() + 'static) {
    let b = instantiate(template, parent.transform());
    b.set_name("UTSPickerRow");
    b.set_layer(parent.layer());
    b.transform().set_localPosition(at);
    for r in b.all_in_children::<SpriteRenderer>(true).iter() { r.set_enabled(false); }
    if let Some(c) = b.get::<BoxCollider2D>().live() { c.set_size(size); c.set_offset(Vector2::ZERO); }
    on_click(b, click);
}
fn head(p: GameObject, template: GameObject, title: &str, w: f32, h: f32) {
    let (x, y) = (w / 2.0 - 0.25, h / 2.0 - 0.32);
    text(p, &t(title), 1.5, Color::WHITE, false, -w / 2.0 + 0.2, y);
    text(p, &t("close_glyph"), 1.6, SOFT_RED, true, x, y);
    area(template, p, v3(x, y, -0.1), v2(0.5, 0.5), close);
}
fn draw_list(holder: GameObject, template: GameObject) {
    const ROW: f32 = 0.42;
    const X: f32 = -LIST_W / 2.0 + 0.25;
    let files = listed(files());
    let h = 1.35 + if files.is_empty() { 1.2 } else { files.len() as f32 * ROW } + ROW;
    let p = panel(holder, "UTSImportPicker", v2(LIST_W, h), Color::new(0.45, 0.85, 1.0, 0.6));
    S.list.set(p);
    fit(p, LIST_W);
    head(p, template, "picker_title", LIST_W, h);
    let mut y = h / 2.0 - 0.85;
    let click = |y: f32, f: Box<dyn Fn()>| area(template, p, v3(0.0, y, -0.2), v2(LIST_W - 0.2, ROW * 0.95), f);
    text(p, &t("paste_row_label"), 1.25, Color::rgb(1.0, 0.9, 0.6), false, X, y);
    click(y, Box::new(|| open(draw_paste)));
    y -= ROW;
    if files.is_empty() { text(p, &t("no_files_text"), 1.15, Color::new(1.0, 1.0, 1.0, 0.7), false, X, y); }
    for f in files {
        let label = text(p, &trf("hostfix.settingsshare.file_row_label", &[&shown_name(&f)]), 1.25, Color::WHITE, false, X, y);
        click(y, Box::new(move || {
            let r = std::fs::read_to_string(folder().join(&f)).map_err(|e| e.to_string()).and_then(|d| import(&d));
            if label.alive() { label.set_color(color(&r)); }
            match r {
                Err(e) => error!("[SettingsShare] import failed: {e}"),
                Ok(n) => { say(&trf(if n == 3 { "hostfix.settingsshare.file_import_ok_chat" } else { "hostfix.settingsshare.file_import_partial_chat" }, &[&shown_name(&f)])); info!("[SettingsShare] imported {f}, result {n}."); }
            }
        }));
        y -= ROW;
    }
}
fn draw_paste(holder: GameObject, template: GameObject) {
    const H: f32 = 2.5;
    let p = panel(holder, "UTSPasteDialog", v2(PASTE_W, H), Color::new(1.0, 0.84, 0.4, 0.7));
    S.paste.set(p);
    fit(p, PASTE_W);
    head(p, template, "dialog_title", PASTE_W, H);
    let left = -PASTE_W / 2.0 + 0.2;
    text(p, &t("dialog_hint"), 1.05, Color::new(1.0, 1.0, 1.0, 0.75), false, left, H / 2.0 - 0.75);
    plate(p, v3(0.0, 0.0, -0.02), v2(PASTE_W - 0.4, 0.55), Color::rgb(0.12, 0.14, 0.22));
    S.shown.set(text(p, &t("paste_empty_placeholder"), 1.15, Color::WHITE, false, left + 0.15, 0.0));
    S.status.set(text(p, "", 1.1, Color::WHITE, false, left, -0.65));
    let y = -H / 2.0 + 0.35;
    text(p, &t("import_button"), 1.4, Color::rgb(0.5, 1.0, 0.6), true, 0.0, y);
    area(template, p, v3(0.0, y, -0.1), v2(2.2, 0.45), import_typed);
}
/// The long text on one line, without its middle.
fn shorten(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let shown = if c.len() <= 42 { s.into() } else { format!("{}<color=#777777>...</color>{}", c[..28].iter().collect::<String>(), c[c.len() - 8..].iter().collect::<String>()) };
    format!("{shown}  <color=#777777>({})</color>", c.len())
}
fn show_typed() { let s = S.typed.borrow().clone(); if S.shown.get().alive() { S.shown.get().set_text(if s.is_empty() { t("paste_empty_placeholder") } else { shorten(&s) }.as_str()); } }
fn import_typed() {
    let data = S.typed.borrow().trim().to_string();
    let status = |key: &str, color| if S.status.get().alive() { S.status.get().set_text(t(key).as_str()); S.status.get().set_color(color); };
    if data.is_empty() { return status("paste_status_empty", YELLOW); }
    let r = import(&data);
    status(match r { Ok(3) => "paste_status_ok", Ok(0) => "paste_status_fail_format", Ok(_) => "paste_status_partial", Err(_) => "paste_status_error" }, color(&r));
    match r { Ok(n) => info!("[SettingsShare] string import result {n}."), Err(e) => error!("[SettingsShare] string import failed: {e}") }
}
every_frame! { TICK @16; {
    let (list, paste) = (S.list.get(), S.paste.get());
    if !list.alive() && !paste.alive() { return; }
    stay();
    if list.alive() { fit(list, LIST_W); }
    if !paste.alive() { return; }
    fit(paste, PASTE_W);
    // The text is one piece: another paste takes its place.
    if let Some(p) = window::pasted() { if !p.is_empty() { *S.typed.borrow_mut() = p; } return show_typed(); }
    let key = window::typing(&mut S.typed.borrow_mut(), usize::MAX);
    match key { Key::Escape => close(), Key::Enter => import_typed(), Key::Typed => show_typed(), Key::None => {} }
} }
/// The camera that draws this layer: not the main one, which has another view.
fn camera(layer: i32) -> Option<Camera> {
    let sees = |c: Camera| c.alive() && c.cullingMask() & (1 << layer) != 0;
    let old = S.camera.get();
    if sees(old) && old.isActiveAndEnabled() { return Some(old); }
    let (all, main) = (Camera::allCameras(), Camera::main());
    let c = all.iter().find(|c| sees(*c) && c.gameObject().name().is("UI Camera")).or_else(|| all.iter().find(|c| sees(*c) && !c.same(main))).or(main.live())?;
    S.camera.set(c);
    Some(c)
}
/// Into the middle of the screen, as large as on one that is six units high, but never wider than it.
fn fit(p: GameObject, width: f32) {
    let Some(c) = camera(p.layer()) else { return };
    let a = c.ScreenToWorldPoint(v3(0.0, 0.0, 10.0));
    let b = c.ScreenToWorldPoint(v3(Screen::width() as f32, Screen::height() as f32, 10.0));
    let (w, h) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    if w < 0.01 || h < 0.01 { return; }
    let tr = p.transform();
    let outer = tr.parent().live().map_or(1.0, |t| t.lossyScale().x);
    let s = (h / 6.0).min(w * 0.98 / width) / if outer < 0.0001 { 1.0 } else { outer };
    tr.set_localScale(v3(s, s, s));
    tr.set_position(v3((a.x + b.x) / 2.0, (a.y + b.y) / 2.0, tr.position().z));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exports() {
        assert!(is_settings(" 4.8.0!abc!def\n") && is_settings("4.8!a!"));
        for bad in ["", "4!a!b", "4.8.0!!b", "x.y!a!b", "4.8.0!a", "4.8.0!a!b!c", "1.2.3.4.5!a!b"] { assert!(!is_settings(bad), "{bad}"); }
        assert_eq!((date("20260704-000904").as_deref(), date("2026070-000904"), date("20260704-00090x"), date("20260704")), (Some("04.07.2026  00:09:04"), None, None, None));
        let all = |b: &[usize], n: usize| (0..n).map(|i| if b.contains(&i) { format!("{BACKUP}{i}") } else { format!("settings-{i}") }).collect::<Vec<_>>();
        assert_eq!(listed(all(&[], 9)), all(&[], 5));
        assert_eq!(listed(all(&[1, 2], 9)), ["settings-0", "settings-backup-1", "settings-3", "settings-4", "settings-5"]);
        assert_eq!(listed(all(&[7], 9)), ["settings-0", "settings-1", "settings-2", "settings-3", "settings-backup-7"]);
    }
    #[test]
    fn long_text() {
        assert_eq!(shorten("abc"), "abc  <color=#777777>(3)</color>");
        assert_eq!(shorten(&"a".repeat(50)), format!("{}<color=#777777>...</color>{}  <color=#777777>(50)</color>", "a".repeat(28), "a".repeat(8)));
    }
}
