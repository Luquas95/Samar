//! Volitelné šifrování obsahu souborů před nahráním (ChaCha20-Poly1305, klíč z hesla přes
//! PBKDF2-HMAC-SHA256). Názvy souborů a jejich velikosti zůstávají vidět, obsah ne.
//!
//! Formát: `SAMARENC1` | sůl (16) | nonce (12) | šifrovaný text s tagem. Klíč se odvozuje jednou na
//! sůl: jedna synchronizace používá jednu sůl, takže se PBKDF2 nepočítá pro každý soubor.

use std::collections::HashMap;
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, Generate, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use sha2::Sha256;

const MAGIC: &[u8] = b"SAMARENC1";
const SALT: usize = 16;
const NONCE: usize = 12;
/// Počet kroků PBKDF2.
const ROUNDS: u32 = 200_000;

/// Je obsah zašifrovaný tímto formátem?
pub fn is_encrypted(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

fn no_random() -> String {
    "Systém nedal náhodná data pro šifrování.".to_owned()
}

/// Šifrování s heslem; odvozené klíče se pamatují podle soli.
pub struct Cipher {
    passphrase: String,
    run_salt: [u8; SALT],
    keys: Mutex<HashMap<[u8; SALT], [u8; 32]>>,
}

impl std::fmt::Debug for Cipher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Cipher(***)")
    }
}

impl Cipher {
    pub fn new(passphrase: &str) -> Result<Self, String> {
        if passphrase.chars().count() < 8 {
            return Err("Heslo k šifrování musí mít aspoň 8 znaků.".to_owned());
        }
        let run_salt = <[u8; SALT]>::try_generate().map_err(|_| no_random())?;
        Ok(Self {
            passphrase: passphrase.to_owned(),
            run_salt,
            keys: Mutex::new(HashMap::new()),
        })
    }

    fn key(&self, salt: [u8; SALT]) -> Result<Key, String> {
        let mut keys = self
            .keys
            .lock()
            .map_err(|_| "Zámek klíčů je poškozený.".to_owned())?;
        let bytes = keys.entry(salt).or_insert_with(|| {
            let mut key = [0u8; 32];
            pbkdf2::pbkdf2_hmac::<Sha256>(self.passphrase.as_bytes(), &salt, ROUNDS, &mut key);
            key
        });
        Ok(Key::from(*bytes))
    }

    /// Zašifruje `plain`; `aad` (cesta souboru) se připojí k ověření, takže šifrový text nejde
    /// přesunout k jinému souboru.
    pub fn encrypt(&self, aad: &[u8], plain: &[u8]) -> Result<Vec<u8>, String> {
        let cipher = ChaCha20Poly1305::new(&self.key(self.run_salt)?);
        let nonce = Nonce::try_generate().map_err(|_| no_random())?;
        let sealed = cipher
            .encrypt(&nonce, Payload { msg: plain, aad })
            .map_err(|_| "Šifrování selhalo.".to_owned())?;
        let mut out = Vec::with_capacity(MAGIC.len() + SALT + NONCE + sealed.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.run_salt);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    pub fn decrypt(&self, aad: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
        let rest = data
            .strip_prefix(MAGIC)
            .ok_or_else(|| "Soubor není zašifrovaný ve formátu Samaru.".to_owned())?;
        if rest.len() < SALT + NONCE + 16 {
            return Err("Zašifrovaný soubor je zkrácený.".to_owned());
        }
        let (salt, rest) = rest.split_at(SALT);
        let (nonce, sealed) = rest.split_at(NONCE);
        let salt: [u8; SALT] = salt
            .try_into()
            .map_err(|_| "Zašifrovaný soubor je zkrácený.".to_owned())?;
        let nonce =
            Nonce::try_from(nonce).map_err(|_| "Zašifrovaný soubor je zkrácený.".to_owned())?;
        ChaCha20Poly1305::new(&self.key(salt)?)
            .decrypt(&nonce, Payload { msg: sealed, aad })
            .map_err(|_| "Dešifrování selhalo (špatné heslo, nebo poškozený soubor).".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Soubor zašifrovaný se `chacha20poly1305` 0.10 (sůl 7×16, nonce 9×12) musí jít přečíst i po
    /// aktualizaci knihovny: formát se nesmí změnit.
    #[test]
    fn decrypts_files_from_earlier_versions() {
        use base64::Engine;
        let old = base64::engine::general_purpose::STANDARD
            .decode("U0FNQVJFTkMxBwcHBwcHBwcHBwcHBwcHBwkJCQkJCQkJCQkJCevZ9lyhVseGmL43g8qK86zmKX49pKTdoJIxpq7FR+kx")
            .expect("platné base64");
        let cipher = Cipher::new("dlouhe-heslo").expect("platné");
        let plain = cipher.decrypt(b"a.md", &old).expect("dešifrováno");
        assert_eq!(plain, "Tajná poznámka".as_bytes());
    }

    #[test]
    fn round_trips_and_hides_the_content() {
        let cipher = Cipher::new("dlouhe-heslo").expect("platné");
        let sealed = cipher
            .encrypt(b"a.md", "Tajná poznámka".as_bytes())
            .expect("zašifrováno");
        assert!(is_encrypted(&sealed));
        assert!(!String::from_utf8_lossy(&sealed).contains("Tajná"));
        assert_eq!(
            cipher.decrypt(b"a.md", &sealed).expect("dešifrováno"),
            "Tajná poznámka".as_bytes()
        );
        // Každé zašifrování má jiný nonce.
        assert_ne!(
            sealed,
            cipher
                .encrypt(b"a.md", "Tajná poznámka".as_bytes())
                .expect("zašifrováno")
        );
    }

    #[test]
    fn another_run_with_the_same_password_can_decrypt() {
        let first = Cipher::new("dlouhe-heslo").expect("platné");
        let sealed = first.encrypt(b"a.md", b"data").expect("zašifrováno");
        let second = Cipher::new("dlouhe-heslo").expect("platné");
        assert_eq!(
            second.decrypt(b"a.md", &sealed).expect("dešifrováno"),
            b"data"
        );
    }

    #[test]
    fn ciphertext_cannot_be_moved_to_another_file() {
        let cipher = Cipher::new("dlouhe-heslo").expect("platné");
        let sealed = cipher.encrypt(b"a.md", b"obsah").expect("zašifrováno");
        assert!(cipher.decrypt(b"b.md", &sealed).is_err());
        assert_eq!(
            cipher.decrypt(b"a.md", &sealed).expect("dešifrováno"),
            b"obsah"
        );
    }

    #[test]
    fn wrong_passwords_and_tampering_are_detected() {
        let cipher = Cipher::new("dlouhe-heslo").expect("platné");
        let mut sealed = cipher.encrypt(b"a.md", b"data").expect("zašifrováno");
        assert!(
            Cipher::new("jine-heslo!!")
                .expect("platné")
                .decrypt(b"a.md", &sealed)
                .is_err()
        );
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(cipher.decrypt(b"a.md", &sealed).is_err());
        assert!(cipher.decrypt(b"a.md", b"nic").is_err());
        assert!(cipher.decrypt(b"a.md", b"SAMARENC1kratke").is_err());
        assert!(!is_encrypted(b"obycejny text"));
        assert!(Cipher::new("krátké").is_err());
    }
}
