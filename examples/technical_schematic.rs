//! Render a synthetic instrument response and channel counts in PNG, SVG, and PDF.

use std::path::PathBuf;

use mplot::prelude::*;

fn main() -> Result<()> {
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("mplot/technical"));
    std::fs::create_dir_all(&output).map_err(|error| Error::Io(error.to_string()))?;

    let time: Vec<f64> = (-10..=250).map(|i| f64::from(i) / 20.0).collect();
    let cases = [
        ("Wideband", 102.0, 0.60, 12.0, LineDash::Solid),
        ("Filtered", 82.0, 1.40, 0.0, LineDash::Dashed),
        ("Low gain", 57.0, 0.85, 3.0, LineDash::Dotted),
    ];

    let channels = [1, 2, 3, 4, 5, 6, 7, 8];
    let labels = [
        "CH 01", "CH 02", "CH 03", "CH 04", "CH 05", "CH 06", "CH 07", "CH 08",
    ];
    let counts = [12, 9, 7, 10, 5, 8, 4, 6];
    let layout = GridSpec::new(1, 3);

    let figure = Figure::builder()
        .theme(Theme::Technical)
        .size(Size::inches(11.4, 4.1))
        .panel(layout.span(0, 0, 1, 2), |p| {
            let signals = cases.map(|(_, level, rise, ring, _)| {
                time.iter()
                    .map(|&t| response(t, level, rise, ring))
                    .collect::<Vec<_>>()
            });
            for (index, (label, _, _, _, _)) in cases.into_iter().enumerate() {
                let signal = &signals[index];
                let lower: Vec<f64> = signal.iter().map(|s| s - 3.0 - 0.035 * s).collect();
                let upper: Vec<f64> = signal.iter().map(|s| s + 3.0 + 0.035 * s).collect();
                p.fill_between(
                    &time,
                    &lower,
                    &upper,
                    FillBetweenStyle::new()
                        .color(Color::TECHNICAL[index])
                        .label(format!("{label} IQR")),
                );
            }
            for (index, (label, _, _, _, dash)) in cases.into_iter().enumerate() {
                p.line(
                    &time,
                    &signals[index],
                    LineStyle::new()
                        .color(Color::TECHNICAL[index])
                        .dash(dash)
                        .width(1.7)
                        .label(label),
                );
            }
            p.axes(
                AxesStyle::new()
                    .title("Step response")
                    .x_label("Time [s]")
                    .y_label("Signal [mV]")
                    .x_range(0.0, 12.0)
                    .y_range(0.0, 120.0)
                    .legend(LegendStyle::show().loc(LegendLoc::LowerRight).ncols(3)),
            );
        })
        .panel(layout.at(0, 2), |p| {
            for (&channel, &count) in channels.iter().zip(&counts) {
                p.barh(
                    &[channel],
                    &[count],
                    BarHStyle::new().height(0.64).edge_width(0.0),
                );
            }
            p.axes(
                AxesStyle::new()
                    .title("Channel activity")
                    .x_label("Detected events")
                    .x_range(0.0, 12.5)
                    .x_tick_format(TickFormat::Integer)
                    .y_range(0.5, 8.5)
                    .y_tick_labels(&channels, &labels)
                    .invert_y(true),
            );
        })
        .build()?;

    for extension in ["png", "svg", "pdf"] {
        figure.save(
            output.join(format!("instrument.{extension}")),
            SaveOptions::new().dpi(300),
        )?;
    }
    println!("Wrote instrument plots to {}", output.display());
    Ok(())
}

fn response(t: f64, level: f64, rise: f64, ring: f64) -> f64 {
    let elapsed = (t - 1.0).max(0.0);
    9.0 + level * (1.0 - (-elapsed / rise).exp())
        + ring * (-elapsed / 2.8).exp() * (elapsed * 5.2).sin()
}
