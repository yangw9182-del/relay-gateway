//! 配置注册表：把 `gateway_config.json` 读成内存中的索引，并支持热重载。
//!
//! 索引结构是为"一次请求要在 16000 组里挑账号"设计的：
//! - `path_index`：入口前缀 → 组 id（哈希查找，不做线性扫描）
//! - `model_index`：归一模型 key → 组的索引集合（用于"这个名字到底有没有货"）
//! 二者都是只读快照，重建时整体替换，读路径无锁。
//!
//! v0.2.570：`model_rules` 单条规则归一抽成 `clean_model_rule`（trim + 剥前导 BOM + 再 trim），
//! `wildcard_rule` 通配判定与 `wildcard_anywhere` 具体规则过滤共用同一口径，常规无 BOM 规则行为不变。
//!
//! v0.2.662：`GroupView::match_model` 抽出 `v662_rewrite_target` 并把显式 `model_rewrite`
//! 匹配移到 `models_inventory` 的 `inv_map` 之前，避免库存反查覆盖配置改写；新增单测
//! `v662_match_model_rewrite_wins_over_inventory_inv_map`。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gw_core::config::{GatewayConfig, Group};
use gw_core::model::{key_set, model_key};
use parking_lot::RwLock;
use serde::Deserialize;
use serde_json::Value;

/// 一个组的模型清单。
///
/// 单独打包成一层是为了**跨组共享**：1.5 万组里只有约 1200 种"模型清单签名"，
/// 其中 1.16 万组连一条模型声明都没有。逐组各存一份 `HashSet`/`Vec`/`HashMap`
/// 要吃掉十几 MB 的哈希桶和重复字符串；按内容去重后同一份只留一个实例。
#[derive(Debug, Default)]
pub struct GroupModels {
    /// 该组认识的模型 key（站方清单 ∪ 账号声明 ∪ 改写目标）
    pub known_keys: HashSet<String>,
    /// 该组对外可用的模型名（用于 /v1/models 汇总）
    pub model_names: Vec<String>,
    pub rewrite_keys: HashMap<String, String>,
    /// 站方真实 `/models` 清单：归一 key → 站内真实写法。
    ///
    /// 为什么要单独存：配置里的声明会过时（站方改名/加版本尾巴），
    /// 而 `models_inventory.json` 是拉取那一刻站方自己说的。命中时要把
    /// **站内真实写法**发上去，否则上游按错名字路由直接 404。
    pub inv_keys: HashMap<String, String>,
}

/// 按内容去重模型清单的池子（只在构建快照时使用，构建完即可丢弃）。
#[derive(Default)]
pub struct ModelsDedup {
    table: HashMap<u64, Vec<Arc<GroupModels>>>,
}

impl ModelsDedup {
    /// 内容相同返回同一个 `Arc`；哈希只用来分桶，命中后仍做全字段比对，
    /// 所以不存在"哈希碰撞把两份不同清单合成一份"的风险。
    pub fn intern(&mut self, m: GroupModels) -> Arc<GroupModels> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut ks: Vec<&String> = m.known_keys.iter().collect();
        ks.sort();
        ks.hash(&mut h);
        m.model_names.hash(&mut h);
        let mut rk: Vec<(&String, &String)> = m.rewrite_keys.iter().collect();
        rk.sort();
        rk.hash(&mut h);
        let mut ik: Vec<(&String, &String)> = m.inv_keys.iter().collect();
        ik.sort();
        ik.hash(&mut h);
        let h = h.finish();
        if let Some(cands) = self.table.get(&h) {
            for c in cands {
                if c.known_keys == m.known_keys
                    && c.model_names == m.model_names
                    && c.rewrite_keys == m.rewrite_keys
                    && c.inv_keys == m.inv_keys
                {
                    return c.clone();
                }
            }
        }
        let arc = Arc::new(m);
        self.table.entry(h).or_default().push(arc.clone());
        arc
    }

    pub fn distinct(&self) -> usize {
        self.table.values().map(|v| v.len()).sum()
    }
}

/// 一个组的只读快照（一次请求反复读，避免重复解析 JSON）。
#[derive(Debug)]
pub struct GroupView {
    pub id: String,
    pub cfg: Group,
    pub enabled: bool,
    pub path: Option<String>,
    pub chat_url: String,
    pub models_url: String,
    /// 模型清单（与内容相同的其它组共享同一个实例）
    pub models: Arc<GroupModels>,
    /// 该组是否声明了免费模型（`:free` / `-free` / `_free` 尾巴）。
    /// 供「同一模型免费额度优先」加权使用；不参与 `to_config()`，不影响配置文件。
    pub has_free_models: bool,
}

impl GroupView {
    fn build(
        id: String,
        cfg: Group,
        inv: Option<HashMap<String, String>>,
        dedup: &mut ModelsDedup,
    ) -> Self {
        let enabled = cfg.is_enabled();
        let path = cfg.route_path();
        let chat_url = cfg.chat_url();
        let models_url = cfg.models_url();

        let mut names: Vec<String> = cfg.upstream_models();
        for a in &cfg.accounts {
            names.extend(a.models());
        }
        if let Some(rw) = cfg.model_rewrite.as_ref() {
            names.extend(rw.keys().cloned());
            for v in rw.values() {
                if let Some(s) = v.as_str() {
                    if !s.trim().is_empty() {
                        names.push(s.trim().to_string());
                    }
                }
            }
        }
        names.retain(|n| !n.trim().is_empty());
        names.sort();
        names.dedup();
        let has_free_models = names
            .iter()
            .any(|n| gw_core::model::is_free_model(n))
            || inv
                .as_ref()
                .map(|m| m.keys().any(|k| gw_core::model::is_free_model(k)))
                .unwrap_or(false);

        let mut known_keys = key_set(names.iter().map(|s| s.as_str()));

        let mut rewrite_keys = HashMap::new();
        if let Some(rw) = cfg.model_rewrite.as_ref() {
            for (k, v) in rw {
                if let Some(t) = v.as_str() {
                    if !t.trim().is_empty() {
                        rewrite_keys.insert(model_key(k), t.trim().to_string());
                    }
                }
            }
        }

        let inv_keys = inv.unwrap_or_default();
        // 站方清单里的名字也算"这组认识它"——配置声明常常滞后于站方
        for k in inv_keys.keys() {
            known_keys.insert(k.clone());
        }

        let models = dedup.intern(GroupModels {
            known_keys,
            model_names: names,
            rewrite_keys,
            inv_keys,
        });

        Self {
            id,
            cfg,
            enabled,
            path,
            chat_url,
            models_url,
            models,
            has_free_models,
        }
    }

    /// 站方 `/models` 清单里这个模型的真实写法（`inv_map`）。
    pub fn inv_map(&self, model: &str) -> Option<&str> {
        let inv_keys = &self.models.inv_keys;
        if inv_keys.is_empty() {
            return None;
        }
        let k = model_key(model);
        if let Some(hit) = inv_keys.get(&k) {
            return Some(hit.as_str());
        }
        let vk = gw_core::model::strip_version_tail(&k);
        let gk = gw_core::model::grade_key(&k);
        for (ik, iv) in inv_keys {
            if gw_core::model::strip_version_tail(ik) == vk || gw_core::model::grade_key(ik) == gk {
                return Some(iv.as_str());
            }
        }
        None
    }

    pub fn enabled_accounts(&self) -> impl Iterator<Item = (usize, &gw_core::config::Account)> {
        self.cfg
            .accounts
            .iter()
            .enumerate()
            .filter(|(_, a)| a.is_enabled())
    }

    pub fn n_enabled_accounts(&self) -> usize {
        self.enabled_accounts().count()
    }

    /// 该组是否"声明"了这个模型（不做通配判断）。
    pub fn claims_model(&self, model: &str) -> bool {
        let known = &self.models.known_keys;
        if known.is_empty() {
            return false;
        }
        let k = model_key(model);
        if known.contains(&k) {
            return true;
        }
        if let Some(w) = self.wildcard_rule(model) {
            let _ = w;
            return true;
        }
        false
    }

    /// glob 通配命中（受全局 `wildcard_fallback` 与组级开关控制）。
    pub fn wildcard_rule(&self, model: &str) -> Option<String> {
        let rules = self.cfg.model_rules.as_ref()?;
        rules
            .iter()
            .find(|r| clean_model_rule(r).is_some_and(|rule| gw_core::model::glob_match(rule, model)))
            .cloned()
    }

    /// v0.2.662：显式 `model_rewrite` 命中优先于站方清单 `inv_map`（含版本尾巴归一）。
    /// 旧内联逻辑：先精确 `rewrite_keys.get(&k)`，再按 `strip_version_tail` 归一 key 找第一条。
    /// 纯 `&str`/map 查找，无算术溢出，与旧内联逐位一致。
    fn v662_rewrite_target(
        model: &str,
        rewrite_keys: &HashMap<String, String>,
    ) -> Option<String> {
        let k = model_key(model);
        if let Some(dst) = rewrite_keys.get(&k) {
            return Some(dst.clone());
        }
        let sk = model_key(&gw_core::model::strip_version_tail(model));
        if !sk.is_empty() {
            for (src_key, dst) in rewrite_keys {
                if src_key == &sk {
                    return Some(dst.clone());
                }
            }
        }
        None
    }

    /// 解析该组处理这个模型时应发给上游的真实模型名；不支持返回 None。
    pub fn match_model(&self, model: &str, acct_idx: usize, wildcard_on: bool) -> Option<String> {
        if model.trim().is_empty() {
            return Some(String::new());
        }
        let k = model_key(model);
        let acct = self.cfg.accounts.get(acct_idx);

        if let Some(a) = acct {
            let lst = a.models();
            if !lst.is_empty() {
                if lst.iter().any(|m| m == model) {
                    return Some(model.to_string());
                }
                if !k.is_empty() {
                    if let Some(hit) = lst.iter().find(|m| model_key(m) == k) {
                        return Some(hit.clone());
                    }
                }
                // 版本尾巴 / 站内后缀 / 档位 三级别名
                let ks = model_key(&gw_core::model::strip_version_tail(model));
                if let Some(hit) = lst
                    .iter()
                    .find(|m| model_key(&gw_core::model::strip_version_tail(m)) == ks)
                {
                    return Some(hit.clone());
                }
                let ak = model_key(&gw_core::model::strip_version_tail(
                    &gw_core::model::strip_relay_junk(model),
                ));
                if let Some(hit) = lst.iter().find(|m| {
                    model_key(&gw_core::model::strip_version_tail(
                        &gw_core::model::strip_relay_junk(m),
                    )) == ak
                }) {
                    return Some(hit.clone());
                }
                let gk = gw_core::model::grade_key(model);
                if let Some(hit) = lst.iter().find(|m| gw_core::model::grade_key(m) == gk) {
                    return Some(hit.clone());
                }
            }
        }

        let up = &self.cfg;
        let up_models = up.upstream_models();
        if !up_models.is_empty() {
            if up_models.iter().any(|m| m == model) {
                return Some(model.to_string());
            }
            if !k.is_empty() {
                if let Some(hit) = up_models.iter().find(|m| model_key(m) == k) {
                    return Some(hit.clone());
                }
            }
            let ks = model_key(&gw_core::model::strip_version_tail(model));
            if let Some(hit) = up_models
                .iter()
                .find(|m| model_key(&gw_core::model::strip_version_tail(m)) == ks)
            {
                return Some(hit.clone());
            }
            let ak = model_key(&gw_core::model::strip_version_tail(
                &gw_core::model::strip_relay_junk(model),
            ));
            if let Some(hit) = up_models.iter().find(|m| {
                model_key(&gw_core::model::strip_version_tail(
                    &gw_core::model::strip_relay_junk(m),
                )) == ak
            }) {
                return Some(hit.clone());
            }
            let gk = gw_core::model::grade_key(model);
            if let Some(hit) = up_models.iter().find(|m| gw_core::model::grade_key(m) == gk) {
                return Some(hit.clone());
            }
        }

        // v0.2.662：显式模型改写优先于站方清单，避免失效/过期的 inv_map 覆盖 model_rewrite。
        if let Some(dst) = Self::v662_rewrite_target(model, &self.models.rewrite_keys) {
            return Some(dst);
        }

        // 站方真实 /models 清单命中 → 用站内写法转发（比配置里的声明更新）
        if let Some(real) = self.inv_map(model) {
            return Some(real.to_string());
        }

        // glob 通配：命中即原名转发
        if wildcard_on && self.wildcard_rule(model).is_some() {
            return Some(model.to_string());
        }

        // 两边都没有清单 = 视为任意模型都支持（兼容老配置/自建站）
        if self.models.known_keys.is_empty() {
            return Some(model.to_string());
        }
        None
    }
}

/// 配置快照。
pub struct Snapshot {
    /// 顶层标量字段（entry_key / balance_pool / …）。
    ///
    /// **`cfg.groups` 在这里是空的**：组的原始 `Value` 树只保留解析失败的残条
    /// （见 `raw_parsed`），成功解析的组只以 `GroupView` 形式存在一份。
    /// 1.5 万组时，"Value 树 + 解析结构"两份并存要多吃几十 MB，而写盘时可以
    /// 由 `GroupView::cfg` 无损序列化回去（`roundtrip` 子命令逐字段校验过）。
    pub cfg: GatewayConfig,
    pub groups: Vec<Arc<GroupView>>,
    /// 配置文件里"组"的总条数（含解析失败被跳过的），写入护栏用它判掉残。
    pub raw_groups: usize,
    /// 解析失败被跳过的组原始值（正常配置下为空；留着是为了写盘时不丢数据）。
    pub unparsed: Vec<(String, Value)>,
    pub path_index: HashMap<String, usize>,
    model_index: HashMap<String, Vec<usize>>,
    pub canonical_models: Vec<String>,
    /// 没有任何模型清单的组（视为"任意模型都支持"，兼容老配置）
    pub no_manifest: Vec<usize>,
    /// 带通配规则的组
    pub wildcard_groups: Vec<usize>,
    /// 全池"真实出现过"的模型 key（配置声明 ∪ 各站 /models 抓取清单）。
    ///
    /// 为什么必须有它：有 14920 个组没有任何模型清单（老配置/自建站），它们对
    /// "任何模型名"都返回支持。少了这道闸，一个打错的模型名会被这上万家站逐个
    /// 转发，单请求烧满超时后客户端只看到 `TimeoutError`，完全不知道为什么。
    pub known_models: HashSet<String>,
    pub alias_map: Vec<(String, Vec<String>)>,
    /// 入口组索引（`sensenova` 优先，否则第一个启用组）。别名与"主力优先"都看它。
    pub entry_gid: Option<usize>,
    /// 主力组集合：入口组 + 所有 `tier=fast` 的启用组（每日额度/免费额度站）。
    pub primary_set: HashSet<usize>,
    /// 主力组的**确定顺序**：入口组在最前，其余按配置顺序。
    ///
    /// 不能用 `HashSet` 遍历顺序来排——那是随机的，同一请求两次运行可能
    /// 先撞 A 站再撞 B 站，排队延迟抖动且不可复现。
    pub primary_order: Vec<usize>,
    pub loaded_at: u64,
    pub file_mtime: u64,
    /// v0.2.666：`models_inventory.json` 抓取时间（epoch 秒；无清单时为 0）。
    pub inventory_fetched_at: u64,
    /// v0.2.666：当日免费模型集合（归一 key；来自库存清单里带免费标记的写法）。
    pub free_today: HashSet<String>,
    pub source: PathBuf,
}

impl Snapshot {
    /// 把内存里的组视图拼回完整配置（写盘 / 交给 Python 侧用）。
    ///
    /// 解析成功的组按原顺序由 `GroupView::cfg` 序列化回去（`extra` 收了所有
    /// 未识别字段，因此是无损的）；解析失败的组用原始 `Value` 原样补回，
    /// 宁可让它继续坏着，也不能因为"Rust 看不懂"就把用户的配置删掉。
    pub fn to_config(&self) -> GatewayConfig {
        let mut cfg = self.cfg.clone();
        let mut map: serde_json::Map<String, Value> = serde_json::Map::with_capacity(self.groups.len());
        for g in &self.groups {
            match serde_json::to_value(&g.cfg) {
                Ok(v) => {
                    map.insert(g.id.clone(), v);
                }
                Err(e) => tracing::warn!(group = %g.id, error = %e, "组序列化失败，写盘时跳过"),
            }
        }
        for (id, raw) in &self.unparsed {
            map.insert(id.clone(), raw.clone());
        }
        cfg.groups = map;
        cfg
    }

    /// 诊断用：`model_index` 的键数与条目总数。
    pub fn model_index_len(&self) -> usize {
        self.model_index.len()
    }

    pub fn model_index_capacity(&self) -> usize {
        self.model_index.values().map(|v| v.len()).sum()
    }

    pub fn group(&self, gid: &str) -> Option<&Arc<GroupView>> {
        // v0.2.555：gid 容忍首尾空白与前导 `/`（正常 id 逐字节不变），与 path_index 口径一致。
        let g = gid.trim();
        let bare = g.trim_start_matches('/');
        let slash = format!("/{bare}");
        self.path_index
            .get(g)
            .or_else(|| self.path_index.get(bare))
            .or_else(|| self.path_index.get(&slash))
            .and_then(|i| self.groups.get(*i))
    }

    pub fn group_by_idx(&self, idx: usize) -> Option<&Arc<GroupView>> {
        self.groups.get(idx)
    }

    /// 入口前缀 → 组。长前缀优先，避免 `/v1` 抢先匹配 `/v1beta`。
    /// 组 id → 组下标（探测/后台任务按 id 回查用）。
    pub fn index_of(&self, gid: &str) -> Option<usize> {
        // v0.2.555：与 `group` 同一归一：先去首尾空白，再试原样 / 补一个前导 `/`。
        let g = gid.trim();
        let bare = g.trim_start_matches('/');
        let slash = format!("/{bare}");
        self.path_index
            .get(g)
            .or_else(|| self.path_index.get(bare))
            .or_else(|| self.path_index.get(&slash))
            .copied()
    }

    pub fn resolve_path(&self, path: &str) -> Option<&Arc<GroupView>> {
        if let Some(i) = self.path_index.get(path) {
            return self.groups.get(*i);
        }
        let mut best: Option<(usize, usize)> = None; // (前缀长度, 索引)
        for (p, i) in &self.path_index {
            if p != "/" && path.starts_with(p.as_str()) {
                let next = path.as_bytes().get(p.len()).copied();
                if next.is_none() || next == Some(b'/') {
                    let len = p.len();
                    if best.is_none_or(|(bl, _)| len > bl) {
                        best = Some((len, *i));
                    }
                }
            }
        }
        best.and_then(|(_, i)| self.groups.get(i))
    }

    /// 任何组是否声明了这个模型。
    pub fn any_claims(&self, model: &str) -> bool {
        let k = model_key(model);
        if k.is_empty() {
            return false;
        }
        self.model_index.contains_key(&k)
    }

    /// 用索引做候选组预筛：声明了该模型的组 + 通配组 + 无清单组。
    pub fn candidate_groups(&self, model: &str) -> Vec<usize> {
        let k = model_key(model);
        let mut out: Vec<usize> = self
            .model_index
            .get(&k)
            .cloned()
            .unwrap_or_default();
        if out.is_empty() {
            // 模型归一 key 没直接命中时，退一步用"档位/版本剥离"再查一次
            let gk = gw_core::model::grade_key(model);
            if !gk.is_empty() {
                if let Some(v) = self.model_index.get(&gk) {
                    out.extend(v.iter().copied());
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn alias_targets(&self, model: &str) -> Vec<String> {
        let k = model_key(model);
        if k.is_empty() {
            return Vec::new();
        }
        for (src, dst) in &self.alias_map {
            if model_key(src) == k {
                return dst.clone();
            }
        }
        Vec::new()
    }

    /// 这个模型名"到底有没有站真的有货"。
    ///
    /// 三条认定路径（与生产网关一致）：
    /// 1. 出现在某站真实 `/models` 清单 / 配置声明里（`known_models`）；
    /// 2. 被某个**具体**的 `model_rules` 通配规则接住（纯 `*` 不算——那等于什么都接）；
    /// 3. 配置显式开了 `allow_unknown_model`（兼容自建站）。
    ///
    /// 注意这里**不看** `no_manifest`：那些组声称支持一切，正是它们让错名字烧穿墙钟。
    pub fn model_known(&self, model: &str) -> bool {
        if self.cfg.allow_unknown_model.unwrap_or(false) {
            return true;
        }
        let k = model_key(model);
        if k.is_empty() {
            return false;
        }
        if self.known_models.contains(&k) {
            return true;
        }
        // 版本尾巴/档位剥离后再认一次（客户端常带 -2024-11-20 之类的尾巴）
        let k2 = model_key(&gw_core::model::strip_version_tail(model));
        if !k2.is_empty() && self.known_models.contains(&k2) {
            return true;
        }
        let k3 = gw_core::model::grade_key(model);
        if !k3.is_empty() && self.known_models.contains(&k3) {
            return true;
        }
        self.wildcard_anywhere(model)
    }

    /// 是否有任一启用组用**具体**的 `model_rules` 规则接住这个模型名。
    pub fn wildcard_anywhere(&self, model: &str) -> bool {
        let ml = model.to_lowercase();
        for i in &self.wildcard_groups {
            let Some(g) = self.groups.get(*i) else {
                continue;
            };
            let Some(rules) = g.cfg.model_rules.as_ref() else {
                continue;
            };
            // 纯 "*" 规则等于"什么都接"，不构成对某个模型名的声明
            let specific: Vec<&str> = rules
                .iter()
                .filter_map(|r| clean_model_rule(r))
                .filter(|r| !r.trim_matches('*').trim().is_empty())
                .collect();
            if specific.is_empty() {
                continue;
            }
            // 组级 `wildcard_fallback` 不是强类型字段，从 extra 里取
            let wf = g
                .cfg
                .extra
                .get("wildcard_fallback")
                .and_then(Value::as_bool)
                .or(self.cfg.wildcard_fallback)
                .unwrap_or(true);
            if wf && specific.iter().any(|r| gw_core::model::glob_match(r, &ml)) {
                return true;
            }
        }
        false
    }

    /// 该名字是否在对外精选清单 `exposed_models` 里（只看清单，不看是否真有货）。
    pub fn exposed_listed(&self, model: &str) -> bool {
        let k = model_key(model);
        if k.is_empty() {
            return false;
        }
        self.cfg
            .exposed_models
            .as_ref()
            .is_some_and(|lst| lst.iter().any(|m| model_key(m) == k))
    }

    /// 入口组（主力）。别名改写与溢出白名单都以它为准。
    pub fn entry(&self) -> Option<&Arc<GroupView>> {
        self.entry_gid.and_then(|i| self.groups.get(i))
    }

    pub fn entry_id(&self) -> Option<&str> {
        self.entry().map(|g| g.id.as_str())
    }

    /// 该组是否属于"主力"（入口组或 tier=fast）。
    pub fn is_primary(&self, gi: usize) -> bool {
        self.primary_set.contains(&gi)
    }

    /// 主力组对某模型是否还有没冷却的账号（`primary_has_live`）。
    ///
    /// 只查入口组：语义是"商汤还有余量就先别走别的站"。判定还要看
    /// 账号×模型黑名单——站方 `/models` 挂着这个模型但 chat 一直回 404 时，
    /// 光看清单会让路由误以为主力还行，请求带着死模型名逐个撞 404。
    pub fn primary_has_live(&self, state: &crate::state::State, model: &str) -> bool {
        let Some(g) = self.entry() else {
            return false;
        };
        if !g.enabled {
            return false;
        }
        let now = crate::state::now_millis();
        let mkey = model_key(model);
        let wildcard_on = self.cfg.wildcard_fallback.unwrap_or(true);
        for (idx, acct) in g.enabled_accounts() {
            if g.match_model(model, idx, wildcard_on).is_none() {
                continue;
            }
            match state.acct_existing(&g.id, &acct.name) {
                Some(st) => {
                    if st.is_hard_cooled(now) || st.model_blocked(&mkey, now) {
                        continue;
                    }
                    return true;
                }
                None => return true,
            }
        }
        false
    }

    /// 该模型是否被全池任何一方认识（`any_supports`）。
    ///
    /// 与 `model_known` 的区别：这里**包含**"无清单组=任意模型都支持"的宽松放行，
    /// 用于决定拿到不认识的模型名时是"严格过滤"还是"原名转发赌一把"。
    pub fn any_supports(&self, model: &str) -> bool {
        if model.trim().is_empty() {
            return true;
        }
        if self.model_known(model) {
            return true;
        }
        // 有启用组完全没写清单 → 它声称支持一切，按宽松语义算"认识"
        self.no_manifest
            .iter()
            .any(|i| self.groups.get(*i).is_some_and(|g| g.enabled))
    }

    /// 拼写建议（编辑距离 ≤2 的已知模型）。
    pub fn suggest(&self, model: &str, limit: usize) -> Vec<String> {
        let k = model_key(model);
        let mut scored: Vec<(usize, &String)> = self
            .canonical_models
            .iter()
            .filter_map(|m| {
                let mk = model_key(m);
                if mk.is_empty() {
                    return None;
                }
                let d = edit_distance(&k, &mk);
                (d <= 2 || mk.contains(&k) || k.contains(&mk)).then_some((d, m))
            })
            .collect();
        // 同分同长度时按名称字典序决胜，避免结果依赖调用方/上游顺序（纯确定性加固）。
        scored.sort_by_key(|(d, m)| (*d, m.len(), (*m).clone()));
        scored.into_iter().take(limit).map(|(_, m)| m.clone()).collect()
    }
}

/// v0.2.570（仅新增纯函数）：`model_rules` 单条规则归一。先 trim 首尾空白，再剥一个前导 UTF-8 BOM
/// （配置被记事本改写后常见）并再 trim；空串或纯空白返回 None（与旧过滤器
/// `!r.trim().is_empty()` 同口径）。无 BOM 的常规规则返回的切片与旧 `r.trim()` 逐字节一致。
fn clean_model_rule(raw: &str) -> Option<&str> {
    let t = raw.trim();
    let t = t.strip_prefix('\u{feff}').unwrap_or(t).trim();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// v0.2.585：替换配置时的组数骤降守卫（旧 `old_n >= 200 && new_n * 100 < old_n * 98`）。
///
/// 常规有限组数与原式逐位一致；两侧乘法改为饱和乘，避免极端组数在 debug 下溢出 panic
/// （饱和后 `new_n` 侧先到 `usize::MAX`，不会误判为骤降）。
fn v585_groups_dropped(old_n: usize, new_n: usize) -> bool {
    old_n >= 200 && new_n.saturating_mul(100) < old_n.saturating_mul(98)
}

/// v0.2.654：`Registry::reload_if_changed` 的「无需重载」判定 `disk == 0 || disk == file_mtime` 抽成纯函数。
///
/// 与旧内联式逐位一致：
/// - `disk == 0`（mtime 不可用 / 读取失败回落 0）→ `true`（不重载，保留当前快照）；
/// - `disk == file_mtime`（磁盘文件未变）→ `true`（不重载）；
/// - 其余（`disk != 0` 且 `disk != file_mtime`，含任一侧 `u64::MAX`）→ `false`（应尝试重载）。
/// 纯 `u64` 比较，不参与算术，无溢出、无回绕、无非有限值（NaN/Inf）路径。
pub fn v654_mtime_unchanged(disk: u64, file_mtime: u64) -> bool {
    disk == 0 || disk == file_mtime
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// v0.2.666：模型名是否带免费标记（免费后缀 `:free`/`-free`/`_free`，
/// 或 `[free]`/`(free)`/`/free` 等常见站方写法）。纯字符串判定。
pub fn v666_free_marker(raw: &str) -> bool {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return false;
    }
    if gw_core::model::is_free_model(&s) {
        return true;
    }
    if s.contains("[free]") || s.contains("(free)") || s.contains("（free）") {
        return true;
    }
    s.split('/').any(|seg| seg.trim() == "free")
}

/// v0.2.666：免费模型的基础归一 key（剥掉 `[free]`/`(free)`/`（free）` 与
/// `/free` 路径段后再走 `model_key`，使同一模型的免费写法与普通写法归并）。
fn v666_free_base_key(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    let s = s
        .replace("[free]", " ")
        .replace("(free)", " ")
        .replace("（free）", " ");
    let segs: Vec<&str> = s
        .split('/')
        .map(str::trim)
        .filter(|seg| !seg.is_empty() && *seg != "free")
        .collect();
    model_key(&segs.join("/"))
}

/// v0.2.666：免费来源判定（纯函数）。
///
/// 优先级：模型名自带免费后缀/标记 → `"suffix"`；当日库存免费集合命中归一 key →
/// `"inventory_today"`；上游组声明了免费模型（`upstream_free`）→ `"upstream"`；
/// 否则 `"none"`。
pub fn free_source_of(
    model: &str,
    free_today: &HashSet<String>,
    upstream_free: bool,
) -> &'static str {
    if v666_free_marker(model) {
        return "suffix";
    }
    let k = model_key(model);
    if !k.is_empty() && free_today.contains(&k) {
        return "inventory_today";
    }
    if upstream_free {
        return "upstream";
    }
    "none"
}

/// v0.2.666：是否当日免费（纯函数，口径同 [`free_source_of`]）。
pub fn is_free_today(model: &str, free_today: &HashSet<String>, upstream_free: bool) -> bool {
    free_source_of(model, free_today, upstream_free) != "none"
}

/// v0.2.666：解析库存 `at` 字段（数字 epoch 秒/毫秒，或本地时间字符串）。
fn v666_parse_inv_at(v: Option<&Value>) -> Option<u64> {
    use chrono::TimeZone;
    let norm = |n: u64| -> u64 {
        // 毫秒 epoch（> 1e12）折算成秒。
        if n > 1_000_000_000_000 {
            n / 1000
        } else {
            n
        }
    };
    match v? {
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                return Some(norm(u));
            }
            let f = n.as_f64()?;
            if f.is_finite() && f > 0.0 {
                Some(norm(f.floor() as u64))
            } else {
                None
            }
        }
        Value::String(s) => {
            let s = s.trim();
            if s.is_empty() {
                return None;
            }
            if let Ok(u) = s.parse::<u64>() {
                return Some(norm(u));
            }
            for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d"] {
                if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s, fmt) {
                    return chrono::Local
                        .from_local_datetime(&naive)
                        .earliest()
                        .map(|d| d.timestamp().max(0) as u64);
                }
            }
            if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
                return d
                    .and_hms_opt(0, 0, 0)
                    .and_then(|naive| chrono::Local.from_local_datetime(&naive).earliest())
                    .map(|d| d.timestamp().max(0) as u64);
            }
            None
        }
        _ => None,
    }
}

/// v0.2.666：库存清单完整解析结果（组清单 + 抓取时间 + 当日免费模型集合）。
pub struct InventoryData {
    pub groups: HashMap<String, HashMap<String, String>>,
    pub fetched_at: u64,
    pub free_today: HashSet<String>,
}

/// 读取同目录的 `models_inventory.json`（各站真实 `/models` 抓取结果），
/// 把里面出现过的模型名归一成 key 集合（旧签名包装，保留给既有调用/测试）。
#[allow(dead_code)]
fn load_inventory(source: &Path) -> Option<HashMap<String, HashMap<String, String>>> {
    load_inventory_full(source).map(|d| d.groups)
}

/// v0.2.666：完整读取库存清单——除组模型映射外，还记录 `fetched_at`
/// （顶层 `at` 优先，回落组级 `at` 最大值，再回落文件 mtime）与当日免费模型集合。
///
/// 结构：`{"at": "...", "groups": {"<gid>": {"models": ["a","b"] | [{"id":"a"}], "at": 1.7e9}}}`
/// 文件不存在/损坏都返回 None——它只是"认知边界"的加强，不是必需品。
fn load_inventory_full(source: &Path) -> Option<InventoryData> {
    let dir = source.parent()?;
    let path = dir.join("models_inventory.json");
    let raw = std::fs::read(&path).ok()?;
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
    // 只反序列化需要的字段：整份 7 MB 的 Value 树在 1.8 万组时要多吃
    // 八十多 MB，而构建峰值正是最容易触发 OOM 的时刻。`code`/`err`/`hdr`
    // 这些字段这里根本不用，交给 serde 直接跳过。
    #[derive(Deserialize)]
    struct InvFile {
        #[serde(default)]
        at: Option<Value>,
        #[serde(default)]
        groups: HashMap<String, InvRec>,
    }
    #[derive(Deserialize)]
    struct InvRec {
        #[serde(default)]
        models: Vec<InvItem>,
        #[serde(default)]
        at: Option<Value>,
    }
    /// 清单元素两种写法：纯字符串或 `{"id": "..."}`。
    ///
    /// §4.637：第三分支 `Other` 兜住坏元素（`null` / 数字 / `{"id": 123}` 等）。
    /// 旧写法没有兜底，只要某个站的清单里混进一条类型不对的元素，整个
    /// `models_inventory.json` 反序列化失败 → `load_inventory` 返回 `None`，
    /// 全池站方模型认知边界一起丢失。现在坏元素逐条跳过，好清单照常生效。
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum InvItem {
        Str(String),
        Obj(InvObj),
        Other(Value),
    }
    #[derive(Deserialize)]
    struct InvObj {
        #[serde(default)]
        id: String,
    }
    let mut file: InvFile = serde_json::from_slice(raw).ok()?;
    let top_at = v666_parse_inv_at(file.at.as_ref());
    let mut max_group_at = 0u64;
    let mut groups = std::mem::take(&mut file.groups);
    let mut out: HashMap<String, HashMap<String, String>> = HashMap::with_capacity(groups.len());
    let mut free_today: HashSet<String> = HashSet::new();
    let mut total = 0usize;
    for (gid, rec) in groups.drain() {
        if let Some(at) = v666_parse_inv_at(rec.at.as_ref()) {
            max_group_at = max_group_at.max(at);
        }
        if rec.models.is_empty() {
            continue;
        }
        let mut m: HashMap<String, String> = HashMap::with_capacity(rec.models.len());
        for item in &rec.models {
            let name = match item {
                InvItem::Str(s) => s.as_str(),
                InvItem::Obj(o) => o.id.as_str(),
                InvItem::Other(v) => {
                    let _ = v;
                    continue;
                }
            };
            let k = model_key(name);
            if k.is_empty() {
                continue;
            }
            if v666_free_marker(name) {
                let fk = v666_free_base_key(name);
                if !fk.is_empty() {
                    free_today.insert(fk);
                }
            }
            m.insert(k, name.to_string());
        }
        total += m.len();
        if !m.is_empty() {
            out.insert(gid, m);
        }
    }
    let fetched_at = top_at.unwrap_or_else(|| {
        if max_group_at > 0 {
            max_group_at
        } else {
            file_mtime(&path)
        }
    });
    tracing::info!(
        groups = out.len(),
        entries = total,
        free_today = free_today.len(),
        fetched_at,
        path = %path.display(),
        "已载入站方模型清单"
    );
    Some(InventoryData {
        groups: out,
        fetched_at,
        free_today,
    })
}

fn file_mtime(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn build_snapshot(mut cfg: GatewayConfig, source: PathBuf, mtime: u64) -> Snapshot {
    // 先载入站方真实清单：组的 `match_model` 要用它把客户端模型名
    // 映射成站内真实写法（带版本尾巴/前缀的那种）。
    #[cfg(feature = "memprof")]
    crate::memprof::mark("进入 build_snapshot");
    let inv_data = load_inventory_full(&source);
    let (mut inventory, inventory_fetched_at, free_today) = match inv_data {
        Some(d) => (Some(d.groups), d.fetched_at, d.free_today),
        None => (None, 0u64, HashSet::new()),
    };
    #[cfg(feature = "memprof")]
    crate::memprof::mark("读完 inventory");
    let raw_groups = cfg.groups.len();
    // 把组的 Value 树整体搬出来（不是 clone），解析完就丢弃：
    // 同一份组配置只留 `GroupView` 一份，内存直接省下几十 MB。
    let raws = std::mem::take(&mut cfg.groups);
    let mut groups = Vec::with_capacity(raws.len());
    let mut path_index = HashMap::with_capacity(raws.len() * 2);
    let mut unparsed: Vec<(String, Value)> = Vec::new();
    let mut dedup = ModelsDedup::default();
    for (id, raw) in raws {
        // 用 `&Value` 反序列化而不是 `raw.clone()`：15483 组时逐组克隆 Value 树
        // 会让构建峰值多出几十 MB，而克隆的唯一用途只是解析失败时把原值留下。
        let parsed: Result<Group, _> = Group::deserialize(&raw);
        let parsed: Group = match parsed {
            Ok(g) => g,
            Err(e) => {
                tracing::warn!(group = %id, error = %e, "组配置解析失败，跳过");
                unparsed.push((id, raw));
                continue;
            }
        };
        // 用 remove 而不是 cloned：逐组克隆一份 `HashMap` 会把清单整份复制，
        // 1.5 万组时构建峰值要多出几十 MB，而这份清单解析完就没人要了。
        let inv = inventory.as_mut().and_then(|m| m.remove(&id));
        let view = Arc::new(GroupView::build(id.clone(), parsed, inv, &mut dedup));
        let idx = groups.len();
        if let Some(p) = view.path.clone() {
            path_index.entry(p).or_insert(idx);
        }
        path_index.entry(id.clone()).or_insert(idx);
        groups.push(view);
    }
    drop(inventory);
    #[cfg(feature = "memprof")]
    crate::memprof::mark("建完 GroupView");

    // 模型索引：声明了模型的组
    let mut model_index: HashMap<String, Vec<usize>> = HashMap::with_capacity(groups.len() * 4);
    for (i, g) in groups.iter().enumerate() {
        if !g.enabled {
            continue;
        }
        for k in &g.models.known_keys {
            model_index.entry(k.clone()).or_default().push(i);
        }
        for k in g.models.rewrite_keys.keys() {
            if !k.is_empty() {
                model_index.entry(k.clone()).or_default().push(i);
            }
        }
        // 通配组的规则也进索引（`glm-*` 之类无法枚举，但能让"有货"判断命中）
    }
    for v in model_index.values_mut() {
        v.sort_unstable();
        v.dedup();
    }
    #[cfg(feature = "memprof")]
    crate::memprof::mark("建完 model_index");

    // 对外展示的规范模型名
    let mut canonical: Vec<String> = groups
        .iter()
        .filter(|g| g.enabled)
        .flat_map(|g| g.models.model_names.clone())
        .collect();
    canonical.retain(|m| !gw_core::model::is_pseudo_model(m));
    canonical.sort();
    canonical.dedup();

    #[cfg(feature = "memprof")]
    crate::memprof::mark("建完 canonical");
    let mut alias_map: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(al) = cfg.model_aliases.as_ref() {
        for (src, v) in al {
            let list: Vec<String> = match v {
                Value::Array(a) => a
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect(),
                Value::String(s) => s.split(',').map(str::to_string).collect(),
                _ => Vec::new(),
            };
            let cleaned: Vec<String> = list
                .into_iter()
                .map(|x| x.split('#').next().unwrap_or("").trim().to_string())
                .filter(|x| !x.is_empty())
                .collect();
            if !cleaned.is_empty() {
                alias_map.push((src.clone(), cleaned));
            }
        }
    }

    let no_manifest: Vec<usize> = groups
        .iter()
        .enumerate()
        .filter(|(_, g)| g.enabled && g.models.known_keys.is_empty() && g.cfg.accounts.iter().any(|a| a.is_enabled()))
        .map(|(i, _)| i)
        .collect();
    let wildcard_groups: Vec<usize> = groups
        .iter()
        .enumerate()
        .filter(|(_, g)| {
            g.enabled
                && g.cfg
                    .model_rules
                    .as_ref()
                    .is_some_and(|r| r.iter().any(|x| !x.trim().is_empty()))
        })
        .map(|(i, _)| i)
        .collect();

    // known_models：配置声明 + 站方真实清单（已并进 known_keys）
    let mut known_models: HashSet<String> = HashSet::with_capacity(16384);
    for g in groups.iter().filter(|g| g.enabled) {
        for k in &g.models.known_keys {
            known_models.insert(k.clone());
        }
        for k in g.models.rewrite_keys.keys() {
            if !k.is_empty() {
                known_models.insert(k.clone());
            }
        }
    }
    if let Some(lst) = cfg.exposed_models.as_ref() {
        for m in lst {
            let k = model_key(m);
            if !k.is_empty() {
                known_models.insert(k);
            }
        }
    }
    // 站方清单已经并进各组的 known_keys，这里不必重复读整份 inventory

    // 入口组：`sensenova` 优先（生产主力），否则第一个启用组。
    // 别名改写、溢出白名单、评分加权都依赖"哪个是主力"。
    let entry_gid = groups
        .iter()
        .position(|g| g.id == "sensenova" && g.enabled)
        .or_else(|| groups.iter().position(|g| g.enabled));
    // 主力组集合 = 入口组 + 所有 tier=fast 的启用组
    let primary_set: HashSet<usize> = groups
        .iter()
        .enumerate()
        .filter(|(i, g)| g.enabled && (*i == entry_gid.unwrap_or(usize::MAX) || g.cfg.is_primary_tier()))
        .map(|(i, _)| i)
        .collect();
    // 入口组排最前，其余按配置顺序（确定性，便于复现与观察）
    let mut primary_order: Vec<usize> = primary_set.iter().copied().collect();
    primary_order.sort_by_key(|i| {
        let is_entry = Some(*i) == entry_gid;
        (!is_entry, *i)
    });

    Snapshot {
        cfg,
        groups,
        raw_groups,
        unparsed,
        path_index,
        model_index,
        no_manifest,
        wildcard_groups,
        known_models,
        canonical_models: canonical,
        alias_map,
        entry_gid,
        primary_set,
        primary_order,
        loaded_at: gw_core::model::now_secs(),
        file_mtime: mtime,
        inventory_fetched_at,
        free_today,
        source,
    }
}

impl Snapshot {
    pub fn load(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let raw = std::fs::read(&path)?;
        // 兼容 BOM
        let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
        let cfg: GatewayConfig = serde_json::from_slice(raw)?;
        let mtime = file_mtime(&path);
        Ok(build_snapshot(cfg, path, mtime))
    }

    pub fn mtime(&self) -> u64 {
        self.file_mtime
    }
}

/// 注册表：原子替换配置快照 + 写回。
pub struct Registry {
    current: RwLock<Arc<Snapshot>>,
}

impl Registry {
    pub fn new(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let snap = Snapshot::load(path)?;
        Ok(Self {
            current: RwLock::new(Arc::new(snap)),
        })
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.current.read().clone()
    }

    pub fn path(&self) -> PathBuf {
        self.current.read().source.clone()
    }

    /// 文件 mtime 变了就重载；返回是否真的重载了。
    pub fn reload_if_changed(&self) -> bool {
        let cur = self.snapshot();
        let disk = file_mtime(&cur.source);
        // v0.2.654：磁盘 mtime 不可用或与快照相同的「无需重载」判定走纯函数 v654_mtime_unchanged。
        if v654_mtime_unchanged(disk, cur.file_mtime) {
            return false;
        }
        match Snapshot::load(&cur.source) {
            Ok(s) => {
                *self.current.write() = Arc::new(s);
                tracing::info!(path = %cur.source.display(), "配置已热重载");
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "配置热重载失败，继续使用旧快照");
                false
            }
        }
    }

    /// 用新的配置对象替换并落盘。
    ///
    /// 这个文件是和生产 Python 网关**共用**的，写坏了等于整个代理全挂：
    /// - 没实际变化就不写盘（避免为了一次开关重排 10MB 文件）
    /// - 组数掉得太多直接拒写（被读成半个文件时前端会看见"只有几百组"）
    /// - 写之前留一份带时间戳的备份，出事能立刻回滚
    pub fn replace(&self, cfg: GatewayConfig) -> anyhow::Result<()> {
        let cur = self.snapshot();
        let text = serde_json::to_vec_pretty(&cfg)?;

        if let Ok(old) = std::fs::read(&cur.source) {
            if old == text {
                return Ok(());
            }
        }

        let new_n = cfg.groups.len();
        // 旧快照的组 Value 树已丢弃，只能数一下视图 + 解析失败残条
        let old_n = cur.raw_groups;
        // v0.2.585：走纯函数 v585_groups_dropped（饱和乘防溢出，常规组数口径不变）。
        if v585_groups_dropped(old_n, new_n) {
            anyhow::bail!(
                "拒绝写入配置：组数从 {old_n} 掉到 {new_n}，疑似配置被读残"
            );
        }
        if serde_json::from_slice::<serde_json::Value>(&text).is_err() {
            anyhow::bail!("拒绝写入配置：序列化结果不是合法 JSON");
        }

        if let Ok(old) = std::fs::read(&cur.source) {
            let bak = cur.source.with_extension(format!(
                "json.bak_rust_{}",
                chrono::Local::now().format("%Y%m%d_%H%M%S")
            ));
            // 备份本身也用原子写：半截 .bak 会污染后续「按前缀保留最新」的清理判断
            if crate::registry::atomic_write(&bak, &old).is_ok() {
                tracing::info!(path = %bak.display(), "写配置前已备份");
            }
        }

        atomic_write(&cur.source, &text)?;
        let mtime = file_mtime(&cur.source);
        let snap = Snapshot::load(&cur.source).unwrap_or_else(|_| {
            let mut s = build_snapshot(cfg, cur.source.clone(), mtime);
            s.file_mtime = mtime;
            s
        });
        *self.current.write() = Arc::new(snap);
        Ok(())
    }

    /// 就地改配置：读当前 → 改 → 写回。闭包拿到可变配置。
    pub fn mutate<F>(&self, f: F) -> anyhow::Result<()>
    where
        F: FnOnce(&mut GatewayConfig),
    {
        let mut cfg = self.snapshot().to_config();
        f(&mut cfg);
        self.replace(cfg)
    }
}

/// 把一份**读不出来的**文件另存成 `<原名>.corrupt.<秒级时间戳>`，返回副本路径。
///
/// 用途：配置解析失败时，「按默认值继续运行」本身是合理的（不能因为一个坏文件
/// 就让整个服务起不来），但**必须先把原件留证**。否则用户之后随便点一下开关，
/// 内存里的默认值就会整份覆写磁盘，evidence 彻底消失 —— 这正是 `keys.rs`
/// 「另存 corrupt + 空库启动」的做法，这里抽出来给其它 store 复用。
///
/// 失败不 panic：另存不了就只打印，主流程照旧，绝不因为留证失败而拒绝启动。
pub fn stash_corrupt(path: &Path, raw: &[u8]) -> Option<PathBuf> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let keep = path.with_extension(format!("corrupt.{ts}"));
    match std::fs::write(&keep, raw) {
        Ok(()) => {
            eprintln!(
                "[persist] {} 解析失败，已另存 {}（原文件保留供人工恢复）",
                path.display(),
                keep.display()
            );
            Some(keep)
        }
        Err(e) => {
            eprintln!(
                "[persist] {} 解析失败且无法另存副本（{e}）：{}",
                path.display(),
                path.display()
            );
            None
        }
    }
}

/// 原子写：先写临时文件再 rename，避免 Python 侧读到半截 JSON。
///
/// Windows 上 `std::fs::rename` 走 `MoveFileExW(MOVEFILE_REPLACE_EXISTING)`，
/// 目标是已存在文件也能直接替换；只有目标正被别的进程占用（Python 签到轮
/// 恰好在读 `checkin_state.json`、杀软扫描等）才会失败。以前失败就立刻
/// `remove_file(path)` 再 rename —— 那一瞬间文件不存在，并发读会看到「没有
/// 状态」；现在改为短暂重试，实在替换不了才退回先删后改名。
pub fn atomic_write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!(
        "tmp{}",
        std::process::id()
    ));
    std::fs::write(&tmp, data)?;
    let mut last_err = match std::fs::rename(&tmp, path) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    // 目标被占用的典型窗口是毫秒级（并发读/替换），指数退避重试几次。
    for delay_ms in [10u64, 20, 40, 80, 160, 320] {
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => last_err = e,
        }
    }
    // 兜底：保留旧行为（先删再改名），让调用方拿到真正的错误信息。
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(if e.kind() == std::io::ErrorKind::NotFound { last_err } else { e })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- §4.637：registry.rs 仅补纯逻辑单测（内容去重池 / 编辑距离 / 模型建议 / 清单容错），不改公共接口 ----
    #[test]
    fn models_dedup_intern_returns_identical_arc_for_equal_content() {
        let mut dedup = ModelsDedup::default();
        let mut known: HashSet<String> = HashSet::new();
        known.insert("gpt-4o".to_string());
        let mut rw = HashMap::new();
        rw.insert("gpt-4o".to_string(), "gpt-4o-real".to_string());
        let a = dedup.intern(GroupModels {
            known_keys: known.clone(),
            model_names: vec!["gpt-4o".into()],
            rewrite_keys: rw.clone(),
            inv_keys: HashMap::new(),
        });
        // 不同插入顺序/不同哈希种子仍应命中去重，返回同一个 Arc。
        let mut known2: HashSet<String> = HashSet::new();
        known2.insert("gpt-4o".to_string());
        let b = dedup.intern(GroupModels {
            known_keys: known2,
            model_names: vec!["gpt-4o".into()],
            rewrite_keys: rw,
            inv_keys: HashMap::new(),
        });
        assert_eq!(dedup.distinct(), 1);
        assert!(Arc::ptr_eq(&a, &b), "相同清单必须共享同一个 Arc");

        // 任一字段不同都不能被误合并。
        let c = dedup.intern(GroupModels {
            known_keys: known,
            model_names: vec!["gpt-4o-mini".into()],
            rewrite_keys: HashMap::new(),
            inv_keys: HashMap::new(),
        });
        assert_eq!(dedup.distinct(), 2);
        assert!(!Arc::ptr_eq(&a, &c));
        assert_eq!(c.model_names, vec!["gpt-4o-mini".to_string()]);
    }

    #[test]
    fn edit_distance_handles_unicode_and_shared_prefixes() {
        assert_eq!(edit_distance("", ""), 0);
        assert_eq!(edit_distance("abc", ""), 3);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("abc", "abc"), 0);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        // 非 ASCII 按字符计数，不能按字节差算。
        assert_eq!(edit_distance("模型", "模型a"), 1);
        assert_eq!(edit_distance("模型", "模型型"), 1);
        assert_eq!(edit_distance("gpt-4o", "gpt-4"), 1);
        assert_eq!(edit_distance("gpt", "gpt-4o-mini"), 8);
        assert_eq!(edit_distance("   ", "   "), 0);
        assert_eq!(edit_distance("a-b", "a_b"), 1);
    }

    #[test]
    fn suggest_filters_non_matching_models_and_respects_limit() {
        // 最小配置走 `Snapshot::load` 全流程（临时目录，不触网、不依赖仓库文件）。
        let cfg_json = r#"{
            "groups": {
                "g1": {
                    "name": "G1",
                    "enabled": true,
                    "base_url": "https://api.example.invalid/v1",
                    "accounts": [{"name": "a1", "key": "sk-test-key", "enabled": true}],
                    "upstream_models": ["gpt-4o", "claude-sonnet-4", "gemini-2.5-pro"]
                },
                "g2": {
                    "name": "G2",
                    "enabled": true,
                    "base_url": "https://api.example.invalid/v1",
                    "accounts": [{"name": "a2", "key": "sk-test-key2", "enabled": true}],
                    "upstream_models": ["gpt-4o-mini", "deepseek-chat"]
                }
            },
            "model_aliases": {"gpt-4o": "gpt-4o-mini"},
            "exposed_models": ["gpt-4o"]
        }"#;
        let dir = std::env::temp_dir().join(format!(
            "gw_registry_suggest_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gateway_config.json");
        std::fs::write(&path, cfg_json.as_bytes()).unwrap();

        let snap = match Snapshot::load(&path) {
            Ok(s) => s,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                panic!("加载测试配置失败: {e}");
            }
        };

        let hits = snap.suggest("gpt-4o", 10);
        assert!(hits.iter().any(|m| m == "gpt-4o"));
        assert!(hits.iter().any(|m| m == "gpt-4o-mini"), "contains 匹配应命中前缀相近模型");
        assert!(hits.len() <= 10);

        // 完全不相关的模型名不应被建议（编辑距离 >2 且无包含关系）。
        let none = snap.suggest("totally-unrelated-model-xyz", 10);
        assert!(none.is_empty(), "无关模型不应命中，got={none:?}");

        // limit 严格生效。
        let one = snap.suggest("gpt-4o", 1);
        assert_eq!(one.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_inventory_tolerates_missing_corrupt_and_bom_forms() {
        let dir = std::env::temp_dir().join(format!(
            "gw_registry_inv_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("gateway_config.json");
        std::fs::write(&source, b"{}").unwrap();

        // 不存在 models_inventory.json 返回 None，不是 panic 也不是空 map。
        assert!(load_inventory(&source).is_none());

        // 损坏 JSON 同样只返回 None。
        let inv_path = dir.join("models_inventory.json");
        std::fs::write(&inv_path, b"{ not valid json").unwrap();
        assert!(load_inventory(&source).is_none());

        // 带 UTF-8 BOM 的合法清单：字符串 / 对象两种元素写法都收；混入的坏元素
        // （null / 数字 / {"id": 123}）逐条跳过而不是让整份清单反序列化失败。
        let mut body: Vec<u8> = vec![0xEF, 0xBB, 0xBF];
        body.extend_from_slice(
            br#"{
                "at": "2026-01-01",
                "groups": {
                    "g1": {"models": ["GPT-4o", {"id": "claude-sonnet-4"}, {"id": 123}, null, 7, {"id": ""}, "   "]},
                    "g2": {"models": []},
                    "g3": {"err": "ignored"}
                }
            }"#,
        );
        std::fs::write(&inv_path, &body).unwrap();
        let inv = load_inventory(&source).expect("含坏元素的合法 BOM 清单仍应可载入");
        assert!(!inv.contains_key("g2"), "空 models 的组应被跳过");
        assert!(!inv.contains_key("g3"));
        let g1 = inv.get("g1").expect("g1 应存在");
        assert_eq!(g1.len(), 2, "只应保留两条有效模型，坏元素与空条目跳过");
        assert!(g1.keys().all(|k| !k.trim().is_empty() && k.chars().all(|c| !c.is_uppercase())));
        // 归一 key → 站内真实写法（保留原始大小写，供上游原名转发）。
        assert!(g1.values().any(|v| v == "GPT-4o"), "应保留原始写法的站内模型名");
        assert!(g1.values().any(|v| v == "claude-sonnet-4"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn suggest_breaks_equal_distance_and_length_ties_by_name() {
        // 手工构造最小快照：顺序故意逆字典序（"axc" 在前、"aby" 在后）。
        // 查询 "abc"：
        //   "axc" → 编辑距离 1（b→x），len 3
        //   "aby" → 编辑距离 1（c→y），len 3
        // 分数 (1, 3) 完全相同，旧实现依赖输入顺序会先返回 axc；
        // 新实现按名称字典序决胜，名称更小的 "aby" 应排在 "axc" 之前。
        let snap = Snapshot {
            cfg: GatewayConfig::default(),
            groups: Vec::new(),
            raw_groups: 0,
            unparsed: Vec::new(),
            path_index: HashMap::new(),
            model_index: HashMap::new(),
            canonical_models: vec!["axc".to_string(), "aby".to_string()],
            no_manifest: Vec::new(),
            wildcard_groups: Vec::new(),
            known_models: HashSet::new(),
            alias_map: Vec::new(),
            entry_gid: None,
            primary_set: HashSet::new(),
            primary_order: Vec::new(),
            loaded_at: 0,
            file_mtime: 0,
            inventory_fetched_at: 0,
            free_today: HashSet::new(),
            source: PathBuf::new(),
        };
        let hits = snap.suggest("abc", 2);
        assert_eq!(hits, vec!["aby".to_string(), "axc".to_string()]);
        // 仅取前 1 条同样稳定命中字典序更小的 "aby"。
        assert_eq!(snap.suggest("abc", 1), vec!["aby".to_string()]);
    }

    // ---- v0.2.555：group / index_of 容忍首尾空白与 `/` 前缀 ----
    #[test]
    fn v555_group_and_index_of_trim_and_accept_slash_prefix() {
        let dir = std::env::temp_dir().join(format!(
            "gw_registry_v555_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("gateway_config.json");
        std::fs::write(
            &source,
            br#"{
                "groups": {
                    "g1": {"name": "G1", "enabled": true},
                    "/lead": {"name": "Lead", "enabled": true}
                }
            }"#,
        )
        .unwrap();
        let snap = Snapshot::load(&source).expect("load temp config");

        // g1：path_index 有 "g1"；带空白、前导斜杠（裸 id 回查）都命中同一组。
        let i_g1 = snap.index_of("g1").expect("g1 indexed");
        assert!(snap.group("g1").is_some());
        assert!(snap.group("  g1  ").is_some());
        assert!(snap.group("/g1").is_some());
        assert!(snap.group(" //g1 ").is_some());
        assert_eq!(snap.index_of("g1"), snap.index_of(" g1 "));
        assert_eq!(snap.index_of("g1"), snap.index_of("/g1"));
        assert_eq!(snap.index_of("/g1"), snap.index_of("  /g1\t"));
        assert_eq!(snap.group("g1").unwrap().id, "g1");
        assert_eq!(i_g1, snap.index_of("  g1 ").unwrap());

        // 键本身就是 "/lead"：原样、带空白、去斜杠裸名都能命中。
        let i_lead = snap.index_of("/lead").expect("/lead indexed");
        assert!(snap.group("lead").is_some());
        assert!(snap.group("  lead ").is_some());
        assert!(snap.group("/lead").is_some());
        assert!(snap.group("  /lead  ").is_some());
        assert_eq!(snap.index_of("lead"), Some(i_lead));
        assert_eq!(snap.index_of("  /lead  "), Some(i_lead));
        assert_eq!(snap.group("lead").unwrap().id, "/lead");

        // 空串 / 纯空白 / 纯斜杠 / 未知 id 不命中任何组。
        assert!(snap.group("").is_none());
        assert!(snap.group("   ").is_none());
        assert!(snap.group("nope").is_none());
        assert!(snap.group(" / ").is_none());
        assert!(snap.index_of("  ").is_none());
        assert!(snap.index_of(" / ").is_none());
        assert!(snap.index_of("nope").is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
    // ---------- v0.2.570：model_rules 规则归一（BOM + 空白） ----------

    #[test]
    fn v570_clean_model_rule_strips_bom_trims_and_rejects_blank() {
        use super::clean_model_rule;
        // 手算：常规无 BOM 规则与旧 r.trim() 一致。
        assert_eq!(clean_model_rule("gpt-*"), Some("gpt-*"));
        assert_eq!(clean_model_rule("  gpt-4o  "), Some("gpt-4o"));
        assert_eq!(clean_model_rule(""), None);
        assert_eq!(clean_model_rule("   "), None);
        // BOM 不属于 char::is_whitespace：旧写法 trim 后仍带 BOM，glob 永远不命中。
        assert_eq!(clean_model_rule("\u{feff}gpt-*"), Some("gpt-*"));
        assert_eq!(clean_model_rule(" \u{feff} gpt-* "), Some("gpt-*"));
        assert_eq!(clean_model_rule("\u{feff}"), None);
        assert_eq!(clean_model_rule("\u{feff}   "), None);
        // 只剥一个前导 BOM，中间出现的 BOM 原样保留。
        assert_eq!(clean_model_rule("a\u{feff}b"), Some("a\u{feff}b"));
    }

    // ---- v0.2.585：v585_groups_dropped 组数骤降守卫（饱和乘，边界手算） ----
    #[test]
    fn v585_groups_dropped_matches_inline_and_guards_edges() {
        // old_n < 200 永不拦截。
        assert!(!v585_groups_dropped(199, 1));
        assert!(!v585_groups_dropped(0, 0));
        // 200 组门槛：200 → 196（19600 == 19600，未小于 98%）放行；200 → 195 拦截。
        assert!(!v585_groups_dropped(200, 196));
        assert!(v585_groups_dropped(200, 195));
        // 1000 → 980 恰好 98% 放行；→ 979 拦截。
        assert!(!v585_groups_dropped(1000, 980));
        assert!(v585_groups_dropped(1000, 979));
        // 清空全部组（new_n=0）在 old_n>=200 时必拦截。
        assert!(v585_groups_dropped(200, 0));
        // 组数增长/持平不拦截。
        assert!(!v585_groups_dropped(200, 200));
        assert!(!v585_groups_dropped(200, 1000));
        // 极值：usize::MAX 侧饱和后不误判（usize::MAX >= 200 但 new 侧也饱和到 MAX）。
        assert!(!v585_groups_dropped(usize::MAX, usize::MAX));
        assert!(!v585_groups_dropped(usize::MAX, usize::MAX / 2));
    }

    // ---- v0.2.654：reload_if_changed 的「无需重载」判定抽成纯函数 v654_mtime_unchanged ----

    #[test]
    fn v654_mtime_unchanged_matches_inline_and_edges() {
        // 旧内联：disk == 0 || disk == file_mtime（disk 为 0 表示 mtime 不可用）。
        let old = |disk: u64, file_mtime: u64| -> bool { disk == 0 || disk == file_mtime };
        assert!(v654_mtime_unchanged(0, 0));
        assert!(v654_mtime_unchanged(0, 1));
        assert!(v654_mtime_unchanged(0, u64::MAX));
        assert!(v654_mtime_unchanged(1, 1));
        assert!(v654_mtime_unchanged(u64::MAX, u64::MAX));
        assert!(!v654_mtime_unchanged(1, 2));
        assert!(!v654_mtime_unchanged(1, 0));
        assert!(!v654_mtime_unchanged(2, 1));
        assert!(!v654_mtime_unchanged(u64::MAX, u64::MAX - 1));
        assert!(!v654_mtime_unchanged(u64::MAX - 1, u64::MAX));
        // 逐组对照（10 组：6 真 4 假，经 Python 实算核对）。
        let cases: [(u64, u64); 10] = [
            (0, 0),
            (0, 5),
            (1, 0),
            (1, 1),
            (5, 5),
            (5, 6),
            (u64::MAX, 0),
            (0, u64::MAX),
            (u64::MAX, u64::MAX),
            (u64::MAX, u64::MAX - 1),
        ];
        let mut trues = 0usize;
        for (disk, file_mtime) in cases {
            let want = old(disk, file_mtime);
            assert_eq!(v654_mtime_unchanged(disk, file_mtime), want, "disk={disk} mtime={file_mtime}");
            if want {
                trues += 1;
            }
        }
        assert_eq!(cases.len(), 10);
        assert_eq!(trues, 6);
        assert_eq!(cases.len() - trues, 4);
    }

    // ---- v0.2.662：显式 model_rewrite 优先于失效 inventory inv_map ----
    #[test]
    fn v662_match_model_rewrite_wins_over_inventory_inv_map() {
        let dir = std::env::temp_dir().join(format!(
            "gw_registry_v662_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("gateway_config.json");
        std::fs::write(
            &source,
            br#"{
                "groups": {
                    "g1": {
                        "name": "G1",
                        "enabled": true,
                        "base_url": "https://api.example.invalid/v1",
                        "accounts": [{"name": "a1", "key": "sk-test-key", "enabled": true}],
                        "model_rewrite": {"alias-model": "rewritten-upstream"}
                    }
                }
            }"#,
        )
        .unwrap();
        // 失效清单：alias-model 命中 inv_map 会返回 stale-model；rewrite 必须胜出。
        std::fs::write(
            dir.join("models_inventory.json"),
            br#"{"groups":{"g1":{"models":["alias-model"]}}}"#,
        )
        .unwrap();
        let snap = Snapshot::load(&source).expect("load temp config");
        let g = snap.group("g1").expect("g1 存在");
        assert_eq!(
            g.inv_map("alias-model"),
            Some("alias-model"),
            "前提：inventory 命中"
        );
        assert_eq!(
            g.match_model("alias-model", 0, true).as_deref(),
            Some("rewritten-upstream"),
            "显式 model_rewrite 必须优先于 inv_map"
        );
        // 未配置 rewrite 的模型仍走 inventory 原名。
        assert_eq!(
            g.match_model("other-model", 0, true),
            None,
            "既无声明也无 rewrite 的模型不应被误放行"
        );
        // 纯函数：精确 key 命中、空映射返回 None。
        let mut rw = HashMap::new();
        rw.insert(model_key("alias-model"), "exact-dst".to_string());
        assert_eq!(
            GroupView::v662_rewrite_target("alias-model", &rw).as_deref(),
            Some("exact-dst")
        );
        assert_eq!(GroupView::v662_rewrite_target("alias-model", &HashMap::new()), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.666：库存 fetched_at / 当日免费集合 / is_free_today 来源判定 ----
    #[test]
    fn v666_inventory_fetched_at_free_today_and_free_source() {
        use super::{
            free_source_of, is_free_today, load_inventory_full, v666_free_marker, InventoryData,
        };
        let dir = std::env::temp_dir().join(format!(
            "gw_registry_v666_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("gateway_config.json");
        std::fs::write(&source, b"{}").unwrap();
        let inv_path = dir.join("models_inventory.json");

        // 免费标记判定：后缀 / [free] / (free) / 路径段 free。
        assert!(v666_free_marker("qwen-plus:free"));
        assert!(v666_free_marker("gpt-4o-mini-free"));
        assert!(v666_free_marker("glm-4.5_free"));
        assert!(v666_free_marker("DeepSeek-V4-Flash[free]"));
        assert!(v666_free_marker("[free]gemini-3.8-flash"));
        assert!(v666_free_marker("openrouter/free"));
        assert!(v666_free_marker("foo (FREE)"));
        assert!(!v666_free_marker("gpt-4o"));
        assert!(!v666_free_marker("freedom-model"));
        assert!(!v666_free_marker("  "));

        // 顶层 at 优先；免费模型归一 key 进入 free_today。
        std::fs::write(
            &inv_path,
            br#"{
                "at": 1700000000,
                "groups": {
                    "g1": {
                        "at": 1800000000,
                        "models": [
                            "GPT-4o",
                            "DeepSeek-V4-Flash[free]",
                            "qwen-plus:free",
                            "openrouter/free/llama-3",
                            "glm-4.5_free"
                        ]
                    },
                    "g2": {"models": ["claude-sonnet-4"]}
                }
            }"#,
        )
        .unwrap();
        let data: InventoryData = load_inventory_full(&source).expect("库存应可载入");
        assert_eq!(data.fetched_at, 1700000000, "顶层 at 优先于组级 at");
        assert_eq!(data.groups.len(), 2);
        for (raw, base) in [
            ("DeepSeek-V4-Flash[free]", "DeepSeek-V4-Flash"),
            ("qwen-plus:free", "qwen-plus"),
            ("openrouter/free/llama-3", "llama-3"),
            ("glm-4.5_free", "glm-4.5"),
        ] {
            assert!(
                data.free_today.contains(&model_key(base)),
                "免费模型应进当日集合: raw={raw} base={base}"
            );
        }
        assert!(!data.free_today.contains(&model_key("GPT-4o")));
        assert!(!data.free_today.contains(&model_key("claude-sonnet-4")));

        // 纯函数来源判定与优先级。
        let mut free = HashSet::new();
        free.insert(model_key("DeepSeek-V4-Flash"));
        // 免费写法与普通写法归并到同一基础 key。
        assert_eq!(
            model_key("DeepSeek-V4-Flash"),
            model_key("DeepSeek-V4-Flash[free]").trim_end_matches("free")
        );
        assert_eq!(free_source_of("deepseek-v4-flash", &free, false), "inventory_today");
        assert_eq!(free_source_of("DeepSeek-V4-Flash[free]", &free, false), "suffix");
        assert_eq!(free_source_of("qwen-plus:free", &HashSet::new(), false), "suffix");
        assert_eq!(free_source_of("gpt-4o", &free, true), "upstream");
        assert_eq!(free_source_of("gpt-4o", &free, false), "none");
        assert!(is_free_today("deepseek-v4-flash", &free, false));
        assert!(is_free_today("gpt-4o", &free, true));
        assert!(!is_free_today("gpt-4o", &free, false));
        // 后缀优先于库存/上游：同模型同时满足时仍报 suffix。
        assert_eq!(free_source_of("qwen-plus:free", &free, true), "suffix");

        // 快照加载后字段同步。
        let snap = Snapshot::load(&source).expect("快照应可加载");
        assert_eq!(snap.inventory_fetched_at, 1700000000);
        assert!(snap.free_today.contains(&model_key("DeepSeek-V4-Flash")));

        // 无顶层 at：回落组级最大 at。
        std::fs::write(
            &inv_path,
            br#"{
                "groups": {
                    "g1": {"at": 1800000000, "models": ["m1"]},
                    "g2": {"at": 1750000000.5, "models": ["m2"]}
                }
            }"#,
        )
        .unwrap();
        let data2 = load_inventory_full(&source).expect("组级 at 库存应可载入");
        assert_eq!(data2.fetched_at, 1800000000, "无顶层 at 时取组级最大 at");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
