//! AES-256-GCM under one server key (`SECRET_KEY`), behind the core's `SecretBox` port.
//!
//! A sealed value is a version byte, a 12-byte nonce, and the ciphertext with its tag. The context
//! of the record is authenticated with it, so a value copied to another record does not open.
//!
//! This crate must not depend on HTTP or database crates.

use std::fmt;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use networthdb_core::{DomainError, DomainResult, SecretBox};
use zeroize::Zeroizing;

const VERSION: u8 = 1;
const NONCE_LEN: usize = 12;
const HEADER_LEN: usize = 1 + NONCE_LEN;

/// Never says what the value was.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("a secret key is 32 bytes in standard base64")]
pub struct KeyError;

#[derive(Clone)]
pub struct AesSecretBox {
    cipher: Aes256Gcm,
}

impl AesSecretBox {
    /// Reads a key as `openssl rand -base64 32` prints it.
    pub fn parse(key: &str) -> Result<Self, KeyError> {
        let key = Zeroizing::new(STANDARD.decode(key.trim()).map_err(|_| KeyError)?);
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| KeyError)?;
        Ok(Self { cipher })
    }
}

impl fmt::Debug for AesSecretBox {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AesSecretBox([redacted])")
    }
}

impl SecretBox for AesSecretBox {
    fn seal(&self, plaintext: &[u8], context: &str) -> DomainResult<Vec<u8>> {
        let mut nonce = [0_u8; NONCE_LEN];
        getrandom::fill(&mut nonce)
            .map_err(|error| DomainError::internal("security.seal.random.failed", error))?;
        let payload = Payload {
            msg: plaintext,
            aad: context.as_bytes(),
        };
        let ciphertext = self
            .cipher
            .encrypt(&Nonce::from(nonce), payload)
            .map_err(|_| DomainError::internal("security.seal.failed", "encryption failed"))?;
        let mut sealed = Vec::with_capacity(HEADER_LEN + ciphertext.len());
        sealed.push(VERSION);
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(&ciphertext);
        Ok(sealed)
    }

    fn open(&self, sealed: &[u8], context: &str) -> DomainResult<Vec<u8>> {
        let refused = |reason: &'static str| DomainError::internal("security.open.failed", reason);
        let (header, ciphertext) = sealed
            .split_first_chunk::<HEADER_LEN>()
            .ok_or_else(|| refused("the value is too short"))?;
        let [version, nonce @ ..] = *header;
        if version != VERSION {
            return Err(refused("the version is unknown"));
        }
        let payload = Payload {
            msg: ciphertext,
            aad: context.as_bytes(),
        };
        self.cipher
            .decrypt(&Nonce::from(nonce), payload)
            .map_err(|_| refused("SECRET_KEY changed, or the value was altered or moved"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret_box(byte: u8) -> AesSecretBox {
        AesSecretBox::parse(&STANDARD.encode([byte; 32])).expect("key")
    }

    #[test]
    fn opens_what_it_sealed() {
        let sealed = secret_box(1).seal(b"1234567890", "a").expect("sealed");
        assert!(!sealed.windows(4).any(|window| window == b"1234"));
        assert_ne!(
            sealed,
            secret_box(1).seal(b"1234567890", "a").expect("sealed")
        );
        assert_eq!(
            secret_box(1).open(&sealed, "a").expect("opened"),
            b"1234567890"
        );
    }

    #[test]
    fn refuses_other_keys_records_and_values() {
        let sealed = secret_box(1).seal(b"secret", "a").expect("sealed");
        assert!(secret_box(2).open(&sealed, "a").is_err());
        assert!(secret_box(1).open(&sealed, "b").is_err());
        assert!(secret_box(1).open(&sealed[..5], "a").is_err());
        let mut altered = sealed.clone();
        altered[0] = 2;
        assert!(secret_box(1).open(&altered, "a").is_err());
        altered = sealed;
        *altered.last_mut().expect("not empty") ^= 1;
        assert!(secret_box(1).open(&altered, "a").is_err());
    }

    #[test]
    fn refuses_bad_keys() {
        for key in ["", "not base64!", "c2hvcnQ="] {
            assert_eq!(AesSecretBox::parse(key).expect_err(key), KeyError);
        }
    }
}
