use super::{El, Paint, Ui, row};
pub(super) fn body(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    row()
        .key("display-fps-options")
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(display_rate(ui, p, layer, true))
        .child(display_rate(ui, p, layer, false))
}
fn display_rate(ui: &Ui, p: Paint, layer: &mut Vec<El>, compact: bool) -> El {
    let (key, label, current) = if compact {
        ("compact-fps", "1080p", ui.settings.labs.compact_fps)
    } else {
        ("display-fps", "4K", ui.settings.labs.display_fps)
    };
    let mut rates = vec![
        24, 25, 30, 48, 50, 60, 72, 75, 90, 100, 120, 144, 165, 180, 200, 240, 300, 360, 480, 500,
    ];
    if !rates.contains(&current) {
        rates.push(current);
    }
    let selected = rates.iter().position(|v| *v == current).unwrap_or_default();
    let labels = rates.iter().map(|n| format!("{label} / {n} FPS")).collect();
    super::super::general::quiet_select(
        ui,
        p,
        super::super::Menu::Pick(key),
        key.to_owned(),
        &format!("{label} FPS"),
        labels,
        selected,
        move |ui, index| {
            let fps = rates[index];
            ui.update(|s| {
                if compact {
                    s.labs.compact_fps = fps
                } else {
                    s.labs.display_fps = fps
                }
            });
        },
        layer,
    )
}
