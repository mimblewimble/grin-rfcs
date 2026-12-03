//! A GSHP1 whose sampled headers do not commit to the history it presents.
//!
//! Each sampled header carries `prev_root`, its own commitment to every
//! header before it. A proof may present a header MMR (the one the starting
//! point commits to) whose first k leaves are not what the sampled header at
//! height k commits to. FlyClient rejects that: the root stored in a sampled
//! block must be the root of the prefix of the head's MMR. These tests
//! build such proofs on the automated-testing network and require
//! `proof::check` to refuse them (RFC grinsight-sampled-history-proof, R2/C1).
//!
//! * `forged_prev_root_of_a_sampled_header_is_refused` (T1): one header has a
//!   wrong `prev_root`; it is sampled.
//! * `spliced_history_is_refused` (T2): the presented MMR is branch B with a
//!   window taken from branch A; headers of B above the window commit to B's
//!   window, not to the presented one. The prover re-mines the header before
//!   the point so that it commits to the presented list (so only samples can
//!   expose the splice) and changes the window until no sample falls where
//!   the runs would expose it (grinding the work root, R1). The plain splice,
//!   with B's own header before the point, must be refused as well.
//! * `forged_prev_root_of_the_header_before_the_point_is_refused` (T3): the
//!   header before the point has a wrong `prev_root`; the prover tries until
//!   no sample falls on it, so only the check of that header can refuse it.
//! * `an_honest_history_passes` is the control: the same builder, no forgery.
//!
//! Run with `cargo test --features testkit --test forged_history`.
#![cfg(feature = "testkit")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]
use fly_chain_headers::peaks::Peaks;
use fly_chain_headers::proof::{self, Answer, Proof, Refused, Why, POINTS};
use fly_chain_headers::sample::{self, Leaf};
use fly_chain_headers::{hash_bytes, Net};
use grin_core::consensus::{self, HeaderDifficultyInfo};
use grin_core::core::hash::{Hash, Hashed, ZERO_HASH};
use grin_core::core::pmmr::{self, ReadablePMMR, VecBackend, PMMR};
use grin_core::core::BlockHeader;
use grin_core::global;
use grin_core::pow::{self, Difficulty};

/// The root of the header MMR over `list`.
fn root_over(list: &[BlockHeader]) -> Hash {
    let mut peaks = Peaks::empty();
    for h in list {
        peaks.append(h).unwrap();
    }
    peaks.root()
}

/// Mine the header after `chain`, with the given `prev_root`, by the
/// difficulty rule over all of `chain`. `salt` gives a different header for
/// the same parent.
fn mine_next(chain: &[BlockHeader], prev_root: Hash, salt: u64) -> BlockHeader {
    Net::Automated.enter();
    let prev = chain.last().unwrap();
    let mut h = BlockHeader::default();
    h.height = prev.height + 1;
    h.version = consensus::header_version(h.height);
    h.prev_hash = prev.hash();
    h.prev_root = prev_root;
    h.timestamp = prev.timestamp + chrono::Duration::seconds(60);
    h.output_mmr_size = pmmr::insertion_to_pmmr_index(prev.output_mmr_count() + 1);
    h.kernel_mmr_size = pmmr::insertion_to_pmmr_index(prev.kernel_mmr_count() + 1);
    let iter = chain.iter().enumerate().rev().map(|(i, header)| {
        let before = i.checked_sub(1).map_or(0, |at| chain[at].total_difficulty().to_num());
        HeaderDifficultyInfo::new(
            None,
            header.timestamp.timestamp() as u64,
            Difficulty::from_num(header.total_difficulty().to_num() - before),
            header.pow.secondary_scaling,
            header.pow.is_secondary(),
        )
    });
    let next = consensus::next_difficulty(h.height, iter);
    h.pow.secondary_scaling = next.secondary_scaling;
    h.pow.total_difficulty = prev.total_difficulty() + next.difficulty;
    h.pow.nonce = salt.wrapping_mul(1_000_003);
    pow::pow_size(&mut h, next.difficulty, global::proofsize(), global::min_edge_bits()).unwrap();
    h
}

/// Grow `chain` by `count` honest headers.
fn grow(chain: &mut Vec<BlockHeader>, count: usize, salt: u64) {
    for i in 0..count {
        let next = mine_next(chain, root_over(chain), salt.wrapping_add(i as u64));
        chain.push(next);
    }
}

fn genesis() -> Vec<BlockHeader> {
    Net::Automated.enter();
    vec![grin_core::genesis::genesis_dev().header]
}

/// A GSHP1 for `point` over the header MMR of `list` (heights 0 .. point),
/// built the way the reference builder builds it, but without requiring
/// that `list` is one chain - which is the prover's choice, not the
/// verifier's. Also returns the sampled heights.
fn proof_over(list: &[BlockHeader], point: &BlockHeader, points: u32) -> (Proof, Vec<u64>) {
    Net::Automated.enter();
    assert_eq!(point.height as usize, list.len());
    let mut backend = VecBackend::<BlockHeader>::new_hash_only();
    let mut mmr = PMMR::new(&mut backend);
    for h in list {
        mmr.push(h).unwrap();
    }
    assert_eq!(mmr.root().unwrap(), point.prev_root, "the point commits to the presented list");
    let leaves: Vec<Leaf> = (1..list.len()).map(|i| sample::leaf_of(&list[i - 1], &list[i]).unwrap()).collect();
    let tree = sample::Tree::build(&leaves).unwrap();
    let root = tree.root().unwrap();
    let seed = sample::seed(Net::Automated.tag(), &hash_bytes(point), 0, &root, points);
    let mut answers = Vec::new();
    let mut heights = Vec::new();
    for number in 0..points {
        let at = sample::draw(&seed, number, root.top.sum).unwrap();
        let index = tree.leaf_at(at).unwrap();
        let height = leaves[index].height;
        let run = list[proof::run_from(height) as usize..=height as usize].to_vec();
        let place = mmr.merkle_proof(pmmr::insertion_to_pmmr_index(height)).unwrap();
        answers.push(Answer { index: index as u64, path: tree.path(index).unwrap(), run, place });
        heights.push(height);
    }
    let last = list.last().unwrap().clone();
    let last_place = mmr.merkle_proof(pmmr::insertion_to_pmmr_index(last.height)).unwrap();
    (Proof { point: point.clone(), last, last_place, root, answers }, heights)
}

/// Whether header `h` of `list` commits to the list before it.
fn commits(list: &[BlockHeader], h: usize) -> bool {
    list[h].prev_root == root_over(&list[..h])
}

#[test]
fn an_honest_history_passes() {
    let mut chain = genesis();
    grow(&mut chain, 40, 0);
    let point = mine_next(&chain, root_over(&chain), 7);
    let (made, _) = proof_over(&chain, &point, POINTS);
    let passed = proof::check(&made, Net::Automated, POINTS);
    assert!(passed.is_ok(), "the control must pass: {passed:?}");
    // the same proof as the crate's own builder makes
    let all: Vec<BlockHeader> = chain.iter().cloned().chain([point.clone()]).collect();
    let built = proof::build(&|h| all.get(h as usize).cloned(), point.height, Net::Automated, POINTS).unwrap();
    assert_eq!(proof::write(&built, Net::Automated), proof::write(&made, Net::Automated));
}

#[test]
fn forged_prev_root_of_a_sampled_header_is_refused() {
    const BAD: u64 = 25;
    let mut chain = genesis();
    grow(&mut chain, (BAD - 1) as usize, 0);
    // the header at BAD commits to nothing that exists; it is properly mined
    let bad = mine_next(&chain, ZERO_HASH, 1);
    chain.push(bad);
    // the headers after it commit to the list as it is, the bad header included
    grow(&mut chain, 15, 2);
    assert!(!commits(&chain, BAD as usize));
    assert!((1..chain.len()).filter(|&h| h != BAD as usize).all(|h| commits(&chain, h)));
    let point = mine_next(&chain, root_over(&chain), 3);
    let (made, heights) = proof_over(&chain, &point, POINTS);
    let hits: Vec<usize> = (0..heights.len()).filter(|&n| heights[n] == BAD).collect();
    assert!(!hits.is_empty(), "the bad header must be sampled for this test to mean anything");
    // the crate's own offline builder makes the same proof: nothing in it looks at prev_root either
    let all: Vec<BlockHeader> = chain.iter().cloned().chain([point.clone()]).collect();
    let built = proof::build(&|h| all.get(h as usize).cloned(), point.height, Net::Automated, POINTS).unwrap();
    assert_eq!(proof::write(&built, Net::Automated), proof::write(&made, Net::Automated));
    let outcome = proof::check(&made, Net::Automated, POINTS);
    assert!(
        matches!(outcome, Err(Refused::Sample(_, Why::Root))),
        "T1: a proof whose sampled header at height {BAD} has a forged prev_root was accepted ({} of {POINTS} samples fell on it, first at number {}): {outcome:?}",
        hits.len(),
        hits[0],
    );
}

#[test]
fn spliced_history_is_refused() {
    const LEN: usize = 1500; // headers 0 .. LEN-1 of branch B; the point is at LEN
    const FROM: usize = 700; // the window: heights FROM .. FROM+WIDTH-1 come from branch A
    const WIDTH: usize = 5;
    let mut b = genesis();
    grow(&mut b, LEN - 1, 0);
    let after = FROM + WIDTH; // first height of B above the window
    let mut tries = 0u32;
    let (made, heights, list) = loop {
        tries += 1;
        assert!(tries <= 200, "no window found whose samples avoid the seams");
        // branch A: B up to FROM-1, then WIDTH headers of its own
        let mut a = b[..FROM].to_vec();
        grow(&mut a, WIDTH, 10_000 * u64::from(tries));
        // the presented list: B with A's window, and a header before the
        // point re-mined to commit to that list
        let mut list: Vec<BlockHeader> = b[..FROM].iter().chain(&a[FROM..]).chain(&b[after..LEN - 1]).cloned().collect();
        let top = mine_next(&list, root_over(&list), 20_000 + u64::from(tries));
        list.push(top);
        assert_eq!(list.len(), LEN);
        assert!(commits(&list, LEN - 1));
        let point = mine_next(&list, root_over(&list), u64::from(tries));
        let (made, heights) = proof_over(&list, &point, POINTS);
        // a run that reaches across the upper seam would show that the list is not one chain
        let reaches_seam = heights.iter().any(|&h| (after as u64..after as u64 + 3).contains(&h));
        if !reaches_seam {
            break (made, heights, list);
        }
    };
    let top = LEN as u64 - 1;
    let above: Vec<usize> = (0..heights.len()).filter(|&n| heights[n] >= after as u64 + 3 && heights[n] < top).collect();
    assert!(!above.is_empty(), "some sample must fall on B above the window");
    // those headers commit to B's own window, not to the presented one
    assert!(heights.iter().filter(|&&h| h >= after as u64 && h < top).all(|&h| !commits(&list, h as usize)));
    let outcome = proof::check(&made, Net::Automated, POINTS);
    assert!(
        matches!(outcome, Err(Refused::Sample(_, Why::Root))),
        "T2: a spliced history was accepted after {tries} tries of the window; {} of {POINTS} samples fell on headers of B above the window that commit to another history (first at number {}, height {}): {outcome:?}",
        above.len(),
        above[0],
        heights[above[0]],
    );
    // the plain splice keeps B's own header before the point
    let mut plain = list.clone();
    plain[LEN - 1] = b[LEN - 1].clone();
    assert!(!commits(&plain, LEN - 1));
    let point = mine_next(&plain, root_over(&plain), 1);
    let (made, _) = proof_over(&plain, &point, POINTS);
    let outcome = proof::check(&made, Net::Automated, POINTS);
    assert!(outcome.is_err(), "T2: the plain splice was accepted: {outcome:?}");
}

#[test]
fn forged_prev_root_of_the_header_before_the_point_is_refused() {
    const LEN: usize = 600; // headers 0 .. LEN-2 are honest; LEN-1 is the forged one before the point
    let mut honest = genesis();
    grow(&mut honest, LEN - 2, 0);
    let mut tries = 0u32;
    loop {
        tries += 1;
        assert!(tries <= 100, "no try left the header before the point unsampled");
        let mut chain = honest.clone();
        let last = mine_next(&chain, ZERO_HASH, u64::from(tries));
        chain.push(last);
        assert!(!commits(&chain, LEN - 1));
        let point = mine_next(&chain, root_over(&chain), 1_000 + u64::from(tries));
        let (made, heights) = proof_over(&chain, &point, POINTS);
        // the prover tries until no sample falls on the forged header, so only the check of the last header can see it
        if heights.contains(&(point.height - 1)) {
            continue;
        }
        let outcome = proof::check(&made, Net::Automated, POINTS);
        assert!(
            matches!(outcome, Err(Refused::LastRoot)),
            "T3: the header before the point has a forged prev_root, no sample fell on it (try {tries}), and the proof was not refused for it: {outcome:?}",
        );
        break;
    }
}
