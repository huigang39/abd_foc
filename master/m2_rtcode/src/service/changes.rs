use super::*;

pub(super) fn fingerprint(project: &Value) -> String {
    crate::compiler::sha256(crate::model::canonical(project).as_bytes())
}

impl ProjectService {
    pub(super) fn start_tracking(&mut self) {
        self.build_baseline = crate::project_schema::compact_project(&self.configuration);
        self.build_baseline_fingerprint = fingerprint(&self.build_baseline);
        self.saved_fingerprint = self.build_baseline_fingerprint.clone();
    }

    pub(super) fn accept_build(&mut self) {
        self.build_baseline = crate::project_schema::compact_project(&self.configuration);
        self.build_baseline_fingerprint = fingerprint(&self.build_baseline);
    }
}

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
