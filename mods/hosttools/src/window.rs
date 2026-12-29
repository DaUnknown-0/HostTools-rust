//! What the windows of this mod have in common. Each is drawn anew for every change, like a page.
use crate::prelude::*;

pub const LEFT_BOTTOM: Anchor = [Vector2::ZERO; 3];
pub const LEFT_MIDDLE: Anchor = [v2(0.0, 0.5); 3];
pub const RIGHT_MIDDLE: Anchor = [v2(1.0, 0.5); 3];
/// The whole height at the left edge, as wide as asked for.
pub const LEFT: Anchor = [Vector2::ZERO, v2(0.0, 1.0), v2(0.0, 0.5)];

pub struct Window(MainCell<Held<GameObject>>);
impl Window {
    pub const fn new() -> Self { Self(MainCell::new(Held::new(GameObject::NULL))) }
    pub fn open(&self) -> bool { self.0.get().alive() }
    /// `build` fills a new canvas. Without a window after an error.
    pub fn show(&self, name: &str, order: i32, close: fn(), build: impl FnOnce(GameObject)) {
        self.close();
        let root = ui::canvas(name, order, true);
        self.0.set(root);
        panels::track(root);
        ui::backdrop(root, close);
        if let Err(e) = guard(|| build(root)) { error!("[{name}] window failed: {e}"); self.close(); }
    }
    pub fn close(&self) { let r = self.0.get(); if !r.alive() { return; } UObject::Destroy(r); self.0.set(GameObject::NULL); panels::closed(); }
}
/// The heading of a window, without the mark of `ui::title`. Returns the y below it.
pub fn title(panel: GameObject, text: &str, top: f32, size: f32, color: Color) -> f32 {
    let h = size * 1.2 + 14.0;
    if ui_game::ready() {
        const X: f32 = ui::FRAME_W + 30.0;
        let t = ui::label(panel, text, size * 1.45, ui::TITLE, [v2(0.0, 1.0), v2(1.0, 1.0), v2(0.0, 1.0)], v2(X, -ui::FRAME_W - top + 4.0), v2(-X - 120.0, h), TextAlignmentOptions::Left);
        t.set_fontStyle(FontStyles::UpperCase);
        ui::heading(t);
        ui::fit(t, 14.0, size * 1.45);
        let line = ui_game::sprite("IMAGE-TitleDivider");
        let d = if line.alive() { ui::image(panel, "TitleDivider", line, Color::WHITE) } else { ui::image(panel, "TitleDivider", ui::solid(), ui::RULE) };
        ui::place(d.gameObject(), ui::TOP, v2(0.0, -ui::FRAME_W - top - h), v2(-2.0 * (ui::FRAME_W + 26.0), 3.0));
        return -ui::FRAME_W - top - h - 8.0;
    }
    let w = (text.chars().count() as f32 * size * 0.62 + 90.0).clamp(260.0, 760.0);
    let tab = ui::image(panel, "TitleTab", ui::slant(), color);
    tab.set_type(Image_Type::Sliced);
    ui::place(tab.gameObject(), ui::TOP_LEFT, v2(ui::FRAME_W + 18.0, -ui::FRAME_W - top + 6.0), v2(w, h));
    let t = ui::label(tab.gameObject(), text, size * 1.15, ui::TITLE, ui::FILL, Vector2::ZERO, v2(-60.0, 0.0), TextAlignmentOptions::Left);
    t.set_fontStyle(FontStyles::UpperCase);
    t.rectTransform().set_offsetMin(v2(22.0, 0.0));
    ui::heading(t);
    -ui::FRAME_W - top - h - 4.0
}
pub fn bold(t: TextMeshProUGUI) -> TextMeshProUGUI { t.set_fontStyle(FontStyles::Bold); t }
pub fn italic(t: TextMeshProUGUI) -> TextMeshProUGUI { t.set_fontStyle(FontStyles::Italic); t }
/// One line that ends in dots when it is too long.
pub fn one_line(t: TextMeshProUGUI) -> TextMeshProUGUI { t.set_enableWordWrapping(false); t.set_overflowMode(TextOverflowModes::Ellipsis); t }
/// One line in a row, `x` from its left edge.
pub fn cell(row: GameObject, text: &str, x: f32, width: f32, size: f32, color: Color) -> TextMeshProUGUI { one_line(ui::label(row, text, size, color, LEFT, v2(x, 0.0), v2(width, 0.0), TextAlignmentOptions::Left)) }
pub fn button(parent: GameObject, text: &str, a: Anchor, pos: Vector2, size: Vector2, color: Color, click: impl Fn() + 'static) { ui::button_at(parent, text, a, pos, size, color, 0.0, click); }

/// A field to type into: a box with the text.
pub fn input(parent: GameObject, pos: Vector2, size: Vector2, font: f32) -> TextMeshProUGUI {
    let field = ui::field_in(parent, pos, size, ui::FIELD_LIGHT, ui::RADIUS_BOX);
    one_line(bold(ui::label(field, "", font, Color::WHITE, ui::FILL, v2(8.0, 0.0), v2(-40.0, 0.0), TextAlignmentOptions::Left)))
}
/// What is typed so far with a blinking caret, or `empty`.
pub fn show_input(t: TextMeshProUGUI, typed: &str, empty: &str) {
    if !t.alive() { return; }
    let shown = if typed.is_empty() { format!("<color=#8C99A8>{empty}</color>") } else { escape(typed) };
    ui::set_text(t, &(shown + if engine::real_time().rem_euclid(1.0) < 0.55 { "<color=#5FE0D2>|</color>" } else { " " }));
}
/// Typed by a player: no tags.
pub fn escape(s: &str) -> String { s.replace('<', "<noparse><</noparse>") }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key { None, Typed, Enter, Escape }
/// The keyboard of this frame, into `text` of at most `most` characters.
pub fn typing(text: &mut String, most: usize) -> Key {
    if Input::GetKeyDown(KeyCode::Escape) { return Key::Escape; }
    let typed = Input::inputString();
    if typed.is_null() || typed.is_empty() { return Key::None; }
    type_into(text, &typed.to_string(), most)
}
fn type_into(text: &mut String, typed: &str, most: usize) -> Key {
    for c in typed.chars() {
        match c { '\u{8}' => { text.pop(); } '\n' | '\r' => return Key::Enter, c if !c.is_control() && text.chars().count() < most => text.push(c), _ => {} }
    }
    Key::Typed
}
/// Ctrl+V or Shift+Insert: the clipboard without control characters.
pub fn pasted() -> Option<String> {
    let both = |held: &[KeyCode], key| Input::GetKeyDown(key) && held.iter().any(|k| Input::GetKey(*k));
    if !both(&[KeyCode::LeftControl, KeyCode::RightControl], KeyCode::V) && !both(&[KeyCode::LeftShift], KeyCode::Insert) { return None; }
    let c = GUIUtility::systemCopyBuffer();
    Some(if c.is_null() { String::new() } else { c.to_string().chars().filter(|c| !c.is_control()).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys() {
        let mut s = String::from("ab");
        assert_eq!((type_into(&mut s, "\u{8}cde\u{1}f", 4), s.as_str()), (Key::Typed, "acde"));
        assert_eq!((type_into(&mut s, "\u{8}\rx", 4), s.as_str()), (Key::Enter, "acd"));
        assert_eq!(escape("a<b>"), "a<noparse><</noparse>b>");
    }
}
