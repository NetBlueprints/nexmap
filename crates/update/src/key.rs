//! The signature that says a new version is ours: ed25519, over the exact bytes.

use std::fmt;

use base64::{Engine as _, prelude::BASE64_STANDARD as BASE64};
use ring::{
    rand::{SecureRandom as _, SystemRandom},
    signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey},
};

use crate::Error;

const SEED: usize = 32;
const PUBLIC: usize = 32;
const SIGNATURE: usize = 64;

/// A key a new version may be signed with.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PublicKey([u8; PUBLIC]);

impl PublicKey {
    /// Reads a key from base64. `None` if it is something else.
    pub fn read(text: &str) -> Option<Self> {
        BASE64.decode(text.trim()).ok()?.try_into().ok().map(Self)
    }

    /// The keys compiled into this build.
    pub fn ours() -> Vec<Self> {
        crate::PUBLIC_KEYS.iter().filter_map(|key| Self::read(key)).collect()
    }

    fn signed(&self, bytes: &[u8], signature: &[u8]) -> bool {
        UnparsedPublicKey::new(&ED25519, self.0).verify(bytes, signature).is_ok()
    }
}

impl fmt::Display for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&BASE64.encode(self.0))
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({self})")
    }
}

/// Fails unless one of the keys signed exactly these bytes.
pub(crate) fn verify(keys: &[PublicKey], bytes: &[u8], signature: &[u8]) -> Result<(), Error> {
    let signature = std::str::from_utf8(signature).ok().and_then(|text| BASE64.decode(text.trim()).ok());
    match signature {
        Some(signature)
            if signature.len() == SIGNATURE && keys.iter().any(|key| key.signed(bytes, &signature)) =>
        {
            Ok(())
        }
        _ => Err(Error::NotSigned),
    }
}

/// The private half, held by whoever makes releases. The app never has one.
pub struct SigningKey {
    seed: [u8; SEED],
    pair: Ed25519KeyPair,
}

impl SigningKey {
    /// Makes a key from the system's own randomness.
    pub fn new() -> Option<Self> {
        let mut seed = [0; SEED];
        SystemRandom::new().fill(&mut seed).ok()?;
        Self::from_seed(seed)
    }

    fn from_seed(seed: [u8; SEED]) -> Option<Self> {
        Ed25519KeyPair::from_seed_unchecked(&seed).ok().map(|pair| Self { seed, pair })
    }

    /// Reads a key as [`Self::secret`] wrote it.
    pub fn read(text: &str) -> Option<Self> {
        Self::from_seed(BASE64.decode(text.trim()).ok()?.try_into().ok()?)
    }

    /// The key as text. Whoever has this can sign releases.
    pub fn secret(&self) -> String {
        BASE64.encode(self.seed)
    }

    pub fn public(&self) -> Option<PublicKey> {
        self.pair.public_key().as_ref().try_into().ok().map(PublicKey)
    }

    /// The signature as it is written to a file.
    pub fn sign(&self, bytes: &[u8]) -> String {
        format!("{}\n", BASE64.encode(self.pair.sign(bytes)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_signed_bytes_and_a_known_key_pass() {
        let (key, other) = (SigningKey::new().unwrap(), SigningKey::new().unwrap());
        let (ours, theirs) = (key.public().unwrap(), other.public().unwrap());
        let signature = key.sign(b"version 1");
        assert!(verify(&[ours], b"version 1", signature.as_bytes()).is_ok());
        // While keys are being changed, either will do.
        assert!(verify(&[theirs, ours], b"version 1", signature.as_bytes()).is_ok());
        for (keys, bytes, signature) in [
            (vec![theirs], &b"version 1"[..], signature.as_bytes().to_vec()),
            (vec![ours], b"version 2", signature.as_bytes().to_vec()),
            (vec![], b"version 1", signature.as_bytes().to_vec()),
            (vec![ours], b"version 1", vec![]),
            (vec![ours], b"version 1", vec![0xff; 64]),
            (vec![ours], b"version 1", b"AAAA".to_vec()),
        ] {
            assert!(matches!(verify(&keys, bytes, &signature), Err(Error::NotSigned)));
        }
    }

    #[test]
    fn a_key_is_read_back_as_written() {
        let key = SigningKey::new().unwrap();
        let again = SigningKey::read(&format!("{}\n", key.secret())).unwrap();
        assert_eq!(key.public(), again.public());
        assert_eq!(PublicKey::read(&key.public().unwrap().to_string()), key.public());
        assert!(SigningKey::read("").is_none() && PublicKey::read("hello").is_none());
    }

    #[test]
    fn the_agreed_test_vector_verifies() {
        // RFC 8032, section 7.1, test 2.
        let hex = |text: &str| -> Vec<u8> {
            (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
        };
        let public = PublicKey(
            hex("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c").try_into().unwrap(),
        );
        let signature = hex(
            "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
        );
        assert!(verify(&[public], &[0x72], BASE64.encode(signature).as_bytes()).is_ok());
    }

    #[test]
    fn every_compiled_in_key_can_be_read() {
        assert_eq!(PublicKey::ours().len(), crate::PUBLIC_KEYS.len());
    }
}
