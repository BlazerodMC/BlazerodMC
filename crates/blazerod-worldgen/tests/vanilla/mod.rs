//! The cases hold no copy of the datapack: where one needs a part of it, they hold
//! `{"$vanilla": [registry, name, JSON pointer]}`.

use serde_json::Value;

/// Puts in the place of each reference the part of `entries` (`datapack_entries.json`) it names.
pub fn resolve(value: &mut Value, entries: &Value) {
    if let Some(place) = value.get("$vanilla") {
        let part = |i: usize| place[i].as_str().unwrap_or_default();
        let found = entries[part(0)][part(1)]
            .as_str()
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .and_then(|entry| entry.pointer(part(2)).cloned());
        *value = found.unwrap_or_else(|| panic!("nothing at {place} in the datapack"));
        return;
    }
    match value {
        Value::Array(values) => values.iter_mut().for_each(|v| resolve(v, entries)),
        Value::Object(fields) => fields.values_mut().for_each(|v| resolve(v, entries)),
        _ => {}
    }
}
