//! The agile encryption of Office files (MS-OFFCRYPTO, section 2.3.4.10).

use std::io::{Cursor, Read};

use aes::{Aes128, Aes256};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use cbc::Decryptor;
use cbc::cipher::block_padding::NoPadding;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use cfb::CompoundFile;
use regex::Regex;
use sha2::{Digest, Sha512};

use crate::error::FileError;

const VERIFIER_INPUT: [u8; 8] = [0xfe, 0xa7, 0xd2, 0x76, 0x3b, 0x4b, 0x9e, 0x79];
const VERIFIER_VALUE: [u8; 8] = [0xd7, 0xaa, 0x0f, 0x6d, 0x30, 0x61, 0x34, 0x4e];
const KEY: [u8; 8] = [0x14, 0x6e, 0x0b, 0xe7, 0xab, 0xac, 0xd0, 0xd6];
/// Office writes 100,000. The file sets the number, so an open limit would let it keep us busy.
const MAX_SPINS: u32 = 1_000_000;
const SEGMENT: usize = 4096;
const BLOCK: usize = 16;

/// Workbooks from before 2007 come in the same container.
pub fn is_encrypted(content: &[u8]) -> bool {
    CompoundFile::open(Cursor::new(content)).is_ok_and(|file| file.exists("/EncryptionInfo"))
}

pub fn decrypt(content: &[u8], password: &str) -> Result<Vec<u8>, FileError> {
    let info = stream(content, "EncryptionInfo")?;
    let package = stream(content, "EncryptedPackage")?;
    // A version and flags come before the description.
    let info = String::from_utf8_lossy(info.get(8..).ok_or(FileError::Broken)?).into_owned();
    let data = tag(&info, "keyData")?;
    let encrypted_key = tag(&info, "encryptedKey")?;
    let key_size = number(encrypted_key, "keyBits")? as usize / 8;
    let salt = bytes(encrypted_key, "saltValue")?;
    let hash_size = number(encrypted_key, "hashSize")? as usize;
    let spun = spin(password, &salt, number(encrypted_key, "spinCount")?)?;
    let open = |block: [u8; 8], value: &str| {
        let key = hash(&[&spun, &block]);
        let key = key.get(..key_size).ok_or(FileError::Broken)?;
        decrypt_blocks(key, &salt, bytes(encrypted_key, value)?)
    };

    let input = open(VERIFIER_INPUT, "encryptedVerifierHashInput")?;
    let value = open(VERIFIER_VALUE, "encryptedVerifierHashValue")?;
    let expected = hash(&[&input]);
    if expected.get(..hash_size) != value.get(..hash_size) {
        return Err(FileError::Password);
    }
    let mut secret = open(KEY, "encryptedKeyValue")?;
    secret.truncate(key_size);

    let salt = bytes(data, "saltValue")?;
    let (size, package) = package.split_first_chunk().ok_or(FileError::Broken)?;
    let mut content = Vec::with_capacity(package.len());
    for (index, segment) in (0_u32..).zip(package.chunks(SEGMENT)) {
        let vector = hash(&[&salt, &index.to_le_bytes()]);
        content.extend(decrypt_blocks(&secret, &vector, segment.to_vec())?);
    }
    content.truncate(usize::try_from(u64::from_le_bytes(*size)).unwrap_or(usize::MAX));
    Ok(content)
}

fn stream(content: &[u8], name: &str) -> Result<Vec<u8>, FileError> {
    let mut data = Vec::new();
    CompoundFile::open(Cursor::new(content))
        .and_then(|mut file| file.open_stream(name)?.read_to_end(&mut data))
        .map_err(|_| FileError::Broken)?;
    Ok(data)
}

/// The slow part, which makes guessing passwords expensive.
fn spin(password: &str, salt: &[u8], spins: u32) -> Result<[u8; 64], FileError> {
    if spins > MAX_SPINS {
        return Err(FileError::Broken);
    }
    let password: Vec<u8> = password.encode_utf16().flat_map(u16::to_le_bytes).collect();
    Ok((0..spins).fold(hash(&[salt, &password]), |spun, index| {
        hash(&[&index.to_le_bytes(), &spun])
    }))
}

fn hash(parts: &[&[u8]]) -> [u8; 64] {
    let mut hash = Sha512::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into()
}

fn decrypt_blocks(key: &[u8], vector: &[u8], mut data: Vec<u8>) -> Result<Vec<u8>, FileError> {
    let vector = vector.get(..BLOCK).ok_or(FileError::Broken)?;
    let opened = match key.len() {
        16 => Decryptor::<Aes128>::new_from_slices(key, vector)
            .map(|cipher| cipher.decrypt_padded::<NoPadding>(&mut data).is_ok()),
        _ => Decryptor::<Aes256>::new_from_slices(key, vector)
            .map(|cipher| cipher.decrypt_padded::<NoPadding>(&mut data).is_ok()),
    };
    matches!(opened, Ok(true))
        .then_some(data)
        .ok_or(FileError::Broken)
}

fn tag<'a>(xml: &'a str, name: &str) -> Result<&'a str, FileError> {
    let pattern =
        Regex::new(&format!(r"<(?:\w+:)?{name}\b[^>]*>")).map_err(|_| FileError::Broken)?;
    let tag = pattern.find(xml).ok_or(FileError::Broken)?;
    Ok(tag.as_str())
}

fn attribute<'a>(tag: &'a str, name: &str) -> Result<&'a str, FileError> {
    let (_, value) = tag
        .split_once(&format!(" {name}=\""))
        .ok_or(FileError::Broken)?;
    let (value, _) = value.split_once('"').ok_or(FileError::Broken)?;
    Ok(value)
}

fn number(tag: &str, name: &str) -> Result<u32, FileError> {
    attribute(tag, name)?.parse().map_err(|_| FileError::Broken)
}

fn bytes(tag: &str, name: &str) -> Result<Vec<u8>, FileError> {
    BASE64_STANDARD
        .decode(attribute(tag, name)?)
        .map_err(|_| FileError::Broken)
}
