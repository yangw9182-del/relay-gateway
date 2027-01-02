//! perf_guard.rs — UI 热点保护纯逻辑库（v0.2.679，独立文件，暂不接线）。
//!
//! 设计约定：
//! - 仅依赖 `std`，不依赖 `egui` / `crate::paint` / `NativeApp`，可用 `rustc --test` 独立验证；
//! - 不触碰任何既有 `egui::Id`、不创建 `request_repaint`、不保存跨帧 UI 状态；
//!   所有缓存由调用方持有，并在数据版本 / 主题 / DPI 变化时显式失效；
//! - 提供四类可直接接线的小工具（与性能诊断报告 P0/P1 清单对应）：
//!   1. [`PgRect`] / [`pg_should_draw`]：概览卡片按视口裁剪（P0-2），只做保守求交，
//!      任何非法/非有限矩形一律返回 `true`（绝不误裁）；
//!   2. [`PgTextWidthCache`]：文本宽度测量缓存（P1-2），同一 `(字体键, 文本)` 只测一次，
//!      替代逐帧 `pt::tw` 的 `String` 分配 + 布局缓存查表；带容量上限，满了整表清空；
//!   3. [`pg_fit_prefix`]：与 `ui/ov.rs::fit_text` 语义逐字等价的二分截断（P1-2），
//!      把 O(n) 次测量降为 O(log n)，未截断时返回 `Cow::Borrowed` 零分配；
//!   4. [`PgMemo`] / [`PgEpoch`]：按数据版本 / 视口尺寸记忆化派生模型（P1-1），
//!      键不变时零重建。
//!
//! 接线提示（本轮不修改 `ui.rs`）：
//! - 在 `ui.rs` 的 `mod ov;` 附近加 `mod perf_guard;`；
//! - 卡片循环里：`if !perf_guard::pg_should_draw(clip.into(), card.into(), 2.0, 24.0) { continue; }`；
//! - 文本测量：把 `pt::tw(p, s, &font)` 换成 `pg_cache.width(key, s, |s| pt::tw(p, s, &font))`，
//!   并在 `theme::apply` / DPI 变化时 `pg_cache.invalidate()`。

#![allow(dead_code)]

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

/// 文本宽度缓存默认容量（约 8 屏满配概览的文本量，超出即整表清空，避免长会话无限增长）。
pub const PG_TEXT_WIDTH_CACHE_DEFAULT_CAP: usize = 4096;

/// 视口裁剪留白上限：防止传入极大 margin 造成坐标溢出。
const PG_MAX_MARGIN: f32 = 1.0e6;

// =====================================================================
// 1. 视口裁剪（P0-2）
// =====================================================================

/// 与 egui 无关的轻量矩形（f32），用于视口裁剪纯逻辑与单测。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PgRect {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl PgRect {
    pub const fn new(min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> Self {
        Self { min_x, min_y, max_x, max_y }
    }

    pub const fn from_min_size(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { min_x: x, min_y: y, max_x: x + w, max_y: y + h }
    }

    /// 合法矩形：四边有限且 `max >= min`（允许零宽/零高）。
    pub fn is_valid(self) -> bool {
        self.min_x.is_finite()
            && self.min_y.is_finite()
            && self.max_x.is_finite()
            && self.max_y.is_finite()
            && self.max_x >= self.min_x
            && self.max_y >= self.min_y
    }

    /// 四周外扩（非有限/负值按 0，过大值夹到 `PG_MAX_MARGIN`）。
    pub fn expand(self, margin_x: f32, margin_y: f32) -> Self {
        let mx = pg_sanitize_margin(margin_x);
        let my = pg_sanitize_margin(margin_y);
        Self { min_x: self.min_x - mx, min_y: self.min_y - my, max_x: self.max_x + mx, max_y: self.max_y + my }
    }

    /// 闭区间相交（贴边算相交，与 egui `Rect::intersects` 一致）。
    pub fn intersects(self, other: Self) -> bool {
        self.min_x <= other.max_x
            && other.min_x <= self.max_x
            && self.min_y <= other.max_y
            && other.min_y <= self.max_y
    }
}

fn pg_sanitize_margin(m: f32) -> f32 {
    if m.is_finite() {
        m.clamp(0.0, PG_MAX_MARGIN)
    } else {
        0.0
    }
}

/// 卡片是否与视口（外扩 `margin_x/margin_y`）相交。
///
/// 保守策略：`clip` 或 `card` 非法（NaN / Inf / 反向）时返回 `true`，宁可多画也不误裁。
/// `margin` 用于给悬停抬升（2px）与卡片阴影留边；负值按 0 处理。
pub fn pg_should_draw(clip: PgRect, card: PgRect, margin_x: f32, margin_y: f32) -> bool {
    if !clip.is_valid() || !card.is_valid() {
        return true;
    }
    clip.expand(margin_x, margin_y).intersects(card)
}

// =====================================================================
// 2. 字体键 + 文本宽度缓存（P1-2）
// =====================================================================

/// 字体键：字号按 `f32::to_bits` 归一化存储，避免浮点哈希/相等陷阱。
///
/// `bold` / `mono` 对应 crate 内 `pt::ui_font`（13.0 常规）与 `pt::mono_font` 等常见区分；
/// 若后续接入粗细多档，可把 `bold` 扩成 `u8` 权重档位（保持字段名可检索）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PgFontKey {
    px_bits: u32,
    bold: bool,
    mono: bool,
}

impl PgFontKey {
    /// `px` 非有限或负数一律归一为 `0.0`；`-0.0` 归一为 `+0.0`。
    pub fn new(px: f32, bold: bool, mono: bool) -> Self {
        let px = if px.is_finite() && px >= 0.0 { px + 0.0 } else { 0.0 };
        Self { px_bits: px.to_bits(), bold, mono }
    }

    pub fn px(self) -> f32 {
        f32::from_bits(self.px_bits)
    }

    pub fn bold(self) -> bool {
        self.bold
    }

    pub fn mono(self) -> bool {
        self.mono
    }
}

/// 文本宽度缓存：`字体键 -> (文本 -> 宽度 px)`。
///
/// - 命中：零分配（`HashMap::get(&str)` 直接借用查询），返回缓存宽度；
/// - 未命中：调用一次 `measure`，把非有限 / 负宽度归一为 `0.0` 后写入；
/// - 容量：`count >= cap` 时整表清空再写入（实现简单、最坏内存有界；偶发清空后下一帧重建）；
/// - 失效：主题 / DPI / 缩放变化后调用 [`PgTextWidthCache::invalidate`]。
#[derive(Debug)]
pub struct PgTextWidthCache {
    map: HashMap<PgFontKey, HashMap<String, f32>>,
    count: usize,
    cap: usize,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl Default for PgTextWidthCache {
    fn default() -> Self {
        Self::new()
    }
}

impl PgTextWidthCache {
    pub fn new() -> Self {
        Self::with_capacity(PG_TEXT_WIDTH_CACHE_DEFAULT_CAP)
    }

    /// `cap` 至少为 1。
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            map: HashMap::new(),
            count: 0,
            cap: cap.max(1),
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn capacity(&self) -> usize {
        self.cap
    }

    pub fn hits(&self) -> u64 {
        self.hits
    }

    pub fn misses(&self) -> u64 {
        self.misses
    }

    pub fn evictions(&self) -> u64 {
        self.evictions
    }

    /// 清空缓存内容（保留统计）。
    pub fn clear(&mut self) {
        self.map.clear();
        self.count = 0;
    }

    /// 清空缓存与命中统计（主题 / DPI / 缩放变化时调用）。
    pub fn invalidate(&mut self) {
        self.clear();
        self.hits = 0;
        self.misses = 0;
        self.evictions = 0;
    }

    /// 读取或测量 `text` 在 `key` 字体下的宽度。
    ///
    /// `measure` 返回 NaN / ±Inf / 负数时按 `0.0` 缓存（防止坏值污染布局）。
    pub fn width<F: FnOnce(&str) -> f32>(&mut self, key: PgFontKey, text: &str, measure: F) -> f32 {
        if let Some(w) = self.map.get(&key).and_then(|m| m.get(text)) {
            self.hits = self.hits.saturating_add(1);
            return *w;
        }
        self.misses = self.misses.saturating_add(1);
        let raw = measure(text);
        let w = if raw.is_finite() && raw >= 0.0 { raw + 0.0 } else { 0.0 };
        if self.count >= self.cap {
            self.map.clear();
            self.count = 0;
            self.evictions = self.evictions.saturating_add(1);
        }
        let entry = self.map.entry(key).or_default();
        if entry.insert(text.to_owned(), w).is_none() {
            self.count += 1;
        }
        w
    }

    /// 带宽度缓存的截断：测量闭包每次调用都经缓存。
    ///
    /// 返回值与 [`pg_fit_prefix`] 完全一致：放得下时 `Cow::Borrowed(text)`，否则
    /// `Cow::Owned(trim_end(前缀) + "…")`。
    pub fn fit_prefix_cow<'a, F>(
        &mut self,
        key: PgFontKey,
        text: &'a str,
        max_w: f32,
        mut measure: F,
    ) -> Cow<'a, str>
    where
        F: FnMut(&str) -> f32,
    {
        pg_fit_prefix(text, max_w, |s| self.width(key, s, &mut measure))
    }

    /// 同 [`PgTextWidthCache::fit_prefix_cow`]，直接返回 `String`（调用方需要自有串时用）。
    pub fn fit_prefix_string<F>(
        &mut self,
        key: PgFontKey,
        text: &str,
        max_w: f32,
        measure: F,
    ) -> String
    where
        F: FnMut(&str) -> f32,
    {
        self.fit_prefix_cow(key, text, max_w, measure).into_owned()
    }
}

// =====================================================================
// 3. 二分截断（与 ov::fit_text 语义等价，P1-2）
// =====================================================================

/// 构造 `text` 前 `keep_chars` 个字符（按 `boundaries` 字节边界）经 `trim_end` 后加省略号。
fn pg_ellipsis_candidate(text: &str, boundaries: &[usize], keep_chars: usize) -> String {
    let prefix = &text[..boundaries[keep_chars]];
    let trimmed = prefix.trim_end();
    let mut out = String::with_capacity(trimmed.len() + '…'.len_utf8());
    out.push_str(trimmed);
    out.push('…');
    out
}

/// 文本超宽时按字符从尾部截断并追加 `…`，输出与 `ui/ov.rs::fit_text` 逐字一致：
///
/// 参考语义（原实现）：
/// ```text
/// if measure(text) <= max_w { return text.to_string(); }
/// loop {
///     if s.is_empty() { return s; }
///     s.pop();
///     let cand = format!("{}…", s.trim_end());
///     if measure(&cand) <= max_w || s.chars().count() <= 1 { return cand; }
/// }
/// ```
/// 即：从保留 `n-1` 个字符向下逐字尝试，返回第一个满足 `measure(trim_end(prefix) + "…") <= max_w`
/// 的候选；若全部超宽，则返回保留 1 个字符的最小候选（原文 `s.chars().count() <= 1` 兜底，
/// 原文本仅 1 字符时兜底为 `"…"`）。`s.trim_end()` 使候选宽度随保留字符数单调不减，
/// 因此可用二分在 O(log n) 次测量内找到「满足预算的最大保留字符数」。
///
/// 返回值：
/// - 未超宽：`Cow::Borrowed(text)`（零分配）；
/// - 文本为空：`Cow::Borrowed("")`（即使 `max_w < 0` 或为 NaN）；
/// - 超宽：`Cow::Owned(...)`。
///
/// 说明：`max_w` 为 NaN 时所有 `<=` 比较为假，行为与原实现一致（走最小兜底候选）；
/// 该二分假定 `measure` 对前缀单调不减（真实字体排版满足）。
pub fn pg_fit_prefix<'a, F>(text: &'a str, max_w: f32, mut measure: F) -> Cow<'a, str>
where
    F: FnMut(&str) -> f32,
{
    if measure(text) <= max_w {
        return Cow::Borrowed(text);
    }
    if text.is_empty() {
        return Cow::Borrowed("");
    }
    // boundaries[k] = 第 k 个字符的字节起点；boundaries[n] = text.len()。
    let boundaries: Vec<usize> =
        text.char_indices().map(|(i, _)| i).chain(std::iter::once(text.len())).collect();
    let n = boundaries.len() - 1;
    // 原实现兜底：保留字符数 <= 1 时无条件返回候选。
    // n == 1 → pop 后 s 为空，候选为 "…"（keep=0）；
    // n >= 2 → 最小保留 1 个字符（keep=1）。
    let k_min = if n <= 1 { 0 } else { 1 };
    let mut best = k_min;
    let mut lo = k_min;
    let mut hi = n - 1;
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        let cand = pg_ellipsis_candidate(text, &boundaries, mid);
        if measure(&cand) <= max_w {
            best = mid;
            lo = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi = mid - 1;
        }
    }
    Cow::Owned(pg_ellipsis_candidate(text, &boundaries, best))
}

// =====================================================================
// 4. 派生模型记忆化（P1-1）
// =====================================================================

/// 派生模型缓存键：数据版本 + 视口尺寸 + 缩放（bits）+ 速率口径。
///
/// 对应 `NativeApp::ovmods_ver`（任意后台响应更新即自增）、卡片布局宽度、`rate_scope` 等；
/// 任一字段变化都会触发重建，全部相同则帧内零重建。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PgEpoch {
    pub data_ver: u64,
    pub view_w: i32,
    pub view_h: i32,
    pub ppp_bits: u32,
    pub rate_scope: u8,
}

impl Default for PgEpoch {
    fn default() -> Self {
        Self {
            data_ver: 0,
            view_w: 0,
            view_h: 0,
            ppp_bits: 1.0f32.to_bits(),
            rate_scope: 0,
        }
    }
}

impl PgEpoch {
    /// `pixels_per_point` 非有限或 `<= 0` 时归一为 `1.0`。
    pub fn new(data_ver: u64, view_w: i32, view_h: i32, pixels_per_point: f32, rate_scope: u8) -> Self {
        let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
            pixels_per_point
        } else {
            1.0
        };
        Self {
            data_ver,
            view_w,
            view_h,
            ppp_bits: ppp.to_bits(),
            rate_scope,
        }
    }

    pub fn pixels_per_point(self) -> f32 {
        f32::from_bits(self.ppp_bits)
    }
}

/// 单值记忆化槽：键不变时直接借用已构建值，键变化时调用一次 `build` 重建。
///
/// 适合缓存 traffic 序列模型 `(buckets, ts, ok, fail, SeriesSummary)`、站点列索引等
/// 派生数据；`T` 的构建闭包应只读原始缓存，不产生副作用。
#[derive(Debug)]
pub struct PgMemo<T> {
    key: Option<PgEpoch>,
    value: Option<T>,
    builds: u64,
}

impl<T> Default for PgMemo<T> {
    fn default() -> Self {
        Self { key: None, value: None, builds: 0 }
    }
}

impl<T> PgMemo<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// 键与已缓存键相同且已有值时直接返回引用（不调用 `build`）；否则重建。
    pub fn get_or_build(&mut self, key: PgEpoch, build: impl FnOnce() -> T) -> &T {
        let same = self.value.is_some() && self.key == Some(key);
        if !same {
            self.value = Some(build());
            self.key = Some(key);
            self.builds = self.builds.saturating_add(1);
        }
        self.value.as_ref().expect("PgMemo 刚刚写入了值")
    }

    pub fn get(&self) -> Option<&T> {
        self.value.as_ref()
    }

    pub fn key(&self) -> Option<PgEpoch> {
        self.key
    }

    /// 累计构建次数（单测 / 观测用）。
    pub fn builds(&self) -> u64 {
        self.builds
    }

    /// 丢弃缓存值（下一次 `get_or_build` 必然重建）。
    pub fn invalidate(&mut self) {
        self.key = None;
        self.value = None;
    }
}

impl<T: fmt::Debug> fmt::Display for PgMemo<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PgMemo(builds={})", self.builds)
    }
}

// =====================================================================
// 单测
// =====================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    // ---------- 视口裁剪 ----------

    #[test]
    fn rect_basic_props() {
        let r = PgRect::from_min_size(0.0, 0.0, 100.0, 40.0);
        assert_eq!(r, PgRect::new(0.0, 0.0, 100.0, 40.0));
        assert!(r.is_valid());
        assert!(!PgRect::new(0.0, 0.0, -1.0, 10.0).is_valid());
        assert!(!PgRect::new(0.0, 0.0, f32::NAN, 10.0).is_valid());
        assert!(!PgRect::new(0.0, 0.0, f32::INFINITY, 10.0).is_valid());
        // 零宽 / 零高合法
        assert!(PgRect::new(5.0, 5.0, 5.0, 5.0).is_valid());
        // 贴边算相交
        assert!(PgRect::new(0.0, 0.0, 10.0, 10.0).intersects(PgRect::new(10.0, 0.0, 20.0, 10.0)));
        assert!(!PgRect::new(0.0, 0.0, 10.0, 10.0).intersects(PgRect::new(10.01, 0.0, 20.0, 10.0)));
    }

    #[test]
    fn rect_expand_sanitizes_margin() {
        let r = PgRect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(r.expand(2.0, 3.0), PgRect::new(-2.0, -3.0, 12.0, 13.0));
        // 负值 / NaN / -Inf 按 0；+Inf 按 0（非有限）。
        assert_eq!(r.expand(-5.0, f32::NAN), r);
        assert_eq!(r.expand(f32::NEG_INFINITY, 0.0), r);
        assert_eq!(r.expand(f32::INFINITY, 0.0), r);
        // 极大 margin 被夹到 1e6
        assert_eq!(r.expand(1.0e30, 0.0).min_x, -PG_MAX_MARGIN);
    }

    #[test]
    fn should_draw_clip_margin_and_conservative_fallback() {
        let clip = PgRect::new(0.0, 0.0, 800.0, 600.0);
        let below = PgRect::new(0.0, 700.0, 400.0, 800.0);
        assert!(!pg_should_draw(clip, below, 2.0, 24.0));
        assert!(pg_should_draw(clip, below, 2.0, 120.0)); // 600+120 >= 700
        // 留白边界：700 - 600 = 100，正好贴边算可见
        assert!(pg_should_draw(clip, below, 0.0, 100.0));
        assert!(!pg_should_draw(clip, below, 0.0, 99.9));
        // 上方卡片部分可见
        let above = PgRect::new(0.0, -50.0, 400.0, 10.0);
        assert!(pg_should_draw(clip, above, 0.0, 0.0));
        // 右侧完全出界
        let right = PgRect::new(810.0, 0.0, 1200.0, 100.0);
        assert!(!pg_should_draw(clip, right, 2.0, 24.0));
        assert!(pg_should_draw(clip, right, 12.0, 0.0)); // 800+12 >= 810
        // 负 margin 按 0，不扩大裁剪
        let near = PgRect::new(805.0, 0.0, 900.0, 100.0);
        assert!(!pg_should_draw(clip, near, -100.0, 0.0));
        // 非法矩形保守返回 true，绝不误裁
        assert!(pg_should_draw(PgRect::new(0.0, 0.0, f32::NAN, 1.0), below, 0.0, 0.0));
        assert!(pg_should_draw(clip, PgRect::new(0.0, 0.0, -1.0, 1.0), 0.0, 0.0));
        // 非法 margin 按 0 处理（不扩大视口）：远处卡片仍被正确裁掉
        assert!(!pg_should_draw(clip, below, f32::NAN, f32::NAN));
        // 指针在卡片底部边缘抬升带：卡片上移后与视口求交不受影响
        let lifted = PgRect::new(0.0, 599.0, 400.0, 700.0);
        assert!(pg_should_draw(clip, lifted, 2.0, 24.0));
    }

    // ---------- 字体键 / 宽度缓存 ----------

    #[test]
    fn font_key_normalizes_non_finite_and_zero() {
        assert_eq!(PgFontKey::new(-0.0, false, false), PgFontKey::new(0.0, false, false));
        assert_eq!(PgFontKey::new(f32::NAN, true, false), PgFontKey::new(-5.0, true, false));
        assert_eq!(PgFontKey::new(f32::INFINITY, false, true), PgFontKey::new(0.0, false, true));
        assert_eq!(PgFontKey::new(f32::NEG_INFINITY, false, false), PgFontKey::new(0.0, false, false));
        assert_ne!(PgFontKey::new(13.0, false, false), PgFontKey::new(13.0, true, false));
        assert_ne!(PgFontKey::new(13.0, false, false), PgFontKey::new(13.0, false, true));
        assert_ne!(PgFontKey::new(13.0, false, false), PgFontKey::new(13.5, false, false));
        assert_eq!(PgFontKey::new(13.5, true, true).px(), 13.5);
        assert!(PgFontKey::new(13.5, true, true).bold());
        assert!(!PgFontKey::new(13.5, true, false).mono());
    }

    #[test]
    fn width_cache_hits_misses_and_keys() {
        let mut cache = PgTextWidthCache::new();
        assert!(cache.is_empty());
        let mut calls = 0usize;
        let k = PgFontKey::new(13.0, false, false);
        let w1 = cache.width(k, "hello", |_| {
            calls += 1;
            42.0
        });
        assert_eq!(w1, 42.0);
        assert_eq!(calls, 1);
        // 同键同文本：命中，不再调用 measure
        let w2 = cache.width(k, "hello", |_| {
            calls += 1;
            999.0
        });
        assert_eq!(w2, 42.0);
        assert_eq!(calls, 1);
        assert_eq!(cache.hits(), 1);
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.len(), 1);
        // 不同文本：miss
        let w3 = cache.width(k, "hello!", |_| {
            calls += 1;
            48.0
        });
        assert_eq!(w3, 48.0);
        assert_eq!(calls, 2);
        // 不同字体键：miss
        let kb = PgFontKey::new(13.0, true, false);
        let w4 = cache.width(kb, "hello", |_| {
            calls += 1;
            46.0
        });
        assert_eq!(w4, 46.0);
        assert_eq!(calls, 3);
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.misses(), 3);
        assert_eq!(cache.hits(), 1);
    }

    #[test]
    fn width_cache_sanitizes_bad_measurements() {
        let mut cache = PgTextWidthCache::new();
        let k = PgFontKey::new(13.0, false, false);
        assert_eq!(cache.width(k, "nan", |_| f32::NAN), 0.0);
        assert_eq!(cache.width(k, "inf", |_| f32::INFINITY), 0.0);
        assert_eq!(cache.width(k, "neg", |_| -12.0), 0.0);
        // 归一后的 0.0 被缓存，后续命中返回 0 而不是重新测量
        let mut calls = 0;
        assert_eq!(cache.width(k, "neg", |_| {
            calls += 1;
            5.0
        }), 0.0);
        assert_eq!(calls, 0);
        assert_eq!(cache.len(), 3);
        // 合法 0.0 原样保存
        assert_eq!(cache.width(k, "zero", |_| 0.0), 0.0);
        assert_eq!(cache.width(k, "zero", |_| {
            calls += 1;
            1.0
        }), 0.0);
        assert_eq!(calls, 0);
    }

    #[test]
    fn width_cache_capacity_evicts_whole_table() {
        let mut cache = PgTextWidthCache::with_capacity(2);
        let k = PgFontKey::new(13.0, false, false);
        assert_eq!(cache.width(k, "a", |_| 1.0), 1.0);
        assert_eq!(cache.width(k, "b", |_| 2.0), 2.0);
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.evictions(), 0);
        // 第 3 条触发整表清空后写入
        assert_eq!(cache.width(k, "c", |_| 3.0), 3.0);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.evictions(), 1);
        // 之前的 "a" 已被清掉，需重新测量
        let mut calls = 0;
        assert_eq!(cache.width(k, "a", |_| {
            calls += 1;
            1.0
        }), 1.0);
        assert_eq!(calls, 1);
        assert_eq!(cache.len(), 2);
        // with_capacity(0) 至少保留 1 条
        let mut c1 = PgTextWidthCache::with_capacity(0);
        assert_eq!(c1.capacity(), 1);
        assert_eq!(c1.width(k, "x", |_| 7.0), 7.0);
        assert_eq!(c1.len(), 1);
    }

    #[test]
    fn width_cache_clear_and_invalidate() {
        let mut cache = PgTextWidthCache::new();
        let k = PgFontKey::new(13.0, false, false);
        cache.width(k, "a", |_| 1.0);
        cache.width(k, "a", |_| 2.0);
        assert_eq!((cache.hits(), cache.misses()), (1, 1));
        cache.clear();
        assert!(cache.is_empty());
        assert_eq!((cache.hits(), cache.misses()), (1, 1)); // clear 保留统计
        cache.width(k, "b", |_| 3.0);
        cache.invalidate();
        assert!(cache.is_empty());
        assert_eq!((cache.hits(), cache.misses(), cache.evictions()), (0, 0, 0));
        assert_eq!(cache.width(k, "b", |_| 4.0), 4.0);
    }

    // ---------- 二分截断 ----------

    /// 单字符宽度：ASCII 5、空格 3、CJK 10、省略号 10、emoji 12、其余 6。
    fn char_w(c: char) -> f32 {
        if c == '…' {
            10.0
        } else if c == ' ' {
            3.0
        } else if c.is_ascii() {
            5.0
        } else if ('\u{4E00}'..='\u{9FFF}').contains(&c) {
            10.0
        } else {
            12.0
        }
    }

    fn measure_chars(s: &str) -> f32 {
        s.chars().map(char_w).sum()
    }

    /// 与 `ui/ov.rs::fit_text` 逐行等价的朴素实现（含计数统计）。
    fn naive_fit(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
        if measure(text) <= max_w {
            return text.to_string();
        }
        let mut s = text.to_string();
        loop {
            if s.is_empty() {
                return s;
            }
            s.pop();
            let cand = format!("{}…", s.trim_end());
            if measure(&cand) <= max_w || s.chars().count() <= 1 {
                return cand;
            }
        }
    }

    #[test]
    fn fit_prefix_matches_naive_reference_across_budgets() {
        let texts = [
            "",
            "a",
            "ab",
            "abc",
            "中文",
            "中文标题超长测试",
            "Relay Gateway 代理网关 0.2.678",
            "trailing   ",
            "  leading and trailing   ",
            "a😀b中c",
            "混合 mixed 文本 with spaces   ",
            "…already…",
        ];
        let mut budgets: Vec<f32> = vec![f32::NAN, f32::INFINITY, -100.0, -0.1, 0.0, 0.5, 1.0];
        let mut b = -5.0f32;
        while b <= 260.0 {
            budgets.push(b);
            b += 2.5;
        }
        // 逐像素预算再覆盖一遍关键区间
        for p in 0..=230 {
            budgets.push(p as f32);
        }
        let m = |s: &str| measure_chars(s);
        for t in texts {
            for &budget in &budgets {
                let expected = naive_fit(t, budget, &m);
                let got = pg_fit_prefix(t, budget, m);
                assert_eq!(
                    got.as_ref(),
                    expected.as_str(),
                    "text={t:?} budget={budget} got={got:?} expected={expected:?}"
                );
            }
        }
    }

    #[test]
    fn fit_prefix_fit_path_is_borrowed_and_zero_extra_measure() {
        let m = |s: &str| measure_chars(s);
        let text = "短文本";
        let w = measure_chars(text);
        let calls = Cell::new(0);
        let got = pg_fit_prefix(text, w, |s| {
            calls.set(calls.get() + 1);
            m(s)
        });
        assert!(matches!(got, Cow::Borrowed(_)));
        assert_eq!(got, text);
        assert_eq!(calls.get(), 1); // 只测了原文本一次
        // 正好等于宽度算放得下；小 0.01 不放
        assert!(matches!(pg_fit_prefix(text, w, m), Cow::Borrowed(_)));
        // 总宽 30，预算 29.99：保留 2 字候选 "短文…"（30）仍超，退到保留 1 字 "短…"（20）
        let clipped = pg_fit_prefix(text, w - 0.01, m);
        assert!(matches!(clipped, Cow::Owned(_)));
        assert!(clipped.ends_with('…'));
        assert_eq!(clipped.as_ref(), "短…");
        // 预算 30：原文本放得下，直接借用
        assert!(matches!(pg_fit_prefix(text, 30.0, m), Cow::Borrowed("短文本")));
    }

    #[test]
    fn fit_prefix_empty_and_tiny_budget_edges() {
        let m = |s: &str| measure_chars(s);
        // 空文本即使在负预算 / NaN 下也返回空借用
        assert!(matches!(pg_fit_prefix("", 10.0, m), Cow::Borrowed("")));
        assert!(matches!(pg_fit_prefix("", -1.0, m), Cow::Borrowed("")));
        assert!(matches!(pg_fit_prefix("", f32::NAN, m), Cow::Borrowed("")));
        // 单字符超宽：兜底为仅省略号（与原实现 pop 后候选一致）
        assert_eq!(pg_fit_prefix("中", 1.0, m).as_ref(), "…");
        // 多字符全部超宽：兜底保留首字符 + 省略号
        assert_eq!(pg_fit_prefix("中文标题", 1.0, m).as_ref(), "中…");
        // 连首字符带省略号都超宽仍返回最小兜底，但不会 panic / 不会回绕
        assert_eq!(pg_fit_prefix("中文标题", -10.0, m).as_ref(), "中…");
        assert_eq!(pg_fit_prefix("ab", f32::NAN, m).as_ref(), "a…");
        // 无穷预算直接借用
        assert!(matches!(pg_fit_prefix("中文标题", f32::INFINITY, m), Cow::Borrowed("中文标题")));
        // emoji 多字节截断落在合法字符边界
        let e = pg_fit_prefix("a😀b中c", 20.0, m);
        assert_eq!(e.as_ref(), "a…"); // a(5)+…(10)=15 放得下；加 😀(12)=27 放不下
        assert!(std::str::from_utf8(e.as_bytes()).is_ok());
    }

    #[test]
    fn fit_prefix_trims_trailing_whitespace_like_reference() {
        let m = |s: &str| measure_chars(s);
        // "abc   " 宽 5+5+5+3+3+3=24；预算 15 应保留到无尾随空格的最大前缀
        let got = pg_fit_prefix("abc   ", 15.0, m);
        assert!(!got.ends_with(" …"));
        assert_eq!(got.as_ref(), naive_fit("abc   ", 15.0, &m));
        // 中间空格不参与 trim_end：候选按 trim_end(前缀)+"…" 计算
        let got2 = pg_fit_prefix("a b c", 18.0, m);
        assert_eq!(got2.as_ref(), naive_fit("a b c", 18.0, &m));
        // "a b c" 总宽 21 > 18：k=4/3 候选 trim 后分别为 "a b c…"（31）/"a b…"（23）超预算，
        // k=2 的 "a …" 经 trim_end 变 "a…"（15）放得下，输出 "a…"。
        assert_eq!(got2.as_ref(), "a…");
        // 更长文本里中间空格原样保留："a b c d e"（宽 37），预算 25 时 "a b…"（23）放得下
        let got3 = pg_fit_prefix("a b c d e", 25.0, m);
        assert_eq!(got3.as_ref(), naive_fit("a b c d e", 25.0, &m));
        assert_eq!(got3.as_ref(), "a b…");
    }

    #[test]
    fn fit_prefix_measurement_count_is_logarithmic() {
        let text: String = std::iter::repeat_n('a', 256).collect();
        let m = |s: &str| measure_chars(s);
        let expected = naive_fit(&text, 100.0, &m);
        let mut opt_calls = 0usize;
        let got = pg_fit_prefix(&text, 100.0, |s| {
            opt_calls += 1;
            m(s)
        });
        assert_eq!(got.as_ref(), expected.as_str());
        // 候选宽度 = 保留字符数*5 + 10；预算 100 → 保留 18 个字符（18*5+10=100）
        assert_eq!(got.as_ref().chars().count(), 19);
        // 初始 1 次 + 二分 ~ceil(log2(256)) + 1 次余量
        assert!(opt_calls <= 12, "opt_calls={opt_calls}");
        // 对比朴素实现：需要从 255 一路 pop 到 18
        let naive_calls = Cell::new(0usize);
        let naive_got = naive_fit(&text, 100.0, &|s| {
            naive_calls.set(naive_calls.get() + 1);
            m(s)
        });
        assert_eq!(naive_got, got.as_ref());
        let naive_calls = naive_calls.get();
        assert!(naive_calls > 100, "naive_calls={naive_calls}");
        assert!(opt_calls * 8 < naive_calls);
    }

    #[test]
    fn fit_prefix_handles_zero_width_measure_without_hang() {
        // 非单调/零宽闭包：所有测量均为 0，首测即放得下，返回借用
        let got = pg_fit_prefix("abc", 0.0, |_| 0.0);
        assert!(matches!(got, Cow::Borrowed("abc")));
        // 常量超宽（非单调）仍会收敛到最小兜底，不死循环
        let got2 = pg_fit_prefix("abcd", 0.0, |_| 5.0);
        assert_eq!(got2.as_ref(), "a…");
    }

    // ---------- 带缓存截断 ----------

    #[test]
    fn cached_fit_prefix_reuses_widths_and_matches_free_fn() {
        let mut cache = PgTextWidthCache::new();
        let key = PgFontKey::new(13.0, false, false);
        let text = "Relay Gateway 代理网关性能诊断";
        let raw_calls = Cell::new(0usize);
        let m = |s: &str| {
            raw_calls.set(raw_calls.get() + 1);
            measure_chars(s)
        };
        let budget = 90.0;
        let first = cache.fit_prefix_cow(key, text, budget, m).into_owned();
        let after_first = raw_calls.get();
        let second = cache.fit_prefix_string(key, text, budget, m);
        assert_eq!(first, second);
        // 第二次完全命中缓存，不再调用原始测量
        assert_eq!(raw_calls.get(), after_first);
        assert!(cache.misses() as usize >= 1);
        assert!(cache.hits() as usize >= 1);
        // 与无缓存版本逐字一致
        let free = pg_fit_prefix(text, budget, |s| measure_chars(s)).into_owned();
        assert_eq!(first, free);
        assert!(first.ends_with('…'));
    }

    #[test]
    fn cached_fit_prefix_returns_borrowed_when_fits() {
        let mut cache = PgTextWidthCache::new();
        let key = PgFontKey::new(13.0, false, false);
        let got = cache.fit_prefix_cow(key, "abc", 100.0, measure_chars);
        assert!(matches!(got, Cow::Borrowed("abc")));
        assert_eq!(cache.len(), 1); // 仅缓存原文本的宽度
        assert_eq!(cache.width(key, "abc", |_| 999.0), measure_chars("abc"));
    }

    // ---------- 派生模型记忆化 ----------

    #[test]
    fn epoch_normalizes_ppp_and_changes_with_every_field() {
        let base = PgEpoch::new(7, 1512, 780, 1.25, 0);
        assert_eq!(base.pixels_per_point(), 1.25);
        assert_eq!(base, PgEpoch::new(7, 1512, 780, 1.25, 0));
        assert_ne!(base, PgEpoch::new(8, 1512, 780, 1.25, 0));
        assert_ne!(base, PgEpoch::new(7, 1511, 780, 1.25, 0));
        assert_ne!(base, PgEpoch::new(7, 1512, 779, 1.25, 0));
        assert_ne!(base, PgEpoch::new(7, 1512, 780, 1.5, 0));
        assert_ne!(base, PgEpoch::new(7, 1512, 780, 1.25, 1));
        // 非法 ppp 归一为 1.0
        assert_eq!(PgEpoch::new(1, 2, 3, f32::NAN, 0), PgEpoch::new(1, 2, 3, 1.0, 0));
        assert_eq!(PgEpoch::new(1, 2, 3, 0.0, 0), PgEpoch::new(1, 2, 3, 1.0, 0));
        assert_eq!(PgEpoch::new(1, 2, 3, -2.0, 0), PgEpoch::new(1, 2, 3, 1.0, 0));
        assert_eq!(PgEpoch::default(), PgEpoch::new(0, 0, 0, 1.0, 0));
    }

    #[test]
    fn memo_rebuilds_only_when_epoch_changes() {
        let mut memo: PgMemo<Vec<i64>> = PgMemo::new();
        assert!(memo.get().is_none());
        assert_eq!(memo.builds(), 0);
        let k1 = PgEpoch::new(1, 1512, 780, 1.25, 0);
        let v = memo.get_or_build(k1, || vec![1, 2, 3]).clone();
        assert_eq!(v, vec![1, 2, 3]);
        assert_eq!(memo.builds(), 1);
        assert_eq!(memo.key(), Some(k1));
        // 相同键：不重建
        let len = memo
            .get_or_build(k1, || {
                panic!("相同 epoch 不应重建");
            })
            .len();
        assert_eq!(len, 3);
        assert_eq!(memo.builds(), 1);
        assert_eq!(format!("{memo}"), "PgMemo(builds=1)");
        // 数据版本变化：重建
        let k2 = PgEpoch::new(2, 1512, 780, 1.25, 0);
        let v2 = memo.get_or_build(k2, || vec![9]).clone();
        assert_eq!(v2, vec![9]);
        assert_eq!(memo.builds(), 2);
        // 窗口宽度变化：重建
        let k3 = PgEpoch::new(2, 1200, 780, 1.25, 0);
        assert_eq!(memo.get_or_build(k3, || vec![4, 5]).len(), 2);
        assert_eq!(memo.builds(), 3);
        // 手动失效：下一次重建，但 builds 为累计计数
        memo.invalidate();
        assert!(memo.get().is_none());
        assert_eq!(memo.key(), None);
        let _ = memo.get_or_build(k3, || vec![6]);
        assert_eq!(memo.builds(), 4);
        // 连续 invalidate 无副作用
        memo.invalidate();
        memo.invalidate();
        assert_eq!(memo.builds(), 4);
    }

    #[test]
    fn memo_does_not_rebuild_when_value_is_none_despite_key() {
        // 极端：T 为 Option 且值为 None 时仍算“已构建”（is_some 判定的是槽位，不是 T 内部）
        let mut memo: PgMemo<Option<u8>> = PgMemo::new();
        let k = PgEpoch::default();
        assert_eq!(*memo.get_or_build(k, || None), None);
        assert_eq!(*memo.get_or_build(k, || panic!("槽位已有值，不应重建")), None);
        assert_eq!(memo.builds(), 1);
    }
}
