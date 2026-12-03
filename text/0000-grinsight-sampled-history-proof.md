- Title: `grinsight-sampled-history-proof`
- Authors: [DanilaBear](https://github.com/DanilaGrinRus) (GrinSight)
- Start date: 2026-11-28
- RFC PR: [mimblewimble/grin-rfcs#95](https://github.com/mimblewimble/grin-rfcs/pull/95)
- Tracking issue: [Edit if merged with link to tracking github issue]

---

## Summary
[summary]: #summary

GrinSight is a light verifying Grin wallet. It can start from a header *S* (a "starting point") instead of
validating every header from genesis. A **GSHP1** file gives the light client a way to sample the cumulative
difficulty claimed for the history before *S*. The proof builder uses the full header history before *S*, or
an index built from it, to construct a Merkle-sum tree of the claimed work.

The light client receives the work root and 420 sample answers. It derives the sample coordinates from the
seed inputs in the proof. For each coordinate, a path in the work tree gives the interval covered by the
opened header. The client checks that the coordinate falls in that interval, checks the header's proof of
work and difficulty using the supplied short run, and verifies its inclusion and `prev_root` against the
Grin header MMR committed to by *S*. It also checks the prefix of the header immediately before *S*. It
performs these checks without downloading the full history. The wallet selects its starting point separately
from the GSHP1 check.

This RFC documents the released GrinSight verifier, the assumptions behind its sampling bound, and the
findings from reviewing the earlier `fc5add0` snapshot. The prefix checks (C1) and the restriction to built-in
and locally made starting points or genesis (C5) shipped in GrinSight 0.4.8. The wallet reports a bound under
explicit sampling assumptions (C2). A directly checked tail and a different work commitment (C3 and C4)
remain proposals. The format stays GSHP1, with no changes to Grin consensus or to the Grin node.

## Motivation
[motivation]: #motivation

### How the released wallet uses GSHP1

A GrinSight wallet goes forward from a starting point *S*. Every header after *S* is validated by the full
header rules, including `prev_root` against the MMR peaks the wallet holds (`Source/chain/headers/src/chain.rs`).
What comes before *S* depends on the kind of starting point (`Source/chain/fly-chain/src/lib.rs`, `PointKind`):

| Start | What the wallet checks |
|---|---|
| `Genesis`, `LocalGenesis` | The wallet validates headers sequentially from the network genesis and preserves that provenance when resuming. |
| `Release` | The wallet checks the built-in point record and the bundled origin record. On mainnet it checks the bundled GSHP1 separately and reports the result in the history status. |
| `Own` | The wallet checks a point it made locally after validating headers forward from its previous point. It inherits the earlier point's trust assumptions. Where the bundled proof can be linked to it, the status describes sampling up to the built-in point. |

The built-in point record undergoes a local header-rule check for *S* with its two predecessors and a header
MMR check (`checkpoint::check`). The bundled origin record describes the release team's checks. It supplies
neither independent signatures nor a live network attestation. The GSHP1 result is a separate signal about
the history before *S*. A failed sample check is reported as such, and can prevent creation of a locally made
extension. The built-in starting point itself is selected by the point and origin checks.

The `fc5add0` snapshot also allowed an `Imported` point based on a checkpoint record and passing GSHP1 supplied
by the user. That policy motivated the adversarial model and was removed in C5. Comparing an external file
with the wallet's own point is distinct from admitting the file as a start.

### Why an RFC

The original project notes marked the number of points as provisional and called for an adversarial analysis
(`Documents/BOOTSTRAP-PROOFS.md`, `proof.rs`). A reviewer asked for the model and its assumptions in writing.
The expected outcome is:

- a precise description of the verifier, so that others can check it against the code;
- a statement of what acceptance implies, with every assumption named;
- an account of each review finding, with a fix or an explicit "not covered";
- a decision basis for whether `Imported` acceptance should remain enabled before the fixes land (decided:
  removed, C5).

## Community-level explanation
[community-level-explanation]: #community-level-explanation

### The idea in one picture

The line represents the work intervals that the **proof builder** commits to. Each header from height 1 to
the header before *S* gets an interval whose length is its increase in cumulative difficulty. Here is a
three-header example with one sample point.

```text
Proof builder   h1 adds 4     h2 adds 2    h3 adds 5
                [0, 4)        [4, 6)      [6, 11)
                                              ^
                                             x = 7

Light client    x = 7, opened header h3, predecessor, and work-tree path
                Left subtree sum = 6, h3 adds 5
                Check 6 <= 7 < 11
```

The client adds the sums of the sibling subtrees to the left of the opened leaf as it walks the supplied
path. The path also has to reproduce the work root in the proof. The client repeats the interval check for
all 420 sample points. The proof supplies the short header run needed to check PoW and difficulty, and a
separate inclusion path to the Grin header MMR.

In the indexed builder, constructing the proof uses two sequential scans of the verified prefix index and
random reads to locate sample heights and fetch the short runs. Verifying the file uses those runs and
logarithmic-size paths for each sample. After *S*, the wallet processes headers sequentially as usual.

The work root is one of the seed inputs. For a fixed commitment, sampling is uniform over the claimed
work in the hash model, subject to the small reduction bias in [§5](#5-seed-and-points). A prover that can
vary the root can try other seeds, as discussed under [Grinding](#85-grinding-and-the-work-root-in-the-seed).

### What a passing proof tells you

For a fixed commitment, each sample asks for an answer covering a random unit of claimed work. The verifier
checks the selected header's proof of work, difficulty and prefix. If 10 % of the claimed work has no passing
answer, all 420 samples pass with probability about 2^-64 in the ideal sampling model. At 20 % the probability
is about 2^-135. The bound across many attempts also depends on how many distinct commitments the prover can
try (§8.6).

### What it does not tell you

- That every header below *S* has passed the sequential consensus checks. The released verifier binds each
  sampled header and the header before *S* to the same committed history. The other headers in the sample
  runs supply local context for the difficulty checks.
- That *S* is on the chain the rest of the network follows, or that it is recent. A valid proof stays valid
  forever, and it can be made for a point nobody else built on.
- That the samples necessarily touch a particular region. For a fixed commitment, at least one of the 420
  draws lands in a region holding 0.1 % of the work with probability about 34 %. For a region holding 1 % the
  probability is about 98.5 %. A hit rejects the proof if that point lacks a passing answer.
- Anything about blocks: transactions, outputs, kernels and the UTXO set are outside GSHP1.

### Numbers for one fixed commitment

| Share of claimed work that cannot be answered for | Chance that all 420 darts miss it |
|---|---|
| 0.1 % | 0.66 |
| 1 % | 0.015 |
| 2 % | 2.1 × 10^-4 |
| 5 % | 4.4 × 10^-10 |
| 10 % | 6.1 × 10^-20 (≈ 2^-64) |
| 20 % | 2.0 × 10^-41 (≈ 2^-135) |
| 28 % | 1.2 × 10^-60 (≈ 2^-199) |

Across distinct commitments, the sum of the per-try probabilities is an upper bound, capped at 1. The
probability is taken over the sampling hashes for commitments fixed before seeing their points (see
[Grinding](#85-grinding-and-the-work-root-in-the-seed)).

### What changes for users

- `Genesis` and `LocalGenesis` use sequential header validation starting at genesis.
- A successful GSHP1 check for the built-in mainnet point adds a sampling status and its model-dependent
  lower bound. A locally made extension can show where sampling ends.
- The wallet retires previously imported points and falls back to the built-in point when it has no locally
  selected start. See [C5](#c5-wallet-labelling-and-acceptance-of-imported-points).

## Reference-level explanation
[reference-level-explanation]: #reference-level-explanation

### 1. Scope

The release reference is [GrinSight v0.4.9B][wallet-source]. The public v0.4.8 tag already contains the same
GSHP1 verifier. The pre-fix snapshot `fc5add0` appears in the historical findings and their regression tests.

- [`sample.rs`][wallet-sample] defines the work tree, seed, draws and interval checks.
- [`proof.rs`][wallet-proof] defines GSHP1, the verifier, the run check and `POINTS = 420`.
- [`proof/stream.rs`][wallet-builder] builds proofs from the history or its index.
- [`checkpoint.rs`][wallet-checkpoint] verifies the starting-point record.
- [`fly-chain/src/lib.rs`][wallet-start] selects the start, and [`node/checkpoints.rs`][wallet-report] supplies
  the sampling status to the UI.

Hashes are BLAKE2b-256 without a key or personalisation; byte strings are concatenated as written; integers are
big-endian.

Sections 3–8 describe the released verifier and its sampling model. Sections 9–10 preserve the review findings,
the fixes and the open changes.

### 2. Notation

- *S*: the starting point, at height H. *L*: the header at height H − 1 (`proof.last`).
- R = `S.prev_root`: the root of the header MMR over heights 0 … H − 1.
- td(h): the `total_difficulty` field of the header at height h. td₀: the total difficulty of the network's
  genesis block, a constant compiled into the program (`proof::first_work`).
- w(h) = td(h) − td(h − 1) > 0: the work of the header at height h.
- W = td(H − 1) − td₀: the claimed work of the history, taken from *L*.
- m: the number of draws, with replacement (420 in the wallet).
- G: an assumed upper bound on fresh commitments for which the prover obtains sampling randomness.

### 3. The GSHP1 format

As written by `proof::write`:

```
"GSHP1" | net (1 byte)
| len u16 | S (Grin header serialisation)
| len u16 | L
| place(L): mmr_size u64 | count u8 (≤ 64) | count × 32-byte hash
| work root: top hash (32) | top sum u64 | leaves u64
| m u32 (≤ 4096)
| m × answer:
    index u64
    | steps u8 (≤ 64) | steps × (hash 32 | sum u64)        -- work path
    | headers u8 (≤ 64) | headers × (len u16 | header)     -- run, oldest first
    | place(sampled header)
```

The reader refuses trailing bytes and files over 64 MiB. Nothing but the shape is checked on reading.

### 4. The work tree

Leaves are the headers at heights 1 … H − 1, in order. A leaf is (height, header hash, work):

```
leaf_node = ( H("GrinSight work leaf v1" | height | hash | work), sum = work )
join(l, r) = ( H("GrinSight work node v1" | l.hash | l.sum | r.hash | r.sum), sum = l.sum + r.sum )
```

The proof builder constructs the levels bottom-up. A node left without a pair is carried up unchanged.
The root is ρ = (top hash, top sum, number of leaves). The builder locates the sampled leaves and includes
their paths in the file. A path from a leaf lists the sibling node (hash and sum) at each level that has one.
Walking it lets the verifier recompute both the root and the sum of the work to the left of the leaf.
That sum is the start of the leaf's interval (`sample::begins_at`). The path length is logarithmic in the
number of leaves.

The proof carries ρ as a commitment supplied by the prover. Grin consensus separately commits to the
hash-only header MMR in each header's `prev_root`.

### 5. Seed and points

```
seed = H("GrinSight work sample v1" | net | hash(S) | 0u64 | ρ.top.hash | ρ.top.sum | ρ.leaves | m)
x_j  = u128(first 16 bytes of H("GrinSight work point v1" | seed | j as u32)) mod W,   j = 0 … m − 1
```

The `0u64` is the lower boundary of the sampled range, which begins at height 1. Points are drawn with
replacement. With Q = 2^128, each particular residue has probability at most (1 + W/Q)/W, compared with
1/W for an exactly uniform draw. Since W is a nonzero u64, W/Q < 2^-64.

### 6. Verification as implemented (`proof::check`)

Given a parsed proof and m:

1. *S* has height ≥ 3 and a valid proof of work (`pow::verify_size`).
2. *L* has height H − 1, `S.prev_hash == hash(L)`, and a valid proof of work.
3. *L* is the last leaf of the MMR under R: its path verifies at position `insertion_to_pmmr_index(H − 1)` and
   `mmr_size == insertion_to_pmmr_index(H)`. The same path gives the frontier before *L*. The verifier
   compares its root with `L.prev_root` (C1).
4. W = td(L) − td₀ > 0, ρ.leaves = H − 1, ρ.top.sum = W.
5. 0 < m ≤ 4096 and the proof carries exactly m answers.
6. For every answer j:
   1. x_j is computed from the seed.
   2. The run's last header *h* (height k) has `index == k − 1`; the leaf is (k, hash(h), td(h) − td(prev)),
      where prev is the header before *h* in the run.
   3. The leaf lies under ρ by the work path, and its stretch [begin, begin + w) contains x_j.
    4. The run (`verify_sample_run`) consists of up to 4 headers (k − 3 … k) from the fourth hard fork on,
       or up to 63 (k − 62 … k) before it. The start is clipped at height 0. The verifier checks:
      - consecutive heights, each header's `prev_hash` is the hash of the one before, strictly increasing
        timestamps;
      - a valid proof of work for every header above height 0;
       - if the consensus version at height k − 2 is at least 5: `rules::check_step(older, prev, h)` checks the
         version, edge bits, proof size, proof of work and MMR counts, with at least one output and kernel
         added and at most one full block. The work must be positive, meet the WTEMA value computed from
         `prev` and `older` exactly, and stay at or below the PoW difficulty of *h*.
       - otherwise: the node's `next_difficulty` at height k over the supplied window. This covers the DMA era
         and the two heights at the switch whose context still starts in the previous era. The work of *h*
         must equal the computed difficulty and its PoW must meet it. Before version 5 the verifier also
         compares `secondary_scaling`.
    5. *h* is in the MMR under R at position `insertion_to_pmmr_index(k)`. The verifier recovers the root of
       the prefix before *h* from that path and compares it with `h.prev_root` (C1).
7. The result reports H, hash(S), W, m and how many points fell before the fourth hard fork.

A Grin block hash is a hash of the proof-of-work solution, and a header-MMR leaf hashes only the position and
that solution. The other fields of a header are bound to its hash by the validity of the solution: the
Cuckoo-family graph is keyed by a hash of the header fields that initialise the puzzle. This is why the
verifier checks the PoW of each positive-height header supplied in a run. Genesis is treated separately
(§7, item 4).

### 7. What the GSHP1 verifier leaves unchecked

The following limits apply to `proof::check`. The wallet checks the point record separately, as described in
[Motivation](#how-the-released-wallet-uses-gshp1).

1. **Prefix membership of context headers.** C1 checks the prefix of each sampled target *h* and *L*.
   Context headers are checked for local links and PoW and used to compute the difficulty of *h*. They
   have no separate inclusion paths against R in GSHP1.
2. The complete sequence of links between runs. The MMR inclusion and prefix checks bind the sampled targets
   and *L* to the committed history. They leave intervening headers without sequential validation.
3. Any header that is not in a run: its validity, its work, even whether the MMR leaf at its height is the
   leaf the work tree says (the tree's leaf hashes are compared with headers only where a run is opened).
4. The genesis block: neither its hash nor its fields. Runs that reach height 0 use the genesis header given in
   the proof, without a proof-of-work check; W uses the compiled constant td₀.
5. The extra version and state-size checks of `rules::check_step` for runs that use the `next_difficulty`
   fallback. That branch checks proof of work, links, time order and the applicable DAA as in §6.
6. Timestamps beyond strict increase within a run: no median-past or future limit.
7. Difficulty of *S* and *L* against their predecessors as part of the endpoint checks. These checks
   verify their PoW, linkage and *L*'s MMR path and prefix. The wallet separately runs
   `check_step(S−2, S−1, S)` when admitting the built-in point record.
8. Freshness: when *S* was made, or whether anyone else built on it.

### 8. Security model

#### 8.1 Assumptions

- **A1 (hashes).** BLAKE2b-256 behaves as a random oracle for the seed and the points, and is collision
  resistant for the work tree and the header MMR.
- **A2 (proof of work).** Producing a header whose solution is valid for difficulty d costs about d units of
  work in expectation, and a solution valid for one set of header fields is not valid for another except with
  negligible probability.
- **A3 (honest history).** The headers of the canonical Grin chain exist and anyone can copy them. Their
  `prev_root` values are correct, because nodes reject headers whose `prev_root` is wrong.
- **A4 (implementation).** The verifier is the code described in §6. In particular `pow::verify_size`,
  `next_difficulty`, the MMR proof verification and the prefix reconstruction are correct.
- **A5 (network).** The verifier has entered the right network, so the proof-of-work parameters and the DAA
  match the heights.

#### 8.2 Adversary

The adversary supplies the GSHP1 file to a fixed verifier. The analysis counts up to G distinct commitments
for which it obtains sampling randomness, including attempts whose files it discards. Future commitments may
depend on earlier attempts. The full answerable set for each commitment must be fixed before its fresh draw
values are revealed. The model allows existing headers to be copied.

For a built-in point, the release process supplies *S* and the wallet checks the proof against that point.
The verifier is held fixed throughout the analysis. The historical `Imported` policy also let the prover
propose *S* subject to a point-record check. C5 removed that way of selecting a start.

#### 8.3 Answerable points

Fix *S*, R and ρ. Call a point x **answerable** if the adversary can produce an answer that passes step 6 for
x. Let U ⊆ [0, W) be the answerable points and c = |U| / W.

An answer must open a work interval containing x, provide a valid run ending at *h*, and show that *h* is
the header at that height under R and that it commits to the same prefix. This is an answerability test for
work coordinates in the committed tree. Existing valid headers, including those on a fork, can contribute
answerable work if their prefixes agree with the commitment. The result alone does not quantify newly mined
work or bound what can be answered by an adversary with access to other valid branches.

#### 8.4 One fixed commitment

**Lemma 1.** For a fixed (*S*, ρ, m) with passing endpoint checks, exactly uniform independent draws would
all be answerable with probability c^m. With the reduction in §5, this probability is at most
`min(1, c·(1 + W/2^128))^m`.

This is the per-sample idealisation in `Documents/BOOTSTRAP-PROOFS.md`; it holds because the seed is computed
after *S* and ρ are fixed and the points are independent outputs of the oracle.

#### 8.5 Grinding and the work root in the seed

The verifier derives the draws from ρ so that they test the work intervals in the committed tree. The prover
supplies ρ independently of Grin consensus and can try multiple roots for the same *S* at the cost of
hashing. The wallet cannot observe or enforce the budget G. In FlyClient, the chain head commits to the
work MMR and supplies the seed. Trying a fresh head requires proof of work under that protocol's assumptions
([FlyClient], §6.2).

**Lemma 2 (union bound).** Consider the event that the prover presents a passing proof with c below a
fixed threshold t. Each fresh commitment with c < t passes with probability at most
`min(1, t·(1 + 2^-64))^m`, even conditional on past attempts. Across at most G commitments the probability
of the event is at most `min(1, G·[min(1, t·(1 + 2^-64))]^m)`.

#### 8.6 What acceptance implies

For the uniform model, fix a failure bound ε and a grinding budget G, and let

c* = (ε / G)^(1/m).

Under the assumptions above, the probability of producing an accepted proof with c < c* within G tries
is at most ε for uniform draws. Dividing c* by `1 + 2^-64` gives a conservative threshold for the actual
reduction in §5. Both thresholds round down to 80.95 % for the wallet's parameters. This is a bound on the
bad-acceptance event over the experiment. The percentage refers to answerable **claimed work** (§8.3).
The share of headers independently validated is a different quantity.

For m = 420 and ideal uniform draws, the table shows where the upper bound crosses ε:

| G | ε | c* | Unanswerable share at the bound, 1 − c* |
|---|---|---|---|
| 1 | 2^-40 | 0.936 | up to 6.4 % |
| 2^40 | 2^-64 | 0.842 | up to 15.8 % |
| 2^64 | 2^-64 | 0.810 | up to 19.0 % |
| 2^64 | 2^-128 | 0.728 | up to 27.2 % |
| 2^80 | 2^-128 | 0.709 | up to 29.1 % |

Each individual region still has the hit probability in R4. The 1 − c* threshold describes this global
upper bound. Validity of unopened headers, chain selection and freshness remain outside the result.

#### 8.7 The number 420

The project did not record a derivation for `POINTS = 420` when choosing it. For example, in the uniform
model c = 0.72, G = 2^64 and ε = 2^-128 would require at least 406 draws. This example is a reconstruction.
The wallet keeps 420 draws and reports a conservative lower bound with G = 2^64 and ε = 2^-64 (C2).

In general:

m ≥ (log₂ G + log₂(1/ε)) / log₂(1/c).

| c | G = 2^64, ε = 2^-40 | G = 2^64, ε = 2^-128 | G = 2^80, ε = 2^-128 |
|---|---|---|---|
| 0.50 | 104 | 192 | 208 |
| 0.72 | 220 | 406 | 439 |
| 0.80 | 324 | 597 | 647 |
| 0.90 | 685 | 1264 | 1369 |
| 0.95 | 1406 | 2595 | 2811 |

Proof size grows linearly in m for a fixed history. Most of the shipped mainnet file comes from the draws
before the fourth hard fork, whose runs can carry up to 63 headers. The file for height 4,115,520 in v0.4.9B
is 8,285,016 bytes.

### 9. Review findings

The review examined the pre-fix snapshot `fc5add0`. R2 records the historical omission. The released
verifier includes C1 and the wallet applies C5.

#### R1. The work root affects which headers are sampled

Correct, and intended: see §8.5. The consequence is that G must be budgeted explicitly. For a large
unanswerable share, many tries can still leave bad acceptance unlikely within a given budget. For a small
one, the bound may provide little assurance across that budget. The table in §8.6 shows the limits of the
bound under its stated parameters.

#### R2. A sampled header with an invalid `prev_root` is accepted

**Confirmed at `fc5add0`.** `proof::check` used `S.prev_root` for inclusion paths. In that version the caller
omitted the sampled header's prefix check. The inclusion test accepted a header *h* at its position under R
even if its `prev_root` committed to a different prefix.

The omission let a proof commit to a list spliced from different histories. An example from the review
under the old `Imported` policy:

1. Take the canonical headers 0 … H − 1, except a window [a, b) that the adversary replaces with headers of its
   own. The headers can be low-difficulty, or not valid at all if they will not be opened.
2. Build the header MMR over this list and its work tree. *L* is the last entry of the list: the canonical
   header at H − 1 (then *S* costs one block at network difficulty) or a header of the adversary's own whose
   claimed total difficulty equals the canonical one (then *S* can be cheap, §8.5). *S* is a new header on top
   of *L* whose `prev_root` is the root of this list.
3. Canonical headers above b are answerable, though their `prev_root` commits to the canonical window, not to
   the replaced one.
4. An individual draw lands in [a, b) with probability close to its share of W. The chance of passing all
   draws depends on the unanswerable share and how many commitments the prover can try (§8.6).

The result passes with W equal to the canonical work, while the history it presents is not the canonical chain
and not a chain at all.

FlyClient closes exactly this: its verifier "checks that the MMR root stored in every sampled block commits to a
subtree of M_n", recomputing the root of the k − 1 prefix from the same inclusion proof and comparing it with
the root in block k ([FlyClient], Algorithm 2). [Change C1](#c1-prefix-consistency-of-sampled-headers) does the
same for GSHP1.

#### R3. m = 420 is not derived

Confirmed: see §8.7. [Change C2](#c2-explicit-parameters) makes the parameters explicit.

#### R4. Uniform sampling and the tail

GSHP1 samples uniformly over claimed work. For a fixed commitment, the probability of touching a region
with share φ of W is 1 − (1 − φ)^m in the uniform model. This is a hit probability. A hit results in refusal
when the prover cannot answer the sampled coordinate.

For variable difficulty, FlyClient checks a tail of δ of the claimed cumulative work directly. On the
earlier range [0, 1 − δ] it samples with density g(x) = 1 / ((x − 1) ln δ), which increases toward the tail.
Its fork-detection bound uses the adversarial-work and difficulty assumptions of that protocol
([FlyClient], §6).

In GrinSight this is partly mitigated outside GSHP1. Every header after *S* is validated fully, and the tip the
wallet follows must be reachable from *S*. GSHP1 does not rank competing chains or pick a starting point.
An opt-in external comparison package can require the locally validated chain to match a hash at a later
height. A conflict can block transaction broadcast while the starting point and validation rules stay the
same (C5).

#### R5. Smaller items

- Genesis is not bound (§7, item 4). It affects at most points in the first 62 blocks' share of work.
- The node-DAA fallback skips the extra header checks listed in §7, item 5.
- No wall-clock bound on timestamps inside runs (§7, item 6). It matters once the tail is sampled (C3), because
  timestamps drive the DAA.

### 10. Proposed changes

The reviewed snapshot predates these changes. The public 0.4.8 and 0.4.9B tags implement C1 and C5 and the
reported bound from C2. C3 and C4 remain open.

#### C1. Prefix consistency of sampled headers

For every answer, after step 6.5:

```
P_k    = frontier of the MMR over heights 0 … k − 1, derived from the inclusion path of h under R:
         the left siblings on the path and the peaks of R's MMR to the left of h's peak,
         in position order (they are exactly the peaks of the MMR with k leaves)
require  h.prev_root == root(P_k)        -- bagged as Grin bags peaks, for size insertion_to_pmmr_index(k)
```

Positions in an MMR are append-only, so every node of the k-leaf MMR has the same position and hash in the MMR
under R. Grin's Merkle path already carries those nodes (siblings, then the left peaks one by one and the
right peaks bagged), so the file format does not change. `checkpoint.rs` already rebuilds a frontier from a
Merkle path for the last-leaf case (`Peaks::from_last_leaf`); the prefix case is a small extension of it.

Also:

- the same check for *L*: `L.prev_root == root(P_{H−1})`, from L's existing path;
- for each run, require that the header at height k − 1 in the run is the last leaf of `h.prev_root`. Either add
  its path to the answer (a format change) or accept that only *h* is bound and the rest of the run serves the
  DAA.

With C1 and A1, the committed prefix of each sampled target and *L* equals the prefix under R up to that
header. A canonical header can serve as the target only when the presented prefix up to it is canonical
(A3). Above a divergence, passing targets must commit to the presented fork. Existing headers of that
fork can still be used. Deriving an adversarial work bound from this property requires a separate
argument for Grin's difficulty rules and the branches available to the prover.

Regression cases from the review:

- **T1:** on the automated-testing network, a history in which one header has a wrong `prev_root` (re-mined so
  that its proof of work is valid) and is sampled. It passes at `fc5add0` and must be refused after C1.
- **T2:** two branches from a common ancestor; the committed list is branch B with a window replaced from
  branch A, and a point lands above the window. It passes at `fc5add0` and must be refused after C1.
- **T3:** the header before *S* has a wrong `prev_root` and no point opens it, so only the check of *L* can
  refuse it.

Each new rule also gets a deliberate breakage, as the project does for every rule.

**Status: implemented** (commit `3dfcc8d`; rule K238 of the GrinSight specification). The verifier rebuilds the
prefix frontier from the inclusion path (`Peaks::before_path_leaf`) and requires `h.prev_root == root(P_k)` for
every answer and for *L*. A mismatch is refused as `Sample(n, Root)` for an answer and `LastRoot` for *L*. Only
*h* is bound; the other headers of a run serve the DAA, so the format does not change.

Evidence:

- Unit tests in the wallet: `prefix_from_each_small_mmr_and_near_large_powers_of_two` (49 350 pairs of size and
  height against a reference MMR), `an_unrelated_prefix_root_is_refused_for_a_sample_and_last_header` (on the
  shipped mainnet proof) and `verifier_propagates_each_prefix_refusal` (commit `0fb8998`). The last one checks
  that a refusal of the prefix check reaches the caller of `proof::check` for *L* and for each of 16 samples, so
  removing either call is caught.
- End-to-end tests, published with this RFC as `assets/0000-grinsight-sampled-history-proof-forged-history.rs`
  and not part of the wallet's own test suite. They build against the GrinSight crate `fly-chain-headers` with
  the `testkit` feature and run on the automated-testing network. The proofs are made by a separate builder;
  for the honest control its bytes equal those of `proof::build`.

| Test | Forgery | At `fc5add0` | After C1 |
|---|---|---|---|
| control | none | passes | passes |
| T1 | header 25 of 40 has a wrong `prev_root`; 16 of 420 points open it | accepted | `Sample(n, Root)` |
| T2 | branch B with a 5-header window from branch A; the header before *S* re-mined to commit to the presented list; the window re-chosen until no point opens the seam; 214 of 420 points open headers that commit to another history | accepted | `Sample(n, Root)` |
| T3 | the header before *S* has a wrong `prev_root`; re-chosen until no point opens it | accepted | `LastRoot` |

- The shipped mainnet proof (point at height 4 115 520) passed the prefix check for all 420 answers and for
  *L*. Median verification time in the C1 comparison was 434.80 ms before C1 and 436.66 ms after (five paired
  local runs, process start and file reading included).
- Deliberate breakages are caught: removing either check, folding k + 1 leaves instead of k, and reversing the
  order of the peaks.

#### C2. Explicit parameters

Fix (c, G, ε) in the specification, derive m with the formula in §8.7, and report c* (not just "sampled") in
`Passed` and in the words the wallet shows. Bind the parameter set into the seed (it already binds m) and bump
the format to `GSHP2` if m changes, so that old files are refused rather than reinterpreted.

**Status: partly implemented** (rule K241 of the GrinSight specification). The displayed value uses the
assumptions G = 2^64 and ε = 2^−64. For m = 420 the uniform-model threshold is 2^(−128/420) ≈ 0.8096.
The conservative threshold accounting for the reduction has the same value when rounded down to 80.95 %.
The wallet reports it only for successful sampling at the built-in point. G is an analysis parameter.
The verifier checks 420 answers when applied to a wallet point. The format and the seed are unchanged.

#### C3. The tail

Options, not decided:

1. **Directly checked suffix.** The proof carries the last N headers before *S* and the verifier validates them
   sequentially, `prev_root` included. This ties the difficulty of *S* to the history, and with it the cost of
   grinding *S*. It needs a wall-clock bound on timestamps, because a suffix with large time gaps can drive WTEMA
   down cheaply.
2. **FlyClient-style distribution.** Replace uniform sampling by g(x) plus a checked δ suffix, and redo the
   bound for Grin's DAA eras.
3. **Keep uniform sampling.** Rely on sequential validation after *S* and on tip selection. Document the
   hit probability for a particular region and the separate budget-dependent bound in §8.6.

#### C4. Seed hardening (discussion)

One possibility is to take interval endpoints from `total_difficulty` in the target and its predecessor.
An analysis would need to show that the predecessor belongs to the committed prefix and that these
locally opened intervals fit a single monotone work axis under the head's commitment. It would also need
to bound the cost of varying *S* under the applicable DAA and timestamp rules before relying on it for
the seed. These properties remain open.

#### C5. Wallet labelling and acceptance of imported points

**Decided and implemented** (decision of 2026-11-28; commit `4a72f08`). Import as a starting point is
removed. A wallet starts from its built-in point, from a point it made by checking a continuation of
its previous point, or from genesis. Points imported by earlier versions are preserved in
`retired-points-v1`.

A file for comparing a later point has a separate path. The wallet checks that the file links to the
recipient's selected start, validates its own headers forward to the comparison height, and compares the
hash. It can withhold broadcast on a mismatch. The file leaves the start and the header validation rules
as selected by the wallet.

The first proposal — keep imports and label them "vouched for by whoever produced the file" — is superseded.

### 11. Compatibility

C1 changes the verifier and keeps the file layout. A proof that passed the old verifier and supplies correct
prefixes for all its sampled targets and *L* still passes with the same bytes. The implemented part of C2
keeps m and the format. A future change of m would use a new format tag and rebuild the files. A directly
checked suffix would add data to the format.

## Drawbacks
[drawbacks]: #drawbacks

- Even with C1–C3, GSHP1 remains a probabilistic, non-interactive proof with a parameter-dependent failure
  probability. Full sequential validation from genesis has no such parameter, and GrinSight already offers it.
- Raising m or adding a suffix makes the file larger. Most of the size is pre-fork runs of 63 headers.
- Removing `Imported` points (C5) removes the ability to transfer a start between devices. Devices can
  compare a later point once the receiving wallet has checked the chain up to it.

## Rationale and alternatives
[rationale-and-alternatives]: #rationale-and-alternatives

- **Sequential validation from genesis.** Exact, no probability, no new trust. Costs O(n) headers and proof-of-
  work checks. It is the independent header path (`Genesis`, `LocalGenesis`). GSHP1 is a shortcut for devices
  or situations where that is too slow.
- **FlyClient with consensus commitments.** FlyClient's variable-difficulty MMR stores aggregate difficulty and
  time in every node, committed by every header, and Zcash added such a commitment in ZIP 221
  (`hashChainHistoryRoot`, with total work per subtree). For Grin this would mean a consensus change to the
  header MMR. GSHP1 carries a separate work root supplied by the prover. That root can be varied when trying
  seeds, as described in R1.
- **Header proofs served by nodes.** [grin#3963] proposes serving header-MMR proofs from a node's Foreign API,
  and [grin#3909] a FlyClient library. A sampling guarantee would depend on the commitment and sampling
  rules each proposal uses.
- **Superblock (NIPoPoW-style) counting.** The project's local analysis found a conditional bound for a
  different setting: a trusted earlier point, a bounded race, and a fixed counting grid. It does not transfer to
  bootstrapping from genesis (`Documents/BOOTSTRAP-PROOFS.md`).
- **Interactive challenges.** Fresh verifier randomness removes grinding when a live prover exists. It does not
  help files, and it adds rounds and a service that sees requests.
- **Recursive proofs (STARK, zkVM).** Could prove sequential validity exactly, but cost, size and Android
  verification are undemonstrated.
- **Historical baseline.** R2 records what the previous verifier allowed. C1 checks the sampled prefixes
  and C5 closes the corresponding route for importing a start.

## Prior art
[prior-art]: #prior-art

- **FlyClient** ([FlyClient]): MMR commitments in headers, work-weighted sampling with a head-heavy density, a
  directly checked suffix, and a check that every sampled block's MMR root commits to a prefix of the head's MMR.
  Non-interactive randomness from the head's hash, with grinding bounded by the proof-of-work puzzles the
  adversary can solve.
- **NIPoPoW** ([NIPoPoW]): superblock-based proofs of proof of work, designed for fixed difficulty.
- **ZIP 221** ([ZIP221]): a consensus-layer chain-history MMR for Zcash, with per-subtree total work, intended
  for FlyClient.
- **Grin issue #1555** ([grin#1555]): early discussion of a header MMR and of sampling proofs of work against it.
- **Bitcoin `assumevalid`** is a distinct optimisation. It can skip script checks for buried ancestors
  of an assumed-valid block under specified work and ancestry conditions. [Bitcoin Core #9484]

## Unresolved questions
[unresolved-questions]: #unresolved-questions

- Whether the fixed G = 2^64 and ε = 2^−64 of C2 are adequate, and whether c should be reported per proof.
- C3: suffix, FlyClient distribution, or neither; and the timestamp bound it needs.
- A quantitative bound on answerable work above a divergence under Grin's two difficulty rules, with
  explicit assumptions about existing branches, timestamp freedom and the cost of additional mining.
- A human cryptographic review of the whole construction.

## Future possibilities
[future-possibilities]: #future-possibilities

- A consensus-level work commitment in the header MMR, as in ZIP 221, would make GSHP1's separate tree
  unnecessary and grinding PoW-bounded.
- The same model could serve node-provided header proofs ([grin#3963]) and a FlyClient library in grin-core
  ([grin#3909]).
- **The state at the archive header.** GSHP1 is about headers. The state a light wallet collects at a node's
  archive header is a separate question, raised in the same review. GrinSight checks that state against the
  roots and sizes in the header — check 4 of [pruning]. It rebuilds the output MMR, matches the unspent count
  to the bitmap, and fully validates every block after the archive. Kernel signatures, the kernel/UTXO
  balance and the range proofs of the archived UTXO set are assumed (rule K236).

  Checking them in full on every collection was measured at about 0.95 GB of extra download and 13 CPU-minutes
  in one thread. The point at height 4 115 520 has 6 449 995 kernels; the archive at 4 123 440 has 353 480
  unspent outputs.

  Planned for the next minor version is an **anchor**: the sum of kernel excesses at the shipped point,
  computed once by a fully validating node and shipped and signed with the point. The wallet then fully checks
  only what is newer than the anchor: the signatures of later kernels, the range proofs of later unspent
  outputs, and the balance equation at its archive. Cost grows with the age of the anchor, not with the length
  of the chain. After each full check the wallet keeps its own anchor. Starting from genesis stays the path
  that trusts nothing shipped.

  Measured offline on the growth from 4 115 520 to 4 123 440 (5.53 days): 8 585 new kernels and 5 567 later
  unspent outputs, 6.8–8.9 MB of segments with proofs (1.2–1.6 MB a day, mostly range proofs), checked in
  12.9 s on one context and 1.4 s on 16. A full check of the whole archive on 16 threads took 70.5 s, plus
  about 0.95 GB of download.

## References
[references]: #references

- B. Bünz, L. Kiffer, L. Luu, M. Zamani. [FlyClient: Super-Light Clients for Cryptocurrencies][FlyClient].
  IEEE S&P 2020.
- A. Kiayias, A. Miller, D. Zindros. [Non-Interactive Proofs of Proof-of-Work][NIPoPoW].
- [ZIP 221: FlyClient — Consensus-Layer Changes][ZIP221].
- GrinSight published source at [v0.4.8][wallet-source-original] and [v0.4.9B][wallet-source].
  Snapshot `fc5add0` and commits `3dfcc8d`, `0fb8998` and `4a72f08` identify the development
  revisions cited in the review record. The [end-to-end tests][review-tests] are included with this RFC.

[FlyClient]: https://eprint.iacr.org/2019/226
[NIPoPoW]: https://eprint.iacr.org/2017/963
[ZIP221]: https://zips.z.cash/zip-0221
[Bitcoin Core #9484]: https://github.com/bitcoin/bitcoin/pull/9484
[grin#1555]: https://github.com/mimblewimble/grin/issues/1555
[grin#3909]: https://github.com/mimblewimble/grin/pull/3909
[grin#3963]: https://github.com/mimblewimble/grin/pull/3963
[pruning]: https://github.com/mimblewimble/grin/blob/master/doc/pruning.md#validation-of-fully-pruned-state
[wallet-source-original]: https://github.com/DanilaGrinRus/GrinSight/tree/820d7620c0b43289c6fe747c212f56883c48b962
[wallet-source]: https://github.com/DanilaGrinRus/GrinSight/tree/3542f79edf9478b1f1e529e4d88f619bf86d10cc
[wallet-sample]: https://github.com/DanilaGrinRus/GrinSight/blob/3542f79edf9478b1f1e529e4d88f619bf86d10cc/Source/chain/headers/src/sample.rs
[wallet-proof]: https://github.com/DanilaGrinRus/GrinSight/blob/3542f79edf9478b1f1e529e4d88f619bf86d10cc/Source/chain/headers/src/proof.rs
[wallet-builder]: https://github.com/DanilaGrinRus/GrinSight/blob/3542f79edf9478b1f1e529e4d88f619bf86d10cc/Source/chain/headers/src/proof/stream.rs
[wallet-checkpoint]: https://github.com/DanilaGrinRus/GrinSight/blob/3542f79edf9478b1f1e529e4d88f619bf86d10cc/Source/chain/headers/src/checkpoint.rs
[wallet-start]: https://github.com/DanilaGrinRus/GrinSight/blob/3542f79edf9478b1f1e529e4d88f619bf86d10cc/Source/chain/fly-chain/src/lib.rs#L172-L239
[wallet-report]: https://github.com/DanilaGrinRus/GrinSight/blob/3542f79edf9478b1f1e529e4d88f619bf86d10cc/Source/chain/fly-chain/src/node/checkpoints.rs#L337-L360
[review-tests]: ../assets/0000-grinsight-sampled-history-proof-forged-history.rs
