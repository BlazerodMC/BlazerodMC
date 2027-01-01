//! What a criterion waits for (`CriteriaTriggers`), with the conditions of those which this
//! server fires. A criterion with another trigger, or a condition which is not looked at here,
//! waits for nothing: it is never met by mistake.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Trigger {
    /// `changed_dimension`: from and to which dimensions, any if not said.
    ChangedDimension {
        from: Option<String>,
        to: Option<String>,
    },
    /// `nether_travel`: back in the overworld, the square of the horizontal distance to where
    /// they left it within these.
    NetherTravel { least: f64, most: f64 },
}

/// The trigger of a criterion of an advancement file.
pub(super) fn read(criterion: &Value) -> Option<Trigger> {
    let kind = criterion.get("trigger")?.as_str()?;
    let conditions = criterion.get("conditions").and_then(Value::as_object);
    let condition = |name: &str| conditions.and_then(|all| all.get(name));
    let only = |names: &[&str]| {
        let mut all = conditions.into_iter().flatten();
        all.all(|(name, _)| names.contains(&name.as_str()))
    };
    match kind {
        "minecraft:changed_dimension" if only(&["from", "to"]) => {
            let name = |key| match condition(key) {
                Some(name) => name.as_str().map(|name| Some(name.to_owned())),
                None => Some(None),
            };
            Some(Trigger::ChangedDimension {
                from: name("from")?,
                to: name("to")?,
            })
        }
        "minecraft:nether_travel" if only(&["distance"]) => {
            let distance = match condition("distance") {
                Some(distance) => Some(distance.as_object()?),
                None => None,
            };
            if distance.is_some_and(|all| all.keys().any(|key| key != "horizontal")) {
                return None;
            }
            // `MinMaxBounds.Doubles`: one number, or the two ends.
            let bounds = distance.and_then(|all| all.get("horizontal"));
            let (least, most) = match bounds {
                Some(Value::Object(ends)) => (
                    ends.get("min").and_then(Value::as_f64),
                    ends.get("max").and_then(Value::as_f64),
                ),
                Some(exact) => (Some(exact.as_f64()?), exact.as_f64()),
                None => (None, None),
            };
            Some(Trigger::NetherTravel {
                least: least.map_or(0.0, |least| least * least),
                most: most.map_or(f64::INFINITY, |most| most * most),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger(text: &str) -> Option<Trigger> {
        read(&serde_json::from_str(text).unwrap())
    }

    #[test]
    fn a_condition_which_is_not_looked_at_is_never_met() {
        let travel = |distance: &str| {
            let text = format!(
                "{{\"trigger\":\"minecraft:nether_travel\",\"conditions\":{{\"distance\":{distance}}}}}"
            );
            trigger(&text)
        };
        let within = |least, most| Some(Trigger::NetherTravel { least, most });
        assert_eq!(
            travel("{\"horizontal\":{\"min\":3}}"),
            within(9.0, f64::INFINITY)
        );
        assert_eq!(travel("{\"horizontal\":{\"max\":4}}"), within(0.0, 16.0));
        assert_eq!(travel("{\"horizontal\":5}"), within(25.0, 25.0));
        assert_eq!(travel("{\"absolute\":{\"min\":3}}"), None);
        for text in [
            "{\"trigger\":\"minecraft:changed_dimension\",\"conditions\":{\"player\":{}}}",
            "{\"trigger\":\"minecraft:changed_dimension\",\"conditions\":{\"to\":1}}",
            "{\"trigger\":\"minecraft:impossible\"}",
        ] {
            assert_eq!(trigger(text), None, "{text}");
        }
    }
}
