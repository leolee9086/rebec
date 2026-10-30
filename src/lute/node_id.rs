//! 思源块 id 生成，对应 Lute 的 `ast.NewNodeID`。
//!
//! 格式：14 位本地时间 + `-` + 7 位小写字母数字，例如 `20261031022126-a1b2c3d`。
//! 时间取本地时区——思源靠这个做块排序，用 UTC 会和内核生成的对不上。

use chrono::Local;

/// 对应 `NewNodeID`。
pub fn new_node_id() -> String {
    let stamp = Local::now().format("%Y%m%d%H%M%S").to_string();
    format!("{stamp}-{}", rand_str(7))
}

/// 对应 `randStr`：从 `abcdefghijklmnopqrstuvwxyz0123456789` 里取 length 个。
///
/// Lute 用 `math/rand`（非加密安全）。这里用时间熵 + xorshift，
/// 目标是「同一进程内不重复」而不是密码学强度。
fn rand_str(length: usize) -> String {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut state = seed();
    let mut out = String::with_capacity(length);
    for _ in 0..length {
        state = xorshift(state);
        out.push(LETTERS[(state % LETTERS.len() as u64) as usize] as char);
    }
    out
}

/// 拿一点熵做种子：纳秒时间 + 进程内计数器。
fn seed() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let tick = COUNTER.fetch_add(1, Ordering::Relaxed);
    nanos ^ (tick.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

fn xorshift(mut state: u64) -> u64 {
    if state == 0 {
        state = 0x9E37_79B9_7F4A_7C15;
    }
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    state
}

#[cfg(test)]
mod tests {
    use super::new_node_id;

    #[test]
    fn shape_matches_siyuan() {
        let id = new_node_id();
        // 14 位数字 + '-' + 7 位
        assert_eq!(id.len(), 22, "长度不对: {id}");
        let (stamp, suffix) = id.split_once('-').expect("缺少分隔符");
        assert_eq!(stamp.len(), 14);
        assert!(stamp.chars().all(|c| c.is_ascii_digit()), "时间戳不是数字: {id}");
        assert_eq!(suffix.len(), 7);
        assert!(
            suffix.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
            "后缀字符不对: {id}"
        );
    }

    #[test]
    fn ids_differ() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            assert!(seen.insert(new_node_id()), "生成了重复 id");
        }
    }
}
