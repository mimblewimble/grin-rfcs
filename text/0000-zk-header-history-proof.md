- Title: `zk-header-history-proof`
- Authors: [DanilaBear](https://github.com/DanilaGrinRus)
- Start date: 2026-11-28 (rewritten 2026-12-08)
- RFC PR: [mimblewimble/grin-rfcs#96](https://github.com/mimblewimble/grin-rfcs/pull/96)
- Supersedes: [mimblewimble/grin-rfcs#95](https://github.com/mimblewimble/grin-rfcs/pull/95) (sampled proof, GSHP1)
- Tracking issue: [Edit if merged with link to tracking github issue]

---

## Summary
[summary]: #summary

This RFC specifies a succinct zero-knowledge proof that every Grin header from the Mainnet genesis to an endpoint *E* passes Grin's header rules. A light client checks one receipt of about 250 KB, which takes about 20 ms on a desktop CPU. Without it, the client would have to download and validate about 1.7 GB of headers.

**Each new proof extends the previous one.** An update proves only the headers since the last endpoint, so the work never restarts from genesis.

No consensus change and no node change are needed. It supersedes grin-rfcs#95, which described an earlier sampled design (GSHP1, [Appendix B](#appendix-b-gshp1)).

## Motivation
[motivation]: #motivation

A light client today has three options:

- **Validate from genesis.** Exact, but about 1.7 GB. Too heavy for phones.
- **Trust a checkpoint.** Then the client depends on whoever chose it.
- **Sample proofs of work (FlyClient).** Probabilistic. In Grin the prover supplies the work data and can grind the seed. Fixing that requires a hard fork, as in ZIP 221.

A succinct proof of full validation avoids all three problems. The client has to trust only three things:

- the proof system;
- the published verification program;
- the image ID pinned in the client binary, which it trusts anyway.

## Specification
[reference-level-explanation]: #reference-level-explanation

### 1. Statement

A valid receipt for *E* at height *H* states:

> There are headers h<sub>0</sub>…h<sub>H</sub> such that:
> - h<sub>0</sub> is the pinned Mainnet genesis;
> - each h<sub>i</sub> passes the rules of §2 given its predecessors;
> - h<sub>H</sub> has hash `header_hash`, cumulative difficulty `total_work`, and header MMR root `header_mmr_root`;
> - `context_commitment` commits to the data of §4.

The receipt covers headers only. Block bodies, the UTXO set and freshness are out of scope (§7).

### 2. Header rules

The rules are those of grin-core 5.5.2, as in `chain::pipe::validate_header` and `validate_pow_only`. For each header h with parent p:

1. **Height:** `h.height == p.height + 1`.
2. **Parent:** `h.prev_hash == hash(p)`.
3. **Header MMR:** `h.prev_root` equals the root of the header MMR over h<sub>0</sub>…p.
4. **Version:** `h.version == min(5, 1 + height / 262 080)`.
5. **Timestamp:** `h.timestamp > p.timestamp`.
6. **MMR growth:** the output and kernel MMRs each grow by at least one leaf, and the implied weight is at most 40 000.
7. **PoW:** 42 nonces; primary (`edge_bits ≥ 31`) or secondary (`edge_bits == 29`); the cycle verifies under the era's variant.
8. **Difficulty:** `target = h.total_difficulty − p.total_difficulty` must be positive, must not exceed the proof's scaled difficulty, and must equal `next_difficulty(height, window)`.
9. **Secondary scaling:** before version 5, `secondary_scaling` matches `next_difficulty`.

| Era | Heights | Version | Secondary (C29) | Difficulty |
|---|---|---|---|---|
| Launch | 0 – 262 079 | 1 | Cuckaroo | DMA, 60-block window |
| HF1 | 262 080 – 524 159 | 2 | Cuckarood | DMA |
| HF2 | 524 160 – 786 239 | 3 | Cuckaroom | DMA |
| HF3 | 786 240 – 1 048 319 | 4 | Cuckarooz | DMA |
| HF4 | 1 048 320 – | 5 | rejected | wtema, half-life 4 h, floor 16 384 |

The primary PoW is Cuckatoo31+ in all eras. Three more details must be reproduced exactly:

- The C31 graph weight decays weekly from height 524 160 and reaches zero at 826 560.
- Before HF4 the target secondary share is `90 − height / 11 648` percent.
- DMA pads pre-genesis rows as `global::difficulty_data_to_vector` does.

Header serialisation, BLAKE2b hashing and SipHash keying must be byte-identical to grin-core, preferably by reusing its code.

### 3. Formats

```
container = "GRINGP1\0" | journal (264 B) | receipt (bincode 1.3, fixint, ≤ 2 MiB)
journal   = "GRINR01\0" | image_id (32) | genesis_endpoint (112) | endpoint (112)
endpoint  = height u64 | header_hash [32] | total_work u64
          | header_mmr_root [32] | context_commitment [32]
```

The receipt is a RISC Zero `Succinct` receipt. Integers are big-endian.

### 4. Context

The context carries what is needed to continue validation after *E*: the last `min(H+1, 62)` headers (the difficulty window) and up to 64 header MMR peaks.

```
context_commitment = BLAKE2b-256("GRIN history checkpoint v1" | canonical(E)
    | per window row: timestamp u64 | difficulty u64 | secondary_scaling u32 | is_secondary u8
    | peaks)
```

Context fields outside the commitment are not trusted.

A Grin header hash covers only the proof of work; the other header fields are bound to it by the PoW itself. A verifier MUST therefore check the proof of work of every context header above genesis. Otherwise the fields of older context headers that are not in the commitment (MMR roots and sizes, kernel offset) can be changed without breaking the hash chain, and the same endpoint would have many byte-different point files.

### 5. Extension

The proof is built by two programs:

- **Leaf program** (`history_batch`). It takes a starting state and up to 1 024 consecutive headers, checks every header by §2, and commits the start state and the end state. A state is the 112-byte endpoint of §3.
- **Recursive program** (`history_join`). Its image ID is the one clients pin. It joins two neighbouring ranges:
  1. it reads its own image ID `self_id` as input;
  2. each of its two children is either a leaf receipt or a receipt of the recursive program itself;
  3. a leaf is verified inside the zkVM against the leaf image ID, which is compiled into the recursive program;
  4. a branch is verified inside the zkVM against `self_id`, and its journal must carry `self_id`;
  5. the end state of the left child must equal the start state of the right child, and each child must cover at least one header;
  6. it commits a journal with `image_id = self_id`, the start state of the left child and the end state of the right child.

**Extending a proof** is one more join: the existing receipt is the left child, and the new headers, proven as leaves, are the right child. Nothing before the old endpoint is proven again.

**Soundness.** A verifier accepts a receipt only if it verifies against the pinned ID *and* its journal carries that same ID (§6, check 3). So the journal was produced by the pinned recursive program. That program accepted its branch children only against the ID it committed, which is again the pinned ID. By induction, every branch in the tree was produced by the pinned program, and every leaf by the leaf program compiled into it. The verifier also checks that the start state is the pinned genesis endpoint (§6, check 4). This avoids the circularity of a program embedding its own ID.

Verifiers see only the final `Succinct` receipt. Its size and check time do not depend on *H* or on how many times the receipt was extended.

### 6. Verification

A verifier refuses the receipt at the first check that fails:

1. size limit and `GRINGP1\0` magic;
2. `GRINR01\0` magic;
3. `image_id` equals the pinned constant, which is compiled in and never read from input;
4. `genesis_endpoint` equals the pinned value;
5. `height > 0` and `total_work > 0`;
6. strict bincode decoding with no trailing bytes;
7. the receipt is `Succinct`; dev-mode and composite receipts are refused;
8. the receipt's journal equals the journal byte for byte;
9. `receipt.verify(image_id)` succeeds.

After that the client:

- rebuilds the verifier state at *E* from the context, checks the PoW of every context header, and checks that the state matches the endpoint and the commitment;
- validates every later header by §2, plus the future-time limit against the device clock;
- **accepts no tip whose chain does not contain *E*.**

A newer receipt from any source may replace the current one once it passes the same checks. A candidate with less work, or with equal work and a different hash, is refused.

### 7. Not covered

- **Freshness.** Peers' work decides the best tip, as for any client.
- **State:** bodies, kernels, range proofs, UTXO set.
- **The future-time limit.** It concerns when a header was received and cannot be proven later. Before *E* only strictly increasing timestamps are checked.

### 8. Threat model

**Assumptions:**

- **A1.** RISC Zero succinct receipts and in-zkVM verification are sound ([version and security level to be filled in]). There is no trusted setup, and dev mode is off.
- **A2.** The published program implements §2 exactly.
- **A3.** The pinned image ID can be reproduced from the published source.
- **A4.** BLAKE2b-256 is collision resistant.

| Adversary | Defence |
|---|---|
| Prover (including the author) proves a fake chain | A1–A3 |
| Prover substitutes another program | check 3 plus `verify` against the pinned ID |
| Prover extends a fake receipt | in-zkVM verification against the committed `self_id` (§5) |
| Peers serve a heavier chain without *E* | tip gating |
| Peers serve invalid headers after *E* | local validation |
| Receipt swapped in transit | checks 3–9 |
| All peers hostile (eclipse) | not prevented, as for any light client; use peers of several operators |

There are no prover-chosen parameters and no sampling. The only failure probability is the soundness error of the proof system.

### 9. Deliverables

1. This RFC.
2. **Header verification programs** (leaf and recursive):
   - source;
   - pinned toolchain and reproducible image IDs of both programs (the IDs also depend on the paths of the dependencies, which the build must fix);
   - test vectors across every era boundary and at height 826 560, with one negative test per rule.
3. **Prover:** a CLI for root, segment, join and extension.
4. **Standalone verifier:** a Rust crate and CLI implementing §6, with no wallet dependency and fuzz tests.

### 10. Measurements

These figures come from the GrinSight 0.5.2 reference implementation:

| | |
|---|---|
| Current Mainnet endpoint | height 4 134 220 |
| Receipt | 250 318 B, SHA-256 `5ddc808e…f8f1c7dc` |
| Image ID (recursive program, pinned by clients) | `8a6b7979…7c277cf7` |
| Image ID (leaf program) | `0cd51b0b…03755639` |
| Verification | ~20 ms for the receipt, ~28 ms with the context, on one desktop core; ~30 MB peak memory |
| Root receipt (from genesis, in segments) | 27 h on 20 RTX 5090 + 10 Nvidia L4 |
| Extension, about 6 months of headers | ~$350 of GPU time (estimate) |
| Empty profile to public tip | 510 s |

Phone timings are not measured yet.

## Drawbacks
[drawbacks]: #drawbacks

- A dependency on RISC Zero.
- The program is the statement: a bug in it cannot be seen in a valid receipt. This is why the source, the test vectors and independent review are required.
- A root receipt needs a GPU cluster, though only once.
- New installs download the headers since *E*, about 0.6 MB per day, which regular extensions keep small.

## Rationale and alternatives
[rationale-and-alternatives]: #rationale-and-alternatives

- **Sequential validation from genesis** stays available as the trust-nothing fallback.
- **FlyClient-style sampling** is probabilistic and grindable in Grin without a hard fork.
- **Signed checkpoints** move trust to the signers.
- **Node-served header proofs** (grin#3963) are no longer pursued.
- **RISC Zero** was chosen because:
  - its guest can reuse grin-core code;
  - receipts verify on a CPU with no trusted setup;
  - it verifies receipts in-zkVM, which extension needs.

## Prior art
[prior-art]: #prior-art

FlyClient (Bünz et al., IEEE S&P 2020), NIPoPoW, ZIP 221, and zkVM-based light clients and bridges in other chains.

## Unresolved questions
[unresolved-questions]: #unresolved-questions

- **U1.** Independent review of the program, above all at era boundaries and in the extension logic.
- **U2.** The exact RISC Zero version and its security level.
- **U3.** Who publishes extensions, and how often. Distribution needs no trust, but a schedule needs an owner.
- **U4.** Phone measurements on A55- and A53-only devices.
- **U5.** Testnet receipts.

## Future possibilities
[future-possibilities]: #future-possibilities

- Proving the kernel sum and UTXO commitments at *E*.
- Nodes serving the latest receipt.
- Adoption by other wallets, explorers and exchanges through the standalone verifier.

## Appendix A: GrinSight
[appendix-a-grinsight]: #appendix-a-grinsight

This appendix is informative. GrinSight 0.5.2 implements §3–§6:

- the verifier is `gpu_point::verify`;
- continuation from *E* is `resume_local` and `append`;
- an advancing local anchor is stored in two generations;
- `ZeroRisk::ready_for` gates the tip.

The owner can always choose validation from genesis instead.

## Appendix B: GSHP1
[appendix-b-gshp1]: #appendix-b-gshp1

GSHP1 sampled 420 headers weighted by work, from a Merkle-sum work tree supplied by the prover. Its proof was 8.3 MB at height 4 115 520 and took about 434 ms to check. It was removed in GrinSight 0.5.2 for three reasons:

- the seed was grindable;
- the tail before the point was unchecked;
- the receipt proves the full history in less space.

Its full analysis is in [grin-rfcs#95](https://github.com/mimblewimble/grin-rfcs/pull/95), revision `6c04c8d`.
