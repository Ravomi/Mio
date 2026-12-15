//! Trees.

use std::collections::BTreeSet;

use crate::common::window;
use cpui::accesskit::{Node, Role};
use cpui::{App, Key, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Files {
    selected: Option<&'static str>,
    /// Inserts an item before `src`: open state follows values, not positions.
    extra: bool,
    log: Log,
}

#[derive(Default)]
struct Log {
    changes: u32,
    opened: Option<&'static str>,
    /// Items declared this pass.
    built: Vec<&'static str>,
}

fn leaf(tree: &mut cpui::TreeUi<'_, '_, &'static str>, log: &mut Log, value: &'static str) {
    log.built.push(value);
    let r = tree.item(value, value).show();
    log.changes += u32::from(r.changed());
    if r.submitted() {
        log.opened = Some(value);
    }
}

impl App for Files {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (extra, log) = (self.extra, &mut self.log);
        log.built.clear();
        ui.column().p(10).w(300).children(|ui| {
            ui.tree(&mut self.selected).children(|tree| {
                if extra {
                    leaf(tree, log, "new.txt");
                }
                let r = tree.item("src", "src").children(|tree| {
                    leaf(tree, log, "main.rs");
                    leaf(tree, log, "lib.rs");
                });
                log.changes += u32::from(r.changed());
                leaf(tree, log, "README.md");
            });
        });
    }
}

trait FilesExt {
    fn item(&self, label: &str) -> Node;
    fn click_item(&mut self, label: &str);
    fn click_arrow(&mut self, label: &str);
}

impl FilesExt for Harness<Files> {
    fn item(&self, label: &str) -> Node {
        self.get(Role::TreeItem, label).node
    }

    fn click_item(&mut self, label: &str) {
        let b = self.item(label).bounds().unwrap();
        self.click_at(((b.x0 + 60.0) as f32, ((b.y0 + b.y1) / 2.0) as f32));
    }

    fn click_arrow(&mut self, label: &str) {
        let b = self.item(label).bounds().unwrap();
        self.click_at(((b.x0 + 12.0) as f32, ((b.y0 + b.y1) / 2.0) as f32));
    }
}

#[test]
fn clicking_selects_and_the_arrow_expands() {
    let mut harness = window(Files::default());
    assert_eq!(
        harness.app.log.built,
        ["README.md"],
        "children are not declared while collapsed"
    );
    harness.click_item("src");
    assert_eq!(
        (harness.app.selected, harness.app.log.changes),
        (Some("src"), 1)
    );
    assert_eq!(
        harness.app.log.built,
        ["README.md"],
        "clicking the label selects without expanding"
    );
    harness.click_arrow("src");
    assert_eq!(harness.app.log.built, ["main.rs", "lib.rs", "README.md"]);
    assert_eq!(
        harness.app.selected,
        Some("src"),
        "clicking the arrow keeps the selection"
    );
    harness.click_item("lib.rs");
    assert_eq!(
        (harness.app.selected, harness.app.log.changes),
        (Some("lib.rs"), 2)
    );
    harness.click_item("lib.rs");
    assert_eq!(harness.app.log.changes, 2);
}

#[test]
fn double_click_toggles_a_branch_and_activates_an_item() {
    let mut harness = window(Files::default());
    harness.click_item("src");
    harness.click_item("src");
    assert_eq!(harness.app.log.built, ["main.rs", "lib.rs", "README.md"]);
    harness.click_item("README.md");
    harness.click_item("README.md");
    assert_eq!(harness.app.log.opened, Some("README.md"));
}

#[test]
fn expansion_follows_the_value_not_the_position() {
    let mut harness = window(Files::default());
    harness.click_arrow("src");
    assert!(harness.app.log.built.contains(&"main.rs"));
    harness.app.extra = true;
    harness.frame();
    assert_eq!(
        harness.app.log.built,
        ["new.txt", "main.rs", "lib.rs", "README.md"]
    );
}

#[test]
fn arrow_keys_follow_the_tree_pattern() {
    let mut harness = window(Files::default());
    harness.click_item("src");
    harness.key(Key::Right);
    assert_eq!(harness.app.log.built, ["main.rs", "lib.rs", "README.md"]);
    assert_eq!(harness.app.selected, Some("src"));
    harness.key(Key::Right);
    assert_eq!(harness.app.selected, Some("main.rs"));
    harness.key(Key::Down);
    assert_eq!(harness.app.selected, Some("lib.rs"));
    harness.key(Key::End);
    assert_eq!(harness.app.selected, Some("README.md"));
    harness.key(Key::Up);
    assert_eq!(harness.app.selected, Some("lib.rs"));
    harness.key(Key::Left);
    assert_eq!(harness.app.selected, Some("src"));
    harness.key(Key::Left);
    assert_eq!(harness.app.log.built, ["README.md"]);
    harness.key(Key::Home);
    assert_eq!(harness.app.selected, Some("src"));
    harness.key(Key::Down);
    harness.key(Key::Enter);
    assert_eq!(harness.app.log.opened, Some("README.md"));
}

#[test]
fn assistive_technology_sees_levels_selection_and_expansion() {
    let mut harness = window(Files::default());
    harness.click_arrow("src");
    harness.click_item("main.rs");
    let src = harness.item("src");
    assert_eq!(src.is_expanded(), Some(true));
    assert_eq!(src.level(), Some(0));
    assert_eq!(src.is_selected(), Some(false));
    let main = harness.item("main.rs");
    assert_eq!(main.level(), Some(1));
    assert_eq!(main.is_selected(), Some(true));
    assert_eq!(
        main.is_expanded(),
        None,
        "an item without children reports no expanded state"
    );
    harness.only(Role::Tree);
}

/// A hundred folders of a hundred files in a scroll area; the first folder starts open.
#[derive(Default)]
struct Long {
    selected: Option<(usize, Option<usize>)>,
}

impl App for Long {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().p(10).w(300).children(|ui| {
            ui.scroll().h(200).children(|ui| {
                ui.tree(&mut self.selected).children(|tree| {
                    for f in 0..100 {
                        let folder = tree.item((f, None), format_args!("Folder {f}"));
                        folder.default_open(f == 0).children(|tree| {
                            for i in 0..100 {
                                tree.item((f, Some(i)), format_args!("File {f}.{i}")).show();
                            }
                        });
                    }
                });
            });
        });
    }
}

trait LongExt {
    fn built(&self) -> Vec<String>;
    fn in_view(&self, label: &str) -> bool;
}

impl LongExt for Harness<Long> {
    fn built(&self) -> Vec<String> {
        let items = self.all(Role::TreeItem);
        items.iter().filter_map(|item| item.name().map(str::to_owned)).collect()
    }

    /// Whether `label` is built and inside the scroll area.
    fn in_view(&self, label: &str) -> bool {
        let built = self.find(Role::TreeItem, label);
        built
            .and_then(|item| item.node.bounds())
            .is_some_and(|b| b.y0 >= 10.0 && b.y1 <= 210.0)
    }
}

#[test]
fn a_long_tree_builds_only_the_rows_near_view() {
    let mut harness = window(Long::default());
    let built = harness.built();
    assert!(harness.in_view("Folder 0") && harness.in_view("File 0.0"));
    assert!(built.len() < 60, "built {} rows", built.len());

    // One frame scrolls to the end, and the rows there are built in it. The scroll area is as
    // wide as the labels, so the pointer stays near its left edge.
    harness.scroll_at((40.0, 100.0), 0.0, 1.0e9);
    assert!(harness.in_view("Folder 99"), "{:?}", harness.built());
    assert!(harness.built().len() < 60);
}

#[test]
fn the_keyboard_reaches_rows_that_were_not_built() {
    let mut harness = window(Long::default());
    harness.click(Role::TreeItem, "File 0.1");
    harness.key(Key::End);
    assert_eq!(harness.app.selected, Some((99, None)));
    assert!(
        harness.in_view("Folder 99"),
        "the focused row is built and scrolled to"
    );
    harness.key(Key::Home);
    assert_eq!(harness.app.selected, Some((0, None)));
    assert!(harness.in_view("Folder 0"));
}

#[derive(Default)]
struct MultiFiles {
    last: Option<&'static str>,
    picked: BTreeSet<&'static str>,
    changes: u32,
}

impl App for MultiFiles {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let changes = &mut self.changes;
        ui.column().p(10).w(300).children(|ui| {
            ui.tree(&mut self.last).selection(&mut self.picked).children(|tree| {
                let r = tree.item("src", "src").default_open(true).children(|tree| {
                    *changes += u32::from(tree.item("main.rs", "main.rs").show().changed());
                    *changes += u32::from(tree.item("lib.rs", "lib.rs").show().changed());
                });
                *changes += u32::from(r.changed());
                *changes += u32::from(tree.item("Cargo.toml", "Cargo.toml").show().changed());
                *changes += u32::from(tree.item("README.md", "README.md").show().changed());
            });
        });
    }
}

fn click(harness: &mut Harness<MultiFiles>, label: &str, command: bool, shift: bool) {
    harness.hold_command(command);
    harness.hold_shift(shift);
    harness.click(Role::TreeItem, label);
    harness.hold_command(false);
    harness.hold_shift(false);
}

fn picked(harness: &Harness<MultiFiles>) -> Vec<&'static str> {
    harness.app.picked.iter().copied().collect()
}

#[test]
fn multi_select_clicks_toggle_with_command_and_extend_with_shift() {
    // An item no row shows, as in a closed branch, leaves the selection on a click.
    let mut harness = window(MultiFiles {
        picked: ["hidden"].into(),
        ..MultiFiles::default()
    });
    // Display order: src, main.rs, lib.rs, Cargo.toml, README.md.
    click(&mut harness, "main.rs", false, false);
    assert_eq!(
        (picked(&harness), harness.app.last),
        (vec!["main.rs"], Some("main.rs"))
    );

    // Command-click toggles another item on, then off.
    click(&mut harness, "Cargo.toml", true, false);
    assert_eq!(picked(&harness), ["Cargo.toml", "main.rs"]);
    click(&mut harness, "Cargo.toml", true, false);
    assert_eq!(picked(&harness), ["main.rs"]);

    // Shift-click extends from the last non-Shift anchor (Cargo.toml) down to README.md, and
    // replaces the rest.
    harness.app.picked.insert("hidden");
    click(&mut harness, "README.md", false, true);
    assert_eq!(picked(&harness), ["Cargo.toml", "README.md"]);
    // Shift-click above the anchor selects upward from Cargo.toml to src.
    click(&mut harness, "src", false, true);
    assert_eq!(picked(&harness), ["Cargo.toml", "lib.rs", "main.rs", "src"]);
    assert_eq!(
        harness.get(Role::TreeItem, "lib.rs").node.is_selected(),
        Some(true)
    );
    assert_eq!(
        harness.get(Role::TreeItem, "README.md").node.is_selected(),
        Some(false)
    );

    // Plain click collapses back to one item.
    click(&mut harness, "README.md", false, false);
    assert_eq!(
        (picked(&harness), harness.app.last),
        (vec!["README.md"], Some("README.md"))
    );
}

#[test]
fn multi_select_keyboard_extends_selects_all_and_keeps_one_tab_stop() {
    let mut harness = window(MultiFiles::default());
    click(&mut harness, "main.rs", false, false);
    harness.hold_shift(true);
    harness.key(Key::Down);
    harness.key(Key::Down);
    assert_eq!(
        (picked(&harness), harness.app.last),
        (vec!["Cargo.toml", "lib.rs", "main.rs"], Some("Cargo.toml"))
    );
    harness.key(Key::Up);
    assert_eq!(
        (picked(&harness), harness.app.last),
        (vec!["lib.rs", "main.rs"], Some("lib.rs"))
    );
    harness.hold_shift(false);

    // Plain arrow collapses back to one item.
    harness.key(Key::Down);
    assert_eq!(picked(&harness), ["Cargo.toml"]);

    // Command + A selects all visible items; repeating it reports no change.
    harness.key(Key::SelectAll);
    assert_eq!(
        picked(&harness),
        ["Cargo.toml", "README.md", "lib.rs", "main.rs", "src"]
    );
    let changes = harness.app.changes;
    harness.key(Key::SelectAll);
    harness.frame();
    assert_eq!(harness.app.changes, changes);

    // Only one item in the tree stays a Tab stop even with 5 items selected.
    harness.click_at((290.0, 290.0));
    harness.key(Key::Tab);
    let first_focus = harness.focused();
    harness.key(Key::Tab);
    let second_focus = harness.focused();
    assert_eq!(
        first_focus, second_focus,
        "Tab wraps over the single stop instead of stepping through every selected tree item"
    );
}

#[test]
fn multi_select_secondary_click_preserves_existing_selection() {
    let mut harness = window(MultiFiles::default());
    click(&mut harness, "src", false, false);
    click(&mut harness, "lib.rs", false, true);
    assert_eq!(picked(&harness), ["lib.rs", "main.rs", "src"]);

    // Right-clicking an item already inside the selection keeps all three selected.
    harness.secondary_click(Role::TreeItem, "main.rs");
    assert_eq!(picked(&harness), ["lib.rs", "main.rs", "src"]);

    // Right-clicking outside the selection selects only that item.
    harness.secondary_click(Role::TreeItem, "README.md");
    assert_eq!(
        (picked(&harness), harness.app.last),
        (vec!["README.md"], Some("README.md"))
    );
}

#[test]
fn multi_select_reaches_culled_rows_in_a_long_tree() {
    #[derive(Default)]
    struct LongMulti {
        last: Option<(usize, Option<usize>)>,
        picked: BTreeSet<(usize, Option<usize>)>,
    }
    impl App for LongMulti {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.column().p(10).w(300).children(|ui| {
                ui.scroll().h(200).children(|ui| {
                    ui.tree(&mut self.last).selection(&mut self.picked).children(|tree| {
                        for f in 0..40 {
                            tree.item((f, None), format_args!("Folder {f}")).show();
                        }
                    });
                });
            });
        }
    }

    let mut harness = window(LongMulti::default());
    harness.click(Role::TreeItem, "Folder 1");
    harness.hold_shift(true);
    harness.key(Key::End);
    harness.hold_shift(false);
    assert_eq!(harness.app.picked.len(), 39);
    assert!(harness.app.picked.contains(&(1, None)));
    assert!(harness.app.picked.contains(&(39, None)));
    assert!(!harness.app.picked.contains(&(0, None)));

    harness.key(Key::SelectAll);
    assert_eq!(harness.app.picked.len(), 40);
}

/// The app keeps what is expanded, in a tree and in a collapsible section.
#[derive(Default)]
struct Kept {
    selected: Option<u8>,
    folders: BTreeSet<u8>,
    section: bool,
}

impl App for Kept {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let tree = ui.tree(&mut self.selected).expanded(&mut self.folders);
        tree.children(|tree| {
            tree.item(1, "src").children(|tree| {
                tree.item(2, "main.rs").show();
            });
        });
        ui.collapsible("Advanced").open(&mut self.section).children(|ui| {
            ui.text("Port");
        });
    }
}

#[test]
fn the_app_keeps_and_changes_what_is_expanded() {
    let mut harness = window(Kept::default());
    let shows =
        |harness: &Harness<Kept>, role: Role, name: &str| harness.find(role, name).is_some();
    // Right opens the folder, and a click the section.
    harness.key(Key::Tab);
    harness.key(Key::Right);
    harness.click(Role::Button, "Advanced");
    assert_eq!(
        (harness.app.folders.contains(&1), harness.app.section),
        (true, true)
    );
    assert!(shows(&harness, Role::TreeItem, "main.rs") && shows(&harness, Role::Label, "Port"));
    harness.app.folders.clear();
    harness.app.section = false;
    harness.frame();
    harness.frame();
    assert!(!shows(&harness, Role::TreeItem, "main.rs") && !shows(&harness, Role::Label, "Port"));
}

/// A folder in a folder in a folder.
#[derive(Default)]
struct Deep(Option<&'static str>);

impl App for Deep {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.tree(&mut self.0).children(|tree| {
            tree.item("a", "a").children(|tree| {
                tree.item("b", "b").children(|tree| {
                    tree.item("c", "c").show();
                });
            });
        });
    }
}

#[test]
fn a_branch_inside_a_closed_one_is_as_open_as_it_was() {
    let mut harness = window(Deep::default());
    let shown =
        |harness: &Harness<Deep>, label: &str| harness.find(Role::TreeItem, label).is_some();
    let turn = |harness: &mut Harness<Deep>, label: &str, key: Key| {
        harness.click(Role::TreeItem, label);
        harness.key(key);
        harness.frame();
    };
    turn(&mut harness, "a", Key::Right);
    turn(&mut harness, "b", Key::Right);
    assert!(shown(&harness, "c"));
    turn(&mut harness, "a", Key::Left);
    assert!(!shown(&harness, "b"));
    turn(&mut harness, "a", Key::Right);
    assert!(shown(&harness, "c"), "b is open as it was left");
}
