//! Pause a generated checkpoint at four boundaries for external live heap counts.
//! No allocation hooks or changes to the evaluated library. MIT OR Apache-2.0.
use misterdiagram_vsdx::evaluate::Evaluator;
use std::{
    error::Error,
    hint::black_box,
    io::{Read, Write},
};

fn boundary(label: &str) -> std::io::Result<()> {
    println!("{label}");
    std::io::stdout().flush()?;
    std::io::stdin().read_exact(&mut [0])
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args_os().nth(1).ok_or("generated checkpoint")?;
    let doc = misterdiagram_vsdx::read(path)?;
    // Initialize process-wide defaults, input and output before the baseline.
    drop(black_box(Evaluator::new(&doc)?));
    boundary("warm")?;
    boundary("before")?;
    let index = black_box(Evaluator::new(&doc)?);
    boundary("indexed")?;
    for s in index.scopes() {
        black_box(index.named_cells(s));
    }
    boundary("enumerated")?;
    drop(black_box(index));
    boundary("after")?;
    black_box(doc);
    Ok(())
}
