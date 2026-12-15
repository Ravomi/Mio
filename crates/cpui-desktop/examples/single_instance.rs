//! One window for any number of launches: start it again, with arguments, from another terminal,
//! and the window already open comes forward and lists them.
//!
//! `cargo run -p cpui-desktop --example single_instance -- first.txt`, then the same with other
//! arguments while the window is open.

use cpui::{App, AppControl, Options, Ui, Window};
use cpui_desktop::{Acquired, SingleInstance};

struct Launches {
    instance: SingleInstance,
    /// The arguments of each launch, the first included.
    launches: Vec<String>,
}

impl App for Launches {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w_fill().p(24).gap(10).children(|ui| {
            ui.heading("Launches");
            ui.text("Start this example again, with other arguments.").muted();
            for launch in &self.launches {
                ui.text(launch);
            }
        });
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        self.instance.wake_with(app.waker());
        for activation in self.instance.activations() {
            let args: Vec<_> = activation.args().iter().map(|arg| arg.to_string_lossy()).collect();
            self.launches.push(format!(
                "{} (from {})",
                args.join(" "),
                activation.cwd().display()
            ));
            app.focus_window(Window::MAIN);
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().unwrap_or_default();
    let first = format!("{} (from {})", args.join(" "), cwd.display());
    let instance = match SingleInstance::acquire("io.cpui.example.single-instance") {
        Ok(Acquired::Held(instance)) => instance,
        // The window already open has the arguments.
        Ok(Acquired::Forwarded) => return Ok(()),
        Err(error) => {
            eprintln!("cannot tell whether another instance runs: {error}");
            return Ok(());
        }
    };
    cpui::run(
        Options::new("Single instance"),
        Launches {
            instance,
            launches: vec![first],
        },
    )
}
