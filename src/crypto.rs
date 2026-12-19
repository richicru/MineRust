//! Criptografía mínima en Rust puro (sin dependencias externas) para el
//! transporte seguro y la identidad de MineRust (protocolo v3):
//! - SHA-256, HMAC-SHA256, HKDF-SHA256 y PBKDF2-HMAC-SHA256
//! - ChaCha20-Poly1305 (RFC 8439)
//! - X25519 / Curve25519 (RFC 7748)
//!
//! Las primitivas están verificadas contra vectores oficiales en los tests.

use std::convert::TryInto;

// ---------------------------------------------------------------------------
// SHA-256
// ---------------------------------------------------------------------------

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
    0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
    0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
        0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut buf = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    buf.extend_from_slice(data);
    buf.push(0x80);
    while buf.len() % 64 != 56 {
        buf.push(0);
    }
    buf.extend_from_slice(&bit_len.to_be_bytes());
    for block in buf.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let ih = sha256(&inner);
    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&ih);
    sha256(&outer)
}

pub fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8], out: &mut [u8]) {
    let prk = if salt.is_empty() {
        hmac_sha256(&[0u8; 32], ikm)
    } else {
        hmac_sha256(salt, ikm)
    };
    let mut prev: Vec<u8> = Vec::new();
    let mut t: Vec<u8> = Vec::new();
    let mut counter = 1u8;
    while t.len() < out.len() {
        let mut msg = Vec::with_capacity(prev.len() + info.len() + 1);
        msg.extend_from_slice(&prev);
        msg.extend_from_slice(info);
        msg.push(counter);
        let block = hmac_sha256(&prk, &msg);
        prev = block.to_vec();
        t.extend_from_slice(&block);
        counter = counter.wrapping_add(1);
    }
    out.copy_from_slice(&t[..out.len()]);
}

pub fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
    let mut blocks = (out.len() + 31) / 32;
    if blocks == 0 {
        return;
    }
    let mut off = 0usize;
    let mut idx = 1u32;
    while blocks > 0 {
        let mut salt_i = Vec::with_capacity(salt.len() + 4);
        salt_i.extend_from_slice(salt);
        salt_i.extend_from_slice(&idx.to_be_bytes());
        let mut u = hmac_sha256(password, &salt_i);
        let mut t = u;
        for _ in 1..iterations.max(1) {
            u = hmac_sha256(password, &u);
            for j in 0..32 {
                t[j] ^= u[j];
            }
        }
        let take = (out.len() - off).min(32);
        out[off..off + take].copy_from_slice(&t[..take]);
        off += take;
        blocks -= 1;
        idx = idx.wrapping_add(1);
    }
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

// ---------------------------------------------------------------------------
// ChaCha20 (RFC 8439)
// ---------------------------------------------------------------------------

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut state = [0u32; 16];
    state[0] = 0x61707865;
    state[1] = 0x3320646e;
    state[2] = 0x79622d32;
    state[3] = 0x6b206574;
    for i in 0..8 {
        state[4 + i] = u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap());
    }
    state[12] = counter;
    for i in 0..3 {
        state[13 + i] = u32::from_le_bytes(nonce[i * 4..i * 4 + 4].try_into().unwrap());
    }
    let mut w = state;
    for _ in 0..10 {
        let qr = |s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize| {
            s[a] = s[a].wrapping_add(s[b]);
            s[d] ^= s[a];
            s[d] = s[d].rotate_left(16);
            s[c] = s[c].wrapping_add(s[d]);
            s[b] ^= s[c];
            s[b] = s[b].rotate_left(12);
            s[a] = s[a].wrapping_add(s[b]);
            s[d] ^= s[a];
            s[d] = s[d].rotate_left(8);
            s[c] = s[c].wrapping_add(s[d]);
            s[b] ^= s[c];
            s[b] = s[b].rotate_left(7);
        };
        qr(&mut w, 0, 4, 8, 12);
        qr(&mut w, 1, 5, 9, 13);
        qr(&mut w, 2, 6, 10, 14);
        qr(&mut w, 3, 7, 11, 15);
        qr(&mut w, 0, 5, 10, 15);
        qr(&mut w, 1, 6, 11, 12);
        qr(&mut w, 2, 7, 8, 13);
        qr(&mut w, 3, 4, 9, 14);
    }
    for i in 0..16 {
        w[i] = w[i].wrapping_add(state[i]);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        out[i * 4..i * 4 + 4].copy_from_slice(&w[i].to_le_bytes());
    }
    out
}

fn chacha20_xor(key: &[u8; 32], counter: u32, nonce: &[u8; 12], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut ctr = counter;
    for chunk in data.chunks(64) {
        let ks = chacha20_block(key, ctr, nonce);
        for (i, b) in chunk.iter().enumerate() {
            out.push(b ^ ks[i]);
        }
        ctr = ctr.wrapping_add(1);
    }
    out
}

// ---------------------------------------------------------------------------
// Poly1305 (26-bit limbs, poly1305-donna style)
// ---------------------------------------------------------------------------

fn poly1305_mac(key: &[u8; 32], msg: &[u8]) -> [u8; 16] {
    let load32 = |b: &[u8]| -> u32 { u32::from_le_bytes(b[0..4].try_into().unwrap()) };
    let r0 = (load32(&key[0..4]) as u64) & 0x3ff_ffff;
    let r1 = ((load32(&key[3..7]) as u64) >> 2) & 0x3ff_ff03;
    let r2 = ((load32(&key[6..10]) as u64) >> 4) & 0x3ff_c0ff;
    let r3 = ((load32(&key[9..13]) as u64) >> 6) & 0x3f0_3fff;
    let r4 = ((load32(&key[12..16]) as u64) >> 8) & 0x00f_ffff;
    let (s1, s2, s3, s4) = (r1 * 5, r2 * 5, r3 * 5, r4 * 5);
    let mask26 = 0x3ff_ffffu64;
    let mut h0 = 0u64;
    let mut h1 = 0u64;
    let mut h2 = 0u64;
    let mut h3 = 0u64;
    let mut h4 = 0u64;

    let mut process = |block: &[u8; 16], hibit: u64| {
        let n0 = (load32(&block[0..4]) as u64) & mask26;
        let n1 = ((load32(&block[3..7]) as u64) >> 2) & mask26;
        let n2 = ((load32(&block[6..10]) as u64) >> 4) & mask26;
        let n3 = ((load32(&block[9..13]) as u64) >> 6) & mask26;
        let n4 = ((load32(&block[12..16]) as u64) >> 8) | hibit;
        h0 += n0;
        h1 += n1;
        h2 += n2;
        h3 += n3;
        h4 += n4;
        let d0 = h0 * r0 + h1 * s4 + h2 * s3 + h3 * s2 + h4 * s1;
        let mut d1 = h0 * r1 + h1 * r0 + h2 * s4 + h3 * s3 + h4 * s2;
        let mut d2 = h0 * r2 + h1 * r1 + h2 * r0 + h3 * s4 + h4 * s3;
        let mut d3 = h0 * r3 + h1 * r2 + h2 * r1 + h3 * r0 + h4 * s4;
        let mut d4 = h0 * r4 + h1 * r3 + h2 * r2 + h3 * r1 + h4 * r0;
        let mut c = d0 >> 26;
        h0 = d0 & mask26;
        d1 += c;
        c = d1 >> 26;
        h1 = d1 & mask26;
        d2 += c;
        c = d2 >> 26;
        h2 = d2 & mask26;
        d3 += c;
        c = d3 >> 26;
        h3 = d3 & mask26;
        d4 += c;
        c = d4 >> 26;
        h4 = d4 & mask26;
        h0 += c * 5;
        c = h0 >> 26;
        h0 &= mask26;
        h1 += c;
    };

    let mut off = 0usize;
    while off + 16 <= msg.len() {
        let block: &[u8; 16] = msg[off..off + 16].try_into().unwrap();
        process(block, 1u64 << 24);
        off += 16;
    }
    if off < msg.len() {
        let mut block = [0u8; 16];
        let rem = msg.len() - off;
        block[..rem].copy_from_slice(&msg[off..]);
        block[rem] = 1;
        process(&block, 0);
    }

    let mut c = h1 >> 26;
    h1 &= mask26;
    h2 += c;
    c = h2 >> 26;
    h2 &= mask26;
    h3 += c;
    c = h3 >> 26;
    h3 &= mask26;
    h4 += c;
    c = h4 >> 26;
    h4 &= mask26;
    h0 += c * 5;
    c = h0 >> 26;
    h0 &= mask26;
    h1 += c;

    let mut g0 = h0 + 5;
    c = g0 >> 26;
    g0 &= mask26;
    let mut g1 = h1 + c;
    c = g1 >> 26;
    g1 &= mask26;
    let mut g2 = h2 + c;
    c = g2 >> 26;
    g2 &= mask26;
    let mut g3 = h3 + c;
    c = g3 >> 26;
    g3 &= mask26;
    let g4 = h4.wrapping_add(c).wrapping_sub(1u64 << 26);
    let sel = (g4 >> 63).wrapping_sub(1); // all ones si g4 >= 0
    h0 = (h0 & !sel) | (g0 & sel);
    h1 = (h1 & !sel) | (g1 & sel);
    h2 = (h2 & !sel) | (g2 & sel);
    h3 = (h3 & !sel) | (g3 & sel);
    h4 = (h4 & !sel) | (g4 & sel);

    let f0 = (h0 | (h1 << 26)) & 0xffff_ffff;
    let f1 = ((h1 >> 6) | (h2 << 20)) & 0xffff_ffff;
    let f2 = ((h2 >> 12) | (h3 << 14)) & 0xffff_ffff;
    let f3 = ((h3 >> 18) | (h4 << 8)) & 0xffff_ffff;

    let mut f = f0 + load32(&key[16..20]) as u64;
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&(f as u32).to_le_bytes());
    f = f1 + load32(&key[20..24]) as u64 + (f >> 32);
    out[4..8].copy_from_slice(&(f as u32).to_le_bytes());
    f = f2 + load32(&key[24..28]) as u64 + (f >> 32);
    out[8..12].copy_from_slice(&(f as u32).to_le_bytes());
    f = f3 + load32(&key[28..32]) as u64 + (f >> 32);
    out[12..16].copy_from_slice(&(f as u32).to_le_bytes());
    out
}

fn poly1305_input(aad: &[u8], ct: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(aad.len() + ct.len() + 32);
    m.extend_from_slice(aad);
    while m.len() % 16 != 0 {
        m.push(0);
    }
    m.extend_from_slice(ct);
    while m.len() % 16 != 0 {
        m.push(0);
    }
    m.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    m.extend_from_slice(&(ct.len() as u64).to_le_bytes());
    m
}

/// Cifra y autentica con ChaCha20-Poly1305 (AAD vacío). Devuelve
/// `ciphertext || tag(16)`.
pub fn aead_encrypt(key: &[u8; 32], nonce: &[u8; 12], plaintext: &[u8]) -> Vec<u8> {
    aead_encrypt_aad(key, nonce, &[], plaintext)
}

/// Cifra y autentica con ChaCha20-Poly1305 y datos asociados `aad`.
pub fn aead_encrypt_aad(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    plaintext: &[u8],
) -> Vec<u8> {
    let block0 = chacha20_block(key, 0, nonce);
    let mut poly_key = [0u8; 32];
    poly_key.copy_from_slice(&block0[..32]);
    let ct = chacha20_xor(key, 1, nonce, plaintext);
    let mac = poly1305_mac(&poly_key, &poly1305_input(aad, &ct));
    let mut out = Vec::with_capacity(ct.len() + 16);
    out.extend_from_slice(&ct);
    out.extend_from_slice(&mac);
    out
}

/// Verifica el tag y descifra `ciphertext || tag(16)` (AAD vacío).
pub fn aead_decrypt(key: &[u8; 32], nonce: &[u8; 12], data: &[u8]) -> Option<Vec<u8>> {
    aead_decrypt_aad(key, nonce, &[], data)
}

/// Verifica el tag y descifra `ciphertext || tag(16)` con AAD.
pub fn aead_decrypt_aad(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    data: &[u8],
) -> Option<Vec<u8>> {
    if data.len() < 16 {
        return None;
    }
    let (ct, tag) = data.split_at(data.len() - 16);
    let block0 = chacha20_block(key, 0, nonce);
    let mut poly_key = [0u8; 32];
    poly_key.copy_from_slice(&block0[..32]);
    let expect = poly1305_mac(&poly_key, &poly1305_input(aad, ct));
    if !constant_time_eq(&expect, tag) {
        return None;
    }
    Some(chacha20_xor(key, 1, nonce, ct))
}

// ---------------------------------------------------------------------------
// X25519 (RFC 7748) — campo GF(2^255 - 19), 16 limbs (TweetNaCl style)
// ---------------------------------------------------------------------------

type Gf = [i64; 16];

fn gf0() -> Gf {
    [0i64; 16]
}

fn car25519(o: &mut Gf) {
    for i in 0..16 {
        o[i] += 1i64 << 16;
        let c = o[i] >> 16;
        if i < 15 {
            o[i + 1] += c - 1;
        } else {
            o[0] += 38 * (c - 1);
        }
        o[i] -= c << 16;
    }
}

fn sel25519(p: &mut Gf, q: &mut Gf, b: i64) {
    let c = !(b - 1);
    for i in 0..16 {
        let t = c & (p[i] ^ q[i]);
        p[i] ^= t;
        q[i] ^= t;
    }
}

fn pack25519(n: &Gf) -> [u8; 32] {
    let mut t = *n;
    car25519(&mut t);
    car25519(&mut t);
    car25519(&mut t);
    let mut m = gf0();
    for _ in 0..2 {
        m[0] = t[0] - 0xffed;
        for i in 1..15 {
            m[i] = t[i] - 0xffff - ((m[i - 1] >> 16) & 1);
            m[i - 1] &= 0xffff;
        }
        m[15] = t[15] - 0x7fff - ((m[14] >> 16) & 1);
        let b = (m[15] >> 16) & 1;
        m[14] &= 0xffff;
        sel25519(&mut t, &mut m, 1 - b);
    }
    let mut o = [0u8; 32];
    for i in 0..16 {
        o[2 * i] = (t[i] & 0xff) as u8;
        o[2 * i + 1] = ((t[i] >> 8) & 0xff) as u8;
    }
    o
}

fn unpack25519(n: &[u8; 32]) -> Gf {
    let mut o = gf0();
    for i in 0..16 {
        o[i] = n[2 * i] as i64 + ((n[2 * i + 1] as i64) << 8);
    }
    o[15] &= 0x7fff;
    o
}

fn add_gf(a: &Gf, b: &Gf) -> Gf {
    let mut o = gf0();
    for i in 0..16 {
        o[i] = a[i] + b[i];
    }
    o
}

fn sub_gf(a: &Gf, b: &Gf) -> Gf {
    let mut o = gf0();
    for i in 0..16 {
        o[i] = a[i] - b[i];
    }
    o
}

fn mul_gf(a: &Gf, b: &Gf) -> Gf {
    let mut t = [0i64; 31];
    for i in 0..16 {
        for j in 0..16 {
            t[i + j] += a[i] * b[j];
        }
    }
    for i in 0..15 {
        t[i] += 38 * t[i + 16];
    }
    let mut o = gf0();
    o[..16].copy_from_slice(&t[..16]);
    car25519(&mut o);
    car25519(&mut o);
    o
}

fn sq_gf(a: &Gf) -> Gf {
    mul_gf(a, a)
}

fn inv25519(i: &Gf) -> Gf {
    let mut c = *i;
    for a in (0..=253).rev() {
        c = sq_gf(&c);
        if a != 2 && a != 4 {
            c = mul_gf(&c, i);
        }
    }
    c
}

fn clamp_scalar(k: &[u8; 32]) -> [u8; 32] {
    let mut z = *k;
    z[0] &= 248;
    z[31] &= 127;
    z[31] |= 64;
    z
}

fn x25519_scalarmult(scalar: &[u8; 32], u: &[u8; 32]) -> [u8; 32] {
    let z = clamp_scalar(scalar);
    let x1 = unpack25519(u);
    let mut x2 = gf0();
    let mut z2 = gf0();
    x2[0] = 1;
    let mut x3 = x1;
    let mut z3 = gf0();
    z3[0] = 1;
    let mut swap = 0i64;
    for t in (0..=254).rev() {
        let kt = ((z[(t / 8) as usize] >> (t & 7)) & 1) as i64;
        swap ^= kt;
        sel25519(&mut x2, &mut x3, swap);
        sel25519(&mut z2, &mut z3, swap);
        swap = kt;
        let a = add_gf(&x2, &z2);
        let aa = sq_gf(&a);
        let b = sub_gf(&x2, &z2);
        let bb = sq_gf(&b);
        let e = sub_gf(&aa, &bb);
        let c = add_gf(&x3, &z3);
        let d = sub_gf(&x3, &z3);
        let da = mul_gf(&d, &a);
        let cb = mul_gf(&c, &b);
        x3 = sq_gf(&add_gf(&da, &cb));
        z3 = mul_gf(&x1, &sq_gf(&sub_gf(&da, &cb)));
        x2 = mul_gf(&aa, &bb);
        // z2 = E * (AA + a24 * E), a24 = 121665
        z2 = mul_gf(&e, &add_gf(&aa, &mul_small(&e, 121665)));
    }
    sel25519(&mut x2, &mut x3, swap);
    sel25519(&mut z2, &mut z3, swap);
    let res = mul_gf(&x2, &inv25519(&z2));
    pack25519(&res)
}

fn mul_small(a: &Gf, n: i64) -> Gf {
    let mut o = gf0();
    for i in 0..16 {
        o[i] = a[i] * n;
    }
    car25519(&mut o);
    car25519(&mut o);
    o
}

pub fn x25519_base(scalar: &[u8; 32]) -> [u8; 32] {
    let mut base = [0u8; 32];
    base[0] = 9;
    x25519_scalarmult(scalar, &base)
}

pub fn x25519(scalar: &[u8; 32], public: &[u8; 32]) -> Option<[u8; 32]> {
    let out = x25519_scalarmult(scalar, public);
    if out.iter().all(|&b| b == 0) {
        None
    } else {
        Some(out)
    }
}

// ---------------------------------------------------------------------------
// Aleatoriedad (OS /dev/urandom con respaldo SipHash de RandomState)
// ---------------------------------------------------------------------------

pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n];
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(&mut out).is_ok() {
                return out;
            }
        }
    }
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static CTR: AtomicU64 = AtomicU64::new(1);
    let mut off = 0usize;
    while off < n {
        let rs = RandomState::new();
        let mut h = rs.build_hasher();
        h.write_u64(CTR.fetch_add(1, Ordering::Relaxed));
        h.write_u64(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0),
        );
        h.write_u32(std::process::id());
        let v = h.finish().to_le_bytes();
        let take = (n - off).min(8);
        out[off..off + take].copy_from_slice(&v[..take]);
        off += take;
    }
    out
}

pub fn random_array<const N: usize>() -> [u8; N] {
    let v = random_bytes(N);
    let mut out = [0u8; N];
    out.copy_from_slice(&v);
    out
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0xf) as usize] as char);
    }
    s
}

pub fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let val = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len() / 2);
    for i in (0..b.len()).step_by(2) {
        out.push((val(b[i])? << 4) | val(b[i + 1])?);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_hmac_hkdf_pbkdf2_vectors() {
        // SHA-256("abc")
        assert_eq!(
            hex_encode(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // HMAC-SHA256 RFC 4231 test case 1
        let key = [0x0bu8; 20];
        assert_eq!(
            hex_encode(&hmac_sha256(&key, b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        // HKDF RFC 5869 test case 1
        let ikm = [0x0bu8; 22];
        let salt = hex_decode("000102030405060708090a0b0c").unwrap();
        let info = hex_decode("f0f1f2f3f4f5f6f7f8f9").unwrap();
        let mut okm = [0u8; 42];
        hkdf_sha256(&ikm, &salt, &info, &mut okm);
        assert_eq!(
            hex_encode(&okm),
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
        );
        // PBKDF2-HMAC-SHA256 RFC 7914-ish / known vector: password "password", salt "salt", c=1
        let mut out = [0u8; 32];
        pbkdf2_hmac_sha256(b"password", b"salt", 1, &mut out);
        assert_eq!(
            hex_encode(&out),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        pbkdf2_hmac_sha256(b"password", b"salt", 2, &mut out);
        assert_eq!(
            hex_encode(&out),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
    }

    #[test]
    fn chacha20_poly1305_rfc8439_vector() {
        let key: [u8; 32] = hex_decode(
            "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f",
        )
        .unwrap()
        .try_into()
        .unwrap();
        let nonce: [u8; 12] = hex_decode("070000004041424344454647").unwrap().try_into().unwrap();
        let aad = hex_decode("50515253c0c1c2c3c4c5c6c7").unwrap();
        let plain = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let ct = aead_encrypt_aad(&key, &nonce, &aad, plain);
        assert_eq!(
            hex_encode(&ct[..16]),
            "d31a8d34648e60db7b86afbc53ef7ec2"
        );
        assert_eq!(
            hex_encode(&ct[ct.len() - 16..]),
            "1ae10b594f09e26a7e902ecbd0600691"
        );
        let back = aead_decrypt_aad(&key, &nonce, &aad, &ct).unwrap();
        assert_eq!(back, plain);
        assert!(aead_decrypt_aad(&key, &nonce, &[], &ct).is_none(), "AAD distinto");
        let mut tampered = ct.clone();
        tampered[0] ^= 1;
        assert!(aead_decrypt_aad(&key, &nonce, &aad, &tampered).is_none());
        // roundtrip sin AAD
        let c2 = aead_encrypt(&key, &nonce, b"hola");
        assert_eq!(aead_decrypt(&key, &nonce, &c2).unwrap(), b"hola");
    }

    #[test]
    fn x25519_rfc7748_vectors() {
        let scalar: [u8; 32] = hex_decode(
            "a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4",
        )
        .unwrap()
        .try_into()
        .unwrap();
        let u: [u8; 32] = hex_decode(
            "e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c",
        )
        .unwrap()
        .try_into()
        .unwrap();
        assert_eq!(
            hex_encode(&x25519_scalarmult(&scalar, &u)),
            "c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552"
        );
        // Base point: RFC 7748 §6.1 Alice public key
        let alice_sk: [u8; 32] = hex_decode(
            "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a",
        )
        .unwrap()
        .try_into()
        .unwrap();
        let alice_pk = x25519_base(&alice_sk);
        assert_eq!(
            hex_encode(&alice_pk),
            "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"
        );
        let bob_sk: [u8; 32] = hex_decode(
            "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb",
        )
        .unwrap()
        .try_into()
        .unwrap();
        let bob_pk = x25519_base(&bob_sk);
        assert_eq!(
            hex_encode(&bob_pk),
            "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"
        );
        let s1 = x25519(&alice_sk, &bob_pk).unwrap();
        let s2 = x25519(&bob_sk, &alice_pk).unwrap();
        assert_eq!(s1, s2);
        assert_eq!(
            hex_encode(&s1),
            "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742"
        );
    }

    #[test]
    fn hex_roundtrip_y_aleatorio() {
        for n in [0usize, 1, 7, 16, 32, 100] {
            let v = random_bytes(n);
            assert_eq!(v.len(), n);
            let h = hex_encode(&v);
            assert_eq!(hex_decode(&h).unwrap(), v);
        }
        assert!(hex_decode("zz").is_none());
        assert!(hex_decode("abc").is_none());
        let a = random_bytes(32);
        let b = random_bytes(32);
        assert_ne!(a, b);
    }
}
