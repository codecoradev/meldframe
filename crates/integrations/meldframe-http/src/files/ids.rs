//! The name the server picks for a file that is made with none.

const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// `f_` and 20 characters of `[a-z2-7]` from the system's randomness (100 bits), which `valid_file` accepts.
pub(super) fn new_id() -> String {
    let mut bytes = [0u8; 20];
    getrandom::fill(&mut bytes).expect("the system has randomness");
    let mut id = String::from("f_");
    id.extend(bytes.iter().map(|b| ALPHABET[usize::from(b & 31)] as char));
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_a_valid_file_name_of_the_documented_shape() {
        let a = new_id();
        assert!(crate::valid_file(&a), "{a}");
        assert_eq!(a.len(), 22);
        assert!(a.starts_with("f_"));
        assert!(a[2..].bytes().all(|b| ALPHABET.contains(&b)), "{a}");
        assert_ne!(a, new_id(), "two ids differ");
    }
}
