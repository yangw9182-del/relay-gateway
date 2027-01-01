//! 只读的内存计量（仅诊断用）。
//!
//! 目的：`gw-cli mem` 要在**真实数据**上回答"这几十 MB 到底花在哪"，
//! 而不是靠猜。计数器放在 gw-runtime 而不是 gw-cli，是因为分阶段打点
//! （`build_snapshot` 内部）在 runtime 层，而 `#[global_allocator]`
//! 只能由最终二进制安装——两边引用同一份静态变量，才能量到同一笔账。
//!
//! 分配路径上只多两次原子加减；发布构建里没有任何调用点，链接期被裁掉。
//!
//! v0.2.540：把字节→MB 的换算抽成 `to_mb`（`mark` 复用同一口径），并补纯函数单测。

use std::sync::atomic::{AtomicUsize, Ordering};

pub static CUR: AtomicUsize = AtomicUsize::new(0);
pub static PEAK: AtomicUsize = AtomicUsize::new(0);

/// 一 MiB 的字节数。
const BYTES_PER_MIB: usize = 1_048_576;

/// 字节数换算为 MiB（与 `mem` 诊断输出的 `{:>7.1} MB` 同口径）。
///
/// v0.2.540：纯函数便于单测；极大 `usize` 转 `f64` 饱和但不 panic。
pub fn to_mb(bytes: usize) -> f64 {
    bytes as f64 / BYTES_PER_MIB as f64
}

/// v0.2.595：`realloc` 字节账增减量（纯函数）。
///
/// 增长（`new_size >= old_size`）返回 `(new_size - old_size, 0)`，收缩返回
/// `(0, old_size - new_size)`；两者互斥，任一为 0 表示该方向不记账。
/// 与旧内联 `new - l.size()` / `l.size() - new` 在同一分支上逐值一致。
fn v595_realloc_delta(old_size: usize, new_size: usize) -> (usize, usize) {
    if new_size >= old_size {
        (new_size - old_size, 0)
    } else {
        (0, old_size - new_size)
    }
}

/// v0.2.658：`realloc` 字节账走增长分支的判定（纯函数）。
///
/// 等价于旧内联 `if new >= l.size()`：`new_size >= old_size` 返回 `true`（含等长，等长时增量 0，
/// 与旧式走 `fetch_add(0)` 分支一致），否则返回 `false`（收缩分支）；全 `usize` 域纯比较、无算术。
pub fn v658_realloc_grows(old_size: usize, new_size: usize) -> bool {
    new_size >= old_size
}

pub fn cur() -> usize {
    CUR.load(Ordering::Relaxed)
}

pub fn peak() -> usize {
    PEAK.load(Ordering::Relaxed)
}

pub fn mark(label: &str) {
    println!(
        "  {label:<28} 在用 {:>7.1} MB   峰值 {:>7.1} MB",
        to_mb(cur()),
        to_mb(peak())
    );
}

/// 包一层 `GlobalAlloc`，只统计在用字节数与峰值。
pub struct Count;

unsafe impl std::alloc::GlobalAlloc for Count {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 {
        let p = unsafe { std::alloc::System.alloc(l) };
        if !p.is_null() {
            let n = CUR.fetch_add(l.size(), Ordering::Relaxed) + l.size();
            PEAK.fetch_max(n, Ordering::Relaxed);
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) {
        CUR.fetch_sub(l.size(), Ordering::Relaxed);
        unsafe { std::alloc::System.dealloc(p, l) }
    }

    unsafe fn realloc(&self, p: *mut u8, l: std::alloc::Layout, new: usize) -> *mut u8 {
        let q = unsafe { std::alloc::System.realloc(p, l, new) };
        if !q.is_null() {
            let (add, sub) = v595_realloc_delta(l.size(), new);
            if v658_realloc_grows(l.size(), new) {
                let n = CUR.fetch_add(add, Ordering::Relaxed) + add;
                PEAK.fetch_max(n, Ordering::Relaxed);
            } else {
                CUR.fetch_sub(sub, Ordering::Relaxed);
            }
        }
        q
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- v0.2.540：`to_mb` 换算口径（0 / 1 MiB / 小数 / 极大值不 panic）与格式精度 ----
    #[test]
    fn v540_to_mb_converts_bytes_to_mib() {
        assert_eq!(to_mb(0), 0.0_f64);
        assert_eq!(to_mb(BYTES_PER_MIB), 1.0_f64);
        assert_eq!(to_mb(BYTES_PER_MIB * 3), 3.0_f64);
        assert_eq!(to_mb(BYTES_PER_MIB / 2), 0.5_f64);
        assert!((to_mb(1_048_576 + 524_288) - 1.5_f64).abs() < 1e-12_f64);
        assert!((to_mb(1) - 1.0_f64 / 1_048_576.0_f64).abs() < 1e-18_f64);
        // 与旧内联写法 `bytes as f64 / 1048576.0` 逐位一致。
        for b in [0usize, 1, 1023, 1024, 65_536, 10_000_000, usize::MAX] {
            assert_eq!(to_mb(b).to_bits(), (b as f64 / 1048576.0_f64).to_bits());
        }
        assert!(to_mb(usize::MAX).is_finite());
        assert_eq!(format!("{:>7.1}", to_mb(BYTES_PER_MIB * 12)), "   12.0");
        assert_eq!(format!("{:>7.1}", to_mb(0)), "    0.0");
    }

    #[test]
    fn v540_cur_and_peak_are_readable() {
        // v0.2.540：只读访问器，不写全局原子量、不比较两次读数（并行测试可能同时分配）。
        let cur_now: usize = cur();
        let peak_now: usize = peak();
        assert!(to_mb(cur_now).is_finite());
        assert!(to_mb(peak_now).is_finite());
        assert!(to_mb(cur_now) >= 0.0_f64);
        assert!(to_mb(peak_now) >= 0.0_f64);
    }

    // ---------- v0.2.595：realloc 字节账增量方向与互斥 ----------
    #[test]
    fn v595_realloc_delta_branches() {
        // 增长：只给 add，sub 恒 0。
        assert_eq!(v595_realloc_delta(16, 64), (48, 0));
        assert_eq!(v595_realloc_delta(0, 1), (1, 0));
        // 等长：两方向均 0（走增长分支，add=0）。
        assert_eq!(v595_realloc_delta(32, 32), (0, 0));
        assert_eq!(v595_realloc_delta(0, 0), (0, 0));
        // 收缩：只给 sub，add 恒 0。
        assert_eq!(v595_realloc_delta(64, 16), (0, 48));
        assert_eq!(v595_realloc_delta(1, 0), (0, 1));
        // 与旧式 `new >= old ? new - old : old - new` 逐值一致，且两分量互斥。
        let pairs = [
            (0usize, 0usize),
            (1, 2),
            (2, 1),
            (7, 7),
            (1024, 4096),
            (usize::MAX, 0),
            (0, usize::MAX),
            (usize::MAX, usize::MAX),
        ];
        for (old, new) in pairs {
            let (add, sub) = v595_realloc_delta(old, new);
            let legacy = if new >= old {
                (new - old, 0)
            } else {
                (0, old - new)
            };
            assert_eq!((add, sub), legacy);
            assert!(add == 0 || sub == 0, "add={add} sub={sub}");
        }
        let delta = v595_realloc_delta(16, 64);
        let obj = serde_json::json!({ "add": delta.0, "sub": delta.1 });
        assert_eq!(obj["add"].as_u64(), Some(48));
        assert_eq!(obj["sub"].as_u64(), Some(0));
    }

    // ---------- v0.2.658：v658_realloc_grows（new >= old 分支判定） ----------
    #[test]
    fn v658_realloc_grows_matches_inline_ge() {
        let pairs = [
            (0usize, 0usize),
            (0, 1),
            (1, 0),
            (1, 1),
            (16, 64),
            (64, 16),
            (1024, 4096),
            (4096, 1024),
            (usize::MAX, usize::MAX),
            (usize::MAX, 0),
            (0, usize::MAX),
        ];
        let mut grow = 0usize;
        let mut shrink = 0usize;
        for (old, new) in pairs {
            let legacy = new >= old;
            assert_eq!(v658_realloc_grows(old, new), legacy, "old={old} new={new}");
            let (add, sub) = v595_realloc_delta(old, new);
            // 增长/等长分支只用 add，收缩分支只用 sub；与旧内联分支取值逐值一致。
            if v658_realloc_grows(old, new) {
                assert!(sub == 0, "old={old} new={new}");
                grow += 1;
            } else {
                assert!(add == 0, "old={old} new={new}");
                shrink += 1;
            }
        }
        // Python 逐值实算：11 对样本中 7 对走增长/等长分支，4 对走收缩分支。
        assert_eq!(pairs.len(), 11);
        assert_eq!(grow, 7);
        assert_eq!(shrink, 4);
        // 等长边界：走增长分支（增量 0），与旧 `new >= l.size()` 一致。
        assert!(v658_realloc_grows(0, 0));
        assert!(v658_realloc_grows(32, 32));
        assert!(v658_realloc_grows(usize::MAX, usize::MAX));
        assert!(!v658_realloc_grows(1, 0));
        assert!(v658_realloc_grows(0, usize::MAX));
        // json 布尔放进对象里取字段。
        let obj = serde_json::json!({
            "same": v658_realloc_grows(64, 64),
            "up": v658_realloc_grows(16, 64),
            "down": v658_realloc_grows(64, 16),
        });
        assert_eq!(obj["same"].as_bool(), Some(true));
        assert_eq!(obj["up"].as_bool(), Some(true));
        assert_eq!(obj["down"].as_bool(), Some(false));
    }
}
