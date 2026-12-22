//! Input schemas of the tools, from the contracts of the API.

use serde_json::{Map, Value, json};
use utoipa::ToSchema;

/// The JSON schema of a request body. References are written out, because MCP clients do not
/// all follow them.
pub fn body<T: ToSchema>() -> Value {
    let mut referenced = Vec::new();
    T::schemas(&mut referenced);
    let referenced: Map<String, Value> = referenced
        .into_iter()
        .map(|(name, schema)| (name, json!(schema)))
        .collect();
    inline(json!(T::schema()), &referenced)
}

fn inline(schema: Value, referenced: &Map<String, Value>) -> Value {
    match schema {
        Value::Object(fields) => {
            if let Some(name) = fields.get("$ref").and_then(Value::as_str) {
                let name = name.rsplit('/').next().unwrap_or_default();
                return inline(referenced[name].clone(), referenced);
            }
            let mut fields: Map<String, Value> = fields
                .into_iter()
                .map(|(name, value)| (name, inline(value, referenced)))
                .collect();
            if let Some(Value::Array(parts)) = fields.remove("allOf") {
                return merge(parts);
            }
            Value::Object(fields)
        }
        Value::Array(items) => items
            .into_iter()
            .map(|item| inline(item, referenced))
            .collect(),
        other => other,
    }
}

/// One object with the fields of all `parts`, which is what `serde(flatten)` puts on the wire.
fn merge(parts: Vec<Value>) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for mut part in parts {
        if let Value::Object(fields) = part["properties"].take() {
            properties.extend(fields);
        }
        if let Value::Array(names) = part["required"].take() {
            required.extend(names);
        }
    }
    json!({ "type": "object", "properties": properties, "required": required })
}

#[cfg(test)]
mod tests {
    use networthdb_contracts::{CreateAccountRequest, UpdateTransactionsRequest};

    use super::*;

    #[test]
    fn writes_out_references_and_flattened_fields() {
        let account = body::<CreateAccountRequest>();
        let kinds = &account["properties"]["accountType"]["enum"];
        assert_eq!(kinds[1], "credit_card");
        let item = &body::<UpdateTransactionsRequest>()["properties"]["items"]["items"];
        assert!(item["properties"]["id"].is_object());
        assert!(item["properties"]["description"].is_object());
        let required = item["required"].as_array().expect("names");
        assert!(required.contains(&json!("id")) && required.contains(&json!("amount")));
        for schema in [account.to_string(), item.to_string()] {
            assert!(
                !schema.contains("$ref") && !schema.contains("allOf"),
                "{schema}"
            );
        }
    }
}
