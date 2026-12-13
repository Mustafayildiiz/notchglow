// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Windows CNG (`bcrypt.dll`) sarmalayıcıları (S-09, ADR 0018): SHA-256, ECDSA P-256 imza
//! doğrulama ve üretme, parola ile anahtar saklama (PBKDF2 + AES-256-GCM).
//!
//! İmzalar CNG'nin ham biçimindedir: `r || s`, 64 bayt (IEEE P1363); DER değildir. Açık
//! anahtar `X || Y` (64 bayt), gizli anahtar `X || Y || d` (96 bayt).

use windows::Win32::Foundation::NTSTATUS;
use windows::Win32::Security::Cryptography::{
    BCRYPT_AES_GCM_ALG_HANDLE, BCRYPT_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO,
    BCRYPT_ECCPRIVATE_BLOB, BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE,
    BCRYPT_ECDSA_PRIVATE_P256_MAGIC, BCRYPT_ECDSA_PUBLIC_P256_MAGIC, BCRYPT_FLAGS,
    BCRYPT_HMAC_SHA256_ALG_HANDLE, BCRYPT_KEY_HANDLE, BCRYPT_SHA256_ALG_HANDLE,
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptDecrypt, BCryptDeriveKeyPBKDF2, BCryptDestroyKey,
    BCryptEncrypt, BCryptExportKey, BCryptFinalizeKeyPair, BCryptGenRandom, BCryptGenerateKeyPair,
    BCryptGenerateSymmetricKey, BCryptHash, BCryptImportKeyPair, BCryptSignHash,
    BCryptVerifySignature,
};
use windows::core::PCWSTR;

pub const PUBLIC_LEN: usize = 64;
pub const PRIVATE_LEN: usize = 96;
pub const SIGNATURE_LEN: usize = 64;

/// CNG çağrısı başarısız. Kişisel veri içermez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CryptoError(pub &'static str);

fn ok(status: NTSTATUS, what: &'static str) -> Result<(), CryptoError> {
    if status.is_ok() {
        Ok(())
    } else {
        Err(CryptoError(what))
    }
}

pub fn sha256(data: &[u8]) -> Result<[u8; 32], CryptoError> {
    let mut out = [0u8; 32];
    // SAFETY: Hazır algoritma tutamacı; giriş ve 32 baytlık çıkış dilimleri çağrı boyunca
    // geçerli.
    let s = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    ok(s, "sha256")?;
    Ok(out)
}

/// CNG anahtar tutamacı; bırakılınca yok edilir.
struct Key(BCRYPT_KEY_HANDLE);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: Tutamaç CNG'den alındı ve yalnızca burada, bir kez yok edilir.
        let _ = unsafe { BCryptDestroyKey(self.0) };
    }
}

fn import(
    algorithm: BCRYPT_ALG_HANDLE,
    kind: PCWSTR,
    magic: u32,
    body: &[u8],
) -> Result<Key, CryptoError> {
    // BCRYPT_ECCKEY_BLOB başlığı: sihirli sayı ve koordinat uzunluğu, ardından anahtar.
    let mut blob = Vec::with_capacity(8 + body.len());
    blob.extend(magic.to_le_bytes());
    blob.extend(32u32.to_le_bytes());
    blob.extend_from_slice(body);
    let mut key = BCRYPT_KEY_HANDLE::default();
    // SAFETY: Algoritma tutamacı hazır; `blob` belgelenen düzende; çıkış tutamacı yerel.
    let s = unsafe { BCryptImportKeyPair(algorithm, None, kind, &mut key, &blob, 0) };
    ok(s, "import_key")?;
    Ok(Key(key))
}

/// İmza geçerliyse `true`. Bozuk anahtar ya da imza da `false` döner.
pub fn verify_p256(
    public: &[u8; PUBLIC_LEN],
    digest: &[u8; 32],
    signature: &[u8; SIGNATURE_LEN],
) -> bool {
    let Ok(key) = import(
        BCRYPT_ECDSA_P256_ALG_HANDLE,
        BCRYPT_ECCPUBLIC_BLOB,
        BCRYPT_ECDSA_PUBLIC_P256_MAGIC,
        public,
    ) else {
        return false;
    };
    // SAFETY: Geçerli açık anahtar; ECDSA'da dolgu bilgisi yok.
    let s = unsafe { BCryptVerifySignature(key.0, None, digest, signature, BCRYPT_FLAGS(0)) };
    s.is_ok()
}

/// Yeni anahtar çifti: `(açık, gizli)`. Yalnızca imzalama aracı kullanır.
pub fn generate_p256() -> Result<([u8; PUBLIC_LEN], [u8; PRIVATE_LEN]), CryptoError> {
    let mut handle = BCRYPT_KEY_HANDLE::default();
    // SAFETY: Hazır algoritma tutamacı; çıkış tutamacı yerel.
    let s = unsafe { BCryptGenerateKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, &mut handle, 256, 0) };
    ok(s, "generate_key")?;
    let key = Key(handle);
    // SAFETY: Az önce üretilen anahtar.
    ok(unsafe { BCryptFinalizeKeyPair(key.0, 0) }, "finalize_key")?;
    let mut blob = [0u8; 8 + PRIVATE_LEN];
    let mut len = 0u32;
    // SAFETY: Geçerli anahtar; tampon P-256 gizli anahtar blobunun tam boyunda.
    let s = unsafe {
        BCryptExportKey(
            key.0,
            None,
            BCRYPT_ECCPRIVATE_BLOB,
            Some(&mut blob),
            &mut len,
            0,
        )
    };
    ok(s, "export_key")?;
    if len as usize != blob.len() {
        return Err(CryptoError("export_size"));
    }
    let mut private = [0u8; PRIVATE_LEN];
    private.copy_from_slice(&blob[8..]);
    let mut public = [0u8; PUBLIC_LEN];
    public.copy_from_slice(&private[..PUBLIC_LEN]);
    Ok((public, private))
}

pub fn sign_p256(
    private: &[u8; PRIVATE_LEN],
    digest: &[u8; 32],
) -> Result<[u8; SIGNATURE_LEN], CryptoError> {
    let key = import(
        BCRYPT_ECDSA_P256_ALG_HANDLE,
        BCRYPT_ECCPRIVATE_BLOB,
        BCRYPT_ECDSA_PRIVATE_P256_MAGIC,
        private,
    )?;
    let mut out = [0u8; SIGNATURE_LEN];
    let mut len = 0u32;
    // SAFETY: Geçerli gizli anahtar; 64 baytlık çıkış P-256 imzasının tam boyu.
    let s = unsafe {
        BCryptSignHash(
            key.0,
            None,
            digest,
            Some(&mut out),
            &mut len,
            BCRYPT_FLAGS(0),
        )
    };
    ok(s, "sign")?;
    if len as usize != SIGNATURE_LEN {
        return Err(CryptoError("sign_size"));
    }
    Ok(out)
}

const SEAL_MAGIC: &[u8; 8] = b"NGKEY\x00\x00\x01";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
/// PBKDF2-HMAC-SHA256 tur sayısı (OWASP 2023 önerisi).
const ROUNDS: u64 = 600_000;

fn random(out: &mut [u8]) -> Result<(), CryptoError> {
    // SAFETY: Sistem rastgele üreteci; çıkış dilimi geçerli.
    let s = unsafe { BCryptGenRandom(None, out, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    ok(s, "random")
}

fn password_key(password: &[u8], salt: &[u8]) -> Result<Key, CryptoError> {
    let mut derived = [0u8; 32];
    // SAFETY: HMAC-SHA256 hazır tutamacı; dilimler çağrı boyunca geçerli.
    let s = unsafe {
        BCryptDeriveKeyPBKDF2(
            BCRYPT_HMAC_SHA256_ALG_HANDLE,
            Some(password),
            Some(salt),
            ROUNDS,
            &mut derived,
            0,
        )
    };
    ok(s, "derive_key")?;
    let mut handle = BCRYPT_KEY_HANDLE::default();
    // SAFETY: Hazır AES-GCM tutamacı; anahtar nesnesi belleğini CNG ayırır.
    let s = unsafe {
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut handle, None, &derived, 0)
    };
    derived.fill(0);
    ok(s, "symmetric_key")?;
    Ok(Key(handle))
}

fn gcm_info(nonce: &mut [u8], tag: &mut [u8]) -> BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
    BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
        cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
        dwInfoVersion: 1,
        pbNonce: nonce.as_mut_ptr(),
        cbNonce: nonce.len() as u32,
        pbTag: tag.as_mut_ptr(),
        cbTag: tag.len() as u32,
        ..Default::default()
    }
}

/// Veriyi parolayla şifreler: `başlık || tuz || nonce || etiket || şifreli veri`.
pub fn seal(password: &[u8], plain: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    let mut tag = [0u8; TAG_LEN];
    random(&mut salt)?;
    random(&mut nonce)?;
    let key = password_key(password, &salt)?;
    let mut sent = nonce;
    let info = gcm_info(&mut sent, &mut tag);
    let mut out = vec![0u8; plain.len()];
    let mut len = 0u32;
    // SAFETY: `info` yerel `sent` ve `tag` tamponlarını gösterir; ikisi de çağrı boyunca
    // yaşar. GCM'de çıkış girişle aynı boydadır.
    let s = unsafe {
        BCryptEncrypt(
            key.0,
            Some(plain),
            Some(std::ptr::from_ref(&info).cast()),
            None,
            Some(&mut out),
            &mut len,
            BCRYPT_FLAGS(0),
        )
    };
    ok(s, "encrypt")?;
    let mut sealed = SEAL_MAGIC.to_vec();
    sealed.extend(salt);
    sealed.extend(nonce);
    sealed.extend(tag);
    sealed.extend(out);
    Ok(sealed)
}

/// [`seal`] çıktısını açar. Yanlış parola ya da bozulmuş veri hata döner.
pub fn open(password: &[u8], sealed: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let head = SEAL_MAGIC.len() + SALT_LEN + NONCE_LEN + TAG_LEN;
    if sealed.len() <= head || !sealed.starts_with(SEAL_MAGIC) {
        return Err(CryptoError("sealed_format"));
    }
    let rest = &sealed[SEAL_MAGIC.len()..];
    let (salt, rest) = rest.split_at(SALT_LEN);
    let (nonce, rest) = rest.split_at(NONCE_LEN);
    let (tag, body) = rest.split_at(TAG_LEN);
    let key = password_key(password, salt)?;
    let mut nonce = nonce.to_vec();
    let mut tag = tag.to_vec();
    let info = gcm_info(&mut nonce, &mut tag);
    let mut out = vec![0u8; body.len()];
    let mut len = 0u32;
    // SAFETY: `info` yerel `nonce` ve `tag` tamponlarını gösterir; çağrı boyunca yaşarlar.
    let s = unsafe {
        BCryptDecrypt(
            key.0,
            Some(body),
            Some(std::ptr::from_ref(&info).cast()),
            None,
            Some(&mut out),
            &mut len,
            BCRYPT_FLAGS(0),
        )
    };
    ok(s, "wrong_password_or_damaged")?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn sha256_known_answer() {
        // FIPS 180-2 örneği "abc".
        assert_eq!(
            sha256(b"abc").unwrap().to_vec(),
            hex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }

    /// RFC 6979 A.2.5 (P-256, SHA-256, "sample"): başka bir uygulamanın ürettiği imza CNG
    /// ile doğrulanır; anahtar ve imza biçimi böylece dışarıya karşı sınanır.
    #[test]
    fn verifies_the_rfc_6979_vector() {
        let public: [u8; 64] = hex(concat!(
            "60FED4BA255A9D31C961EB74C6356D68C049B8923B61FA6CE669622E60F29FB6",
            "7903FE1008B8BC99A41AE9E95628BC64F2F1B20C2D7E9F5177A3C294D4462299"
        ))
        .try_into()
        .unwrap();
        let sig: [u8; 64] = hex(concat!(
            "EFD48B2AACB6A8FD1140DD9CD45E81D69D2C877B56AAF991C34D0EA84EAF3716",
            "F7CB1C942D657C41D436C7A1B6E29F65F3E900DBB9AFF4064DC4AB2F843ACDA8"
        ))
        .try_into()
        .unwrap();
        assert!(verify_p256(&public, &sha256(b"sample").unwrap(), &sig));
    }

    #[test]
    fn sign_and_verify() {
        let (public, private) = generate_p256().unwrap();
        let digest = sha256(b"notchglow").unwrap();
        let sig = sign_p256(&private, &digest).unwrap();
        assert!(verify_p256(&public, &digest, &sig));
        let mut bad = sig;
        bad[0] ^= 1;
        assert!(!verify_p256(&public, &digest, &bad));
        assert!(!verify_p256(&public, &sha256(b"notchgloW").unwrap(), &sig));
        let (other, _) = generate_p256().unwrap();
        assert!(!verify_p256(&other, &digest, &sig));
        assert!(!verify_p256(&[0; 64], &digest, &sig));
    }

    #[test]
    fn seal_roundtrip_rejects_wrong_password() {
        let sealed = seal(b"deneme-parolasi", b"gizli veri").unwrap();
        assert_eq!(open(b"deneme-parolasi", &sealed).unwrap(), b"gizli veri");
        assert!(open(b"baska", &sealed).is_err());
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(open(b"deneme-parolasi", &bad).is_err());
        assert!(open(b"deneme-parolasi", b"kisa").is_err());
    }
}
