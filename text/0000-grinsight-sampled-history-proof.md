- Title: `grinsight-sampled-history-proof`
- Authors: [DanilaBear](https://github.com/DanilaGrinRus) (GrinSight)
- Start date: 2026-11-28 (revised 2026-12-06)
- RFC PR: [mimblewimble/grin-rfcs#95](https://github.com/mimblewimble/grin-rfcs/pull/95)
- Tracking issue: [Edit if merged with link to tracking github issue]

---

## Summary
[summary]: #summary

GrinSight is a light verifying Grin wallet. It does not download the whole header history. It starts
from a header *E* (the "starting point") and validates every later header with the ordinary Grin
consensus rules.

Since GrinSight [v0.5.1G][wallet-051g], the Mainnet starting point comes with a **ZeroRisk receipt**. The receipt is a
RISC Zero succinct receipt. Its public journal binds two things: the exact Grin Mainnet genesis and an
endpoint *E*. The endpoint consists of the height, the header hash, the total difficulty, the header
MMR root, and a commitment to the context needed to continue validation. The wallet checks the receipt
on the device's CPU, against a guest image ID pinned in the program. The wallet itself needs no network
service, no GPU and no signature from the release team.

The first revision of this RFC described **GSHP1**, a FlyClient-style sampled proof of cumulative work.
GSHP1 is still shipped for profiles that use the earlier built-in point. It is now summarised in
[Appendix A](#appendix-a-gshp1-the-earlier-sampled-proof). Its full analysis remains in revision
`6c04c8d` of this PR.

The file name and title of this RFC are kept from the first revision so the PR path does not change.
The content now describes the receipt; "sampled" refers to the earlier GSHP1 path.

This RFC documents:

- the receipt and point formats;
- the checks the wallet performs;
- what the receipt does and does not establish;
- the assumptions the receipt rests on.

It asks for review, above all of the guest program that defines what the receipt proves (see
[U1](#unresolved-questions)).

> [!IMPORTANT]
> The source of the production guest (image `8a6b7979…`) and a reproducible build of that image ID are
> not yet public. Until they are, the receipt is only as good as whoever built the image. See
> [U1](#unresolved-questions).

## Changes from the previous revision
[changes]: #changes-from-the-previous-revision

- **Reference version.** The reference version is GrinSight 0.5.2 (branch `work/0.5.2`). The receipt
  first shipped in the published release [v0.5.1G][wallet-051g] (commit `3f0c0405c270`). Before, the
  reference was v0.4.8 / v0.4.9B. 0.5.2 changes nothing in the receipt, point or anchor formats. It removes
  the separate archive-staging helper (see §5). It also skips the redundant GSHP1 status check at
  startup while the receipt gates the tip (see §4a).
- **Built-in Mainnet point.** The point is at height 4 134 220 with a 250 318-byte receipt. Before, it
  was at 4 115 520 with an 8 285 016-byte GSHP1 file.
- **How a new profile starts.** A new Mainnet profile no longer relies on the point record and the origin
  record, with GSHP1 only as a status signal. Its selected chain must reach the header proved by the
  receipt before the wallet gets a tip (§4a). Once the receipt is old enough, the receipt itself becomes
  the start (`PointKind::ZeroRisk`).
- **Sampling material is out of the main text.** The sampling model no longer applies to the ZeroRisk
  path, so it moved to the appendix. This covers the seed, m = 420, G, ε, c\*, Lemma 1, and the tail and
  grinding discussion (C2–C4).
- **New sections.** Added: the trust assumptions of the proof system, the context commitment, the
  advancing local anchor, and the open item of publishing the guest.
- **Corrected description of the origin record.** It lists the public nodes of several operators that
  named the point at release time. It is not signed by them and is not a live attestation.

## Motivation
[motivation]: #motivation

A light wallet needs the header at its starting point before it can follow the chain. There are three
ways to get it, each with a cost:

- **Validating from genesis.** This is exact, but costs O(n) header downloads and PoW checks. That is
  over four million headers on Mainnet, about 1.7 GB over the network.
- **Trusting a shipped checkpoint.** This makes the wallet only as honest as whoever chose the
  checkpoint.
- **A sampled proof (GSHP1).** This bounds the work behind the point probabilistically. However, the
  prover supplies the work tree, can grind the seed, and leaves the tail before the point unchecked.

A succinct proof of full validation removes this trade-off. The release team runs the validation once,
inside a zkVM, from genesis to *E*. The wallet then checks a constant-size receipt instead of
re-running that validation, and it does not have to trust who produced the receipt.

What the wallet trusts is reduced to:

- the soundness of the proof system;
- the correctness of the guest program;
- the image ID compiled into the wallet binary.

The wallet binary is trusted in any case.

The design is a deliberate compromise between two goals. The wallet should depend on no one after
installation: no signer, no service, no node it must believe. At the same time, a new user should not
have to download about 1.7 GB of headers. One fixed receipt gives the history up to *E* in 250 KB.
After *E* the wallet validates everything itself and keeps its own anchors (§4).

## Community-level explanation
[community-level-explanation]: #community-level-explanation

### Starting points

The wallet records who or what vouches for its starting point (`Source/chain/fly-chain/src/lib.rs`,
`PointKind`):

| Kind | What precedes *E* |
|---|---|
| `ZeroRisk` | Headers authenticated by the local check of the embedded receipt, used directly as the start. This is chosen when the receipt is old enough for the archive window, or newer than the release record (§4a). |
| `Genesis`, `LocalGenesis` | Headers validated sequentially on the device from the network genesis. The owner can always choose this; the choice takes precedence over the built-in point. |
| `Release`, `ReleaseAfterRetirement` | The earlier built-in point (4 115 520), checked by the point record and the origin record, with GSHP1 reported as a status ([Appendix A](#appendix-a-gshp1-the-earlier-sampled-proof)). `ReleaseAfterRetirement` marks profiles whose old imported points were archived (C5). |
| `Own` | A point the wallet made from its own verified chain. It inherits the assumptions of the point it continued from. |
| `Development`, `Unknown` | Test chains, or no point selected. Results on top are provisional. |

### What happens on first start

1. The wallet opens an empty Mainnet profile. It can also be the first launch of a 0.5.1G build on an
   existing profile that has no ZeroRisk store.
2. The chain process verifies the embedded receipt and its context.
3. The chain process writes two verified copies (generations) of the point and publishes them with one
   atomic rename.
4. The ordinary header chain is opened.
   - If the receipt is recent, the chain starts from the release point (4 115 520). This is the case for
     the 0.5.1G receipt on first start.
   - Otherwise, it starts directly from *E* (§4a).
5. Each header received from ordinary peers is validated with the standard Grin header rules. Headers
   after *E* also advance a local **anchor** journal, which starts from the receipt.
6. The wallet gets no tip until the selected chain's tip equals the anchor's tip. This means the selected
   chain must pass through *E*. A release point that does not lie on the proved history can therefore
   never give the wallet a tip.
7. On restart, the journal is re-validated against the same receipt.

Testnet has no receipt and uses its own start path.

### What does not change

- **Tip selection.** The best public tip is still selected by accumulated work among peers.
- **Coin state.** The UTXO archive (PIBD segments), block bodies, the coinbase maturity window and the
  wallet scan are checked exactly as before.
- **Spendability.** The receipt is about headers only. It never makes funds spendable on its own.

## Reference-level explanation
[reference-level-explanation]: #reference-level-explanation

All integers are big-endian. *E* is the proved endpoint header at height H.

### 1. Receipt container (`.gsz`)

```
container = "GRINGP1\0" | journal (264 bytes) | receipt (bincode, ≤ 2 MiB)
journal   = "GRINR01\0" | image_id (32) | genesis_endpoint (112) | endpoint (112)
endpoint  = height u64 | header_hash [32] | total_work u64 | header_mmr_root [32] | context_commitment [32]
```

The verifier (`gpu_point::verify`, `Source/chain/gpu-point/src/{lib,receipt}.rs`) checks the following
in order. The container is refused at the first check that fails.

1. The container is at most `8 + 264 + 2 MiB` bytes and starts with `GRINGP1\0`.
2. The journal starts with `GRINR01\0`.
3. `image_id` equals the pinned constant `8a6b7979…7c277cf7`. The image ID is compiled into the
   program and is never taken from the file, a server or local configuration.
4. `genesis_endpoint` equals all 112 bytes of the pinned Mainnet genesis endpoint.
5. The endpoint has `height > 0` and `total_work > 0`.
6. The receipt decodes as bincode 1.3 with fixed-width integers and a 2 MiB limit, with no trailing
   bytes.
7. The receipt is a `Succinct` receipt. Composite and fake receipts are refused.
8. `receipt.journal` equals the journal byte for byte.
9. `receipt.verify(image_id)` succeeds.

The verifier then returns the authenticated endpoint.

### 2. Point file (`.gspoint`) and context

```
point   = "GRINPT1\0" | len u32 | container (len bytes) | context
context = "GRINCTX1" | peak_count u8 | header_count u8 | peaks [32]·peak_count
          | (len u16 | canonical header)·header_count
```

`header_count` must equal `min(H + 1, 62)`, and `peak_count ≤ 64`. Each context header must re-encode
to exactly its bytes. The first context header must be at height `H + 1 − header_count`.

The wallet uses the context headers and peaks to rebuild a header verifier at *E*
(`GenesisVerifier::resume_local`, `resume.rs`). The 61-row difficulty window is reconstructed from the
context. The oldest header supplies only the preceding cumulative difficulty.

The rebuilt verifier's tip must match the endpoint in four fields:

- height;
- header hash;
- total difficulty;
- MMR root of the peaks.

Next, the wallet recomputes the context commitment:

```
context_commitment = BLAKE2b-256( "GRIN history checkpoint v1"
                                 | canonical(E)
                                 | for each context row used by the difficulty window:
                                     timestamp u64 | work u64 | secondary_scaling u32 | is_secondary u8
                                 | peaks )
```

It must equal the endpoint's `context_commitment`.

Fields of context headers outside this commitment are not trusted. They are never returned through the
API, and they are never used for coin state.

### 3. Continuing after *E*

`VerifiedPoint::append` checks each later header with the same consensus code as sequential validation
from genesis:

- PoW;
- difficulty, including the rule changes that depend on height;
- parent hash;
- `prev_root` against the rebuilt header MMR;
- timestamps within Grin's usual tolerance of the device clock.

If the device clock is outside that tolerance, the chain process waits and retries every 5 s. Until a
check succeeds, it reports an empty selected tip to the wallet.

### 4. Storage and the advancing anchor

- **Two generations.** Each profile stores two verified generations under `gpu-point/`. If one is
  damaged, the wallet opens the other. If both are damaged, or the store disappears from an enrolled
  profile, the wallet requires recovery. The marker `zerorisk-required-v1` sits outside the generations,
  so losing the store cannot silently downgrade the profile to the ordinary start.
- **Importing a point.** An imported `.gspoint` goes through the same checks. A candidate with less work
  than the verified tip of the current journal is refused. So is a candidate with equal work and a
  different hash.
- **Advancing the anchor.** `Anchor::maintain_selected` takes the branch chosen by the standard
  `HeaderChain` and validates up to 64 headers per pass.
- **Reorganisations.** On a reorg to a heavier branch, the anchor looks for the last common verified
  header and rebuilds the journal in parts, reporting `Rebasing` meanwhile. If there is no common header,
  it reports `NeedsRebase`. The current journal is kept until the target tip is verified.
- **The receipt itself never moves.** It stays at H. Only the locally validated journal advances.
- **Design: one fixed point, then the wallet's own anchors.** The receipt is meant to be produced once,
  not refreshed with every release. Everything after *E* is validated by the wallet itself. The wallet
  keeps advancing its own anchor and makes its own later points (`Own`), which inherit the receipt's
  guarantee because they are validated forward from *E*. A new receipt is an exception, not a routine
  (U4).

### 4a. Selecting the start and gating the tip

`gpu_archive::startup` (`Source/chain/fly-chain/src/node/gpu_archive.rs`) runs when three conditions
hold:

- the profile would start from the built-in point;
- a verified anchor exists;
- no ordinary `headers.dat` is present yet.

In that case, the receipt becomes the start (`PointKind::ZeroRisk`, with a separate `selected-<hash>`
header directory) when either of the following holds:

- the receipt is newer than the release record, or
- `H ≤ archive_height(anchor tip) − coinbase_maturity`.

The second condition means the anchor has advanced far enough that the archive and its maturity window
lie above *E*. With Grin's constants this is about 2 880 + 1 440 + up to 720 blocks past *E*.

Otherwise, the ordinary chain starts from the release point. Either way, `ZeroRisk::ready_for` releases a
tip to the wallet only when all three of the following hold:

- the anchor phase is `current`;
- no branch switch is pending;
- the anchor's tip header equals the selected chain's tip header.

The anchor validates only descendants of *E* from the receipt's own context. A selected chain that does
not contain *E* therefore never satisfies the gate. Because each header after the release point is
checked against `prev_root`, the release point is then an ancestor of *E* and is covered by
`header_mmr_root`.

The wallet's status line differs by mode:

- **receipt as the start:** "history: recursive receipt from network genesis";
- **release point as the start:** in v0.5.1G the status still comes from the GSHP1 check of the release
  point (Appendix A). In 0.5.2 that check is skipped while an active anchor gates the tip, and the status
  reads "history: gated by ZeroRisk receipt". Profiles without a ZeroRisk store keep the GSHP1 status.

### 5. Relation to coin state

The working chain checks two things directly in the selected header generation:

- the full header of its archive;
- the presence of header history from the coinbase-maturity floor up to the archive.

(v0.5.1G also had a separate helper, `Store::stage_for_archive`, that built such a generation from the
anchor journal. 0.5.2 removed it, and the start height is now taken from `checkpoint_height`.) Before
the archive can serve the wallet, it must pass the ordinary checks:

- PIBD segment verification;
- block bodies;
- the wallet cursor;
- confirmation of the public tip.

A `current` anchor status refers to headers only.

### 6. What the receipt establishes

Given assumptions A1–A4 below, a verified receipt establishes the following. There is a header sequence
from the pinned Mainnet genesis to a header with hash `header_hash` at height H, with total difficulty
`total_work` and header MMR root `header_mmr_root`. The guest with image `image_id` accepted every
transition in that sequence.

What "accepted" means is fixed entirely by the guest program. The intended relation is Grin header
validation:

- version;
- height;
- parent hash;
- `prev_root` and header MMR;
- timestamp rules;
- PoW for every header:
  - Cuckaroo and its successors on the secondary side;
  - Cuckatoo C31 and later on the primary side;
- the difficulty rule of each era, including the secondary scaling and the change at HF4;
- cumulative difficulty.

The research guests in the GrinSight history implement this relation for the genesis → 1 transition and
for HF1 batches on C29. Their source is in the history at commit `f11aa86~1`, under
`Source/research-*-receipt`. The production guest behind `8a6b7979…` is not yet in the source tree
([U1](#unresolved-questions)).

### 7. What the receipt does not establish

- **Freshness.** It does not show that *E* is recent or that the chain containing *E* is the current
  best chain. Tip selection among peers decides that, as before.
- **Coin state.** It says nothing about block bodies, kernels, range proofs, the UTXO set or the kernel
  sum. See §5 and [Future possibilities](#future-possibilities).
- **Other context fields.** Context-header fields outside the commitment of §2 are not covered.
- **Wall-clock time at proving.** It gives no bound relative to wall-clock time at proving time beyond
  what the guest enforces. Timestamps after *E* are checked against the device clock.

### 8. Assumptions

- **A1 (proof system).** RISC Zero 3.x succinct receipts and their recursion are sound at the security
  level stated for the version used. The verifier is built without dev mode.
- **A2 (guest).** The guest with image `8a6b7979…` implements Grin header validation exactly, including
  every hard-fork boundary up to H.
- **A3 (image).** The image ID pinned in the wallet is the ID of a reviewed guest build that anyone can
  reproduce. Trust in A3 is trust in the wallet binary, which a user already needs.
- **A4 (hashes).** BLAKE2b-256 is collision resistant. This matters for header hashes, the header MMR and
  the context commitment.

There is no parameter chosen by the prover, no sampling and no seed. Under A1–A4, the only failure
probability is the soundness error of the proof system.

### 9. Measurements and acceptance

- **Built-in Mainnet point.** Height 4 134 220. The receipt is 250 318 bytes, SHA-256
  `5ddc808eaef69753f9ee217b7cf71b142451db938dc7b9f39fedd4fbb8f1c7dc`. It is embedded in the chain
  binary.
- **Live Mainnet run on an empty profile.** Starting from *E*, the wallet reached the public tip 4 136 538
  in 510 s. This included the archive range-proof check and a scan of 4 603 parts. A fresh process
  re-confirmed the tip in 21 s. The journal held exactly 2 318 consecutive headers after *E*, and both
  stored receipts matched the embedded one byte for byte.
- **Advancing and restart across platforms.** Two anchor extensions (4 134 221 and 4 134 222) and an
  offline restart, run on Windows (portable), Linux and Android 15 x86_64. On macOS the embedded receipt
  was checked independently inside the DMG.
- **Tests.** 133 `fly-chain` tests pass, covering first start, Testnet, storage failures, fallback to the
  backup, re-import, restart and modern headers.
- **Research receipt for genesis → 1.** 224 266 bytes. Proving took 133.5 s; verifying took 0.018 s.

### 10. Cost of the check on a desktop (measured)

Setup:

- binary: `grinsight-chain` from the v0.5.1G Linux package;
- machine: Linux VM on an AMD Ryzen 7 7800X3D;
- profile: empty Mainnet profile, no peer;
- method: timings taken from syscall timestamps under `strace`.

Results:

| Step | Time |
|---|---|
| One check of the receipt and its context | about 19–20 ms (single-threaded) |
| First start: install check, then reopening both generations | about 40–60 ms in total for the receipt |
| Files written on first start | two point files of 250 318 bytes each, plus two 72-byte journal prologues |
| Peak memory of the chain process | about 30 MB (Testnet profile without a receipt: about 8 MB) |
| CPU in the first 2 s of the process | 0.37 s in v0.5.1G; about 0.35 s of it is the GSHP1 check behind the status line in release-point mode (§4a). 0.5.2 removes that check while the anchor is active. |

### 11. Expected cost on phones (estimate)

These figures are not measured on phones. They take the desktop time from §10 and multiply it by the
typical single-core performance gap between that desktop and each class of phone CPU. For the in-order
Cortex-A55/A53 cores they add a further 1.5× margin, because the check is dominated by hashing and field
arithmetic.

| Phone class (big core) | Slowdown vs. desktop | One check | First start (3 checks) | Later start (2 checks) |
|---|---|---|---|---|
| Flagship (Cortex-X3/X4, Apple A16+) | 1.2–1.5× | 25–30 ms | 75–90 ms | 50–60 ms |
| Upper mid-range (Cortex-A78/A715) | 2–3× | 40–60 ms | 0.12–0.18 s | 80–120 ms |
| Budget (Cortex-A76, e.g. Helio G99) | 3–4× | 60–80 ms | 0.18–0.24 s | 120–160 ms |
| Low-end, A55 cores only | 6–8× (9–12× with margin) | 0.12–0.24 s | 0.36–0.72 s | 0.24–0.48 s |
| Old devices, A53 cores only | 10–15× (15–22× with margin) | 0.20–0.44 s | 0.6–1.3 s | 0.4–0.9 s |

Memory does not scale with CPU speed. A phone should therefore need about the same as the desktop:
roughly 20 MB on top of the base chain process, about 30 MB in total. The battery cost is under a second
of one core's time on every class.

In v0.5.1G, release-point mode also runs the GSHP1 check at startup. That costs about 0.35 s on the
desktop, would take about 2–4 s on a low-end phone, and holds the 8.3 MB proof in memory. 0.5.2 skips the
check while an active anchor gates the tip, so the table above is the whole cost of starting from the
receipt.

The older paths cost far more on the same scale:

- GSHP1 took 434 ms on a desktop, about 3–7 s on a low-end phone.
- Sequential validation from genesis means downloading and checking over four million headers.

After *E*, cost depends on how many blocks have passed since the point and on network speed. The receipt
check does not affect it. The live run in §9 validated 2 318 headers after *E*.

The table must be confirmed on real devices ([U3](#unresolved-questions)).

## Drawbacks
[drawbacks]: #drawbacks

- **A large new dependency.** The wallet takes on the RISC Zero verifier and its dependency tree, and
  depends on the security of one specific proof system.
- **What the receipt means hangs on the guest.** An error in the guest is an error in the statement, and
  a valid receipt cannot reveal it. Until the guest is public and reviewed, the receipt is only as good as
  whoever built image `8a6b7979…`.
- **Producing a receipt is expensive.** It needs GPU hours and is done by the release side. By design
  this happens once (§4), so the cost is not paid again with every release.
- **A fresh install's work grows as the receipt ages.** An existing profile only extends its own anchor.
  A new install, however, must download and validate every header from *E* to the tip. That is about
  525 600 headers a year (1 440 a day), roughly 0.2 GB a year, plus as many PoW and difficulty checks.
  This uses about 0.4 KB per header, which matches the ~1.7 GB for the 4.13 million headers from genesis.
  Several years after *E* this is still a small fraction of a full download from genesis. This grows linearly with the age of the receipt, unlike FlyClient, whose proof
  always reaches the current tip.
- **Receipt bytes are not deterministic.** Only the journal identifies a receipt.
- **Point transfer between devices.** Imported checkpoint-record points remain removed (C5). Devices can
  still pass a `.gspoint` file between them, because each file is checked on its own.

## Rationale and alternatives
[rationale-and-alternatives]: #rationale-and-alternatives

- **Sequential validation from genesis.** This is exact and adds nothing new to trust. It costs about
  1.7 GB of header download on Mainnet. It remains available (`Genesis`, `LocalGenesis`), and it is the
  path that trusts nothing shipped except the program.
- **GSHP1 / FlyClient sampling.** Smaller than downloading headers, but probabilistic. The prover
  supplies the work tree and can grind the seed, and the tail stays open. ZeroRisk proves the whole
  history with a smaller file.
- **Signed checkpoints.** These move trust to signers. ZeroRisk needs no signer.
- **A consensus-level work commitment** in the header MMR, as in ZIP 221. This would strengthen sampling,
  but it needs a hard fork.
- **Other proof systems.** Other zkVMs or a hand-written circuit could prove the same relation. RISC Zero
  was chosen for its Rust guest, which reuses Grin's own code (SipHash, header serialisation), and for its
  CPU verifier.

### Comparison with FlyClient

GSHP1 started from FlyClient, but neither path in GrinSight is FlyClient. The table lists the
differences. FlyClient refers to the construction of Bünz et al. (IEEE S&P 2020).

| Aspect | FlyClient | GSHP1 (GrinSight up to 0.5.1) | ZeroRisk (GrinSight 0.5.1G and later) |
|---|---|---|---|
| What is proved | A chain with the claimed work exists, and most of its work is valid, with overwhelming probability | Cumulative work below a fixed starting point *S*, bounded by sampling | Every header from the exact genesis to *E* passes the guest's header rules |
| Kind of proof | Probabilistic sampling, interactive or non-interactive (Fiat–Shamir) | Probabilistic sampling, non-interactive | Succinct STARK receipt (RISC Zero); no sampling |
| Commitment to history | An MMR root in every header, whose nodes carry difficulty; this needs a consensus change (cf. ZIP 221) | Grin's header MMR (`prev_root`, no work sums) plus a Merkle-sum work tree supplied by the prover, outside consensus | Grin's header MMR root, bound in the journal; no extra tree |
| Change to Grin consensus | Required | None | None |
| Where samples fall | Optimised distribution that is denser towards the tip | Uniform over work, m = 420; the tail before *S* is not covered (C3) | Not applicable |
| Source of randomness | Hash of the chain tip, so grinding costs PoW | Seed derived from the prover-chosen work root ρ, so grinding is cheap (C4) | Not applicable |
| Variable difficulty | Handled through the difficulty-weighted MMR | Checked locally in short runs around each sample, up to 63 headers before HF4 | Checked for every transition by the guest (to be confirmed by U1) |
| Proof size | O(log² n) headers and MMR paths | 8 285 016 bytes at 4 115 520 | 250 318 bytes at 4 134 220; does not grow with n |
| Verification cost | O(log² n) hash and PoW checks | About 434 ms on a desktop | About 20 ms on a desktop; constant |
| Who can produce a proof | Any full node, cheaply | Any full node, cheaply | The release side, with GPU hours; by design once (one fixed point), after which wallets make their own anchors |
| Competing chains | Compares provers and keeps the heavier chain | Does not rank chains | Does not rank chains; tip selection among peers, gated by the receipt (§4a) |
| End of the proved range | The current tip | The fixed point *S* | The fixed point *E*; later headers are validated locally and advance the anchor |
| Cost for a new client over time | Stays O(log² n) | Grows with the headers after *S* | Grows with the headers after *E*: about 525 600 a year (§Drawbacks) |
| Main assumptions | Honest majority of hash power; random oracle | Random oracle, plus the sampling model (G = 2<sup>64</sup>, ε = 2<sup>−64</sup>, c\* ≈ 0.81) | Soundness of the proof system; correctness of the guest; the pinned image ID |
| Failure probability | Negligible in the number of samples | Depends on the parameters, within the model | Only the soundness error of the proof system |
| What must be trusted from the release | Nothing | Choice of *S* and the origin record | The image ID compiled into the binary, which is trusted anyway |

## Prior art
[prior-art]: #prior-art

- FlyClient and NIPoPoW: sampled proofs of PoW.
- ZIP 221: FlyClient commitments at consensus level.
- zkVM-based light clients and bridges in other chains, which prove header-chain validation and publish
  a succinct receipt.
- Grin itself: `pruning.md` on validating fully pruned state, and the proposals for node-provided header
  proofs ([grin#3963]).

## Unresolved questions
[unresolved-questions]: #unresolved-questions

- **U1. Publish the production guest.** This blocks the RFC. Publish the source of the guest behind
  image `8a6b7979…`, its exact rule list for each hard-fork era, and a reproducible build that yields
  this image ID.
- **U2. Independent review.** Check the guest against grin-core consensus, especially the PoW and
  difficulty transitions at HF1–HF4 and the timestamp rules.
- **U3. Confirm the phone estimates of §11.** Measure CPU time and peak memory on an A55-only phone and an
  A53-only phone, with the same binary that measured the Android x86_64 emulator run.
- **U4. When, if ever, to make a second fixed point.** Receipts are not refreshed routinely (§4). This
  question needs:
  - a threshold for the catch-up cost of a fresh install (headers after *E*, download size, phone time)
    above which a new receipt is worth the GPU cost;
  - how such a receipt would be distributed and authenticated.

  Existing profiles already pick up a newer receipt by comparing work (§4).
- **U5. Overlap with the earlier point.** How to report a profile whose GSHP1-based history begins at
  4 115 520 while a receipt sits below or above it (`awaiting_overlap`).
- **U6. Who else can produce receipts.** Whether the guest and the prover should be published in a form
  that lets anyone reproduce a receipt for the same *E*. This would remove the release side as the only
  producer.

## Future possibilities
[future-possibilities]: #future-possibilities

- **The state at the archive header.** The receipt covers headers only. GrinSight checks the archived
  state against the roots and sizes in the header (check 4 of [pruning]). It rebuilds the output MMR,
  matches the unspent count to the bitmap, and fully validates every block after the archive. Kernel
  signatures, the kernel/UTXO balance and the range proofs of the archived UTXO set are assumed.
  - **Cost of checking them on every collection.** Checking them in full was measured at about 0.95 GB
    of extra download and 13 CPU-minutes on one thread.
  - **An anchor of state.** One option is to ship a sum of kernel excesses at the point and then check
    only what is newer. The growth from 4 115 520 to 4 123 440 was checked in 12.9 s on one thread and
    1.4 s on 16.
  - **Proving the state too.** An extended guest could prove the state as well, so that one receipt
    covers headers and the kernel sum. This is not implemented in 0.5.1G.
- **A later fixed point that continues from *E*,** as a smaller proving job, if the catch-up cost of U4
  ever becomes too large.
- **Node-provided receipts** next to [grin#3963], and a shared verifier crate for other light clients.

## Appendix A: GSHP1, the earlier sampled proof
[appendix-a-gshp1-the-earlier-sampled-proof]: #appendix-a-gshp1-the-earlier-sampled-proof

### What GSHP1 is

GSHP1 commits to the cumulative work below *S* with a Merkle-sum tree supplied by the prover. It opens
m = 420 points drawn from a seed derived from the work root. The proof is 8 285 016 bytes for the point
at 4 115 520.

### Where it is still used

0.5.1G still ships it (`Source/chain/headers/points/main.history`) for the `Release` and
`ReleaseAfterRetirement` kinds. The accompanying `main.origin.json` lists five public nodes, from
operators in four autonomous systems, that named the point at release time.

### Status of the review changes

- **C1** (prefix consistency of sampled headers): implemented.
- **C5** (no imported points; `retired-points-v1`): implemented.
- **C2** (reported bound with G = 2<sup>64</sup>, ε = 2<sup>−64</sup>): implemented as reporting only.
- **C3** (tail) and **C4** (seed hardening): superseded for Mainnet by the receipt and not pursued.

The adversarial model, Lemma 1, the T1–T3 forgery tests and the measurements are preserved in revision
`6c04c8d` of this PR. The forgery tests remain in
`assets/0000-grinsight-sampled-history-proof-forged-history.rs`.

## References
[references]: #references

- RISC Zero zkVM and succinct receipts, version 3.x.
- B. Bünz, L. Kiffer, L. Luu, M. Zamani. [FlyClient: Super-Light Clients for Cryptocurrencies][FlyClient].
  IEEE S&P 2020.
- A. Kiayias, A. Miller, D. Zindros. [Non-Interactive Proofs of Proof-of-Work][NIPoPoW].
- [ZIP 221: FlyClient — Consensus-Layer Changes][ZIP221].
- GrinSight source:
  - first release with the receipt: [v0.5.1G][wallet-051g] (commit `3f0c0405c270`, tree `0f675bb0e706`);
  - reference version: 0.5.2, branch `work/0.5.2`;
  - earlier GSHP1 releases: [v0.4.8][wallet-source-original] and [v0.4.9B][wallet-source].

[FlyClient]: https://eprint.iacr.org/2019/226
[NIPoPoW]: https://eprint.iacr.org/2017/963
[ZIP221]: https://zips.z.cash/zip-0221
[grin#3963]: https://github.com/mimblewimble/grin/pull/3963
[pruning]: https://github.com/mimblewimble/grin/blob/master/doc/pruning.md#validation-of-fully-pruned-state
[wallet-051g]: https://github.com/DanilaGrinRus/GrinSight/releases/tag/v0.5.1G
[wallet-source-original]: https://github.com/DanilaGrinRus/GrinSight/tree/820d7620c0b43289c6fe747c212f56883c48b962
[wallet-source]: https://github.com/DanilaGrinRus/GrinSight/tree/3542f79edf9478b1f1e529e4d88f619bf86d10cc
