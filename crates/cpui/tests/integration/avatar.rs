//! Avatars: the name for assistive technology, sizes, and groups that overlap and count.

use crate::common::{sized, window};
use cpui::accesskit::Role;
use cpui::{App, Bitmap, Style, Ui};
use cpui_test::Harness;

struct Page {
    photo: Bitmap,
    max: usize,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(12)).children(|ui| {
            ui.avatar("Ada Lovelace").image(&self.photo);
            ui.avatar("Solo").large();
            ui.avatar_group().max(self.max).children(|ui| {
                for name in ["One A", "Two B", "Three C", "Four D", "Five E"] {
                    ui.avatar(name);
                }
            });
        });
    }
}

fn page(max: usize) -> Harness<Page> {
    let photo = Bitmap::from_rgba(8, 4, vec![200_u8; 8 * 4 * 4]).unwrap();
    window(Page { photo, max })
}

fn avatars(harness: &Harness<Page>) -> Vec<(String, f64, f64)> {
    let seen = harness.all(Role::Image).into_iter().map(|image| {
        let b = image.node.bounds().unwrap();
        (image.name().unwrap_or_default().to_owned(), b.x0, b.width())
    });
    seen.collect()
}

#[test]
fn an_avatar_is_named_and_as_large_as_asked() {
    let harness = page(usize::MAX);
    let all = avatars(&harness);
    assert_eq!(all[0].0, "Ada Lovelace");
    assert_eq!(all[0].2, 32.0, "as high as a control");
    assert_eq!((all[1].0.as_str(), all[1].2), ("Solo", 40.0));
}

#[test]
fn a_group_overlaps_and_counts_what_it_does_not_show() {
    let harness = page(usize::MAX);
    let group = &avatars(&harness)[2..];
    assert_eq!(group.len(), 5);
    // Each starts before the one before it ends.
    assert!(group.windows(2).all(|pair| pair[1].1 < pair[0].1 + pair[0].2));

    let harness = page(3);
    let group = &avatars(&harness)[2..];
    let names: Vec<_> = group.iter().map(|(name, ..)| name.as_str()).collect();
    assert_eq!(names, ["One A", "Two B", "Three C"]);
    let texts: Vec<_> = (harness.all(Role::Label).iter())
        .filter_map(|text| text.name().map(str::to_owned))
        .collect();
    assert!(texts.iter().any(|text| text == "+2"), "{texts:?}");
    assert!(
        texts.iter().any(|text| text == "OA"),
        "the initials, in capitals: {texts:?}"
    );
}

/// Initials of each name, as shown.
fn shown_initials(names: &'static [&'static str]) -> Vec<String> {
    struct Names(&'static [&'static str]);
    impl App for Names {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.row().gap(4).children(|ui| {
                for name in self.0 {
                    ui.avatar(name).size(48);
                }
            });
        }
    }
    let harness = sized(Names(names), 600.0, 100.0);
    let texts = harness.all(Role::Label);
    texts.iter().filter_map(|text| text.name().map(str::to_owned)).collect()
}

#[test]
fn one_word_chinese_and_korean_names_show_the_given_name() {
    let names = &[
        "张伟",
        "王小明",
        "欧阳娜娜",
        "伟",
        "김민수",
        "grace hopper",
        "Ada",
        "山田 太郎",
    ];
    assert_eq!(
        shown_initials(names),
        ["张伟", "小明", "娜娜", "伟", "민수", "GH", "A", "山太"]
    );
}

#[test]
fn small_avatars_in_a_group_overlap_by_their_own_size() {
    struct Small;
    impl App for Small {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.avatar_group().children(|ui| {
                ui.avatar("One A").size(16);
                ui.avatar("Two B").size(16);
            });
        }
    }
    let harness = window(Small);
    let images = harness.all(Role::Image);
    let bounds = |n: usize| images[n].node.bounds().unwrap();
    let (first, second) = (bounds(0), bounds(1));
    // Ringed discs 16 + 2 × 2 across, each covering a quarter of 16 of the one before.
    assert_eq!(first.width(), 20.0);
    assert_eq!(second.x0 - first.x0, 16.0);
}
