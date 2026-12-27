//! 数值钳制与文本解析：金额/配额卡只接受可写成 JSON 的有限数。
//!
//! 移植自 magpie `internal/provider/amount.go` 的 `amountMost` / `isAmount`
//! / `parseAmount` / `roundTo`（提交 `ab870eb0` / `5859020e`，2026-12-27：
//! NaN/Inf 或 1e303 这类数会污染整张卡片的 JSON 序列化）。
//! 同时对齐 `internal/catalog/live.go` 的 `PriceMost`（`Price.Within`）。

/// 任何厂商都可能报出的金额上限；离 f64 的尽头足够远，乘以一百万或做
/// 直线拟合后仍是有限数。
pub const AMOUNT_MOST: f64 = 1e100;

/// 每百万 token 的美元报价上限（`PriceMost`）。
pub const PRICE_MOST: f64 = 1e6;

/// `n` 能否作为一个金额：不是 NaN、不是无穷，绝对值不超过 `AMOUNT_MOST`。
pub fn is_amount(n: f64) -> bool {
    n.is_finite() && n.abs() <= AMOUNT_MOST
}

/// 把文本解析成金额：`str::parse::<f64>` 单独会接受 `NaN` / `Infinity`，
/// 所以解析后必须再过 [`is_amount`]。
pub fn parse_amount(s: &str) -> Option<f64> {
    let n = s.trim().parse::<f64>().ok()?;
    is_amount(n).then_some(n)
}

/// 判断一个价格各部分（含阶梯价 `tiers`）是否都在 `0..=most` 内；NaN
/// 两边都不满足，自然被拒。对应 `Price.Within(most)`；`most` 通常传
/// [`PRICE_MOST`]。
pub fn price_within(parts: &[f64], tiers: &[&[f64]], most: f64) -> bool {
    let ok = |vs: &[f64]| vs.iter().all(|&v| v >= 0.0 && v <= most);
    ok(parts) && tiers.iter().all(|t| ok(t))
}

/// 四舍五入到 `1/per`；数值太大（`|v| >= 2^53`）没有这么小的部分，
/// 原样返回。
pub fn round_to(v: f64, per: f64) -> f64 {
    if v.abs() >= (1u64 << 53) as f64 {
        return v;
    }
    (v * per).round() / per
}

#[cfg(test)]
mod tests {
    use super::*;

    // 上游 amount_test.go TestAmountsAreNumbers 的向量
    #[test]
    fn amounts_must_be_finite_and_bounded() {
        for bad in ["NaN", "nan", "Inf", "+Inf", "-Infinity", "infinity", "1e303"] {
            assert_eq!(parse_amount(bad), None, "{bad}");
        }
        assert!(!is_amount(f64::NAN));
        assert!(!is_amount(f64::INFINITY));
        assert!(!is_amount(f64::NEG_INFINITY));
        assert!(!is_amount(1e303));
        assert!(is_amount(1e100));
        assert!(is_amount(0.0));
        for (s, want) in [("12.5", 12.5), ("3300", 3300.0), (" 1e12 ", 1e12), ("-3.25", -3.25)] {
            assert_eq!(parse_amount(s), Some(want), "{s}");
        }
        assert_eq!(parse_amount("not a number"), None);
    }

    #[test]
    fn price_parts_and_tiers_within_bounds() {
        assert!(price_within(&[1.5, 6.0, 0.0, 0.0, 0.0], &[], PRICE_MOST));
        assert!(price_within(&[0.0; 5], &[&[1.0, 2.0, 0.0, 0.0, 0.0]], PRICE_MOST));
        assert!(!price_within(&[1.0, PRICE_MOST + 1.0, 0.0, 0.0, 0.0], &[], PRICE_MOST));
        assert!(!price_within(&[1.0, -0.1, 0.0, 0.0, 0.0], &[], PRICE_MOST));
        assert!(!price_within(&[f64::NAN, 0.0, 0.0, 0.0, 0.0], &[], PRICE_MOST));
        assert!(!price_within(&[0.0; 5], &[&[0.0, 0.0, f64::INFINITY, 0.0, 0.0]], PRICE_MOST));
    }

    #[test]
    fn round_to_keeps_huge_values_whole() {
        assert_eq!(round_to(1.23456, 100.0), 1.23);
        assert_eq!(round_to(-1.235, 100.0), -1.24);
        let huge = (1u64 << 53) as f64;
        assert_eq!(round_to(huge, 100.0), huge);
        assert_eq!(round_to(huge + 2.0, 2.0), huge + 2.0);
    }
}
