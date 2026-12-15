//! Paragraphs of styled runs: wrapping across runs, links and tags by pointer, keyboard and
//! screen reader, selection and copy, theme colors and right-to-left text.

use crate::common::window;
use cpui::accesskit::{Action, ActionRequest, Node, Role, TreeId};
use cpui::{App, Color, CursorIcon, Key, Style, Theme, Ui};
use cpui_test::Harness;

/// What a link or tag points at.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Plan,
    User(u32),
}

/// The same text as plain text and as runs, in a narrow column, and a message with a link and a
/// tag.
struct Page {
    text: &'static str,
    /// Where the runs of `text` are cut.
    cuts: &'static [usize],
    clicked: Vec<Target>,
    middle_clicked: Vec<Target>,
    disabled: bool,
}

impl Page {
    fn new(text: &'static str, cuts: &'static [usize]) -> Page {
        Page {
            text,
            cuts,
            clicked: Vec::new(),
            middle_clicked: Vec::new(),
            disabled: false,
        }
    }
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(10).w(360)).children(|ui| {
            ui.column().w(120).gap(10).children(|ui| {
                ui.text(self.text).aria_label("plain");
                let (text, cuts) = (self.text, self.cuts);
                ui.rich_text::<()>(|t| {
                    let mut from = 0;
                    for &to in cuts.iter().chain([&text.len()]) {
                        t.text(&text[from..to]);
                        from = to;
                    }
                })
                .aria_label("runs");
            });
            let (key, response) = ui
                .rich_text(|t| {
                    t.text("Assigned to ");
                    t.tag("@alice", Target::User(7));
                    t.text(", see ");
                    t.link("the plan", Target::Plan);
                    t.text(" and run ");
                    t.code("cargo test");
                    t.text(" ");
                    t.bold("now");
                })
                .selectable()
                .disabled(self.disabled)
                .key_with_response();
            if response.clicked() {
                self.clicked.extend(key);
            } else {
                self.middle_clicked.extend(key);
            }
        });
    }
}

const MESSAGE: &str = "Assigned to @alice, see the plan and run cargo test now";

fn bounds(node: &Node) -> (f64, f64, f64, f64) {
    let b = node.bounds().expect("laid out");
    (b.x0, b.y0, b.x1, b.y1)
}

trait PageExt {
    fn link(&self, name: &str) -> Node;
    fn message(&self) -> Node;
    fn copied(&mut self) -> Option<String>;
    fn size_of(&self, name: &str) -> (f64, f64);
}

impl PageExt for Harness<Page> {
    fn link(&self, name: &str) -> Node {
        self.get(Role::Link, name).node
    }

    /// The message: a text node holding the text of all its runs.
    fn message(&self) -> Node {
        self.get(Role::Label, MESSAGE).node
    }

    fn copied(&mut self) -> Option<String> {
        self.key(Key::Copy).clipboard
    }

    /// The size of the paragraph named `name`.
    fn size_of(&self, name: &str) -> (f64, f64) {
        let (x0, y0, x1, y1) = bounds(&self.get(Role::Label, name).node);
        (x1 - x0, y1 - y0)
    }
}

#[test]
fn runs_wrap_as_the_same_plain_text_does() {
    let cases: [(&str, &[usize]); 3] = [
        // Cuts inside words and beside the spaces.
        (
            "Lines break after spaces and nowhere inside a word",
            &[3, 11, 12, 30],
        ),
        ("中文在字与字之间换行，标点不会出现在行首。", &[6, 15, 30]),
        ("Mixed 中文 and English, cut mid word", &[2, 9, 20]),
    ];
    for (text, cuts) in cases {
        let harness = window(Page::new(text, cuts));
        let (plain, runs) = (harness.size_of("plain"), harness.size_of("runs"));
        assert_eq!(plain, runs, "{text}");
        assert!(runs.1 > 30.0, "{text} wraps: {runs:?}");
    }
}

/// Tags with spaces in them near the ends of lines.
struct Tags;

impl App for Tags {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w(150).children(|ui| {
            ui.rich_text(|t| {
                t.text("Ask ");
                t.tag("@ada lovelace", 1);
                t.text(" or ");
                t.tag("@grace hopper", 2);
            });
        });
    }
}

#[test]
fn a_tag_stays_on_one_line() {
    let harness = window(Tags);
    let (_, py0, _, py1) = bounds(&harness.only(Role::Label).node);
    assert!(py1 - py0 > 30.0, "the paragraph wraps");
    for name in ["@ada lovelace", "@grace hopper"] {
        let (x0, y0, x1, y1) = bounds(&harness.get(Role::Link, name).node);
        assert!(y1 - y0 < 30.0, "{name} on one line: {}", y1 - y0);
        assert!(
            x0 >= 0.0 && x1 <= 150.5,
            "{name} inside the column: {x0}–{x1}"
        );
    }
}

#[test]
fn clicking_a_link_or_tag_reports_its_key() {
    let mut harness = window(Page::new("", &[]));
    harness.click(Role::Link, "the plan");
    harness.click(Role::Link, "@alice");
    assert_eq!(harness.app.clicked, [Target::Plan, Target::User(7)]);
    // Text between them is not a link.
    let (_, y0, x1, y1) = bounds(&harness.link("@alice"));
    harness.click_at(((x1 + 3.0) as f32, ((y0 + y1) / 2.0) as f32));
    assert_eq!(harness.app.clicked.len(), 2);
    // The middle button reports the key apart, and takes no focus.
    harness.middle_click_at(harness.get(Role::Link, "the plan").center());
    assert_eq!(harness.app.middle_clicked, [Target::Plan]);
    assert_eq!(harness.app.clicked.len(), 2);
    assert_ne!(
        harness.focused(),
        Some(harness.get(Role::Link, "the plan")),
        "no focus"
    );
}

#[test]
fn a_link_shows_a_hand_and_plain_text_an_i_beam() {
    let mut harness = window(Page::new("", &[]));
    assert_eq!(
        harness.hover(Role::Link, "the plan").cursor,
        CursorIcon::Pointer
    );
    let (x0, y0, _, y1) = bounds(&harness.link("@alice"));
    // On "Assigned to", in a selectable paragraph.
    let text = ((x0 - 20.0) as f32, ((y0 + y1) / 2.0) as f32);
    assert_eq!(harness.move_to(text).cursor, CursorIcon::Text);
}

#[test]
fn tab_reaches_links_and_tags_in_order_and_enter_or_space_activates() {
    let mut harness = window(Page::new("", &[]));
    harness.key(Key::Tab);
    assert_eq!(harness.focused().unwrap().name(), Some("@alice"));
    harness.key(Key::Enter);
    harness.key(Key::Tab);
    harness.key(Key::Space);
    assert_eq!(harness.app.clicked, [Target::User(7), Target::Plan]);
}

#[test]
fn a_screen_reader_sees_one_text_and_each_link() {
    let mut harness = window(Page::new("", &[]));
    let text = &harness.message();
    let links = harness.all(Role::Link);
    let links: Vec<_> = links.iter().filter_map(|link| link.name()).collect();
    assert_eq!(links, ["@alice", "the plan"]);
    // Each link has its own bounds, inside the paragraph's.
    let (px0, py0, px1, py1) = bounds(text);
    let (x0, y0, x1, y1) = bounds(&harness.link("the plan"));
    assert!(px0 <= x0 && x1 <= px1 && py0 <= y0 && y1 <= py1);
    assert!(x1 - x0 < px1 - px0);
    let click = ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: harness.get(Role::Link, "the plan").id,
        data: None,
    };
    assert!(harness.ctx.accessibility_action(click));
    harness.frame();
    assert_eq!(harness.app.clicked, [Target::Plan]);
}

#[test]
fn selecting_across_runs_copies_plain_text() {
    let mut harness = window(Page::new("", &[]));
    let (px0, py0, ..) = bounds(&harness.message());
    // A triple click on plain text selects everything.
    let (x0, y0, _, y1) = bounds(&harness.link("@alice"));
    let on_text = ((x0 - 20.0) as f32, ((y0 + y1) / 2.0) as f32);
    for _ in 0..3 {
        harness.click_at(on_text);
    }
    assert_eq!(harness.copied().as_deref(), Some(MESSAGE));
    // Dragging from the paragraph's start to past its end.
    harness.press_at((px0 as f32 + 1.0, py0 as f32 + 5.0));
    harness.move_to((390.0, 290.0));
    harness.release();
    assert_eq!(harness.copied().as_deref(), Some(MESSAGE));
    assert!(harness.app.clicked.is_empty(), "selecting clicks nothing");
}

#[test]
fn links_and_tags_take_their_colors_from_the_theme() {
    let accent = Color::hex(0xff0000);
    let mut harness = window(Page::new("", &[]));
    let theme = Theme {
        motion: 0.0,
        ..Theme::light().with_accent(accent)
    };
    harness.ctx.set_theme(theme);
    harness.frame();
    let image = harness.snapshot();
    let pixel = |x: f64, y: f64| {
        let p = image.pixels[y as usize * image.width as usize + x as usize];
        Color::hex(p & 0xff_ffff)
    };
    // Some of the link's ink is the accent.
    let (x0, y0, x1, y1) = bounds(&harness.link("the plan"));
    let mut ink =
        (x0 as usize..x1 as usize).flat_map(|x| (y0 as usize..y1 as usize).map(move |y| (x, y)));
    assert!(
        ink.any(|(x, y)| {
            let c = pixel(x as f64, y as f64);
            c.r > 0.9 && c.g < 0.3
        }),
        "the link is drawn in the accent"
    );
    // The tag's room left of its text is the muted color, as on a neutral badge.
    let (x0, y0, _, y1) = bounds(&harness.link("@alice"));
    let room = pixel(x0 + 2.0, (y0 + y1) / 2.0);
    let close = |a: f32, b: f32| (a - b).abs() < 0.02;
    let muted = theme.muted;
    assert!(
        close(room.r, muted.r) && close(room.g, muted.g) && close(room.b, muted.b),
        "{room:?}"
    );
}

#[test]
fn a_disabled_paragraph_has_no_reachable_links() {
    let mut page = Page::new("", &[]);
    page.disabled = true;
    let mut harness = window(page);
    harness.key(Key::Tab);
    harness.key(Key::Enter);
    let plan = harness.link("the plan");
    assert!(plan.is_disabled());
    // Its bounds are its own, not the paragraph's, so the click below lands on the link.
    let (x0, _, x1, _) = bounds(&plan);
    let (px0, _, px1, _) = bounds(&harness.message());
    assert!(x1 - x0 < (px1 - px0) / 3.0, "{x0}–{x1} in {px0}–{px1}");
    harness.click(Role::Link, "the plan");
    assert!(harness.app.clicked.is_empty());
}

/// A link that the app disables while it has focus.
struct Disabling {
    disabled: bool,
    clicked: Option<u8>,
    enter: bool,
}

impl App for Disabling {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let clicked = ui
            .rich_text(|t| {
                t.text("See ");
                t.link("docs", 1);
            })
            .disabled(self.disabled)
            .clicked_key();
        self.clicked = clicked.or(self.clicked);
        self.enter |= ui.key_pressed(Key::Enter);
    }
}

#[test]
fn a_focused_link_disabled_with_its_paragraph_lets_enter_through() {
    let mut harness = window(Disabling {
        disabled: false,
        clicked: None,
        enter: false,
    });
    harness.key(Key::Tab);
    harness.key(Key::Enter);
    assert_eq!(
        (harness.app.clicked, harness.app.enter),
        (Some(1), false),
        "the link takes Enter"
    );
    harness.app = Disabling {
        disabled: true,
        clicked: None,
        enter: false,
    };
    harness.frame();
    harness.key(Key::Enter);
    assert_eq!(
        (harness.app.clicked, harness.app.enter),
        (None, true),
        "as a disabled button does"
    );
}

/// Text that does not fit, ending in a link.
struct Cut {
    width: f32,
    clicked: Option<u8>,
}

impl App for Cut {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).w(self.width)).children(|ui| {
            let clicked = ui
                .rich_text(|t| {
                    t.text("A line much too long to fit in a narrow column, and then ");
                    t.link("hidden", 9);
                })
                .truncate()
                .clicked_key();
            self.clicked = clicked.or(self.clicked);
        });
    }
}

#[test]
fn a_link_cut_off_by_the_ellipsis_cannot_be_reached() {
    let mut harness = window(Cut {
        width: 600.0,
        clicked: None,
    });
    let focused =
        |harness: &Harness<Cut>| harness.focused().and_then(|e| e.name().map(str::to_owned));
    // Shown in full, it is a link like any other.
    harness.key(Key::Tab);
    assert_eq!(focused(&harness).as_deref(), Some("hidden"));
    // Cut off while focused: focus leaves it, and screen readers no longer list it.
    harness.app.width = 200.0;
    harness.frame();
    harness.frame();
    assert_eq!(focused(&harness), None);
    assert!(harness.all(Role::Link).is_empty());
    harness.key(Key::Enter);
    harness.key(Key::Tab);
    harness.key(Key::Enter);
    assert_eq!(focused(&harness), None);
    assert_eq!(harness.app.clicked, None);
}

/// A paragraph taller than its scroll area, with a link on every line.
struct Tall;

const WORDS: [&str; 8] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight",
];

impl App for Tall {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.scroll().w(200).h(60).children(|ui| {
            ui.rich_text(|t| {
                for (i, word) in WORDS.into_iter().enumerate() {
                    t.text("Line ");
                    t.link(word, i);
                    t.text("\n");
                }
            });
        });
    }
}

#[test]
fn tab_scrolls_each_link_of_a_tall_paragraph_into_view() {
    let mut harness = window(Tall);
    for word in WORDS {
        harness.key(Key::Tab);
        harness.frame();
        let link = harness.focused().expect("a link has focus").node;
        assert_eq!(link.label(), Some(word));
        let (_, y0, _, y1) = bounds(&link);
        assert!(y0 >= 0.0 && y1 <= 60.5, "{word} at {y0}–{y1}, in view");
    }
    // Links wholly out of view are skipped, as buttons there are: from the last, Tab wraps to
    // the first link still showing, not to "one", scrolled away above.
    let (_, y1_one, ..) = bounds(&harness.get(Role::Link, "one").node);
    assert!(y1_one < 0.0, "one is out of view");
    harness.key(Key::Tab);
    harness.frame();
    let label = harness.focused().expect("a link has focus").name().unwrap().to_owned();
    assert_ne!(label, "one");
    let (_, y0, _, y1) = bounds(&harness.get(Role::Link, &label).node);
    assert!(y0 >= 0.0 && y1 <= 60.5, "{label} at {y0}–{y1}");
}

/// A right-to-left paragraph with a link in each direction.
struct Hebrew {
    clicked: Option<u8>,
}

impl App for Hebrew {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).w(360)).children(|ui| {
            let clicked = ui
                .rich_text(|t| {
                    t.text("שלום ");
                    t.link("עולם", 1);
                    t.text(" and ");
                    t.link("world", 2);
                })
                .w_fill()
                .selectable()
                .clicked_key();
            self.clicked = clicked.or(self.clicked);
        });
    }
}

#[test]
fn a_right_to_left_paragraph_starts_at_the_right() {
    let mut harness = window(Hebrew { clicked: None });
    let (px0, y0, px1, y1) = bounds(&harness.only(Role::Label).node);
    let (x0, _, x1, _) = bounds(&harness.get(Role::Link, "עולם").node);
    let (wx0, _, wx1, _) = bounds(&harness.get(Role::Link, "world").node);
    // The first word is at the right edge and the Hebrew link left of it; the Latin words come
    // last, leftmost.
    assert!(
        x1 < px1 - 20.0,
        "the link ({x0}–{x1}) is left of the first word"
    );
    assert!(
        wx1 < x0,
        "world ({wx0}–{wx1}) is left of the Hebrew link ({x0}–{x1})"
    );
    assert!(wx0 > px0, "the line ends on the left");
    harness.click_at(harness.get(Role::Link, "עולם").center());
    assert_eq!(harness.app.clicked, Some(1));
    harness.click_at(harness.get(Role::Link, "world").center());
    assert_eq!(harness.app.clicked, Some(2));
    // Dragging from the right edge over the first word selects the logical start.
    let y = ((y0 + y1) / 2.0) as f32;
    harness.press_at((px1 as f32 - 1.0, y));
    harness.move_to((x1 as f32 + 2.0, y));
    harness.release();
    let copied = harness.key(Key::Copy).clipboard.unwrap_or_default();
    assert_eq!(copied.trim_end(), "שלום");
}

/// Edge cases: nothing at all, empty runs, a line break and a truncated line.
struct Edges;

impl App for Edges {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w(160).gap(8).children(|ui| {
            ui.rich_text::<()>(|_| {}).aria_label("nothing");
            ui.rich_text(|t| {
                t.text("");
                t.link("", 1);
                t.bold("first\n");
                t.code("second");
            })
            .selectable()
            .aria_label("lines");
            ui.rich_text::<()>(|t| {
                t.bold("Ada: ");
                t.text("a line much too long to fit in the column");
            })
            .truncate()
            .aria_label("truncated");
        });
    }
}

#[test]
fn empty_runs_line_breaks_and_truncation_lay_out() {
    let mut harness = window(Edges);
    let height = |harness: &Harness<Edges>, name| {
        let (_, y0, _, y1) = bounds(&harness.get(Role::Label, name).node);
        y1 - y0
    };
    let line = height(&harness, "truncated");
    assert!(line > 10.0 && line < 30.0, "one line: {line}");
    assert!(
        height(&harness, "lines") > 1.5 * line,
        "the line break starts a second line"
    );
    let (x0, _, x1, _) = bounds(&harness.get(Role::Label, "truncated").node);
    assert!(x1 - x0 <= 160.5, "{x0}–{x1}");
    // Triple click selects the runs around the line break.
    let (x0, y0, ..) = bounds(&harness.get(Role::Label, "lines").node);
    for _ in 0..3 {
        harness.click_at((x0 as f32 + 4.0, y0 as f32 + 4.0));
    }
    assert_eq!(
        harness.key(Key::Copy).clipboard.as_deref(),
        Some("first\nsecond")
    );
    // A link without text is neither listed nor reached.
    assert!(harness.all(Role::Link).is_empty());
    harness.key(Key::Tab);
    assert_eq!(harness.focused(), None, "nothing has focus");
}
