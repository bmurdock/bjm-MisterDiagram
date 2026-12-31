# Issue 39, Experiment 2B — Building the inherited cell index

This experiment isolates the representation of effective cells in one immutable
document. It starts at [upstream `9c9a8af`](https://github.com/MisterDiagram/MisterDiagram/commit/9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0)
and keeps the original Shape Data handler. [Experiment 1](https://github.com/bmurdock/bjm-MisterDiagram/blob/2941e3aa185cd3efe6d3d03a00e289e2e36d992a/docs/issue-39-publication.md)
found many repeated constructions. Here the question is how much one
construction has to cost, including the work it may defer to callers.

**Recommendation — use sorted entries and share identical inherited
providers within one evaluator.** Both changes contributed to the gains.
The shared index was fastest on every measured authoring case in every
block, including the edit with no Shape Data assignments. It preserved
the original logical charges, replies and saved contents. The first
request for a full list of resolved cells got slower. Measure that
tradeoff separately for clients that rely on full enumeration.

## Paired wall-time savings

Each cell gives the median percentage saved and the observed minimum
and maximum. [Ordered and shared](../tools/bench/inheritance/results/summary.csv)
both use the original implementation as the reference. The
[last column](../tools/bench/inheritance/results/sharing.csv) measures
the additional benefit of sharing against ordered storage alone. These
percentages use different denominators and cannot be added.

| Workload | Blocks | Ordered vs reference | Shared vs reference | Shared vs ordered |
| --- | ---: | ---: | ---: | ---: |
| rectangles-25 | 6 | 25.50% (24.95–28.01) | 46.10% (44.69–48.22) | 27.68% (25.93–28.15) |
| rectangles-50 | 6 | 27.33% (27.04–29.37) | 56.03% (55.84–57.32) | 39.55% (39.00–39.88) |
| rectangles-100 | 6 | 28.59% (28.23–29.00) | 63.42% (63.15–63.52) | 48.76% (48.46–48.94) |
| data-40 | 6 | 26.14% (25.61–26.74) | 52.53% (51.86–52.94) | 35.66% (35.28–35.88) |
| shapes-377 | 3 | 26.77% (22.63–27.84) | 63.48% (62.14–64.20) | 50.39% (48.30–52.80) |
| large-edit | 3 | 30.24% (30.10–30.50) | 73.33% (73.21–73.72) | 61.77% (61.67–62.19) |
| ports-1900 | 3 | 24.71% (20.66–26.07) | 48.95% (46.55–51.64) | 32.63% (32.20–34.58) |
| san-large | 3 | 17.88% (13.57–18.91) | 27.19% (22.41–30.66) | 10.24% (10.21–15.56) |

The four large workloads used **three of six possible permutations**,
balanced so each variant ran once in each position. Blocks 4–6
were deferred. The last SAN block had unusually slow commands in the
reference and ordered runs. All three blocks remain in the table.
The [individual observations](#variation-across-the-large-blocks) support
the ranking more strongly than a precise estimate of the SAN gain.

## What the reference spends time on

[Constructor clocks](../tools/bench/inheritance/results/checkpoint-stages.csv)
divide the *original* builder into exclusive phases. Each row below averages
12 fresh builds on an already parsed terminal checkpoint. The clock suspends
the caller's phase during recursive resolution. The separate identity census
was off. Times include clock overhead. They describe the mix of work on those
specific documents. The full sessions are measured separately.

| Checkpoint | Build ms | Style selection and merge | Local cells | Charge | Final install | Drop ms |
|---|---:|---:|---:|---:|---:|---:|
| rectangles-25 | 8.72 | 54.6% | 3.1% | 0.19% | 35.4% | 0.41 |
| rectangles-50 | 14.98 | 56.2% | 2.4% | 0.17% | 35.8% | 0.69 |
| rectangles-100 | 28.06 | 56.9% | 2.0% | 0.17% | 36.2% | 1.32 |
| data-40 | 13.23 | 55.1% | 3.0% | 0.18% | 34.9% | 0.61 |
| shapes-377 | 115.01 | 53.9% | 2.8% | 0.16% | 36.0% | 6.13 |
| large-edit | 114.62 | 54.0% | 2.8% | 0.16% | 35.9% | 6.25 |
| ports-1900 | 46.85 | 41.4% | 4.1% | 0.20% | 43.2% | 2.80 |
| san-large | 46.58 | 20.6% | 3.6% | 0.28% | 63.5% | 4.06 |

**Two different costs stand out.** Shapes with common styles repeatedly walk
the same defaults, look up categories and insert the same entries. On SAN the
larger cost is installing already-resolved entries into separate lookup,
provenance and enumeration structures. Final install includes per-name
index checks and consuming the temporary cell maps. Charging the effective
budget itself costs less than 0.3% throughout. The remaining phases include
registering source cells, master links, section handling and named rows.
For example, source registration was 5.25% on shapes-377, copying the source
map 0.40%, clearing the old index 0.32% and final cleanup 0.24%. The last
column measures destruction of the returned evaluator separately.

A second view comes from [macOS stack samples](../tools/bench/inheritance/results/stacks.csv)
of an uninstrumented reference replay building the same document repeatedly.
The denominator is the number of visible samples under the constructor.
Allocate, free, compare, copy and unresolved percentages describe distinct
leaf groups. The last column counts **any** visible B-tree frame and can overlap
all the leaf groups. Full counts include other allocator frames and other code.

| Checkpoint | Samples | Allocate | Free | Compare | Copy | Unresolved | B-tree on stack |
|---|---:|---:|---:|---:|---:|---:|---:|
| rectangles-100 | 8,519 | 17.5% | 11.4% | 9.8% | 7.0% | 20.6% | 38.6% |
| data-40 | 8,506 | 18.7% | 11.4% | 10.6% | 7.5% | 19.6% | 38.3% |
| shapes-377 | 8,235 | 16.6% | 11.5% | 8.9% | 6.6% | 23.0% | 38.3% |
| ports-1900 | 8,445 | 17.6% | 10.5% | 9.9% | 7.4% | 25.2% | 42.5% |
| san-large | 8,209 | 14.2% | 7.2% | 11.5% | 7.6% | 35.0% | 56.2% |

The visible `memcmp`/`bcmp` and bulk copy routines include operations on
other data and miss inlined comparisons and copies. For shapes-377, 562
of 731 compare samples had a B-tree frame. For SAN it was 885 of 943.
The samples cannot uniquely attribute an instruction to a cell-name string
or distinguish every allocator client. Deduplicated symbols account for a
substantial unresolved share. Adding these percentages to the phase clocks
would count the same time twice.

There is direct evidence of string work in the pinned
[installation loop](https://github.com/MisterDiagram/MisterDiagram/blob/9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0/crates/vsdx/src/evaluate/inherit.rs#L174)
and [index helpers](https://github.com/MisterDiagram/MisterDiagram/blob/9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0/crates/vsdx/src/evaluate.rs#L643).
They clone the canonical name for the list, clone it again for insertion
and lowercase it for each of two owned keys. At the last shapes-377 save
there are 94,514 installed entries and 1,920,881 indexed name bytes. This
accounts for 378,056 string-producing expressions over 7,683,524 input
bytes per build, before the source index and temporaries elsewhere.
Those are source-level operations. Optimizer decisions and allocator
rounding prevent turning that count into exact malloc traffic.

The [full authoring profiles](../tools/bench/inheritance/results/access.csv)
include small documents as they grow. On shapes-377 the clocks recorded
516.27 seconds across 9,554 constructions. Style processing accounted for
54.52% of construction and final installation 35.49%. For ports the figures
were 269.43 seconds, 47.60% and 38.14%. For SAN they were 475.55 seconds,
27.42% and 56.16%. The final SAN checkpoint puts more weight on installation
than the session as a whole. In both views, spending less on installation
matters even for documents that share relatively few whole provider tables.

## How much can be shared

The [census](../tools/bench/inheritance/results/tables.csv) compares the exact
ordered table for each page shape in a single reference build. Each entry
contains its normalized key, original spelling, origin scope and the identity
of its cell, section and row. Identities are valid only while that document
is borrowed. Counts include whole tables, never hashes or just style IDs.

The relevant point is **after** applying inherited section and row deletions
and **before** overlaying local cells. A shape is shareable if another shape
has exactly the same nonempty table. The entry columns count entries across
all such tables including singletons, then once per distinct table. These
are opportunities before fallback and before storing local overrides.

| Terminal checkpoint | Page shapes | Distinct bases | Shareable shapes | Largest group | Entries → unique | Local key overlaps |
|---|---:|---:|---:|---:|---:|---:|
| rectangles-25 | 25 | 1 | 25 | 25 | 4,950 → 198 | 0 |
| rectangles-50 | 50 | 1 | 50 | 50 | 9,900 → 198 | 0 |
| rectangles-100 | 100 | 1 | 100 | 100 | 19,800 → 198 | 0 |
| data-40 | 40 | 1 | 40 | 40 | 7,920 → 198 | 0 |
| shapes-377 | 377 | 1 | 377 | 377 | 74,646 → 198 | 991 |
| large-edit | 377 | 1 | 377 | 377 | 74,646 → 198 | 991 |
| ports-1900 | 163 | 2 | 163 | 105 | 35,000 → 443 | 1,277 |
| san-large | 380 | 136 | 246 | 196 | 60,254 → 2,777 | 5,350 |

Every styled rectangle overlaps its base. Requiring an empty local sheet
or rejecting all collisions would miss this case. Of 74,646 inherited
entries, 73,655 remain visible on shapes-377. On ports only 639 of 1,277
overlaps replace providers. The other 638 still resolve to the inherited
source. On SAN local masks reduce 60,646 entries to 60,254 even before
local values run. Comparing just the incoming master would be unsafe.
The table of still-visible inherited entries has 138 distinct versions
on SAN, compared with 136 before local cells. Reusing the base and keeping
a separate ordered overlay preserves the difference.

## What was tested

1. **Reference** keeps the original effective B-tree, the final cell and
   origin maps and the eager enumeration vectors.
2. **Ordered** keeps the resolver, directly builds the local source index
   and moves each resolved sheet into sorted entries. Each entry carries
   its existing provider metadata. Point queries binary-search that sheet.
   The API still returns a borrowed contiguous slice on enumeration. A
   per-sheet `OnceCell` builds that slice at first use. The [ablation](../tools/bench/variants.py)
   disables only the provider grouping expression in a disposable archive.
3. **Shared** adds [provider groups](../crates/vsdx/src/evaluate/inherit/index.rs)
   within that one construction. A page shape without a master, instance
   link or error can use a previously resolved set of three style selectors
   only when local sections cannot intercept the style walk. The allowlist
   covers undeleted Geometry, Property, Connection and User sections without
   deleted rows. Other shapes outside the eligible groups retain the full
   sorted sheet. For master instances, resolve and mask first. Use a common
   base only after comparing every key, origin and original provider object
   with the first candidate for that master.

On a shared sheet, point lookup checks local entries first. Ordered traversal
merges the two streams and emits a local collision once, preserving spelling,
metadata and order. Units-only cells and `Inh` still consult the provider.
Styles and master definitions themselves use complete maps during recursive
resolution. The [logical limits](../crates/vsdx/src/evaluate/inherit.rs)
apply to the merged stream on every sheet, including repeated names, and to
the same named rows and sections. The final index checks run in their original
order. The cache lives inside one evaluator, with no revision key, mutation
log or synchronization protocol. Formula values, dependency edges and edits
remain specific to their ordinary evaluation contexts.

This selection tests the two largest measured costs separately. Interning
identifiers alone would leave the repeated style walk. A persistent map would
need a reason to retain old maps across edits. Fully lazy inheritance would
also need to reproduce constructor-time refusals on cells never requested.
None of those three alternatives was benchmarked here.

## The lookup tradeoff

The [isolated replay](../tools/bench/inheritance/results/replay-summary.csv)
parses one generated file, then repeats build, query and drop with fresh
evaluators. Each mode has a warm block followed by all six variant orders.
Each observation averages eight repetitions. The table gives medians over
the six observations. Timers around query batches exclude construction and
destruction. The constructor-only run gives these times without phase clocks.

| Checkpoint | Build ms, reference | Ordered | Shared | Drop ms, reference | Ordered | Shared |
|---|---:|---:|---:|---:|---:|---:|
| rectangles-100 | 26.93 | 17.73 | 3.21 | 1.23 | 0.21 | 0.17 |
| data-40 | 12.74 | 8.37 | 2.54 | 0.59 | 0.13 | 0.12 |
| shapes-377 | 107.69 | 69.88 | 11.68 | 5.33 | 1.15 | 1.04 |
| ports-1900 | 44.04 | 25.22 | 7.97 | 2.60 | 0.67 | 0.61 |
| san-large | 44.23 | 16.57 | 9.24 | 3.61 | 0.60 | 0.57 |

The [query set](../tools/bench/inheritance/replay.rs) uses 12 names per
page shape, including local dimensions, inherited formatting, aliases,
geometry, properties, connection points and misses. All variants agree
on calls and hits or entries in every measured block. The deeper audit
below compares the values. Each group below gives **reference / ordered /
shared**, in microseconds per call.

| Checkpoint | Point lookup | Evaluate | First named list | Resolved list |
|---|---:|---:|---:|---:|
| rectangles-100 | 0.420 / 0.322 / 0.313 | 2.462 / 2.207 / 2.179 | 0.036 / 5.13 / 5.82 | 538 / 559 / 565 |
| data-40 | 0.377 / 0.284 / 0.283 | 2.470 / 2.237 / 2.236 | 0.031 / 5.58 / 6.24 | 554 / 573 / 582 |
| shapes-377 | 0.401 / 0.325 / 0.284 | 2.111 / 1.799 / 1.732 | 0.040 / 5.78 / 6.31 | 553 / 573 / 580 |
| ports-1900 | 0.496 / 0.392 / 0.376 | 6.250 / 5.774 / 5.632 | 0.037 / 6.82 / 7.37 | 633 / 652 / 659 |
| san-large | 0.564 / 0.486 / 0.474 | 5.749 / 5.439 / 5.372 | 0.040 / 3.90 / 4.40 | 574 / 593 / 596 |

The extra provider lookup did not produce a net point-query slowdown in
this mix. Across the seven checkpoints, shared cut point time by 15.9–29.1%
and evaluation time by 6.6–18.0% versus reference. Against ordered alone,
shared evaluation was approximately tied on data-40 and up to 3.7% faster
on shapes-377. This compares complete implementations, including the
single key resolution in both alternatives. It does not isolate the
latency of one more binary search.

**Enumeration regressed.** The original named list is already available.
Both alternatives must construct it on first request. Requesting every
page shape's named list once on shapes-377 adds about 2.36 ms relative
to reference, against roughly 96 ms saved at construction. Resolved lists
include defaults and were 3.7–7.7% slower per call across all seven files.
First enumeration also allocates retained strings. A client that repeatedly
enumerates defaults on a long-lived evaluator deserves a separate workload.
These loops time the first call per shape. They do not measure repeated
enumeration of an already materialized list.

### What the real commands requested

The [reference access counters](../tools/bench/inheritance/results/access.csv)
below cover page shapes, summed across all builds in each generated workload.
A hit is inherited if its indexed provider's scope differs from the queried
scope. Percentages divide inherited hits by **all calls** to that function,
including index misses. A miss may still return a default or baseline. The
canonical-key path includes lookups of formula origins. A single evaluation
can use both paths many times.

| Workload | Cell calls | Inherited hits | Share | Canonical-key calls | Inherited share | Resolved lists | Named lists | Inherited entries returned in named lists |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| rectangles-25 | 39,400 | 0 | 0.00% | 69,400 | 0.00% | 0 | 0 | 0 |
| rectangles-50 | 151,925 | 0 | 0.00% | 267,550 | 0.00% | 0 | 0 | 0 |
| rectangles-100 | 596,350 | 0 | 0.00% | 1,050,100 | 0.00% | 0 | 0 | 0 |
| data-40 | 184,860 | 0 | 0.00% | 370,740 | 0.00% | 40 | 80 | 15,840 |
| shapes-377 | 40,803,716 | 45,617 | 0.11% | 91,827,683 | 0.06% | 1,508 | 3,016 | 591,136 |
| large-edit | 871,608 | 3,162 | 0.36% | 1,724,945 | 0.39% | 56 | 112 | 24,956 |
| ports-1900 | 30,245,349 | 7,932,801 | 26.23% | 60,661,028 | 24.54% | 146,495 | 292,990 | 65,628,156 |
| san-large | 207,090,210 | 140,400,646 | 67.80% | 371,555,890 | 68.39% | 1,402,624 | 2,805,248 | 603,909,604 |

On these page shapes, each [resolved enumeration](../crates/vsdx/src/evaluate.rs#L808)
requests the borrowed named slice twice, once for indexed cells and again
to find formatting rows. Together those requests account for all 3,101,446
named calls. A caller may stop early, so counting entries in the returned
slice cannot tell us how many it actually inspected. These counts overlap
and should not be summed into one access total. Across *all* scopes the
reference received 3,715,508 named calls and 1,566,687 resolved calls.

### Which lists were actually built?

A [separate replay](../tools/bench/inheritance/results/lists.csv) counted
first creation of the named slice on the shared variant. Each row below
covers page shapes over a complete authoring run. A sheet here is one shape
in one evaluator. Rebuilding the evaluator counts that sheet again. The
replay checked all 17 command streams and packages against the earlier
diagnostic, and request and entry counts against the reference.

| Workload | Sheets indexed | First lists built | Sheets needing a list | Entries materialized | Of them inherited |
|---|---:|---:|---:|---:|---:|
| rectangles-25 | 1,000 | 0 | 0% | 0 | 0 |
| rectangles-50 | 3,875 | 0 | 0% | 0 | 0 |
| rectangles-100 | 15,250 | 0 | 0% | 0 | 0 |
| data-40 | 7,420 | 40 | 0.54% | 9,360 | 7,920 |
| shapes-377 | 1,772,243 | 1,131 | 0.064% | 264,654 | 221,676 |
| large-edit | 47,580 | 46 | 0.097% | 11,358 | 10,142 |
| ports-1900 | 844,977 | 85,171 | 10.08% | 22,445,629 | 18,468,558 |
| san-large | 4,108,757 | 670,938 | 16.33% | 144,879,338 | 132,214,194 |
| **All page shapes** | **6,801,102** | **757,326** | **11.14%** | **167,610,339** | **150,922,490** |

On ports, 41.9% of resolved calls found the borrowed list already built.
On SAN it was 52.2%. This avoids copying names again. The function still
constructs a new resolved list, including defaults, on every request.

The [direct callers](../tools/bench/inheritance/results/callers.csv) help
explain the difference. On shapes-377 the engine's address lookup and
[text tab stops](../crates/vsdx/src/evaluate/text.rs#L307) each made 754
resolved requests. The tab-stop helper alone made 81,642 of 146,495 on
ports and **975,136 of 1,402,624 on SAN**. It collects cells for one Tabs
row by filtering an entire resolved list. On SAN another 155,556 calls
came from the glue host, 154,249 from jumps and 115,052 from straight
routing. The counters identify opportunities to narrow the requested
information. A percentage of requests does not establish elapsed time.

Across **all scopes**, the shared index stored 321,829,614 individual entries
and 44,566,879 base entries over the run, 73.2% fewer entries in total than
the 1,367,673,006 logically indexed. On demand it also materialized 175,172,384
named entries, 87.2% fewer than creating all those lists eagerly. The base
and local counts cover the effective index only. The extra named entries
are a different representation. Neither count includes the temporary resolved
lists or converts directly to a byte saving.

### First and repeat requests

A [second replay](../tools/bench/inheritance/results/repeat.csv) tested
the three large drawings using all six variant orders. Each observation
averages eight pairs of fresh evaluators on one parsed checkpoint. The
first evaluator resolves each page shape once. The other requests the
borrowed lists, runs the resolved sweep twice, then makes 64 additional
borrowed-list sweeps. The two evaluators alternate which goes first.
All counts of scopes and returned entries agreed with the original replay.

Each cell below gives the median for **reference / ordered / shared**.
Borrowed calls are in **nanoseconds**. Resolved calls are in **microseconds**.

| Drawing | Borrowed again, ns | First resolved, µs | First resolved after listing, µs | Resolved again, µs |
|---|---:|---:|---:|---:|
| shapes-377 | 28.2 / 28.6 / 28.7 | 560 / 571 / 578 | 559 / 565 / 568 | 230 / 232 / 230 |
| ports-1900 | 19.9 / 20.3 / 20.0 | 637 / 651 / 655 | 637 / 643 / 645 | 107 / 108 / 107 |
| san-large | 27.1 / 28.3 / 28.9 | 582 / 593 / 594 | 582 / 587 / 588 | 261 / 263 / 263 |

Within these blocks, shared's first resolved sweep cost **2.05–3.18%**
more than reference. Prebuilding the borrowed lists narrowed the difference
to 1.03–1.48%. The second resolved sweep included warmed baseline caches.
Its median difference was 0.18–0.71%, and individual blocks went in both
directions on each drawing. Borrowing the already built slice took under
30 ns at the median for every variant, though on SAN the shared median
paired cost rose 6.51%. A full second resolution still costs over 100 µs
per shape. Reusing just the borrowed slice leaves most of that work in place.

These sweeps visit every page shape in scope order. They describe two
access patterns that occur in the engine. They cannot assign a time to each
request in a live session, which can visit a subset in a different order.

## Live allocation cost

The [heap probe](../tools/bench/inheritance/heap.rs) pauses a new process
after warming defaults and dropping an initial index, after construction,
after calling `named_cells` once on every scope, and after drop. The table
shows increases over the warmed document in decimal MB, measured by macOS
`heap`. One process per variant per document gave 60 [snapshots](../tools/bench/inheritance/results/heap.csv).
Every process returned to its exact baseline block and byte counts after drop.

| Checkpoint | Reference built and enumerated | Ordered built | Shared built | Ordered enumerated | Shared enumerated |
|---|---:|---:|---:|---:|---:|
| rectangles-100 | 9.10 | 1.96 | 1.04 | 3.98 | 3.06 |
| data-40 | 4.33 | 1.05 | 0.71 | 1.98 | 1.64 |
| shapes-377 | 35.30 | 8.81 | 5.72 | 16.08 | 12.99 |
| ports-1900 | 19.58 | 5.07 | 3.48 | 10.53 | 8.94 |
| san-large | 25.26 | 5.56 | 3.38 | 10.85 | 8.67 |

On shapes-377 the original evaluator kept 341,803 additional live
allocations. Ordered kept 83,773 and shared kept 84,579. The shared
version used **83.8% fewer bytes** than the reference immediately after
construction. Full enumeration materialized 94,902 more blocks in each
alternative and left shared 63.2% below reference bytes. On the three
largest cases sharing actually retains 592–2,982 *more* blocks than
ordered alone, even as it saves bytes. Storing a common base retains
keys hidden by individual overrides. Separate the larger effect of
changing the index from the additional benefit of sharing.

These snapshots count live heap objects. They miss allocations freed
before the pause. They also leave out stack space, allocator reserve,
other sessions and the writer's peak. Process RSS and sampled allocator
time answer different questions.

## Equivalent providers and charges

The [checkpoint audit](../tools/bench/inheritance/results/audit.csv) runs the
same test inside all three disposable builds. Over 17 files per build, the
ordered traces matched byte for byte on 780,193 indexed entries, 1,880,784
resolved entries including baselines, and 794,325 evaluations. The latter
include every named cell and four additional queries per scope. Scope,
canonical spelling, original cell, row, section, local source and formula
origin are compared using stable source ordinals for each file. Effective
point lookup must also return that same cell. Evaluation comparisons include
values or errors, work, dependency count and bytes, incomplete-graph flag,
assignments, value cache size, palette size and revision.

The constructors admitted the reference limits exactly. Each rejected
one fewer effective cell and one fewer indexed cell with matching details,
34 refusal comparisons per alternative. Across these checkpoints, each
variant charged 786,441 effective cells including named rows and 15,851,960
effective name bytes. Final indexing charged 15,797,950 name bytes. Those
figures include every scope, including styles, masters and the document.

| Checkpoint | Logical entries | Individual + unique base entries | Base entries | Bases | Page shapes sharing a base |
|---|---:|---:|---:|---:|---:|
| rectangles-100 | 24,449 | 4,847 | 198 | 1 | 100 of 100 |
| data-40 | 11,509 | 3,787 | 198 | 1 | 40 of 40 |
| shapes-377 | 94,514 | 21,057 | 198 | 1 | 377 of 377 |
| ports-1900 | 46,455 | 12,537 | 443 | 2 | 163 of 163 |
| san-large | 68,144 | 13,469 | 2,777 | 136 | 246 of 380 |

The actual shared representation achieved the measured group counts on
these inputs. On SAN the other 134 page shapes retained a base used only
once. On shapes-377 the stored total includes 991 local collisions as
well as the 198 entries of the common base. The logical sequence still
emits a collision once. No public name slices were present at construction
in either sorted variant. Neither the local source index nor the optional
enumeration cache is included in the entry column. Both contribute to the
heap measurements above.

[Five targeted tests](../crates/vsdx/src/evaluate/inherit/index/tests.rs)
exercise aliases and spelling collisions, units-only and `Inh` values,
same-looking cells with distinct origins, a deleted section and a deleted
formatting row. Two children of different instances share one master formula
but bind it to different parent widths. Changing one parent, changing the
master formula, then resetting evaluation each gives the expected pair of
answers. A separate admission test checks first errors at source, effective
and final index caps. Existing tests cover style cycles, fan-out name caps,
named-row and geometry masks and nested master remapping.

The [Experiment 1 witness](https://github.com/bmurdock/bjm-MisterDiagram/blob/2941e3aa185cd3efe6d3d03a00e289e2e36d992a/tools/bench/publication/witness.rs)
also matched all 120 observations and eight saves on each uninstrumented
alternative, including the error, rollback, warning, deletion and ID reuse,
undo and redo, and history-sensitive connector cases.

### Checking the complete event stream

The [strict diagnostic](../tools/bench/inheritance/results/strict.csv)
ran every workload on each variant. It compared all 51 process streams in
order, including the two charges and the final indexed count and name bytes
at every construction. Every diagnostic save went through the same package
comparison as a release trial. Successful replies include nested commands,
selection, revision, unsaved state, journal length and both history depths.
A save length is checked against its own file before comparing other fields.
The witness also exercises actual restoration because a history depth alone
cannot establish its contents.

| Workload | Builds | Cells and named rows charged | Indexed entries | Strict publications | Successful replies |
|---|---:|---:|---:|---:|---:|
| rectangles-25 | 77 | 388,550 | 388,473 | 25 | 27 |
| rectangles-50 | 152 | 1,190,925 | 1,190,773 | 50 | 52 |
| rectangles-100 | 302 | 4,050,050 | 4,049,748 | 100 | 102 |
| data-40 | 362 | 2,520,560 | 2,512,898 | 120 | 122 |
| shapes-377 | 9,554 | 458,149,065 | 454,606,363 | 3,253 | 3,650 |
| large-edit | 126 | 12,024,350 | 11,929,142 | 20 | 22 |
| ports-1900 | 8,979 | 252,195,383 | 248,264,239 | 1,899 | 1,901 |
| san-large | 15,053 | 653,355,464 | 644,731,370 | 2,498 | 2,501 |
| **Each variant** | **34,605** | **1,383,874,347** | **1,367,673,006** | **7,965** | **8,377** |

All three streams agreed, including 27,239,016,256 effective name bytes
and 27,090,241,571 final indexed name bytes per variant. These cumulative
charges count repeated work. They are independent of the number of stored
entries. The build total includes 34 outside the dirty publication boundaries
used for [Experiment 1's headline count](https://github.com/bmurdock/bjm-MisterDiagram/blob/2941e3aa185cd3efe6d3d03a00e289e2e36d992a/docs/issue-39-publication.md).
No publication disappeared and no validation threshold changed.

## Measuring the complete authoring sessions

The [reproduction instructions](../tools/bench/inheritance/README.md)
cover the build variants, retained observations and validation steps.
The machine was an Apple M1 Max with 10 cores and 32 GiB of memory, running
arm64 macOS 26.6.2 (25G83). Release builds used Rust and Cargo 1.95.0,
LLVM 22.1.2, locked dependencies, bundled fonts, optimization level 3,
thin LTO and 16 codegen units. Python 3.14.5 drove the comparisons.
The three builds start at the same revision. Instrumentation ran separately.
We ran each variant serially and scheduled no other experiment builds,
tests or profiling during a trial. The machine was not isolated from other
activity. The last SAN block showed substantial contention, documented below.

Each block runs all three variants on each workload before moving on.
The small authoring cases use six measured orders after one excluded warm
block. The four **large workloads use three position-balanced blocks**.
Their [orders](../tools/bench/inheritance/README.md) put each variant
first, second and third once. Each pair has a 2-to-1 split in run order.
The other three permutations were deferred. Each large range therefore
comes from just three paired observations, with limited evidence about
order effects or longer-term drift. The six-order isolated query replays
are a different experiment and do not add authoring observations.

Each `shapes-377` observation covers all ten CLI processes, including
startup, reopening the previous drawing and saving after every 250 commands.
The 20-command `large-edit`
then works from the corresponding variant's last drawing. Each remaining
observation covers a complete harness process including its final save.
Times and instructions add across processes. Peak resident memory is the
largest process peak per drawing.

There was one interruption in block 2. The ordered variant's tenth
`shapes-377` process stopped after 201 command replies, before saving or
producing a timing receipt. Its input still matched the ninth saved
checkpoint byte for byte. We retained the nine completed measurements and
ran the full tenth process again from that checkpoint. Its first 201 replies
matched the partial log and its completed save matched the frozen reference.
Only the ten completed processes count. The pause and the partial process
are excluded. The pause could affect machine conditions during this block.

For each comparison, compute `100 × (1 − trial / baseline)` **within a
block**, then take the median. Positive values mean savings. Separate
medians of the raw times can give a different ratio. Ranges describe the
observations on this machine. They are not confidence intervals.

### End-to-end cost

The [process measurements](../tools/bench/inheritance/results/invocations.csv)
give the following medians. Seconds and peak resident memory are raw
medians for each variant. Percentages are paired savings relative to the
reference. The shared variant is labelled `candidate` in the files.

| Workload | Reference s | Ordered s | Shared s | Instructions saved, ordered / shared | Peak MiB, reference / ordered / shared | Shared RSS saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| rectangles-25 | 0.641 | 0.479 | 0.345 | 26.27% / 49.54% | 34.5 / 30.1 / 29.4 | 14.57% |
| rectangles-50 | 1.879 | 1.365 | 0.826 | 27.38% / 58.59% | 52.5 / 44.9 / 43.3 | 17.45% |
| rectangles-100 | 6.228 | 4.447 | 2.283 | 28.30% / 65.47% | 87.2 / 73.7 / 69.7 | 20.07% |
| data-40 | 4.071 | 3.007 | 1.933 | 26.06% / 54.87% | 59.8 / 53.3 / 50.9 | 14.79% |
| shapes-377 | 783.42 | 602.38 | 286.08 | 27.10% / 65.45% | 367.1 / 323.7 / 314.0 | 15.61% |
| large-edit | 18.10 | 12.58 | 4.815 | 31.05% / 75.72% | 318.2 / 267.7 / 258.3 | 18.56% |
| ports-1900 | 484.50 | 366.03 | 244.81 | 25.93% / 54.39% | 301.3 / 274.4 / 264.9 | 12.09% |
| san-large | 1,634.37 | 1,412.64 | 1,204.52 | 22.73% / 30.52% | 340.8 / 306.8 / 294.3 | 13.62% |

Median paired time saved by sharing and ordered storage together was
497.35 seconds on shapes-377, 13.35 seconds on the follow-up edit,
234.77 seconds on ports and 439.84 seconds on SAN. Every one of the
12 large comparisons used fewer instructions and less peak resident
memory than the original. The smallest memory saving was 2.59%, on
the last SAN block. The [strict diagnostic](../tools/bench/inheritance/results/strict.csv)
ran separately, once per variant and case. Its large drawing times
differed from the corresponding uninstrumented medians by −12.0% to
−2.5%. These runs cannot isolate instrumentation overhead from changes
in machine conditions. No diagnostic times enter the comparisons.

The command clocks show the benefit outside assignments as well.
For shared against reference, median savings inside Shape Data writes
were 56.46% (55.84–56.81%) on data-40, 47.57% (43.62–48.80%) on ports
and 26.50% (15.06–29.88%) on SAN. For the remaining commands in each
harness they were 50.15% (49.54–50.63%), 49.43% (47.48–52.50%) and
27.49% (25.43–31.02%), respectively. These clocks exclude the final save.
The CLI does not provide an equivalent command timer.

Shared beat reference in all 87 matched [large intervals](../tools/bench/inheritance/results/slices.csv).
These intervals are parts of the same sessions, so they add no independent
replicates. On shapes-377 the first 250 commands fell from 11.17 to
5.95 seconds at the median. The last 250 fell from 153.45 to 55.17.
The last chunk still took over nine times as long as the first with
sharing. This is a substantial reduction in cost per construction while
the cost of working on a growing drawing remains visible.

### Variation across the large blocks

Each group of three numbers reads left to right in block order. These
are percentages of elapsed time saved. In every block shared took
the least time, followed by ordered and then reference.

| Workload | Ordered vs reference | Shared vs reference | Shared vs ordered |
| --- | ---: | ---: | ---: |
| shapes-377 | 26.77 / 27.84 / 22.63 | 62.14 / 64.20 / 63.48 | 48.30 / 50.39 / 52.80 |
| large-edit | 30.50 / 30.10 / 30.24 | 73.72 / 73.21 / 73.33 | 62.19 / 61.67 / 61.77 |
| ports-1900 | 24.71 / 26.07 / 20.66 | 48.95 / 51.64 / 46.55 | 32.20 / 34.58 / 32.63 |
| san-large | 18.91 / 13.57 / 17.88 | 27.19 / 22.41 / 30.66 | 10.21 / 10.24 / 15.56 |

The recovery in block 2 affected the ordered run on shapes-377. In the
two uninterrupted blocks sharing saved 48.30% and 52.80% over ordered,
bracketing the recovered block's 50.39%. The reference and shared runs
on that drawing completed without interruption in all three blocks.

**SAN has a material timing caveat.** The last block ran shared first.
The reference and ordered runs had unusually long pauses during the last
500 assignments. The machine's one-minute load average reached 160.72
during the ordered run. The [SAN command and process records](../tools/bench/inheritance/results/san-tail.csv)
show the difference. Wall less CPU subtracts user and system seconds
from elapsed time. It is an indicator of time spent off CPU, subject to
accounting precision and parallel work. The final three columns use only
command timers for those last 500 assignments.

| Variant | Total s | Wall less CPU s | Final 500 s | Longest of those s | Over 1 s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Reference | 1,617.7 / 1,634.4 / 1,737.1 | 5.53 / 5.22 / 56.87 | 361.2 / 353.2 / 414.8 | 0.86 / 0.78 / 3.24 | 0 / 0 / 47 |
| Ordered | 1,311.8 / 1,412.6 / 1,426.4 | 2.81 / 8.68 / 67.67 | 290.8 / 319.2 / 364.4 | 0.64 / 0.68 / 6.53 | 0 / 0 / 45 |
| Shared | 1,177.8 / 1,268.0 / 1,204.5 | 1.71 / 6.95 / 8.30 | 268.0 / 302.9 / 284.4 | 0.60 / 0.71 / 0.78 | 0 / 0 / 0 |

Shared saved 10.21% and 10.24% over ordered before this disturbance.
The third observation of 15.56% may overstate that advantage. The same
caution applies to the third block's 30.66% against reference.
Shared consistently saved 30.52%, 30.48% and 30.53% of
reference instructions across the three blocks. The first two timings
and all three instruction counts support the direction of the result.
The data cannot establish an uncontended percentage. We kept every
completed observation without adjusting its time, and stopped at block 3.

### Output and receipt checks

All 201 release saves, including the warm runs, matched the corresponding
17 frozen Experiment 1 reference files across 4,587 package parts after
the [existing masks](../tools/bench/compare.py) for fresh master GUIDs
and save times. Within the experiment, 67 sets of three saves gave 134
comparisons covering 3,058 parts. Compressed size differences were confined
to the three parts containing those fields and explained every difference
in archive length. Command order, replies and save lengths were checked
during collection. [Harness totals](../tools/bench/inheritance/results/totals.jsonl)
matched the process records. Recomputing from the receipts reproduced the
orders, all paired medians and the observed wall-time ranges, including
the original first block and all previously collected small runs.

## Architectural recommendation

**Keep the index local to one immutable evaluator.** Use sorted effective
entries with an explicit sparse overlay for eligible page shapes. Preserve
the complete resolver as the fallback when a provider cannot be proved
identical. Review the storage change separately from the grouping rule.
The ordered comparison measures the storage and enumeration changes
together. The shared comparison adds just the grouping rule.

Three conditions matter for adopting this approach.

1. Keep source identity, origin, spelling and row metadata together.
   A matching style tuple is sufficient only under the current guards on
   prefixes, masks and instance links. Recheck that proof when adding a
   formatting category or changing section handling. A common master ID
   alone is never enough.
2. Keep the ordered logical stream for admission and enumeration. Count
   every visible inherited entry and every named row on each sheet, including
   repeated providers. Preserve the exact refusal and first-error ordering.
3. Treat the first enumeration cost as a real regression. Measure clients
   that enumerate whole documents before assuming that the authoring
   gains transfer to them. For the SAN workload, investigate whether
   `tab_stops` can enumerate just the eligible positions while preserving
   inherited rows, order, deletions, defaults and limits. Compare that
   result against the full enumeration before replacing it.

This approach still rebuilds the index and publishes each strict edit.
It reduces work per build without changing how the whole drawing grows.
Defer cross-revision caching and incremental invalidation until a separate
experiment can demonstrate correct reuse through edits, error and missing
dependency changes, undo and reimport.

[Experiment 2A](https://github.com/bmurdock/bjm-MisterDiagram/blob/cd603f6c72bb98c0d3122b1ed229d2c4dbcf12e5/docs/issue-39-evaluator-reuse.md)
avoids builds that this experiment makes cheaper. It remains a narrow
independent review candidate. Rebenchmark any combination. Adding the
percentages would count some of the same work twice. These experiments
do not close issue 39 or change the acceptance targets.

## Repository verification

All eight steps of `cargo xtask ci` passed on Rust 1.101.0, the stable
release selected for this check to match [the CI workflow](../.github/workflows/ci.yml#L58).
Cargo reported existing manifest warnings for unused declarations.

The stable gate and a separate locked run on the benchmark compiler,
Rust 1.95.0, each ran the workspace with
bundled fonts and required Python checks. Each passed **1,230 tests**, with three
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
stopped at that last expression. Those lines and all lint settings are unchanged.

The private corpus was absent. The explicit render command reported a skip.
The ignored measurements cover rendering, the corpus inheritance audit and
recalculation. All behavioral comparisons here use generated inputs and
the pinned engine. This experiment establishes no new measured Visio parity
and changes no acceptance threshold.
