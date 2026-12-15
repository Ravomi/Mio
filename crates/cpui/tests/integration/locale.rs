//! Built-in text: English by default, replaceable by preset or entry.

use cpui::{App, Locale, Ui};
use cpui_test::{Harness, Role};

use crate::common::sized;

struct Confirm {
    locale: Option<Locale>,
}

impl App for Confirm {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(locale) = self.locale.take() {
            ui.set_locale(locale);
        }
        ui.open_dialog("discard");
        let _ = ui.alert_dialog("discard", "Discard?").confirmed();
    }
}

fn buttons<A: App>(harness: &Harness<A>) -> Vec<String> {
    let buttons = harness.all(Role::Button);
    let mut labels: Vec<_> = buttons.iter().filter_map(|b| b.name().map(str::to_owned)).collect();
    labels.sort();
    labels
}

#[test]
fn alert_dialog_buttons_follow_the_locale() {
    let mut harness = sized(Confirm { locale: None }, 500.0, 300.0);
    harness.frame();
    assert_eq!(buttons(&harness), ["Cancel", "OK"]);
    harness.app.locale = Some(Locale::zh_cn());
    harness.frame();
    harness.frame();
    assert_eq!(buttons(&harness), ["取消", "确定"]);
    assert_eq!(harness.ctx.locale(), Locale::zh_cn());
}

#[test]
fn single_texts_can_be_replaced() {
    let mut locale = Locale::zh_cn();
    locale.ok = "好";
    let mut harness = sized(Confirm { locale: None }, 500.0, 300.0);
    harness.ctx.set_locale(locale);
    harness.frame();
    assert_eq!(buttons(&harness), ["取消", "好"]);
}

struct Saved;

impl App for Saved {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.toast("已保存").persistent();
    }
}

#[test]
fn the_toast_close_button_is_named_by_the_locale() {
    let mut harness = sized(Saved, 500.0, 300.0);
    assert_eq!(buttons(&harness), ["Close"]);
    harness.ctx.set_locale(Locale::zh_cn());
    harness.frame();
    assert_eq!(buttons(&harness), ["关闭"]);
}

#[test]
fn language_tags_choose_a_built_in_locale() {
    let cases = [
        ("en", Some(Locale::en())),
        ("en-GB", Some(Locale::en())),
        ("zh", Some(Locale::zh_cn())),
        ("zh-CN", Some(Locale::zh_cn())),
        ("zh-Hans-HK", Some(Locale::zh_cn())),
        ("zh-Hant", Some(Locale::zh_tw())),
        ("zh-TW", Some(Locale::zh_tw())),
        ("zh_HK.UTF-8", Some(Locale::zh_tw())),
        ("ja-JP", Some(Locale::ja())),
        ("KO-kr", Some(Locale::ko())),
        ("fr-FR", None),
        ("", None),
    ];
    for (tag, locale) in cases {
        assert_eq!(Locale::for_language(tag), locale, "{tag}");
    }
}

#[test]
fn every_built_in_locale_keeps_the_placeholders_of_its_patterns() {
    for locale in [
        Locale::en(),
        Locale::zh_cn(),
        Locale::zh_tw(),
        Locale::ja(),
        Locale::ko(),
    ] {
        assert!(
            locale.month_heading.contains("{month}") && locale.month_heading.contains("{year}")
        );
        assert!(locale.create.contains("{text}"), "{locale:?}");
    }
}
