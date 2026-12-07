use std::ops::Range;

use plotters::coord::ranged1d::{DefaultFormatting, KeyPointHint, Ranged};
use plotters::coord::types::RangedCoordf64;
use plotters::prelude::{Cartesian2d, ChartContext};

pub(crate) type Chart<'a, DB> = ChartContext<'a, DB, Cartesian2d<AxisCoord, AxisCoord>>;

/// Preserve Plotters' coordinate mapping while supplying explicit tick positions.
pub(crate) struct AxisCoord {
    inner: RangedCoordf64,
    positions: Option<Vec<f64>>,
}

impl AxisCoord {
    pub fn new(range: Range<f64>, positions: Option<Vec<f64>>) -> Self {
        Self {
            inner: range.into(),
            positions,
        }
    }
}

impl Ranged for AxisCoord {
    type ValueType = f64;
    type FormatOption = DefaultFormatting;

    fn range(&self) -> Range<f64> {
        self.inner.range()
    }

    fn map(&self, value: &f64, limit: (i32, i32)) -> i32 {
        self.inner.map(value, limit)
    }

    fn key_points<Hint: KeyPointHint>(&self, hint: Hint) -> Vec<f64> {
        if hint.max_num_points() == 0 {
            return Vec::new();
        }
        match &self.positions {
            Some(positions) if !hint.weight().allow_light_points() => positions.clone(),
            Some(_) => Vec::new(),
            None => self.inner.key_points(hint),
        }
    }
}
