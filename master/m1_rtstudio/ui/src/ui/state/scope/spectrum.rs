use std::{cell::Cell, collections::BTreeMap, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpectrumView {
    pub enabled: bool,
    pub points: usize,
    pub split_ratio: f32,
    pub band: Band,
}

impl Default for SpectrumView {
    fn default() -> Self {
        Self {
            enabled: false,
            points: 2048,
            split_ratio: 0.5,
            band: Band::default(),
        }
    }
}

#[derive(Default)]
pub struct SpectrumViews(BTreeMap<String, Rc<Cell<SpectrumView>>>);

impl SpectrumViews {
    pub fn panel(&mut self, id: &str) -> Rc<Cell<SpectrumView>> {
        self.0.entry(id.to_owned()).or_default().clone()
    }

    pub fn remove(&mut self, id: &str) {
        self.0.remove(id);
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.0.retain(|k, _| keep(k));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Band {
    pub start: f64,
    pub span: f64,
}

impl Band {
    pub fn bounded(self, limit: f64, bin: f64) -> Self {
        let span = if self.span <= 0. {
            limit
        } else {
            self.span.max(4. * bin).min(limit)
        };
        Self {
            start: self.start.clamp(0., (limit - span).max(0.)),
            span,
        }
    }

    pub fn zoom(self, anchor: f64, factor: f64, limit: f64, bin: f64) -> Self {
        let span = (self.span / factor).max(4. * bin).min(limit);
        Self {
            start: self.start + anchor.clamp(0., 1.) * (self.span - span),
            span,
        }
        .bounded(limit, bin)
    }

    pub fn pan(self, fraction: f64, limit: f64, bin: f64) -> Self {
        Self {
            start: self.start - self.span * fraction,
            ..self
        }
        .bounded(limit, bin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_pages_preserves_each_panels_spectrum() {
        let mut views = SpectrumViews::default();
        let main = views.panel("main");
        let saved = SpectrumView {
            enabled: true,
            points: 4096,
            split_ratio: 0.65,
            band: Band::default().bounded(500., 1.).zoom(0.6, 2., 500., 1.),
        };
        main.set(saved);
        drop(main);
        assert_eq!(views.panel("other").get(), SpectrumView::default());
        let restored = views.panel("main").get();
        assert_eq!(restored, saved);
        assert_eq!(restored.band.bounded(100., 1.).span, 100.);
        views.panel("main").set(SpectrumView {
            enabled: false,
            ..saved
        });
        assert!(!views.panel("main").get().enabled);
        assert_eq!(views.panel("main").get().points, 4096);
    }

    #[test]
    fn new_panels_and_new_projects_ignore_retired_views() {
        let mut views = SpectrumViews::default();
        let old = views.panel("main");
        old.set(SpectrumView {
            enabled: true,
            ..Default::default()
        });
        views.remove("main");
        assert_eq!(views.panel("main").get(), SpectrumView::default());
        views.panel("other").set(old.get());
        views.clear();
        old.set(SpectrumView {
            points: 8192,
            ..Default::default()
        });
        assert_eq!(views.panel("main").get(), SpectrumView::default());
        assert_eq!(views.panel("other").get(), SpectrumView::default());
    }

    #[test]
    fn frequency_zoom_preserves_focus_and_bounds() {
        let all = Band::default().bounded(500., 1.);
        let zoom = all.zoom(0.7, 2., 500., 1.);
        assert_eq!(zoom.start + 0.7 * zoom.span, 350.);
        for (drag, start) in [(2., 0.), (-2., 250.)] {
            let edge = zoom.pan(drag, 500., 1.);
            assert_eq!(
                edge,
                Band {
                    start,
                    span: zoom.span
                }
            );
            assert_eq!(edge.pan(drag, 500., 1.), edge);
            assert_eq!(edge.pan(-drag * 0.1, 500., 1.).span, zoom.span);
        }
        assert_eq!(zoom.zoom(0.3, 0.1, 500., 1.), all);
        assert_eq!(zoom.zoom(0.1, 10000., 500., 1.).span, 4.);
    }
}
