//! Small contributor-original checks, separate from every timed run. MIT OR Apache-2.0.
use misterdiagram_engine::Session;
use misterdiagram_vsdx::evaluate::{Evaluator, Scope};
use serde_json::{Value, json};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run(s: &mut Session, label: &str, command: &str, params: Value) -> Result<Value> {
    let reply = s.execute(command, &params).map_err(|e| format!("{label}/{command}: {e}"))?;
    println!("{}", json!({"label":label,"command":command,"reply":reply,"unsaved":s.has_unsaved_changes(),"journal":s.journal().len()}));
    Ok(reply)
}

fn save(s: &mut Session, dir: &Path, name: &str) -> Result<()> {
    run(s, name, "file.save", json!({"path":dir.join(format!("{name}.vsdx"))}))?;
    Ok(())
}

fn refused(s: &mut Session, label: &str, command: &str, params: Value) -> Result<()> {
    let doc = s.document().clone();
    let selection = s.selection().clone();
    let unsaved = s.has_unsaved_changes();
    let journal = |s: &Session| s.journal().iter().map(|e| (e.command.clone(), e.params.clone())).collect::<Vec<_>>();
    let before = journal(s);
    let err = s.execute(command, &params).err().ok_or("unexpected command success")?;
    if &doc != s.document() || &selection != s.selection() || journal(s) != before || unsaved != s.has_unsaved_changes() {
        return Err(format!("rollback changed session: {label}").into());
    }
    println!("{}", json!({"label":label,"command":command,"error":err.to_string(),"rollback":true}));
    Ok(())
}

fn user_cell(s: &mut Session, id: u32, name: &str) -> Result<()> {
    run(s, "user section", "sheet.section.add", json!({"id":id,"section":"User"}))?;
    run(s, "user row", "sheet.row.add", json!({"id":id,"section":"User","row_name":name}))?;
    Ok(())
}

fn dependencies(dir: &Path) -> Result<()> {
    let s = &mut Session::new();
    for i in 1..=10 {
        run(s, "seed", "shape.draw.rect", json!({"x":i,"y":2,"width":2,"height":1}))?;
    }
    user_cell(s, 4, "Choice")?;
    user_cell(s, 5, "Next")?;
    run(s, "branch", "sheet.set", json!({"id":4,"name":"User.Choice","formula":"IF(Sheet.1!Width>1,Sheet.2!Width,Sheet.3!Width)"}))?;
    run(s, "chain", "sheet.set", json!({"id":5,"name":"User.Next","formula":"Sheet.4!User.Choice*2"}))?;
    for id in 6..=10 {
        user_cell(s, id, "Fan")?;
        run(s, "fan", "sheet.set", json!({"id":id,"name":"User.Fan","formula":"Sheet.5!User.Next+1"}))?;
    }
    let read = |s: &mut Session, label| -> Result<()> {
        for (id, name) in [(4, "User.Choice"), (5, "User.Next"), (10, "User.Fan")] {
            run(s, label, "sheet.get", json!({"id":id,"name":name}))?;
        }
        Ok(())
    };
    read(s, "before switch")?;
    run(s, "switch input", "sheet.set", json!({"id":1,"name":"Width","value":0.5}))?;
    read(s, "after switch")?;
    run(s, "inactive input", "sheet.set", json!({"id":2,"name":"Width","value":7}))?;
    read(s, "inactive")?;
    run(s, "active input", "sheet.set", json!({"id":3,"name":"Width","value":4}))?;
    read(s, "propagate")?;
    run(s, "same number", "sheet.set", json!({"id":4,"name":"User.Choice","formula":"Sheet.3!Width+0"}))?;
    read(s, "rewritten")?;
    let colors = s.document().colors.len();
    run(s, "color literal", "sheet.set", json!({"id":1,"name":"FillForegnd","formula":"RGB(12,34,56)"}))?;
    run(s, "color read", "sheet.get", json!({"id":1,"name":"FillForegnd"}))?;
    println!("{}", json!({"label":"palette","before":colors,"after":s.document().colors.len()}));
    save(s, dir, "before-rollback")?;
    refused(s, "invalid shape", "shape.move", json!({"id":999,"x":1,"y":4}))?;
    refused(
        s,
        "bad batch",
        "engine.batch",
        json!({"commands":[
            {"command":"sheet.set","params":{"id":3,"name":"Width","value":6}},
            {"command":"shape.move","params":{"id":999,"x":1,"y":4}}
        ]}),
    )?;
    save(s, dir, "after-rollback")?;
    run(
        s,
        "good batch",
        "engine.batch",
        json!({"commands":[
            {"command":"sheet.set","params":{"id":3,"name":"Width","value":6}},
            {"command":"shape.text","params":{"id":1,"text":"batched"}}
        ]}),
    )?;
    read(s, "batch")?;
    run(s, "undo", "edit.undo", json!({}))?;
    read(s, "undone")?;
    run(s, "redo", "edit.redo", json!({}))?;
    read(s, "redone")?;
    user_cell(s, 1, "Lookup")?;
    run(s, "surviving reference", "sheet.set", json!({"id":1,"name":"User.Lookup","formula":"IFERROR(Sheet.10!Width,99)"}))?;
    run(s, "provider exists", "sheet.get", json!({"id":1,"name":"User.Lookup"}))?;
    run(s, "delete", "shape.delete", json!({"id":10}))?;
    run(s, "provider missing", "sheet.get", json!({"id":1,"name":"User.Lookup"}))?;
    run(s, "reuse", "shape.draw.rect", json!({"x":2,"y":1,"width":1,"height":1}))?;
    run(s, "provider replaced", "sheet.get", json!({"id":1,"name":"User.Lookup"}))?;
    save(s, dir, "dependencies")
}

fn connector(dir: &Path) -> Result<()> {
    let s = &mut Session::new();
    run(s, "page", "page.size", json!({"width":20,"height":20}))?;
    run(s, "route", "sheet.set", json!({"scope":"page","name":"RouteStyle","value":1}))?;
    for x in [1, 5] {
        run(s, "box", "shape.draw.rect", json!({"x":x,"y":6,"width":1.5,"height":1.5}))?;
    }
    run(s, "connector", "master.drop", json!({"master":2,"x":4,"y":8}))?;
    for (end, target) in [("begin", 1), ("end", 2)] {
        run(s, "glue", "connect.dynamic", json!({"id":3,"end":end,"target":target}))?;
    }
    run(s, "fixed", "sheet.set", json!({"id":3,"name":"ConFixedCode","value":2}))?;
    run(s, "local pin", "sheet.set", json!({"id":3,"name":"LocPinX","formula":"Width*0.5+Sheet.1!PinX-1.75","force":true}))?;
    for (label, x) in [("initial", None), ("away", Some(2.75)), ("back", Some(1.75))] {
        if let Some(x) = x {
            run(s, label, "shape.move", json!({"id":1,"x":x,"y":6.75}))?;
        }
        let page = s.document().pages.first().ok_or("missing page")?;
        let connector = page.shapes.iter().find(|s| s.id == 3).ok_or("missing connector")?;
        let local = connector
            .sheet
            .sections
            .iter()
            .find(|s| s.name == "Geometry" && s.index.unwrap_or(0) == 0)
            .and_then(|s| s.rows.iter().find(|r| r.index == Some(1)))
            .and_then(|r| r.cells.iter().find(|c| c.name == "X"))
            .map(|c| json!({"v":c.value,"f":c.formula,"u":c.units,"e":c.error}));
        let mut e = Evaluator::new(s.document()).map_err(|e| e.to_string())?;
        let value = e.evaluate(Scope::PageShape { page: page.id, shape: 3 }, "Geometry1.X1").text();
        println!("{}", json!({"label":label,"local_x1":local,"effective_x1":value}));
        save(s, dir, label)?;
    }
    Ok(())
}

fn instances(dir: &Path) -> Result<()> {
    let s = &mut Session::new();
    run(s, "block", "shape.draw.rect", json!({"x":1,"y":1,"width":2,"height":1}))?;
    let result = run(s, "new master", "master.new_from_shape", json!({"id":1,"name":"Block"}))?;
    let master = result.get("master").ok_or("missing master")?;
    for i in 2..=9 {
        run(s, "placement", "master.drop", json!({"master":master,"x":i,"y":4}))?;
    }
    run(s, "resize", "shape.resize", json!({"id":3,"width":4,"height":2}))?;
    run(s, "inherit", "shape.resize", json!({"id":3,"width":2,"height":1}))?;
    save(s, dir, "instances")
}

fn failure(dir: &Path) -> Result<()> {
    let s = &mut Session::new();
    for x in [2, 5] {
        run(s, "endpoint", "shape.draw.rect", json!({"x":x,"y":5,"width":1.5,"height":1,"text":"end"}))?;
    }
    run(s, "port", "shape.connection.add", json!({"id":1,"x":"Width*0.5","y":"Height*0.5"}))?;
    run(s, "link", "shape.draw.line", json!({"x1":4,"y1":3,"x2":6,"y2":3}))?;
    run(s, "begin", "connect.static", json!({"id":3,"end":"begin","target":1,"point":"Connections.X1"}))?;
    run(s, "end", "connect.dynamic", json!({"id":3,"end":"end","target":2}))?;
    refused(s, "invalid endpoint", "sheet.set", json!({"id":1,"name":"Connections.Y1","formula":"Height/0"}))?;
    run(s, "endpoint read", "sheet.get", json!({"id":1,"name":"Connections.Y1"}))?;
    user_cell(s, 1, "Warning")?;
    run(s, "stored warning", "sheet.set", json!({"id":1,"name":"User.Warning","value":42,"formula":"1/0"}))?;
    save(s, dir, "warning")
}

fn main() -> Result<()> {
    let arg = std::env::args_os().nth(1).ok_or("new output directory required")?;
    let dir = Path::new(&arg);
    std::fs::create_dir(dir)?;
    dependencies(dir)?;
    connector(dir)?;
    instances(dir)?;
    failure(dir)
}
