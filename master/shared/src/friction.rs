use serde_json::Value;

pub struct FrictionCurve {
    pub samples: Vec<[f64; 2]>,
    pub model: Vec<[f64; 2]>,
    pub bound: f64,
}

pub mod curve {
    pub use super::{FrictionCurve, fit};
}

pub fn fit(result: &Value) -> Option<FrictionCurve> {
    let coulomb = result["coulomb"].as_f64()?;
    let viscous = result["viscous"].as_f64()?;
    let bias = result["bias"].as_f64()?;
    let positive = result["positive"].as_f64()?;
    let negative = result["negative"].as_f64()?;
    let width = result["width"].as_f64()?;
    let mut samples = result["samples"]
        .as_array()?
        .iter()
        .map(|p| Some([p[0].as_f64()?, p[1].as_f64()?]))
        .collect::<Option<Vec<_>>>()?;
    samples.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let (min, max) = if samples.is_empty() {
        let bound = result["modelBound"].as_f64()?;
        (-bound, bound)
    } else {
        (samples.first()?[0], samples.last()?[0])
    };
    if width < 0.0
        || (width == 0.0 && (positive != 0.0 || negative != 0.0))
        || min >= 0.0
        || max <= 0.0
    {
        return None;
    }
    let bound = (-min).max(max);
    let model = (-384i32..=384)
        .filter(|i| *i != 0)
        .map(|i| {
            let velocity = if i < 0 { -min } else { max } * f64::from(i) / 384.;
            let current = if width > 0.0 {
                let peak = if velocity < 0. { negative } else { positive };
                let ratio = velocity / width;
                let weight = if ratio.abs() < 8. {
                    (-ratio * ratio).exp()
                } else {
                    0.
                };
                (coulomb + (peak - coulomb) * weight).copysign(velocity) + viscous * velocity + bias
            } else {
                coulomb.copysign(velocity) + viscous * velocity + bias
            };
            [velocity, current]
        })
        .collect::<Vec<_>>();
    Some(FrictionCurve {
        samples,
        model,
        bound,
    })
}
