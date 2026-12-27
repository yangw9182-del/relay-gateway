//! 思考档位（reasoning effort）的名称归一、就近拟合与 key 范围裁剪。
//!
//! 移植自 magpie `internal/catalog/effort_range.go` 与 `catalog.go` 中的
//! `EffortRank` / `EffortAliases` / `EffortLevel` / `NearestEffort`
//! （提交 `da8d4d4b`，2026-12-24：gateway key 的思考档位范围）。
//!
//! 纯逻辑、无 IO；不改变任何现有转换路径，供路由层按模型支持的档位
//! （及其厂商别名，如 Trae 的 `light` / `extra_high`）拟合请求档位。

/// 档位从弱到强：最前面是「关思考」`none`。
pub const EFFORT_RANK: [&str; 8] = [
    "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
];

/// 厂商自己的档位叫法 → `EFFORT_RANK` 里的档位。
///（`light` / `extra_high` 即 Trae 的「轻」/「极高」。）
pub const EFFORT_ALIASES: [(&str, &str); 2] = [("light", "low"), ("extra_high", "xhigh")];

/// `e` 在 `EFFORT_RANK` 里对应的档位名：命中别名时换成标准名，
/// 否则原样返回（只对别名查小写，与上游 `EffortLevel` 一致）。
pub fn effort_level(e: &str) -> String {
    match e.to_lowercase().as_str() {
        "light" => "low".to_string(),
        "extra_high" => "xhigh".to_string(),
        _ => e.to_string(),
    }
}

/// 档位在 `EFFORT_RANK` 中的序号；不认识的词返回 `None`。
fn rank_of(level: &str) -> Option<usize> {
    let v = effort_level(level.to_lowercase().as_str());
    EFFORT_RANK.iter().position(|&l| l == v)
}

/// 在模型支持的档位 `levels` 中找离 `want` 最近的一档（按 `EFFORT_RANK`
/// 排序，距离相同取更高档，绝不会拿 `none` 当替代，除非 `want` 就是
/// `none`）。`levels` 为空、包含 `want`、或 `want` 本身不是已知档位时
/// 原样返回 `want`。模型档位按它自己的叫法返回（`light` 仍是 `light`）。
pub fn nearest_effort(want: &str, levels: &[&str]) -> String {
    let at = match EFFORT_RANK.iter().position(|&l| l == effort_level(want)) {
        Some(i) => i,
        None => return want.to_string(),
    };
    if levels.is_empty() || levels.contains(&want) {
        return want.to_string();
    }
    let mut best = want;
    let mut dist = EFFORT_RANK.len();
    for &l in levels {
        let i = match rank_of(l) {
            Some(i) => i,
            None => continue,
        };
        if l == "none" {
            continue;
        }
        let d = i.abs_diff(at);
        if d < dist || (d == dist && i > at) {
            best = l;
            dist = d;
        }
    }
    best.to_string()
}

/// 一个 gateway key 允许使用的思考档位范围：`min` 到 `max`，按
/// `EFFORT_RANK` 顺序，`""` 表示该端开放。「关思考」在所有档位之下，
/// Codex 的 `persistent` 以及任何不认识的词都在所有档位之上。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EffortRange {
    pub min: String,
    pub max: String,
}

/// 把用户/agent 写的两个端点（最低、最高）清洗成 `EffortRange`。
///
/// 端点可以是 `EFFORT_RANK` 里的档位、厂商别名；`""` / `any` / `open`
/// 表示该端开放；`off` / `none` 只能作最低端（等于不设最低档）。
pub fn clean_effort_range(lowest: &str, highest: &str) -> Result<EffortRange, String> {
    let mut r = EffortRange::default();
    for (input, end, is_min) in [(lowest, "lowest", true), (highest, "highest", false)] {
        let mut v = input.trim().to_lowercase();
        match v.as_str() {
            "" | "any" | "open" => continue,
            "none" | "off" if is_min => continue,
            _ => {}
        }
        v = effort_level(&v);
        let idx = EFFORT_RANK.iter().position(|&l| l == v);
        if idx.map_or(true, |i| i == 0) {
            return Err(format!(
                "the {end} thinking level must be one of {}, or any, not {input:?}",
                EFFORT_RANK[1..].join(", ")
            ));
        }
        if is_min {
            r.min = v;
        } else {
            r.max = v;
        }
    }
    if !r.min.is_empty() && !r.max.is_empty() && r.at(&r.min) > r.at(&r.max) {
        return Err(format!(
            "the lowest thinking level, {}, is above the highest, {}",
            r.min, r.max
        ));
    }
    Ok(r)
}

impl EffortRange {
    /// 范围是否什么都不限制。
    pub fn open(&self) -> bool {
        self.min.is_empty() && self.max.is_empty()
    }

    /// 档位在 `EFFORT_RANK` 中的位置；不认识的词排在最后（任何最高端
    /// 都不会放它通过）。
    fn at(&self, level: &str) -> usize {
        let v = effort_level(level.trim().to_lowercase().as_str());
        EFFORT_RANK
            .iter()
            .position(|&l| l == v)
            .unwrap_or(EFFORT_RANK.len())
    }

    /// `level` 是否高于最高端。
    pub fn above(&self, level: &str) -> bool {
        !self.max.is_empty() && self.at(level) > self.at(&self.max)
    }

    /// `level`（包括关思考）是否低于最低端。
    pub fn below(&self, level: &str) -> bool {
        !self.min.is_empty() && self.at(level) < self.at(&self.min)
    }

    /// `level` 是否落在范围内。
    pub fn holds(&self, level: &str) -> bool {
        !self.above(level) && !self.below(level)
    }

    /// `self` 收进上级 key 的 `outer` 范围里：绝不比它更宽；两者没有
    /// 共同档位时落到离 `outer` 最近的一端。
    pub fn within(&self, outer: &EffortRange) -> EffortRange {
        let mut r = self.clone();
        if !outer.min.is_empty() && (r.min.is_empty() || r.at(&r.min) < r.at(&outer.min)) {
            r.min = outer.min.clone();
        }
        if !outer.max.is_empty() && (r.max.is_empty() || r.at(&r.max) > r.at(&outer.max)) {
            r.max = outer.max.clone();
        }
        if !r.min.is_empty() && !r.max.is_empty() && r.at(&r.min) > r.at(&r.max) {
            if r.max == outer.max {
                r.min = r.max.clone();
            } else {
                r.max = r.min.clone();
            }
        }
        r
    }

    /// 模型支持的档位 `levels` 中，落在范围内的那些（保持模型自己的
    /// 顺序）。若一个都没有：取不高于最高端的最近一档（即最低端之下
    /// 最强的一档），再没有就取模型最低的一档；设了最低端时不把
    /// `none` 算进来，除非模型只有 `none`。
    pub fn of<'a>(&self, levels: &'a [&'a str]) -> Vec<&'a str> {
        if self.open() || levels.is_empty() {
            return levels.to_vec();
        }
        let mut inside: Vec<&'a str> = Vec::new();
        let mut under: Option<&'a str> = None;
        let mut least: Option<&'a str> = None;
        for &l in levels {
            if self.holds(l) {
                inside.push(l);
                continue;
            }
            if l == "none" {
                continue;
            }
            if !self.above(l) && under.map_or(true, |u| self.at(l) > self.at(u)) {
                under = Some(l);
            }
            if least.map_or(true, |m| self.at(l) < self.at(m)) {
                least = Some(l);
            }
        }
        if !inside.is_empty() {
            return inside;
        }
        if let Some(u) = under {
            return vec![u];
        }
        if let Some(m) = least {
            return vec![m];
        }
        levels.to_vec()
    }

    /// 请求要 `level`、模型支持 `levels` 时实际该发的档位：
    /// 范围内且模型能用就原样；高于最高端取范围内允许的最强档，
    /// 低于最低端取最弱档（包括关思考）；模型档位未知时取范围端点。
    /// 空串仍返回空串（其含义由调用方决定）。别名（如 `light`）按它
    /// 对应的标准档位裁剪，但返回模型自己的叫法。
    pub fn fit(&self, level: &str, levels: &[&str]) -> String {
        if self.open() || level.is_empty() {
            return level.to_string();
        }
        let of = self.of(levels);
        if self.holds(level) {
            let near = nearest_effort(level, levels);
            if level == "none"
                || levels.is_empty()
                || of.iter().any(|&x| x == level)
                || of.iter().any(|&x| x == near.as_str())
            {
                return level.to_string();
            }
            return nearest_effort(level, &of);
        }
        if levels.is_empty() {
            return if self.above(level) {
                self.max.clone()
            } else {
                self.min.clone()
            };
        }
        let mut best = "";
        for &l in &of {
            if best.is_empty() || self.above(level) == (self.at(l) > self.at(best)) {
                best = l;
            }
        }
        best.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIVE: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

    fn r(min: &str, max: &str) -> EffortRange {
        EffortRange {
            min: min.into(),
            max: max.into(),
        }
    }

    // 上游 effort_range_test.go TestEffortRangeFits
    #[test]
    fn effort_range_fits() {
        let cases: &[(EffortRange, &str, &[&str], &str)] = &[
            (r("", ""), "max", &FIVE, "max"),
            (r("", ""), "none", &FIVE, "none"),
            (r("", "high"), "max", &FIVE, "high"),
            (r("", "high"), "medium", &FIVE, "medium"),
            (r("", "high"), "none", &FIVE, "none"),
            (r("", "high"), "", &FIVE, ""),
            (r("", "high"), "ultra", &[], "high"),
            (r("", "high"), "persistent", &FIVE, "high"),
            (r("medium", ""), "low", &FIVE, "medium"),
            (r("medium", ""), "none", &FIVE, "medium"),
            (r("medium", ""), "none", &[], "medium"),
            (r("medium", ""), "max", &FIVE, "max"),
            (r("low", "high"), "max", &["low", "medium"], "medium"),
            // 模型没有档位落在范围内：取不高于最高端的最近一档
            (r("medium", "high"), "xhigh", &["low", "xhigh"], "low"),
            (r("high", ""), "none", &["low", "medium"], "medium"),
            // 也没有不高于最高端的：取模型最低一档
            (r("", "low"), "max", &["high", "max"], "high"),
            // 范围包含、但模型没有的档位：按模型最近的档位拟合
            (r("", "high"), "high", &["low", "xhigh"], "low"),
        ];
        for (range, asked, levels, want) in cases {
            assert_eq!(&range.fit(asked, levels), want, "{range:?} {asked:?} of {levels:?}");
        }
        let of_cases: &[(EffortRange, &str, &str)] = &[
            (r("", ""), "none low high", "none low high"),
            (r("", "high"), "none low medium high xhigh max", "none low medium high"),
            (r("low", "high"), "none minimal low medium high xhigh", "low medium high"),
            (r("xhigh", ""), "none low high", "high"),
            (r("", "low"), "high max", "high"),
            (r("", "low"), "", ""),
        ];
        for (range, levels, want) in of_cases {
            let fields: Vec<&str> = if levels.is_empty() { Vec::new() } else { levels.split(' ').collect() };
            assert_eq!(range.of(&fields).join(" "), *want, "{range:?} of {levels}");
        }
    }

    // 上游 effort_range_test.go TestEffortRangeCleaned
    #[test]
    fn effort_range_cleaned() {
        for (low, high, min, max) in [
            ("", "", "", ""),
            ("any", "ANY", "", ""),
            ("low", "High", "low", "high"),
            ("off", "medium", "", "medium"),
            ("none", "", "", ""),
            ("high", "high", "high", "high"),
        ] {
            let got = clean_effort_range(low, high);
            assert_eq!(got, Ok(r(min, max)), "{low:?} {high:?}");
        }
        for (low, high) in [("high", "low"), ("turbo", ""), ("", "turbo"), ("", "off"), ("", "none"), ("--help", "")] {
            assert!(clean_effort_range(low, high).is_err(), "{low:?} {high:?} accepted");
        }
        let err = clean_effort_range("turbo", "").unwrap_err();
        assert!(err.contains("the lowest thinking level must be one of"), "{err}");
        let err = clean_effort_range("high", "low").unwrap_err();
        assert_eq!(err, "the lowest thinking level, high, is above the highest, low");
    }

    // 上游 effort_range_test.go TestEffortRangeWithinItsIssuers
    #[test]
    fn effort_range_within_its_issuers() {
        let outer = r("low", "high");
        for (inner, want) in [
            (r("", ""), r("low", "high")),
            (r("", "max"), r("low", "high")),
            (r("none", "medium"), r("low", "medium")),
            (r("medium", ""), r("medium", "high")),
            (r("xhigh", "max"), r("high", "high")),
            (r("", "minimal"), r("low", "low")),
        ] {
            assert_eq!(inner.within(&outer), want, "{inner:?} within {outer:?}");
        }
        let mut ends: Vec<&str> = vec![""];
        ends.extend_from_slice(&EFFORT_RANK[1..]);
        for &a in &ends {
            for &b in &ends {
                for &c in &ends {
                    for &d in &ends {
                        let (Ok(inner), Ok(outer)) = (clean_effort_range(a, b), clean_effort_range(c, d)) else {
                            continue;
                        };
                        let got = inner.within(&outer);
                        assert!(
                            !EFFORT_RANK.iter().any(|&l| got.holds(l) && !outer.holds(l)),
                            "{inner:?} within {outer:?} is {got:?}"
                        );
                    }
                }
            }
        }
    }

    // 上游 nearest_effort_test.go TestNearestEffort
    #[test]
    fn nearest_effort_picks_the_closest() {
        for (want, levels, got) in [
            ("xhigh", &["low", "medium", "high", "xhigh", "max"][..], "xhigh"),
            ("xhigh", &["low", "high", "max"][..], "max"),
            ("xhigh", &["low", "medium", "high"][..], "high"),
            ("max", &["low", "medium", "high"][..], "high"),
            ("medium", &["low", "high"][..], "high"),
            ("minimal", &["none", "low", "high"][..], "low"),
            ("none", &["low", "high", "max"][..], "low"),
            ("high", &[][..], "high"),
            ("odd", &["low"][..], "odd"),
        ] {
            assert_eq!(nearest_effort(want, levels), got, "{want:?} {levels:?}");
        }
    }

    // 上游 effort_alias_test.go TestNearestEffortTakesVendorWords
    #[test]
    fn nearest_effort_takes_vendor_words() {
        let trae = ["light", "high", "extra_high"];
        for (want, levels, got) in [
            ("low", &trae[..], "light"),
            ("light", &trae[..], "light"),
            ("minimal", &trae[..], "light"),
            ("medium", &trae[..], "high"),
            ("xhigh", &trae[..], "extra_high"),
            ("extra_high", &trae[..], "extra_high"),
            ("max", &trae[..], "extra_high"),
            ("light", &["low", "high"][..], "low"),
            ("extra_high", &["low", "high", "max"][..], "max"),
            ("low", &["low", "high"][..], "low"),
            ("medium", &["low", "high", "max"][..], "high"),
        ] {
            assert_eq!(nearest_effort(want, levels), got, "{want:?} {levels:?}");
        }
    }

    #[test]
    fn range_fit_keeps_vendor_words() {
        // 范围 [low, xhigh]，模型只支持 Trae 的 light / extra_high：
        // high 在范围内，模型最近的档位（extra_high）也在范围内 → 原样发 high
        let range = r("low", "xhigh");
        assert_eq!(range.fit("high", &["light", "extra_high"]), "high");
        // 不认识的词在范围之上 → 取范围内最强档（按别名的标准排名）extra_high
        assert_eq!(range.fit("lower", &["light", "extra_high"]), "extra_high");
        // 请求 extra_high：范围包含别名对应的 xhigh 且模型支持 → 原样
        assert_eq!(range.fit("extra_high", &["light", "extra_high"]), "extra_high");
        // max 高于最高端 xhigh：取范围内最强档 = extra_high
        assert_eq!(range.fit("max", &["light", "extra_high"]), "extra_high");
        // 范围 [high, max] 排除 light：请求 low（低于最低端）→ 取最弱可用档
        let top = r("high", "max");
        assert_eq!(top.fit("low", &["light", "extra_high"]), "extra_high");
        assert_eq!(top.fit("minimal", &["light", "extra_high"]), "extra_high");
    }
}
