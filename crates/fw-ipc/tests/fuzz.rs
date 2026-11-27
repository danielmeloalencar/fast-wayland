//! Fuzz determinístico do codec IPC (M9-01): nenhum framing malformado pode
//! causar panic — apenas `IpcError` controlado.

use fw_ipc::{Codec, MAX_FRAME_BYTES};

fn rng(seed: u64) -> impl FnMut() -> u64 {
    let mut state = seed;
    move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        state >> 33
    }
}

#[allow(clippy::cast_possible_truncation)]
#[test]
fn random_bytes_never_panic() {
    let mut next = rng(0x4657_4943);
    let mut messages = 0usize;
    for _ in 0..20_000 {
        let mut codec = Codec::new();
        let len = (next() % 96) as usize;
        let mut buffer = vec![0u8; len];
        for byte in &mut buffer {
            *byte = (next() % 256) as u8;
        }
        // Bytes aleatórios com comprimento anunciado também aleatório.
        if len >= 4 {
            let announced = (next() % (MAX_FRAME_BYTES as u64 * 2)) as u32;
            buffer[..4].copy_from_slice(&announced.to_be_bytes());
        }
        let _ = codec.push(&buffer);
        while let Ok(Some(_message)) = codec.decode_next() {
            messages += 1;
        }
    }
    // O objetivo é ausência de panic; contador evita otimização do loop.
    let _ = messages;
}

#[allow(clippy::cast_possible_truncation)]
#[test]
fn framed_random_json_never_panic() {
    let mut next = rng(0x4a53_4f4e);
    for _ in 0..20_000 {
        let len = (next() % 256) as usize;
        let mut payload = vec![0u8; len];
        for byte in &mut payload {
            let value = (next() % 94) as u8;
            *byte = if value < 80 { b'a' + value } else { b'{' };
        }
        let mut frame = Vec::with_capacity(4 + payload.len());
        frame.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        frame.append(&mut payload);
        let mut codec = Codec::new();
        let _ = codec.push(&frame);
        let _ = codec.decode_next();
    }
}
