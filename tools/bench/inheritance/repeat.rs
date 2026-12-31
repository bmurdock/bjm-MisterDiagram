//! Separate cold, prelisted and repeat enumeration on generated page shapes. MIT OR Apache-2.0.
use misterdiagram_vsdx::evaluate::{Evaluator, Scope};
use std::{error::Error, hint::black_box, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("checkpoint")?;
    let reps: usize = args.next().ok_or("repetitions")?.to_str().ok_or("repetitions")?.parse()?;
    if !(1..=8).contains(&reps) || args.next().is_some() {
        return Err("repeat arguments".into());
    }
    let doc = misterdiagram_vsdx::read(path)?;
    let scopes: Vec<_> = Evaluator::new(&doc)?.scopes().filter(|s| matches!(s, Scope::PageShape { .. })).collect();
    const SWEEPS: usize = 64;
    let (mut named_ns, mut named_entries) = (0, 0usize);
    let mut resolved_ns = [0u128; 3];
    let mut resolved_entries = [0usize; 3];
    for i in 0..reps {
        // Alternate which of two fresh evaluators goes first. Keep construction and drop outside the clocks.
        for prelist in [i % 2 == 0, i % 2 != 0] {
            let index = Evaluator::new(black_box(&doc))?;
            if prelist {
                for &scope in &scopes {
                    black_box(index.named_cells(scope));
                }
            }
            // Pass 0 has no preceding list request. Pass 1 has a borrowed list.
            // Pass 2 also has any caches populated by the first resolved sweep.
            let passes = if prelist { 1..3 } else { 0..1 };
            for pass in passes {
                let start = Instant::now();
                for &scope in &scopes {
                    resolved_entries[pass] += black_box(index.resolved_named_cells(black_box(scope))).len();
                }
                resolved_ns[pass] += start.elapsed().as_nanos();
            }
            if prelist {
                let start = Instant::now();
                for _ in 0..SWEEPS {
                    for &scope in &scopes {
                        named_entries += black_box(index.named_cells(black_box(scope))).len();
                    }
                }
                named_ns += start.elapsed().as_nanos();
            }
        }
    }
    if resolved_entries[0] != resolved_entries[1] || resolved_entries[0] != resolved_entries[2] {
        return Err("changed resolved entries".into());
    }
    let calls = reps * scopes.len();
    let [cold_ns, listed_ns, repeat_ns] = resolved_ns;
    println!("{calls} {SWEEPS} {named_entries} {} {named_ns} {cold_ns} {listed_ns} {repeat_ns}", resolved_entries[0]);
    Ok(())
}
