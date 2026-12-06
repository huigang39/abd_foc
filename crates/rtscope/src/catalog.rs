use crate::Signal;
use rtcore::{MemoryVariable, Sample};
use std::sync::Arc;

#[derive(Default)]
pub struct SignalCatalog {
    variables: Vec<Arc<MemoryVariable>>,
    shape: Vec<Arc<MemoryVariable>>,
    standard: u32,
}

impl SignalCatalog {
    pub fn observe(&mut self, sample: &Sample) {
        if self.standard != (1 << Signal::ALL.len()) - 1 {
            for (index, signal) in Signal::ALL.iter().enumerate() {
                if self.standard & (1 << index) == 0 && signal.value(sample).is_finite() {
                    self.standard |= 1 << index;
                }
            }
        }
        if self.shape.len() == sample.variables.len()
            && self
                .shape
                .iter()
                .zip(sample.variables.iter())
                .all(|(known, reading)| {
                    Arc::ptr_eq(known, &reading.variable) || known == &reading.variable
                })
        {
            return;
        }
        self.shape.clear();
        for reading in sample.variables.iter() {
            self.shape.push(reading.variable.clone());
            if let Some(known) = self
                .variables
                .iter_mut()
                .find(|known| known.id == reading.variable.id)
            {
                *known = reading.variable.clone();
            } else {
                self.variables.push(reading.variable.clone());
            }
        }
    }

    pub fn signals(&self) -> Vec<Signal> {
        Signal::ALL
            .into_iter()
            .enumerate()
            .filter_map(|(index, signal)| (self.standard & (1 << index) != 0).then_some(signal))
            .chain(self.variables.iter().cloned().map(Signal::Memory))
            .collect()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}


