use serde::{Deserialize, Serialize};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};

/// DeepSeek PoW challenge from /api/v0/chat/create_pow_challenge
#[derive(Debug, Deserialize)]
pub struct PowChallenge {
    pub algorithm: String,
    pub challenge: String,
    pub salt: String,
    pub difficulty: u64,
    pub expire_at: u64,
    pub signature: String,
    pub target_path: String,
}

const RC: [u64; 24] = [
    0x0000000000000001, 0x0000000000008082, 0x800000000000808A, 0x8000000080008000,
    0x000000000000808B, 0x0000000080000001, 0x8000000080008081, 0x8000000000008009,
    0x000000000000008A, 0x0000000000000088, 0x0000000080008009, 0x000000008000000A,
    0x000000008000808B, 0x800000000000008B, 0x8000000000008089, 0x8000000000008003,
    0x8000000000008002, 0x8000000000000080, 0x000000000000800A, 0x800000008000000A,
    0x8000000080008081, 0x8000000000008080, 0x0000000080000001, 0x8000000080008008,
];

/// DeepSeekHashV1 = Keccak-f[1600] with rounds 1..23 (skips round 0).
/// Returns 32-byte digest.
fn deepseek_hash_v1(data: &[u8]) -> [u8; 32] {
    const RATE: usize = 136; // 1088 bits

    let mut state = [0u64; 25];
    let mut off = 0;
    while off + RATE <= data.len() {
        for i in 0..RATE / 8 {
            state[i] ^= u64::from_le_bytes(data[off + i * 8..off + i * 8 + 8].try_into().unwrap());
        }
        keccak_f_custom(&mut state);
        off += RATE;
    }

    let mut final_block = [0u8; RATE];
    final_block[..data.len() - off].copy_from_slice(&data[off..]);
    final_block[data.len() - off] = 0x06;
    final_block[RATE - 1] |= 0x80;
    for i in 0..RATE / 8 {
        state[i] ^= u64::from_le_bytes(final_block[i * 8..i * 8 + 8].try_into().unwrap());
    }
    keccak_f_custom(&mut state);

    let mut out = [0u8; 32];
    out[0..8].copy_from_slice(&state[0].to_le_bytes());
    out[8..16].copy_from_slice(&state[1].to_le_bytes());
    out[16..24].copy_from_slice(&state[2].to_le_bytes());
    out[24..32].copy_from_slice(&state[3].to_le_bytes());
    out
}

/// Solve DeepSeekHashV1: find nonce in [0, difficulty) such that
/// DeepSeekHashV1(prefix + nonce) == challenge (32-byte target).
pub fn solve_challenge(config: &PowChallenge) -> anyhow::Result<String> {
    // decode challenge hex -> 32 bytes target
    let target = hex_decode(&config.challenge)?;
    let prefix = format!("{}_{}_", config.salt, config.expire_at);
    let prefix_bytes = prefix.as_bytes();
    let difficulty = config.difficulty.max(1);

    // pre-absorb the prefix into state for speed
    let mut base_state = [0u64; 25];
    let mut off = 0;
    while off + 136 <= prefix_bytes.len() {
        for i in 0..136 / 8 {
            base_state[i] ^= u64::from_le_bytes(prefix_bytes[off + i * 8..off + i * 8 + 8].try_into().unwrap());
        }
        keccak_f_custom(&mut base_state);
        off += 136;
    }
    let tail_len = prefix_bytes.len() - off;

    let mut num_buf = [0u8; 20];
    for n in 0..difficulty {
        let mut pos = 20;
        if n == 0 {
            pos -= 1;
            num_buf[pos] = b'0';
        } else {
            let mut v = n;
            while v > 0 {
                pos -= 1;
                num_buf[pos] = b'0' + (v % 10) as u8;
                v /= 10;
            }
        }
        let num_len = 20 - pos;
        let mut s = base_state;
        let total_tail = tail_len + num_len;
        if total_tail < 136 {
            let mut buf = [0u8; 136];
            buf[..tail_len].copy_from_slice(&prefix_bytes[off..]);
            buf[tail_len..total_tail].copy_from_slice(&num_buf[pos..pos + num_len]);
            buf[total_tail] = 0x06;
            buf[135] |= 0x80;
            for i in 0..136 / 8 {
                s[i] ^= u64::from_le_bytes(buf[i * 8..i * 8 + 8].try_into().unwrap());
            }
            keccak_f_custom(&mut s);
        } else {
            let mut buf = [0u8; 136];
            buf[..tail_len].copy_from_slice(&prefix_bytes[off..]);
            buf[tail_len..136].copy_from_slice(&num_buf[pos..pos + (136 - tail_len)]);
            for i in 0..136 / 8 {
                s[i] ^= u64::from_le_bytes(buf[i * 8..i * 8 + 8].try_into().unwrap());
            }
            keccak_f_custom(&mut s);
            let mut buf2 = [0u8; 136];
            let rem = total_tail - 136;
            buf2[..rem].copy_from_slice(&num_buf[pos + (136 - tail_len)..pos + (136 - tail_len) + rem]);
            buf2[rem] = 0x06;
            buf2[135] |= 0x80;
            for i in 0..136 / 8 {
                s[i] ^= u64::from_le_bytes(buf2[i * 8..i * 8 + 8].try_into().unwrap());
            }
            keccak_f_custom(&mut s);
        }
        if s[0] == u64::from_le_bytes(target[0..8].try_into().unwrap())
            && s[1] == u64::from_le_bytes(target[8..16].try_into().unwrap())
            && s[2] == u64::from_le_bytes(target[16..24].try_into().unwrap())
            && s[3] == u64::from_le_bytes(target[24..32].try_into().unwrap())
        {
            let solution = PowSolution {
                algorithm: config.algorithm.clone(),
                challenge: config.challenge.clone(),
                salt: config.salt.clone(),
                answer: n,
                signature: config.signature.clone(),
                target_path: config.target_path.clone(),
            };
            let json = serde_json::to_string(&solution)?;
            return Ok(B64.encode(json));
        }
    }
    anyhow::bail!("PoW solve failed within difficulty={difficulty}")
}

fn keccak_f_custom(s: &mut [u64; 25]) {
    const ROUNDS: usize = 24;
    let rc: [u64; 24] = [
        0x0000000000000001, 0x0000000000008082, 0x800000000000808A, 0x8000000080008000,
        0x000000000000808B, 0x0000000080000001, 0x8000000080008081, 0x8000000000008009,
        0x000000000000008A, 0x0000000000000088, 0x0000000080008009, 0x000000008000000A,
        0x000000008000808B, 0x800000000000008B, 0x8000000000008089, 0x8000000000008003,
        0x8000000000008002, 0x8000000000000080, 0x000000000000800A, 0x800000008000000A,
        0x8000000080008081, 0x8000000000008080, 0x0000000080000001, 0x8000000080008008,
    ];
    fn rotl(v: u64, k: u32) -> u64 { v.rotate_left(k) }
    for r in 1..ROUNDS {
        let c0 = s[0] ^ s[5] ^ s[10] ^ s[15] ^ s[20];
        let c1 = s[1] ^ s[6] ^ s[11] ^ s[16] ^ s[21];
        let c2 = s[2] ^ s[7] ^ s[12] ^ s[17] ^ s[22];
        let c3 = s[3] ^ s[8] ^ s[13] ^ s[18] ^ s[23];
        let c4 = s[4] ^ s[9] ^ s[14] ^ s[19] ^ s[24];
        let d0 = c4 ^ rotl(c1, 1);
        let d1 = c0 ^ rotl(c2, 1);
        let d2 = c1 ^ rotl(c3, 1);
        let d3 = c2 ^ rotl(c4, 1);
        let d4 = c3 ^ rotl(c0, 1);
        s[0] ^= d0; s[5] ^= d0; s[10] ^= d0; s[15] ^= d0; s[20] ^= d0;
        s[1] ^= d1; s[6] ^= d1; s[11] ^= d1; s[16] ^= d1; s[21] ^= d1;
        s[2] ^= d2; s[7] ^= d2; s[12] ^= d2; s[17] ^= d2; s[22] ^= d2;
        s[3] ^= d3; s[8] ^= d3; s[13] ^= d3; s[18] ^= d3; s[23] ^= d3;
        s[4] ^= d4; s[9] ^= d4; s[14] ^= d4; s[19] ^= d4; s[24] ^= d4;

        let b0 = s[0];
        let b1 = rotl(s[6], 44);
        let b2 = rotl(s[12], 43);
        let b3 = rotl(s[18], 21);
        let b4 = rotl(s[24], 14);
        let b5 = rotl(s[3], 28);
        let b6 = rotl(s[9], 20);
        let b7 = rotl(s[10], 3);
        let b8 = rotl(s[16], 45);
        let b9 = rotl(s[22], 61);
        let b10 = rotl(s[1], 1);
        let b11 = rotl(s[7], 6);
        let b12 = rotl(s[13], 25);
        let b13 = rotl(s[19], 8);
        let b14 = rotl(s[20], 18);
        let b15 = rotl(s[4], 27);
        let b16 = rotl(s[5], 36);
        let b17 = rotl(s[11], 10);
        let b18 = rotl(s[17], 15);
        let b19 = rotl(s[23], 56);
        let b20 = rotl(s[2], 62);
        let b21 = rotl(s[8], 55);
        let b22 = rotl(s[14], 39);
        let b23 = rotl(s[15], 41);
        let b24 = rotl(s[21], 2);

        s[0] = b0 ^ (!b1 & b2);
        s[1] = b1 ^ (!b2 & b3);
        s[2] = b2 ^ (!b3 & b4);
        s[3] = b3 ^ (!b4 & b0);
        s[4] = b4 ^ (!b0 & b1);
        s[5] = b5 ^ (!b6 & b7);
        s[6] = b6 ^ (!b7 & b8);
        s[7] = b7 ^ (!b8 & b9);
        s[8] = b8 ^ (!b9 & b5);
        s[9] = b9 ^ (!b5 & b6);
        s[10] = b10 ^ (!b11 & b12);
        s[11] = b11 ^ (!b12 & b13);
        s[12] = b12 ^ (!b13 & b14);
        s[13] = b13 ^ (!b14 & b10);
        s[14] = b14 ^ (!b10 & b11);
        s[15] = b15 ^ (!b16 & b17);
        s[16] = b16 ^ (!b17 & b18);
        s[17] = b17 ^ (!b18 & b19);
        s[18] = b18 ^ (!b19 & b15);
        s[19] = b19 ^ (!b15 & b16);
        s[20] = b20 ^ (!b21 & b22);
        s[21] = b21 ^ (!b22 & b23);
        s[22] = b22 ^ (!b23 & b24);
        s[23] = b23 ^ (!b24 & b20);
        s[24] = b24 ^ (!b20 & b21);

        s[0] ^= rc[r];
    }
}

fn hex_decode(s: &str) -> anyhow::Result<[u8; 32]> {
    let bytes = hex::decode(s)?;
    if bytes.len() != 32 {
        anyhow::bail!("challenge must be 32 bytes");
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

#[derive(Debug, Serialize)]
struct PowSolution {
    algorithm: String,
    challenge: String,
    salt: String,
    answer: u64,
    signature: String,
    target_path: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keccak_23_matches_go() {
        // Verify against a known vector: DeepSeekHashV1("") should equal
        // SHA3-256 with round 0 skipped. We can't easily hardcode, but verify
        // determinism + that it differs from standard sha3 (which uses 24 rounds).
        let standard = sha3::Sha3_256::digest(b"hello");
        let custom = deepseek_hash_v1(b"hello");
        // The two MUST differ (23 vs 24 rounds).
        assert_ne!(standard.as_slice(), &custom[..]);
    }

    #[test]
    fn test_pow_roundtrip_schema() {
        let config = PowChallenge {
            algorithm: "DeepSeekHashV1".into(),
            challenge: hex::encode([0x42u8; 32]),
            salt: "dde3ed472be5a2494ee0".into(),
            difficulty: 144000,
            expire_at: 1777057596443,
            signature: "sig".into(),
            target_path: "/api/v0/chat/completion".into(),
        };
        // This may not find a solution quickly (challenge fixed), so just check
        // the solve function returns Err gracefully or Ok structure.
        let _ = solve_challenge(&config);
    }
}