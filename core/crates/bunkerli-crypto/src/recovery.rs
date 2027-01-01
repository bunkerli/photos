//! The recovery phrase: 12 words of the BIP39 English list for 128 random bits and a 4-bit
//! checksum (24 words for 256 bits before 2026-12-22; those phrases still work). It is random, so
//! it is not stretched: HKDF-SHA256 over its 16 (or 32) bytes of entropy gives
//! a recovery key, which wraps the account's keys as the password's KEK does, and a recovery login
//! key, which the server checks as it checks a login key.

use bip39::{Language, Mnemonic};

use crate::crypto::{Key, hkdf_sha256};
use crate::seals::labels;

pub const WORDS: usize = 12;
/// How many words phrases had at first.
pub const OLD_WORDS: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhraseError {
    WordCount(usize),
    /// The 1-based position of the first word that is not on the list, and the word.
    UnknownWord(usize, String),
    Checksum,
}

impl std::fmt::Display for PhraseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PhraseError::WordCount(n) => write!(f, "a recovery phrase has {WORDS} words, not {n}"),
            PhraseError::UnknownWord(at, word) => write!(f, "word {at} ({word}) is not a recovery phrase word"),
            PhraseError::Checksum => write!(f, "the words are not a recovery phrase (one is wrong or out of place)"),
        }
    }
}

impl From<PhraseError> for crate::Error {
    fn from(e: PhraseError) -> Self {
        crate::Error::Format(e.to_string())
    }
}

pub struct RecoveryKeys {
    pub login_key: Key,
    pub key: Key,
}

pub struct RecoveryPhrase {
    entropy: Vec<u8>,
}

impl RecoveryPhrase {
    pub fn generate() -> RecoveryPhrase {
        let mut entropy = vec![0u8; 16];
        crate::rng::fill(&mut entropy);
        RecoveryPhrase { entropy }
    }

    /// Reads the words as people write them down: any case, separated by spaces, new lines or
    /// commas, numbered ("1." or "1)") or not.
    pub fn parse(text: &str) -> Result<RecoveryPhrase, PhraseError> {
        let words: Vec<String> = text
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|w| !w.is_empty() && !w.trim_end_matches(['.', ')']).chars().all(|c| c.is_ascii_digit()))
            .map(str::to_lowercase)
            .collect();
        if words.len() != WORDS && words.len() != OLD_WORDS {
            return Err(PhraseError::WordCount(words.len()));
        }
        let mnemonic = Mnemonic::parse_in_normalized(Language::English, &words.join(" ")).map_err(|e| match e {
            bip39::Error::UnknownWord(i) => PhraseError::UnknownWord(i + 1, words[i].clone()),
            bip39::Error::BadWordCount(n) => PhraseError::WordCount(n),
            _ => PhraseError::Checksum,
        })?;
        let (bytes, len) = mnemonic.to_entropy_array();
        Ok(RecoveryPhrase { entropy: bytes[..len].to_vec() })
    }

    pub fn words(&self) -> Vec<String> {
        Mnemonic::from_entropy(&self.entropy).expect("16 and 32 bytes are valid entropy lengths").words().map(String::from).collect()
    }

    pub fn keys(&self) -> RecoveryKeys {
        RecoveryKeys {
            login_key: hkdf_sha256(&self.entropy, labels::RECOVERY_LOGIN_KEY),
            key: hkdf_sha256(&self.entropy, labels::RECOVERY_KEY),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHRASE: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    const OLD_PHRASE: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon \
                          abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art";

    #[test]
    fn a_phrase_reads_back_as_written_and_its_keys_are_fixed() {
        let made = RecoveryPhrase::generate();
        let words = made.words();
        assert_eq!(words.len(), WORDS);
        let numbered: String = words.iter().enumerate().map(|(i, w)| format!("{}. {}\n", i + 1, w.to_uppercase())).collect();
        let read = RecoveryPhrase::parse(&numbered).unwrap();
        assert_eq!(read.keys().key, made.keys().key);

        let zero = RecoveryPhrase::parse(PHRASE).unwrap();
        assert_eq!(zero.entropy, [0u8; 16]);
        let keys = zero.keys();
        assert_ne!(keys.key, keys.login_key);
        assert_eq!(hex::encode(keys.login_key), "d5af6eb6f76c1b8e8764e3bd33fe6ea0da5a0225351956fe7893cdd48e13dde2");
        assert_eq!(hex::encode(keys.key), "6214a4d840ac4dcb0095c2b723f252fe3434564da89e9c6e2e8ce5c761e1d539");
    }

    #[test]
    fn a_24_word_phrase_made_before_still_gives_its_keys() {
        let zero = RecoveryPhrase::parse(OLD_PHRASE).unwrap();
        assert_eq!(zero.entropy, [0u8; 32]);
        assert_eq!(zero.words().len(), OLD_WORDS);
        let keys = zero.keys();
        assert_ne!(keys.key, keys.login_key);
        assert_eq!(hex::encode(keys.login_key), "cfc60d15316a606312046dc5c531734c78bb8f8cd918ed71a080e351fe9ba484");
        assert_eq!(hex::encode(keys.key), "e779f34054b3356f2e99e9ebc5b4f6c806bea5d89798aa84c6d678cee08f9cfc");
    }

    #[test]
    fn a_wrong_word_a_bad_checksum_or_a_short_phrase_is_refused() {
        assert_eq!(RecoveryPhrase::parse(&PHRASE.replace("about", "zoo")).err(), Some(PhraseError::Checksum));
        assert_eq!(RecoveryPhrase::parse(&PHRASE.replacen("abandon", "abandn", 3)).err(), Some(PhraseError::UnknownWord(1, "abandn".into())));
        assert_eq!(RecoveryPhrase::parse("abandon abandon about").err(), Some(PhraseError::WordCount(3)));
        assert_eq!(RecoveryPhrase::parse(&OLD_PHRASE.replace("art", "zoo")).err(), Some(PhraseError::Checksum));
        let eighteen = ["abandon"; 18].join(" ");
        assert_eq!(RecoveryPhrase::parse(&eighteen).err(), Some(PhraseError::WordCount(18)));
    }
}
