use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .chain([&0, &0])
            .take(3)
            .fold(0u32, |n, b| (n << 8) | u32::from(*b));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                ALPHABET[(n >> (18 - 6 * i)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

pub fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The chunk of `bytes` from `offset` to `end`, as item `item` version 1.
pub fn put(item: &str, bytes: &[u8], offset: usize, end: usize) -> Value {
    json!({"protocol":{"major":1,"minor":0},"operation":"PutInput","authorityGeneration":"1","itemId":item,"version":"1","name":format!("{item}.csv"),"size":bytes.len(),"digest":format!("sha256:{}", hex(bytes)),"offset":offset,"data":base64(&bytes[offset..end])})
}

pub fn attachment(item: &str, bytes: &[u8]) -> Value {
    json!({"kind":"attachment","itemId":item,"name":format!("{item}.csv"),"version":"1","digest":format!("sha256:{}", hex(bytes))})
}

pub fn message(command: &str, text: &str, file: Option<(&str, &[u8])>) -> Value {
    let mut parts = vec![json!({"kind":"text","text":text,"marks":[]})];
    parts.extend(file.map(|(item, bytes)| attachment(item, bytes)));
    json!({"protocol":{"major":1,"minor":0},"operation":"SubmitMessage","commandId":command,"authorityGeneration":"1","channelId":"general","clientMessageId":command,"draft":{"draftId":"draft","revision":"1"},"parts":parts})
}
