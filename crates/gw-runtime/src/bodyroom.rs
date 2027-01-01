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
//!
//! v0.2.636：`let_in` 的排队阻塞判据 `g.held > 0 && g.held.saturating_add(w.n) > g.room`
//! 抽成纯函数 `v636_let_in_blocked(held, n, room)`（全 u64 域逐位一致，含饱和边界）；单测 17 → 18。
//!
//! v0.2.642：`room_size` 的房间下限夹紧 `(total / 32).max(BODY_ROOM_FLOOR)` 抽成纯函数
//! `v642_room_from_total(total: u64) -> u64`（全 u64 域逐值一致，含下限/极值边界）；单测 18 → 19。
//!
//! v0.2.644：`take` 同一请求二次读体的补差额判定与饱和累加 `if n > h { held = held.saturating_add(n - h) }`
//! 抽成纯函数 `v644_held_growth_or_none(held: u64, old_n: u64, new_n: u64) -> Option<u64>`
//! （全 u64 域逐值一致，含 n <= h 不补、n - h 不下溢、held 加法饱和到 u64::MAX）；单测 19 → 20。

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
/// v0.2.642：由已知内存总量（字节，> 0）算房间大小（纯函数，`room_size` 内联
/// `(total / 32).max(BODY_ROOM_FLOOR)`）。
///
/// 与旧内联式全 u64 域逐值一致：
/// - `total / 32 <= BODY_ROOM_FLOOR`（含 `total < 32` 时商为 0）→ `BODY_ROOM_FLOOR`（64 MiB）；
/// - `total / 32 > BODY_ROOM_FLOOR` → `total / 32`（整除向下取整，无饱和/无溢出/无 panic）；
/// - 边界：`total = 2_147_483_680`（64 MiB * 32）商恰等下限 → 64 MiB；
///   `total = 2_147_483_711` 商 = 67_108_864 仍 = 下限；`total = 2_147_483_712` 商 = 67_108_865。
///   调用方 `room_size` 已先滤掉 `total == 0`/`None`（返回 (0, "")）。
fn v642_room_from_total(total: u64) -> u64 {
    (total / 32).max(BODY_ROOM_FLOOR)
}

pub fn room_size(total: Option<u64>) -> (u64, String) {
    let Some(total) = total.filter(|t| *t > 0) else {
        return (0, String::new());
    };
    // v0.2.642：三十二分之一并夹紧下限改走纯函数 v642_room_from_total（逐值一致）。
    let room = v642_room_from_total(total);
    (
        room,
        format!(
            "a thirty-second of {} MiB (the computer's memory)",
            total >> 20
        ),
    )
}

/// v0.2.660：`take` 开头「体太小不占房」的判定抽成纯函数（原内联 `n < BODY_ROOM_FREE`）。
///
/// 与旧内联式全 u64 域逐位一致：
/// - `n < BODY_ROOM_FREE`（1 MiB = 1_048_576，含 0 / 1 / 1_048_575）→ `true`（直接 `Ok(None)` 不记账）；
/// - `n >= BODY_ROOM_FREE`（含恰等 1_048_576、`1 << 63`、`u64::MAX`）→ `false`（进入占房流程）。
/// 纯比较，无算术、无溢出、无 panic。
pub fn v660_body_skip_small(n: u64) -> bool {
    n < BODY_ROOM_FREE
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

/// v0.2.582：毫秒时长拆成 `(单位档, 数额)` 供 `dur` 渲染。
/// 枚举值：0 = 毫秒（<1000）、1 = 整秒（1000..60000）、2 = 分+秒（>=60000）。
/// 拆段与旧 `dur` 各分支逐一对应：`ms/1000` 秒 → `secs/60` 分 + `secs%60` 秒（不拆小时）。
fn v582_dur_parts(ms: u64) -> (u8, u64, u64) {
    if ms >= 1000 {
        let secs = ms / 1000;
        if secs >= 60 {
            (2, secs / 60, secs % 60)
        } else {
            (1, secs, 0)
        }
    } else {
        (0, ms, 0)
    }
}

/// Go 的 `time.Duration.String()` 常见形态：`1m40s` / `12s` / `50ms`。
/// v0.2.582：拆段改走 `v582_dur_parts`（输出逐字节不变）。
fn dur(ms: u64) -> String {
    let (kind, a, b) = v582_dur_parts(ms);
    match kind {
        2 => format!("{a}m{b}s"),
        1 => format!("{a}s"),
        _ => format!("{a}ms"),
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
        // v0.2.660：小体直过判定改走纯函数 v660_body_skip_small（逐位一致）。
        if v660_body_skip_small(n) {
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
                // v0.2.644：补差额判定与饱和累加改走纯函数 v644_held_growth_or_none（逐值一致）。
                if let Some(next_held) = v644_held_growth_or_none(g.held, h, n) {
                    // v0.2.520：极端体长下占用值饱和累加，避免回绕/panic。
                    g.held = next_held;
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

/// v0.2.636：`let_in` 的排队阻塞判据（纯函数，旧内联式
/// `held > 0 && held.saturating_add(n) > room`）。
///
/// 全 u64 域与旧内联式逐位一致：
/// - `held == 0` → 恒 `false`（没人占房时，即使 `n` 比整个房间还大也独占放行）；
/// - `held > 0` 且 `held.saturating_add(n) > room`（含加法饱和到 `u64::MAX`）→ `true`（排队等）；
/// - `held > 0` 且 `held.saturating_add(n) <= room`（恰等房间总量也算放得下）→ `false`。
/// 饱和加不会溢出/回绕/panic，无非有限值路径。
fn v636_let_in_blocked(held: u64, n: u64, room: u64) -> bool {
    held > 0 && held.saturating_add(n) > room
}

/// v0.2.644：同一请求第二次读体时，占用值的增量（纯函数，`take` 内联
/// `if n > h { g.held = g.held.saturating_add(n - h); g.by.insert(id, n); }` 的命中判定与饱和加）。
///
/// 全 u64 域与旧内联式逐值一致：
/// - `new_n > old_n` → `Some(held.saturating_add(new_n - old_n))`（`new_n - old_n >= 1` 不下溢；
///   加法饱和到 `u64::MAX`，不溢出/不回绕/不 panic）；
/// - `new_n <= old_n`（含相等）→ `None`（旧写法整段跳过：不补差额、不改写 `by` 表与 `n`）。
/// 无非有限值路径；调用方只在 `Some` 时写回 `g.held` 并更新 `g.by`。
fn v644_held_growth_or_none(held: u64, old_n: u64, new_n: u64) -> Option<u64> {
    if new_n > old_n {
        Some(held.saturating_add(new_n - old_n))
    } else {
        None
    }
}

/// 按顺序放行队伍里放得下的：比整个房间还大的，在没人占房时也放。
fn let_in(g: &mut Inner) {
    while let Some(w) = g.queue.front() {
        // v0.2.520：饱和加法避免 held + n 在极端尺寸下溢出。
        // v0.2.636：阻塞判据改走纯函数 v636_let_in_blocked（逐位一致）。
        if v636_let_in_blocked(g.held, w.n, g.room) {
            return;
        }
        let w = g.queue.pop_front().expect("front 刚看过");
        g.held = g.held.saturating_add(w.n);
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
    // ---- §4.405：bodyroom.rs 三个纯测试：BodyFull 文案与 dur 各档位、room_size 非整 MiB 取整与下限；默认 wait_ms/常量、BodyRoomGuard Debug、直接 let_in 的超大独占与队列阻塞顺序、give 未知 id 与已释放 id 不扣减不下溢；take 同 id 补差额/更小不缩、wait_ms=0 即时超时移除队列且不占房、首次测量只由大体积触发 ----

    #[test]
    fn body_full_display_dur_boundaries_and_room_size_rounding_edges() {
        assert_eq!(dur(0), "0ms");
        assert_eq!(dur(950), "950ms");
        assert_eq!(dur(999), "999ms");
        assert_eq!(dur(1000), "1s");
        assert_eq!(dur(1999), "1s");
        assert_eq!(dur(59_999), "59s");
        assert_eq!(dur(60_000), "1m0s");
        assert_eq!(dur(61_500), "1m1s");
        assert_eq!(dur(100_000), "1m40s");
        assert_eq!(dur(3_600_000), "60m0s");
        assert_eq!(BODY_ROOM_FREE, MIB);
        assert_eq!(BODY_ROOM_WAIT_MS, 100_000);
        assert_eq!(BODY_ROOM_FLOOR, 64 * MIB);

        let e = BodyFull {
            n: 200 * MIB,
            held: 60 * MIB,
            room: 64 * MIB,
            why: "test".into(),
            waited_ms: 100_000,
        };
        assert_eq!(e.clone(), e);
        let _: &dyn std::error::Error = &e;
        assert_eq!(
            e.to_string(),
            "magpie is serving 60 MiB of request bodies at once, as much as it holds (64 MiB, test), and none of them ended within 1m40s to make room for this 200 MiB one; the provider was not asked"
        );
        // MiB 截断向下取整：不足 1 MiB 的请求与占用于文案里都显示 0 MiB；空 why 保留括号里的空位。
        let e0 = BodyFull {
            n: MIB - 1,
            held: 0,
            room: 0,
            why: String::new(),
            waited_ms: 0,
        };
        assert_eq!(
            e0.to_string(),
            "magpie is serving 0 MiB of request bodies at once, as much as it holds (0 MiB, ), and none of them ended within 0ms to make room for this 0 MiB one; the provider was not asked"
        );

        // room_size：下限 64 MiB 永远生效；why 用 total >> 20 的整 MiB。
        assert_eq!(room_size(Some(1)).0, BODY_ROOM_FLOOR);
        assert_eq!(
            room_size(Some(1)).1,
            "a thirty-second of 0 MiB (the computer's memory)"
        );
        assert_eq!(room_size(Some(96 * MIB)).0, BODY_ROOM_FLOOR);
        assert_eq!(
            room_size(Some(96 * MIB)).1,
            "a thirty-second of 96 MiB (the computer's memory)"
        );
        // 恰好 32 * 64 MiB：total/32 就是下限；少 1 字节仍被下限托住。
        let base = 32 * BODY_ROOM_FLOOR;
        assert_eq!(room_size(Some(base)).0, BODY_ROOM_FLOOR);
        assert_eq!(room_size(Some(base - 1)).0, BODY_ROOM_FLOOR);
        // 16 GiB + 1 MiB - 1：除法向下取整多出 32767 字节，why 的 MiB 仍为 16384。
        let total = 16 * (1 << 30) + MIB - 1;
        assert_eq!(room_size(Some(total)).0, 512 * MIB + (MIB - 1) / 32);
        assert_eq!(
            room_size(Some(total)).1,
            "a thirty-second of 16384 MiB (the computer's memory)"
        );
        // 0 与 None 都表示未知，不带上限说明。
        assert_eq!(room_size(Some(0)), (0, String::new()));
        assert_eq!(room_size(None), (0, String::new()));
    }

    #[test]
    fn body_room_defaults_helpers_and_let_in_direct_edges() {
        // Default 走 new()：等房上限等于常量；with_wait_ms 原样保存。新房间尚未测量，占用与队列为空。
        let d = BodyRoom::default();
        assert_eq!(d.wait_ms, BODY_ROOM_WAIT_MS);
        assert_eq!(BodyRoom::with_wait_ms(7).wait_ms, 7);
        assert_eq!(BodyRoom::with_wait_ms(0).wait_ms, 0);
        assert!(!d.sized());
        assert_eq!(d.held(), 0);
        assert_eq!(d.queued(), 0);

        // 直接灌队列让 let_in 一次放行多人：两人合起来正好等于房间，按 FIFO 全部放行并记账。
        let b = Arc::new(BodyRoom::with_wait_ms(1));
        {
            let mut g = b.inner.lock();
            g.room = 100 * MIB;
            let (tx1, mut rx1) = oneshot::channel();
            let a1 = Arc::new(AtomicBool::new(false));
            g.queue.push_back(Waiter {
                id: 1,
                n: 60 * MIB,
                tx: tx1,
                admitted: a1.clone(),
            });
            let (tx2, mut rx2) = oneshot::channel();
            let a2 = Arc::new(AtomicBool::new(false));
            g.queue.push_back(Waiter {
                id: 2,
                n: 40 * MIB,
                tx: tx2,
                admitted: a2.clone(),
            });
            let (tx3, mut rx3) = oneshot::channel();
            let a3 = Arc::new(AtomicBool::new(false));
            g.queue.push_back(Waiter {
                id: 3,
                n: MIB,
                tx: tx3,
                admitted: a3.clone(),
            });
            let_in(&mut g);
            assert_eq!(g.held, 100 * MIB);
            assert_eq!(g.by.len(), 2);
            assert_eq!(g.by.get(&1), Some(&(60 * MIB)));
            assert_eq!(g.by.get(&2), Some(&(40 * MIB)));
            assert!(a1.load(Ordering::SeqCst) && a2.load(Ordering::SeqCst));
            assert!(!a3.load(Ordering::SeqCst));
            assert_eq!(g.queue.len(), 1);
            assert_eq!(g.queue.front().map(|w| w.id), Some(3));
            assert!(rx1.try_recv().is_ok());
            assert!(rx2.try_recv().is_ok());
            assert!(rx3.try_recv().is_err());
        }

        // 比整个房间还大的体在没人占房时独占放行；它占着时后面连小体也进不来。
        let b2 = Arc::new(BodyRoom::with_wait_ms(1));
        let a2;
        let mut rx2;
        {
            let mut g = b2.inner.lock();
            g.room = 64 * MIB;
            let (tx1, mut rx1) = oneshot::channel();
            let a1 = Arc::new(AtomicBool::new(false));
            g.queue.push_back(Waiter {
                id: 10,
                n: 200 * MIB,
                tx: tx1,
                admitted: a1.clone(),
            });
            let (tx2, rx2b) = oneshot::channel();
            a2 = Arc::new(AtomicBool::new(false));
            g.queue.push_back(Waiter {
                id: 11,
                n: MIB,
                tx: tx2,
                admitted: a2.clone(),
            });
            rx2 = rx2b;
            let_in(&mut g);
            assert_eq!(g.held, 200 * MIB);
            assert_eq!(g.by.len(), 1);
            assert_eq!(g.by.get(&10), Some(&(200 * MIB)));
            assert!(a1.load(Ordering::SeqCst) && !a2.load(Ordering::SeqCst));
            assert_eq!(g.queue.len(), 1);
            assert!(rx1.try_recv().is_ok());
            assert!(rx2.try_recv().is_err());
        }
        // give 未知 id 不动账，也不会把进不来的队列成员放进去；give 已释放 id 只清 map 不动 held。
        b2.give(999);
        assert_eq!(b2.held(), 200 * MIB);
        assert_eq!(b2.queued(), 1);
        b2.give(10);
        assert_eq!(b2.held(), MIB);
        assert_eq!(b2.queued(), 0);
        assert!(a2.load(Ordering::SeqCst));
        assert!(rx2.try_recv().is_ok());
        b2.give(10);
        assert_eq!(b2.held(), MIB);
        b2.give(11);
        assert_eq!(b2.held(), 0);

        // BodyRoomGuard 的 Debug 只写 id。
        let other = Arc::new(BodyRoom::with_wait_ms(3));
        let guard = BodyRoomGuard {
            room: other.clone(),
            id: 42,
        };
        assert_eq!(format!("{guard:?}"), "BodyRoomGuard { id: 42 }");
        drop(guard);
        assert_eq!(other.held(), 0);
        assert_eq!(other.queued(), 0);
    }

    #[test]
    fn body_room_take_zero_wait_timeout_same_id_and_first_measure_edges() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            // 同一 id 已占 40 MiB：小于 FREE 的第二次读直接早退；更小或相等的重读不缩账；更大只补差额。
            let b = room_of(64 * MIB);
            let g = b.take(1, 40 * MIB).await.unwrap().unwrap();
            assert!(b.take(1, BODY_ROOM_FREE - 1).await.unwrap().is_none());
            assert_eq!(b.held(), 40 * MIB);
            assert!(b.take(1, 20 * MIB).await.unwrap().is_none());
            assert_eq!(b.held(), 40 * MIB);
            assert!(b.take(1, 40 * MIB).await.unwrap().is_none());
            assert_eq!(b.held(), 40 * MIB);
            assert!(b.take(1, 55 * MIB).await.unwrap().is_none());
            assert_eq!(b.held(), 55 * MIB);
            drop(g);
            assert_eq!(b.held(), 0);
            // 重复归还同一个 id：map 里已经没有，不扣减不上溢/下溢。
            b.give(1);
            assert_eq!(b.held(), 0);
            b.give(2);
            assert_eq!(b.held(), 0);

            // wait_ms = 0：被挡住的 take 立即超时，队列清掉自己、不占房，现状写进 BodyFull。
            let z = room_waiting(64 * MIB, 0);
            let hold = z.take(2, 60 * MIB).await.unwrap().unwrap();
            let err = z.take(3, 30 * MIB).await.unwrap_err();
            assert_eq!(err.n, 30 * MIB);
            assert_eq!(err.held, 60 * MIB);
            assert_eq!(err.room, 64 * MIB);
            assert_eq!(err.why, "test");
            assert_eq!(err.waited_ms, 0);
            assert_eq!(z.queued(), 0);
            assert_eq!(z.held(), 60 * MIB);
            drop(hold);
            assert_eq!(z.held(), 0);

            // 全新房间：小体不触发测量；第一个 >= FREE 的体才测量一次（结果取决于本机内存，可能不设上限）。
            let n = Arc::new(BodyRoom::new());
            assert!(!n.sized());
            assert!(n.take(1, 0).await.unwrap().is_none());
            assert!(n.take(1, BODY_ROOM_FREE - 1).await.unwrap().is_none());
            assert!(!n.sized());
            assert_eq!(n.held(), 0);
            let g = n.take(2, BODY_ROOM_FREE).await.unwrap();
            assert!(n.sized());
            assert_eq!(n.queued(), 0);
            let want = if g.is_some() { BODY_ROOM_FREE } else { 0 };
            assert_eq!(n.held(), want);
            drop(g);
            assert_eq!(n.held(), 0);
            // 测过一次后 room 固定：之后无论多少请求都不再改 sized。
            let again = n.take(3, 2 * MIB).await.unwrap();
            assert!(n.sized());
            drop(again);
            assert_eq!(n.held(), 0);
        });
    }

    #[test]
    fn body_room_extreme_sizes_saturate_instead_of_overflow() {
        // v0.2.520：同一个 id 二次读体补差额时，held 接近 u64::MAX 不得回绕或 panic。
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let b = Arc::new(BodyRoom::with_wait_ms(1));
            {
                let mut g = b.inner.lock();
                g.sized = true;
                g.room = 64 * MIB;
                g.held = u64::MAX - 10 * MIB;
                g.by.insert(7, MIB);
            }
            // take 走「同一 id 已占、更大只补差额」分支：饱和到 u64::MAX，不回绕、不 panic。
            assert!(b.take(7, 20 * MIB).await.unwrap().is_none());
            assert_eq!(b.held(), u64::MAX);
            {
                let g = b.inner.lock();
                assert_eq!(g.by.get(&7), Some(&(20 * MIB)));
            }
            // held 为 u64::MAX 且有占用时，let_in 用饱和加法判断放不下，不溢出。
            let admitted = Arc::new(AtomicBool::new(false));
            let mut rx;
            {
                let mut g = b.inner.lock();
                g.queue.clear();
                let (tx, r) = oneshot::channel();
                rx = r;
                g.queue.push_back(Waiter {
                    id: 8,
                    n: MIB,
                    tx,
                    admitted: admitted.clone(),
                });
                let_in(&mut g);
                assert_eq!(g.held, u64::MAX);
                assert_eq!(g.queue.len(), 1);
                assert!(!admitted.load(Ordering::SeqCst));
                assert!(rx.try_recv().is_err());
            }
            // 没人占房时，超大 waiter 单独放行也会饱和到 u64::MAX。
            {
                let mut g = b.inner.lock();
                g.held = 0;
                g.queue.clear();
                let (tx, _r) = oneshot::channel();
                let admitted2 = Arc::new(AtomicBool::new(false));
                g.queue.push_back(Waiter {
                    id: 9,
                    n: u64::MAX,
                    tx,
                    admitted: admitted2.clone(),
                });
                let_in(&mut g);
                assert_eq!(g.held, u64::MAX);
                assert_eq!(g.by.get(&9), Some(&u64::MAX));
                assert!(admitted2.load(Ordering::SeqCst));
            }
            // 归还后不再卡死：扣掉 7 的 20 MiB 后仍为饱和值，再归还 9 归零。
            b.give(7);
            assert_eq!(b.held(), u64::MAX - 20 * MIB);
            b.give(9);
            assert_eq!(b.held(), 0);
        });
    }

    // ---- v0.2.582：dur 拆段纯函数 v582_dur_parts ----

    #[test]
    fn v582_dur_parts_matches_dur_and_guards_edges() {
        // 各档位拆段手算：
        // 0→(0,0,0)；999→(0,999,0)；1000→secs=1→(1,1,0)；
        // 1999→secs=1→(1,1,0)；59999→secs=59→(1,59,0)；
        // 60000→secs=60→(2,1,0)；61500→secs=61→(2,1,1)；
        // 100000→secs=100→(2,1,40)；3600000→secs=3600→(2,60,0)（不拆小时）。
        assert_eq!(v582_dur_parts(0), (0, 0, 0));
        assert_eq!(v582_dur_parts(999), (0, 999, 0));
        assert_eq!(v582_dur_parts(1000), (1, 1, 0));
        assert_eq!(v582_dur_parts(1999), (1, 1, 0));
        assert_eq!(v582_dur_parts(59_999), (1, 59, 0));
        assert_eq!(v582_dur_parts(60_000), (2, 1, 0));
        assert_eq!(v582_dur_parts(61_500), (2, 1, 1));
        assert_eq!(v582_dur_parts(100_000), (2, 1, 40));
        assert_eq!(v582_dur_parts(3_600_000), (2, 60, 0));
        // 与 dur 渲染串联结果逐字节一致。
        for ms in [0u64, 50, 950, 999, 1000, 1999, 12_000, 59_999, 60_000, 61_500, 100_000, 3_600_000] {
            let (k, a, b) = v582_dur_parts(ms);
            let rendered = match k {
                2 => format!("{a}m{b}s"),
                1 => format!("{a}s"),
                _ => format!("{a}ms"),
            };
            assert_eq!(rendered, dur(ms), "ms={ms}");
        }
        // u64::MAX：18446744073709551615 ms / 1000 = 18446744073709551 s；
        // 再 /60 = 307445734561825 分，%60 = 51 秒。
        assert_eq!(v582_dur_parts(u64::MAX), (2, 307_445_734_561_825, 51));
        // 分秒边界：59_999ms 仍属秒档；60_000ms 进分档；60_999ms → secs=60 → (2,1,0)。
        assert_eq!(v582_dur_parts(60_999), (2, 1, 0));
    }

    // ---- v0.2.636：let_in 排队阻塞判据纯函数 v636_let_in_blocked ----
    #[test]
    fn v636_let_in_blocked_branches_match_inline_and_edges() {
        use super::v636_let_in_blocked;

        // 常量核对：BODY_ROOM_FREE = 1 MiB = 1048576，BODY_ROOM_FLOOR = 64 MiB = 67108864。
        assert_eq!(BODY_ROOM_FREE, 1_048_576);
        assert_eq!(BODY_ROOM_FLOOR, 67_108_864);
        // held == 0：没人占房，多大的体都放行（false）。
        assert!(!v636_let_in_blocked(0, 0, 64 * MIB));
        assert!(!v636_let_in_blocked(0, 64 * MIB, 64 * MIB));
        assert!(!v636_let_in_blocked(0, 64 * MIB + 1, 64 * MIB));
        assert!(!v636_let_in_blocked(0, u64::MAX, 1));
        // held > 0：放得下（含恰好填满房间）→ false；放不下 → true。
        assert!(!v636_let_in_blocked(1, 1, 64 * MIB));
        assert!(!v636_let_in_blocked(60 * MIB, 4 * MIB, 64 * MIB));
        assert!(v636_let_in_blocked(60 * MIB, 4 * MIB + 1, 64 * MIB));
        assert!(v636_let_in_blocked(1, 64 * MIB, 64 * MIB));
        assert!(v636_let_in_blocked(1, u64::MAX, 64 * MIB));
        // u64 边界：held > 0 时加法饱和到 u64::MAX；room 为 u64::MAX 时饱和结果恰等 room → 不阻塞。
        assert_eq!(u64::MAX, 18_446_744_073_709_551_615);
        assert!(v636_let_in_blocked(u64::MAX, 1, u64::MAX - 1));
        assert!(!v636_let_in_blocked(u64::MAX, 1, u64::MAX));
        assert!(!v636_let_in_blocked(u64::MAX, u64::MAX, u64::MAX));
        assert!(v636_let_in_blocked(u64::MAX - 1, 2, u64::MAX - 1));
        // 逐对对照旧内联式。
        let helds = [0u64, 1, 2, 60 * MIB, u64::MAX - 1, u64::MAX];
        let ns = [0u64, 1, 4 * MIB, 64 * MIB, u64::MAX - 1, u64::MAX];
        let rooms = [1u64, 64 * MIB, u64::MAX - 1, u64::MAX];
        let mut cases = 0usize;
        for &h in &helds {
            for &n in &ns {
                for &r in &rooms {
                    let old = h > 0 && h.saturating_add(n) > r;
                    assert_eq!(
                        v636_let_in_blocked(h, n, r),
                        old,
                        "h={h} n={n} r={r}"
                    );
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 6 * 6 * 4);
    }

    // ---- v0.2.642：房间下限夹紧纯函数 v642_room_from_total ----
    #[test]
    fn v642_room_from_total_branches_match_inline_and_edges() {
        use super::v642_room_from_total;
        let floor = BODY_ROOM_FLOOR;
        // 常量核对：BODY_ROOM_FLOOR = 64 MiB = 67_108_864；floor * 32 = 2_147_483_648。
        assert_eq!(floor, 67_108_864);
        assert_eq!(floor, 64 * MIB);
        assert_eq!(floor * 32, 2_147_483_648);
        // 小总量：商 0 或远低于下限 → 恒为下限。
        assert_eq!(v642_room_from_total(1), floor);
        assert_eq!(v642_room_from_total(31), floor);
        assert_eq!(v642_room_from_total(32), floor);
        assert_eq!(v642_room_from_total(64), floor);
        assert_eq!(v642_room_from_total(1024), floor);
        assert_eq!(v642_room_from_total(floor), floor);
        // 下限边界：floor*32 - 1 / floor*32 / floor*32 + 31 → 商 = floor；+32 → floor + 1。
        assert_eq!(v642_room_from_total(floor * 32 - 1), floor);
        assert_eq!(v642_room_from_total(floor * 32), floor);
        assert_eq!(v642_room_from_total(floor * 32 + 31), floor);
        assert_eq!(v642_room_from_total(floor * 32 + 32), floor + 1);
        // 常见内存：1 GiB（商 33_554_432 低于下限 → 夹紧为 floor）/ 16 GiB / 128 GiB（向下取整，无舍入）。
        assert_eq!(v642_room_from_total(1u64 << 30), floor);
        assert_eq!(1u64 << 30, 33_554_432 * 32);
        assert_eq!(v642_room_from_total(16u64 << 30), 536_870_912);
        assert_eq!(v642_room_from_total(128u64 << 30), 4_294_967_296);
        // u64 极值：(2^64 - 1) / 32 = 576_460_752_303_423_487（余 15），不溢出。
        assert_eq!(u64::MAX, 18_446_744_073_709_551_615);
        assert_eq!(u64::MAX / 32, 576_460_752_303_423_487);
        assert_eq!(v642_room_from_total(u64::MAX), 576_460_752_303_423_487);
        assert_eq!(v642_room_from_total(u64::MAX - 15), 576_460_752_303_423_487);
        // 逐值对照旧内联式，并核对 room_size 入口（Some(0)/None 仍返回 (0, "")）。
        let totals = [
            0u64,
            1,
            31,
            32,
            33,
            63,
            64,
            1024,
            floor - 1,
            floor,
            floor * 32 - 1,
            floor * 32,
            floor * 32 + 31,
            floor * 32 + 32,
            1u64 << 30,
            16u64 << 30,
            128u64 << 30,
            u64::MAX - 15,
            u64::MAX,
        ];
        let mut cases = 0usize;
        for t in totals {
            let old = (t / 32).max(BODY_ROOM_FLOOR);
            assert_eq!(v642_room_from_total(t), old, "t={t}");
            cases += 1;
        }
        assert_eq!(cases, 19);
        assert_eq!(room_size(None), (0, String::new()));
        assert_eq!(room_size(Some(0)), (0, String::new()));
        assert_eq!(room_size(Some(1)).0, floor);
        assert_eq!(room_size(Some(16u64 << 30)).0, 536_870_912);
    }

    // ---- v0.2.644：同一请求二次读体补差额饱和加纯函数 v644_held_growth_or_none ----
    #[test]
    fn v644_held_growth_or_none_branches_match_inline_and_edges() {
        use super::v644_held_growth_or_none;
        // 手算：new_n <= old_n → None（旧写法 if n > h 整段跳过）。
        assert_eq!(v644_held_growth_or_none(100, 50, 50), None);
        assert_eq!(v644_held_growth_or_none(100, 50, 49), None);
        assert_eq!(v644_held_growth_or_none(0, 0, 0), None);
        assert_eq!(v644_held_growth_or_none(u64::MAX, u64::MAX, 1), None);
        assert_eq!(v644_held_growth_or_none(7, 10, 0), None);
        // new_n > old_n → Some(held + (new_n - old_n))，差恰为 1 也得补。
        assert_eq!(v644_held_growth_or_none(100, 50, 51), Some(101));
        assert_eq!(v644_held_growth_or_none(0, 0, 1), Some(1));
        assert_eq!(v644_held_growth_or_none(5, 10, 20), Some(15));
        assert_eq!(v644_held_growth_or_none(0, 0, 1_048_576), Some(1_048_576));
        // 64 MiB + (4 MiB - 1 MiB) = 64 MiB + 3 MiB = 67 MiB = 70_254_592（不是 64 MiB 本身）。
        assert_eq!(v644_held_growth_or_none(64 << 20, 1 << 20, 4 << 20), Some(70_254_592));
        assert_eq!(64 << 20, 67_108_864);
        assert_eq!(3 << 20, 3_145_728);
        assert_eq!(67 << 20, 70_254_592);
        // u64 边界（Python 大整数核对）：
        // held=M-5, old=10, new=20 → 差 10，M-5+10 饱和到 M。
        assert_eq!(u64::MAX, 18_446_744_073_709_551_615);
        assert_eq!(v644_held_growth_or_none(u64::MAX - 5, 10, 20), Some(u64::MAX));
        assert_eq!(v644_held_growth_or_none(u64::MAX - 5, 10, 11), Some(u64::MAX - 4));
        // held=M, old=0, new=1 → 饱和得 M；held=0, old=0, new=M → 差 M 恰得 M。
        assert_eq!(v644_held_growth_or_none(u64::MAX, 0, 1), Some(u64::MAX));
        assert_eq!(v644_held_growth_or_none(0, 0, u64::MAX), Some(u64::MAX));
        // old=M-1, new=M → 差 1，held=M-1 → 饱和到 M；held=M-2 → M-1。
        assert_eq!(v644_held_growth_or_none(u64::MAX - 1, u64::MAX - 1, u64::MAX), Some(u64::MAX));
        assert_eq!(v644_held_growth_or_none(u64::MAX - 2, u64::MAX - 1, u64::MAX), Some(u64::MAX - 1));
        // 逐组对照旧内联式：held 6 × old 6 × new 6 = 216 组。
        let helds = [0u64, 1, 100, 1u64 << 40, u64::MAX - 5, u64::MAX];
        let olds = [0u64, 1, 50, 100, u64::MAX - 1, u64::MAX];
        let news = [0u64, 1, 50, 100, u64::MAX - 1, u64::MAX];
        let mut cases = 0usize;
        let mut some_hits = 0usize;
        for held in helds {
            for old in olds {
                for new in news {
                    let old_res = if new > old {
                        Some(held.saturating_add(new - old))
                    } else {
                        None
                    };
                    let got = v644_held_growth_or_none(held, old, new);
                    assert_eq!(got, old_res, "held={held} old={old} new={new}");
                    if got.is_some() {
                        some_hits += 1;
                    }
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 216);
        // 手算 some 命中数：对每个 held（6 个），(old, new) 对中 new > old 的数量
        // 对 6 个升降序排列值是从 6 取 2 = 15 → 6 × 15 = 90。
        assert_eq!(some_hits, 90);
        // 重复调用稳定性：同输入 3 次一致。
        for _ in 0..3 {
            assert_eq!(v644_held_growth_or_none(u64::MAX - 5, 10, 20), Some(u64::MAX));
            assert_eq!(v644_held_growth_or_none(100, 50, 50), None);
        }
    }

    // ---------- v0.2.660：take 开头小体直过判定抽成纯函数 v660_body_skip_small ----------
    #[test]
    fn v660_body_skip_small_matches_inline_and_edges() {
        use super::{v660_body_skip_small, BODY_ROOM_FREE};
        // 常量核对：1 << 20 = 1_048_576（1 MiB）。
        assert_eq!(BODY_ROOM_FREE, 1_048_576);
        // 小于门槛一律跳过（含 0 / 1 / 门槛 - 1）。
        assert!(v660_body_skip_small(0));
        assert!(v660_body_skip_small(1));
        assert!(v660_body_skip_small(1_048_574));
        assert!(v660_body_skip_small(1_048_575));
        // 恰等门槛开始占房；更大值（含 1<<63、u64::MAX）均不跳过。
        assert!(!v660_body_skip_small(1_048_576));
        assert!(!v660_body_skip_small(1_048_577));
        assert!(!v660_body_skip_small(1u64 << 63));
        assert!(!v660_body_skip_small(u64::MAX));
        // 逐项对照旧内联式 `n < BODY_ROOM_FREE`。
        let mut skipped = 0usize;
        for n in [
            0u64,
            1,
            1024,
            1_048_575,
            1_048_576,
            1_048_577,
            1u64 << 20,
            1u64 << 63,
            u64::MAX - 1,
            u64::MAX,
        ] {
            let old = n < BODY_ROOM_FREE;
            assert_eq!(v660_body_skip_small(n), old, "n={n}");
            if old {
                skipped += 1;
            }
        }
        // Python 实算：10 个样本中 4 个跳过（0、1、1024、1_048_575）。
        assert_eq!(skipped, 4);
    }
}
