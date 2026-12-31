//! Diagnostic clocks and access counts for generated issue 39 workloads only.
use super::Scope;
use std::{cell::RefCell, time::Instant};

#[derive(Clone, Copy)]
#[repr(usize)]
pub(super) enum Stage {
    Source,
    CopySource,
    Links,
    Resolve,
    Parent,
    Style,
    Sections,
    Locals,
    Charge,
    Memo,
    Clear,
    Install,
    Rows,
    Cleanup,
}
use Stage::*;

const N: usize = Cleanup as usize + 1;
#[derive(Default)]
struct Meter {
    stage: Option<(Stage, Instant)>,
    ns: [u64; N],
    builds: usize,
    source: usize,
    effective: usize,
    effective_bytes: usize,
    charged_cells: usize,
    charged_bytes: usize,
    accesses: [[usize; 11]; 2],
}
thread_local! { static METER: RefCell<Meter> = RefCell::default(); }

pub(super) struct Clock(Option<Stage>);
fn switch(next: Option<Stage>) -> Option<Stage> {
    METER.with_borrow_mut(|m| {
        let now = Instant::now();
        let old = m.stage.take();
        if let Some((s, t)) = old {
            let total = &mut m.ns[s as usize];
            *total = total.saturating_add(now.duration_since(t).as_nanos() as u64);
        }
        m.stage = next.map(|s| (s, now));
        old.map(|(s, _)| s)
    })
}
pub(super) fn clock(stage: Stage) -> Clock {
    Clock(switch(Some(stage)))
}
pub(super) fn change(stage: Stage) {
    switch(Some(stage));
}
impl Drop for Clock {
    fn drop(&mut self) {
        switch(self.0);
    }
}

pub(super) fn build(local: usize, effective: usize, bytes: usize, charged: (usize, usize)) {
    METER.with_borrow_mut(|m| {
        m.builds += 1;
        m.source += local;
        m.effective += effective;
        m.effective_bytes += bytes;
        m.charged_cells += charged.0;
        m.charged_bytes += charged.1;
    });
}

fn access(scope: Scope, f: impl Fn(&mut [usize; 11])) {
    METER.with_borrow_mut(|m| {
        f(&mut m.accesses[0]);
        if matches!(scope, Scope::PageShape { .. }) {
            f(&mut m.accesses[1]);
        }
    });
}
pub(super) fn names(scope: Scope, count: usize, inherited: usize) {
    access(scope, |a| {
        a[0] += 1;
        a[1] += count;
        a[2] += inherited;
    });
}
pub(super) fn resolved(scope: Scope) {
    access(scope, |a| a[3] += 1);
}
pub(super) fn point(scope: Scope, canonical: bool, origin: Option<Scope>) {
    access(scope, |a| {
        let i = if canonical { 7 } else { 4 };
        a[i] += 1;
        a[i + 1] += usize::from(origin.is_some());
        a[i + 2] += usize::from(origin.is_some_and(|s| s != scope));
    });
}
pub(super) fn origin(scope: Scope) {
    access(scope, |a| a[10] += 1);
}

/// One record per command boundary. Entries are additive even for nested commands.
pub struct Flush;
impl Drop for Flush {
    fn drop(&mut self) {
        METER.with_borrow_mut(|m| {
            if m.stage.is_some() {
                return;
            }
            if m.builds != 0 || m.accesses[0] != [0; 11] {
                eprintln!("B metrics [{}, {}, {}, {}, {}, {}, {:?}, {:?}]", m.builds, m.source, m.effective,
                    m.effective_bytes, m.charged_cells, m.charged_bytes, m.ns, m.accesses);
            }
            *m = Meter::default();
        });
    }
}
