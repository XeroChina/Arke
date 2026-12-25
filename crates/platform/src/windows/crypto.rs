// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Thin wrapper over Windows CNG (`BCrypt`) for the portable credential store. Only the three
//! operations the store needs: CSPRNG bytes, AES-256-CBC encrypt and AES-256-CBC decrypt.
//! Nothing else uses CNG; keep this file self-contained so a future port to another OS has only
//! one place to replace.

use windows::Win32::Security::Cryptography::{
    BCRYPT_AES_ALGORITHM, BCRYPT_ALG_HANDLE, BCRYPT_BLOCK_PADDING, BCRYPT_KEY_HANDLE,
    BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    BCryptCloseAlgorithmProvider, BCryptDecrypt, BCryptDestroyKey, BCryptEncrypt, BCryptGenRandom,
    BCryptGenerateSymmetricKey, BCryptOpenAlgorithmProvider,
};

/// Fill `buf` with cryptographically random bytes from the system-preferred RNG.
/// Returns `None` only on an unexpected failure (no RNG provider).
pub fn random_bytes(buf: &mut [u8]) -> Option<()> {
    // SAFETY: `buf` is a valid writable slice of the reported length; no handles outlive the call.
    unsafe { BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .is_ok()
        .then_some(())
}

/// Opens the AES algorithm provider and creates a symmetric key handle for `key`.
fn open_aes_key(key: &[u8]) -> Option<(BCRYPT_ALG_HANDLE, BCRYPT_KEY_HANDLE)> {
    let mut alg = BCRYPT_ALG_HANDLE::default();
    // SAFETY: `alg` is a valid out pointer; `BCRYPT_AES_ALGORITHM` is a static wide string.
    let opened = unsafe {
        BCryptOpenAlgorithmProvider(
            &raw mut alg,
            BCRYPT_AES_ALGORITHM,
            None,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
    };
    if opened.is_err() {
        return None;
    }

    let mut handle = BCRYPT_KEY_HANDLE::default();
    // SAFETY: `alg` is a valid open algorithm provider; `key` is a valid slice; `handle` is a
    // valid out pointer.
    let generated = unsafe { BCryptGenerateSymmetricKey(alg, &raw mut handle, None, key, 0) };
    if generated.is_err() {
        // SAFETY: `alg` was opened above and is not used after closing.
        let _ = unsafe { BCryptCloseAlgorithmProvider(alg, 0) };
        return None;
    }

    Some((alg, handle))
}

/// Closes a symmetric key handle and its algorithm provider.
fn close_aes_key(alg: BCRYPT_ALG_HANDLE, handle: BCRYPT_KEY_HANDLE) {
    // SAFETY: `handle` was created by `BCryptGenerateSymmetricKey` and is not used afterwards.
    let _ = unsafe { BCryptDestroyKey(handle) };
    // SAFETY: `alg` was opened by `BCryptOpenAlgorithmProvider` and is not used afterwards.
    let _ = unsafe { BCryptCloseAlgorithmProvider(alg, 0) };
}

/// AES-256-CBC with PKCS#7 block padding. `key` must be 32 bytes, `iv` must be 16 bytes.
/// Returns the ciphertext (same length as `plain` plus padding).
pub fn aes_256_cbc_encrypt(key: &[u8], iv: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    let (alg, handle) = open_aes_key(key)?;

    // Query the output length first (`BCryptEncrypt` with null output buffer).
    let mut len = 0u32;
    let mut iv_copy = iv.to_vec();
    // SAFETY: `handle` is a valid key handle; `plain`, `iv_copy`, and `len` are valid for the call.
    let ok = unsafe {
        BCryptEncrypt(
            handle,
            Some(plain),
            None,
            Some(&mut iv_copy),
            None,
            &raw mut len,
            BCRYPT_BLOCK_PADDING,
        )
    }
    .is_ok();
    if !ok {
        close_aes_key(alg, handle);
        return None;
    }

    let mut out = vec![0u8; len as usize];
    let mut iv_copy = iv.to_vec();
    // SAFETY: `handle` is valid; `plain`, `iv_copy`, `out`, and `len` are valid writable/readable
    // buffers for the duration of the call.
    let ok = unsafe {
        BCryptEncrypt(
            handle,
            Some(plain),
            None,
            Some(&mut iv_copy),
            Some(&mut out),
            &raw mut len,
            BCRYPT_BLOCK_PADDING,
        )
    }
    .is_ok();

    close_aes_key(alg, handle);

    ok.then(|| {
        out.truncate(len as usize);
        out
    })
}

/// Reverse of [`aes_256_cbc_encrypt`]; verifies padding and returns the plaintext.
pub fn aes_256_cbc_decrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let (alg, handle) = open_aes_key(key)?;

    let mut out = vec![0u8; data.len()];
    let mut len = 0u32;
    let mut iv_copy = iv.to_vec();
    // SAFETY: `handle` is valid; `data`, `iv_copy`, `out`, and `len` are valid buffers for the
    // duration of the call.
    let ok = unsafe {
        BCryptDecrypt(
            handle,
            Some(data),
            None,
            Some(&mut iv_copy),
            Some(&mut out),
            &raw mut len,
            BCRYPT_BLOCK_PADDING,
        )
    }
    .is_ok();

    close_aes_key(alg, handle);

    ok.then(|| {
        out.truncate(len as usize);
        out
    })
}
