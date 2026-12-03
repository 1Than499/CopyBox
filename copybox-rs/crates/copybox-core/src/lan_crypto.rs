use aes_gcm::aead::{AeadInPlace, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce, Tag};
use rand::RngCore;
use sha2::{Digest, Sha256};

const MAGIC: &[u8; 4] = b"CBV3";

/// 100% wire-compatible with CopyBox v3.x LanSyncService AES-256-GCM UDP peer sync packets:
/// Format: [4B Magic 'CBV3'][12B Nonce][16B Tag][N Bytes Ciphertext]
/// Key: SHA256("CopyBox_v3_AES_" + shared_pin)
pub fn encrypt_peer_packet(text: &str, shared_pin: &str, sender_id: &str) -> Vec<u8> {
    let key = derive_key(shared_pin);
    let cipher = Aes256Gcm::new_from_slice(&key).expect("32-byte key");

    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let mut buffer = format!("{sender_id}|{text}").into_bytes();
    let tag = cipher
        .encrypt_in_place_detached(nonce, b"", &mut buffer)
        .expect("aes-gcm encrypt");

    let mut packet = Vec::with_capacity(4 + 12 + 16 + buffer.len());
    packet.extend_from_slice(MAGIC);
    packet.extend_from_slice(&nonce_bytes);
    packet.extend_from_slice(tag.as_slice());
    packet.extend_from_slice(&buffer);
    packet
}

pub fn try_decrypt_peer_packet(packet: &[u8], shared_pin: &str) -> Option<(String, String)> {
    if packet.len() <= 32 || &packet[0..4] != MAGIC {
        return None;
    }
    let key = derive_key(shared_pin);
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let nonce = Nonce::from_slice(&packet[4..16]);
    let tag = Tag::from_slice(&packet[16..32]);
    let mut buffer = packet[32..].to_vec();

    cipher
        .decrypt_in_place_detached(nonce, b"", &mut buffer, tag)
        .ok()?;

    let decoded = String::from_utf8(buffer).ok()?;
    let sep = decoded.find('|')?;
    if sep == 0 {
        return None;
    }
    Some((decoded[..sep].to_string(), decoded[sep + 1..].to_string()))
}

fn derive_key(shared_pin: &str) -> [u8; 32] {
    let pin = if shared_pin.is_empty() { "0000" } else { shared_pin };
    let mut hasher = Sha256::new();
    hasher.update(b"CopyBox_v3_AES_");
    hasher.update(pin.as_bytes());
    hasher.finalize().into()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
