//! The last opened/compiled project and the last save are independent baselines.
use super::*;

pub(super) fn fingerprint(project: &Value) -> String {
    crate::compiler::sha256(crate::model::canonical(project).as_bytes())
}

impl ProjectService {
    pub(super) fn start_tracking(&mut self) {
        self.build_baseline = crate::project_v3::compact_to_v3(&self.configuration);
        self.saved_fingerprint = fingerprint(&self.build_baseline);
    }

    pub(super) fn accept_build(&mut self) {
        self.build_baseline = crate::project_v3::compact_to_v3(&self.configuration);
    }
}

// An indexed edit is applied via SDO. Advance just the affected leaves, including
// derived values, without accepting unrelated edits to the same object or list.
pub(super) fn accept_indexed_edit(base: &mut Value, before: &Value, after: &Value) {
    if before == after {
        return;
    }
    match (base, before, after) {
        (Value::Object(base), Value::Object(old), Value::Object(new)) => {
            for key in old.keys().filter(|key| !new.contains_key(*key)) {
                base.remove(key);
            }
            for (key, value) in new {
                match (base.get_mut(key), old.get(key)) {
                    (Some(slot), Some(previous)) => accept_indexed_edit(slot, previous, value),
                    (_, None) => {
                        base.insert(key.clone(), value.clone());
                    }
                    // A newly added non-indexed parent is still a build change.
                    (None, Some(_)) => {}
                }
            }
        }
        (Value::Array(base), Value::Array(old), Value::Array(new))
            if old.len() == new.len() && base.len() == old.len() =>
        {
            for ((slot, previous), value) in base.iter_mut().zip(old).zip(new) {
                accept_indexed_edit(slot, previous, value);
            }
        }
        (slot, old, new) if slot == old => *slot = new.clone(),
        _ => {}
    }
}
