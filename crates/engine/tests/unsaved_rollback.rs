use misterdiagram_engine::Session;
use serde_json::{Value, json};
fn run(s: &mut Session, c: &str, p: Value) -> Value {
    s.execute(c, &p).unwrap()
}
fn out(name: &str) -> std::path::PathBuf {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/review-unsaved").join(std::process::id().to_string()).join(name);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    p
}
#[test]
fn writing_a_stencil_copy_keeps_the_drawing_path_and_discard_guard() {
    let mut session = Session::new();
    let drawing = out("stencil-source.vsdx");
    let stencil = out("stencil-copy.vssx");
    run(&mut session, "file.save", json!({"path":drawing}));
    run(&mut session, "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1}));
    run(&mut session, "file.save", json!({"path":stencil}));

    assert!(misterdiagram_vsdx::read(&stencil).unwrap().pages[0].shapes.is_empty());
    assert_eq!(session.document().pages[0].shapes.len(), 1);
    assert!(session.has_unsaved_changes());
    assert!(session.execute("file.new", &json!({})).unwrap_err().to_string().contains("discard"));
    assert!(session.execute("file.open", &json!({"path":stencil})).is_err());
    assert_eq!(run(&mut session, "stencil.list", json!({}))["stencils"][0]["path"], json!(drawing.canonicalize().unwrap()));

    run(&mut session, "file.open", json!({"path":stencil,"discard":true}));
    run(&mut session, "page.rename", json!({"page":1,"name":"Stencil properties"}));
    let native_save = out("native-stencil-save.vssx");
    run(&mut session, "file.save", json!({"path":native_save}));
    assert!(!session.has_unsaved_changes());
    assert_eq!(misterdiagram_vsdx::read(&native_save).unwrap().pages[0].name, "Stencil properties");
}

#[test]
fn projecting_over_an_open_drawing_with_a_stencil_extension_invalidates_its_save() {
    let mut session = Session::new();
    let drawing = out("misnamed-drawing.vssx");
    let mut doc = misterdiagram_model::skeleton::document(false);
    doc.pages[0].shapes.push(misterdiagram_model::skeleton::rectangle(1, 1., 1., 2., 1., "Drawing shape").unwrap());
    std::fs::write(&drawing, misterdiagram_vsdx::write(&doc).unwrap().bytes).unwrap();
    run(&mut session, "file.open", json!({"path":drawing}));
    assert!(!session.has_unsaved_changes());
    run(&mut session, "file.save", json!({"path":drawing}));
    assert!(session.has_unsaved_changes());
    assert!(session.execute("file.new", &json!({})).is_err());
}

#[test]
fn failed_save_and_failed_discard_preserve_dirty_revision() {
    let mut s = Session::new();
    run(&mut s, "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1}));
    let path = out("directory.vsdx");
    std::fs::create_dir_all(&path).unwrap();
    let before = s.document().clone();
    let journal = s.journal().len();
    assert!(s.execute("file.save", &json!({"path":path})).is_err());
    assert!(s.execute("file.new", &json!({"discard":true,"metric":42})).is_err());
    assert_eq!(s.document(), &before);
    assert_eq!(s.journal().len(), journal);
    assert!(s.has_unsaved_changes());
    run(&mut s, "edit.undo", json!({}));
    assert!(!s.has_unsaved_changes());
    run(&mut s, "edit.redo", json!({}));
    assert!(s.has_unsaved_changes());
}
#[test]
fn saved_branch_ids_and_compound_revisions_stay_distinct() {
    let mut s = Session::new();
    run(&mut s, "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1,"text":"first","fill":{"color":"#123456"}}));
    run(&mut s, "file.save", json!({"path":out("branch.vsdx")}));
    assert!(!s.has_unsaved_changes());
    run(&mut s, "edit.undo", json!({}));
    assert!(s.has_unsaved_changes());
    run(&mut s, "edit.redo", json!({}));
    assert!(!s.has_unsaved_changes());
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1,"text":"second","fill":{"color":"#123456"}}));
    assert!(s.has_unsaved_changes());
    run(&mut s, "file.save", json!({"path":out("branch.vsdx")}));
    s.execute_batch(&json!({"commands":[{"command":"shape.inspect","params":{"id":1,"cells":["Width"]}},{"command":"stencil.open","params":{"builtin":"network"}}]})).unwrap();
    assert!(!s.has_unsaved_changes());
    run(&mut s, "edit.undo", json!({}));
    assert!(!s.has_unsaved_changes());
    run(&mut s, "edit.redo", json!({}));
    assert!(!s.has_unsaved_changes());
}
#[test]
fn batches_reject_direct_and_delegated_writes_without_changing_files_or_session() {
    let mut s = Session::new();
    run(&mut s, "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1}));
    let drawing = out("original.vsdx");
    run(&mut s, "file.save", json!({"path":drawing}));
    let original = s.document().clone();
    let preview = out("existing.svg");
    std::fs::write(&preview, "existing deliverable").unwrap();
    for (command, path) in [("file.save", &drawing), ("file.export", &preview)] {
        let bytes = std::fs::read(path).unwrap();
        let write = json!({"command":command,"params":{"path":path}});
        for item in [write.clone(), json!({"command":"engine.execute","params":write})] {
            let commands = json!({"commands":[
                {"command":"shape.text","params":{"id":1,"text":"draft"}},
                item,
                {"command":"shape.inspect","params":{"id":999}}
            ]});
            let error = s.execute("engine.batch", &commands).unwrap_err().to_string();
            assert!(error.contains("command 2") && error.contains("after the batch succeeds"), "{error}");
            assert_eq!(std::fs::read(path).unwrap(), bytes);
            assert_eq!(s.document(), &original);
            assert!(!s.has_unsaved_changes());
        }
    }
}

#[test]
fn final_batch_response_budget_preserves_saved_revision() {
    let mut s = Session::new();
    let path = out("budget-original.vsdx");
    run(&mut s, "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1}));
    run(&mut s, "file.save", json!({"path":path}));
    let original = s.document().clone();
    let registry = run(&mut s, "engine.commands", json!({}));
    let escaped_entry = serde_json::to_string(&registry.to_string()).unwrap().len();
    let count = 1024 * 1024 / escaped_entry + 1;
    let mut results = vec![json!({"id":1})];
    results.extend(std::iter::repeat_n(registry, count));
    let payload = json!({"results":results,"references":{}});
    assert!(serde_json::to_vec(&payload).unwrap().len() < 1024 * 1024);
    let envelope = json!({"content":[{"type":"text","text":payload.to_string()}],"isError":false});
    assert!(serde_json::to_vec(&envelope).unwrap().len() > 1024 * 1024);
    let mut commands = vec![json!({"command":"shape.text","params":{"id":1,"text":"unpublished"}})];
    commands.extend((0..count).map(|_| json!({"command":"engine.commands"})));
    let error = s.execute_batch(&json!({"commands":commands})).unwrap_err().to_string();
    assert!(error.contains("budget") && error.contains("fewer batch"), "{error}");
    assert_eq!(s.document(), &original);
    assert!(!s.has_unsaved_changes());
}
#[test]
fn stencil_copy_of_a_drawing_keeps_its_path_and_unsaved_changes() {
    let mut s = Session::new();
    let (drawing, stencil) = (out("kept.vsdx"), out("copy.vssx"));
    run(&mut s, "file.save", json!({"path":drawing}));
    run(&mut s, "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1}));
    let saved = run(&mut s, "file.save", json!({"path":stencil}));
    assert!(saved["warnings"][0].as_str().unwrap().contains("masters only"), "{saved}");
    assert_eq!(saved["warning_count"], saved["warnings"].as_array().unwrap().len());
    assert!(misterdiagram_vsdx::read(&stencil).unwrap().pages[0].shapes.is_empty());
    assert!(s.has_unsaved_changes(), "the shape is in no file");
    for (command, params) in [("file.new", json!({})), ("file.open", json!({"path":drawing}))] {
        assert!(s.execute(command, &params).unwrap_err().to_string().contains("discard"));
    }
    assert_eq!(s.document().pages[0].shapes.len(), 1);
    // A drawing that was saved stays saved after a stencil copy.
    run(&mut s, "file.save", json!({"path":drawing}));
    run(&mut s, "file.save", json!({"path":stencil}));
    assert!(!s.has_unsaved_changes());
}
#[test]
fn stencil_save_over_the_open_drawing_marks_it_unsaved() {
    let mut s = Session::new();
    let path = out("drawing-named.vssx");
    run(&mut s, "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1}));
    std::fs::write(&path, misterdiagram_vsdx::write(s.document()).unwrap().bytes).unwrap();
    run(&mut s, "file.open", json!({"path":path,"discard":true}));
    assert_eq!(s.document().pages[0].shapes.len(), 1);
    assert!(!s.has_unsaved_changes());
    run(&mut s, "file.save", json!({"path":path}));
    assert!(s.has_unsaved_changes());
}
#[test]
fn stencil_without_page_content_saves_as_before() {
    let mut s = Session::new();
    let path = out("masters.vssx");
    run(&mut s, "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1}));
    run(&mut s, "master.new_from_shape", json!({"id":1,"name":"Box"}));
    run(&mut s, "shape.delete", json!({"id":1}));
    let saved = run(&mut s, "file.save", json!({"path":path}));
    assert!(!saved["warnings"].to_string().contains("masters only"), "{saved}");
    assert!(!s.has_unsaved_changes());
    run(&mut s, "file.open", json!({"path":path}));
    run(&mut s, "page.rename", json!({"page":1,"name":"Renamed"}));
    run(&mut s, "file.save", json!({"path":path}));
    assert!(!s.has_unsaved_changes());
    // A second page is drawing content even when it is empty.
    run(&mut s, "page.add", json!({"name":"Two"}));
    run(&mut s, "file.save", json!({"path":path}));
    assert!(s.has_unsaved_changes());
}

#[test]
fn an_imported_page_can_lose_content_even_without_shapes() {
    use misterdiagram_model::{XmlElement, XmlNode, skeleton};
    let mut doc = skeleton::document(false);
    let part = doc.parts.get_mut(&doc.pages[0].part).unwrap();
    let contents = part.xml.as_mut().unwrap();
    contents.attributes.insert("xmlns:fixture".into(), "urn:fixture".into());
    contents.children.push(XmlNode::Element(XmlElement {
        name: "fixture:Metadata".into(),
        namespace: "urn:fixture".into(),
        children: vec![XmlNode::Text("page-only data".into())],
        ..Default::default()
    }));
    let drawing = out("page-content.vsdx");
    std::fs::write(&drawing, misterdiagram_vsdx::write(&doc).unwrap().bytes).unwrap();
    let mut s = Session::new();
    run(&mut s, "file.open", json!({"path":drawing}));
    assert!(s.document().pages[0].shapes.is_empty());
    let page = &s.document().parts[&s.document().pages[0].part];
    assert!(String::from_utf8_lossy(&page.bytes).contains("page-only data"));
    run(&mut s, "page.rename", json!({"page":1,"name":"Edited"}));
    let stencil = out("page-content.vssx");
    let saved = run(&mut s, "file.save", json!({"path":stencil}));
    assert!(misterdiagram_vsdx::read(&stencil).unwrap().pages[0].part.is_empty());
    assert!(s.has_unsaved_changes());
    assert_eq!(saved["stencil_projection"]["drawing_pages_omitted"], 1);
    assert_eq!(run(&mut s, "stencil.list", json!({}))["stencils"][0]["path"], json!(drawing.canonicalize().unwrap()));
    assert!(s.execute("file.new", &json!({})).is_err());
}
