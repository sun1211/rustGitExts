//! Structural equality of plain data (what an answer is made of once it crossed a process boundary).

use serde_json::Value;

/// Whether `a` and `b` are the same plain data: primitives by value, arrays element by element, records key by key.
///
/// Numbers compare as numbers (`1` equals `1.0`, as in JavaScript). Key order never matters. `$SRC` can also tell
/// "a key holding `undefined`" from "no key"; JSON has no `undefined`, so that distinction cannot arise here.
pub fn is_same_data(a: &Value, b: &Value) -> bool {
    match (a, b) {
        // 1. Two numbers are equal by numeric value (`Number(1)` vs `Number(1.0)` must match)
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        // 2. Arrays: same length and every element the same
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(left, right)| is_same_data(left, right))
        }
        // 3. Records: same key count and every key of `a` present in `b` with the same value
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(key, left)| y.get(key).is_some_and(|right| is_same_data(left, right)))
        }
        // 4. Everything else (null, bool, string, or two different kinds): plain equality, which is false across kinds
        _ => a == b,
    }
}
