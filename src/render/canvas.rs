use std::collections::BTreeMap;

use plotters::chart::ChartBuilder;
use plotters::coord::ranged1d::{BoldPoints, Ranged};
use plotters::coord::Shift;
use plotters::element::PathElement;
use plotters::prelude::*;
use plotters::style::text_anchor::{HPos, Pos, VPos};
use plotters::style::{FontDesc, FontTransform, IntoFont, RGBColor, ShapeStyle, TextStyle};

use crate::axes::{data_bounds, tick_plan, view_limits, AxisTicks, PanelScales};
use crate::colormap::{Colormap, Normalize};
use crate::gridspec::SubplotSlot;
use crate::panel::{TickLabelRotation, TickLabels};
use crate::render::axis::{AxisCoord, Chart};
use crate::render::layout::{pad_inches_px, panel_rect_for_slot};
use crate::render::legend::{collect_entries, draw_legend, legend_reserve_px};
use crate::render::model::{CompiledFigure, CompiledPanel, CompiledSeries};
use crate::render::mpl_style::{
    chart_margin_px, label_area_bottom_px, label_area_left_px, pt_to_px, stroke_width_px,
    tick_size_px, title_pad_px, MPL_FONT,
};
use crate::render::primitives::{draw_colorbar, draw_series, ClipRect};
use crate::theme::{Theme, ThemeStyle};

pub fn figure_dimensions(figure: &CompiledFigure) -> Result<(u32, u32, u32), &'static str> {
    let pad_px = pad_inches_px(figure.save_pad_inches, figure.dpi);
    let width_px = (figure.width_in * figure.dpi as f64).round() as u32 + 2 * pad_px;
    let height_px = (figure.height_in * figure.dpi as f64).round() as u32 + 2 * pad_px;
    if width_px <= 2 * pad_px || height_px <= 2 * pad_px {
        return Err("figure size must be positive");
    }
    Ok((width_px, height_px, pad_px))
}

pub fn render_figure<DB: DrawingBackend>(
    figure: &CompiledFigure,
    root: &DrawingArea<DB, Shift>,
) -> Result<(), &'static str> {
    if figure.panels.is_empty() {
        return Err("figure has no panels");
    }

    let paper = figure.theme.style().paper.to_rgb();
    root.fill(&paper)
        .map_err(|_| "failed to initialize canvas")?;

    let (width_px, height_px, pad_px) = figure_dimensions(figure)?;
    let inner_w = width_px - 2 * pad_px;
    let inner_h = height_px - 2 * pad_px;
    let canvas = root.margin(pad_px, pad_px, pad_px, pad_px);

    if uses_slot_layout(figure) {
        for panel in &figure.panels {
            if panel.hide_axes && panel.series.is_empty() {
                continue;
            }
            let slot = slot_from_panel(panel);
            let rect = panel_rect_for_slot(
                inner_w,
                inner_h,
                &slot,
                figure.h_gap,
                figure.v_gap,
                figure.save_tight,
                figure.constrained_layout,
            );
            // plotters::DrawingArea::margin is (top, bottom, left, right).
            let area = canvas.margin(
                rect.y,
                inner_h.saturating_sub(rect.y + rect.height),
                rect.x,
                inner_w.saturating_sub(rect.x + rect.width),
            );
            area.fill(&paper).map_err(|_| "failed to clear subplot")?;
            draw_panel_in_area(figure, panel, &area)?;
        }
    } else {
        for panel in &figure.panels {
            if panel.hide_axes && panel.series.is_empty() {
                continue;
            }
            draw_panel_in_area(figure, panel, &canvas)?;
        }
    }

    Ok(())
}

fn uses_slot_layout(figure: &CompiledFigure) -> bool {
    if figure.panels.len() > 1 {
        return true;
    }
    figure.panels.first().is_some_and(|panel| {
        panel.grid_rows > 1 || panel.grid_cols > 1 || panel.rowspan > 1 || panel.colspan > 1
    })
}

fn slot_from_panel(panel: &CompiledPanel) -> SubplotSlot {
    SubplotSlot::from_parts(
        panel.grid_rows,
        panel.grid_cols,
        panel.row,
        panel.col,
        panel.rowspan,
        panel.colspan,
    )
}

/// How many tick marks plotters should emit.
///
/// Blank labels are the shared spine of a joint histogram (`tick_params`
/// with the labels and marks turned off). `hide_*_ticks` drops the count
/// axis marks without shrinking the gutter that keeps the panels aligned.
fn tick_mark_count(hide: bool, ticks: Option<&TickLabels>, fallback: usize) -> usize {
    if hide || tick_labels_are_blank(ticks) {
        0
    } else {
        fallback
    }
}

fn tick_labels_are_blank(ticks: Option<&TickLabels>) -> bool {
    match ticks {
        Some(ticks) => ticks.labels().iter().all(|label| label.trim().is_empty()),
        None => false,
    }
}

/// True when this side has neither an axis title nor any visible tick text.
fn axis_text_is_blank(title: Option<&str>, ticks: Option<&TickLabels>) -> bool {
    if title.is_some_and(|text| !text.trim().is_empty()) {
        return false;
    }
    match ticks {
        Some(ticks) => ticks.labels().iter().all(|label| label.trim().is_empty()),
        // Automatic ticks still need a gutter.
        None => false,
    }
}

fn draw_panel_in_area<DB: DrawingBackend>(
    figure: &CompiledFigure,
    panel: &CompiledPanel,
    area: &DrawingArea<DB, Shift>,
) -> Result<(), &'static str> {
    if panel.hide_axes {
        return Ok(());
    }

    let (area_width_px, area_height_px) = area.dim_in_pixel();
    let inset_frac = panel.layout.right_inset_frac;
    let bar_px = (area_width_px as f64 * inset_frac).round() as u32;
    // Leave a right inset for the colorbar: margin(top, bottom, left, right).
    let plot_area = if bar_px > 0 {
        area.margin(0, 0, 0, bar_px)
    } else {
        area.margin(0, 0, 0, 0)
    };

    let scales = PanelScales::from_panel(panel);
    let data = data_bounds(panel);
    let view = view_limits(panel, data);
    let (xmin, xmax) = view.x;
    let (ymin, ymax) = view.y;
    let mut ticks = tick_plan(panel, view);

    let label_px = pt_to_px(figure.label_fontsize, figure.dpi);
    let tick_px = pt_to_px(figure.tick_fontsize, figure.dpi);
    let title_px = pt_to_px(figure.title_fontsize, figure.dpi);
    let tick_mark = tick_size_px(figure.dpi);
    let theme = figure.theme.style();
    let x_count = tick_mark_count(panel.hide_x_ticks, panel.ticks_x.as_ref(), ticks.x.count);
    let y_count = tick_mark_count(panel.hide_y_ticks, panel.ticks_y.as_ref(), ticks.y.count);
    let x_coord = AxisCoord::new(xmin..xmax, ticks.x.positions.take());
    let y_coord = AxisCoord::new(ymin..ymax, ticks.y.positions.take());
    let tick_font = (MPL_FONT, tick_px as i32).into_font();
    let x_ticks = measure_ticks(&x_coord, &ticks.x, x_count, &tick_font);
    let y_ticks = measure_ticks(&y_coord, &ticks.y, y_count, &tick_font);

    // Cap label gutters so multi-panel + large fonts keep a usable axes region
    // (matplotlib tight_layout does this globally; we approximate per cell).
    let max_left = (area_width_px as f64 * 0.28).round().max(24.0) as u32;
    let max_bottom = (area_height_px as f64 * 0.42).round().max(24.0) as u32;
    let max_title = (area_height_px as f64 * 0.18).round().max(12.0) as i32;
    let mut label_left = label_area_left_px(figure.tick_fontsize, figure.dpi);
    if let Some(max_width) = y_ticks.iter().map(|tick| tick.width).max() {
        let caption_width = if panel.ylabel.is_some() {
            label_px
        } else {
            0.0
        };
        let needed = max_width as f64 + (tick_mark * 2) as f64 + caption_width;
        label_left = label_left.max(needed.ceil() as u32);
    }
    label_left = label_left.min(max_left);
    let mut label_bottom =
        label_area_bottom_px(figure.label_fontsize, figure.tick_fontsize, figure.dpi);
    let rotation = panel.x_tick_label_rotation;
    if let Some(degrees) = rotation.degrees() {
        let rad = f64::from(degrees).to_radians();
        let rotated_height = x_ticks
            .iter()
            .map(|tick| {
                f64::from(tick.width) * rad.sin().abs() + f64::from(tick.height) * rad.cos().abs()
            })
            .fold(0.0, f64::max);
        let needed = rotated_height + label_px * 1.2 + f64::from(tick_mark * 2);
        label_bottom = label_bottom.max(needed.ceil() as u32);
    }
    let mut label_bottom = label_bottom.min(max_bottom);
    // Outer chart margin: keep small so gutters dominate spacing, not double-padding.
    let chart_margin = chart_margin_px(figure.dpi).max(2);
    // A shared spine (joint histogram) has no title and blank tick labels.
    // The default gutter is sized for a 17 pt axis title, which crushes the
    // bars. Matplotlib's divider pad is the only gap, so drop that gutter
    // and the outer chart margin on the blank side.
    let tight_margin = 2i32;
    let mut margin_bottom = chart_margin;
    let mut margin_left = chart_margin;
    if axis_text_is_blank(panel.xlabel.as_deref(), panel.ticks_x.as_ref()) {
        label_bottom = 0;
        margin_bottom = tight_margin;
    }
    if axis_text_is_blank(panel.ylabel.as_deref(), panel.ticks_y.as_ref()) {
        label_left = 0;
        margin_left = tight_margin;
    }
    // Matplotlib: title sits above the Axes box with axes.titlepad — reserve
    // vertical room only when a title is set. Do not use plotters `.caption`
    // (that centers on the full panel cell, including y-tick gutters).
    let has_title = panel.title.as_ref().is_some_and(|title| !title.is_empty());
    let title_band = if has_title {
        title_pad_px(figure.title_fontsize, theme.title_pad, figure.dpi).min(max_title)
    } else {
        0
    };
    // Use the available axes width to reserve space for an outside-top legend.
    let legend_entries = if panel.show_legend {
        collect_entries(&panel.series)
    } else {
        Vec::new()
    };
    let plot_width = plot_area.dim_in_pixel().0 as i32;
    let initial_axes_width = (plot_width - label_left as i32 - margin_left - tight_margin).max(1);
    let right_overhang = x_ticks
        .iter()
        .map(|tick| {
            let position = x_coord.map(&tick.value, (0, initial_axes_width - 1));
            position + tick.x_offsets(rotation).1 - initial_axes_width + tight_margin
        })
        .max()
        .unwrap_or(0)
        .clamp(0, plot_width / 5);
    let margin_right = tight_margin + right_overhang;
    let legend_width = (initial_axes_width - right_overhang).max(1);
    let is_outside_top = panel.legend_style.loc == crate::panel::LegendLoc::OutsideTop;
    let legend_gap = if legend_entries.is_empty() || !is_outside_top {
        0
    } else {
        legend_reserve_px(
            legend_width,
            tick_px as i32,
            &legend_entries,
            &panel.legend_style,
        )
    };

    let margin_top = if has_title || legend_gap > 0 {
        chart_margin
    } else {
        tight_margin
    };
    let top_gutter = margin_top + title_band + legend_gap;
    if plot_width <= margin_left + margin_right + label_left as i32
        || area_height_px as i32 <= top_gutter + margin_bottom + label_bottom as i32
    {
        return Err("subplot is too small for its labels and legend");
    }
    let mut chart = ChartBuilder::on(&plot_area)
        .margin_top(top_gutter)
        .margin_bottom(margin_bottom)
        .margin_left(margin_left)
        .margin_right(margin_right)
        .set_label_area_size(LabelAreaPosition::Left, label_left)
        .set_label_area_size(LabelAreaPosition::Bottom, label_bottom)
        .build_cartesian_2d(x_coord, y_coord)
        .map_err(|_| "failed to build chart")?;
    if theme.axes != theme.paper {
        chart
            .plotting_area()
            .strip_coord_spec()
            .fill(&theme.axes.to_rgba())
            .map_err(|_| "failed to color axes background")?;
    }

    let min_gap = (tick_px * 0.25).ceil() as i32;
    let x_labels = spaced_labels(&x_ticks, min_gap, |tick| {
        let (position, _) = chart.backend_coord(&(tick.value, ymin));
        let (left, right) = tick.x_offsets(rotation);
        (position + left, position + right)
    });
    let y_labels = spaced_labels(&y_ticks, min_gap, |tick| {
        let (_, position) = chart.backend_coord(&(xmin, tick.value));
        (position - tick.height / 2, position + tick.height / 2)
    });
    let custom_x_rotation = rotation.needs_custom_draw();
    let x_formatter = |value: &f64| {
        if custom_x_rotation {
            return String::new();
        }
        x_labels
            .get(&value.to_bits())
            .copied()
            .unwrap_or_default()
            .to_owned()
    };
    let y_formatter = |value: &f64| {
        y_labels
            .get(&value.to_bits())
            .copied()
            .unwrap_or_default()
            .to_owned()
    };

    // Plotters only emits tick *labels* when axes are enabled (mesh.rs:
    // format_x/y return None if draw_x/y_axis is false). Never call
    // disable_axes() if numbers/tick marks are required.
    //
    // Mesh draws left + bottom (+ ticks). We add top + right after series so
    // the box is closed and series cannot erase those edges — without
    // re-stroking left/bottom (that made them look thicker).
    let axis_style = ShapeStyle {
        color: theme.spine.to_rgba(),
        filled: false,
        stroke_width: stroke_width_px(theme.spine_width, figure.dpi),
    };
    let x_tick_style = x_tick_text_style(tick_px, panel.x_tick_label_rotation, theme);
    let text_color = theme.text.to_rgba();
    let y_tick_style = (MPL_FONT, tick_px as i32).into_font().color(&text_color);
    let mut mesh = chart.configure_mesh();
    mesh.x_desc(panel.xlabel.as_deref().unwrap_or(""))
        .y_desc(panel.ylabel.as_deref().unwrap_or(""))
        .axis_desc_style((MPL_FONT, label_px as i32).into_font().color(&text_color))
        .x_label_style(x_tick_style)
        .y_label_style(y_tick_style)
        .axis_style(axis_style)
        .set_all_tick_mark_size(tick_mark)
        .x_labels(x_count)
        .y_labels(y_count)
        .x_label_formatter(&x_formatter)
        .y_label_formatter(&y_formatter);

    if let Some(grid) = panel.grid_style {
        let color = grid
            .color
            .unwrap_or(theme.grid)
            .to_rgba()
            .mix(grid.alpha.clamp(0.0, 1.0));
        let style = ShapeStyle {
            color,
            filled: false,
            stroke_width: if grid == crate::panel::GridStyle::default() {
                1
            } else {
                stroke_width_px(grid.width, figure.dpi)
            },
        };
        mesh.bold_line_style(style);
        if figure.theme == Theme::Technical {
            mesh.light_line_style(TRANSPARENT);
        } else {
            mesh.light_line_style(style);
        }
    } else {
        mesh.disable_mesh();
    }

    mesh.draw().map_err(|_| "failed to draw mesh")?;

    if custom_x_rotation {
        if let Some(deg) = panel.x_tick_label_rotation.degrees() {
            draw_angled_x_tick_labels(
                &chart,
                &x_labels,
                deg as f64,
                &tick_font,
                ymin,
                tick_mark,
                &theme.text.to_rgb(),
            )?;
        }
    }

    let clip = ClipRect {
        xmin: xmin.min(xmax),
        xmax: xmin.max(xmax),
        ymin: ymin.min(ymax),
        ymax: ymin.max(ymax),
    };
    let mut colorbar: Option<(Normalize, Colormap)> = None;
    for series in &panel.series {
        draw_series(&mut chart, series, scales, tick_px, figure.dpi, clip)?;
        match series {
            CompiledSeries::Image(image) if image.show_colorbar => {
                colorbar = Some((image.normalize, image.colormap));
            }
            CompiledSeries::Contour(contour) if contour.show_colorbar => {
                colorbar = Some((contour.normalize, contour.colormap));
            }
            _ => {}
        }
    }

    // Close the box (top + right). Left/bottom already stroked by mesh with
    // the same axis_style — redrawing them would double the weight.
    draw_open_spines(
        &mut chart,
        xmin,
        xmax,
        ymin,
        ymax,
        theme,
        panel.spines,
        figure.dpi,
    )?;

    if let Some((normalize, colormap)) = colorbar {
        if bar_px > 0 {
            // Right-hand colorbar strip: left margin is everything except bar_px.
            let bar_area = area.margin(0, 0, area_width_px.saturating_sub(bar_px), 0);
            draw_colorbar_in_area(
                &bar_area, normalize, colormap, tick_px, ymin, ymax, figure.dpi,
            )?;
        } else {
            draw_colorbar(
                &mut chart, normalize, colormap, xmin, xmax, ymin, ymax, figure.dpi,
            )?;
        }
    }

    if !legend_entries.is_empty() {
        let (axes_w, axes_h) = chart.plotting_area().dim_in_pixel();
        draw_legend(
            &plot_area,
            &legend_entries,
            tick_px as i32,
            figure.dpi,
            margin_left + label_left as i32,
            top_gutter,
            axes_w as i32,
            axes_h as i32,
            title_band,
            &panel.legend_style,
            theme,
        )?;
    }

    // Axes title after geometry is known so we can center on the plot box
    // (matplotlib transAxes x=0.5), not the full panel including tick gutters.
    if let Some(title) = panel.title.as_deref().filter(|t| !t.is_empty()) {
        draw_axes_title(&chart, title, title_px, figure.dpi, theme)?;
    }

    Ok(())
}

struct MeasuredTick {
    value: f64,
    label: String,
    width: i32,
    height: i32,
}

impl MeasuredTick {
    fn x_offsets(&self, rotation: TickLabelRotation) -> (i32, i32) {
        let (w, h) = (self.width, self.height);
        if rotation.needs_custom_draw() {
            let rad = f64::from(rotation.degrees().unwrap_or_default()).to_radians();
            // The rotated label starts at a top-right anchor.
            let (x, y) = (-f64::from(w) * rad.cos(), -f64::from(h) * rad.sin());
            (
                (x.min(0.0) + y.min(0.0)).floor() as i32,
                (x.max(0.0) + y.max(0.0)).ceil() as i32,
            )
        } else if rotation
            .degrees()
            .is_some_and(|angle| angle.rem_euclid(180) == 90)
        {
            (-h, h)
        } else {
            (-w / 2, (w + 1) / 2)
        }
    }
}

fn measure_ticks(
    coord: &AxisCoord,
    ticks: &AxisTicks,
    count: usize,
    font: &FontDesc<'_>,
) -> Vec<MeasuredTick> {
    coord
        .key_points(BoldPoints(count))
        .into_iter()
        .filter_map(|value| {
            let label = ticks.label(value);
            if label.trim().is_empty() {
                return None;
            }
            let (width, height) = font.layout_box(&label).map_or_else(
                |_| {
                    (
                        (font.get_size() * 0.6 * label.chars().count() as f64).ceil() as i32,
                        font.get_size().ceil() as i32,
                    )
                },
                |((left, top), (right, bottom))| (right - left, bottom - top),
            );
            Some(MeasuredTick {
                value,
                label,
                width,
                height,
            })
        })
        .collect()
}

/// Cull overlapping text while keeping the tick marks and grid lines in place.
fn spaced_labels(
    ticks: &[MeasuredTick],
    gap: i32,
    bounds: impl Fn(&MeasuredTick) -> (i32, i32),
) -> BTreeMap<u64, &str> {
    let mut measured: Vec<_> = ticks.iter().map(|tick| (bounds(tick), tick)).collect();
    measured.sort_by_key(|((start, _), _)| *start);
    let mut last_end = i32::MIN;
    let mut labels = BTreeMap::new();
    for ((start, end), tick) in measured {
        if start >= last_end.saturating_add(gap) {
            labels.insert(tick.value.to_bits(), tick.label.as_str());
            last_end = end;
        }
    }
    labels
}

/// Draw the panel title centered on the Axes box (matplotlib default).
///
/// Position: horizontal center of the plotting area; baseline just above the
/// top spine by `axes.titlepad` (`MPL_TITLE_PAD`). Matches
/// `ax.set_title(..., loc='center')` with `transAxes` + titlepad offset.
///
/// Coordinates are **plot-local** (plotters `draw_text` adds the area origin).
fn draw_axes_title<DB: DrawingBackend>(
    chart: &Chart<'_, DB>,
    title: &str,
    title_px: f64,
    dpi: u32,
    theme: &ThemeStyle,
) -> Result<(), &'static str> {
    let plot = chart.plotting_area().strip_coord_spec();
    let (plot_w, _) = plot.dim_in_pixel();
    if plot_w == 0 {
        return Ok(());
    }
    let pad_px = pt_to_px(theme.title_pad, dpi).round().max(1.0) as i32;
    // Local: (0,0) is the top-left of the Axes box. y increases downward, so
    // above the top spine is negative y. Center x = half the plot width.
    // VPos::Bottom ≈ matplotlib verticalalignment='baseline' at the anchor.
    let cx = plot_w as i32 / 2;
    let cy = -pad_px;
    let style = (MPL_FONT, title_px as i32, theme.title_font)
        .into_font()
        .color(&theme.spine.to_rgba())
        .pos(Pos::new(HPos::Center, VPos::Bottom));
    plot.draw_text(title, &style, (cx, cy))
        .map_err(|_| "failed to draw axes title")?;
    Ok(())
}

fn draw_colorbar_in_area<DB: DrawingBackend>(
    area: &DrawingArea<DB, Shift>,
    normalize: Normalize,
    colormap: Colormap,
    tick_px: f64,
    ymin: f64,
    ymax: f64,
    dpi: u32,
) -> Result<(), &'static str> {
    let mut chart = ChartBuilder::on(area)
        .margin(2)
        .build_cartesian_2d(
            AxisCoord::new(0.0..1.0, None),
            AxisCoord::new(ymin..ymax, None),
        )
        .map_err(|_| "failed to build colorbar chart")?;
    draw_colorbar(&mut chart, normalize, colormap, 0.0, 1.0, ymin, ymax, dpi)?;
    let _ = tick_px;
    Ok(())
}

/// Spines drawing (respecting SpinesStyle).
fn draw_open_spines<DB: DrawingBackend>(
    chart: &mut Chart<'_, DB>,
    xmin: f64,
    xmax: f64,
    ymin: f64,
    ymax: f64,
    theme: &ThemeStyle,
    spines: crate::panel::SpinesStyle,
    dpi: u32,
) -> Result<(), &'static str> {
    let style = theme
        .spine
        .to_rgba()
        .stroke_width(stroke_width_px(theme.spine_width, dpi));
    let mut paths = Vec::new();
    if spines.top {
        paths.push(PathElement::new(vec![(xmin, ymax), (xmax, ymax)], style));
    }
    if spines.right {
        paths.push(PathElement::new(vec![(xmax, ymin), (xmax, ymax)], style));
    }
    if !paths.is_empty() {
        chart
            .draw_series(paths)
            .map_err(|_| "failed to draw spines")?;
    }
    if !spines.left {
        let bg_style = ShapeStyle {
            color: theme.axes.to_rgba(),
            filled: false,
            stroke_width: stroke_width_px(theme.spine_width + 1.0, dpi),
        };
        let _ = chart.draw_series([PathElement::new(vec![(xmin, ymin), (xmin, ymax)], bg_style)]);
    }
    if !spines.bottom {
        let bg_style = ShapeStyle {
            color: theme.axes.to_rgba(),
            filled: false,
            stroke_width: stroke_width_px(theme.spine_width + 1.0, dpi),
        };
        let _ = chart.draw_series([PathElement::new(vec![(xmin, ymin), (xmax, ymin)], bg_style)]);
    }
    Ok(())
}

fn x_tick_text_style(
    tick_px: f64,
    rotation: TickLabelRotation,
    theme: &ThemeStyle,
) -> TextStyle<'static> {
    let base = (MPL_FONT, tick_px as i32)
        .into_font()
        .color(&theme.text.to_rgba());
    match rotation {
        TickLabelRotation::None => base,
        // Bottom-axis labels reading upward (standard for crowded categories).
        TickLabelRotation::Ccw90 => base
            .transform(FontTransform::Rotate270)
            .pos(Pos::new(HPos::Right, VPos::Center)),
        TickLabelRotation::Cw90 => base
            .transform(FontTransform::Rotate90)
            .pos(Pos::new(HPos::Left, VPos::Center)),
        // Arbitrary angles: plotters mesh labels are suppressed; see
        // `draw_angled_x_tick_labels`. Map exact cardinals to FontTransform.
        TickLabelRotation::Degrees(deg) => match deg.rem_euclid(360) {
            0 => base,
            90 => base
                .transform(FontTransform::Rotate270)
                .pos(Pos::new(HPos::Right, VPos::Center)),
            180 => base.transform(FontTransform::Rotate180),
            270 => base
                .transform(FontTransform::Rotate90)
                .pos(Pos::new(HPos::Left, VPos::Center)),
            _ => base, // unused; labels drawn manually
        },
    }
}

/// Draw x-axis tick labels at an arbitrary angle (matplotlib `rotation=`).
///
/// Anchor matches the common category style: right + top, so mild negative
/// angles (e.g. −30°) hang below the axis like Observable Plot `tickRotate`.
fn draw_angled_x_tick_labels<DB: DrawingBackend>(
    chart: &Chart<'_, DB>,
    labels: &BTreeMap<u64, &str>,
    angle_deg: f64,
    font: &FontDesc<'_>,
    ymin: f64,
    tick_mark: i32,
    color: &RGBColor,
) -> Result<(), &'static str> {
    // Same clearance as plotters' `label_dist = tick_size.abs() * 2`.
    let label_dist = tick_mark.abs() * 2;
    // Screen pixel space so we can paint into the bottom gutter below the axes.
    let screen = chart.plotting_area().use_screen_coord();

    for (&value, &label) in labels {
        let (gx, gy) = chart.backend_coord(&(f64::from_bits(value), ymin));
        let anchor = (gx, gy + label_dist);
        draw_text_rotated(
            &screen,
            label,
            font,
            color,
            anchor,
            angle_deg,
            HPos::Right,
            VPos::Top,
        )?;
    }
    Ok(())
}

/// Rasterize `text` with `font`, rotate by `angle_deg` (CCW), and blit pixels.
///
/// Anchor semantics mirror plotters' `draw_text`: horizontal/vertical
/// alignment is applied in the unrotated frame, then the offset vector is
/// rotated around the anchor point. `pos` is in backend/screen pixels when
/// `area` was obtained via [`DrawingArea::use_screen_coord`].
///
/// Uses inverse-mapping + bilinear alpha sampling so edges stay anti-aliased
/// (nearest-neighbour glyph-pixel rotation looks jaggy at mild angles).
fn draw_text_rotated<DB: DrawingBackend>(
    area: &DrawingArea<DB, Shift>,
    text: &str,
    font: &FontDesc<'_>,
    color: &RGBColor,
    pos: (i32, i32),
    angle_deg: f64,
    h_pos: HPos,
    v_pos: VPos,
) -> Result<(), &'static str> {
    let ((min_x, min_y), (max_x, max_y)) = font
        .layout_box(text)
        .map_err(|_| "failed to layout rotated tick label")?;
    let width = max_x - min_x;
    let height = max_y - min_y;
    if width <= 0 || height <= 0 {
        return Ok(());
    }
    let dx = match h_pos {
        HPos::Left => 0,
        HPos::Right => -width,
        HPos::Center => -width / 2,
    };
    let dy = match v_pos {
        VPos::Top => 0,
        VPos::Center => -height / 2,
        VPos::Bottom => -height,
    };

    // Dense alpha buffer in content-relative coords (not anchor-relative), so
    // right-aligned labels with negative local x still land in-bounds.
    //   buf_x = (glyph_x - min_x) + pad  ∈ [pad, width+pad]
    //   local_x (anchor frame) = (glyph_x - min_x) + dx
    //   ⇒ buf_x = local_x - dx + pad
    let pad = 1i32;
    let sw = (width + 2 * pad) as usize;
    let sh = (height + 2 * pad) as usize;
    let mut src = vec![0f32; sw * sh];

    let collect = font.draw(text, (0, 0), |x, y, alpha| {
        if alpha <= 0.0 {
            return Ok::<(), &'static str>(());
        }
        let bx = x - min_x + pad;
        let by = y - min_y + pad;
        if bx >= 0 && by >= 0 && (bx as usize) < sw && (by as usize) < sh {
            let idx = by as usize * sw + bx as usize;
            // Glyph canvases can slightly overlap; keep the stronger coverage.
            if alpha > src[idx] {
                src[idx] = alpha;
            }
        }
        Ok(())
    });
    match collect {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err("failed to rasterize rotated tick label"),
    }

    let rad = angle_deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();
    let (ax, ay) = pos;

    // Local (anchor-relative) corners of the content box.
    let x0 = dx as f64;
    let x1 = (dx + width) as f64;
    let y0 = dy as f64;
    let y1 = (dy + height) as f64;
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
    let mut dest_min_x = i32::MAX;
    let mut dest_max_x = i32::MIN;
    let mut dest_min_y = i32::MAX;
    let mut dest_max_y = i32::MIN;
    for &(lx, ly) in &corners {
        let rx = lx * cos - ly * sin;
        let ry = lx * sin + ly * cos;
        dest_min_x = dest_min_x.min(rx.floor() as i32 - 1);
        dest_max_x = dest_max_x.max(rx.ceil() as i32 + 1);
        dest_min_y = dest_min_y.min(ry.floor() as i32 - 1);
        dest_max_y = dest_max_y.max(ry.ceil() as i32 + 1);
    }

    // Inverse-map each dest pixel → local → buffer, bilinear sample alpha.
    for ry in dest_min_y..=dest_max_y {
        for rx in dest_min_x..=dest_max_x {
            let dx_f = rx as f64;
            let dy_f = ry as f64;
            // R^{-1} = [ cos  sin; -sin  cos ]
            let local_x = dx_f * cos + dy_f * sin;
            let local_y = -dx_f * sin + dy_f * cos;
            let bx = local_x - dx as f64 + pad as f64;
            let by = local_y - dy as f64 + pad as f64;
            let alpha = bilinear_sample_alpha(&src, sw, sh, bx, by);
            if alpha <= 0.02 {
                continue;
            }
            let pixel = color.mix(f64::from(alpha));
            area.draw_pixel((ax + rx, ay + ry), &pixel)
                .map_err(|_| "failed to draw rotated tick pixel")?;
        }
    }
    Ok(())
}

/// Bilinear sample of a dense alpha buffer. Coordinates are continuous pixel
/// centres; out-of-bounds samples return 0.
fn bilinear_sample_alpha(src: &[f32], width: usize, height: usize, x: f64, y: f64) -> f32 {
    if width == 0 || height == 0 {
        return 0.0;
    }
    // Sample at continuous coords; floor for integer cell.
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = (x - x0) as f32;
    let fy = (y - y0) as f32;
    let ix0 = x0 as i32;
    let iy0 = y0 as i32;

    let sample = |ix: i32, iy: i32| -> f32 {
        if ix < 0 || iy < 0 || ix as usize >= width || iy as usize >= height {
            0.0
        } else {
            src[iy as usize * width + ix as usize]
        }
    };

    let a00 = sample(ix0, iy0);
    let a10 = sample(ix0 + 1, iy0);
    let a01 = sample(ix0, iy0 + 1);
    let a11 = sample(ix0 + 1, iy0 + 1);
    let a0 = a00 * (1.0 - fx) + a10 * fx;
    let a1 = a01 * (1.0 - fx) + a11 * fx;
    a0 * (1.0 - fy) + a1 * fy
}
