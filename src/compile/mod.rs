use crate::color::Color;
use crate::colormap::Normalize;
use crate::error::Error;
use crate::figure::{Figure, SaveOptions};
use crate::panel::PanelSpec;
use crate::render::model::{
    AnnotationSeries, AxHLineSeries, AxHSpanSeries, AxLineSeries, AxVLineSeries, AxVSpanSeries,
    BarHSeries, BarSeries, BoxplotSeries, CompiledFigure, CompiledPanel, CompiledSeries,
    ContourSeries, ErrorBarSeries, EventplotSeries, FillBetweenSeries, FillBetweenXSeries,
    HLinesSeries, Hist2DSeries, HistSeries, ImageSeries, LineSeries, PanelLayout, PieSeries,
    QuiverSeries, ScatterSeries, StackplotSeries, StairsSeries, StemSeries, StepSeries, TextSeries,
    VLinesSeries, ViolinSeries,
};
use crate::series::{Scale, Series};
use crate::theme::Theme;

pub fn build(figure: &Figure, options: &SaveOptions) -> Result<CompiledFigure, Error> {
    let constrained = figure.constrained_layout();
    let panels = figure
        .panels()
        .iter()
        .map(|panel| compile_panel(panel, constrained, figure.theme()))
        .collect();

    Ok(CompiledFigure {
        theme: figure.theme(),
        width_in: figure.size().width_in(),
        height_in: figure.size().height_in(),
        dpi: options.dpi_value(),
        h_gap: figure.h_gap(),
        v_gap: figure.v_gap(),
        label_fontsize: figure.label_fontsize(),
        tick_fontsize: figure.tick_fontsize(),
        title_fontsize: figure.title_fontsize(),
        save_tight: options.tight_value(),
        save_pad_inches: options.pad_inches_value(),
        constrained_layout: constrained,
        panels,
    })
}

fn compile_panel(panel: &PanelSpec, constrained_layout: bool, theme: Theme) -> CompiledPanel {
    let axes = &panel.axes;
    let slot = panel.slot;
    let has_colorbar = panel.series.iter().any(|series| match series {
        Series::Image { style, .. } => style.show_colorbar_value(),
        Series::Contour { style, .. } => style.show_colorbar_value(),
        Series::Hist2D { style, .. } => style.show_colorbar_value(),
        _ => false,
    });
    let layout = if constrained_layout && has_colorbar {
        PanelLayout::with_colorbar_inset()
    } else {
        PanelLayout::default()
    };

    let grid_style = theme.grid_style(axes.grid_style_value());
    let mut colors = SeriesColors { theme, next: 0 };
    CompiledPanel {
        grid_rows: slot.grid_rows(),
        grid_cols: slot.grid_cols(),
        row: slot.row(),
        col: slot.col(),
        rowspan: slot.rowspan(),
        colspan: slot.colspan(),
        title: axes.title_value().map(str::to_string),
        xlabel: axes.x_label_value().map(str::to_string),
        ylabel: axes.y_label_value().map(str::to_string),
        xrange: axes.x_range_value(),
        yrange: axes.y_range_value(),
        invert_x: axes.invert_x_value(),
        invert_y: axes.invert_y_value(),
        log_x: axes.x_scale_value() == Scale::Log,
        log_y: axes.y_scale_value() == Scale::Log,
        hide_axes: axes.hide_value(),
        grid_style,
        spines: axes.spines_value(),
        ticks_x: axes.x_ticks_value().cloned(),
        ticks_y: axes.y_ticks_value().cloned(),
        x_tick_format: axes.x_tick_format_value(),
        y_tick_format: axes.y_tick_format_value(),
        x_tick_label_rotation: axes.x_tick_label_rotation_value(),
        hide_x_ticks: axes.hide_x_ticks_value(),
        hide_y_ticks: axes.hide_y_ticks_value(),
        show_legend: axes.legend_value().show,
        legend_style: axes.legend_value(),
        layout,
        series: panel
            .series
            .iter()
            .map(|series| compile_series(series, &mut colors))
            .collect(),
    }
}

struct SeriesColors {
    theme: Theme,
    next: usize,
}

impl SeriesColors {
    fn resolve(&mut self, explicit: Option<Color>) -> Color {
        explicit.unwrap_or_else(|| {
            if self.theme == Theme::Matplotlib {
                return Color::TABLEAU[0];
            }
            let color = Color::TECHNICAL[self.next];
            self.next = (self.next + 1) % Color::TECHNICAL.len();
            color
        })
    }

    fn group(&mut self, explicit: &[Color], count: usize) -> Vec<Color> {
        if explicit.is_empty() && self.theme == Theme::Technical {
            (0..count).map(|_| self.resolve(None)).collect()
        } else {
            explicit.to_vec()
        }
    }

    fn reference(&self, explicit: Option<Color>) -> Color {
        explicit.unwrap_or(if self.theme == Theme::Technical {
            self.theme.style().text
        } else {
            Color::TABLEAU[0]
        })
    }
}

fn apply_alpha(color: Color, alpha: f64) -> Color {
    if alpha < 1.0 {
        color.with_alpha(alpha)
    } else {
        color
    }
}

fn compile_series(series: &Series, colors: &mut SeriesColors) -> CompiledSeries {
    match series {
        Series::Line { x, y, style } => {
            let color = apply_alpha(colors.resolve(style.explicit_color()), style.alpha_value());
            CompiledSeries::Line(LineSeries {
                x: x.clone(),
                y: y.clone(),
                label: style.label_value().unwrap_or("").to_string(),
                color,
                dash: style.dash_value(),
                marker: style.marker_value(),
                width: style.width_value(),
            })
        }
        Series::Scatter { x, y, style } => {
            let color = apply_alpha(colors.resolve(style.color_value()), style.alpha_value());
            CompiledSeries::Scatter(ScatterSeries {
                x: x.clone(),
                y: y.clone(),
                label: style.label_value().unwrap_or("").to_string(),
                color,
                size: style.size_value(),
                sizes: style.sizes_value().map(|s| s.to_vec()),
                values: style.values_value().map(|v| v.to_vec()),
                colormap: style.colormap_value(),
                marker: style.marker_value(),
                alpha: style.alpha_value(),
                edge_color: style.edge_color_value(),
                edge_width: style.edge_width_value(),
            })
        }
        Series::ErrorBar { x, y, style } => {
            let color = apply_alpha(colors.resolve(style.color_value()), style.alpha_value());
            let ecolor = style
                .ecolor_value()
                .map(|c| apply_alpha(c, style.alpha_value()))
                .unwrap_or(color);
            CompiledSeries::ErrorBar(ErrorBarSeries {
                x: x.clone(),
                y: y.clone(),
                yerr: style.yerr_value().map(|s| s.to_vec()),
                yerr_lower: style.yerr_lower_value().map(|s| s.to_vec()),
                xerr: style.xerr_value().map(|s| s.to_vec()),
                xerr_lower: style.xerr_lower_value().map(|s| s.to_vec()),
                label: style.label_value().unwrap_or("").to_string(),
                color,
                line_width: style.line_width_value(),
                dash: style.dash_value(),
                marker: style.marker_value(),
                capsize: style.capsize_value(),
                capthick: style.capthick_value(),
                elinewidth: style.elinewidth_value(),
                ecolor,
                alpha: style.alpha_value(),
            })
        }
        Series::Step { x, y, style } => {
            let color = apply_alpha(colors.resolve(style.color_value()), style.alpha_value());
            CompiledSeries::Step(StepSeries {
                x: x.clone(),
                y: y.clone(),
                where_step: style.where_step_value(),
                label: style.label_value().unwrap_or("").to_string(),
                color,
                dash: style.dash_value(),
                width: style.width_value(),
            })
        }
        Series::Boxplot { groups, style } => CompiledSeries::Boxplot(BoxplotSeries {
            groups: groups.clone(),
            horizontal: style.horizontal_value(),
            whisker: style.whisker_value(),
            positions: style.positions_value().to_vec(),
            width: style.width_value(),
            no_fliers: style.no_fliers_value(),
            patch_artist: style.patch_artist_value(),
            technical_color: (colors.theme == Theme::Technical).then(|| colors.resolve(None)),
        }),
        Series::Violin { groups, style } => {
            let color = colors.resolve(style.face_color_value());
            let edge = style
                .edge_color_value()
                .unwrap_or(if colors.theme == Theme::Technical {
                    color
                } else {
                    Color::TABLEAU[0]
                });
            CompiledSeries::Violin(ViolinSeries {
                groups: groups.clone(),
                style: style.clone().face_color(color).edge_color(edge),
            })
        }
        Series::Bar { x, heights, style } => {
            let color = apply_alpha(colors.resolve(style.color_value()), style.alpha_value());
            CompiledSeries::Bar(BarSeries {
                x: x.clone(),
                heights: heights.clone(),
                color,
                width: style.width_value(),
                baseline: style.baseline_value(),
                bottom: style.bottom_value().map(|b| b.to_vec()),
                yerr: style.yerr_value().map(|y| y.to_vec()),
                yerr_lower: style.yerr_lower_value().map(|y| y.to_vec()),
                capsize: style.capsize_value(),
                edge_color: style
                    .edge_color_value()
                    .map(|edge| apply_alpha(edge, style.alpha_value())),
                edge_width: style.edge_width_value(),
                label: style.label_value().unwrap_or("").to_string(),
            })
        }
        Series::BarH { y, widths, style } => {
            let color = apply_alpha(colors.resolve(style.color_value()), style.alpha_value());
            CompiledSeries::BarH(BarHSeries {
                y: y.clone(),
                widths: widths.clone(),
                color,
                height: style.height_value(),
                baseline: style.baseline_value(),
                left: style.left_value().map(|l| l.to_vec()),
                xerr: style.xerr_value().map(|x| x.to_vec()),
                xerr_lower: style.xerr_lower_value().map(|x| x.to_vec()),
                capsize: style.capsize_value(),
                edge_color: style
                    .edge_color_value()
                    .map(|edge| apply_alpha(edge, style.alpha_value())),
                edge_width: style.edge_width_value(),
                label: style.label_value().unwrap_or("").to_string(),
            })
        }
        Series::Histogram { data, style } => CompiledSeries::Histogram(HistSeries {
            data: data.clone(),
            bins: style.bins_value(),
            color: colors.resolve(style.color_value()),
            label: style.label_value().unwrap_or("").to_string(),
        }),
        Series::FillBetween { x, y1, y2, style } => {
            CompiledSeries::FillBetween(FillBetweenSeries {
                x: x.clone(),
                y1: y1.clone(),
                y2: y2.clone(),
                color: style.fill_color(
                    colors.resolve(style.color_value()),
                    colors.theme.style().band_alpha,
                ),
                label: style.label_value().unwrap_or("").to_string(),
            })
        }
        Series::FillBetweenX { y, x1, x2, style } => {
            CompiledSeries::FillBetweenX(FillBetweenXSeries {
                y: y.clone(),
                x1: x1.clone(),
                x2: x2.clone(),
                color: style.fill_color(
                    colors.resolve(style.color_value()),
                    colors.theme.style().band_alpha,
                ),
                label: style.label_value().unwrap_or("").to_string(),
            })
        }
        Series::Stem { x, y, style } => CompiledSeries::Stem(StemSeries {
            x: x.clone(),
            y: y.clone(),
            style: style.clone().color(colors.resolve(style.explicit_color())),
        }),
        Series::Stackplot { x, ys, style } => CompiledSeries::Stackplot(StackplotSeries {
            x: x.clone(),
            ys: ys.clone(),
            style: style
                .clone()
                .colors(colors.group(style.colors_value(), ys.len())),
        }),
        Series::Stairs { values, edges, style } => CompiledSeries::Stairs(StairsSeries {
            values: values.clone(),
            edges: edges.clone(),
            style: style.clone().color(colors.resolve(style.explicit_color())),
        }),
        Series::Quiver { x, y, u, v, style } => CompiledSeries::Quiver(QuiverSeries {
            x: x.clone(),
            y: y.clone(),
            u: u.clone(),
            v: v.clone(),
            style: style.clone().color(colors.resolve(style.explicit_color())),
        }),
        Series::Pie { values, style } => CompiledSeries::Pie(PieSeries {
            values: values.clone(),
            style: style
                .clone()
                .colors(colors.group(style.colors_value(), values.len())),
        }),
        Series::Hist2D { x, y, style } => CompiledSeries::Hist2D(Hist2DSeries {
            x: x.clone(),
            y: y.clone(),
            style: style.clone(),
        }),
        Series::Image {
            data,
            width,
            height,
            style,
        } => {
            let normalize = style
                .normalize_value()
                .unwrap_or_else(|| Normalize::of_slice(data));
            CompiledSeries::Image(ImageSeries {
                data: data.clone(),
                width: *width,
                height: *height,
                extent: style.extent_value(),
                colormap: style.colormap_value(),
                normalize,
                show_colorbar: style.show_colorbar_value(),
            })
        }
        Series::Contour {
            data,
            width,
            height,
            style,
        } => {
            let normalize = style
                .normalize_value()
                .unwrap_or_else(|| Normalize::of_slice(data));
            CompiledSeries::Contour(ContourSeries {
                data: data.clone(),
                width: *width,
                height: *height,
                extent: style.extent_value(),
                levels: style.levels_value().to_vec(),
                line_color: style.line_color_value(),
                colormap: style.colormap_value(),
                normalize,
                show_colorbar: style.show_colorbar_value(),
            })
        }
        Series::Text { x, y, text, style } => CompiledSeries::Text(TextSeries {
            x: *x,
            y: *y,
            text: text.clone(),
            color: style.color_value(),
            fontsize: style.fontsize_value(),
            ha: style.ha_value(),
            va: style.va_value(),
            rotation: style.rotation_value(),
            bbox: style.bbox_value(),
        }),
        Series::Annotation {
            xy,
            xytext,
            text,
            style,
        } => CompiledSeries::Annotation(AnnotationSeries {
            xy: *xy,
            xytext: *xytext,
            text: text.clone(),
            text_style: style.text_style_value(),
            arrow: style.arrow_value(),
        }),
        Series::AxHLine { y, style } => CompiledSeries::AxHLine(AxHLineSeries {
            y: *y,
            color: apply_alpha(
                colors.reference(style.explicit_color()),
                style.alpha_value(),
            ),
            width: style.width_value(),
            dash: style.dash_value(),
            label: style.label_value().unwrap_or("").to_string(),
        }),
        Series::AxVLine { x, style } => CompiledSeries::AxVLine(AxVLineSeries {
            x: *x,
            color: apply_alpha(
                colors.reference(style.explicit_color()),
                style.alpha_value(),
            ),
            width: style.width_value(),
            dash: style.dash_value(),
            label: style.label_value().unwrap_or("").to_string(),
        }),
        Series::AxHSpan { ymin, ymax, style } => CompiledSeries::AxHSpan(AxHSpanSeries {
            ymin: *ymin,
            ymax: *ymax,
            color: style.fill_color(
                colors.reference(style.color_value()),
                colors.theme.style().band_alpha,
            ),
            label: style.label_value().unwrap_or("").to_string(),
        }),
        Series::AxVSpan { xmin, xmax, style } => CompiledSeries::AxVSpan(AxVSpanSeries {
            xmin: *xmin,
            xmax: *xmax,
            color: style.fill_color(
                colors.reference(style.color_value()),
                colors.theme.style().band_alpha,
            ),
            label: style.label_value().unwrap_or("").to_string(),
        }),
        Series::AxLine {
            p1,
            p2,
            slope,
            style,
        } => CompiledSeries::AxLine(AxLineSeries {
            p1: *p1,
            p2: *p2,
            slope: *slope,
            style: style
                .clone()
                .color(colors.reference(style.explicit_color())),
        }),
        Series::HLines {
            y,
            xmin,
            xmax,
            style,
        } => CompiledSeries::HLines(HLinesSeries {
            y: y.clone(),
            xmin: xmin.clone(),
            xmax: xmax.clone(),
            style: style.clone().color(colors.resolve(style.explicit_color())),
        }),
        Series::VLines {
            x,
            ymin,
            ymax,
            style,
        } => CompiledSeries::VLines(VLinesSeries {
            x: x.clone(),
            ymin: ymin.clone(),
            ymax: ymax.clone(),
            style: style.clone().color(colors.resolve(style.explicit_color())),
        }),
        Series::EventPlot { positions, style } => CompiledSeries::EventPlot(EventplotSeries {
            positions: positions.clone(),
            style: style.clone().color(colors.resolve(style.explicit_color())),
        }),
    }
}
