//! C5 (Library + MCP Router + Skill Router) + C6 (SQLite FTS5 共享记忆)
//! + C7 (Artifacts HTML 沙盒) + C8 (内置快工具 fasttools/settingsmcp/imagemcp/browsermcp)。
//!
//! 无 Vector/ONNX 依赖，关闭状态零打开连接、零后台扫描。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app::Ctx;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub id: String,
    pub kind: String, // "instruction" | "skill" | "mcp"
    pub name: String,
    pub content: String,
    #[serde(default)]
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: i64,
    pub scope: String,
    pub agent: String,
    pub tags: String,
    pub content: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArtifactEntry {
    pub id: String,
    pub title: String,
    pub kind: String, // "html" | "svg" | "mermaid" | "markdown"
    pub content: String,
    pub created_at: i64,
}

pub struct EcosystemStore {
    cfg_dir: PathBuf,
    memory_enabled: AtomicBool,
}

fn init_eco_db(db_path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(db_path).map_err(|e| format!("打开 ecosystem.db 失败: {e}"))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS library_items (
             id TEXT PRIMARY KEY,
             kind TEXT NOT NULL,
             name TEXT NOT NULL,
             content TEXT NOT NULL,
             enabled INTEGER NOT NULL DEFAULT 1,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS memory_entries (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             scope TEXT NOT NULL,
             agent TEXT NOT NULL,
             tags TEXT NOT NULL,
             content TEXT NOT NULL,
             created_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS artifacts (
             id TEXT PRIMARY KEY,
             title TEXT NOT NULL,
             kind TEXT NOT NULL,
             content TEXT NOT NULL,
             created_at INTEGER NOT NULL
         );",
    )
    .map_err(|e| format!("初始化 ecosystem 表失败: {e}"))?;
    // 尝试挂载 SQLite FTS5 全文检索虚拟表（内置 bundled sqlite 均支持 FTS5）
    let _ = conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(content, tags, scope, content='memory_entries', content_rowid='id');
         CREATE TRIGGER IF NOT EXISTS mem_ai AFTER INSERT ON memory_entries BEGIN
             INSERT INTO memory_fts(rowid, content, tags, scope) VALUES (new.id, new.content, new.tags, new.scope);
         END;
         CREATE TRIGGER IF NOT EXISTS mem_ad AFTER DELETE ON memory_entries BEGIN
             INSERT INTO memory_fts(memory_fts, rowid, content, tags, scope) VALUES ('delete', old.id, old.content, old.tags, old.scope);
         END;",
    );
    Ok(conn)
}

impl EcosystemStore {
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let on = cfg_dir.join("ecosystem.db").is_file();
        Arc::new(Self {
            cfg_dir: cfg_dir.to_path_buf(),
            memory_enabled: AtomicBool::new(on),
        })
    }

    fn db_path(&self) -> PathBuf {
        self.cfg_dir.join("ecosystem.db")
    }

    pub fn list_library(&self) -> Result<Vec<LibraryEntry>, String> {
        if !self.db_path().is_file() {
            return Ok(Vec::new());
        }
        let conn = init_eco_db(&self.db_path())?;
        let mut st = conn
            .prepare("SELECT id,kind,name,content,enabled FROM library_items ORDER BY updated_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| {
                Ok(LibraryEntry {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    content: r.get(3)?,
                    enabled: r.get::<_, i64>(4)? != 0,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        Ok(rows)
    }

    pub fn upsert_library(&self, item: &LibraryEntry) -> Result<(), String> {
        std::fs::create_dir_all(&self.cfg_dir).map_err(|e| e.to_string())?;
        let conn = init_eco_db(&self.db_path())?;
        conn.execute(
            "INSERT INTO library_items (id,kind,name,content,enabled,updated_at) VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,name=excluded.name,content=excluded.content,enabled=excluded.enabled,updated_at=excluded.updated_at",
            params![
                item.id,
                item.kind,
                item.name,
                item.content,
                if item.enabled { 1 } else { 0 },
                Utc::now().timestamp()
            ],
        )
        .map_err(|e| e.to_string())?;
        self.memory_enabled.store(true, Ordering::Release);
        Ok(())
    }

    pub fn delete_library(&self, id: &str) -> Result<bool, String> {
        if !self.db_path().is_file() {
            return Ok(false);
        }
        let conn = init_eco_db(&self.db_path())?;
        let n = conn
            .execute("DELETE FROM library_items WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(n > 0)
    }

    /// 把 Library 中的启用的 instructions/skills 同步写入 `~/.claude` / `~/.codex` / `~/.gemini`。
    pub fn sync_library_to_agents(&self) -> Result<Value, String> {
        let items = self.list_library()?;
        let Some(home) = dirs::home_dir() else {
            return Err("无法定位用户主目录".into());
        };
        let instructions: Vec<String> = items
            .iter()
            .filter(|i| i.enabled && i.kind == "instruction")
            .map(|i| format!("## {}\n{}", i.name, i.content))
            .collect();
        let combined = instructions.join("\n\n");
        let mut synced = Vec::new();
        for dir in [".claude", ".codex", ".gemini"] {
            let p = home.join(dir);
            if p.exists() && !combined.is_empty() {
                let target = p.join("AGENTS.relay.md");
                if gw_runtime::registry::atomic_write(&target, combined.as_bytes()).is_ok() {
                    synced.push(target.display().to_string());
                }
            }
        }
        Ok(json!({ "ok": true, "synced_files": synced, "items_count": items.len() }))
    }

    // ── C6: FTS5 跨 Agent 共享记忆 ──────────────────────────────────────────

    pub fn add_memory(&self, scope: &str, agent: &str, tags: &str, content: &str) -> Result<i64, String> {
        std::fs::create_dir_all(&self.cfg_dir).map_err(|e| e.to_string())?;
        let conn = init_eco_db(&self.db_path())?;
        conn.execute(
            "INSERT INTO memory_entries (scope,agent,tags,content,created_at) VALUES (?1,?2,?3,?4,?5)",
            params![scope, agent, tags, content, Utc::now().timestamp()],
        )
        .map_err(|e| e.to_string())?;
        self.memory_enabled.store(true, Ordering::Release);
        Ok(conn.last_insert_rowid())
    }

    pub fn search_memory(&self, query: &str, limit: usize) -> Result<Vec<MemoryEntry>, String> {
        if !self.db_path().is_file() {
            return Ok(Vec::new());
        }
        let conn = init_eco_db(&self.db_path())?;
        let lim = limit.clamp(1, 100) as i64;
        if query.trim().is_empty() {
            let mut st = conn
                .prepare("SELECT id,scope,agent,tags,content,created_at FROM memory_entries ORDER BY id DESC LIMIT ?1")
                .map_err(|e| e.to_string())?;
            let rows = st
                .query_map(params![lim], |r| {
                    Ok(MemoryEntry {
                        id: r.get(0)?,
                        scope: r.get(1)?,
                        agent: r.get(2)?,
                        tags: r.get(3)?,
                        content: r.get(4)?,
                        created_at: r.get(5)?,
                    })
                })
                .map_err(|e| e.to_string())?
                .flatten()
                .collect();
            return Ok(rows);
        }
        // FTS5 MATCH 优先，语法特殊字符失败时退化为 LIKE 安全子串检索
        let fts_sql = "SELECT m.id,m.scope,m.agent,m.tags,m.content,m.created_at
                       FROM memory_entries m JOIN memory_fts f ON m.id = f.rowid
                       WHERE memory_fts MATCH ?1 ORDER BY rank LIMIT ?2";
        if let Ok(mut st) = conn.prepare(fts_sql) {
            if let Ok(mapped) = st.query_map(params![query.trim(), lim], |r| {
                Ok(MemoryEntry {
                    id: r.get(0)?,
                    scope: r.get(1)?,
                    agent: r.get(2)?,
                    tags: r.get(3)?,
                    content: r.get(4)?,
                    created_at: r.get(5)?,
                })
            }) {
                let res: Vec<MemoryEntry> = mapped.flatten().collect();
                if !res.is_empty() {
                    return Ok(res);
                }
            }
        }
        let like = format!("%{}%", query.trim());
        let mut st = conn
            .prepare("SELECT id,scope,agent,tags,content,created_at FROM memory_entries WHERE content LIKE ?1 OR tags LIKE ?1 ORDER BY id DESC LIMIT ?2")
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map(params![like, lim], |r| {
                Ok(MemoryEntry {
                    id: r.get(0)?,
                    scope: r.get(1)?,
                    agent: r.get(2)?,
                    tags: r.get(3)?,
                    content: r.get(4)?,
                    created_at: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        Ok(rows)
    }

    pub fn tidy_duplicate_memories(&self) -> Result<usize, String> {
        if !self.db_path().is_file() {
            return Ok(0);
        }
        let conn = init_eco_db(&self.db_path())?;
        let deleted = conn
            .execute(
                "DELETE FROM memory_entries WHERE id NOT IN (SELECT MAX(id) FROM memory_entries GROUP BY scope, content)",
                [],
            )
            .map_err(|e| e.to_string())?;
        Ok(deleted)
    }

    pub fn delete_memory(&self, id: i64) -> Result<bool, String> {
        if !self.db_path().is_file() {
            return Ok(false);
        }
        let conn = init_eco_db(&self.db_path())?;
        Ok(conn
            .execute("DELETE FROM memory_entries WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?
            > 0)
    }

    // ── C7: Artifacts 沙盒渲染产物 ──────────────────────────────────────────

    pub fn save_artifact(&self, title: &str, kind: &str, content: &str) -> Result<ArtifactEntry, String> {
        std::fs::create_dir_all(&self.cfg_dir).map_err(|e| e.to_string())?;
        let conn = init_eco_db(&self.db_path())?;
        let id = format!(
            "art_{}",
            &gw_runtime::extra_providers::uuid_v4_hyphenated().replace('-', "")[..12]
        );
        let entry = ArtifactEntry {
            id: id.clone(),
            title: if title.trim().is_empty() { "Untitled Artifact".into() } else { title.into() },
            kind: if kind.trim().is_empty() { "html".into() } else { kind.into() },
            content: content.into(),
            created_at: Utc::now().timestamp(),
        };
        conn.execute(
            "INSERT INTO artifacts (id,title,kind,content,created_at) VALUES (?1,?2,?3,?4,?5)",
            params![entry.id, entry.title, entry.kind, entry.content, entry.created_at],
        )
        .map_err(|e| e.to_string())?;
        Ok(entry)
    }

    pub fn get_artifact(&self, id: &str) -> Result<Option<ArtifactEntry>, String> {
        if !self.db_path().is_file() {
            return Ok(None);
        }
        let conn = init_eco_db(&self.db_path())?;
        let res = conn.query_row(
            "SELECT id,title,kind,content,created_at FROM artifacts WHERE id=?1",
            params![id],
            |r| {
                Ok(ArtifactEntry {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    kind: r.get(2)?,
                    content: r.get(3)?,
                    created_at: r.get(4)?,
                })
            },
        );
        match res {
            Ok(a) => Ok(Some(a)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn list_artifacts(&self) -> Result<Vec<ArtifactEntry>, String> {
        if !self.db_path().is_file() {
            return Ok(Vec::new());
        }
        let conn = init_eco_db(&self.db_path())?;
        let mut st = conn
            .prepare("SELECT id,title,kind,content,created_at FROM artifacts ORDER BY created_at DESC LIMIT 40")
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| {
                Ok(ArtifactEntry {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    kind: r.get(2)?,
                    content: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        Ok(rows)
    }
}

/// C5 + C8: 统一 MCP JSON-RPC 2.0 聚合路由器（暴露 Memory / Skill / Artifact / FastTools / SettingsMCP）。
pub async fn handle_mcp_rpc(ctx: &Ctx, req: Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "initialize" => json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "relay-gateway-mcp-router", "version": env!("CARGO_PKG_VERSION") }
        }),
        "tools/list" => {
            let mut tools = vec![
                json!({"name": "memory_add", "description": "写入跨 Agent 共享记忆（FTS5 索引）", "inputSchema": {"type": "object", "properties": {"content": {"type": "string"}, "scope": {"type": "string"}, "tags": {"type": "string"}}, "required": ["content"]}}),
                json!({"name": "memory_search", "description": "全文搜索跨 Agent 共享记忆", "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}, "limit": {"type": "integer"}}, "required": ["query"]}}),
                json!({"name": "artifact_create", "description": "生成并托管 HTML/SVG/Mermaid 沙盒可视化产物，返回预览 URL", "inputSchema": {"type": "object", "properties": {"title": {"type": "string"}, "kind": {"type": "string"}, "content": {"type": "string"}}, "required": ["content"]}}),
                json!({"name": "fast_read_file", "description": "FastTools: 安全读取工作区文本文件片段", "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}, "max_lines": {"type": "integer"}}, "required": ["path"]}}),
                json!({"name": "settings_gateway_status", "description": "SettingsMCP: 读取网关活跃组数、订阅池与工作集状态", "inputSchema": {"type": "object", "properties": {}}}),
            ];
            if let Ok(lib) = ctx.ecosystem.list_library() {
                for sk in lib.into_iter().filter(|l| l.enabled && l.kind == "skill") {
                    tools.push(json!({
                        "name": format!("skill_{}", sk.id),
                        "description": format!("SkillRouter: 读取技能 `{}` 文档", sk.name),
                        "inputSchema": {"type": "object", "properties": {}}
                    }));
                }
            }
            // §4.432 喜鹊工具类插件：经同一个 MCP 路由暴露（命名 <短名>_<工具名>）
            for t in ctx.plugin_market.mcp_tools() {
                let Some(tname) = t.get("name").and_then(Value::as_str) else { continue };
                if tools.iter().any(|x| x.get("name").and_then(Value::as_str) == Some(tname)) {
                    continue;
                }
                let desc = t.get("description").and_then(Value::as_str).unwrap_or("");
                let input_schema = t
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
                tools.push(json!({
                    "name": tname,
                    "description": if desc.is_empty() { format!("喜鹊插件工具: {tname}") } else { format!("喜鹊插件工具: {desc}") },
                    "inputSchema": input_schema,
                }));
            }
            json!({ "tools": tools })
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match name {
                "memory_add" => {
                    let c = args.get("content").and_then(Value::as_str).unwrap_or("");
                    let s = args.get("scope").and_then(Value::as_str).unwrap_or("global");
                    let t = args.get("tags").and_then(Value::as_str).unwrap_or("");
                    match ctx.ecosystem.add_memory(s, "mcp", t, c) {
                        Ok(rid) => json!({"content": [{"type": "text", "text": format!("已保存记忆 #{rid}")}]}),
                        Err(e) => json!({"isError": true, "content": [{"type": "text", "text": e}]}),
                    }
                }
                "memory_search" => {
                    let q = args.get("query").and_then(Value::as_str).unwrap_or("");
                    let lim = args.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
                    match ctx.ecosystem.search_memory(q, lim) {
                        Ok(hits) => json!({"content": [{"type": "text", "text": serde_json::to_string_pretty(&hits).unwrap_or_default()}]}),
                        Err(e) => json!({"isError": true, "content": [{"type": "text", "text": e}]}),
                    }
                }
                "artifact_create" => {
                    let title = args.get("title").and_then(Value::as_str).unwrap_or("Artifact");
                    let kind = args.get("kind").and_then(Value::as_str).unwrap_or("html");
                    let content = args.get("content").and_then(Value::as_str).unwrap_or("");
                    match ctx.ecosystem.save_artifact(title, kind, content) {
                        Ok(a) => json!({"content": [{"type": "text", "text": format!("Artifact 已生成: /artifacts/{}", a.id)}]}),
                        Err(e) => json!({"isError": true, "content": [{"type": "text", "text": e}]}),
                    }
                }
                "fast_read_file" => {
                    let p = args.get("path").and_then(Value::as_str).unwrap_or("");
                    let max_l = args.get("max_lines").and_then(Value::as_u64).unwrap_or(120) as usize;
                    match std::fs::read_to_string(p) {
                        Ok(txt) => {
                            let head = txt.lines().take(max_l).collect::<Vec<_>>().join("\n");
                            json!({"content": [{"type": "text", "text": head}]})
                        }
                        Err(e) => json!({"isError": true, "content": [{"type": "text", "text": e.to_string()}]}),
                    }
                }
                "settings_gateway_status" => {
                    let snap = ctx.registry.snapshot();
                    let status = json!({
                        "groups": snap.groups.len(),
                        "subs_enabled": ctx.subs.any_enabled(),
                        "bun_enabled": ctx.bun_host.is_enabled(),
                        "ledger_enabled": ctx.ledger.is_enabled(),
                    });
                    json!({"content": [{"type": "text", "text": status.to_string()}]})
                }
                other if other.starts_with("skill_") => {
                    let sid = other.trim_start_matches("skill_");
                    let text = ctx
                        .ecosystem
                        .list_library()
                        .ok()
                        .and_then(|v| v.into_iter().find(|i| i.id == sid).map(|i| i.content))
                        .unwrap_or_else(|| "未找到该 Skill".into());
                    json!({"content": [{"type": "text", "text": text}]})
                }
                other if ctx.plugin_market.mcp_has_tool(other) => {
                    let market = ctx.plugin_market.clone();
                    let nm = other.to_string();
                    let a = args.clone();
                    match tokio::task::spawn_blocking(move || market.mcp_call(&nm, &a)).await {
                        Ok(Ok(text)) => json!({"content": [{"type": "text", "text": text}]}),
                        Ok(Err(e)) => json!({"isError": true, "content": [{"type": "text", "text": e}]}),
                        Err(e) => json!({"isError": true, "content": [{"type": "text", "text": format!("插件工具执行被中断: {e}")}]}),
                    }
                }
                _ => json!({"isError": true, "content": [{"type": "text", "text": format!("未知 MCP 工具: {name}")}]}),
            }
        }
        _ => json!({"ok": true}),
    };
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts5_memory_and_artifact_lifecycle() {
        let dir = std::env::temp_dir().join("gw_eco_test");
        let _ = std::fs::remove_dir_all(&dir);
        let store = EcosystemStore::open_lazy(&dir);
        let id1 = store.add_memory("global", "claude", "rust,oauth", "Use DPoP ES256 for CodeArts").unwrap();
        let id2 = store.add_memory("global", "claude", "rust,oauth", "Use DPoP ES256 for CodeArts").unwrap();
        assert_ne!(id1, id2);
        let hits = store.search_memory("DPoP", 10).unwrap();
        assert!(!hits.is_empty());
        let deduped = store.tidy_duplicate_memories().unwrap();
        assert_eq!(deduped, 1);

        let art = store.save_artifact("Chart", "html", "<h1>Hi</h1>").unwrap();
        let fetched = store.get_artifact(&art.id).unwrap().unwrap();
        assert_eq!(fetched.title, "Chart");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
