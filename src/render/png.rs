use std::path::Path;

use plotters::backend::BitMapBackend;
use plotters::prelude::*;

use crate::render::canvas::{figure_dimensions, render_figure};
use crate::render::model::CompiledFigure;

pub fn render(figure: &CompiledFigure, path: &Path) -> Result<(), &'static str> {
    let (width_px, height_px, _) = figure_dimensions(figure)?;
    let root = BitMapBackend::new(path, (width_px, height_px)).into_drawing_area();
    render_figure(figure, &root)?;
    root.present().map_err(|_| "failed to write figure")?;
    Ok(())
}
