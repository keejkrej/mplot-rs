use std::path::Path;

use crate::compile;
use crate::constants::{
    DEFAULT_DPI, DEFAULT_FIGURE_HEIGHT_IN, DEFAULT_FIGURE_WIDTH_IN, DEFAULT_HORIZONTAL_GAP,
    DEFAULT_VERTICAL_GAP,
};
use crate::error::{Error, Result};
use crate::gridspec::SubplotSlot;
use crate::panel::{configure_panel, AxesStyle, PanelBuilder, PanelSpec};
use crate::theme::Theme;

/// Figure dimensions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    width_in: f64,
    height_in: f64,
}

impl Size {
    pub fn inches(width: f64, height: f64) -> Self {
        Size {
            width_in: width,
            height_in: height,
        }
    }

    pub fn width_in(&self) -> f64 {
        self.width_in
    }

    pub fn height_in(&self) -> f64 {
        self.height_in
    }
}

impl Default for Size {
    fn default() -> Self {
        Size::inches(DEFAULT_FIGURE_WIDTH_IN, DEFAULT_FIGURE_HEIGHT_IN)
    }
}

/// Output format for [`Figure::save`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportFormat {
    #[default]
    Png,
    Svg,
    Pdf,
}

impl ExportFormat {
    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|ext| ext.to_str())
            .and_then(|ext| match ext.to_ascii_lowercase().as_str() {
                "png" => Some(ExportFormat::Png),
                "svg" => Some(ExportFormat::Svg),
                "pdf" => Some(ExportFormat::Pdf),
                _ => None,
            })
    }
}

/// Options passed to [`Figure::save`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaveOptions {
    dpi: u32,
    tight: bool,
    pad_inches: Option<f64>,
    format: Option<ExportFormat>,
}

impl Default for SaveOptions {
    fn default() -> Self {
        SaveOptions {
            dpi: DEFAULT_DPI,
            tight: true,
            pad_inches: None,
            format: None,
        }
    }
}

impl SaveOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn dpi(mut self, dpi: u32) -> Self {
        self.dpi = dpi;
        self
    }

    pub fn tight(mut self, tight: bool) -> Self {
        self.tight = tight;
        self
    }

    pub fn pad_inches(mut self, pad: f64) -> Self {
        self.pad_inches = Some(pad);
        self
    }

    pub fn format(mut self, format: ExportFormat) -> Self {
        self.format = Some(format);
        self
    }

    pub(crate) fn dpi_value(&self) -> u32 {
        self.dpi
    }

    pub(crate) fn tight_value(&self) -> bool {
        self.tight
    }

    pub(crate) fn pad_inches_value(&self) -> Option<f64> {
        self.pad_inches
    }

    pub(crate) fn resolve_format(&self, path: &Path) -> crate::error::Result<ExportFormat> {
        if let Some(format) = self.format {
            return Ok(format);
        }
        ExportFormat::from_path(path).ok_or(Error::UnsupportedFormat)
    }
}

/// A compiled figure ready for export.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    size: Size,
    theme: Theme,
    h_gap: f64,
    v_gap: f64,
    label_fontsize: f64,
    tick_fontsize: f64,
    title_fontsize: f64,
    constrained_layout: bool,
    panels: Vec<PanelSpec>,
}

impl Figure {
    pub fn builder() -> FigureBuilder {
        FigureBuilder::new()
    }

    pub fn save<P: AsRef<Path>>(&self, path: P, options: SaveOptions) -> Result<()> {
        if self.panels.is_empty() {
            return Err(Error::EmptyFigure);
        }
        let path = path.as_ref();
        let format = options.resolve_format(path)?;
        let compiled = compile::build(self, &options)?;
        crate::render::export::render(&compiled, path, format)?;
        Ok(())
    }

    pub(crate) fn size(&self) -> Size {
        self.size
    }

    pub(crate) fn theme(&self) -> Theme {
        self.theme
    }

    pub(crate) fn h_gap(&self) -> f64 {
        self.h_gap
    }

    pub(crate) fn v_gap(&self) -> f64 {
        self.v_gap
    }

    pub(crate) fn label_fontsize(&self) -> f64 {
        self.label_fontsize
    }

    pub(crate) fn tick_fontsize(&self) -> f64 {
        self.tick_fontsize
    }

    pub(crate) fn title_fontsize(&self) -> f64 {
        self.title_fontsize
    }

    pub(crate) fn constrained_layout(&self) -> bool {
        self.constrained_layout
    }

    pub(crate) fn panels(&self) -> &[PanelSpec] {
        &self.panels
    }
}

/// Builds a [`Figure`] panel by panel.
#[derive(Clone, Debug, Default)]
pub struct FigureBuilder {
    size: Size,
    theme: Theme,
    h_gap: f64,
    v_gap: f64,
    label_fontsize: Option<f64>,
    tick_fontsize: Option<f64>,
    title_fontsize: Option<f64>,
    constrained_layout: bool,
    panels: Vec<PanelSpec>,
}

impl FigureBuilder {
    pub fn new() -> Self {
        FigureBuilder {
            size: Size::default(),
            h_gap: DEFAULT_HORIZONTAL_GAP,
            v_gap: DEFAULT_VERTICAL_GAP,
            ..Self::default()
        }
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Choose figure-wide visual defaults. Explicit font, grid, and series styles take precedence.
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    pub fn gaps(mut self, horizontal: f64, vertical: f64) -> Self {
        self.h_gap = horizontal;
        self.v_gap = vertical;
        self
    }

    pub fn label_fontsize(mut self, size: f64) -> Self {
        self.label_fontsize = Some(size);
        self.tick_fontsize = Some(size);
        self
    }

    pub fn tick_fontsize(mut self, size: f64) -> Self {
        self.tick_fontsize = Some(size);
        self
    }

    pub fn title_fontsize(mut self, size: f64) -> Self {
        self.title_fontsize = Some(size);
        self
    }

    pub fn constrained_layout(mut self, enabled: bool) -> Self {
        self.constrained_layout = enabled;
        self
    }

    pub fn panel<F, S>(mut self, slot: S, f: F) -> Self
    where
        S: Into<SubplotSlot>,
        F: FnOnce(&mut PanelBuilder<'_>),
    {
        let mut spec = PanelSpec {
            slot: slot.into(),
            axes: AxesStyle::default(),
            series: Vec::new(),
        };
        configure_panel(&mut spec, f);
        self.panels.push(spec);
        self
    }

    pub fn build(self) -> Result<Figure> {
        if self.panels.is_empty() {
            return Err(Error::EmptyFigure);
        }
        let theme_style = self.theme.style();
        Ok(Figure {
            size: self.size,
            theme: self.theme,
            h_gap: self.h_gap,
            v_gap: self.v_gap,
            label_fontsize: self.label_fontsize.unwrap_or(theme_style.label_size),
            tick_fontsize: self.tick_fontsize.unwrap_or(theme_style.tick_size),
            title_fontsize: self.title_fontsize.unwrap_or(theme_style.title_size),
            constrained_layout: self.constrained_layout,
            panels: self.panels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::GridPos;

    #[test]
    fn explicit_font_sizes_override_theme_defaults() -> Result<()> {
        let figure = Figure::builder()
            .label_fontsize(12.0)
            .theme(Theme::Technical)
            .tick_fontsize(9.0)
            .panel(GridPos::new(1, 1, 1), |_| {})
            .build()?;
        assert_eq!(figure.label_fontsize(), 12.0);
        assert_eq!(figure.tick_fontsize(), 9.0);
        assert_eq!(figure.title_fontsize(), Theme::Technical.style().title_size);
        Ok(())
    }
}
