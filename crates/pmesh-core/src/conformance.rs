//! The pass rule of the shared format, used by the native test and by the browser test.

use glam::DVec3;
use serde_json::Value;

use crate::Document;
use crate::measure::measure;

/// Whether two JSON values say the same. The order of fields and the way numbers are written do not count.
pub fn same_json(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a == b || a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_json(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same_json(v, w)))
        }
        _ => a == b,
    }
}

/// Runs one fixture, given the text of its `.pmesh` and `.expected.json` files. Both results are a line of
/// text for the log.
pub fn check(pmesh: &str, expected: &str) -> Result<String, String> {
    let json = |text: &str| -> Result<Value, String> {
        serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))
    };
    let Value::Object(expected) = json(expected)? else { return Err("unreadable expected file".into()) };
    let parsed = Document::parse(pmesh);
    if let Some(code) = expected.get("error") {
        if code != "E_INVALID" {
            return Err(format!("this test does not know the error {code}"));
        }
        return match parsed {
            Ok(_) => Err("expected an error, but the document was accepted".into()),
            Err(problems) => Ok(problems.join(" | ")),
        };
    }

    let doc = parsed.map_err(|problems| problems.join(" | "))?;
    let saved = doc.to_text();
    if !same_json(&json(pmesh)?, &json(&saved)?) {
        return Err("saving changed the document".into());
    }
    if Document::parse(&saved).as_ref() != Ok(&doc) {
        return Err("loading the saved document gave another one".into());
    }

    let scene = doc.scene();
    let got = measure(&scene.mesh);
    let mut line = Vec::new();
    for (key, want) in &expected {
        let number = || want.as_f64().ok_or_else(|| format!("the expected {key} is not a number"));
        let count = |got: usize| Ok::<_, String>((number()? == got as f64, got.to_string()));
        // Written so that NaN fails.
        let close = |got: f64| {
            let want = number()?;
            Ok::<_, String>(((got - want).abs() <= 1e-3 * want.abs(), got.to_string()))
        };
        let (ok, shown) = match key.as_str() {
            "level" if want == 1 => continue,
            "vertices" => count(got.vertices)?,
            "edges" => count(got.edges)?,
            "faces" => count(got.faces)?,
            "closed" => (want == got.closed, got.closed.to_string()),
            "volume" => close(got.volume)?,
            "area" => close(got.area)?,
            "bbox" => {
                let corner = |i: usize| -> Option<DVec3> {
                    let list: Vec<f64> =
                        want[i].as_array()?.iter().map(Value::as_f64).collect::<Option<_>>()?;
                    Some(<[f64; 3]>::try_from(list).ok()?.into())
                };
                let (min, max) = corner(0).zip(corner(1)).ok_or("unreadable expected bounding box")?;
                let b = got.bounds.ok_or("there is no bounding box")?;
                let limit = 1e-3 * min.distance(max);
                let off = (b.min - min).abs().max((b.max - max).abs()).max_element();
                (off <= limit, format!("{} to {}", b.min, b.max))
            }
            _ => return Err(format!("this test does not know the expected key \"{key}\"")),
        };
        if !ok {
            return Err(format!("{key} is {shown}, expected {want}"));
        }
        line.push(format!("{key} {shown}"));
    }
    line.extend(scene.issues);
    Ok(line.join(", "))
}
