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
            if new >= l.size() {
                let n = CUR.fetch_add(new - l.size(), Ordering::Relaxed) + (new - l.size());
                PEAK.fetch_max(n, Ordering::Relaxed);
            } else {
                CUR.fetch_sub(l.size() - new, Ordering::Relaxed);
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
}
