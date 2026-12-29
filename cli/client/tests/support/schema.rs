use serde_json::Value;

/// what is wrong with `value` under `schema`, whose references are in `root`. it
/// knows the keywords the catalogue uses and fails on any other, and it takes no
/// property that a schema with properties does not declare.
pub fn wrong(root: &Value, schema: &Value, value: &Value) -> Result<(), String> {
    let mut declared = Vec::new();
    check(root, schema, value, &mut declared)?;
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    // a schema that says nothing takes anything, such as a schema within `describe`.
    let says_nothing = match schema {
        Value::Object(rules) => rules.keys().all(|keyword| keyword == "description"),
        _ => schema == &Value::Bool(true),
    };
    match object.keys().find(|key| !declared.contains(*key)) {
        Some(key) if !says_nothing => Err(format!("{key} is not declared")),
        _ => Ok(()),
    }
}

/// checks `value` and collects the property names `schema` and its parts declare.
fn check(
    root: &Value,
    schema: &Value,
    value: &Value,
    declared: &mut Vec<String>,
) -> Result<(), String> {
    let Some(rules) = schema.as_object() else {
        return match schema {
            Value::Bool(true) => Ok(()),
            _ => Err(format!("{value} is refused")),
        };
    };
    let fail = |why: &str| Err(format!("{why}: {value}"));
    for (keyword, rule) in rules {
        match keyword.as_str() {
            "$schema" | "$defs" | "title" | "description" | "format" | "default" | "writeOnly"
            | "then" => {}
            "if" => {
                if check(root, rule, value, &mut Vec::new()).is_ok() {
                    check(root, &rules["then"], value, declared)?;
                }
            }
            "$ref" => {
                let name = rule.as_str().unwrap().strip_prefix("#/$defs/").unwrap();
                check(root, &root["$defs"][name], value, declared)?;
            }
            "type" => {
                let names: Vec<&str> = match rule {
                    Value::Array(names) => names.iter().filter_map(Value::as_str).collect(),
                    name => vec![name.as_str().unwrap()],
                };
                let is = |name: &str| match name {
                    "null" => value.is_null(),
                    "boolean" => value.is_boolean(),
                    "integer" => value.is_u64() || value.is_i64(),
                    "number" => value.is_number(),
                    "string" => value.is_string(),
                    "array" => value.is_array(),
                    "object" => value.is_object(),
                    other => panic!("unknown type {other}"),
                };
                if !names.into_iter().any(is) {
                    return fail("wrong type");
                }
            }
            "properties" => {
                for (name, rule) in rule.as_object().unwrap() {
                    declared.push(name.clone());
                    if let Some(value) = value.get(name) {
                        wrong(root, rule, value).map_err(|why| format!("{name}: {why}"))?;
                    }
                }
            }
            "required" => {
                if value.is_object()
                    && let Some(name) = rule
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|name| value.get(name.as_str().unwrap()).is_none())
                {
                    return fail(&format!("no {name}"));
                }
            }
            "additionalProperties" => {
                if rule == &Value::Bool(true) {
                    if let Some(object) = value.as_object() {
                        declared.extend(object.keys().cloned());
                    }
                    continue;
                }
                assert_eq!(rule, &Value::Bool(false));
                let known = rules.get("properties").and_then(Value::as_object);
                if let Some(object) = value.as_object()
                    && object
                        .keys()
                        .any(|key| known.is_none_or(|known| !known.contains_key(key)))
                {
                    return fail("an additional property");
                }
            }
            "items" => {
                for item in value.as_array().into_iter().flatten() {
                    wrong(root, rule, item)?;
                }
            }
            "enum" => {
                if !rule.as_array().unwrap().contains(value) {
                    return fail("not in the enum");
                }
            }
            "const" => {
                if rule != value {
                    return fail("not the constant");
                }
            }
            "allOf" => {
                for part in rule.as_array().unwrap() {
                    check(root, part, value, declared)?;
                }
            }
            "oneOf" | "anyOf" => {
                let mut matched = 0;
                for part in rule.as_array().unwrap() {
                    let mut names = Vec::new();
                    if check(root, part, value, &mut names).is_ok() {
                        matched += 1;
                        declared.extend(names);
                    }
                }
                if matched == 0 || (keyword == "oneOf" && matched > 1) {
                    return fail(&format!("{matched} of {keyword}"));
                }
            }
            "minimum" => {
                if value.as_i64().is_some_and(|n| n < rule.as_i64().unwrap()) {
                    return fail("below the minimum");
                }
            }
            "maximum" => {
                if value.as_u64().is_some_and(|n| n > rule.as_u64().unwrap()) {
                    return fail("above the maximum");
                }
            }
            "minItems" => {
                let least = usize::try_from(rule.as_u64().unwrap()).unwrap();
                if value.as_array().is_some_and(|items| items.len() < least) {
                    return fail("too few items");
                }
            }
            "maxItems" => {
                let most = usize::try_from(rule.as_u64().unwrap()).unwrap();
                if value.as_array().is_some_and(|items| items.len() > most) {
                    return fail("too many items");
                }
            }
            "minLength" => {
                let least = usize::try_from(rule.as_u64().unwrap()).unwrap();
                if value.as_str().is_some_and(|s| s.chars().count() < least) {
                    return fail("too short");
                }
            }
            "maxLength" => {
                let most = usize::try_from(rule.as_u64().unwrap()).unwrap();
                if value.as_str().is_some_and(|s| s.chars().count() > most) {
                    return fail("too long");
                }
            }
            "pattern" => {
                let pattern = rule.as_str().unwrap();
                if value
                    .as_str()
                    .is_some_and(|s| !super::matches_pattern(pattern, s))
                {
                    return fail("not of the pattern");
                }
            }
            other => panic!("the validator does not know {other}"),
        }
    }
    Ok(())
}
