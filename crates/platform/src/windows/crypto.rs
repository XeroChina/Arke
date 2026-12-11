//! Thin wrapper over Windows CNG (BCrypt) for the portable credential store. Only the three
//! operations the store needs: CSPRNG bytes, AES-256-CBC encrypt and AES-256-CBC decrypt.
//! Nothing else uses CNG; keep this file self-contained so a future port to another OS has only
//! one place to replace.

use windows::Win32::Security::Cryptography::{
    BCRYPT_AES_ALGORITHM, BCRYPT_BLOCK_PADDING, BCRYPT_KEY_HANDLE,
    BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptCloseAlgorithmProvider,
    BCryptDecrypt, BCryptDestroyKey, BCryptEncrypt, BCryptGenRandom, BCryptGenerateSymmetricKey,
    BCryptOpenAlgorithmProvider,
};

/// Fill `buf` with cryptographically random bytes from the system-preferred RNG.
/// Returns `None` only on an unexpected failure (no RNG provider — extremely unlikely).
pub(crate) fn random_bytes(buf: &mut [u8]) -> Option<()> {
    // SAFETY: `buf` is a valid writable slice of the reported length; no handles outlive the call.
    unsafe {
        BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
            .is_ok()
            .then_some(())
    }
}

/// AES-256-CBC with PKCS#7 block padding. `key` must be 32 bytes, `iv` must be 16 bytes.
/// Returns the ciphertext (same length as `plain` plus padding).
pub(crate) fn aes_256_cbc_encrypt(key: &[u8], iv: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    // SAFETY: all handles are closed and destroyed on every path; buffers outlive the calls and
    // are valid for their reported lengths.
    unsafe {
        let mut alg = Default::default();
        if !BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_AES_ALGORITHM,
            None,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
        .is_ok()
        {
            return None;
        }

        let mut handle = BCRYPT_KEY_HANDLE::default();
        if BCryptGenerateSymmetricKey(alg, &mut handle, None, key, 0).is_err() {
            let _ = BCryptCloseAlgorithmProvider(alg, 0);
            return None;
        }

        // Query the output length first (BCryptEncrypt with null pbOutput).
        let mut len = 0u32;
        let mut iv_copy = iv.to_vec();
        let ok = BCryptEncrypt(
            handle,
            Some(plain),
            None,
            Some(&mut iv_copy),
            None,
            &mut len,
            BCRYPT_BLOCK_PADDING,
        )
        .is_ok();
        if !ok {
            let _ = BCryptDestroyKey(handle);
            let _ = BCryptCloseAlgorithmProvider(alg, 0);
            return None;
        }

        let mut out = vec![0u8; len as usize];
        let mut iv_copy = iv.to_vec();
        let ok = BCryptEncrypt(
            handle,
            Some(plain),
            None,
            Some(&mut iv_copy),
            Some(&mut out),
            &mut len,
            BCRYPT_BLOCK_PADDING,
        )
        .is_ok();

        let _ = BCryptDestroyKey(handle);
        let _ = BCryptCloseAlgorithmProvider(alg, 0);

        ok.then(|| {
            out.truncate(len as usize);
            out
        })
    }
}

/// Reverse of [`aes_256_cbc_encrypt`]; verifies padding and returns the plaintext.
pub(crate) fn aes_256_cbc_decrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    // SAFETY: handles are cleaned up on every path; buffers outlive the call.
    unsafe {
        let mut alg = Default::default();
        if !BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_AES_ALGORITHM,
            None,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
        .is_ok()
        {
            return None;
        }

        let mut handle = BCRYPT_KEY_HANDLE::default();
        if BCryptGenerateSymmetricKey(alg, &mut handle, None, key, 0).is_err() {
            let _ = BCryptCloseAlgorithmProvider(alg, 0);
            return None;
        }

        let mut out = vec![0u8; data.len()];
        let mut len = 0u32;
        let mut iv_copy = iv.to_vec();
        let ok = BCryptDecrypt(
            handle,
            Some(data),
            None,
            Some(&mut iv_copy),
            Some(&mut out),
            &mut len,
            BCRYPT_BLOCK_PADDING,
        )
        .is_ok();

        let _ = BCryptDestroyKey(handle);
        let _ = BCryptCloseAlgorithmProvider(alg, 0);

        ok.then(|| {
            out.truncate(len as usize);
            out
        })
    }
}
