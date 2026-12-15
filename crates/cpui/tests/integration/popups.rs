//! Tooltips, popovers, selects and dialogs.

use std::time::Duration;

use cpui::accesskit::Role;
use cpui::{Align, App, Key, Rect, Response, Side, Style, Ui};
use cpui_test::{Element, Harness, Setup};

use crate::common::{rect_center, sized};

/// Runs `app` in the 600 × 400 window these tests are written for.
fn large<A: App>(app: A) -> Harness<A> {
    sized(app, 600.0, 400.0)
}

/// The same with transitions on, for what fades.
fn animated<A: App>(app: A) -> Harness<A> {
    Harness::with(Setup::new().size(600, 400).motion(true), app)
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// The bounds of the tooltip, when one is shown.
fn tip_rect<A: App>(harness: &Harness<A>) -> Option<Rect> {
    harness.all(Role::Tooltip).first().map(Element::rect)
}

#[derive(Default)]
struct Tip {
    /// Whether the link of the paragraph was followed.
    followed: bool,
}

impl App for Tip {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            ui.button("保存").tooltip("保存到磁盘");
            ui.text("未保存").tooltip("上次保存于昨天");
            let history = ui.rich_text(|t| {
                t.text("见");
                t.link("保存记录", ());
            });
            let (followed, _) = history.tooltip("全部保存记录").key_with_response();
            self.followed |= followed.is_some();
        });
    }
}

/// A line longer than a tooltip is wide.
const DETAIL: &str =
    "写入磁盘，并把原来的文件另存一份放在旁边，改错了还能找回来，不需要别的工具，也不用再去翻备份";

struct Configured {
    side: Side,
    align: Align,
    pad: f32,
    /// Shows a title over a line instead of the text.
    content: bool,
}

impl Default for Configured {
    fn default() -> Self {
        Configured {
            side: Side::Bottom,
            align: Align::Start,
            pad: 20.0,
            content: false,
        }
    }
}

impl App for Configured {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(self.pad)).children(|ui| {
            let r = ui.button("保存").response();
            let tip = ui.tooltip_with(&r, "保存到磁盘").side(self.side).align(self.align);
            if self.content {
                tip.children(|ui| {
                    ui.text("保存");
                    ui.text(DETAIL);
                    ui.button("打开");
                });
            }
        });
    }
}

struct Pair;

impl App for Pair {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            ui.row().gap(8).children(|ui| {
                let first = ui.button("保存").response();
                ui.tooltip(&first, "保存到磁盘");
                let second = ui.button("关闭").response();
                ui.tooltip_with(&second, "关闭窗口").delay(Duration::from_millis(600));
            });
        });
    }
}

#[test]
fn tooltips_wait_before_appearing() {
    let mut harness = large(Tip::default());
    let out = harness.hover(Role::Button, "保存");
    let wake = out.wake.expect("asks for a frame at the time the tooltip is due");
    assert!(wake > harness.now());
    harness.advance(ms(48));
    assert!(tip_rect(&harness).is_none(), "not before the delay");
    harness.advance(ms(400));
    assert!(tip_rect(&harness).is_some(), "after the delay");
    let button = harness.get(Role::Button, "保存").rect();
    let tip = tip_rect(&harness).expect("shown after the delay");
    assert!(
        tip.y > button.bottom(),
        "below the button: {tip:?}, {button:?}"
    );
    assert!(
        (tip.x - button.x).abs() < 0.5,
        "starts where the button starts: {tip:?}, {button:?}"
    );
}

#[test]
fn plain_text_shows_its_tooltip() {
    // So does a paragraph, on its text.
    for paragraph in [false, true] {
        let mut harness = large(Tip::default());
        let (history, label) = (
            harness.get(Role::Label, "见保存记录"),
            harness.get(Role::Label, "未保存"),
        );
        harness.move_to(match paragraph {
            true => (history.rect().x + 3.0, history.center().1),
            false => label.center(),
        });
        harness.advance(ms(400));
        assert!(tip_rect(&harness).is_some(), "{paragraph}");
        // The paragraph still leaves its link to the pointer.
        harness.click_at(harness.only(Role::Link).center());
        assert!(harness.app.followed);
    }
}

#[test]
fn a_tooltip_goes_on_the_side_and_alignment_asked_for() {
    let mut harness = large(Configured {
        side: Side::Top,
        align: Align::End,
        pad: 160.0,
        ..Configured::default()
    });
    harness.hover(Role::Button, "保存");
    harness.advance(ms(400));
    let button = harness.get(Role::Button, "保存").rect();
    let tip = tip_rect(&harness).expect("shown after the delay");
    assert!(
        tip.bottom() < button.y,
        "above the button: {tip:?}, {button:?}"
    );
    assert!(
        (tip.right() - button.right()).abs() < 0.5,
        "ends where the button ends: {tip:?}, {button:?}"
    );
}

#[test]
fn a_tooltip_shows_declared_content_and_keeps_its_text_for_assistive_technology() {
    let mut harness = large(Configured {
        content: true,
        ..Configured::default()
    });
    harness.hover(Role::Button, "保存");
    harness.advance(ms(400));
    let tip = tip_rect(&harness).expect("shown after the delay");
    let title = harness.get(Role::Label, "保存").rect();
    let detail = harness.get(Role::Label, DETAIL).rect();
    assert!(
        tip.y <= title.y && title.bottom() <= detail.y && detail.bottom() <= tip.bottom(),
        "one line over the other, in the tooltip: {title:?}, {detail:?}, {tip:?}"
    );
    assert!(tip.w <= 320.0, "a long line wraps: {tip:?}");
    let (target, inside) = (
        harness.get(Role::Button, "保存"),
        harness.get(Role::Button, "打开"),
    );
    assert_eq!(target.node.description(), Some("保存到磁盘"));
    assert!(
        inside.node.is_disabled(),
        "a tooltip is to read, not to click"
    );
}

#[test]
fn a_tooltip_waits_for_its_own_delay_even_after_another_tooltip() {
    let mut harness = large(Pair);
    harness.hover(Role::Button, "保存");
    harness.advance(ms(400));
    assert!(
        tip_rect(&harness).is_some(),
        "the default one shows after its wait"
    );
    harness.hover(Role::Button, "关闭");
    let hover_at = harness.now();
    let out = harness.advance(ms(300));
    assert!(
        tip_rect(&harness).is_none(),
        "not at the default delay, nor quickly after another"
    );
    assert_eq!(out.wake, Some(hover_at + ms(600)), "wakes when due");
    harness.advance(ms(350));
    assert!(
        tip_rect(&harness).is_some(),
        "shown once its delay has passed"
    );
}

#[test]
fn a_press_hides_the_tooltip_until_the_pointer_leaves() {
    let mut harness = large(Tip::default());
    // Clicked as soon as the pointer arrives, as a button that opens a popover is.
    harness.click(Role::Button, "保存");
    harness.advance(ms(400));
    assert!(
        tip_rect(&harness).is_none(),
        "hidden over the popup the press opened"
    );
    harness.move_to((590.0, 390.0));
    harness.hover(Role::Button, "保存");
    harness.advance(ms(400));
    assert!(
        tip_rect(&harness).is_some(),
        "back once the pointer has left and returned"
    );
}

#[test]
fn keyboard_focus_shows_the_tooltip_and_escape_closes_it_before_the_dialog() {
    #[derive(Default)]
    struct InDialog {
        open: bool,
        opened: bool,
        focused: bool,
        at: Option<cpui::Time>,
    }
    impl App for InDialog {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            if !std::mem::replace(&mut self.opened, true) {
                ui.open_dialog("d");
            }
            ui.dialog("d").title("对话框").children(|ui| {
                // The keyboard goes to a part of it, not to the widget's own id.
                let time = ui.time_input(&mut self.at).tooltip("保存到磁盘");
                self.focused = time.response().focused();
            });
            self.open = ui.is_dialog_open("d");
        }
    }

    let mut harness = large(InDialog::default());
    while !harness.app.focused {
        harness.key(Key::Tab);
    }
    assert!(tip_rect(&harness).is_some(), "at once, without the pointer");
    harness.key(Key::Escape);
    assert!(
        tip_rect(&harness).is_none() && harness.app.open,
        "the tooltip closes first"
    );
    harness.key(Key::Escape);
    assert!(!harness.app.open);
}

#[derive(Default)]
struct Card {
    open: bool,
}

impl App for Card {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            let name = ui.button("@ada").link().response();
            let shown = ui.hover_card(&name).children(|ui| {
                ui.button("关注");
            });
            self.open = shown.is_some();
        });
    }
}

#[test]
fn a_hover_card_opens_on_a_rest_and_stays_while_the_pointer_moves_into_it() {
    let mut harness = large(Card::default());
    let name = harness.get(Role::Button, "@ada").rect();
    harness.hover(Role::Button, "@ada");
    let out = harness.frame();
    assert!(
        !harness.app.open && out.wake.is_some(),
        "waits for the pointer to rest"
    );
    harness.advance(ms(700));
    assert!(harness.app.open);
    // Across the gap between the name and the card, then on the card.
    harness.move_to((name.x + 2.0, name.bottom() + 1.0));
    assert!(harness.app.open, "a moment to cross the gap");
    harness.hover(Role::Button, "关注");
    harness.advance(ms(400));
    assert!(harness.app.open, "open while the pointer is on the card");
    harness.move_to((590.0, 390.0));
    harness.advance(ms(400));
    assert!(!harness.app.open, "closed once the pointer has left both");
}

#[test]
fn the_keyboard_opens_a_hover_card_and_escape_closes_it() {
    let mut harness = large(Card::default());
    harness.key(Key::Tab);
    assert!(harness.app.open, "focusing the trigger opens it at once");
    harness.key(Key::Tab);
    harness.advance(ms(1000));
    assert!(harness.app.open, "open while focus is in it");
    harness.key(Key::Escape);
    assert!(!harness.app.open);
    assert_eq!(
        harness.focused().unwrap().name(),
        Some("@ada"),
        "focus back on the trigger"
    );
    harness.advance(ms(1000));
    assert!(
        !harness.app.open,
        "stays closed while the trigger keeps focus"
    );
}

#[derive(Default)]
struct Pop {
    open: bool,
    inside_clicks: u32,
}

impl App for Pop {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            let r: Response = ui.button("更多").response();
            let shown = ui.popover(&r).children(|ui| {
                self.inside_clicks += u32::from(ui.button("面板里的按钮").clicked());
            });
            self.open = shown.is_some();
        });
    }
}

#[test]
fn popovers_close_on_escape_or_outside_press_and_fade_out() {
    let mut harness = animated(Pop::default());
    harness.click(Role::Button, "更多");
    harness.settle();
    assert!(harness.app.open);
    harness.click(Role::Button, "面板里的按钮");
    assert!(harness.app.open);
    harness.click_at((590.0, 390.0));
    assert!(!harness.app.open);
    harness.settle();
    harness.click(Role::Button, "更多");
    harness.settle();
    assert!(harness.app.open);
    // The button in it, drawn as it fades out, then gone.
    let at = harness.get(Role::Button, "面板里的按钮").center();
    let inside = |harness: &Harness<Pop>| {
        let image = harness.snapshot();
        image.pixels[at.1 as usize * image.width as usize + at.0 as usize]
    };
    let shown = inside(&harness);
    harness.key(Key::Escape);
    assert!(!harness.app.open);
    harness.advance(ms(16));
    let fading = inside(&harness);
    // A click there while it fades reaches nothing in it.
    let clicks = harness.app.inside_clicks;
    harness.click_at(at);
    assert_eq!(harness.app.inside_clicks, clicks);
    harness.settle();
    let gone = inside(&harness);
    assert!(
        shown != fading && fading != gone,
        "{shown:x} {fading:x} {gone:x}"
    );
    // A press on the toggle is not outside; its click closes.
    harness.click(Role::Button, "更多");
    harness.settle();
    assert!(harness.app.open);
    harness.click(Role::Button, "更多");
    assert!(!harness.app.open);
}

#[derive(Default)]
struct Choose {
    selected: usize,
    changed: u32,
}

impl App for Choose {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            let options = [(0, "苹果"), (1, "香蕉"), (2, "很长很长的橙子")];
            let select = ui.select(&mut self.selected, &options);
            self.changed += u32::from(select.changed());
        });
    }
}

#[test]
fn select_opens_a_menu_and_picks_an_option() {
    let mut harness = large(Choose {
        selected: 2,
        ..Choose::default()
    });
    let field = harness.only(Role::ComboBox).rect();
    assert!(
        field.w > 100.0,
        "width follows the longest option: {field:?}"
    );
    harness.click_at(harness.only(Role::ComboBox).center());
    // The first item touches the menu's top edge.
    let first = (field.x + 20.0, field.bottom() + 4.0 + 1.0 + 4.0 + 6.0);
    harness.click_at(first);
    assert_eq!((harness.app.selected, harness.app.changed), (0, 1));
    assert_eq!(
        harness.only(Role::ComboBox).rect(),
        field,
        "width stays when the selection changes"
    );
    harness.click_at(first);
    assert_eq!(harness.app.selected, 0);
    harness.click_at(harness.only(Role::ComboBox).center());
    harness.key(Key::Escape);
    harness.click_at(first);
    assert_eq!((harness.app.selected, harness.app.changed), (0, 1));
}

#[derive(Default)]
struct Modal {
    open: bool,
    base_clicks: u32,
    base: Rect,
    inside: Rect,
    inside_clicks: u32,
    close: bool,
    dismissed: u32,
}

impl App for Modal {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).w_fill().h_fill()).children(|ui| {
            let b = ui.button("底层按钮").response();
            self.base = b.rect();
            self.base_clicks += u32::from(b.clicked());
            if self.open {
                ui.open_dialog("modal");
            }
            ui.dialog("modal").title("确认").children(|ui| {
                let r = ui.button("确定").response();
                self.inside = r.rect();
                self.inside_clicks += u32::from(r.clicked());
            });
            if std::mem::take(&mut self.close) {
                ui.close_dialog("modal");
            }
            self.dismissed += u32::from(ui.dialog_dismissed("modal"));
            self.open = ui.is_dialog_open("modal");
        });
    }
}

#[test]
fn dialogs_block_the_window_and_close_on_escape_or_scrim() {
    let mut harness = large(Modal {
        open: true,
        ..Modal::default()
    });
    harness.frame();
    harness.click_at(rect_center(harness.app.base));
    assert_eq!(
        (
            harness.app.base_clicks,
            harness.app.open,
            harness.app.dismissed
        ),
        (0, false, 1)
    );
    harness.app.open = true;
    harness.frame();
    harness.frame();
    harness.click_at(rect_center(harness.app.inside));
    assert_eq!((harness.app.inside_clicks, harness.app.open), (1, true));
    harness.key(Key::Escape);
    assert_eq!((harness.app.open, harness.app.dismissed), (false, 2));
    // The app's own close is not a dismissal.
    harness.app.open = true;
    harness.frame();
    harness.app.close = true;
    harness.frame();
    harness.frame();
    assert_eq!((harness.app.open, harness.app.dismissed), (false, 2));
    harness.click_at(rect_center(harness.app.base));
    assert_eq!(harness.app.base_clicks, 1);
}

#[test]
fn dialogs_fade_in_and_out_without_taking_input_while_closing() {
    let dialog = |harness: &Harness<Modal>| harness.all(Role::Dialog).first().map(Element::rect);
    // The window's corner, under the scrim: lighter while the scrim fades in.
    let corner = |harness: &Harness<Modal>| {
        let image = harness.snapshot();
        image.pixels[(image.height as usize - 2) * image.width as usize + 1] & 0xff
    };
    let mut harness = animated(Modal::default());
    let clear = corner(&harness);
    harness.app.open = true;
    harness.advance(ms(16));
    assert!(dialog(&harness).is_some(), "shown from the first frame");
    let fading = corner(&harness);
    harness.settle();
    let dimmed = corner(&harness);
    assert!(
        clear > fading && fading > dimmed,
        "{clear} > {fading} > {dimmed}"
    );

    harness.key(Key::Escape);
    assert!(!harness.app.open);
    assert!(dialog(&harness).is_some(), "still drawn while it fades out");
    // A click where its button is reaches nothing in it.
    harness.click_at(rect_center(harness.app.inside));
    assert_eq!(harness.app.inside_clicks, 0);
    harness.settle();
    assert_eq!(dialog(&harness), None, "gone once faded out");
}

/// A popover on `side`, aligned by `align`, around a button in the middle of the window.
struct Placed {
    side: cpui::Side,
    align: cpui::Align,
    /// Padding around the button, which moves it in the window.
    pad: f32,
}

impl App for Placed {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(self.pad)).children(|ui| {
            let r = ui.button("Open").response();
            ui.popover(&r).side(self.side).align(self.align).w(200).children(|ui| {
                ui.button("Inside").w_fill();
            });
        });
    }
}

fn placed(side: cpui::Side, align: cpui::Align, pad: f32) -> (Rect, Rect) {
    let mut harness = large(Placed { side, align, pad });
    harness.click(Role::Button, "Open");
    harness.frame();
    let rect = |name: &str| harness.get(Role::Button, name).rect();
    (rect("Open"), rect("Inside"))
}

#[test]
fn a_popover_goes_on_the_side_asked_for() {
    use cpui::{Align, Side};
    let (button, panel) = placed(Side::Bottom, Align::Start, 160.0);
    assert!(panel.y > button.bottom() && panel.x >= button.x);
    let (button, panel) = placed(Side::Top, Align::Start, 160.0);
    assert!(panel.bottom() < button.y);
    let (button, panel) = placed(Side::Right, Align::Start, 160.0);
    assert!(panel.x > button.right());
    let (button, panel) = placed(Side::Left, Align::Start, 240.0);
    assert!(panel.right() < button.x);
    // Without room above, it goes below.
    let (button, panel) = placed(Side::Top, Align::Start, 20.0);
    assert!(panel.y > button.bottom());
}

#[test]
fn a_popover_is_aligned_along_its_side() {
    use cpui::{Align, Side};
    let middle = |r: Rect| r.x + r.w / 2.0;
    let (button, start) = placed(Side::Bottom, Align::Start, 240.0);
    let (_, centered) = placed(Side::Bottom, Align::Center, 240.0);
    let (_, end) = placed(Side::Bottom, Align::End, 240.0);
    assert!((middle(centered) - middle(button)).abs() < 1.0);
    assert!(start.x > centered.x && centered.x > end.x);
    // The panel's padding and border are the same on both sides.
    let inset = start.x - button.x;
    assert!((button.right() - end.right() - inset).abs() < 1.0);
}

#[derive(Default)]
struct FormPop {
    name: String,
    plan: u8,
    open: bool,
    saved: Option<String>,
}

impl App for FormPop {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            let r = ui.button("Rename").response();
            let shown = ui.popover(&r).w(260).children(|ui| {
                ui.field("Name").children(|ui| {
                    ui.text_input(&mut self.name).w_fill();
                });
                ui.field("Plan").children(|ui| {
                    let plans = [(0, "Free"), (1, "Pro")];
                    ui.select(&mut self.plan, &plans).w_fill();
                });
                if ui.button("Save").primary().clicked() {
                    self.saved = Some(self.name.clone());
                    ui.close_popover();
                }
            });
            self.open = shown.is_some();
        });
    }
}

#[test]
fn a_form_in_a_popover_takes_text_and_opens_its_own_popups() {
    let mut harness = large(FormPop::default());
    harness.click(Role::Button, "Rename");
    assert!(harness.app.open);
    // Typing goes to the input, and the popover stays.
    harness.click(Role::TextInput, "Name");
    harness.type_text("Report");
    assert_eq!(harness.app.name, "Report");
    assert!(harness.app.open);
    // A select in it opens over it, and choosing an option closes only the select.
    harness.click(Role::ComboBox, "Plan");
    harness.click(Role::ListBoxOption, "Pro");
    assert_eq!(harness.app.plan, 1);
    assert!(harness.app.open, "choosing an option keeps the popover");
    // The button in it reads the form and closes the popover.
    harness.click(Role::Button, "Save");
    assert_eq!(harness.app.saved.as_deref(), Some("Report"));
    assert!(!harness.app.open);
}

#[test]
fn a_right_click_on_text_opens_its_edit_menu_unless_the_app_gives_one() {
    use crate::common::window;

    struct Notes {
        body: String,
        title: String,
    }
    impl App for Notes {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let list = ui.list(1).h(40).show(|ui, _| {
                ui.text_input(&mut self.body);
            });
            ui.context_menu(&list).children(|ui| ui.menu_item("List").clicked());
            let title = ui.text_input(&mut self.title).response();
            ui.context_menu(&title).children(|ui| ui.menu_item("Rename").clicked());
            ui.text("From a label").selectable();
        }
    }

    let mut harness = window(Notes {
        body: "hello world".into(),
        title: "Draft".into(),
    });
    let menu = |harness: &mut Harness<Notes>, on: &Element| {
        harness.secondary_click_at(on.center());
        let items = harness.all(Role::MenuItem);
        let names = items.iter().map(|item| item.name().unwrap_or_default().to_owned());
        names.collect::<Vec<_>>()
    };
    let choose =
        |harness: &mut Harness<Notes>, item: &str| harness.click(Role::MenuItem, item).clipboard;
    let body = harness.all(Role::TextInput).swap_remove(0);
    let edit = ["Cut", "Copy", "Paste", "Select All"];
    assert_eq!(menu(&mut harness, &body), edit, "not the list's around it");
    choose(&mut harness, "Select All");
    menu(&mut harness, &body);
    assert_eq!(choose(&mut harness, "Cut").as_deref(), Some("hello world"));
    assert_eq!(harness.app.body, "");

    let title = harness.all(Role::TextInput).pop().unwrap();
    assert_eq!(menu(&mut harness, &title), ["Rename"], "the app's own");
    harness.key(Key::Escape);

    let label = harness.get(Role::Label, "From a label");
    assert_eq!(menu(&mut harness, &label), ["Copy", "Select All"]);
    choose(&mut harness, "Select All");
    menu(&mut harness, &label);
    assert_eq!(
        choose(&mut harness, "Copy").as_deref(),
        Some("From a label")
    );
}
