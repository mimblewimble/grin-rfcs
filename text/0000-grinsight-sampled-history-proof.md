- Title: `grinsight-sampled-history-proof`
- Authors: [DanilaBear](https://github.com/DanilaGrinRus) (GrinSight)
- Start date: 2026-11-28
- RFC PR: Edit if merged: [mimblewimble/grin-rfcs#0000](https://github.com/mimblewimble/grin-rfcs/pull/0000)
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
work and difficulty using the supplied short run, and verifies the sampled header's inclusion in the Grin
header MMR committed to by *S*. It performs these checks without downloading the full history. The wallet's
decision to trust a starting point is separate, as described in [C5](#c5-wallet-labelling-and-acceptance-of-imported-points).

This RFC documents the verifier exactly as it is implemented in GrinSight 0.4.8 (source tree at commit
`fc5add0`), the security model and every assumption it rests on, and what a passing proof does and does not
establish. It answers four questions raised in review:

1. the prover-controlled work-tree root is an input to the sampling seed, so it influences which headers are
   sampled (grinding);
2. a sampled header is accepted even if its own `prev_root` does not commit to the history the proof presents
   — **confirmed**: the verifier at `fc5add0` never checks it (fixed after review, C1);
3. m = 420 is not derived from a stated bound;
4. sampling is uniform over work, with no tail weighting and no directly checked suffix.

It proposes a prefix-consistency check that closes (2) without changing the file format, a rule for choosing m
from explicit parameters, and that no starting point be accepted on a GSHP1 alone.
No change to Grin consensus or to the Grin node is proposed.

**Status (2026-11-29).** C1 and C5 are implemented in GrinSight after this review (commits `3dfcc8d` and
`4a72f08`); C2 is partly implemented (parameters fixed and the bound reported; m and the format unchanged); C3
and C4 are open. End-to-end results at `fc5add0` and after C1 are in [C1](#c1-prefix-consistency-of-sampled-headers).

## Motivation
[motivation]: #motivation

### How GSHP1 is used in 0.4.8

A GrinSight wallet goes forward from a starting point *S*. Every header after *S* is validated by the full
header rules, including `prev_root` against the MMR peaks the wallet holds (`Source/chain/headers/src/chain.rs`).
What comes before *S* depends on the kind of starting point (`Source/chain/fly-chain/src/lib.rs`, `PointKind`):

| Kind | What vouches for the history before *S* |
|---|---|
| `Genesis`, `LocalGenesis` | every header from the network genesis, validated sequentially on this device |
| `Release` | the point shipped in the program; its GSHP1 is checked and reported as a status line (`history: sampled`, `history: the proof did not pass`) |
| `Imported` | a checkpoint record and a GSHP1 file chosen by the user; accepted **only** if the GSHP1 passes for exactly that point (`fly-chain/src/bootstrap/export.rs`, `VerifiedPair::sampled`). Removed after review (C5) |
| `Own`, `Development` | the user, or nobody. After review (C5), `Own` means only a point this wallet made from a chain it validated |

For `Release`, GSHP1 is an additional signal about a point the program already trusts. For `Imported`, GSHP1
is the only evidence: the file may come from the user's other device, from a mirror run with the operator tool
`grin-proof-provider`, or from anyone. In that case the producer of the proof must be treated as an adversary,
and "the proof passed" must have a stated meaning.

### Why an RFC

The project's own notes already say that no adversarial acceptance bound has been established for GSHP1
(`Documents/BOOTSTRAP-PROOFS.md`) and that the number of points is provisional
(`Source/chain/headers/src/proof.rs`, `POINTS`). A reviewer asked for the model and its assumptions in writing.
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

The work root is one of the seed inputs. For a fixed commitment, sampling is uniform over the claimed
work in the hash model, subject to the small reduction bias in [§5](#5-seed-and-points). A prover that can
vary the root can try other seeds, as discussed under [Grinding](#85-grinding-and-the-work-root-in-the-seed).

### What a passing proof tells you

Roughly: most of the claimed work is backed by headers that really carry that proof of work, at the heights
the history says.

How much is "most" depends on m and on how many times the prover could try again. With m = 420, if 10 % of the
claimed work cannot be answered for, one try passes with probability about 2^-64; at 20 % about 2^-135.

### What it does not tell you

- That the headers below *S* form **one chain**. In 0.4.8 nothing ties a sampled header's own commitment to
  its predecessors (`prev_root`) to the history the proof presents. Real headers from different places can be
  combined. This is the second review finding, and the first proposed change fixes it (implemented after
  review).
- That *S* is on the chain the rest of the network follows, or that it is recent. A valid proof stays valid
  forever, and it can be made for a point nobody else built on.
- Anything about small parts of the history. A dart lands on a part holding 0.1 % of the work with probability
  1 − 0.999^420 ≈ 34 %. A short fork just below *S*, or a short replaced window anywhere, passes most of the time
  even without any retrying.
- Anything about blocks: transactions, outputs, kernels and the UTXO set are outside GSHP1.

### Numbers, for one fixed seed

| Share of claimed work that cannot be answered for | Chance that all 420 darts miss it |
|---|---|
| 0.1 % | 0.66 |
| 1 % | 0.015 |
| 2 % | 2.1 × 10^-4 |
| 5 % | 4.4 × 10^-10 |
| 10 % | 6.1 × 10^-20 (≈ 2^-64) |
| 20 % | 2.0 × 10^-41 (≈ 2^-135) |
| 28 % | 1.2 × 10^-60 (≈ 2^-199) |

A prover who can try many seeds multiplies these numbers by the number of tries (see
[Grinding](#85-grinding-and-the-work-root-in-the-seed)).

### What changes for users

- `Genesis` and `LocalGenesis` points do not depend on GSHP1. Nothing changes for them.
- `Release` points: the status line keeps its meaning — an extra signal about a point the program ships.
- `Imported` points, and starting points pasted from elsewhere, are **no longer accepted** (decision of
  2026-11-28, see [C5](#c5-wallet-labelling-and-acceptance-of-imported-points)). A wallet starts from the point
  it ships, from genesis, or from a point it made itself from a chain it validated. A point a previous version
  imported is moved aside, not deleted, and the wallet falls back to the shipped point.

## Reference-level explanation
[reference-level-explanation]: #reference-level-explanation

### 1. Scope

The code described is the GrinSight 0.4.8 source tree at commit `fc5add0`:

- `Source/chain/headers/src/sample.rs` — work tree, seed, point drawing, leaf checks;
- `Source/chain/headers/src/proof.rs` — the GSHP1 format, the verifier `check`, the run check
  `verify_sample_run`, `POINTS = 420`;
- `Source/chain/headers/src/proof/stream.rs` — the builder used by wallets and the operator tool;
- `Source/chain/headers/src/rules.rs` — the header rules used for samples;
- `Source/chain/headers/src/checkpoint.rs` — the starting-point record and its check;
- `Source/chain/fly-chain/src/bootstrap/export.rs` and `lib.rs` — how a passing proof is used.

Hashes are BLAKE2b-256 without a key or personalisation; byte strings are concatenated as written; integers are
big-endian.

Sections 3–9 describe the code at `fc5add0`. What changed after review is marked in §10 and in the summary.

### 2. Notation

- *S*: the starting point, at height H. *L*: the header at height H − 1 (`proof.last`).
- R = `S.prev_root`: the root of the header MMR over heights 0 … H − 1.
- td(h): the `total_difficulty` field of the header at height h. td₀: the total difficulty of the network's
  genesis block, a constant compiled into the program (`proof::first_work`).
- w(h) = td(h) − td(h − 1) > 0: the work of the header at height h.
- W = td(H − 1) − td₀: the claimed work of the history, taken from *L*.
- m: the number of points (420).
- G: the number of seeds a prover can evaluate (grinding budget).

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

The `0u64` is the lower boundary of the sampled range: the whole history from height 1 is sampled. The bias of
the 128-bit reduction is below W / 2^128. Points are drawn with replacement.

### 6. Verification as implemented (`proof::check`)

Given a parsed proof and m:

1. *S* has height ≥ 3 and a valid proof of work (`pow::verify_size`).
2. *L* has height H − 1, `S.prev_hash == hash(L)`, and a valid proof of work.
3. *L* is the last leaf of the MMR under R: its path verifies at position `insertion_to_pmmr_index(H − 1)` and
   `mmr_size == insertion_to_pmmr_index(H)`.
4. W = td(L) − td₀ > 0, ρ.leaves = H − 1, ρ.top.sum = W.
5. 0 < m ≤ 4096 and the proof carries exactly m answers.
6. For every answer j:
   1. x_j is computed from the seed.
   2. The run's last header *h* (height k) has `index == k − 1`; the leaf is (k, hash(h), td(h) − td(prev)),
      where prev is the header before *h* in the run.
   3. The leaf lies under ρ by the work path, and its stretch [begin, begin + w) contains x_j.
   4. The run (`verify_sample_run`) has the length the difficulty rule of its era needs — 4 headers
      (heights k − 3 … k) from the fourth hard fork on, 63 headers (k − 62 … k) before it — and:
      - consecutive heights, each header's `prev_hash` is the hash of the one before, strictly increasing
        timestamps;
      - a valid proof of work for every header above height 0;
      - header version 5 and later: `rules::check_step(older, prev, h)` — version, edge bits, proof size,
        valid proof of work, a bound on MMR counts, at least one output and kernel added and at most one full
        block, work > 0, the proof-of-work difficulty of *h* at least its work, and its work exactly the
        WTEMA value computed from `prev` and `older`;
      - before it: the node's `next_difficulty` over the run's window (DMA), the work of *h* equal to it, the
        proof-of-work difficulty of *h* at least its work, and `secondary_scaling` equal to the computed value.
   5. *h* is in the MMR under R at position `insertion_to_pmmr_index(k)`.
7. The result reports H, hash(S), W, m and how many points fell before the fourth hard fork.

A Grin block hash is a hash of the proof-of-work solution, and a header-MMR leaf hashes only the position and
that solution. The other fields of a header are bound to its hash by the validity of the solution: the
Cuckoo-family graph is keyed by a hash of all other fields. This is why every opened header's proof of work is
checked, and why a header whose proof of work is not checked (the genesis block) is not bound by anything.

### 7. What 0.4.8 does not check

Exhaustively, for the history below *S*:

1. **`prev_root` of any sampled or run header.** `rules::check_step` documents that the caller checks
   `prev_root`; `verify_sample_run` and `check` never do. *After review:* C1 checks it for every opened header
   and for *L*; the other headers of a run stay unbound.
2. Links between runs: nothing ties consecutive runs, or a run and *L*, except their places in the MMR under R.
3. Any header that is not in a run: its validity, its work, even whether the MMR leaf at its height is the
   leaf the work tree says (the tree's leaf hashes are compared with headers only where a run is opened).
4. The genesis block: neither its hash nor its fields. Runs that reach height 0 use the genesis header given in
   the proof, without a proof-of-work check; W uses the compiled constant td₀.
5. Before the fourth hard fork, the version, edge-bit, proof-size and size checks that `check_step` performs
   after it (the pre-fork branch checks proof of work, links, time order and the DAA).
6. Timestamps beyond strict increase within a run: no median-past or future limit.
7. For a `Release` point, the difficulty of *S* and *L*: only a valid solution (`verify_size`), not its
   difficulty against their predecessors. For an `Imported` point, `checkpoint::check` adds
   `check_step(S−2, S−1, S)`, but S−1 and S−2 are checked only on their own (`check_alone`), so the work they
   claim is not tied to anything before them.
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
- **A4 (implementation).** The verifier is the code at `fc5add0`; in particular `pow::verify_size`,
  `next_difficulty` and the MMR proof verification of `grin_core` are correct.
- **A5 (network).** The verifier has entered the right network, so the proof-of-work parameters and the DAA
  match the heights.

#### 8.2 Adversary

The adversary writes every byte of the GSHP1 file. For an `Imported` point the adversary also chooses *S*,
subject to `checkpoint::check`. The adversary can evaluate the seed function G times and can mine M units of
work. It cannot change the verifier.

For a `Release` point the producer is the release process. GSHP1 then protects against a release built from a
history that does not carry its claimed work, not against a malicious program.

#### 8.3 Answerable points

Fix *S*, R and ρ. Call a point x **answerable** if the adversary can produce an answer that passes step 6 for
x. Let U ⊆ [0, W) be the answerable points and c = |U| / W.

Under the 0.4.8 checks, a leaf at height k with work w is answerable if and only if the adversary has some run
of real headers ending at a header *h* of height k with td(h) − td(prev) = w, valid proofs of work and DAA,
and *h* is the leaf at height k of the MMR under R. Two consequences:

- Copying is free. Every canonical header at height k is answerable for a leaf at height k with its canonical
  work. A prover who copies canonical headers at every height answers for work up to the canonical
  cumulative work.
- Splicing is allowed. Because no `prev_root` is checked, the headers at different heights of the committed
  MMR need not come from one chain. A canonical header can sit in a list whose earlier part is not canonical.

#### 8.4 One fixed commitment

**Lemma 1.** For a fixed (*S*, ρ, m), the probability over the random oracle that all m points are answerable
is c^m, up to the 2^-64-scale reduction bias.

This is the per-sample idealisation in `Documents/BOOTSTRAP-PROOFS.md`; it holds because the seed is computed
after *S* and ρ are fixed and the points are independent outputs of the oracle.

#### 8.5 Grinding and the work root in the seed

The tree ρ is not committed by consensus. If it were absent from the seed, the prover would see the points
first and could then place the leaf boundaries — the work of unopened leaves is unconstrained except for the
total — so that every point falls on an answerable leaf. Binding ρ into the seed is therefore necessary: it is
the Fiat–Shamir commitment to the statement. Its cost is that ρ is also a free variable for the prover:

- Changing one bit of any leaf that will not be opened changes ρ. Recomputing ρ costs about log₂ H ≈ 22
  hashes; the seed and the first few points add a handful more. With early abort a candidate seed costs a few
  dozen hashes, so 2^40 candidates take a single GPU hours, not years.
- For an `Imported` point the adversary can also vary *S*. *S* must meet the WTEMA difficulty computed from
  S−1 and S−2, whose own work is unconstrained (§7, item 7). *S* can therefore be cheap to re-mine.

In FlyClient the randomness comes from the chain head, so a fresh sample costs a new proof of work, and the
number of tries is bounded by the work the adversary can do. GSHP1 has no such bound: G is limited only by
hashing.

**Lemma 2 (union bound).** A prover that evaluates the seed at most G times passes with probability at most
G · max c^m, where the maximum is over the commitments it tries.

#### 8.6 What acceptance implies

Fix a failure probability ε and a grinding budget G, and let

c* = (ε / G)^(1/m).

If a GSHP1 passes, then — except with probability ε — the committed history is such that at least a fraction
c* of W is answerable (§8.3). Under the 0.4.8 checks this means: W is at most about 1/c* times the work of real
headers (copied or mined) that the prover can place at the right heights. With copying free, a prover with no
mining power can claim at most about the canonical work up to H − 1, divided by c*.

For m = 420:

| G | ε | c* | Unanswerable share that is still accepted with probability > ε |
|---|---|---|---|
| 1 | 2^-40 | 0.936 | up to 6.4 % |
| 2^40 | 2^-64 | 0.842 | up to 15.8 % |
| 2^64 | 2^-64 | 0.810 | up to 19.0 % |
| 2^64 | 2^-128 | 0.728 | up to 27.2 % |
| 2^80 | 2^-128 | 0.709 | up to 29.1 % |

Acceptance does **not** imply that the committed headers form one chain, that unopened headers are valid, that
*S* is canonical or recent, or anything about a part of the history smaller than 1 − c*.

#### 8.7 The number 420

`POINTS` is documented in the code as provisional. It is consistent with c = 0.72, G = 2^64, ε = 2^-128, which
requires m ≥ (64 + 128) / log₂(1 / 0.72) ≈ 406. That reading is a reconstruction: the project did not record a
derivation, and no stated (c, G, ε) is checked by the code or reported to the user. *After review:* G = 2^64 and
ε = 2^−64 are fixed and c* is reported (C2).

In general:

m ≥ (log₂ G + log₂(1/ε)) / log₂(1/c).

| c | G = 2^64, ε = 2^-40 | G = 2^64, ε = 2^-128 | G = 2^80, ε = 2^-128 |
|---|---|---|---|
| 0.50 | 104 | 192 | 208 |
| 0.72 | 220 | 406 | 439 |
| 0.80 | 324 | 597 | 647 |
| 0.90 | 685 | 1264 | 1369 |
| 0.95 | 1406 | 2595 | 2811 |

Proof size grows linearly in m. In 0.4.8 most of it comes from points before the fourth hard fork, which carry
63 headers each: the mainnet file at height 4,115,520 with m = 420 is 8,285,016 bytes.

### 9. Review findings

#### R1. The work root affects which headers are sampled

Correct, and intended: see §8.5. The consequence is that G must be budgeted explicitly. With m = 420, grinding
does not help against a large unanswerable share (more than about 20–30 %, by the table above). It removes any
remaining chance of catching a small one, which uniform sampling barely had (R4).

#### R2. A sampled header with an invalid `prev_root` is accepted

**Confirmed by inspection.** `proof::check` compares `S.prev_root` only with inclusion paths. Neither
`verify_sample_run` nor `rules::check_step` reads a sampled header's `prev_root`. The comment on `check_step`
says the caller checks it, and in `check` the caller does not. A header *h* at height k is accepted when it is
the leaf at height k of the MMR under R, whatever `h.prev_root` commits to.

Why it matters: it is what makes splicing (§8.3) possible. An example for an `Imported` point:

1. Take the canonical headers 0 … H − 1, except a window [a, b) that the adversary replaces with headers of its
   own. The headers can be low-difficulty, or not valid at all if they will not be opened.
2. Build the header MMR over this list and its work tree. *L* is the last entry of the list: the canonical
   header at H − 1 (then *S* costs one block at network difficulty) or a header of the adversary's own whose
   claimed total difficulty equals the canonical one (then *S* can be cheap, §8.5). *S* is a new header on top
   of *L* whose `prev_root` is the root of this list.
3. Canonical headers above b are answerable, though their `prev_root` commits to the canonical window, not to
   the replaced one.
4. Points land in [a, b) with probability equal to its share of W, and grinding removes most of that.

The result passes with W equal to the canonical work, while the history it presents is not the canonical chain
and not a chain at all.

FlyClient closes exactly this: its verifier "checks that the MMR root stored in every sampled block commits to a
subtree of M_n", recomputing the root of the k − 1 prefix from the same inclusion proof and comparing it with
the root in block k ([FlyClient], Algorithm 2). [Change C1](#c1-prefix-consistency-of-sampled-headers) does the
same for GSHP1.

#### R3. m = 420 is not derived

Confirmed: see §8.7. [Change C2](#c2-explicit-parameters) makes the parameters explicit.

#### R4. Uniform sampling and the tail

GSHP1 samples uniformly over work. FlyClient samples with density g(x) = 1 / ((x − 1) ln δ), which concentrates
samples near the head, and checks the last δ fraction of blocks directly ([FlyClient]). This is what lets
FlyClient catch a fork of any length. GSHP1 cannot: a fork below *S* holding a share φ of W is sampled at all
with probability 1 − (1 − φ)^m.

In GrinSight this is partly mitigated outside GSHP1. Every header after *S* is validated fully, and the tip the
wallet follows must be reachable from *S*. A point on a dead fork leads nowhere unless the adversary also
supplies a chain on top of it. GSHP1 by itself is not a chain-selection rule, and must not be used to compare
competing candidates (`Documents/BOOTSTRAP-PROOFS.md` records that no product decision does).

#### R5. Smaller items

- Genesis is not bound (§7, item 4). It affects at most points in the first 62 blocks' share of work.
- Pre-fork runs skip the version and size checks (§7, item 5). Proof of work and the DAA are still checked.
- No wall-clock bound on timestamps inside runs (§7, item 6). It matters once the tail is sampled (C3), because
  timestamps drive the DAA.

### 10. Proposed changes

None of these is implemented at `fc5add0`. Status after review (2026-11-29): C1 and C5 implemented, C2 partly,
C3 and C4 open.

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

Effect: with C1 and A1, every opened header's committed prefix equals the committed history up to its height.
All opened headers then lie on one list consistent with R. A canonical header is answerable only if the
committed history up to it is canonical (A3). After a divergence at height F, every answerable header above F
is one the adversary mined, or a real header of a fork that shares the same prefix. This is the property the
FlyClient analysis needs.

Tests to add:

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

- The shipped mainnet proof (point at height 4 115 520) passes: all 420 sampled mainnet headers and *L* match
  their prefixes. Median verification time: 434.80 ms before C1, 436.66 ms after (five paired local runs,
  process start and file reading included).
- Deliberate breakages are caught: removing either check, folding k + 1 leaves instead of k, and reversing the
  order of the peaks.

#### C2. Explicit parameters

Fix (c, G, ε) in the specification, derive m with the formula in §8.7, and report c* (not just "sampled") in
`Passed` and in the words the wallet shows. Bind the parameter set into the seed (it already binds m) and bump
the format to `GSHP2` if m changes, so that old files are refused rather than reinterpreted.

**Status: partly implemented** (rule K241 of the GrinSight specification). The specification fixes G = 2^64 and
ε = 2^−64. For m = 420 this gives c* = 2^(−128/420) ≈ 0.8096, which the wallet shows rounded down as 80.95 %.
The bound counts only work backed by headers with valid proof of work and a consistent prefix (C1). m and the
format tag are unchanged, so no file needs rebuilding. Binding the parameters into the seed is left for the
first change of m.

#### C3. The tail

Options, not decided:

1. **Directly checked suffix.** The proof carries the last N headers before *S* and the verifier validates them
   sequentially, `prev_root` included. This ties the difficulty of *S* to the history, and with it the cost of
   grinding *S*. It needs a wall-clock bound on timestamps, because a suffix with large time gaps can drive WTEMA
   down cheaply.
2. **FlyClient-style distribution.** Replace uniform sampling by g(x) plus a checked δ suffix, and redo the
   bound for Grin's DAA eras.
3. **No change to GSHP1.** Rely on full validation after *S* and on tip selection, and state that GSHP1 is
   blind to anything below a 1 − c* share of W.

#### C4. Seed hardening (discussion)

With C1 in place, the leaf positions could be taken from the `total_difficulty` fields of the opened header and
its predecessor, which proof of work already binds, instead of from the separate tree. The seed would then
depend only on *S*. That makes grinding cost one header at *S*'s difficulty, which is only meaningful together
with C3, since otherwise *S* can be cheap. This needs its own analysis and is not proposed for the next
release.

#### C5. Wallet labelling and acceptance of imported points

**Decided and implemented** (decision of 2026-11-28; commit `4a72f08`). Import of starting points, and of
point + GSHP1 pairs, is removed. A wallet starts only from the point it ships, from genesis, or from a point it
made itself from a chain it validated. A GSHP1 is never the only ground for accepting a starting point.
Points imported by earlier versions are moved to `retired-points-v1`, not deleted.

The first proposal — keep imports and label them "vouched for by whoever produced the file" — is superseded.

### 11. Compatibility

C1 changes only the verifier. Every honest proof built from a valid chain passes it unchanged, because honest
headers have correct `prev_root`. Proofs that pass today and fail after C1 are exactly the ones C1 is meant to
reject. C2 as implemented keeps m and the format; a later change of m changes the format tag, and files must be
rebuilt then. C3 adds data to the format.

## Drawbacks
[drawbacks]: #drawbacks

- Even with C1–C3, GSHP1 remains a probabilistic, non-interactive proof with a parameter-dependent failure
  probability. Full sequential validation from genesis has no such parameter, and GrinSight already offers it.
- Raising m or adding a suffix makes the file larger. Most of the size is pre-fork runs of 63 headers.
- Removing `Imported` points (C5) costs convenience: a starting point can no longer be carried from one device
  to another. A transfer signed by a key only the user's own wallets hold is a possible later addition.

## Rationale and alternatives
[rationale-and-alternatives]: #rationale-and-alternatives

- **Sequential validation from genesis.** Exact, no probability, no new trust. Costs O(n) headers and proof-of-
  work checks. In 0.4.8 it is the independent path (`Genesis`, `LocalGenesis`). GSHP1 is a shortcut for devices
  or situations where that is too slow.
- **FlyClient with consensus commitments.** FlyClient's variable-difficulty MMR stores aggregate difficulty and
  time in every node, committed by every header, and Zcash added such a commitment in ZIP 221
  (`hashChainHistoryRoot`, with total work per subtree). For Grin this would mean a consensus change to the
  header MMR. GSHP1 carries a separate work root supplied by the prover. That root can be varied when trying
  seeds, as described in R1.
- **Header proofs served by nodes.** [grin#3963] proposes serving header-MMR proofs from a node's Foreign API,
  and [grin#3909] a FlyClient library. Both still need a stated sampling model; this RFC's model applies to them.
- **Superblock (NIPoPoW-style) counting.** The project's local analysis found a conditional bound for a
  different setting: a trusted earlier point, a bounded race, and a fixed counting grid. It does not transfer to
  bootstrapping from genesis (`Documents/BOOTSTRAP-PROOFS.md`).
- **Interactive challenges.** Fresh verifier randomness removes grinding when a live prover exists. It does not
  help files, and it adds rounds and a service that sees requests.
- **Recursive proofs (STARK, zkVM).** Could prove sequential validity exactly, but cost, size and Android
  verification are undemonstrated.
- **Impact of doing nothing.** `Imported` acceptance keeps a meaning nobody has stated, and a splicing attack
  (R2) passes with high probability. Both are closed after review by C1 and C5.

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
- **Bitcoin `assumevalid` and checkpoints**: trust in a point shipped with the software, which is the
  `Release` case here without the sampled check.

## Unresolved questions
[unresolved-questions]: #unresolved-questions

- Whether the fixed G = 2^64 and ε = 2^−64 of C2 are adequate, and whether c should be reported per proof.
- C3: suffix, FlyClient distribution, or neither; and the timestamp bound it needs.
- A proof that C1 suffices: that with prefix consistency, answerable work above a divergence point needs the
  adversary's own proof of work, across both DAA eras of Grin. The argument in §10 is a sketch, not a proof.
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

- [FlyClient]: B. Bünz, L. Kiffer, L. Luu, M. Zamani. *FlyClient: Super-Light Clients for Cryptocurrencies.*
  IEEE S&P 2020. https://eprint.iacr.org/2019/226
- [NIPoPoW]: A. Kiayias, A. Miller, D. Zindros. *Non-Interactive Proofs of Proof-of-Work.*
  https://eprint.iacr.org/2017/963
- [ZIP221]: *ZIP 221: FlyClient — Consensus-Layer Changes.* https://zips.z.cash/zip-0221
- [grin#1555]: https://github.com/mimblewimble/grin/issues/1555
- [grin#3909]: https://github.com/mimblewimble/grin/pull/3909
- [grin#3963]: https://github.com/mimblewimble/grin/pull/3963
- [pruning]: *Pruning Blockchain Data — Validation of Fully Pruned State.*
  https://github.com/mimblewimble/grin/blob/master/doc/pruning.md#validation-of-fully-pruned-state
- GrinSight 0.4.8 source, commit `fc5add0`: `Source/chain/headers/src/{sample.rs, proof.rs, proof/stream.rs,
  rules.rs, checkpoint.rs}`, `Source/chain/fly-chain/src/{lib.rs, bootstrap/export.rs}`,
  `Documents/BOOTSTRAP-PROOFS.md`. After review: commits `3dfcc8d` (C1), `0fb8998` (test of the C1 calls) and
  `4a72f08` (C5); end-to-end tests T1–T3 in `assets/0000-grinsight-sampled-history-proof-forged-history.rs`.
