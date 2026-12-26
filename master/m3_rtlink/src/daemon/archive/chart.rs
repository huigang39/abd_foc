use super::{Capture, friction_curve::FrictionCurve};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

const WIDTH: f64 = 866.;
const HEIGHT: f64 = 216.;

fn escape(label: &str) -> String {
    label
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t' | '\r'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(super) fn write_svg(path: &Path, run: &Capture, fit: Option<&FrictionCurve>) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    let columns = &run.spec.columns;
    let xy = run.spec.scatter
        && columns.len() >= 2
        && run.rows().any(|r| r[1].is_finite() && r[2].is_finite());
    let count = if fit.is_some() {
        1
    } else {
        columns.len() + usize::from(xy)
    };
    let height = 78 + 308 * count;
    writeln!(
        out,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="{height}" viewBox="0 0 1000 {height}" font-family="Segoe UI, Microsoft YaHei, sans-serif" font-size="13" fill="#374151">
<rect width="100%" height="100%" fill="white"/>
<text x="32" y="39" font-size="21" font-weight="600">校准特性曲线 · {}</text>"##,
        escape(&run.spec.title)
    )?;
    if let Some(curve) = fit {
        let bound = curve.bound * 1.04;
        let (low, high) = limits(curve.model.iter().chain(&curve.samples).map(|p| p[1]))?;
        let plot = Plot {
            left: -bound,
            right: bound,
            low,
            high,
        };
        plot.axes(
            &mut out,
            0,
            &columns[0].label,
            &columns
                .get(1)
                .ok_or_else(|| io::Error::other("拟合结果缺少第二个通道"))?
                .label,
        )?;
        writeln!(
            out,
            r##"<text x="680" y="-14" fill="#d85813">拟合曲线</text><text x="770" y="-14" fill="#1565c0">实测点</text>"##
        )?;
        for side in curve.model.chunks(curve.model.len() / 2) {
            plot.line(&mut out, side, "#e06418")?;
        }
        for &[x, y] in &curve.samples {
            writeln!(
                out,
                r##"<circle cx="{:.2}" cy="{:.2}" r="3.8" fill="#1565c0" stroke="white"/>"##,
                plot.x(x),
                plot.y(y)
            )?;
        }
        writeln!(out, "</g>")?;
    } else {
        if xy {
            let points = run.rows().filter(|r| r[1].is_finite() && r[2].is_finite());
            let (left, right) = limits(points.clone().map(|r| r[1]))?;
            let (low, high) = limits(points.clone().map(|r| r[2]))?;
            let plot = Plot {
                left,
                right,
                low,
                high,
            };
            plot.axes(&mut out, 0, &columns[0].label, &columns[1].label)?;
            for r in points.step_by(run.rows().len().div_ceil(3000)) {
                writeln!(
                    out,
                    r##"<circle cx="{:.2}" cy="{:.2}" r="1.8" fill="#1565c0" opacity=".65"/>"##,
                    plot.x(r[1]),
                    plot.y(r[2])
                )?;
            }
            writeln!(out, "</g>")?;
        }
        let (left, right) = limits(run.rows().map(|row| row[0]))?;
        for (i, column) in columns.iter().enumerate() {
            let points: Vec<_> = run
                .rows()
                .filter(|row| row[i + 1].is_finite())
                .map(|row| [row[0], row[i + 1]])
                .collect();
            if points.is_empty() {
                continue;
            }
            let (low, high) = limits(points.iter().map(|p| p[1]))?;
            let plot = Plot {
                left,
                right,
                low,
                high,
            };
            plot.axes(&mut out, i + usize::from(xy), "时间 (s)", &column.label)?;
            plot.line(&mut out, &points, "#007a72")?;
            writeln!(out, "</g>")?;
        }
    }
    writeln!(out, "</svg>")?;
    out.flush()
}

fn limits(values: impl Iterator<Item = f64>) -> io::Result<(f64, f64)> {
    let (min, max) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    });
    if !min.is_finite() || !max.is_finite() {
        return Err(io::Error::other("缺少有效曲线数据"));
    }
    let padding = if max == min {
        (min.abs() * 0.05).max(0.01)
    } else {
        (max - min) * 0.04
    };
    Ok((min - padding, max + padding))
}

struct Plot {
    left: f64,
    right: f64,
    low: f64,
    high: f64,
}

impl Plot {
    fn x(&self, x: f64) -> f64 {
        (x - self.left) * WIDTH / (self.right - self.left)
    }
    fn y(&self, y: f64) -> f64 {
        (self.high - y) * HEIGHT / (self.high - self.low)
    }

    fn axes(&self, out: &mut impl Write, i: usize, x: &str, y: &str) -> io::Result<()> {
        let x = escape(x);
        let y = escape(y);
        writeln!(
            out,
            r##"<g transform="translate(100 {})"><text y="-14" font-weight="600">{y}</text><text x="433" y="262" text-anchor="middle">{x}</text>"##,
            94 + i * 308
        )?;
        for n in 0..=4 {
            let f = n as f64 / 4.;
            let (x, y) = (f * WIDTH, (1. - f) * HEIGHT);
            writeln!(
                out,
                r##"<path d="M0 {y}H{WIDTH} M{x} 0V{HEIGHT}" stroke="#dfe5ec"/>
<text x="{x}" y="236" text-anchor="middle">{:.3}</text>
<text x="-9" y="{}" text-anchor="end">{:.4}</text>"##,
                self.left + f * (self.right - self.left),
                y + 4.,
                self.low + f * (self.high - self.low)
            )?;
        }
        Ok(())
    }

    fn line(&self, out: &mut impl Write, points: &[[f64; 2]], color: &str) -> io::Result<()> {
        write!(
            out,
            r#"<polyline fill="none" stroke="{color}" stroke-width="1.8" points=""#
        )?;
        for block in points.chunks(points.len().div_ceil(1600)) {
            let mut lo = block[0];
            let mut hi = lo;
            for &p in block {
                if p[1] < lo[1] {
                    lo = p;
                }
                if p[1] > hi[1] {
                    hi = p;
                }
            }
            if lo[0] > hi[0] {
                std::mem::swap(&mut lo, &mut hi);
            }
            for [x, y] in [lo, hi] {
                write!(out, "{:.2},{:.2} ", self.x(x), self.y(y))?;
            }
        }
        writeln!(out, "\"/>")
    }
}
