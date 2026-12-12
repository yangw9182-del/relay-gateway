# 上游追踪与增量合并规范（TraeWorkAssistant × magpie × 本地工具）

## 为什么采用「契约 + 常量 + 适配器」合并机制
- `smart-open/TraeWorkAssistant`（MIT，Rust 153k 行 + Tauri React 51k 行）与 Tauri `commands/` 强耦合。
- `yetone/magpie`（MIT，Go 767k 行 + 手写 JS 127k 行）为 Go 代码且上游明确不接受 PR，高频发版（日均数十个 tag）。
- 我们的 `rust_gateway` 核心优势是 **3.7–55 MB 极低常驻内存、秒级冷启、2.8 万站配置驱动签到与万级中转站调度内核**。若直接 `git merge` 两套异构前端与重运行时（Bun 引擎 / 1.6GB GGUF 模型 / MITM 常驻），内存会立刻突破 600MB–2GB。

## 快速接入：一条命令出结论（日常就用这个）

```powershell
# 首次：把上游浅克隆到仓库外（只做一次，之后一直复用）
git clone --depth=50 https://github.com/smart-open/TraeWorkAssistant D:\tmp\upstream_inspect\TraeWorkAssistant
git clone --depth=50 https://github.com/yetone/magpie              D:\tmp\upstream_inspect\magpie

# 日常体检（拉最新 + 分类 + 出结论 + 落 Markdown 报告）
gw-cli upstream-check --fetch --md
```

输出分三步，**只看最后的「汇总」和每条上游的结论**即可：

```
== trae_work_assistant (pin=3d5e423, branch=main) ==
  新提交 6 条：…
  命中：协议 5 / 常量 0 / 文档 1 / 测试 0 → **建议移植**
    [contract] src-tauri/src/tasks/random_checkin.rs +97/-10
    …
=== 汇总 ===
  trae_work_assistant   建议移植  (ahead 6)
  magpie                建议移植  (ahead 758)
报告已写入: upstream/notes/drift-2026-12-12.md
```

四种结论 → 四种动作，不用再自己判断：

| 结论 | 含义 | 动作 |
| --- | --- | --- |
| **无需移植** | `watch_paths` 一个文件都没动 | 直接把 `PINS.json` 的 `commit` 前进到新 HEAD，收工 |
| **仅文档参考** | 只有 `.md` / 测试变化 | 读改动段落，必要时补我们的注释或单测；然后前进 `commit` |
| **常量核查** | 只动了 Effort 表 / 限流阶梯 / 目录 / 脱敏词表 | 对表更新我们对应的常量文件，跑单测；然后前进 `commit` |
| **建议移植** | 命中协议实现（`contract`） | 按下面的分层流程真动手，改完再前进 `commit` |

`--md` 报告（`upstream/notes/drift-<日期>.md`）里每条上游都带：pin→HEAD、最新 tag、提交列表、按「协议/常量/文档/测试」分类的文件表。**报告是提交物**，跟着移植一起进仓库，方便回溯。

### 分类规则（`classify_path`）
| 分类 | 判定 |
| --- | --- |
| `docs` | `.md`、`docs/` 开头、`changelog` 开头 |
| `test` | `_test.`、`test_` 开头、`/tests/`、`/testdata/` |
| `constant` | 路径含 `/efforts`、`limits`、`pricing`、`catalog/`、`masking` |
| `contract` | 其余全部（协议/路由/池化/签到等真实实现） |

### 参数
| 参数 | 说明 |
| --- | --- |
| `--dir <目录>` | 上游克隆根目录，默认 `D:\tmp\upstream_inspect` |
| `--pins <文件>` | 基线文件，默认自动找 `upstream/PINS.json` |
| `--fetch` | 先 `git fetch --quiet origin <branch> --depth=100` 再比对 |
| `--md [路径]` | 写 Markdown 报告；不给路径则用 `upstream/notes/drift-<YYYY-MM-DD>.md` |

## 标准上游跟进流程（零膨胀）

1. **浅克隆上游副本到仓库外**（例如 `D:\tmp\upstream_inspect\{TraeWorkAssistant,magpie}`），不污染主仓体积。
2. **运行 `gw-cli upstream-check --fetch --md`**，按上表读结论。
3. **按层移植 + Golden 对拍**：
   - **协议层** (`crates/gw-protocol`)：纯函数无 IO，直接增补请求/响应/SSE 单测对拍；
   - **安全与脱敏** (`crates/gw-api/src/{keys,mask}.rs`)：子 Key 与内存态脱敏只通过清晰 Trait/中间件接入 `relay`；
   - **代理/桥接/看门狗** (`crates/gw-api`, `crates/gw-cli`)：独立模块适配本地 `proxy_pool_gui`、`codearts_bridge`、`gateway_watchdog`；
   - 完成后更新 `PINS.json` 中的 `commit` 与 `upstream/notes/<date>.md`。

### 常用落点对照（上游文件 → 我们的模块）
| 上游变更 | 我们改哪里 |
| --- | --- |
| `api_server/{routes,retry,pool,payload,sse}.rs` | `crates/gw-api/src/relay.rs`、`sub_relay.rs`、`routing_policy.rs` |
| `api_server/{efforts,api_keys,cross_pool}.rs` | `gw-runtime/src/pace.rs`、`gw-api/src/keys.rs` |
| `tasks/random_checkin.rs` | `gw-runtime/src/{random_checkin,checkin,sub_checkin}.rs` |
| `commands/oauth.rs`、`icube_auth.rs`、`switcher/machine.rs` | `gw-runtime/src/{trae_auth,upstream}.rs`、`gw-core/src/fingerprint.rs` |
| `device_proxy/ca.rs` | `gw-api/src/https_mitm.rs` |
| `commands/workbuddy/` | `gw-runtime/src/workbuddy.rs` |
| magpie `docs/subsystems/*.md` | 只读参考，用于校验我们的路由/会话/回退语义 |
| magpie `internal/gateway/*.go` | `gw-api/src/{relay,sub_relay}.rs`、`gw-runtime/src/picker.rs` |
| magpie `internal/provider/*.go` | `gw-runtime/src/{extra_providers,trae_auth}.rs` |
| magpie `internal/catalog/bundled/api.json.gz` | `models_inventory.json` / `gw-runtime/src/caps.rs` |
| magpie `internal/masking/masking.go` | `gw-api/src/mask.rs` |

### `PINS.json` 字段语义（别搞混）
| 字段 | 含义 |
| --- | --- |
| `updated_at` | **最近一次体检的日期**，不代表已经移植 |
| `commit` | **已移植到本仓库的基线**，只有真移植完才前进 |
| `latest_seen` | 最近一次体检看到的上游 HEAD / ahead 数 / 结论 / Release tag，**只作记录，工具不读它** |

所以「体检过了但还没动手」时，只改 `updated_at` 和 `latest_seen`，`commit` 原封不动——这样下次体检仍会把同一批变更报出来，不会被误判成已完成。

## 低资源占用红线
- 常驻物理内存（空闲 / 轻量接口）控制在 **≤ 60 MB**（Windows `SetProcessWorkingSetSize` 启动与托盘回收 + `WEBVIEW2` `--max-old-space-size=96`）。
- 可选重能力（外部 CLI 桥接、`codearts` 子进程、后续可选本地 MITM/DPAPI Vault）一律按需拉起或 Feature 隔离，默认零常驻线程与内存开销。
