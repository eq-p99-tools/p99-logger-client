//! Random choices from the built-in tables, which are never empty.

use rand::{seq::SliceRandom, Rng};

pub fn one_of<'a, T>(from: &'a [T], rng: &mut impl Rng) -> &'a T {
    from.choose(rng).expect("a built-in table has entries")
}

/// Choose an entry as often as the number beside it says.
pub fn weighted<'a, T>(from: &'a [(T, u32)], rng: &mut impl Rng) -> &'a T {
    let (value, _) = from
        .choose_weighted(rng, |(_, weight)| *weight)
        .expect("a built-in table has entries that can be chosen");
    value
}
