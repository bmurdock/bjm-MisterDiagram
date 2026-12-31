# Experiment 2B on inherited providers

See the [analysis and decision](../../../docs/issue-39-inheritance.md).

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
python3 -B tools/bench/providers.py build
python3 -B tools/bench/providers.py seed
python3 -B tools/bench/providers.py census
python3 -B tools/bench/inheritance/stacks.py
python3 -B tools/bench/inheritance/stacks.py collect
python3 -B tools/bench/variants.py build
python3 -B tools/bench/pairs.py witness
python3 -B tools/bench/inheritance/heap.py build
python3 -B tools/bench/inheritance/heap.py
python3 -B tools/bench/inheritance/heap.py collect
python3 -B tools/bench/audit.py
python3 -B tools/bench/strict.py build
python3 -B tools/bench/strict.py run
python3 -B tools/bench/strict.py verify
python3 -B tools/bench/lists.py build
python3 -B tools/bench/lists.py run
python3 -B tools/bench/lists.py collect
python3 -B tools/bench/variants.py probe
python3 -B tools/bench/variants.py repeat
python3 -B tools/bench/pairs.py warm
python3 -B tools/bench/pairs.py small --blocks 6
python3 -B tools/bench/pairs.py large --blocks 3
python3 -B tools/bench/pairs.py collect
python3 -B tools/bench/providers.py collect
python3 -B tools/bench/inheritance/san_tail.py
```

[providers.py](../providers.py) builds the reference and the diagnostic profile.
The seed command generates the same checkpoints that the recorded run reused
from the pinned Experiment 1 `reference-3` run. The final collection checks
all 17 against both the diagnostic run and fresh reference saves. The optional
[sampler](stacks.py) targets only the reference replay subprocess it starts.
It needs permission to sample that process on macOS.

[variants.py](../variants.py) overlays the four files named in `FILES` on the
same base for both alternatives. The `ordered` ablation sets the provider
group to `None` at one checked site in the archive. It retains the sorted
index and on-demand enumeration. The `candidate` build uses the branch code
unchanged. The small workloads and both isolated query replays use all six permutations.
The **large authoring comparison uses three blocks**, in this order.

| Block | First | Second | Third |
|---|---|---|---|
| 1 | Reference | Ordered | Shared |
| 2 | Ordered | Shared | Reference |
| 3 | Shared | Reference | Ordered |

Each variant occupies each position once. The three orders leave each
two-way comparison with a 2-to-1 split in which variant ran first.
Blocks 4–6 are deferred. The large comparison does not cover all six
permutations. To reproduce the split run, use `large --start 1`, then
`large --start 2 --blocks 2` **instead of** the large command above.
Collect only completed blocks. Rows for a trial, case and invocation in
the receipts follow the order of variants in that trial. For a multi-process
drawing, finish the whole drawing with one variant before starting the next.

In the recorded second block, the ordered variant's last `shapes-377`
process was interrupted before saving. The first nine receipts were
preserved. A local copy of the measurement driver loaded them and skipped
those nine completed processes, then ran commands 2,251–2,500 from the
intact ninth checkpoint with the original binary and timing code. The
recorded tenth receipt covers that whole invocation. A fresh run should
execute the ten command groups in sequence without a pause.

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

To repeat the extra check against the frozen reference, compare every
receipt's saved file to its matching file under `target/exp2/seed/reference`
using `compare.py`. The trial and variant identify the output directory
under `target/exp2`. The file name is `<case>.vsdx`, except for
`shapes-377-chunk-<invocation>.vsdx`. The original generated packages stay
outside Git.

The [results](results/) contain the process receipts without command paths
(`invocations.csv`), original harness totals with trial labels (`totals.jsonl`),
large-workload intervals (`slices.csv`) and within-trial comparisons to
the original index (`summary.csv`). [sharing.csv](results/sharing.csv)
isolates the added effect of sharing by using the ordered variant in the
denominator. In both tables `min_saved_pct` and `max_saved_pct` delimit
the observed wall-time savings. Warm runs remain in the receipts and do
not enter the summaries. Positive savings mean less time or work. Percentages
are medians of paired changes. The separate variant medians need not give
that same percentage. Wall time spans the entire process. For multi-process drawings
sum times and instruction counts and take the maximum RSS. Only CLI intervals
include startup, reopen and save. The harness records its final save outside
the command and interval clocks.

### Recompute the published percentages offline

Run this from the root with Python 3 to check the archived numbers without
a compiler, macOS process counters or a new benchmark. It prints the block
count, median, minimum and maximum for each comparison. The archive uses
`candidate` for shared. The ten CLI processes contribute to a single
drawing time in each block.

```sh
python3 -B - <<'PY'
import csv
from collections import defaultdict
from pathlib import Path
from statistics import median

results = Path("tools/bench/inheritance/results")
def read(name):
    with (results / name).open(newline="") as stream:
        return list(csv.DictReader(stream))

totals = defaultdict(float)
for r in read("invocations.csv"):
    if not r["trial"].startswith("warm"):
        totals[r["case"], r["trial"], r["variant"]] += float(r["wall_s"])

for filename, base in [("summary.csv", "reference"), ("sharing.csv", "ordered")]:
    for r in read(filename):
        case, variant = r["case"], r["variant"]
        blocks = sorted({t for c, t, v in totals if c == case})
        assert len(blocks) == int(r["blocks"])
        assert all((case, t, v) in totals for t in blocks for v in (variant, base))
        saved = [100 * (1 - totals[case, t, variant] / totals[case, t, base]) for t in blocks]
        stats = [median(saved), min(saved), max(saved)]
        columns = ["wall_s_saved_pct", "min_saved_pct", "max_saved_pct"]
        assert all(round(x, 4) == float(r[k]) for x, k in zip(stats, columns))
        print(case, variant, "vs", base, len(blocks), *(f"{x:.2f}" for x in stats))
PY
```

## Separate diagnostics

- [san_tail.py](san_tail.py) reads the completed SAN logs without running
  another trial. [san-tail.csv](results/san-tail.csv) gives whole-process
  elapsed and CPU seconds (user plus system), instruction counts and sums of
  the individual command timers. Median, maximum, slowest command index and
  counts above one second cover commands 2,001–2,500, all Shape Data writes.
  One second is a descriptive bin. The comparison includes every observation.

- [tables.csv](results/tables.csv) groups inherited entries by exact identity
  in one construction. `pre` precedes the local section and row masks, `base`
  follows them and `visible` follows local cells. `overlapping_keys` counts
  inherited keys also present in the local list. Some are units-only or
  `Inh` and leave the provider in place. The `all` domain here combines page
  and master shapes. Count a shared group of size N as N shareable shapes
  and N−1 repeats. Never add domains or phases.
- [checkpoint-stages.csv](results/checkpoint-stages.csv) sums 12 builds per
  snapshot with the table census disabled. [meter.rs](meter.rs) suspends the
  active phase during recursion. [stacks.csv](results/stacks.csv) classifies
  sampled leaves under the uninstrumented constructor. Columns ending in
  `_stack` are inclusive. `btree_*` columns break down a subset of samples.
  These columns overlap the leaf buckets.
- [replay.csv](results/replay.csv) records six rotating blocks after one
  warm block per operation. Each process parses a file once, then builds,
  queries and drops eight fresh evaluators. [replay-summary.csv](results/replay-summary.csv)
  gives medians per evaluator and per call. [replay.rs](replay.rs) supplies
  the same ordered mix of point queries, formula reads and misses on every
  page shape. Enumeration requests the borrowed or resolved list once per
  page shape. Query costs exclude construction and final destruction.
- [repeat.csv](results/repeat.csv) records a second [replay](repeat.rs) on
  the three large creations. For each of eight repetitions per block, two
  new evaluators alternate which one goes first. One resolves every page
  shape's cells immediately (`cold_ns`). The other requests each named list,
  resolves all scopes in the same page-shape set (`listed_ns`), resolves
  them again (`repeat_ns`), then calls `named_cells` for 64 further sweeps
  (`named_ns`). Divide the first three totals by `calls` and the last by
  `calls × sweeps`. Entry counts must agree with the first replay. Repeated
  resolved calls can benefit from other caches as well as the named list.
- [audit.py](../audit.py) adds a temporary [test](audit.rs) to each archive
  and restores its sources. It compares ordered traces byte for byte, including
  source ordinals, formula origins, values, work and boundary errors. No addresses
  are written. [audit.csv](results/audit.csv) records logical charges and entry
  counts before enumeration. Count each retained base once. A group with one
  shape retains a base but has no reuse. Entry counts do not measure allocator
  calls or bytes.
- [heap.py](heap.py) invokes macOS `heap` on its own paused child without
  object contents. [heap.csv](results/heap.csv) subtracts a warmed baseline
  with the document loaded. The three later snapshots measure a newly built
  index, full enumeration of every scope and the residual after dropping it.
  They describe live allocations at each boundary. They exclude temporaries
  that have already been freed.
- [strict.py](../strict.py) builds separate diagnostic binaries and compares
  each successful reply, selection, journal depth, undo and redo depths,
  revision, unsaved flag, publication marker and logical construction charge
  in order. [strict.csv](results/strict.csv) records totals. Only the diagnostic
  reference also includes the phase and access counters in [access.csv](results/access.csv).
  In this file `all` includes every scope. The page subset is page shapes only.
  Resolved enumerations also request named cells. Origin lookups go through
  canonical-key lookup. These counters overlap. All diagnostic binaries stay
  outside the end-to-end comparisons.
- [lists.py](../lists.py) replays the shared candidate separately. It checks
  every event and file against the diagnostic candidate and the counts of
  requests and returned entries against the reference. In [lists.csv](results/lists.csv),
  `created` counts the first materialization of each borrowed list within an
  evaluator. `created_inherited` counts the inherited entries in those first
  lists. `individual_entries` and `base_entries` count stored index entries
  across constructions, with each distinct base counted once per construction.
  [callers.csv](results/callers.csv) groups calls to `resolved_named_cells`
  by the direct caller's source file using `#[track_caller]` in this build
  only. Totals must match the reference per process for both domains. These
  are request counts. They do not apportion elapsed time.
