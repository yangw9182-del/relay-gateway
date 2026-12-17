//! §4.246：网关同时持有的请求体字节预算（移植 magpie `internal/gateway/body_room.go`）。
//!
//! 单请求上限（本仓库 `MAX_PAYLOAD = 8 MiB`）管不住**总和**：每个体在请求被服务期间一直被
//! 持有，还会被放大若干倍——模型名重写、翻译成 Chat、插件里的一行 base64。上游 magpie 在
//! 2 GiB 服务器上被 Codex 那些 ~45 MiB 的回合并排/接续顶到 Go 堆 ~500 MiB、插件宿主 ~500 MiB
//! 进 swap（#4004）。
//!
//! 这里的规则与上游一致：一个 `BODY_ROOM_FREE`（1 MiB）以上的体按自身大小占房，直到它的请求
//! 结束；房间不够就先来先等，最多 `BODY_ROOM_WAIT_MS`（100 秒），等到超时就回 503 且**不请求
//! 上游**；比整个房间还大的体在没人占房时独占放行；小体（agent 的普通回合）不计量。
//!
//! 房间大小是「本机内存的三十二分之一」，下限 `BODY_ROOM_FLOOR`（64 MiB）；内存大小未知时
//! **不设上限**——不知道限量不等于限量很小。

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use tokio::sync::oneshot;

/// 从多大开始占房；更小的体直接过。
pub const BODY_ROOM_FREE: u64 = 1 << 20;

/// 等房最多等这么久，超时回 503。
pub const BODY_ROOM_WAIT_MS: u64 = 100 * 1000;

/// 无论机器多小，房间至少这么大。
pub const BODY_ROOM_FLOOR: u64 = 64 << 20;

/// 房间大小：已知内存总量的三十二分之一，且不低于 [`BODY_ROOM_FLOOR`]。
///
/// 返回 `(0, "")` 表示「不知道内存大小 → 不设上限」。第二个返回值是写进 503 文案里的
/// 依据说明。
pub fn room_size(total: Option<u64>) -> (u64, String) {
    let Some(total) = total.filter(|t| *t > 0) else {
        return (0, String::new());
    };
    let room = (total / 32).max(BODY_ROOM_FLOOR);
    (
        room,
        format!(
            "a thirty-second of {} MiB (the computer's memory)",
            total >> 20
        ),
    )
}

/// 本机内存总量（字节）。拿不到就 `None`（此时不设上限）。
pub fn mem_total() -> Option<u64> {
    #[cfg(windows)]
    {
        // 直接声明 Win32 的结构体与入口，不额外引入 windows-sys 依赖（Cargo.lock 不动）。
        #[repr(C)]
        struct MemoryStatusEx {
            dw_length: u32,
            dw_memory_load: u32,
            ull_total_phys: u64,
            ull_avail_phys: u64,
            ull_total_page_file: u64,
            ull_avail_page_file: u64,
            ull_total_virtual: u64,
            ull_avail_virtual: u64,
            ull_avail_extended_virtual: u64,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
        }
        // 结构体全零是合法的初值：只需先写好 dw_length。
        let mut st: MemoryStatusEx = unsafe { std::mem::zeroed() };
        st.dw_length = std::mem::size_of::<MemoryStatusEx>() as u32;
        let ok = unsafe { GlobalMemoryStatusEx(&mut st) };
        if ok == 0 {
            None
        } else {
            Some(st.ull_total_phys)
        }
    }
    #[cfg(unix)]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
                return Some(kb.saturating_mul(1024));
            }
        }
        None
    }
    #[cfg(not(any(windows, unix)))]
    {
        None
    }
}

/// 等了 [`BODY_ROOM_WAIT_MS`] 仍没等到房时的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyFull {
    /// 本请求想要的字节数。
    pub n: u64,
    /// 拒绝那一刻别人占着的字节数。
    pub held: u64,
    /// 房间总量。
    pub room: u64,
    /// 房间大小的依据说明。
    pub why: String,
    /// 实际等了多久（毫秒）。
    pub waited_ms: u64,
}

impl std::fmt::Display for BodyFull {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "magpie is serving {} MiB of request bodies at once, as much as it holds ({} MiB, {}), \
             and none of them ended within {} to make room for this {} MiB one; the provider was not asked",
            self.held >> 20,
            self.room >> 20,
            self.why,
            dur(self.waited_ms),
            self.n >> 20
        )
    }
}

impl std::error::Error for BodyFull {}

/// Go 的 `time.Duration.String()` 常见形态：`1m40s` / `12s` / `50ms`。
fn dur(ms: u64) -> String {
    if ms >= 1000 {
        let secs = ms / 1000;
        if secs >= 60 {
            format!("{}m{}s", secs / 60, secs % 60)
        } else {
            format!("{secs}s")
        }
    } else {
        format!("{ms}ms")
    }
}

struct Waiter {
    id: u64,
    n: u64,
    tx: oneshot::Sender<()>,
    admitted: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    /// 房间总量；0 表示不设上限。
    room: u64,
    why: String,
    sized: bool,
    held: u64,
    /// 每个请求占了多少，按请求 id 记，于是同一个请求读两次体只算一次（更大时补差额）。
    by: HashMap<u64, u64>,
    queue: VecDeque<Waiter>,
}

/// 全网关共享的请求体房间。挂在 `App` 上，构造一次。
pub struct BodyRoom {
    inner: Mutex<Inner>,
    /// 等房上限（毫秒）。生产用 [`BODY_ROOM_WAIT_MS`]，测试可以调小。
    wait_ms: u64,
}

impl Default for BodyRoom {
    fn default() -> Self {
        Self::new()
    }
}

impl BodyRoom {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
            wait_ms: BODY_ROOM_WAIT_MS,
        }
    }

    /// 测试用：指定一个更短的等房上限。
    pub fn with_wait_ms(wait_ms: u64) -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
            wait_ms,
        }
    }

    /// 当前占着的字节数。
    pub fn held(&self) -> u64 {
        self.inner.lock().held
    }

    /// 当前等房的人数。
    pub fn queued(&self) -> usize {
        self.inner.lock().queue.len()
    }

    /// 已经量过房间大小了吗（第一次 `take` 时才去问内存）。
    pub fn sized(&self) -> bool {
        self.inner.lock().sized
    }

    /// 为请求 `id` 占 `n` 字节，等不到就返回 [`BodyFull`]。
    ///
    /// 返回 `Ok(None)` 表示这次不需要记账（体很小 / 内存未知 / 本请求已经占过了）。
    /// 返回 `Ok(Some(guard))` 时，`guard` 一被丢弃就把房间还回去。
    pub async fn take(
        self: &Arc<Self>,
        id: u64,
        n: u64,
    ) -> Result<Option<BodyRoomGuard>, BodyFull> {
        if n < BODY_ROOM_FREE {
            return Ok(None);
        }
        let (tx, rx) = oneshot::channel();
        let admitted = Arc::new(AtomicBool::new(false));
        let (room, held) = {
            let mut g = self.inner.lock();
            if !g.sized {
                g.sized = true;
                let (room, why) = room_size(mem_total());
                g.room = room;
                g.why = why;
            }
            if g.room == 0 {
                // 不知道机器多大就不设上限：限量未知不等于限量很小。
                return Ok(None);
            }
            if let Some(h) = g.by.get(&id).copied() {
                // 同一个请求第二次读体（比如压缩过的）：只补差额。
                if n > h {
                    g.held += n - h;
                    g.by.insert(id, n);
                }
                return Ok(None);
            }
            g.queue.push_back(Waiter {
                id,
                n,
                tx,
                admitted: admitted.clone(),
            });
            let_in(&mut g);
            (g.room, g.held)
        };
        if admitted.load(Ordering::SeqCst) {
            return Ok(Some(BodyRoomGuard {
                room: self.clone(),
                id,
            }));
        }
        tracing::info!(
            n_mib = n >> 20,
            held_mib = held >> 20,
            room_mib = room >> 20,
            "请求体在等房间：先来先等，最多 100 秒"
        );
        let waited = tokio::time::timeout(Duration::from_millis(self.wait_ms), rx).await;
        match waited {
            Ok(Ok(())) => Ok(Some(BodyRoomGuard {
                room: self.clone(),
                id,
            })),
            // 发送端被丢掉（不会发生，除非房间自己被丢了）：当作没放行处理。
            Ok(Err(_)) | Err(_) => {
                let mut g = self.inner.lock();
                if admitted.load(Ordering::SeqCst) {
                    // 放弃的那一刻被放行了：它已经占着房，guard 会还回去。
                    return Ok(Some(BodyRoomGuard {
                        room: self.clone(),
                        id,
                    }));
                }
                g.queue.retain(|w| w.id != id);
                // 前面走掉的那个可能让后面的人进去。
                let_in(&mut g);
                Err(BodyFull {
                    n,
                    held: g.held,
                    room: g.room,
                    why: g.why.clone(),
                    waited_ms: self.wait_ms,
                })
            }
        }
    }

    /// 把 `id` 占的房还回去。
    fn give(&self, id: u64) {
        let mut g = self.inner.lock();
        if let Some(h) = g.by.remove(&id) {
            g.held = g.held.saturating_sub(h);
        }
        let_in(&mut g);
    }
}

/// `take` 成功后拿到的凭据：丢掉就还房。
pub struct BodyRoomGuard {
    room: Arc<BodyRoom>,
    id: u64,
}

impl std::fmt::Debug for BodyRoomGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BodyRoomGuard")
            .field("id", &self.id)
            .finish()
    }
}

impl Drop for BodyRoomGuard {
    fn drop(&mut self) {
        self.room.give(self.id);
    }
}

/// 按顺序放行队伍里放得下的：比整个房间还大的，在没人占房时也放。
fn let_in(g: &mut Inner) {
    while let Some(w) = g.queue.front() {
        if g.held > 0 && g.held + w.n > g.room {
            return;
        }
        let w = g.queue.pop_front().expect("front 刚看过");
        g.held += w.n;
        g.by.insert(w.id, w.n);
        w.admitted.store(true, Ordering::SeqCst);
        let _ = w.tx.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    /// 一个测试房间。等房上限给得足够大：这些测试靠 `drop` 推进队列，不靠超时，
    /// 而 CI 负载高时 50 ms 的预算会在 `wait_queued` 轮询期间就用光（见
    /// `a_small_body_does_not_pass_the_big_one_waiting_before_it` 的注释）。
    fn room_of(room: u64) -> Arc<BodyRoom> {
        room_waiting(room, 60_000)
    }

    /// 只把超时测短的那个测试用的房间：50 ms 一到就该拒。
    fn room_of_impatient(room: u64) -> Arc<BodyRoom> {
        room_waiting(room, 50)
    }

    fn room_waiting(room: u64, wait_ms: u64) -> Arc<BodyRoom> {
        let b = BodyRoom::with_wait_ms(wait_ms);
        {
            let mut g = b.inner.lock();
            g.sized = true;
            g.room = room;
            g.why = "test".into();
        }
        Arc::new(b)
    }

    async fn wait_queued(b: &Arc<BodyRoom>, n: usize) {
        for _ in 0..2000 {
            if b.queued() == n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("queue = {}, want {}", b.queued(), n);
    }

    #[test]
    fn an_unknown_machine_has_no_bound() {
        assert_eq!(room_size(None), (0, String::new()));
        assert_eq!(room_size(Some(0)), (0, String::new()));
    }

    #[test]
    fn the_room_is_a_thirty_second_of_memory_with_a_floor() {
        // 2 GiB → 64 MiB（正好等于下限）。
        let (room, why) = room_size(Some(2 << 30));
        assert_eq!(room, 64 * MIB);
        assert!(why.contains("2048 MiB"), "why = {why}");
        // 16 GiB → 512 MiB。
        assert_eq!(room_size(Some(16 << 30)).0, 512 * MIB);
        // 1 GiB → 32 MiB 低于下限，取 64 MiB。
        assert_eq!(room_size(Some(1 << 30)).0, BODY_ROOM_FLOOR);
    }

    #[test]
    fn a_body_under_a_mebibyte_takes_nothing() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let b = room_of(64 * MIB);
            let g = b.take(1, BODY_ROOM_FREE - 1).await.unwrap();
            assert!(g.is_none());
            assert_eq!(b.held(), 0);
        });
    }

    #[test]
    fn bodies_that_fit_are_let_in_and_given_back() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let b = room_of(100 * MIB);
            let g1 = b.take(1, 45 * MIB).await.unwrap();
            let g2 = b.take(2, 45 * MIB).await.unwrap();
            assert!(g1.is_some() && g2.is_some());
            assert_eq!(b.held(), 90 * MIB);
            drop(g1);
            assert_eq!(b.held(), 45 * MIB);
            drop(g2);
            assert_eq!(b.held(), 0);
        });
    }

    #[test]
    fn a_third_body_waits_for_one_to_end() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let b = room_of(100 * MIB);
            let g1 = b.take(1, 45 * MIB).await.unwrap().unwrap();
            let g2 = b.take(2, 45 * MIB).await.unwrap().unwrap();
            let b3 = b.clone();
            // 任务返回 Guard：它一直占到任务结果被丢掉为止。
            let third = tokio::spawn(async move { b3.take(3, 45 * MIB).await });
            wait_queued(&b, 1).await;
            assert!(!third.is_finished(), "第三个 45 MiB 不该挤进 100 MiB");
            drop(g1);
            let g3 = third.await.unwrap().unwrap().unwrap();
            assert_eq!(b.held(), 90 * MIB);
            drop(g2);
            assert_eq!(b.held(), 45 * MIB);
            drop(g3);
            assert_eq!(b.held(), 0);
        });
    }

    #[test]
    fn a_body_bigger_than_the_room_runs_alone() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let b = room_of(64 * MIB);
            let small = b.take(1, 2 * MIB).await.unwrap().unwrap();
            let b2 = b.clone();
            let big = tokio::spawn(async move { b2.take(2, 200 * MIB).await });
            wait_queued(&b, 1).await;
            drop(small);
            let big = big.await.unwrap().unwrap().unwrap();
            assert_eq!(b.held(), 200 * MIB);
            drop(big);
            assert_eq!(b.held(), 0);
        });
    }

    #[test]
    fn a_small_body_does_not_pass_the_big_one_waiting_before_it() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            // 房间 64 MiB：先来的 40 MiB 占着，后面 40 MiB 进不来，只能等。
            // `room_of` 的超时给得很大，因为这里靠 `drop(first)` 推进队列；超时只
            // 会让本该被放行的 `big` 拿到 503，与队列规则无关。
            let b = room_of(64 * MIB);
            let first = b.take(1, 40 * MIB).await.unwrap().unwrap();
            let b2 = b.clone();
            let big = tokio::spawn(async move { b2.take(2, 40 * MIB).await });
            wait_queued(&b, 1).await;
            let b3 = b.clone();
            let later = tokio::spawn(async move { b3.take(3, 2 * MIB).await });
            wait_queued(&b, 2).await;
            tokio::time::sleep(Duration::from_millis(20)).await;
            assert!(!later.is_finished(), "2 MiB 不该插到等在前面的 40 MiB 之前");
            drop(first);
            let big = big.await.unwrap().unwrap().unwrap();
            let later = later.await.unwrap().unwrap().unwrap();
            assert_eq!(b.held(), 42 * MIB);
            drop(big);
            drop(later);
            assert_eq!(b.held(), 0);
        });
    }

    #[test]
    fn a_body_that_waits_the_whole_time_is_refused() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let b = room_of_impatient(64 * MIB);
            let _held = b.take(1, 60 * MIB).await.unwrap().unwrap();
            let err = b.take(2, 30 * MIB).await.unwrap_err();
            let text = err.to_string();
            assert!(text.contains("60 MiB"), "文案应说明别人占了多少：{text}");
            assert!(
                text.contains("the provider was not asked"),
                "文案应说明没请求上游：{text}"
            );
            // 被拒的那个离开队伍，且没占房。
            assert_eq!(b.queued(), 0);
            assert_eq!(b.held(), 60 * MIB);
        });
    }

    #[test]
    fn one_request_reading_twice_takes_its_room_once() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let b = room_of(64 * MIB);
            let g = b.take(1, 40 * MIB).await.unwrap().unwrap();
            // 第二次读同一个体：已经占过了，不重复记账。
            assert!(b.take(1, 40 * MIB).await.unwrap().is_none());
            assert_eq!(b.held(), 40 * MIB);
            // 第二次读到的体更大（压缩过的）：只补差额。
            assert!(b.take(1, 50 * MIB).await.unwrap().is_none());
            assert_eq!(b.held(), 50 * MIB);
            drop(g);
            assert_eq!(b.held(), 0);
        });
    }

    #[test]
    fn an_unknown_room_lets_everything_through() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let b = room_of(0);
            let g = b.take(1, 400 * MIB).await.unwrap();
            assert!(g.is_none());
            assert_eq!(b.held(), 0);
        });
    }

    #[test]
    fn the_room_is_measured_once() {
        let b = Arc::new(BodyRoom::new());
        assert!(!b.sized());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            // 小体不触发测量（与上游一致：只有大到要占房才去问内存）。
            let _ = b.take(1, 1).await;
            assert!(!b.sized());
            let _ = b.take(2, 2 * MIB).await;
            assert!(b.sized());
        });
    }

    #[test]
    fn a_duration_reads_like_go() {
        assert_eq!(dur(50), "50ms");
        assert_eq!(dur(12_000), "12s");
        assert_eq!(dur(100_000), "1m40s");
    }
}
