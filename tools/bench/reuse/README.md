# Experiment 2A on Shape Data evaluator reuse

See the [analysis and decision](../../../docs/issue-39-evaluator-reuse.md).

## Reproduce

Use a fresh checkout with Git, tar, Python 3.11+ and Rust 1.92+ on macOS.
The existing [runner](../measure.py) uses `/usr/bin/time -l` for peak RSS and
process counters. Allow several hours. Run each step to completion, with no
other builds, tests or benchmarks running. All commands below start at the
repository root. Use only the [generated workloads](../README.md).

The scripts need two Git objects. They archive the upstream revision for every
build and read the [witness](https://github.com/bmurdock/bjm-MisterDiagram/blob/2941e3aa185cd3efe6d3d03a00e289e2e36d992a/tools/bench/publication/witness.rs)
from the Experiment 1 commit. If that object is absent, fetch
`research/issue-39-publication-cost` from `bmurdock/bjm-MisterDiagram`.
All builds use the locked dependencies, release profile and bundled fonts.
The scripts refuse to overwrite existing trial directories. Keep raw logs,
command paths, sample reports, packages and binaries under ignored
`target/exp2`. Use a fresh checkout for a new run.

```sh
git cat-file -e '9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0^{commit}'
git cat-file -e '2941e3aa185cd3efe6d3d03a00e289e2e36d992a:tools/bench/publication/witness.rs'
python3 -B tools/bench/pairs.py generate
python3 -B tools/bench/reuse.py build
python3 -B tools/bench/pairs.py witness
python3 -B tools/bench/reuse.py regressions
python3 -B tools/bench/pairs.py warm
python3 -B tools/bench/pairs.py small --pairs 8
python3 -B tools/bench/pairs.py large --pairs 2
python3 -B tools/bench/pairs.py collect
python3 -B tools/bench/reuse.py diagnostic
python3 -B tools/bench/reuse.py verify
python3 -B tools/bench/pairs.py large --start 3 --pairs 2
python3 -B tools/bench/pairs.py collect
```

[reuse.py](../reuse.py) builds four archives. The uninstrumented candidate
overlays only `content.rs`, `edit.rs` and `sheet.rs` in the engine crate.
The other two archives apply the same diagnostic insertions to each variant.
The regression command copies the same four tests into both diagnostic
archives. The witness runs on the two uninstrumented builds. The measurement
order alternates within each workload, starting with the reference. The
first two large pairs are checked before tracing. The next two repeat
both orders with the original release executables. The final collection
includes all four. To split a pair of trials across sessions, use the
corresponding `large --start N` commands in order, one trial at a time.

## Reading the results

Each trial runs the [original authoring harness](../authoring.rs) or CLI.
The CLI builds `shapes-377` in ten 250-command processes. Each process saves
and the next one reopens its own predecessor. `large-edit` opens the same
variant's final drawing. The other cases use one harness process each,
including its final save. No process is shared across variants.

Collection checks the expected command sequence and exit status, strips
only timing fields from harness events and compares CLI replies. It checks
each reported save length against its own file before comparing the rest of
the reply. Every saved file goes through the unchanged [package comparator](../compare.py).
Only fresh master GUIDs, creation and modification dates and the generated
`TimeEdited` property are masked. The difference in ZIP length must also
equal the sum of the per-part compressed-size differences.

The [results](results/) contain the process receipts without command paths
(`invocations.csv`), original harness totals with trial labels (`totals.jsonl`),
large-workload intervals (`slices.csv`) and within-trial comparisons
(`summary.csv`). The columns `min_saved_pct` and `max_saved_pct` delimit
the observed paired wall-time savings. Warm runs remain in the receipts and do not enter the
summaries. Positive savings mean less time or work. Percentages are medians
of paired changes. The separate variant medians need not give that same
percentage. Wall time spans the entire process. For multi-process drawings
sum times and instruction counts and take the maximum RSS. Only CLI intervals
include startup, reopen and save. The harness records its final save outside
the command and interval clocks.

An additional local comparison used the generated Experiment 1
`reference-3` files, which are outside Git. To repeat that cross-check
with an independent reference run, use `compare.py` on each receipt's
`<case>.vsdx` in the trial and variant directory against its counterpart
in the reference run. Use `shapes-377-chunk-<invocation>.vsdx` for the
ten CLI saves. The in-pair comparisons require no preexisting packages.

[Diagnostic counts](results/counts.csv) include all successful evaluator
constructions, including those outside dirty publications. Compare the order
of builds, property reads, publication boundaries and successful replies
after collapsing only repeated identical builds inside an assignment. A read
includes the value or error and the evaluator's work, dependency, assignment,
cache, palette and revision counters. Replies include selection, journal length,
undo and redo depths, revision and unsaved state. The regression assertions
also check failures and rollback. In [regressions.csv](results/regressions.csv)
a blank call-count bucket means zero. Diagnostic times include tracing and
are excluded from performance estimates.
