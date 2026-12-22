//! Opens what the Node version sealed: `NWENC1\n`, the nonce, a dot and the ciphertext, both in
//! base64url. A master key seals one data key per user, which seals the user's values and files.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use networthdb_core::BoxError;
use zeroize::Zeroizing;

const MAGIC: &[u8] = b"NWENC1\n";
const HEX_KEY_LEN: usize = 64;
/// The shortest part of a value that a browser sealed.
const MIN_SEALED_PART: usize = 16;

#[derive(Clone)]
pub struct OldKey(Aes256Gcm);

impl OldKey {
    /// Reads `FILESTORE_SECRET`: 32 bytes in hex or base64url.
    pub fn parse(value: &str) -> Result<Self, BoxError> {
        let value = value.trim();
        let key = if value.len() == HEX_KEY_LEN {
            hex(value)
        } else {
            base64url(value)
        };
        Self::new(&Zeroizing::new(
            key.ok_or("The key is not hex or base64url.")?,
        ))
    }

    /// Opens the data key of a user.
    pub fn data_key(&self, sealed: &[u8]) -> Result<Self, BoxError> {
        Self::new(&Zeroizing::new(self.open(sealed)?))
    }

    pub fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, BoxError> {
        let invalid = "A sealed value has an unknown format.";
        let packed = sealed.strip_prefix(MAGIC).ok_or(invalid)?;
        let (nonce, ciphertext) = str::from_utf8(packed)?.split_once('.').ok_or(invalid)?;
        let nonce: [u8; 12] = base64url(nonce)
            .and_then(|nonce| nonce.try_into().ok())
            .ok_or(invalid)?;
        let ciphertext = base64url(ciphertext).ok_or(invalid)?;
        self.0
            .decrypt(&Nonce::from(nonce), ciphertext.as_slice())
            .map_err(|_| "A sealed value does not open with SOURCE_SECRET.".into())
    }

    fn new(key: &[u8]) -> Result<Self, BoxError> {
        let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "A key is not 32 bytes long.")?;
        Ok(Self(cipher))
    }
}

pub fn is_sealed(value: &[u8]) -> bool {
    value.starts_with(MAGIC)
}

/// The browser sealed `value` with a key that no server has.
pub fn is_sealed_by_browser(value: &str) -> bool {
    value.trim().split_once('.').is_some_and(|(nonce, rest)| {
        [nonce, rest]
            .iter()
            .all(|part| part.len() >= MIN_SEALED_PART && base64url(part).is_some())
    })
}

fn base64url(value: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(value.trim_end_matches('=')).ok()
}

fn hex(value: &str) -> Option<Vec<u8>> {
    value
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Written by `sealPlaintext` of the Node version.
    const KEY: &str = "0707070707070707070707070707070707070707070707070707070707070707";
    const SEALED: &str = "NWENC1\nAwMDAwMDAwMDAwMD.SJ_HZnpdLq6it90iVQCVH_X2zn4shXM";

    #[test]
    fn opens_values_of_the_node_version() {
        for key in [KEY, "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc"] {
            let key = OldKey::parse(key).expect("valid key");
            let sealed = SEALED.as_bytes();
            assert!(is_sealed(sealed));
            assert_eq!(key.open(sealed).expect("opens"), b"made up");
        }
    }

    #[test]
    fn refuses_other_keys_and_formats() {
        let other = OldKey::parse(&"08".repeat(32)).expect("valid key");
        assert!(other.open(SEALED.as_bytes()).is_err());
        assert!(other.open(b"made up").is_err());
        assert!(other.open(b"NWENC1\nno-dot").is_err());
        assert!(OldKey::parse("c2hvcnQ").is_err());
        assert!(OldKey::parse(&"zz".repeat(32)).is_err());
    }

    #[test]
    fn recognises_what_the_browser_sealed() {
        assert!(is_sealed_by_browser(
            "AAAAAAAAAAAAAAAA.AAAAAAAAAAAAAAAAAAAAAAAA"
        ));
        for plain in [
            "1234567890123456",
            "12.34",
            "",
            "A person. With a dot in it",
        ] {
            assert!(!is_sealed_by_browser(plain), "{plain}");
        }
    }
}
