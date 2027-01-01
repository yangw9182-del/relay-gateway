//! §4.245：`body_has` —— 子串查找只在最稀有的字节处比对。
//!
//! 请求路径上有好几处「这个键在不在体里」的判断，needle 大多以引号开头，
//! 而引号是 JSON 里最常见的字节。逐字节 `windows()` 的写法在每一个引号处
//! 都要起一次比对，等于对整段体逐字节比较：一个 2 MiB 的体在 Go 侧实测
//! 每请求约 9 ms，占网关 CPU 的三分之一。
//!
//! 这里换成 magpie `internal/gateway/body_has.go` 的做法：先从 needle 里
//! 挑出**最稀有**的那个字节，只在该字节出现的位置做整段比对。CPU 找单字节
//! 可以多个字节一起找，候选点少了一个数量级。返回的答案与逐字节搜索完全
//! 相同（同一个 `Option<usize>`），所以接入点在没有命中的时候**逐字节等价**。
//!
//! 唯一的例外是「needle 全是常见字节」这种运气不好的情况：候选点太多，
//! 累计 miss 超过 64 次且 `misses*64 > i` 时退回普通搜索，速度不会比原来差。
//!
//! v0.2.540：`find` 快路径改用 `hay.get(i..)?` 显式处理 `i == hay.len()`（needle 末尾重复
//! 稀有字节时的空尾切片边界），并补充大字节值/空尾/重叠 needle 的对照测试。
//!
//! v0.2.587：回退普通搜索的判据抽成 `v587_should_fallback_search`（`misses * 64` 改饱和乘），
//! 常规输入与原内联条件逐位一致。

/// JSON、英文与代码里最常见的字节，最靠前的最常见；不在这张表里的字节比
/// 它们全都稀有。
pub const COMMON_BYTES: &[u8] = b" \"etaoinsrhldcu:,mpf{}gy_wb.\nv/k-x0123456789TISACE\\";

/// 每个字节的「常见度」：表里越靠后越小，不在表里是 0（最稀有）。
const fn rank_table() -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < COMMON_BYTES.len() {
        t[COMMON_BYTES[i] as usize] = (COMMON_BYTES.len() - i) as u8;
        i += 1;
    }
    t
}

static RANK: [u8; 256] = rank_table();

/// 一个字节的常见度，越大越常见，0 表示「比表里所有字节都稀有」。
pub fn byte_rank(b: u8) -> u8 {
    RANK[b as usize]
}

/// `needle` 里最稀有那个字节的**下标**；并列时取最后一个（与 Go 的
/// `<=` 一致）。
///
/// 空 needle 返回 0（调用方在此之前已经处理过空 needle）。
pub fn rarest_byte(needle: &[u8]) -> usize {
    let mut k = 0;
    let mut i = 1;
    while i < needle.len() {
        if byte_rank(needle[i]) <= byte_rank(needle[k]) {
            k = i;
        }
        i += 1;
    }
    k
}

/// v0.2.659：needle 是否为空（纯判定，`plain` 与 `find` 的内联 `needle.is_empty()`
/// 早退分支）。
///
/// 与旧内联式逐位一致：空切片 → `true`（空 needle 立即在偏移 0 命中）；
/// 任意非空切片（含 1 字节、全零字节）→ `false`。
pub fn v659_needle_empty(needle: &[u8]) -> bool {
    needle.is_empty()
}

/// 普通搜索：与逐字节 `windows()` 完全一致。
fn plain(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if v659_needle_empty(needle) {
        return Some(0);
    }
    if hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// v0.2.587：快路径累计 miss 过多时是否退回普通搜索。
///
/// 原内联条件 `misses > 64 && misses * 64 > i`；`misses * 64` 改为 `saturating_mul`，
/// 在 `misses > usize::MAX / 64` 的极端输入上不再溢出；所有常规输入结果与原式一致。
fn v587_should_fallback_search(misses: usize, i: usize) -> bool {
    misses > 64 && misses.saturating_mul(64) > i
}

/// v0.2.653：是否直接走普通搜索（纯判定）。
///
/// 与旧内联式 `needle.len() < 2 || hay.len() < 1024` 逐位一致：needle 短于 2 字节
/// 或 hay 短于 1024 字节时跳过稀有字节快路径；恰为 2 / 1024 时仍走快路径。
fn v653_use_fast_path(hay_len: usize, needle_len: usize) -> bool {
    needle_len < 2 || hay_len < 1024
}

/// 第一次出现的位置，语义与 `bytes.Index` / `windows().position()` 相同。
///
/// needle 短于 2 字节、或 hay 短于 1024 字节时直接走普通搜索：构造稀有字节
/// 的开销会盖过收益。
pub fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if v659_needle_empty(needle) {
        return Some(0);
    }
    if v653_use_fast_path(hay.len(), needle.len()) {
        return plain(hay, needle);
    }
    let k = rarest_byte(needle);
    let rare = needle[k];
    let mut misses: usize = 0;
    let mut i = k;
    // v0.2.540：needle 末尾重复稀有字节（如 `b"aZZ"`）时，未命中后 `i` 可以正好推到
    // `hay.len()`；这里用 `get` 显式表达「已经到尾部 → 没有更多候选」，不再依赖
    // `while i < hay.len()` 与切片隐含的同一条不变量。
    while let Some(tail) = hay.get(i..) {
        let j = tail.iter().position(|&b| b == rare)?;
        // 这个稀有字节落在 needle 的第 k 位上，所以候选起点是 i+j-k。
        // i 从 k 开始，因此这里不会下溢。
        let at = i + j - k;
        if at + needle.len() > hay.len() {
            // 连整段都装不下了，再往后只会更装不下。
            return None;
        }
        if &hay[at..at + needle.len()] == needle {
            return Some(at);
        }
        i += j + 1;
        misses += 1;
        // needle 全是常见字节时候选点太密：剩下的交给普通搜索，
        // 它不会比改动之前更慢。
        if v587_should_fallback_search(misses, i) {
            return plain(&hay[at + 1..], needle).map(|n| at + 1 + n);
        }
    }
    None
}

/// 在不在，等价于 `find(...).is_some()`。
pub fn has(hay: &[u8], needle: &[u8]) -> bool {
    find(hay, needle).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 与改动之前的写法逐字节一致：这正是「没有命中就走旧路径」的含义。
    fn naive(hay: &[u8], needle: &[u8]) -> Option<usize> {
        if needle.is_empty() {
            return Some(0);
        }
        if hay.len() < needle.len() {
            return None;
        }
        hay.windows(needle.len()).position(|w| w == needle)
    }

    /// 确定性伪随机，避免给测试引入依赖。
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0 >> 33
        }
        fn byte(&mut self, alphabet: &[u8]) -> u8 {
            alphabet[(self.next() as usize) % alphabet.len()]
        }
    }

    #[test]
    fn the_common_table_is_ranked_from_the_end() {
        // 表首（空格）最靠前 → 最常见 → rank 最大；表尾（反斜杠）rank 1。
        assert_eq!(byte_rank(b' '), COMMON_BYTES.len() as u8);
        assert_eq!(byte_rank(b'\\'), 1);
        // 表里没有的字节一律 0。
        assert_eq!(byte_rank(0x00), 0);
        assert_eq!(byte_rank(0x7f), 0);
        assert_eq!(byte_rank(b'\r'), 0);
    }

    #[test]
    fn the_rarest_byte_is_the_last_of_equals() {
        // JSON 里引号本身是常见字节（表里第 2 位），`a` 比它稀有得多。
        assert_eq!(rarest_byte(b"\"a\""), 1);
        // 同一个字节出现两次 → rank 并列 → 取最后一个。
        assert_eq!(rarest_byte(b"tet"), 2);
        // 全都不在表里 → 全并列 → 最后一个。
        assert_eq!(rarest_byte(&[0x01, 0x02, 0x03]), 2);
        assert_eq!(rarest_byte(b"image"), 3); // 'g' 最稀有
    }

    #[test]
    fn a_short_needle_goes_straight_to_the_plain_search() {
        let hay = vec![b'a'; 4096];
        assert_eq!(find(&hay, b"a"), Some(0));
        assert_eq!(find(&hay, b"z"), None);
    }

    #[test]
    fn a_small_hay_goes_straight_to_the_plain_search() {
        let hay = b"{\"image\":1}";
        assert_eq!(find(hay, b"image"), Some(2));
        assert_eq!(find(hay, b"inlineData"), None);
    }

    #[test]
    fn an_empty_needle_is_found_at_the_start() {
        assert_eq!(find(b"anything", b""), Some(0));
        assert_eq!(find(b"", b""), Some(0));
        assert!(has(b"anything", b""));
    }

    #[test]
    fn a_needle_longer_than_the_hay_is_nowhere() {
        let hay = vec![b'x'; 2048];
        assert_eq!(find(&hay, b"a-much-longer-needle"), None);
    }

    #[test]
    fn agrees_with_the_plain_search_on_a_large_body() {
        // 一段像真实请求体的 8 KiB 正文，插入若干 needle 后逐一对照。
        let mut body = Vec::new();
        let mut r = Lcg(7);
        let alphabet = b"{\"abc :,}[]0123456789\n";
        for _ in 0..8192 {
            body.push(r.byte(alphabet));
        }
        let needles: [&[u8]; 6] = [
            b"image",
            b"inlineData",
            b"inline_data",
            b"\"type\": \"image\"",
            b"zzzz",
            b"\"a",
        ];
        for n in needles {
            assert_eq!(
                find(&body, n),
                naive(&body, n),
                "needle {:?}",
                String::from_utf8_lossy(n)
            );
        }
    }

    #[test]
    fn agrees_with_the_plain_search_wherever_the_needle_sits() {
        let needle = b"\"inlineData\"";
        for pad in [0usize, 1, 2, 3, 1000, 1023, 1024, 1025, 2000] {
            let mut hay = vec![b'x'; pad];
            let at = hay.len();
            hay.extend_from_slice(needle);
            hay.extend(std::iter::repeat_n(b'x', 64));
            assert_eq!(find(&hay, needle), Some(at), "pad {}", pad);
            assert_eq!(find(&hay, needle), naive(&hay, needle), "pad {}", pad);
        }
    }

    #[test]
    fn a_needle_of_common_bytes_still_finds_the_first_one() {
        // 全是常见字节的 needle 会很快撞上 64 次 miss 的退路。
        let mut hay = vec![b' '; 4000];
        hay.extend_from_slice(b"eta ");
        hay.extend(std::iter::repeat_n(b' ', 4000));
        assert_eq!(find(&hay, b"eta "), Some(4000));
        assert_eq!(find(&hay, b"eta "), naive(&hay, b"eta "));
    }

    #[test]
    fn a_near_the_end_match_is_found() {
        let mut hay = vec![b'"'; 3000];
        hay.extend_from_slice(b"image");
        assert_eq!(find(&hay, b"image"), Some(3000));
    }

    #[test]
    fn has_agrees_with_find() {
        let mut hay = vec![b'x'; 2000];
        hay.extend_from_slice(b"inline_data");
        assert!(has(&hay, b"inline_data"));
        assert!(!has(&hay, b"inlineData"));
        assert_eq!(
            has(&hay, b"inline_data"),
            find(&hay, b"inline_data").is_some()
        );
    }

    #[test]
    fn every_needle_of_the_request_path_is_answered_the_same_way() {
        // 接入点实际用到的三条 needle，在大体上逐个位置对照。
        let needles: [&[u8]; 3] = [b"image", b"inlineData", b"inline_data"];
        let mut r = Lcg(11);
        let mut body = Vec::new();
        for _ in 0..6000 {
            body.push(r.byte(b"imgenda_l {},:0123456789"));
        }
        for n in needles {
            let fast = find(&body, n);
            assert_eq!(
                fast,
                naive(&body, n),
                "needle {:?}",
                String::from_utf8_lossy(n)
            );
        }
    }

    // ---- §4.414：bodyhas.rs 三个纯测试直测 plain 普通搜索的空/重叠/越界边角、COMMON_BYTES 排名表与 rarest_byte 并列取最后，以及 find 快路径阈值（needle<2 / hay<1024）、候选越界与 64 次 miss 后退回 plain 的偏移交接 ----
    #[test]
    fn plain_direct_empty_missing_and_overlap_edges() {
        assert_eq!(plain(b"anything", b""), Some(0));
        assert_eq!(plain(b"", b""), Some(0));
        assert_eq!(plain(b"", b"a"), None);
        assert_eq!(plain(b"abc", b"abcd"), None);
        assert_eq!(plain(b"abc", b"abc"), Some(0));
        assert_eq!(plain(b"xxabc", b"abc"), Some(2));
        assert_eq!(plain(b"abcabc", b"abc"), Some(0));
        assert_eq!(plain(b"aaab", b"aab"), Some(1));
        assert_eq!(plain(b"ababab", b"abab"), Some(0));
        assert_eq!(plain(b"zzzz", b"zzz"), Some(0));
        assert_eq!(plain(b"zzz", b"zzzz"), None);
        assert_eq!(plain(&[0u8, 1, 2, 0, 1, 2], &[2, 0]), Some(2));
        assert_eq!(plain(&[0u8, 255, 0, 255], &[255, 0]), Some(1));
        assert_eq!(plain(&[0u8, 255, 0, 255], &[0, 255]), Some(0));
        assert_eq!(plain(b"abc", b"c"), Some(2));
        assert_eq!(plain(b"abc", b"d"), None);
    }

    #[test]
    fn rarest_byte_and_byte_rank_direct_table_edges() {
        assert_eq!(byte_rank(b' '), COMMON_BYTES.len() as u8);
        assert_eq!(byte_rank(b'\\'), 1);
        let mut seen = [false; 256];
        for (i, &b) in COMMON_BYTES.iter().enumerate() {
            let want = (COMMON_BYTES.len() - i) as u8;
            assert_eq!(byte_rank(b), want, "byte {} at {}", b, i);
            assert!(!seen[b as usize], "duplicate common byte {}", b);
            seen[b as usize] = true;
        }
        for b in 0u16..=255 {
            let b = b as u8;
            if !seen[b as usize] {
                assert_eq!(byte_rank(b), 0, "unlisted byte {}", b);
            }
        }
        assert!(byte_rank(b' ') > byte_rank(b'"'));
        assert!(byte_rank(b'"') > byte_rank(b'e'));
        assert!(byte_rank(b'e') > byte_rank(b't'));
        assert!(byte_rank(b't') > byte_rank(b'0'));
        assert!(byte_rank(b'0') > byte_rank(b'T'));
        assert!(byte_rank(b'T') > byte_rank(b'\\'));
        assert_eq!(byte_rank(0x80), 0);
        assert_eq!(byte_rank(0xff), 0);

        assert_eq!(rarest_byte(b""), 0);
        assert_eq!(rarest_byte(b"x"), 0);
        assert_eq!(rarest_byte(b"xx"), 1);
        assert_eq!(rarest_byte(&[0u8, 1, 2]), 2);
        assert_eq!(rarest_byte(&[1u8, 0, 2]), 2);
        assert_eq!(rarest_byte(&[0u8, 1, 0]), 2);
        assert_eq!(rarest_byte(b"\"a\""), 1);
        assert_eq!(rarest_byte(b"tet"), 2);
        assert_eq!(rarest_byte(b"image"), 3);
        assert_eq!(rarest_byte(b"   "), 2);
        assert_eq!(rarest_byte(b"eta "), 2);
        assert_eq!(rarest_byte(b"inline_data"), 6);
    }

    #[test]
    fn find_fast_path_thresholds_and_fallback_edges() {
        let mut hay = vec![b'x'; 1023];
        hay.extend_from_slice(b"inlineData");
        assert_eq!(find(&hay, b"inlineData"), Some(1023));
        assert_eq!(find(&hay, b"inlineData"), naive(&hay, b"inlineData"));
        let mut big = vec![b'x'; 1024];
        big.extend_from_slice(b"inlineData");
        assert_eq!(find(&big, b"inlineData"), Some(1024));
        assert_eq!(find(&big, b"inlineData"), naive(&big, b"inlineData"));

        let flat = vec![b'q'; 1024];
        assert_eq!(find(&flat, b"inlineData"), None);
        assert_eq!(find(&flat, b"qq"), Some(0));
        assert_eq!(find(&flat, b"qqq"), Some(0));
        assert_eq!(find(&flat, b"zq"), None);
        assert_eq!(find(&flat, b"q"), Some(0));
        assert_eq!(find(&flat, b"z"), None);
        assert_eq!(find(&flat, b""), Some(0));

        let mut late = vec![b'q'; 1024];
        late[1023] = b'Z';
        assert_eq!(find(&late, b"Zq"), None);
        assert_eq!(find(&late, b"qZ"), Some(1022));
        assert_eq!(find(&late, b"Zq"), naive(&late, b"Zq"));
        let mut tail = vec![b'q'; 1024];
        tail.extend_from_slice(b"abc");
        assert_eq!(find(&tail, b"abc"), Some(1024));
        assert_eq!(find(&tail, b"cba"), None);

        let mut dense = vec![b' '; 5000];
        dense.extend_from_slice(b"eta ");
        dense.extend_from_slice(&vec![b' '; 5000]);
        assert_eq!(find(&dense, b"eta "), Some(5000));
        assert_eq!(find(&dense, b"eta "), naive(&dense, b"eta "));
        assert_eq!(find(&dense, b"ate "), None);
        assert_eq!(find(&dense, b"ate "), naive(&dense, b"ate "));

        let mut one_rare = vec![b' '; 5000];
        one_rare[3000] = b'Z';
        assert_eq!(find(&one_rare, b" Z "), Some(2999));
        assert_eq!(find(&one_rare, b"Z"), Some(3000));
        assert_eq!(find(&one_rare, b"ZZ"), None);
        assert_eq!(find(&one_rare, b" Z "), naive(&one_rare, b" Z "));

        let mut repeated = vec![b'a'; 1024];
        for p in (0..1024).step_by(64) {
            repeated[p] = b'Z';
        }
        assert_eq!(find(&repeated, b"Za"), Some(0));
        assert_eq!(find(&repeated, b"aa"), Some(1));
        assert_eq!(find(&repeated, b"ZZ"), None);
        assert_eq!(find(&repeated, b"aZ"), Some(63));
        for n in [
            &b"Za"[..],
            &b"aZ"[..],
            &b"aZa"[..],
            &b"ZZ"[..],
            &b"ZaaZ"[..],
        ] {
            assert_eq!(find(&repeated, n), naive(&repeated, n), "needle {:?}", n);
        }
    }

    // ---- v0.2.540：快路径空尾边界（末尾重复稀有字节）、高字节值、长 needle、同首字节重叠竞争 ----
    #[test]
    fn v540_fast_path_empty_tail_and_high_byte_edges() {
        // 稀有字节候选已经落在 hay 的最后一个字节上，且 needle 要求它后面还有字节。
        let mut hay = vec![b'a'; 1200];
        hay[1199] = b'Z';
        assert_eq!(find(&hay, b"aZZ"), None);
        assert_eq!(find(&hay, b"aZZ"), naive(&hay, b"aZZ"));
        assert_eq!(find(&hay, b"ZZ"), None);
        assert_eq!(find(&hay, b"ZZ"), naive(&hay, b"ZZ"));
        assert_eq!(find(&hay, b"ZZZ"), None);
        assert_eq!(find(&hay, b"ZZZ"), naive(&hay, b"ZZZ"));
        // 同一位置上「最后一个 Z」匹配、而「第一个 Z」不匹配的尾部场景。
        let mut only_last = vec![b'a'; 1100];
        only_last[1099] = b'Z';
        only_last[1098] = b'Z';
        assert_eq!(find(&only_last, b"ZZa"), None);
        assert_eq!(find(&only_last, b"ZZa"), naive(&only_last, b"ZZa"));
        // 末尾之前 2 字节出现 `ZZ`（1095 是 `a`、1098 也是 `a`），needle `aZZ` 与 `aZZa` 都应在 1095 命中；
        // `aZZaZ` 因 1099 是 `a` 不命中（v0.2.540 首轮 CI 失败后修正：原断言把 `aZZa` 误写成 None）。
        let mut pair = vec![b'a'; 1100];
        pair[1096] = b'Z';
        pair[1097] = b'Z';
        assert_eq!(find(&pair, b"aZZ"), Some(1095));
        assert_eq!(find(&pair, b"aZZ"), naive(&pair, b"aZZ"));
        assert_eq!(find(&pair, b"aZZa"), Some(1095));
        assert_eq!(find(&pair, b"aZZa"), naive(&pair, b"aZZa"));
        assert_eq!(find(&pair, b"aZZaZ"), None);
        assert_eq!(find(&pair, b"aZZaZ"), naive(&pair, b"aZZaZ"));

        // 高字节值（rank 0、彼此并列取最后）在长 hay 上仍与普通搜索一致。
        let mut raw = vec![0xFFu8; 1500];
        raw[700] = 0x00;
        raw[701] = 0xFE;
        raw[702] = 0x00;
        raw[703] = 0xFE;
        for n in [&[0x00u8, 0xFE, 0x00][..], &[0xFE, 0x00][..], &[0x00, 0x00][..], &[0xFE, 0xFE][..]] {
            assert_eq!(find(&raw, n), naive(&raw, n), "needle {:?}", n);
        }
        assert_eq!(find(&raw, &[0x00, 0xFE, 0x00]), Some(700));

        // 嵌套的 `aZa`：同一稀有字节位置既可能是长 needle 的首候选也可能是尾候选。
        let mut nest = vec![b'a'; 1050];
        nest[523] = b'b';
        nest[524] = b'Z';
        nest[525] = b'a';
        nest[526] = b'Z';
        nest[527] = b'b';
        nest[1036] = b'a';
        nest[1037] = b'Z';
        nest[1038] = b'a';
        nest[1039] = b'Z';
        assert_eq!(find(&nest, b"aZaZa"), Some(1036));
        assert_eq!(find(&nest, b"aZaZa"), naive(&nest, b"aZaZa"));
        assert_eq!(find(&nest, b"aZaZab"), None);
        assert_eq!(find(&nest, b"aZaZab"), naive(&nest, b"aZaZab"));
        assert_eq!(find(&nest, b"aZaZ"), Some(1036));
        assert_eq!(find(&nest, b"aZaZ"), naive(&nest, b"aZaZ"));
        assert_eq!(find(&nest, b"bZaZb"), Some(523));
        assert_eq!(find(&nest, b"bZaZb"), naive(&nest, b"bZaZb"));
    }

    #[test]
    fn v540_find_agrees_with_naive_on_byte_range_hays() {
        // 每个位置同一个字节的 hay，对多种首尾重复的 needle 逐一核对偏移。
        for &fill in &[b'"', b'a', b' '] {
            let mut hay = vec![fill; 1040];
            for p in [0usize, 1, 1024, 1036, 1039] {
                hay[p] = if fill == b'Z' { b'q' } else { b'Z' };
            }
            let needles: [&[u8]; 8] = [
                b"ZZ",
                b"ZZa",
                b"aZZ",
                b"aZZa",
                b"ZaZ",
                b"ZZZZ",
                b"\"Z\"",
                b"aZaaZZ",
            ];
            for n in needles {
                assert_eq!(
                    find(&hay, n),
                    naive(&hay, n),
                    "fill {:?} needle {:?}",
                    fill as char,
                    String::from_utf8_lossy(n)
                );
                assert_eq!(has(&hay, n), naive(&hay, n).is_some());
            }
        }
    }

    // v0.2.587：回退判据 `misses > 64 && misses * 64 > i` 与原式一致，极端值饱和不溢出。
    #[test]
    fn v587_should_fallback_search_matches_inline_and_saturates() {
        assert!(!v587_should_fallback_search(0, 0));
        assert!(!v587_should_fallback_search(64, 0));
        assert!(!v587_should_fallback_search(65, 4160)); // 65*64=4160，不严格大于 i
        assert!(v587_should_fallback_search(65, 4159)); // 4160 > 4159
        assert!(v587_should_fallback_search(65, 0));
        assert!(!v587_should_fallback_search(66, 4224)); // 66*64=4224，不严格大于 i
        assert!(v587_should_fallback_search(66, 4223)); // 4224 > 4223
        // 极端值：usize::MAX 饱和乘不再溢出，等于 i 时不严格大于。
        assert!(!v587_should_fallback_search(usize::MAX, usize::MAX));
        assert!(v587_should_fallback_search(usize::MAX, usize::MAX - 1));
        assert!(v587_should_fallback_search(usize::MAX, 0));
        // 常规 hay 上 find 结果不受影响：密集候选仍与朴素搜索一致。
        let dense = vec![b' '; 5000];
        assert_eq!(find(&dense, b"eta "), naive(&dense, b"eta "));
        assert_eq!(find(&dense, b"  "), Some(0));
    }

    // v0.2.653：快路径入口阈值 `needle.len() < 2 || hay.len() < 1024` 抽成 v653_use_fast_path，
    // 与原内联式逐位对照并核对边界（Python 大整数核对 1024/1023、2/1 阈值）。
    #[test]
    fn v653_use_fast_path_matches_inline_and_thresholds() {
        let old = |hay_len: usize, needle_len: usize| -> bool { needle_len < 2 || hay_len < 1024 };
        for hay_len in [0usize, 1, 2, 512, 1023, 1024, 1025, 4096] {
            for needle_len in [0usize, 1, 2, 3, 8, 16] {
                assert_eq!(
                    v653_use_fast_path(hay_len, needle_len),
                    old(hay_len, needle_len),
                    "h={hay_len} n={needle_len}"
                );
            }
        }
        // 边界手算：needle 0/1 走普通搜索；needle=2 且 hay=1023 仍走普通搜索；needle=2 且 hay=1024 走快路径。
        assert!(v653_use_fast_path(4096, 0));
        assert!(v653_use_fast_path(4096, 1));
        assert!(v653_use_fast_path(1023, 2));
        assert!(!v653_use_fast_path(1024, 2));
        assert!(!v653_use_fast_path(1024, 1024));
        assert!(v653_use_fast_path(0, 0));
        assert!(v653_use_fast_path(usize::MAX, 1));
        assert!(!v653_use_fast_path(usize::MAX, 2));
        // 与 find 实际分支一致：hay 恰好 1024 且 needle 长 2 时走快路径，结果仍与朴素搜索相同。
        let hay = vec![b'x'; 1024];
        assert_eq!(find(&hay, b"xx"), Some(0));
        assert_eq!(find(&hay, b"xx"), naive(&hay, b"xx"));
        // 复核两分支布尔值。
        assert!(v653_use_fast_path(1023, 2));
        assert!(!v653_use_fast_path(1024, 2));
    }

    // v0.2.659：needle 判空抽成 v659_needle_empty，与旧内联 `needle.is_empty()` 逐值对照。
    #[test]
    fn v659_needle_empty_matches_inline_and_find_early_return() {
        assert!(v659_needle_empty(b""));
        assert!(!v659_needle_empty(b"a"));
        assert!(!v659_needle_empty(&[0u8]));
        assert!(!v659_needle_empty(&[0u8, 0]));
        assert!(!v659_needle_empty(b"image"));
        assert!(!v659_needle_empty(&[0xFFu8; 1024]));
        // 逐项与旧内联式 `needle.is_empty()` 对照并核对命中数。
        let samples: [&[u8]; 6] = [b"", b"a", b"ab", b"inlineData", &[0u8], &[0u8, 1, 2]];
        let mut cases = 0usize;
        let mut empties = 0usize;
        for s in samples {
            let old = s.is_empty();
            assert_eq!(v659_needle_empty(s), old, "len={}", s.len());
            if v659_needle_empty(s) {
                empties += 1;
            }
            cases += 1;
        }
        // 手算：6 个样本里仅首项为空 → 1 个命中。
        assert_eq!(cases, 6);
        assert_eq!(empties, 1);
        // 入口串联：空 needle 仍立即在偏移 0 命中（空与非空 hay 皆然）。
        assert!(v659_needle_empty(b""));
        assert_eq!(find(b"anything", b""), Some(0));
        assert_eq!(find(b"", b""), Some(0));
        assert_eq!(plain(b"anything", b""), Some(0));
    }
}
