//! User names for a new PC profile, made the ways people name their Windows
//! account: what setup left there, a first name, a full name, initials, the
//! start of an e-mail address or a nickname.
//!
//! The first names are the US Social Security Administration's most common
//! ones of the 1970s and 1980s, and the surnames the US Census Bureau's of
//! 1990. Each comes with its count in thousands, so a name is as common here
//! as it is there. How common each way of naming an account is, is a guess.

use crate::pick::{one_of, weighted};
use rand::Rng;
use std::sync::OnceLock;

/// The longest user name the login packet carries.
pub const USER_NAME_BYTES: usize = 15;

/// Names with the number of people who have them.
type Names = Vec<(&'static str, u32)>;

fn names(table: &'static str) -> Names {
    table
        .lines()
        .map(|line| {
            line.split_once(' ')
                .and_then(|(name, count)| Some((name, count.parse().ok()?)))
                .expect("a built-in name table has a name and a count on each line")
        })
        .collect()
}

fn men() -> &'static Names {
    static MEN: OnceLock<Names> = OnceLock::new();
    MEN.get_or_init(|| names(include_str!("user_names/men.txt")))
}

fn women() -> &'static Names {
    static WOMEN: OnceLock<Names> = OnceLock::new();
    WOMEN.get_or_init(|| names(include_str!("user_names/women.txt")))
}

fn surnames() -> &'static Names {
    static SURNAMES: OnceLock<Names> = OnceLock::new();
    SURNAMES.get_or_init(|| names(include_str!("user_names/surnames.txt")))
}

#[derive(Clone, Copy)]
enum Style {
    Setup,
    First,
    FirstAndSurname,
    InitialAndSurname,
    FirstAndNumber,
    FirstAndInitial,
    EmailStart,
    Nickname,
}

const STYLES: &[(Style, u32)] = &[
    (Style::Setup, 13),
    (Style::First, 34),
    (Style::FirstAndSurname, 13),
    (Style::InitialAndSurname, 9),
    (Style::FirstAndNumber, 6),
    (Style::FirstAndInitial, 5),
    (Style::EmailStart, 12),
    (Style::Nickname, 8),
];

/// Names that Windows, a PC maker or nobody in particular chose.
const SETUP: &[(&str, u32)] = &[
    ("Owner", 30),
    ("User", 22),
    ("Admin", 12),
    ("Administrator", 12),
    ("user", 6),
    ("admin", 5),
    ("HP_Owner", 2),
    ("Compaq_Owner", 1),
    ("Home", 4),
    ("PC", 3),
    ("Main", 2),
    ("Gamer", 2),
    ("Gaming", 2),
    ("Family", 1),
    ("Me", 2),
];

/// What people called by these names mostly go by.
const SHORT: &[(&str, &[&str])] = &[
    ("Alexander", &["Alex"]),
    ("Andrew", &["Andy", "Drew"]),
    ("Anthony", &["Tony"]),
    ("Benjamin", &["Ben"]),
    ("Bradley", &["Brad"]),
    ("Charles", &["Charlie", "Chuck"]),
    ("Christopher", &["Chris"]),
    ("Daniel", &["Dan", "Danny"]),
    ("David", &["Dave"]),
    ("Donald", &["Don"]),
    ("Douglas", &["Doug"]),
    ("Edward", &["Ed", "Eddie"]),
    ("Gregory", &["Greg"]),
    ("Jacob", &["Jake"]),
    ("James", &["Jim", "Jimmy"]),
    ("Jeffrey", &["Jeff"]),
    ("Jonathan", &["Jon"]),
    ("Joseph", &["Joe", "Joey"]),
    ("Joshua", &["Josh"]),
    ("Kenneth", &["Ken", "Kenny"]),
    ("Lawrence", &["Larry"]),
    ("Matthew", &["Matt"]),
    ("Michael", &["Mike"]),
    ("Nathaniel", &["Nate"]),
    ("Nicholas", &["Nick"]),
    ("Patrick", &["Pat"]),
    ("Phillip", &["Phil"]),
    ("Raymond", &["Ray"]),
    ("Richard", &["Rick", "Rich"]),
    ("Robert", &["Rob", "Bob"]),
    ("Ronald", &["Ron"]),
    ("Samuel", &["Sam"]),
    ("Stephen", &["Steve"]),
    ("Steven", &["Steve"]),
    ("Thomas", &["Tom"]),
    ("Timothy", &["Tim"]),
    ("William", &["Bill", "Will"]),
    ("Zachary", &["Zach"]),
    ("Amanda", &["Mandy"]),
    ("Angela", &["Angie"]),
    ("Christina", &["Chris", "Tina"]),
    ("Christine", &["Chris"]),
    ("Deborah", &["Deb", "Debbie"]),
    ("Elizabeth", &["Liz", "Beth"]),
    ("Jennifer", &["Jen", "Jenny"]),
    ("Jessica", &["Jess"]),
    ("Katherine", &["Kate", "Katie"]),
    ("Kimberly", &["Kim"]),
    ("Melissa", &["Missy", "Mel"]),
    ("Pamela", &["Pam"]),
    ("Patricia", &["Pat", "Patty"]),
    ("Rebecca", &["Becky"]),
    ("Samantha", &["Sam"]),
    ("Stephanie", &["Steph"]),
    ("Susan", &["Sue"]),
    ("Victoria", &["Vicky"]),
];

const NICKNAME_STARTS: &[&str] = &[
    "Dark", "Iron", "Red", "Black", "Silver", "Storm", "Night", "Fire", "Ice", "Shadow", "Wild",
    "Big", "Mad", "Old", "Grey", "Blue", "Lone", "Stone", "Thunder", "Ghost", "Blood", "Steel",
    "Lucky", "Crazy", "Frost", "Moon", "Sky", "Swamp", "Mountain", "Rusty",
];

const NICKNAME_ENDS: &[&str] = &[
    "wolf", "hawk", "bear", "fox", "dog", "cat", "dragon", "knight", "blade", "hammer", "axe",
    "rider", "man", "dude", "beard", "raven", "tiger", "snake", "hunter", "smith", "walker",
    "wizard", "monk", "rat", "toad", "moose", "duck", "viper", "rogue", "eye",
];

/// A new user name of 1 to [`USER_NAME_BYTES`] printable ASCII characters.
pub fn generate(rng: &mut impl Rng) -> String {
    loop {
        let name = attempt(rng);
        // A long full name is the only one that doesn't fit.
        if name.len() <= USER_NAME_BYTES {
            return name;
        }
    }
}

fn attempt(rng: &mut impl Rng) -> String {
    match *weighted(STYLES, rng) {
        Style::Setup => (*weighted(SETUP, rng)).into(),
        Style::First => {
            let first = first_name(rng);
            lowercase_in(first, 1, 4, rng)
        }
        Style::FirstAndSurname => {
            let (first, surname) = (first_name(rng), surname(rng));
            let joint = *weighted(&[(" ", 14), ("", 4), (".", 2)], rng);
            let name = format!("{first}{joint}{surname}");
            // Only names with a space are mostly written in full.
            let lower = if joint == " " { 1 } else { 7 };
            lowercase_in(&name, lower, 10, rng)
        }
        Style::InitialAndSurname => {
            let name = format!("{}{}", initial(first_name(rng)), surname(rng));
            lowercase_in(&name, 4, 5, rng)
        }
        Style::FirstAndNumber => {
            let first = lowercase_in(first_name(rng), 2, 3, rng);
            // A year of birth, or any small number.
            let number = if rng.gen_ratio(1, 2) {
                rng.gen_range(66..=95)
            } else {
                rng.gen_range(1..=99)
            };
            let zero = if number < 10 && rng.gen_ratio(1, 3) {
                "0"
            } else {
                ""
            };
            format!("{first}{zero}{number}")
        }
        Style::FirstAndInitial => {
            let name = format!("{}{}", first_name(rng), initial(surname(rng)));
            lowercase_in(&name, 1, 2, rng)
        }
        Style::EmailStart => {
            // Windows names the account after the first five letters.
            let (first, surname) = (first_name(rng), surname(rng));
            let address = match rng.gen_range(0..10) {
                0..=4 => format!("{first}{surname}"),
                5..=8 => format!("{}{surname}", initial(first)),
                _ => format!("{surname}{first}"),
            };
            address.chars().take(5).collect::<String>().to_lowercase()
        }
        Style::Nickname => {
            let (start, end) = (one_of(NICKNAME_STARTS, rng), one_of(NICKNAME_ENDS, rng));
            let name = lowercase_in(&format!("{start}{end}"), 2, 5, rng);
            if rng.gen_ratio(1, 4) {
                format!("{name}{}", rng.gen_range(1..=99))
            } else {
                name
            }
        }
    }
}

/// A first name, often in the short form its owner goes by.
fn first_name(rng: &mut impl Rng) -> &'static str {
    let table = if rng.gen_ratio(4, 5) { men() } else { women() };
    let name = *weighted(table, rng);
    match SHORT.iter().find(|(long, _)| *long == name) {
        Some((_, short)) if rng.gen_ratio(3, 5) => one_of(short, rng),
        _ => name,
    }
}

fn surname(rng: &mut impl Rng) -> &'static str {
    weighted(surnames(), rng)
}

fn initial(name: &str) -> &str {
    name.get(..1).unwrap_or(name)
}

/// The name in lowercase in `some` of `all` cases, otherwise as it is.
fn lowercase_in(name: &str, some: u32, all: u32, rng: &mut impl Rng) -> String {
    if rng.gen_ratio(some, all) {
        name.to_lowercase()
    } else {
        name.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};
    use std::collections::{HashMap, HashSet};

    #[test]
    fn the_tables_hold_plain_names_once() {
        for (table, least) in [(men(), 150), (women(), 150), (surnames(), 300)] {
            assert!(table.len() >= least);
            assert!(table.iter().all(|(name, count)| {
                name.starts_with(|first: char| first.is_ascii_uppercase())
                    && name.bytes().all(|byte| byte.is_ascii_alphabetic())
                    && *count > 0
            }));
            let unique: HashSet<_> = table.iter().map(|(name, _)| name).collect();
            assert_eq!(unique.len(), table.len());
        }
        for (long, short) in SHORT {
            assert!([men(), women()]
                .iter()
                .any(|table| table.iter().any(|(name, _)| name == long)));
            assert!(!short.is_empty());
        }
    }

    #[test]
    fn names_fit_the_packet_and_seldom_repeat() {
        const NAMES: usize = 20_000;
        let mut rng = StdRng::seed_from_u64(1);
        let mut seen: HashMap<String, usize> = HashMap::new();
        for _ in 0..NAMES {
            let name = generate(&mut rng);
            assert!((1..=USER_NAME_BYTES).contains(&name.len()), "{name}");
            assert!(name.bytes().all(|byte| (b' '..=b'~').contains(&byte)));
            assert_eq!(name.trim(), name);
            *seen.entry(name).or_default() += 1;
        }
        assert!(seen.len() > NAMES / 3, "{} different names", seen.len());
        let most = seen.values().max().unwrap();
        assert!(*most < NAMES / 20, "one name came {most} times");
        let lowercase = seen
            .iter()
            .filter(|(name, _)| !name.bytes().any(|byte| byte.is_ascii_uppercase()))
            .map(|(_, times)| times)
            .sum::<usize>();
        assert!((NAMES / 5..NAMES * 4 / 5).contains(&lowercase));
    }
}
