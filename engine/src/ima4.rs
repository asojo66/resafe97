//! Apple IMA ADPCM (`ima4`): 34-byte blocks -> 64 samples per channel.

const STEP: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157,
    173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707,
    1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635,
    13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

pub fn decode(d: &[u8], channels: usize) -> Vec<f32> {
    let channels = channels.max(1);
    let mut out = Vec::with_capacity(d.len() * 2);
    for packet in d.chunks_exact(34 * channels) {
        let mut ch = vec![[0f32; 64]; channels];
        for (c, b) in packet.chunks_exact(34).enumerate() {
            let head = u16::from_be_bytes([b[0], b[1]]);
            let mut pred = (head & 0xFF80) as i16 as i32;
            let mut idx = (head & 0x7F).min(88) as i32;
            for k in 0..64 {
                let n = (b[2 + k / 2] >> (4 * (k & 1)) & 15) as i32;
                let step = STEP[idx as usize];
                let mut diff = step >> 3;
                if n & 4 != 0 { diff += step }
                if n & 2 != 0 { diff += step >> 1 }
                if n & 1 != 0 { diff += step >> 2 }
                pred = (if n & 8 != 0 { pred - diff } else { pred + diff }).clamp(-32768, 32767);
                idx = (idx + if n & 7 < 4 { -1 } else { ((n & 7) - 3) * 2 }).clamp(0, 88);
                ch[c][k] = pred as f32 / 32768.0;
            }
        }
        for k in 0..64 { ch.iter().for_each(|c| out.push(c[k])) }
    }
    out
}
