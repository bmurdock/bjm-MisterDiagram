//! Recover every page-scoped identity from a drawing wider than the inspection budget.
use misterdiagram_mcp::{headless::Headless, tools::call_tool};
use serde_json::{Value, json};

fn inspect(backend: &mut Headless, args: &Value) -> Value {
    let result = call_tool(backend, "inspect_document", args).to_value();
    assert_eq!(result["isError"], false, "{result}");
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(text.len() <= 65536);
    serde_json::from_str(text).unwrap()
}
fn rect(s: &mut Headless) {
    s.session.execute("shape.draw.rect", &json!({"x":1,"y":1,"width":2,"height":1})).unwrap();
}

#[test]
fn first_unfiltered_outline_walks_large_page_connector_and_empty_page() {
    let mut s = Headless::new();
    rect(&mut s);
    s.session
        .edit_document(|d, _| {
            let shapes = &mut d.pages[0].shapes;
            let template = shapes[0].clone();
            for id in 2..=90 {
                let mut shape = template.clone();
                shape.id = id;
                shape.name_u = format!("{id}-{}", "日本語".repeat(200));
                shapes.push(shape);
            }
            Ok(())
        })
        .unwrap();
    s.session.execute("connector.add", &json!({"from":1,"to":2})).unwrap();
    s.session.execute("page.add", &json!({"name":"Empty"})).unwrap();

    let mut args = json!({});
    let mut ids = Vec::new();
    let mut links = Vec::new();
    let mut empty_pages = Vec::new();
    let mut cursors = std::collections::BTreeSet::new();
    loop {
        let chunk = inspect(&mut s, &args);
        for page in chunk["pages"].as_array().unwrap() {
            let shapes = page["shapes"].as_array().unwrap();
            if shapes.is_empty() {
                empty_pages.push(page["page"].clone());
            } else {
                assert_eq!(page["page"], 1);
                ids.extend(shapes.iter().map(|v| v["id"].as_u64().unwrap()));
            }
            links.extend(page["links"].as_array().unwrap().iter().cloned());
        }
        let Some(cursor) = chunk["next_cursor"].as_str() else { break };
        assert!(cursors.insert(cursor.to_owned()) && cursors.len() < 10);
        args["cursor"] = json!(cursor);
    }
    assert!(cursors.len() >= 2);
    assert_eq!(ids, (1..=91).collect::<Vec<_>>());
    assert_eq!(links, [json!({"id":91,"begin":1,"end":2})]);
    assert_eq!(empty_pages, [json!(2)]);
}

#[test]
fn huge_label_can_be_discovered_and_invalid_cursors_are_rejected() {
    let mut s = Headless::new();
    rect(&mut s);
    rect(&mut s);
    s.session.execute("shape.text", &json!({"id":1,"text":r#""\""#.repeat(18000)})).unwrap();
    let first = inspect(&mut s, &json!({"limit":1}));
    let shape = &first["pages"][0]["shapes"][0];
    assert_eq!(shape["id"], 1);
    assert_eq!(shape["truncated_fields"], json!(["text"]));
    assert!(shape["text"].as_str().unwrap().len() <= 256);
    let cursor = &first["next_cursor"];
    assert!(cursor.is_string());
    let second = inspect(&mut s, &json!({"cursor":cursor,"limit":1}));
    assert_eq!(second["pages"][0]["shapes"][0]["id"], 2);
    assert!(second.get("next_cursor").is_none());

    for invalid in [
        json!({"cursor":cursor,"page":1}),
        json!({"cursor":"bad"}),
        json!({"limit":0}),
        json!({"limit":1001}),
        json!({"sections":["listing"],"limit":1}),
    ] {
        assert_eq!(call_tool(&mut s, "inspect_document", &invalid).to_value()["isError"], true, "{invalid}");
    }
    rect(&mut s);
    assert_eq!(call_tool(&mut s, "inspect_document", &json!({"cursor":cursor})).to_value()["isError"], true);
}

#[test]
fn sparse_ids_resume_at_the_next_matching_shape() {
    let mut s = Headless::new();
    for text in ["keep first", "deleted", "skip", "keep last"] {
        s.session.execute("shape.draw.rect", &json!({"x":1,"y":1,"width":2,"height":1,"text":text})).unwrap();
    }
    s.session.execute("shape.delete", &json!({"id":2})).unwrap();
    let first = inspect(&mut s, &json!({"find":"keep","limit":1}));
    assert_eq!(first["pages"][0]["shapes"][0]["id"], 1);
    assert!(first["next_cursor"].is_string());
    let last = inspect(&mut s, &json!({"find":"keep","limit":1,"cursor":first["next_cursor"]}));
    assert_eq!(last["pages"][0]["shapes"][0]["id"], 4);
    assert!(last.get("next_cursor").is_none());
}

#[test]
fn targeted_walk_preserves_requested_order_and_groups_duplicate_links_once() {
    let mut s = Headless::new();
    rect(&mut s);
    rect(&mut s);
    s.session.execute("connector.add", &json!({"from":1,"to":2})).unwrap();
    let mut args = json!({"page":1,"ids":[3,2,3],"limit":1});
    let mut ids = Vec::new();
    let mut links = Vec::new();
    for index in 0..3 {
        let chunk = inspect(&mut s, &args);
        let page = &chunk["pages"][0];
        ids.push(page["shapes"][0]["id"].clone());
        links.extend(page["links"].as_array().unwrap().iter().cloned());
        if index < 2 {
            args["cursor"] = chunk["next_cursor"].as_str().unwrap().into();
        } else {
            assert!(chunk.get("next_cursor").is_none());
        }
    }
    assert_eq!(ids, [json!(3), json!(2), json!(3)]);
    assert_eq!(links, [json!({"id":3,"begin":1,"end":2})]);
}
