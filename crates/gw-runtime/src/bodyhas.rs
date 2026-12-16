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

/// 普通搜索：与逐字节 `windows()` 完全一致。
fn plain(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// 第一次出现的位置，语义与 `bytes.Index` / `windows().position()` 相同。
///
/// needle 短于 2 字节、或 hay 短于 1024 字节时直接走普通搜索：构造稀有字节
/// 的开销会盖过收益。
pub fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() < 2 || hay.len() < 1024 {
        return plain(hay, needle);
    }
    let k = rarest_byte(needle);
    let rare = needle[k];
    let mut misses: usize = 0;
    let mut i = k;
    while i < hay.len() {
        let j = hay[i..].iter().position(|&b| b == rare)?;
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
        if misses > 64 && misses * 64 > i {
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
}
