//! Spike S9 option (b): Focal's settings as a separate Slint process.
//!
//! Usage: s9-settings-slint [--close-after <seconds>]
//! Prints "ready <ms>" (time from main() to the first event-loop turn after
//! show) and, on exit, the final values, so the menu-bar shell can measure it.

use std::time::{Duration, Instant};

slint::slint! {
    import { Slider, Switch, ComboBox, SpinBox, Button, GroupBox, TabWidget, CheckBox } from "std-widgets.slint";

    export component Settings inherits Window {
        title: "Focal Settings (spike)";
        preferred-width: 520px;
        preferred-height: 420px;
        in-out property <float> radius: 30;
        in-out property <float> tint: 20;
        in-out property <float> mono: 0;
        in-out property <bool> grain: false;
        in-out property <int> mode: 0;
        in-out property <int> sensitivity: 5;
        callback done();

        TabWidget {
            Tab {
                title: "Look";
                VerticalLayout {
                    padding: 16px; spacing: 12px;
                    HorizontalLayout { spacing: 8px;
                        Text { text: "Mode"; vertical-alignment: center; min-width: 110px; }
                        ComboBox { model: ["Ambient", "Deep"]; current-index <=> root.mode; }
                    }
                    HorizontalLayout { spacing: 8px;
                        Text { text: "Blur radius"; vertical-alignment: center; min-width: 110px; }
                        Slider { minimum: 0.5; maximum: 80; value <=> root.radius; }
                        Text { text: Math.round(root.radius) + " pt"; vertical-alignment: center; min-width: 48px; }
                    }
                    HorizontalLayout { spacing: 8px;
                        Text { text: "Tint"; vertical-alignment: center; min-width: 110px; }
                        Slider { minimum: 0; maximum: 100; value <=> root.tint; }
                        Text { text: Math.round(root.tint) + " %"; vertical-alignment: center; min-width: 48px; }
                    }
                    HorizontalLayout { spacing: 8px;
                        Text { text: "Monochrome"; vertical-alignment: center; min-width: 110px; }
                        Slider { minimum: 0; maximum: 100; value <=> root.mono; }
                        Text { text: Math.round(root.mono) + " %"; vertical-alignment: center; min-width: 48px; }
                    }
                    Switch { text: "Grain"; checked <=> root.grain; }
                    Rectangle {}
                }
            }
            Tab {
                title: "Gestures";
                VerticalLayout {
                    padding: 16px; spacing: 12px;
                    CheckBox { text: "Shake the pointer to toggle"; checked: true; }
                    CheckBox { text: "Shift + shake to peek"; checked: true; }
                    HorizontalLayout { spacing: 8px;
                        Text { text: "Sensitivity"; vertical-alignment: center; min-width: 110px; }
                        SpinBox { minimum: 1; maximum: 10; value <=> root.sensitivity; }
                    }
                    Text { text: root.sensitivity >= 8 ? "8 and above can trigger during normal use." : ""; color: #c77; }
                    Rectangle {}
                }
            }
        }
    }
}

fn main() {
    let t0 = Instant::now();
    let close_after = std::env::args()
        .skip_while(|a| a != "--close-after")
        .nth(1)
        .and_then(|s| s.parse::<f64>().ok());

    let ui = Settings::new().expect("create window");
    ui.show().expect("show");
    slint::Timer::single_shot(Duration::ZERO, move || {
        println!("ready {:.0}", t0.elapsed().as_secs_f64() * 1000.0);
    });
    if let Some(s) = close_after {
        slint::Timer::single_shot(Duration::from_secs_f64(s), || {
            let _ = slint::quit_event_loop();
        });
    }
    slint::run_event_loop_until_quit().expect("event loop");
    println!(
        "values radius={:.1} tint={:.0} mono={:.0} grain={} mode={} sensitivity={}",
        ui.get_radius(), ui.get_tint(), ui.get_mono(), ui.get_grain(), ui.get_mode(), ui.get_sensitivity()
    );
}
