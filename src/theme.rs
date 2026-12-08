use plotters::style::FontStyle;

use crate::color::Color;
use crate::constants::{DEFAULT_FONT_SIZE, DEFAULT_TICK_FONT_SIZE};
use crate::panel::GridStyle;
use crate::render::mpl_style::{MPL_AXES_LINE_WIDTH, MPL_GRID, MPL_SPINE, MPL_TITLE_PAD};

/// Figure-wide defaults for axes, typography, and series colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    /// Matplotlib-inspired defaults used by the fidelity suite.
    #[default]
    Matplotlib,
    /// Cool paper, navy axes, subtle major grid lines, and colored data series.
    Technical,
}

pub(crate) struct ThemeStyle {
    pub paper: Color,
    pub axes: Color,
    pub spine: Color,
    pub spine_width: f64,
    pub text: Color,
    pub legend_border: Color,
    pub grid: Color,
    pub band_alpha: f64,
    pub title_font: FontStyle,
    pub title_pad: f64,
    pub title_size: f64,
    pub label_size: f64,
    pub tick_size: f64,
}

const MATPLOTLIB: ThemeStyle = ThemeStyle {
    paper: Color::rgb(255, 255, 255),
    axes: Color::rgb(255, 255, 255),
    spine: Color::rgb(MPL_SPINE.0, MPL_SPINE.1, MPL_SPINE.2),
    spine_width: MPL_AXES_LINE_WIDTH,
    text: Color::rgb(0, 0, 0),
    legend_border: Color::rgb(MPL_SPINE.0, MPL_SPINE.1, MPL_SPINE.2),
    grid: Color::rgb(MPL_GRID.0, MPL_GRID.1, MPL_GRID.2),
    band_alpha: 0.3,
    title_font: FontStyle::Normal,
    title_pad: MPL_TITLE_PAD,
    title_size: DEFAULT_FONT_SIZE,
    label_size: DEFAULT_FONT_SIZE,
    tick_size: DEFAULT_TICK_FONT_SIZE,
};

const TECHNICAL: ThemeStyle = ThemeStyle {
    paper: Color::rgb(0xF4, 0xF7, 0xFA),
    axes: Color::rgb(0xFB, 0xFD, 0xFF),
    spine: Color::rgb(0x1B, 0x2A, 0x41),
    spine_width: 0.65,
    text: Color::rgb(0x41, 0x56, 0x6E),
    legend_border: Color::rgb(0xA8, 0xB8, 0xC8),
    grid: Color::rgb(0x56, 0x71, 0x8D),
    band_alpha: 0.24,
    title_font: FontStyle::Bold,
    title_pad: 4.0,
    title_size: 11.0,
    label_size: 9.5,
    tick_size: 8.5,
};

impl Theme {
    pub(crate) fn style(self) -> &'static ThemeStyle {
        match self {
            Self::Matplotlib => &MATPLOTLIB,
            Self::Technical => &TECHNICAL,
        }
    }

    pub(crate) fn grid_style(self, grid: Option<GridStyle>) -> Option<GridStyle> {
        match grid {
            Some(grid) if !grid.show => None,
            Some(grid) if grid != GridStyle::default() => Some(grid),
            _ if self == Self::Technical => Some(
                GridStyle::new()
                    .color(TECHNICAL.grid)
                    .width(0.45)
                    .alpha(0.20),
            ),
            _ => grid,
        }
    }
}
