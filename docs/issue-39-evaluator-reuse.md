# Issue 39, Experiment 2A — One evaluator per Shape Data assignment

This branch isolates the [assignment handler](../crates/engine/src/content.rs#L90)
on [upstream `9c9a8af`](https://github.com/MisterDiagram/MisterDiagram/commit/9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0).
The evaluator, inheritance representation, edit transaction, routing, writer
and reimport code are unchanged. No results here combine this change with 2B.

**Recommendation — use one pre-edit evaluator for this command.** It removed
exactly two builds per ordinary assignment. Median elapsed time fell 15.55%
on data-40, 12.01% on shapes-377 and 7.00% on ports. The SAN result is less
certain. Its median saving was 2.76% and one of four runs got slower. All
four used fewer instructions and spent less time in the assignment itself.
The original publication, rollback and undo boundaries remain intact.

## What changed

An ordinary `shape.data.set` used to build the same document index three times
before making the first edit. It selected the page and shape, resolved the
property's address, then evaluated its type. Appending to an extensible list
could build a fourth index to resolve the format address.

The [scope helper](../crates/engine/src/edit.rs#L107) now returns the evaluator
it already built. The [address helper](../crates/engine/src/sheet.rs#L64)
can borrow it. The old entry points keep their signatures for other commands.
The handler checks the same page, ID, shape, row name, value, address and type
in the same order. Only type and format reads evaluate formulas, in their
original order. Address resolution reads immutable source cells even for a
list append. It can warm default-availability and baseline caches. The
comparison below checks the subsequent values and logical work. All addresses
are owned and the evaluator is dropped before editing the document.

This removes duplicate preparation within one command. The session still
publishes every strict leaf, including internal edits of a composed command.
There is no state transfer from one revision or session to the next.

## How to read the measurements

[Reproduction steps and field definitions](../tools/bench/reuse/README.md)
and [individual observations](../tools/bench/reuse/results/invocations.csv)
are part of the experiment. Runs used one Apple M1 Max, 10 cores, 32 GiB,
arm64 macOS 26.6.2 (25G83), Rust and Cargo 1.95.0, LLVM 22.1.2 and
Python 3.14.5. Both uninstrumented release builds used the same locked
dependencies, bundled fonts, optimization level 3, thin LTO and 16 codegen
units. The workloads ran serially without competing builds, profilers or
tests. Normal operating-system activity and thermal variation remain possible.

There was one excluded warm pair and eight alternating measured pairs on the
small cases. Each large trial uses 13 processes per variant. Ten belong to
`shapes-377`, which reopens and saves at every 250-command boundary. One
runs the 20-command edit on its own variant's result. The other two build
`ports-1900` and `san-large`. Four large pairs repeat each order twice.
The first pair starts with the reference. A separate diagnostic replay ran
between pairs two and three. The wall clock includes final saves, process
startup and exit. For a ten-process drawing, sum times and take the maximum
of the ten resident peaks. Savings are the median of
`100 × (1 − candidate / reference)` within each pair. The ranges
describe the observed variation on this machine. They are not confidence
intervals.

[Experiment 1's estimate](https://github.com/bmurdock/bjm-MisterDiagram/blob/2941e3aa185cd3efe6d3d03a00e289e2e36d992a/tools/bench/publication/results/ceilings.csv)
was the instrumented time inside two redundant constructor calls divided by
the probe's wall time. It excluded destruction of the returned evaluators.
That estimate and the uninstrumented trials have different denominators.
It predicts the size and location of the effect. No timing gate changed.

## Does the change act where predicted?

[All measured pairs](../tools/bench/reuse/results/summary.csv) are included.
The first two time columns are separate medians in seconds. The prediction
is Experiment 1's share of time for two builds. The next two columns compare
wall time within each pair. Negative savings mean a slowdown.

| Workload | Reference s | Reuse s | Prediction | Median saved | Observed range | Faster pairs |
|---|---:|---:|---:|---:|---:|---:|
| rectangles-25 | 0.682 | 0.686 | 0% | −0.49% | −6.93 to 2.66% | 3/8 |
| rectangles-50 | 2.004 | 2.005 | 0% | 0.07% | −1.55 to 1.40% | 5/8 |
| rectangles-100 | 6.675 | 6.620 | 0% | 0.86% | −1.75 to 2.40% | 5/8 |
| data-40 | 4.359 | 3.697 | 14.35% | **15.55%** | 13.74 to 16.46% | 8/8 |
| shapes-377 | 758.051 | 675.825 | 10.91% | **12.01%** | 8.85 to 12.83% | 4/4 |
| large-edit | 17.655 | 17.574 | 0% | 0.22% | −1.08 to 0.58% | 3/4 |
| ports-1900 | 471.766 | 438.139 | 6.40% | **7.00%** | 6.27 to 7.29% | 4/4 |
| san-large | 1,556.284 | 1,512.817 | 4.02% | **2.76%** | −1.36 to 4.52% | 3/4 |

The predicted share lies inside the observed range on all four workloads
with assignments. In seconds the predictions were 0.673, 90.56, 33.30 and
69.65 for data-40, shapes-377, ports and SAN. The corresponding median
paired savings were 0.674, 92.59, 32.08 and 42.64. Neither the difference
of two medians nor the ratio of two medians necessarily equals the median
of the paired differences or ratios.

The three rectangle controls and the edit contain no assignments. Their
median instruction counts changed by at most 0.03% in paired comparisons.
Their small, mixed timing changes provide little evidence of a benefit
outside the targeted command. On data-40, time **inside assignments** fell
37.99% (37.07–38.88%). All other commands combined changed by just 0.04%
at the median. On ports those figures were 30.07% (29.67–30.27%) and 0.19%.

### Work and memory

The [process receipts](../tools/bench/reuse/results/invocations.csv) include
retired instructions, cycles, user and system time, peak resident size and
peak footprint. Here the instruction and memory percentages are paired savings.
The two resident-size columns are medians of process peaks in MiB.

| Workload | Instructions saved | Observed range | Reference MiB | Reuse MiB | Peak RSS saved |
|---|---:|---:|---:|---:|---:|
| rectangles-25 | 0.00% | −0.03 to 0.09% | 34.1 | 34.6 | −1.58% |
| rectangles-50 | 0.03% | −0.02 to 0.08% | 51.8 | 52.7 | −1.82% |
| rectangles-100 | 0.01% | −0.05 to 0.05% | 86.0 | 86.6 | −0.60% |
| data-40 | 16.04% | 15.99 to 16.08% | 58.9 | 59.2 | −0.15% |
| shapes-377 | 11.81% | 11.80 to 11.83% | 367.7 | 368.9 | 0.19% |
| large-edit | −0.03% | −0.06 to 0.01% | 317.5 | 317.2 | 0.15% |
| ports-1900 | 7.13% | 7.08 to 7.15% | 292.1 | 293.4 | −0.71% |
| san-large | 4.67% | 4.65 to 4.72% | 344.0 | 338.9 | 0.67% |

There is no consistent reduction in peak memory. The command formerly built
the indexes in sequence. Avoiding repeated construction can save a lot of
work while leaving the largest simultaneous allocations in place.

### Growth within the large cases

[Interval medians](../tools/bench/reuse/results/slices.csv) use all four pairs.
Each interval is part of the original run and contributes no extra replication.

- **shapes-377** improved in all 40 matched CLI intervals. The first 250
  commands fell from 10.67 to 9.59 seconds and the last 250 from 148.93
  to 131.63. They contained 71 and 84 assignments respectively. Each reopen
  and full save remains, and cost still grows with document size.
- **ports-1900** ends with 147 assignments in 150 commands. That interval
  fell from 59.28 to 44.79 seconds, a median paired saving of 24.74%.
  The preceding 250 commands contain 71 static connections and only 36
  assignments. Their paired saving was 1.72%.
- **san-large** spends over 300 seconds on commands 1,501–1,750 without
  a single assignment. That interval rose from 315.62 to 324.85 seconds.
  The last 500 commands are all assignments. Together they fell from
  348.46 to 300.09 seconds, a median paired saving of 13.88%.

### Why SAN is less predictable

| Pair | Ran first | Assignment seconds saved | Other command seconds saved | Total wall seconds saved | Wall saved |
|---|---|---:|---:|---:|---:|
| 1 | Reference | 67.54 | 1.68 | 69.13 | 4.52% |
| 2 | Reuse | 67.70 | −6.37 | 61.34 | 4.01% |
| 3 | Reference | 68.13 | −44.18 | 23.95 | 1.51% |
| 4 | Reuse | 41.82 | −64.05 | −22.23 | −1.36% |

Assignment time fell in all four pairs, with a median saving of **14.56%**
(range 8.60–14.95%). In the last pair the other commands took 64.05 seconds
longer, more than offsetting the saving. The command columns exclude startup,
save and exit, so they need not sum exactly to the wall change. The observations
do not establish why the untargeted commands varied. They support a reduction
in work, with **no reliable whole-session SAN win** from this change alone.

## Correctness checks

The uninstrumented trials produced **176 saves** including warm-ups. The
88 within-pair file comparisons covered 2,020 uncompressed parts. As a
second check, every save was also compared to the corresponding frozen
Experiment 1 reference checkpoint, covering 4,040 parts. All matched under
the unchanged [masks](../tools/bench/compare.py). Each difference in ZIP
length was accounted for by compressed lengths of the permitted volatile
parts. CLI reply sequences and the harness command and interval records
agreed after excluding the recorded times and checking save lengths.

The [four new authoring tests](../crates/engine/tests/authoring.rs#L164)
run unchanged on the reference and the candidate. They cover all eight
property types, formula-driven type changes, case-insensitive inherited rows,
fixed and extensible lists, invalid types, error precedence, a rejected batch,
undo and redo, and both sides of the 65,536-byte format boundary. An inherited
list append changes only the instance. Resizing the instance changes its
type formula's result and makes the next append fail without editing it.

The [test diagnostics](../tools/bench/reuse/results/regressions.csv)
observed 23 assignment attempts. Previously four built four evaluators, 15
built three, one built two, two built one and one failed before construction.
Now 22 build one and the same early failure builds none. The 26 type or format
reads, their work and dependency counters, 34 internal publications and
48 successful replies agreed after removing only identical redundant
construction events. Failures are checked by the tests themselves.

The separate [Experiment 1 witness](https://github.com/bmurdock/bjm-MisterDiagram/blob/2941e3aa185cd3efe6d3d03a00e289e2e36d992a/tools/bench/publication/witness.rs)
matched all 120 observations and eight saved files. It exercises warnings,
stored and computed values, rollback, undo and redo, deletion followed by
ID reuse, inherited geometry and history-sensitive connector behavior.
The original package masks and the save-length checks apply throughout.

### Accounting for every build

[Diagnostic runs](../tools/bench/reuse/results/counts.csv) replayed all eight
workloads once per variant. The trace starts a handler region before resolving
the shape and ends it on return, including early returns. The comparator
allows three identical builds to become one in each successful ordinary
assignment. It checks the entire remaining sequence, including index sizes,
type or format values and counters, each publication marker and each successful
reply. Each diagnostic package was also compared to its uninstrumented
reference.

| Workload | Assignments | All builds, reference → candidate | Strict publications | Successful replies |
|---|---:|---:|---:|---:|
| rectangles-25 | 0 | 77 → 77 | 25 | 27 |
| rectangles-50 | 0 | 152 → 152 | 50 | 52 |
| rectangles-100 | 0 | 302 → 302 | 100 | 102 |
| data-40 | 40 | 362 → 282 | 120 | 122 |
| shapes-377 | 754 | 9,554 → 8,046 | 3,253 | 3,650 |
| large-edit | 0 | 126 → 126 | 20 | 22 |
| ports-1900 | 519 | 8,979 → 7,941 | 1,899 | 1,901 |
| san-large | 743 | 15,053 → 13,567 | 2,498 | 2,501 |
| **Total** | **2,056** | **34,605 → 30,493** | **7,965** | **8,377** |

**All 4,112 missing builds are accounted for.** Inside assignments the
count went from 6,168 to 2,056. Outside them both traces have 28,437 builds.
The removed builds would have indexed 194,255,670 effective entries and
3,865,303,546 name bytes in aggregate. These are repeated logical charges
across the complete workloads. They do not measure peak memory.

The reference matches [Experiment 1’s work ledger](https://github.com/bmurdock/bjm-MisterDiagram/blob/2941e3aa185cd3efe6d3d03a00e289e2e36d992a/tools/bench/publication/results/work.csv)
on builds, local cells and effective entries separately for every workload.
The earlier headline of 34,571 builds covered dirty publications. Its
`all` rows include a further 34 builds outside those boundaries, two per
process. This table uses that broader count. Replies include nested commands,
so neither column counts just the top-level commands.

Every comparison preserved all 2,056 type reads, publication markers,
successful reply values, selection, journal length, history depths, unsaved
flag and revision. The observer checked all 17 save lengths against the files
that produced them. The corresponding packages also matched the uninstrumented
reference after the original masks. Counts of history entries alone cannot
prove the entire contents of a history. The regression and witness sequences
exercise restoration directly.

Diagnostic wall times are retained for context. For example the traced
reference and candidate took 752.35 and 664.93 seconds on shapes-377,
0.75% and 1.61% below the respective uninstrumented medians. A single
replay at a different time cannot isolate tracing overhead. Only the
uninstrumented pairs above contribute to the performance result.

## Architectural decision

Keep the lifetime rule local to the assignment. Resolve the scope and
addresses and read the property type and optional format against the same
immutable document. Release the evaluator before the first mutation. The
new tests and build ledger make this a narrow change to review independently.
The controls and the SAN spread give no reason to generalize it into a
session cache or to relax publication after each edit.

If the inheritance index also changes, measure the combination directly.
Reducing the cost of each build also reduces the time saved by removing two
of them. Adding the two experiments' percentages would count overlapping
work twice. Neither experiment alone establishes a change in scaling or
closes issue 39.

## Repository verification

All eight steps of `cargo xtask ci` passed on Rust 1.101.0, the stable
release selected for this check to match [the CI workflow](../.github/workflows/ci.yml#L58).
Cargo reported existing manifest warnings for unused declarations.

The stable gate and a separate locked run on the benchmark compiler,
Rust 1.95.0, each ran the workspace with
bundled fonts and required Python checks. Each passed **1,229 tests**, with three
ignored. Counts exclude the nested child summary in the engine tests and
the separately repeated render command. The eight benchmark tests and
eleven route geometry checks passed. Formatting, attribution of all 24
assets, layering across 17 crates, the 482-URL source inventory and the
wasm checks also passed.

The unchanged `cargo xtask ci` gate stopped at Clippy with Rust 1.95.0
on the untouched checkout and the experiment. Two `collapsible_match`
diagnostics are in [dump.rs](../crates/vsdx/src/dump.rs#L507) at lines 507
and 537. One `nonminimal_bool` is in
[evaluate.rs](../crates/vsdx/src/evaluate.rs#L1923). Rust 1.92.0 also
stopped at that last expression. Checking the engine alone on 1.95 also flags the original
range check in [layout.rs](../crates/engine/src/layout.rs#L317) and boolean
expression in [stencil_path.rs](../crates/engine/src/stencil_path.rs#L8).
Those lines and all lint settings are unchanged.

The private corpus was absent. The explicit render command reported a skip.
The ignored measurements cover rendering, the corpus inheritance audit and
recalculation. All behavioral comparisons here use generated inputs and
the pinned engine. This experiment establishes no new measured Visio parity
and changes no acceptance threshold.
