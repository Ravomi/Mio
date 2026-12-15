//! The accessibility tree and actions from assistive technology.

use crate::common::{sized, window};
use cpui::accesskit::{Action, ActionData, ActionRequest, Node, Role, Toggled, TreeId};
use cpui::{App, Bitmap, Context, Key, Response, Style, Ui, Widget};
use cpui_test::{Element, Harness, Setup};

#[derive(Default)]
struct Form {
    name: String,
    agree: bool,
    clicks: u32,
    volume: f64,
    fruit: usize,
    tab: usize,
    dialog: bool,
    read_only: bool,
}

impl App for Form {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(10).w(300)).children(|ui| {
            ui.heading("设置");
            ui.text("说明文字");
            ui.text_input(&mut self.name)
                .placeholder("名字")
                .when(self.read_only, |input| input.read_only());
            self.clicks += u32::from(ui.button("提交").clicked());
            ui.checkbox(&mut self.agree, "同意条款");
            ui.slider(&mut self.volume, 0.0..=10.0).step(1.0);
            ui.select(&mut self.fruit, &[(0, "苹果"), (1, "香蕉")]);
            ui.tabs(&mut self.tab, &[(0, "一"), (1, "二")]);
            ui.progress(0.25);
            if self.dialog {
                ui.open_dialog("confirm");
            }
            ui.dialog("confirm").title("确认删除").children(|ui| {
                ui.text("删除后无法恢复");
            });
            self.dialog = ui.is_dialog_open("confirm");
        });
    }
}

#[test]
fn a_modal_blocks_background_typing_and_accessibility_and_restores_focus() {
    let mut harness = form(Form {
        name: "original".into(),
        ..Form::default()
    });
    act(&mut harness, Role::TextInput, Action::Focus, None);
    let field = harness.only(Role::TextInput).id;
    let target_node = harness.only(Role::Button).id;
    harness.app.dialog = true;
    harness.frame();
    assert!(
        harness
            .ctx
            .accessibility()
            .nodes
            .iter()
            .all(|(id, _)| *id != field && *id != target_node)
    );
    assert!(!harness.ctx.accessibility_action(ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node,
        data: None,
    }));
    harness.type_text("background");
    assert_eq!(harness.app.name, "original");
    assert_eq!(harness.app.clicks, 0);

    // Stop sending the open request, then dismiss the dialog as a user would.
    harness.app.dialog = false;
    harness.key(Key::Escape);
    harness.frame();
    assert_eq!(harness.focused().map(|focused| focused.id), Some(field));
}

/// The form on a screen at twice the scale, with its second frame built.
fn form(app: Form) -> Harness<Form> {
    let mut harness = Harness::with(Setup::new().size(400, 500).scale(2.0), app);
    harness.frame();
    harness
}

/// Sends `action` to the first node of `role`, then draws an idle frame.
fn act(harness: &mut Harness<Form>, role: Role, action: Action, data: Option<ActionData>) {
    let request = ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: harness.only(role).id,
        data,
    };
    assert!(harness.ctx.accessibility_action(request));
    harness.frame();
    harness.frame();
}

#[test]
fn widgets_describe_their_role_name_and_state() {
    let harness = form(Form {
        name: "张三".into(),
        agree: true,
        volume: 4.0,
        ..Form::default()
    });
    let update = harness.ctx.accessibility();
    let root = update.tree.as_ref().unwrap().root;
    let (_, window) = update.nodes.iter().find(|(id, _)| *id == root).unwrap();
    assert_eq!(window.role(), Role::Window);
    assert!(!window.children().is_empty());

    assert_eq!(harness.only(Role::Heading).node.label(), Some("设置"));
    assert_eq!(harness.only(Role::Label).node.value(), Some("说明文字"));
    assert_eq!(harness.only(Role::TextInput).node.value(), Some("张三"));
    assert_eq!(harness.only(Role::Button).node.label(), Some("提交"));
    let check = harness.only(Role::CheckBox).node;
    assert_eq!(
        (check.label(), check.toggled()),
        (Some("同意条款"), Some(Toggled::True))
    );
    let slider = harness.only(Role::Slider).node;
    let range = (slider.min_numeric_value(), slider.max_numeric_value());
    assert_eq!(
        (slider.numeric_value(), range),
        (Some(4.0), (Some(0.0), Some(10.0)))
    );
    let combo = harness.only(Role::ComboBox).node;
    assert_eq!(
        (combo.value(), combo.is_expanded()),
        (Some("苹果"), Some(false))
    );
    let tabs = harness.only(Role::TabList).node;
    assert_eq!(tabs.children().len(), 2);
    assert_eq!(harness.all(Role::Tab)[0].node.is_selected(), Some(true));
    assert_eq!(
        harness.only(Role::ProgressIndicator).node.numeric_value(),
        Some(0.25)
    );
    assert!(harness.only(Role::Button).node.bounds().is_some_and(|b| b.x1 > b.x0));
}

#[test]
fn text_inside_a_widget_is_not_listed_twice() {
    let harness = form(Form::default());
    let labels = harness.all(Role::Label);
    let labels: Vec<_> = labels.iter().filter_map(|label| label.name()).collect();
    assert_eq!(
        labels,
        ["说明文字"],
        "the select expresses its own \"苹果\""
    );
}

/// Their inner text is not listed, or screen readers would read it twice.
#[test]
fn keys_and_alerts_are_read_once() {
    struct Page;
    impl App for Page {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.kbd("⌘K");
            ui.text("");
            ui.alert("已保存").title("完成");
        }
    }
    let harness = sized(Page, 300.0, 200.0);
    let update = harness.ctx.accessibility();
    let spoken: Vec<_> = (update.nodes.iter())
        .filter(|(_, n)| n.role() != Role::Window)
        .map(|(_, n)| (n.role(), n.label(), n.value()))
        .collect();
    assert_eq!(
        spoken,
        [
            (Role::Label, None, Some("⌘K")),
            (Role::Alert, Some("完成"), Some("已保存")),
        ]
    );
}

#[test]
fn a_closable_alert_reports_its_button_apart_from_a_press_on_it() {
    /// Wider than the window, with nowhere to wrap.
    const LONG: &str =
        "averyveryveryveryveryveryveryveryveryveryveryverylongfilenamewithnowheretowrap";

    #[derive(Default)]
    struct Page {
        pressed: bool,
        closed: bool,
    }

    impl App for Page {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.alert("Plain");
            ui.alert("Short").closable();
            if !self.closed {
                let alert = ui.alert(LONG).closable().response();
                self.pressed |= alert.clicked();
                self.closed = alert.closed();
            }
        }
    }

    let mut harness = window(Page::default());
    let alert = |text: &str| {
        let mut alerts = harness.all(Role::Alert).into_iter();
        alerts.find(|alert| alert.node.value() == Some(text)).unwrap()
    };
    let (plain, short, saved) = (alert("Plain"), alert("Short"), alert(LONG));
    let tall = |alert: &Element| alert.rect().h;
    assert_eq!(tall(&short), tall(&plain), "the button adds no height");
    assert!(
        tall(&saved) > tall(&plain),
        "the long word breaks onto more lines"
    );
    harness.click_at(saved.center());
    assert!(harness.app.pressed && !harness.app.closed);
    // The button is listed by its name, and takes the keyboard; the first Tab is the short one's.
    assert_eq!(harness.all(Role::Button)[0].name(), Some("Close"));
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    harness.key(Key::Enter);
    assert!(harness.app.closed);
}

#[test]
fn a_closable_badge_lists_its_button_described_by_the_badge() {
    struct Page {
        tags: Vec<&'static str>,
        locked: bool,
        clicked: bool,
    }

    impl App for Page {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            // In a card clicked as a whole, as the tags of an item in a list are.
            let card = ui.row().gap(6).p(8).children_with_response(|ui| {
                ui.badge("Plain");
                self.tags.retain(|tag| !ui.badge(tag).closable().closed());
                self.locked |= ui.badge("Locked").closable().disabled(true).closed();
            });
            self.clicked |= card.1.clicked();
        }
    }

    let mut harness = window(Page {
        tags: vec!["Rust", "Design", "Docs"],
        locked: false,
        clicked: false,
    });
    // A badge is found by its text, and its button by the text of the badge it closes.
    let find = |harness: &Harness<Page>, role: Role, text: &str| {
        let found = |node: &Node| node.value() == Some(text) || node.description() == Some(text);
        let mut elements = harness.all(role).into_iter();
        elements.find(|element| found(&element.node)).unwrap()
    };
    let badge = |harness: &Harness<Page>, text: &str| find(harness, Role::Label, text);
    let close = |harness: &Harness<Page>, text: &str| find(harness, Role::Button, text);
    let rect = |element: Element| element.node.bounds().unwrap();
    let (plain, rust) = (
        rect(badge(&harness, "Plain")),
        rect(badge(&harness, "Rust")),
    );
    assert_eq!(rust.height(), plain.height(), "the button adds no height");
    let button = rect(close(&harness, "Rust"));
    assert_eq!(rust.union(button), rust, "the button is inside the badge");
    // Every button has the same name, and the text of its badge tells them apart.
    assert_eq!(close(&harness, "Docs").name(), Some("Close"));
    // It takes the keyboard; the first Tab is the first badge's.
    harness.key(Key::Tab);
    harness.key(Key::Enter);
    assert_eq!(harness.app.tags, ["Design", "Docs"]);
    harness.click_at(close(&harness, "Docs").center());
    assert_eq!(harness.app.tags, ["Design"]);
    assert!(
        !harness.app.clicked,
        "the button takes its presses from the card"
    );
    harness.click_at(badge(&harness, "Design").center());
    assert!(
        harness.app.clicked,
        "the rest of the badge leaves them to the card"
    );
    // A disabled one is listed as such and ignores presses.
    let locked = close(&harness, "Locked");
    assert!(locked.node.is_disabled());
    harness.click_at(locked.center());
    assert!(!harness.app.locked);
}

/// A widget in a field is named by it unless it has its own name.
#[test]
fn controls_are_named_by_their_aria_label() {
    #[derive(Default)]
    struct Page(f64, f64, usize, String);
    impl App for Page {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.slider(&mut self.0, 0.0..=10.0).aria_label("音量");
            ui.progress(0.5).aria_label("进度");
            ui.number_input(&mut self.1, 0.0..=9.0).aria_label("席位");
            ui.select(&mut self.2, &[(0, "苹果"), (1, "香蕉")]).aria_label("水果");
            ui.field("名字").children(|ui| {
                ui.text_input(&mut self.3).aria_label("全名");
            });
        }
    }
    let harness = sized(Page::default(), 300.0, 400.0);
    let name = |role: Role| harness.only(role).name().map(str::to_owned);
    assert_eq!(name(Role::Slider).as_deref(), Some("音量"));
    assert_eq!(name(Role::ProgressIndicator).as_deref(), Some("进度"));
    assert_eq!(name(Role::SpinButton).as_deref(), Some("席位"));
    assert_eq!(name(Role::ComboBox).as_deref(), Some("水果"));
    assert_eq!(name(Role::TextInput).as_deref(), Some("全名"));
}

/// Images without `alt` are decorative and not listed.
#[test]
fn images_are_named_by_their_alt_text() {
    struct Page(Bitmap);
    impl App for Page {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.image(&self.0);
            ui.image(&self.0).alt("头像");
        }
    }
    let bitmap = Bitmap::from_rgba(4, 4, vec![0x80; 4 * 4 * 4]).unwrap();
    let harness = sized(Page(bitmap), 300.0, 200.0);
    let images = harness.all(Role::Image);
    let images: Vec<_> = images.iter().map(|image| image.name()).collect();
    assert_eq!(images, [Some("头像")]);
}

#[test]
fn dialogs_are_modal_and_named_by_their_title() {
    let harness = form(Form {
        dialog: true,
        ..Form::default()
    });
    let dialog = harness.only(Role::Dialog).node;
    assert_eq!(
        (dialog.label(), dialog.is_modal()),
        (Some("确认删除"), true)
    );
    assert_eq!(dialog.children().len(), 2, "title and body");
}

#[test]
fn assistive_actions_click_set_values_and_step_sliders() {
    let mut harness = form(Form::default());
    act(&mut harness, Role::Button, Action::Click, None);
    assert_eq!(harness.app.clicks, 1);
    act(&mut harness, Role::CheckBox, Action::Click, None);
    assert!(harness.app.agree);
    act(
        &mut harness,
        Role::TextInput,
        Action::SetValue,
        Some(ActionData::Value("李四".into())),
    );
    assert_eq!(harness.app.name, "李四");
    act(&mut harness, Role::Slider, Action::Increment, None);
    act(&mut harness, Role::Slider, Action::Increment, None);
    assert_eq!(harness.app.volume, 2.0);
    act(&mut harness, Role::Slider, Action::Decrement, None);
    assert_eq!(harness.app.volume, 1.0);
    act(&mut harness, Role::Button, Action::Focus, None);
    assert_eq!(harness.focused(), Some(harness.only(Role::Button)));
}

#[test]
fn trees_are_valid_for_the_platform_adapters() {
    // `accesskit_consumer`, used by platform adapters, fails on incomplete trees.
    let mut harness = form(Form {
        dialog: true,
        ..Form::default()
    });
    let tree = accesskit_consumer::Tree::new(harness.ctx.accessibility(), true);
    assert!(tree.state().root().children().count() > 0);
    harness.app.dialog = false;
    harness.key(Key::Escape);
    act(&mut harness, Role::ComboBox, Action::Click, None);
    assert_eq!(harness.only(Role::ComboBox).node.is_expanded(), Some(true));
    assert_eq!(harness.only(Role::ListBox).node.children().len(), 2);
    let tree = accesskit_consumer::Tree::new(harness.ctx.accessibility(), true);
    assert!(tree.state().root().children().count() > 0);
}

#[test]
fn duplicate_keys_keep_the_tree_valid() {
    // Two items under one key share an id, and a screen reader is often the first to see it.
    struct Duplicates;
    impl App for Duplicates {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.column().gap(8).children(|ui| {
                for name in ["Ada", "Ada", "Grace"] {
                    ui.key(name, |ui| {
                        ui.button(name);
                        ui.text_input(&mut String::new()).placeholder(name);
                    });
                }
            });
        }
    }
    let mut harness = sized(Duplicates, 300.0, 300.0);
    harness.frame();
    assert_eq!(harness.all(Role::Button).len(), 2);
    let tree = accesskit_consumer::Tree::new(harness.ctx.accessibility(), true);
    assert!(tree.state().root().children().count() > 0);
}

#[test]
fn focus_on_a_control_the_tree_leaves_out_falls_on_the_window() {
    // A widget described as a button speaks for what it contains, so the input is not listed.
    struct Card;
    impl Widget for Card {
        fn show(self, ui: &mut Ui<'_>) -> Response {
            let ((), response) = ui.container(Style::column().p(8)).children_with_response(|ui| {
                ui.text_input(&mut String::new()).placeholder("Name");
            });
            response
        }
    }
    struct Form;
    impl App for Form {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.add(Card).aria_role(Role::Button).aria_label("Card");
        }
    }
    let mut harness = sized(Form, 300.0, 200.0);
    harness.key(Key::Tab);
    harness.frame();
    assert!(harness.all(Role::TextInput).is_empty());
    assert_eq!(harness.focused(), None);
    accesskit_consumer::Tree::new(harness.ctx.accessibility(), true);
}

#[test]
fn read_only_inputs_only_advertise_and_accept_focus() {
    let mut harness = form(Form {
        name: "original".into(),
        read_only: true,
        ..Form::default()
    });
    let cpui_test::Element {
        id: target_node,
        node,
        ..
    } = harness.only(Role::TextInput);
    assert!(node.supports_action(Action::Focus));
    assert!(!node.supports_action(Action::SetValue));
    let accepted = harness.ctx.accessibility_action(ActionRequest {
        action: Action::SetValue,
        target_tree: TreeId::ROOT,
        target_node,
        data: Some(ActionData::Value("replacement".into())),
    });
    assert!(!accepted);
    harness.frame();
    assert_eq!(harness.app.name, "original");
}

/// Pairs of controls for requests queued before one frame.
struct Pair {
    sliders: [f64; 2],
    text: [String; 2],
    clicks: [u32; 2],
}

impl App for Pair {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().gap(8).children(|ui| {
            for (i, value) in self.sliders.iter_mut().enumerate() {
                ui.slider(value, 0.0..=10.0).step(1.0).aria_label(format!("Slider {i}"));
            }
            for (i, text) in self.text.iter_mut().enumerate() {
                ui.text_input(text).aria_label(format!("Text {i}"));
            }
            for (i, clicks) in self.clicks.iter_mut().enumerate() {
                *clicks += u32::from(ui.button(format!("Button {i}")).clicked());
            }
        });
    }
}

fn pair() -> Harness<Pair> {
    let pair = Pair {
        sliders: [2.0, 6.0],
        text: ["old 0".into(), "old 1".into()],
        clicks: [0, 0],
    };
    sized(pair, 400.0, 320.0)
}

/// Sends `action` to the node labeled `label`.
fn request(ctx: &mut Context, label: &str, action: Action, data: Option<ActionData>) {
    let nodes = ctx.accessibility().nodes;
    let (target_node, _) = nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label))
        .unwrap_or_else(|| panic!("no {label}"));
    let request = ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: *target_node,
        data,
    };
    assert!(ctx.accessibility_action(request), "{label}");
}

#[test]
fn requests_queued_before_a_frame_each_reach_their_target() {
    let mut harness = pair();
    request(&mut harness.ctx, "Slider 0", Action::Increment, None);
    request(&mut harness.ctx, "Slider 1", Action::Increment, None);
    for i in 0..2 {
        let value = Some(ActionData::Value(format!("new {i}").into()));
        request(
            &mut harness.ctx,
            &format!("Text {i}"),
            Action::SetValue,
            value,
        );
    }
    request(&mut harness.ctx, "Button 0", Action::Click, None);
    request(&mut harness.ctx, "Button 1", Action::Click, None);
    // Six requests, one per pass: they may take a second frame.
    assert!(harness.frame().repaint);
    harness.frame();
    assert_eq!(harness.app.sliders, [3.0, 7.0]);
    assert_eq!(harness.app.text, ["new 0", "new 1"]);
    assert_eq!(harness.app.clicks, [1, 1]);
}

#[test]
fn a_step_then_a_focus_elsewhere_steps_the_first_control() {
    let mut harness = pair();
    request(&mut harness.ctx, "Slider 0", Action::Increment, None);
    request(&mut harness.ctx, "Text 1", Action::Focus, None);
    harness.frame();
    assert_eq!(harness.app.sliders, [3.0, 6.0]);
    assert_eq!(harness.focused().unwrap().name(), Some("Text 1"));
}

#[test]
fn requests_beyond_a_frame_carry_over_in_order() {
    let mut harness = pair();
    for _ in 0..4 {
        request(&mut harness.ctx, "Slider 0", Action::Increment, None);
        request(&mut harness.ctx, "Slider 1", Action::Decrement, None);
    }
    harness.settle();
    assert_eq!(harness.app.sliders, [6.0, 2.0]);
    assert_eq!(harness.focused().unwrap().name(), Some("Slider 1"));
}

#[test]
fn typed_text_reaches_the_focused_field_before_a_request_moves_focus() {
    let mut harness = pair();
    request(&mut harness.ctx, "Text 0", Action::Focus, None);
    harness.frame();
    harness.ctx.input.text.push('!');
    request(&mut harness.ctx, "Text 1", Action::Focus, None);
    harness.frame();
    assert_eq!(harness.app.text, ["old 0!", "old 1"]);
    assert_eq!(harness.focused().unwrap().name(), Some("Text 1"));
}

#[test]
fn a_pointer_click_and_a_requested_click_in_one_frame_both_count() {
    let mut harness = pair();
    harness.press_at(harness.get(Role::Button, "Button 0").center());
    request(&mut harness.ctx, "Button 1", Action::Click, None);
    harness.release();
    assert_eq!(harness.app.clicks, [1, 1]);
}

#[test]
fn a_request_behind_a_dialog_an_earlier_one_opened_is_dropped() {
    #[derive(Default)]
    struct Confirm {
        behind: u32,
    }
    impl App for Confirm {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            if ui.button("Delete").clicked() {
                ui.open_dialog("confirm");
            }
            self.behind += u32::from(ui.button("Behind").clicked());
            ui.dialog("confirm").title("Delete the file?").children(|ui| {
                ui.text("It cannot be restored.");
            });
        }
    }
    let mut harness = sized(Confirm::default(), 400.0, 320.0);
    request(&mut harness.ctx, "Delete", Action::Click, None);
    request(&mut harness.ctx, "Behind", Action::Click, None);
    harness.frame();
    harness.frame();
    harness.only(Role::Dialog);
    assert_eq!(harness.app.behind, 0);
}

#[test]
fn controls_are_described_by_the_app_else_by_their_tooltip() {
    #[derive(Default)]
    struct Settings {
        sync: bool,
        name: String,
        fruit: usize,
    }

    impl App for Settings {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.switch(&mut self.sync, "Sync")
                .tooltip("Syncs now")
                .aria_description("Every hour");
            ui.button("Save").tooltip("Writes the file");
            ui.button("Close").tooltip("Close");
            ui.combobox(&mut self.fruit, &[(0, "Pear")])
                .aria_label("Fruit")
                .aria_description("One a day");
            ui.field("Name").description("As on the passport").children(|ui| {
                ui.text_input(&mut self.name).tooltip("Your name");
            });
        }
    }

    let harness = window(Settings::default());
    for (role, name, description) in [
        (Role::Switch, "Sync", Some("Every hour")),
        (Role::Button, "Save", Some("Writes the file")),
        // The tooltip only repeats the name.
        (Role::Button, "Close", None),
        (Role::TextInput, "Name", Some("As on the passport")),
        // The input inside a combobox is what is named and described.
        (Role::ComboBox, "Fruit", Some("One a day")),
    ] {
        assert_eq!(
            harness.get(role, name).node.description(),
            description,
            "{name}"
        );
    }
}
