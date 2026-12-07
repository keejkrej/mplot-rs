use mplot::prelude::*;
use std::path::PathBuf;

fn output(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("mplot/rendering");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn svg(name: &str, figure: Figure) -> Result<String> {
    let path = output(name);
    figure.save(&path, SaveOptions::new().dpi(100))?;
    Ok(std::fs::read_to_string(path).unwrap())
}

fn attribute<'a>(tag: &'a str, name: &str) -> &'a str {
    tag.split_once(&format!(" {name}=\""))
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

#[test]
fn band_and_legend_swatch_share_opacity() -> Result<()> {
    let figure = Figure::builder()
        .panel(GridPos::new(1, 1, 1), |p| {
            p.fill_between(
                &[0, 1],
                &[0, 0],
                &[1, 1],
                FillBetweenStyle::new()
                    .color(Color::hex("#007C9A"))
                    .alpha(0.24)
                    .label("IQR"),
            )
            .axes(AxesStyle::new().legend(LegendStyle::show()));
        })
        .build()?;
    let svg = svg("band-swatch.svg", figure)?;
    let opacities: Vec<_> = svg
        .lines()
        .filter(|line| line.contains("fill=\"#007C9A\""))
        .map(|line| attribute(line, "opacity"))
        .collect();
    let [band, swatch] = opacities.as_slice() else {
        panic!("expected a band and a legend swatch, got {opacities:?}");
    };
    assert_eq!(band, swatch);
    assert!((band.parse::<f64>().unwrap() - 0.24).abs() < 0.01);
    Ok(())
}

#[test]
fn bands_intersect_axes_at_the_interpolated_boundary() -> Result<()> {
    // At x=0 the sloped edge crosses y=5. Clamping vertices to the
    // drawing area would place the leftmost vertex at y=2 instead.
    for horizontal in [false, true] {
        let render = |name, log_axis, positions: &[f64; 2], lower: &[f64; 2], upper: &[f64; 2]| {
            let figure = Figure::builder()
                .panel(GridPos::new(1, 1, 1), |p| {
                    let style = FillBetweenStyle::new().color(Color::hex("#007C9A"));
                    if horizontal {
                        p.fill_betweenx(positions, lower, upper, style);
                    } else {
                        p.fill_between(positions, lower, upper, style);
                    }
                    let axis = if log_axis {
                        AxesStyle::new().x_scale(Scale::Log).x_range(1., 100.)
                    } else {
                        AxesStyle::new().x_range(0., 10.)
                    };
                    p.axes(axis.y_range(0., 10.));
                })
                .build()?;
            svg(name, figure)
        };
        let vertices = |svg: String| {
            let mut points: Vec<_> = svg
                .lines()
                .find(|tag| tag.starts_with("<polygon") && tag.contains("fill=\"#007C9A\""))
                .map(|tag| attribute(tag, "points"))
                .unwrap()
                .split_whitespace()
                .map(str::to_string)
                .collect();
            points.sort_unstable();
            points.dedup();
            points
        };
        let unclipped = format!("band-input-{horizontal}.svg");
        let clipped = format!("band-reference-{horizontal}.svg");
        assert_eq!(
            vertices(render(&unclipped, false, &[-5., 5.], &[2., 2.], &[2., 8.])?),
            vertices(render(&clipped, false, &[0., 5.], &[2., 2.], &[5., 8.])?),
            "horizontal={horizontal}"
        );
        if !horizontal {
            assert_eq!(
                vertices(render(
                    "band-log-input.svg",
                    true,
                    &[0.1, 10.],
                    &[2., 2.],
                    &[2., 8.]
                )?),
                vertices(render(
                    "band-log-reference.svg",
                    true,
                    &[1., 10.],
                    &[2., 2.],
                    &[5., 8.]
                )?),
                "logarithmic x axis"
            );
        }
    }
    Ok(())
}

#[test]
fn translucent_traces_composite_in_drawing_order() -> Result<()> {
    let path = output("overlapping-traces.png");
    let underlay = Color::hex("#688EAB");
    let first = Color::hex("#DC0A32").with_alpha(0.5);
    let second = Color::hex("#0E7CDC").with_alpha(0.5);
    Figure::builder()
        .panel(GridPos::new(1, 1, 1), |p| {
            p.fill_between(
                &[0, 10],
                &[0, 0],
                &[10, 10],
                FillBetweenStyle::new().color(underlay).alpha(1.0),
            )
            .line(&[1, 9], &[5, 5], LineStyle::new().color(first).width(6.))
            .line(&[3, 7], &[5, 5], LineStyle::new().color(second).width(6.))
            .axes(AxesStyle::new().x_range(0., 10.).y_range(0., 10.));
        })
        .build()?
        .save(&path, SaveOptions::new().dpi(100))?;
    let image = image::open(path).unwrap().to_rgb8();
    let rgb = |color: Color| [color.r, color.g, color.b].map(f64::from);
    let over = |source: Color, dest: [f64; 3]| {
        let alpha = source.alpha_f64();
        std::array::from_fn(|i| alpha * rgb(source)[i] + (1.0 - alpha) * dest[i])
    };
    let single = over(first, rgb(underlay));
    let overlap = over(second, single);
    for expected in [single, overlap] {
        let pixels = image
            .pixels()
            .filter(|actual| {
                actual
                    .0
                    .iter()
                    .zip(expected)
                    .all(|(&a, b)| (f64::from(a) - b).abs() < 2.0)
            })
            .count();
        assert!(
            pixels > 100,
            "expected trace pixels near {expected:?}, got {pixels}"
        );
    }
    Ok(())
}

#[test]
fn outside_legend_reserves_its_title_and_all_rows() -> Result<()> {
    let figure = Figure::builder()
        .panel(GridPos::new(1, 1, 1), |p| {
            for label in ["A", "B", "C", "D"] {
                p.line(&[0, 1], &[0, 1], LineStyle::new().label(label));
            }
            p.axes(
                AxesStyle::new()
                    .title("Panel title")
                    .legend(LegendStyle::show().ncols(2).title("Legend title")),
            );
        })
        .build()?;
    let svg = svg("outside-legend.svg", figure)?;
    let lines: Vec<_> = svg.lines().collect();
    let text_y = |label| {
        let i = lines.iter().position(|line| line.trim() == label).unwrap();
        attribute(lines[i - 1], "y").parse::<i32>().unwrap()
    };
    let legend_y = text_y("Legend title");
    assert!(legend_y >= 12, "legend title is clipped at y={legend_y}");
    assert!(text_y("D") + 12 < text_y("Panel title"));
    Ok(())
}

#[test]
fn crowded_x_tick_labels_get_space() -> Result<()> {
    let labels = [
        "Condition 01",
        "Condition 02",
        "Condition 03",
        "Condition 04",
        "Condition 05",
    ];
    let figure = Figure::builder()
        .size(Size::inches(2.4, 2.0))
        .panel(GridPos::new(1, 1, 1), |p| {
            p.line(&[0, 6], &[0, 1], LineStyle::new()).axes(
                AxesStyle::new()
                    .x_range(0., 6.)
                    .x_tick_labels(&[1, 2, 3, 4, 5], &labels),
            );
        })
        .build()?;
    let svg = svg("crowded-labels.svg", figure)?;
    let drawn = labels.iter().filter(|label| svg.contains(**label)).count();
    assert!((2..labels.len()).contains(&drawn), "drew {drawn} labels");
    Ok(())
}

fn svg_text(svg: &str) -> impl Iterator<Item = (&str, &str)> {
    svg.split("<text").skip(1).map(|element| {
        let (attributes, content) = element.split_once('>').unwrap();
        let label = content.split_once("</text>").unwrap().0.trim();
        (attributes, label)
    })
}

#[test]
fn integer_count_axes_locate_whole_number_ticks() -> Result<()> {
    for (name, bounds, expected) in [
        ("counts.svg", (0.2, 2.2), &["1", "2"][..]),
        ("no-counts.svg", (0.2, 0.8), &[][..]),
    ] {
        let figure = Figure::builder()
            .panel(GridPos::new(1, 1, 1), |p| {
                p.axes(
                    AxesStyle::new()
                        .y_range(bounds.0, bounds.1)
                        .invert_y(true)
                        .y_tick_format(TickFormat::Integer)
                        .hide_x_ticks(true),
                );
            })
            .build()?;
        let svg = svg(name, figure)?;
        let ticks: Vec<_> = svg_text(&svg)
            .filter(|(_, label)| !label.is_empty())
            .map(|(tag, label)| (attribute(tag, "y").parse::<i32>().unwrap(), label))
            .collect();
        assert_eq!(
            ticks.iter().map(|(_, label)| *label).collect::<Vec<_>>(),
            expected
        );
        assert!(ticks.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }
    Ok(())
}

#[test]
fn explicit_tick_labels_keep_their_irregular_positions() -> Result<()> {
    let labels = ["Initial", "Transition", "Final"];
    let figure = Figure::builder()
        .panel(GridPos::new(1, 1, 1), |p| {
            p.axes(
                AxesStyle::new()
                    .x_range(0.0, 10.0)
                    .x_tick_labels(&[0.7, 2.9, 9.3], &labels)
                    .x_tick_format(TickFormat::Integer),
            );
        })
        .build()?;
    let svg = svg("irregular-ticks.svg", figure)?;
    let positions: Vec<_> = svg_text(&svg)
        .filter(|(_, label)| labels.contains(label))
        .map(|(tag, _)| attribute(tag, "x").parse::<i32>().unwrap())
        .collect();
    let [first, middle, last] = positions.as_slice() else {
        panic!("expected three explicit ticks, got {positions:?}");
    };
    let ratio = f64::from(middle - first) / f64::from(last - first);
    assert!((ratio - 2.2 / 8.6).abs() < 0.01);
    Ok(())
}

#[test]
fn technical_theme_restarts_the_cycle_and_respects_explicit_colors() -> Result<()> {
    let figure = Figure::builder()
        .theme(Theme::Technical)
        .size(Size::inches(9.0, 4.0))
        .panel(GridPos::new(1, 2, 1), |p| {
            p.line(&[0, 1], &[0, 1], LineStyle::new().color(Color::TABLEAU[0]));
            for _ in 0..=Color::TECHNICAL.len() {
                p.line(&[0, 1], &[0, 1], LineStyle::new());
            }
        })
        .panel(GridPos::new(1, 2, 2), |p| {
            p.bar(&[0.0, 1.0], &[1.0, 2.0], BarStyle::new())
                .fill_between(&[0, 1], &[0, 0], &[1, 1], FillBetweenStyle::new())
                .axes(AxesStyle::new().grid(false));
        })
        .build()?;
    let svg = svg("technical-cycle.svg", figure)?;
    let paths: Vec<_> = svg
        .lines()
        .filter(|line| line.starts_with("<polyline "))
        .collect();
    let stroke_count = |hex| {
        let needle = format!("stroke=\"{hex}\"");
        paths.iter().filter(|line| line.contains(&needle)).count()
    };
    assert_eq!(stroke_count("#1F77B4"), 1);
    assert_eq!(stroke_count("#007C9A"), 2);
    for hex in [
        "#A86400", "#BA3F2B", "#007A64", "#4056A6", "#64751D", "#9B426B", "#4D687C",
    ] {
        assert_eq!(stroke_count(hex), 1, "cycle entry {hex}");
    }
    assert!(svg
        .lines()
        .any(|tag| tag.starts_with("<rect ") && tag.contains("fill=\"#007C9A\"")));
    let band = svg
        .lines()
        .find(|tag| tag.starts_with("<polygon ") && tag.contains("fill=\"#A86400\""))
        .unwrap();
    assert!((attribute(band, "opacity").parse::<f64>().unwrap() - 0.24).abs() < 0.01);
    assert!(svg.contains("fill=\"#F4F7FA\""));
    assert!(svg.contains("fill=\"#FBFDFF\""));
    assert!(svg.contains("stroke=\"#1B2A41\""));
    assert!(svg
        .lines()
        .any(|tag| tag.contains("stroke=\"#56718D\"") && attribute(tag, "opacity") == "0.2"));
    Ok(())
}

#[test]
fn horizontal_bars_keep_rgba_faces_and_honor_zero_edge_width() -> Result<()> {
    let figure = Figure::builder()
        .panel(GridPos::new(1, 1, 1), |p| {
            p.barh(
                &[1],
                &[2],
                BarHStyle::new()
                    .color(Color::hex("#007C9A").with_alpha(0.5))
                    .edge_width(0.0),
            );
        })
        .build()?;
    let svg = svg("edge-free-bar.svg", figure)?;
    let fill = svg
        .lines()
        .find(|tag| tag.starts_with("<rect ") && tag.contains("fill=\"#007C9A\""))
        .unwrap();
    assert!((attribute(fill, "opacity").parse::<f64>().unwrap() - 0.5).abs() < 0.01);
    assert!(!svg
        .lines()
        .any(|tag| tag.starts_with("<rect ") && tag.contains("stroke=\"#000000\"")));
    Ok(())
}
