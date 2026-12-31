//! Differential test installed only in disposable, generated-input builds. MIT OR Apache-2.0.
use super::*;
use std::{
    env, fs,
    io::{BufWriter, Write},
    path::PathBuf,
    ptr::from_ref,
};

// Set at the end of install_inheritance. Row and section names contribute too.
thread_local! { pub(super) static CHARGE: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) }; }

#[test]
fn compare_checkpoints() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(env::var_os("MD39_OUT").unwrap());
    let input = PathBuf::from(env::var_os("MD39_SEED").unwrap());
    let mut summary = fs::File::create(folder.join("counts"))?;
    for line in env::var("MD39_CASES")?.lines() {
        let mut fields = line.split_whitespace();
        let name = fields.next().unwrap();
        let [effective, indexed, indexed_bytes, charged_bytes] = std::array::from_fn(|_| fields.next().unwrap().parse::<usize>().unwrap());
        let doc = crate::read(input.join(name))?;
        let mut trace = BufWriter::new(fs::File::create(folder.join(format!("{name}.trace")))?);
        let mut e = Evaluator::with_cell_caps(&doc, effective, indexed)?;
        assert_eq!(e.cells.len(), indexed);
        assert_eq!(e.indexed_name_bytes, indexed_bytes);
        assert_eq!(CHARGE.get(), (effective, charged_bytes));
        // Count retained entries before requesting the public enumeration slices.
        let storage = md39_storage(&e);
        let mut names = 0;
        let mut resolved = 0;
        let mut evaluations = 0;

        // Addresses never leave this process. Assign stable ordinals in document order,
        // including static baselines, so equal-looking cells cannot mask a changed source.
        let mut cells = BTreeMap::new();
        let mut sections = BTreeMap::new();
        let mut rows = BTreeMap::new();
        for d in defaults::CELLS.iter() {
            cells.insert(from_ref(&d.cell), cells.len());
        }
        cells.insert(from_ref(&*PATH_CELL), cells.len());
        for sheet in e.sheets.values() {
            for cell in &sheet.cells {
                cells.insert(from_ref(cell), cells.len());
            }
            for section in &sheet.sections {
                sections.insert(from_ref(section), sections.len());
                for cell in &section.cells {
                    cells.insert(from_ref(cell), cells.len());
                }
                for row in &section.rows {
                    rows.insert(from_ref(row), rows.len());
                    for cell in &row.cells {
                        cells.insert(from_ref(cell), cells.len());
                    }
                }
            }
        }
        let source = |c: &Cell| cells[&from_ref(c)];
        let scopes: Vec<_> = e.scopes().collect();
        for scope in &scopes {
            let scope = *scope;
            writeln!(trace, "{scope:?} {:?}", e.master_source(scope))?;
            let explicit = e.named_cells(scope);
            let all = e.resolved_named_cells(scope);
            names += explicit.len();
            resolved += all.len();
            for entries in [explicit, all.as_slice()] {
                writeln!(trace, "{}", entries.len())?;
                for n in entries {
                    writeln!(
                        trace,
                        "{:?} {} {:?} {:?} {:?} {:?}",
                        n.name,
                        source(n.cell),
                        n.section.map(|s| sections[&from_ref(s)]),
                        n.row.map(|r| rows[&from_ref(r)]),
                        e.formula_origin(scope, &n.name),
                        e.local_source_cell(scope, &n.name).map(source)
                    )?;
                }
            }
            for n in explicit {
                assert_eq!(e.cell(scope, &n.name).map(source), Some(source(n.cell)));
            }
        }
        assert_eq!(names, indexed);
        for scope in scopes {
            // Keep normal mutable evaluation and the dependency graph live across reads.
            let keys: Vec<_> = e.named_cells(scope).iter().map(|n| n.name.clone()).collect();
            for key in keys.iter().map(String::as_str).chain(["Char.Size[1]", "Prop.Role.Value", "Geometry1.Path", "User.Missing"]) {
                let value = e.evaluate(scope, key);
                evaluations += 1;
                writeln!(
                    trace,
                    "{value:?} {} {} {} {} {} {} {} {} {}",
                    e.work,
                    e.eval_work,
                    e.dependency_count,
                    e.dependency_bytes,
                    e.graph_incomplete,
                    e.assignments,
                    e.values.len(),
                    e.palette.len(),
                    e.revision
                )?;
            }
        }
        drop(e);
        for (cap, index) in [(effective - 1, indexed), (effective, indexed - 1)] {
            let refusal = Evaluator::with_cell_caps(&doc, cap, index).err().unwrap();
            writeln!(trace, "{refusal:?} {refusal}")?;
        }
        trace.flush()?;
        writeln!(summary, "{name} {names} {resolved} {evaluations} {effective} {charged_bytes} {indexed_bytes} {storage}")?;
    }
    Ok(())
}
