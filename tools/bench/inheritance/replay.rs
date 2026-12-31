//! Repeated operations on a single generated checkpoint. MIT OR Apache-2.0.
use misterdiagram_vsdx::evaluate::{Evaluator, Scope};
use std::{error::Error, hint::black_box, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let file = args.next().ok_or("file")?;
    let mode = args.next().ok_or("operation")?.into_string().map_err(|_| "operation")?;
    let reps: usize = args.next().ok_or("count")?.to_str().ok_or("count")?.parse()?;
    if !(1..=10000).contains(&reps) || args.next().is_some() {
        return Err("replay arguments".into());
    }
    let doc = misterdiagram_vsdx::read(file)?;
    let shapes = || {
        let index = Evaluator::new(&doc)?;
        Ok::<_, Box<dyn Error>>(index.scopes().filter(|s| matches!(s, Scope::PageShape { .. })).collect::<Vec<_>>())
    };
    let scopes = if mode == "build" { vec![] } else { shapes()? };
    let mut build = 0;
    let mut drop_ns = 0;
    let mut run = 0;
    let mut work = 0usize;
    let mut hits = 0usize;
    for _ in 0..reps {
        let start = Instant::now();
        let mut evaluator = black_box(Evaluator::new(black_box(&doc))?);
        build += start.elapsed().as_nanos();
        let start = Instant::now();
        match mode.as_str() {
            "build" => {}
            "point" | "evaluate" => {
                for s in &scopes {
                    for key in [
                        "PinX", "PinY", "Width", "Height", "LineColor", "FillForegnd", "Char.Size[1]",
                        "Para.HorzAlign", "Geometry1.X1", "Connections.X1", "Prop.Role", "User.Missing",
                    ] {
                        work += 1;
                        hits += if mode == "point" {
                            usize::from(black_box(evaluator.cell(*s, black_box(key))).is_some())
                        } else {
                            usize::from(black_box(evaluator.evaluate(*s, black_box(key))).error().is_none())
                        };
                    }
                }
            }
            "enumerate" | "resolved" => {
                for s in &scopes {
                    work += 1;
                    hits += if mode == "enumerate" {
                        black_box(evaluator.named_cells(*s)).len()
                    } else {
                        black_box(evaluator.resolved_named_cells(*s)).len()
                    };
                }
            }
            _ => return Err("unknown operation".into()),
        }
        run += start.elapsed().as_nanos();
        let start = Instant::now();
        drop(evaluator);
        drop_ns += start.elapsed().as_nanos();
    }
    println!("{mode} {reps} {build} {run} {drop_ns} {work} {hits}");
    Ok(())
}
