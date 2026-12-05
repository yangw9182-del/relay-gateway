//! 只读的内存计量（仅诊断用）。
//!
//! 目的：`gw-cli mem` 要在**真实数据**上回答"这几十 MB 到底花在哪"，
//! 而不是靠猜。计数器放在 gw-runtime 而不是 gw-cli，是因为分阶段打点
//! （`build_snapshot` 内部）在 runtime 层，而 `#[global_allocator]`
//! 只能由最终二进制安装——两边引用同一份静态变量，才能量到同一笔账。
//!
//! 分配路径上只多两次原子加减；发布构建里没有任何调用点，链接期被裁掉。

use std::sync::atomic::{AtomicUsize, Ordering};

pub static CUR: AtomicUsize = AtomicUsize::new(0);
pub static PEAK: AtomicUsize = AtomicUsize::new(0);

pub fn cur() -> usize {
    CUR.load(Ordering::Relaxed)
}

pub fn peak() -> usize {
    PEAK.load(Ordering::Relaxed)
}

pub fn mark(label: &str) {
    println!(
        "  {label:<28} 在用 {:>7.1} MB   峰值 {:>7.1} MB",
        cur() as f64 / 1048576.0,
        peak() as f64 / 1048576.0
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
