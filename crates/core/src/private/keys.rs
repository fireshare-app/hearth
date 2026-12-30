//! What PCs sign for each other, and the codes people compare. Each thing that is signed says
//! what it is and whose, so a signature for one can't be passed off as one for another.
use sha2::{Digest, Sha512};
use std::collections::BTreeSet;
use vodozemac::{Ed25519PublicKey, Ed25519Signature};

/// This key is the one this account's PC gets its messages by.
pub fn device(user: u64, curve: &str, ed: &str) -> String {
    format!("hearth-device|1|{user}|{curve}|{ed}")
}

/// Another PC is the same person's.
pub fn approval(user: u64, curve: &str, ed: &str) -> String {
    format!("hearth-approval|1|{user}|{curve}|{ed}")
}

/// A key to begin with, of the PC `ed`.
pub fn one_time(ed: &str, id: &str, key: &str) -> String {
    format!("hearth-key|1|{ed}|{id}|{key}")
}

pub fn signed(by: &str, text: &str, sig: &str) -> bool {
    match (Ed25519PublicKey::from_base64(by), Ed25519Signature::from_base64(sig)) {
        // The strict check: some keys and signatures that are no one's pass the plain one.
        (Ok(by), Ok(sig)) => by.verify(text.as_bytes(), &sig).is_ok(),
        _ => false,
    }
}

/// Thirty digits that stand for someone's PCs. It is made slowly, so trying out keys until one
/// has the digits of another is slow as well.
fn digits(what: &str, user: u64, pcs: &BTreeSet<String>) -> [String; 6] {
    let start = format!("{what}|1|{user}|{}", pcs.iter().cloned().collect::<Vec<_>>().join("|"));
    let mut hash = Sha512::digest(start.as_bytes());
    for _ in 0..5200 {
        hash = Sha512::new().chain_update(hash).chain_update(start.as_bytes()).finalize();
    }
    std::array::from_fn(|i| {
        let n = hash[i * 5..i * 5 + 5].iter().fold(0u64, |n, b| n << 8 | u64::from(*b));
        format!("{:05}", n % 100_000)
    })
}

/// The code two people compare. The same on both ends, whoever looks, when both see the same
/// keys, and so nobody is in between.
pub fn code(a: (u64, &BTreeSet<String>), b: (u64, &BTreeSet<String>)) -> Vec<String> {
    let mut both = [(a.0, digits("hearth-code", a.0, a.1)), (b.0, digits("hearth-code", b.0, b.1))];
    both.sort();
    both.into_iter().flat_map(|(_, d)| d).collect()
}

/// The code of two PCs of the same person, for when one is added.
pub fn own_code(user: u64, one: &str, other: &str) -> Vec<String> {
    digits("hearth-own", user, &[one.to_string(), other.to_string()].into()).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vodozemac::olm::Account;

    #[test]
    fn a_signature_is_for_one_thing() {
        let a = Account::new();
        let (ed, curve) = (a.ed25519_key().to_base64(), a.curve25519_key().to_base64());
        let sig = a.sign(device(3, &curve, &ed)).to_base64();
        assert!(signed(&ed, &device(3, &curve, &ed), &sig));
        for (text, sig) in [(device(4, &curve, &ed), sig.as_str()), (approval(3, &curve, &ed), &sig), (device(3, &curve, &ed), ""), (device(3, &curve, &ed), &sig[1..])] {
            assert!(!signed(&ed, &text, sig), "{text} {sig}");
        }
        assert!(!signed(&Account::new().ed25519_key().to_base64(), &device(3, &curve, &ed), &sig));
    }

    #[test]
    fn both_ends_see_the_same_code() {
        let set = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        let (sam, ana) = (set(&["b", "a"]), set(&["c"]));
        let code_ = code((2, &sam), (11, &ana));
        assert_eq!(code_, code((11, &ana), (2, &sam)));
        assert_eq!((code_.len(), code_.iter().all(|g| g.len() == 5 && g.bytes().all(|b| b.is_ascii_digit()))), (12, true));
        for other in [code((2, &set(&["a"])), (11, &ana)), code((2, &sam), (12, &ana)), code((2, &sam), (11, &set(&["c", "d"])))] {
            assert_ne!(code_, other);
        }
        assert_eq!(own_code(2, "a", "b"), own_code(2, "b", "a"));
        assert_ne!(own_code(2, "a", "b"), own_code(2, "a", "c"));
    }
}
