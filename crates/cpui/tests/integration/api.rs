//! API ergonomics: stable ids, keys, canvas recording and widget sizes.

use cpui::{Align, App, Color, Font, Rect, Sizing, Style, Theme, Ui};
use cpui_test::{Harness, Role};

use crate::common::{sized, window};

/// Runs `app` in the 600 × 400 window these tests are written for.
fn large<A: App>(app: A) -> Harness<A> {
    sized(app, 600.0, 400.0)
}

#[derive(Default)]
struct Hint {
    show_hint: bool,
    name: String,
}

impl App for Hint {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if self.show_hint {
            ui.text("提示：名字不能为空");
        }
        ui.text_input(&mut self.name).placeholder("名字");
        ui.text("在输入框后面的文字");
    }
}

#[test]
fn conditional_label_does_not_move_focus_off_the_input() {
    let mut harness = large(Hint::default());
    harness.frame();
    harness.frame();
    let at = harness.only(Role::TextInput).center();
    harness.click_at(at);
    harness.type_text("张");

    // Ids counted per kind survive the extra text.
    harness.app.show_hint = true;
    let out = harness.type_text("三");
    assert!(out.ime);
    assert_eq!(harness.app.name, "张三");
}

struct Todos {
    items: Vec<(u32, String)>,
}

impl App for Todos {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        for (key, text) in &mut self.items {
            ui.key(*key, |ui| {
                ui.text_input(text).placeholder("待办");
            });
        }
    }
}

#[test]
fn keyed_items_keep_focus_when_reordered() {
    let mut harness = large(Todos {
        items: vec![(1, "买菜".into()), (2, "写代码".into())],
    });
    harness.frame();
    harness.frame();
    harness.click_at(harness.all(Role::TextInput)[1].center());

    // Focus follows the keyed item.
    harness.app.items.swap(0, 1);
    harness.type_text("！");
    assert_eq!(harness.app.items[0], (2, "写代码！".into()));
    assert_eq!(harness.app.items[1], (1, "买菜".into()));
}

struct Chart {
    value: f32,
    sizes: Vec<(f32, f32)>,
}

impl App for Chart {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).w_fill()).children(|ui| {
            let value = self.value;
            let sizes = &mut self.sizes;
            ui.canvas(Sizing::FILL, 100).paint(|p| {
                sizes.push(p.size());
                let (w, h) = p.size();
                p.rect(Rect::new(0.0, 0.0, w, h), Color::hex(0x101418));
                p.rect(Rect::new(0.0, 0.0, w * value, h), Color::hex(0x00ff00));
                p.text(
                    Font::ui(14.0),
                    (4.0, 4.0),
                    format_args!("{:.0}%", value * 100.0),
                    Color::hex(0xffffff),
                );
                p.opaque();
            });
        });
    }
}

#[test]
fn canvas_records_draws_and_skips_unchanged_frames() {
    let mut harness = large(Chart {
        value: 0.5,
        sizes: Vec::new(),
    });

    // The first presented frame already uses real sizes.
    assert!(!harness.output().repaint);
    assert_eq!(harness.app.sizes, vec![(0.0, 0.0), (560.0, 100.0)]);

    let image = harness.snapshot();
    let px = |x: u32, y: u32| image.pixels[(y * image.width + x) as usize] & 0x00ff_ffff;
    assert_eq!(px(150, 100), 0x00ff00);
    assert_eq!(px(450, 100), 0x101418);

    assert_eq!(harness.frame().damaged, 0.0);
    harness.app.value = 0.8;
    let changed = harness.frame();
    assert!(
        changed.damaged > 0.0 && changed.damaged < 600.0 * 400.0 * 0.4,
        "{}",
        changed.damaged
    );
    let image = harness.snapshot();
    assert_eq!(
        image.pixels[(100 * image.width + 450) as usize] & 0x00ff_ffff,
        0x00ff00
    );
}

#[test]
fn a_faded_opaque_canvas_blends_over_the_background() {
    struct Faded {
        opacity: f32,
        opaque: bool,
    }
    impl App for Faded {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let opaque = self.opaque;
            ui.column().opacity(self.opacity).children(|ui| {
                ui.canvas(100, 100).paint(|p| {
                    p.rect(Rect::new(0.0, 0.0, 100.0, 100.0), Color::hex(0xff0000));
                    if opaque {
                        p.opaque();
                    }
                });
            });
        }
    }

    let draw =
        |opacity: f32, opaque: bool| large(Faded { opacity, opaque }).snapshot().pixels.clone();
    // Faded or hidden, it draws as a canvas that is not opaque.
    for opacity in [0.0, 0.5] {
        assert!(
            draw(opacity, true) == draw(opacity, false),
            "opacity {opacity}"
        );
    }
}

struct Paragraph {
    wrap: bool,
    after: Rect,
}

impl App for Paragraph {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().w(200).gap(4)).children(|ui| {
            let text =
                "CPU 渲染的立即模式 UI 框架：不创建 GPU 上下文，常驻内存更少，中文排版一流。";
            if self.wrap {
                ui.text(text);
            } else {
                ui.text(text).truncate();
            }
            self.after = ui.button("之后").response().rect();
        });
    }
}

#[test]
fn long_labels_wrap_to_their_container() {
    let mut y = [0.0; 2];
    for (k, wrap) in [false, true].into_iter().enumerate() {
        let mut harness = large(Paragraph {
            wrap,
            after: Rect::new(0.0, 0.0, 0.0, 0.0),
        });
        harness.frame();
        harness.frame();
        y[k] = harness.app.after.y;
    }
    // Wraps to at least three lines.
    let line = Theme::light().font_size * 1.5;
    assert!(
        y[1] >= y[0] + 2.0 * line,
        "before wrapping {}, after wrapping {}",
        y[0],
        y[1]
    );
}

struct LongRow {
    button: Rect,
}

impl App for LongRow {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let text = "第 1 行：CPU 合成，只画看得见的部分，其余的一概不画";
        ui.list(1).row_height(30.0).style(Style::column().w(200).h(120)).show(|ui, _| {
            ui.text(text);
            self.button = ui.button("选中").response().rect();
        });
    }
}

#[test]
fn list_rows_keep_text_on_one_line_with_an_ellipsis() {
    let mut harness = large(LongRow {
        button: Rect::new(0.0, 0.0, 0.0, 0.0),
    });
    harness.frame();
    harness.frame();
    assert!(
        harness.app.button.x + harness.app.button.w <= 200.5,
        "button pushed out of the row: {:?}",
        harness.app.button
    );
    let image = harness.snapshot();
    let px = |x: usize, y: usize| image.pixels[y * image.width as usize + x];
    let background = px(590, 390);
    let spilled = (32..120).any(|y| (0..200).any(|x| px(x, y) != background));
    assert!(!spilled, "text spilled out of the fixed-height row");
    let text_right = harness.app.button.x as usize;
    let ends_near_button =
        (0..30).any(|y| (text_right - 20..text_right).any(|x| px(x, y) != background));
    assert!(
        ends_near_button,
        "truncated text should reach the button (ellipsis)"
    );
}

struct Spaced;

const LONG: &str = "每一行都是三十像素高，换行以后也一样。";

impl App for Spaced {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w(200).line_height(30).children(|ui| {
            ui.text("一行");
            ui.text(LONG);
            ui.rich_text::<()>(|t| {
                t.text("运行 ");
                t.code("cargo test");
            });
            ui.text("自己的").line_height(12);
            ui.heading("标题一");
            ui.sidebar_label("分组一");
        });
        ui.heading("标题二");
        ui.sidebar_label("分组二");
    }
}

#[test]
fn a_line_height_sets_the_height_of_each_line() {
    let mut harness = window(Spaced);
    harness.frame();
    // Text takes no pointer, so read heights from the accessibility tree.
    let tall = |role: Role, text: &str| f64::from(harness.get(role, text).rect().h);
    let height = |text: &str| tall(Role::Label, text);
    let heights = [height("一行"), height("运行 cargo test"), height("自己的")];
    assert_eq!(heights, [30.0, 30.0, 12.0]);
    let wrapped = height(LONG);
    assert!(wrapped >= 60.0 && wrapped % 30.0 == 0.0, "{wrapped}");
    // Headings and the text of built-in widgets keep their own.
    assert_eq!(tall(Role::Heading, "标题一"), tall(Role::Heading, "标题二"));
    assert_eq!(height("分组一"), height("分组二"));
}

struct Clamped;

const BODY: &str = "这条消息很长，会换成好几行，但最多只显示两行，其余的部分以省略号结尾。";

impl App for Clamped {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w(160).children(|ui| {
            ui.text(BODY).line_height(20).line_clamp(2);
            let rich = ui.rich_text::<()>(|t| {
                t.bold("通知：");
                t.text(BODY);
            });
            rich.line_height(20).line_clamp(2);
        });
    }
}

#[test]
fn a_line_clamp_keeps_text_to_its_lines() {
    let mut harness = window(Clamped);
    harness.frame();
    // Text takes no pointer, so read heights from the accessibility tree.
    let height = |text: &str| f64::from(harness.get(Role::Label, text).rect().h);
    assert_eq!(
        [height(BODY), height(&format!("通知：{BODY}"))],
        [40.0, 40.0]
    );
}

struct Aligned(Align);

impl App for Aligned {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().w(200)).children(|ui| {
            ui.text("对齐的段落会按行对齐：最后一行比较短。").text_align(self.0);
        });
    }
}

#[test]
fn wrapped_lines_follow_the_text_alignment() {
    // The leftmost inked x of the last line.
    let last_line_start = |align: Align| {
        let mut harness = large(Aligned(align));
        harness.frame();
        let image = harness.snapshot();
        let (w, bg) = (image.width as usize, image.pixels[0]);
        let inked = |y: usize| (0..w).find(|&x| image.pixels[y * w + x] != bg);
        let last = (0..image.height as usize).rev().find(|&y| inked(y).is_some());
        inked(last.unwrap()).unwrap()
    };
    let (start, center, end) = (
        last_line_start(Align::Start),
        last_line_start(Align::Center),
        last_line_start(Align::End),
    );
    assert!(start < center && center < end, "{start} {center} {end}");
}
