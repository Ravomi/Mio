//! The size every row shares: in a menu, list, table, tree, sidebar or accordion, a row is the
//! theme's row height. Control heights are checked in `theme`. Lines of one width are as thick
//! wherever they are.

use crate::common::sized;
use cpui::accesskit::Role;
use cpui::{App, Color, Style, TableColumn, Theme, Ui};
use cpui_test::{Harness, Setup};

#[derive(Default)]
struct Page {
    fruit: usize,
    page: usize,
    selected: Option<&'static str>,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(12).w(360)).children(|ui| {
            ui.select(&mut self.fruit, &[(0, "Apple"), (1, "Pear")]).aria_label("Fruit");
            ui.sidebar_item(&mut self.page, 0, "Inbox");
            ui.tree(&mut self.selected).children(|tree| {
                tree.item("src", "src").show();
            });
            ui.collapsible("More").children(|ui| {
                ui.text("Body");
            });
            ui.accordion().children(|a| {
                a.item("Shipping").children(|ui| {
                    ui.text("Body");
                });
            });
            let columns = [TableColumn::new("File")];
            ui.table(&columns, 1).show(|row, _| {
                row.text("a.txt");
            });
        });
    }
}

fn height(harness: &Harness<Page>, role: Role, label: &str) -> f64 {
    harness.get(role, label).node.bounds().unwrap().height()
}

#[test]
fn rows_take_the_row_height() {
    let mut harness = sized(Page::default(), 400.0, 700.0);
    // A table lays out its rows once it knows its height.
    harness.frame();
    let row = f64::from(harness.ctx.theme().row_height);
    assert_eq!(height(&harness, Role::Link, "Inbox"), row);
    assert_eq!(height(&harness, Role::TreeItem, "src"), row);
    assert_eq!(height(&harness, Role::Button, "More"), row);
    assert_eq!(height(&harness, Role::Button, "Shipping"), row);
    let rows: Vec<f64> = (harness.all(Role::Row).iter())
        .map(|row| row.node.bounds().unwrap().height())
        .collect();
    assert_eq!(rows, [row]);
    // The options of an open select.
    harness.click(Role::ComboBox, "Fruit");
    assert_eq!(height(&harness, Role::ListBoxOption, "Pear"), row);
}

#[test]
fn lines_of_one_width_are_as_thick_wherever_they_are() {
    struct Lines;
    impl App for Lines {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let black = Color::hex(0x000000);
            ui.column().gap(3).children(|ui| {
                // Square and rounded borders and separators, each at another height.
                for _ in 0..3 {
                    ui.row().size(60, 9).border(1, black);
                    ui.row().size(60, 12).rounded(4).border(1, black);
                    ui.separator();
                }
            });
        }
    }
    let mut theme = Theme::light();
    theme.border = Color::hex(0x000000);
    for (scale, thick) in [(1.0, 1), (1.25, 1), (1.5, 1), (1.75, 1), (2.0, 2)] {
        let setup = Setup::new().size(100, 120).scale(scale).theme(theme);
        let harness = Harness::with(setup, Lines);
        let image = harness.snapshot();
        let x = (30.0 * scale) as u32;
        let column = (0..image.height).map(|y| image.pixels[(y * image.width + x) as usize]);
        let dark: Vec<bool> = column.map(|p| p & 0xff < 0x80).collect();
        let lines: Vec<usize> = (dark.split(|&harness| !harness))
            .map(<[bool]>::len)
            .filter(|&n| n > 0)
            .collect();
        assert_eq!(lines, [thick; 15], "×{scale}");
    }
}
