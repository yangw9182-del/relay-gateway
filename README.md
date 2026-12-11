# Relay Gateway · Rust 重构版

原项目（`D:\个人文件\桌面\代理IP工具` 下的 Python 版 `smart_gateway.py` + `proxy_pool.py` + `relay_checkin.py`）
的 Rust 重写。**原项目一个文件都没动**，两边可以同时跑、共用同一份配置与数据资产，
但端口、代理库、状态文件各自独立，互不覆盖。

## 为什么重写

| | Python 版 | Rust 版 |
|---|---|---|
| 启动时间 | 8–15 秒（要 import 一堆东西 + 读 15MB 配置 + 8.6MB 清单） | < 1 秒 |
| 内存（实测） | 305MB（pid 1520，`smart_gateway.py`） | **184MB**（release，同功能；只留 200 组时 41MB） |
| 单次请求延迟 | 别名改写 + 路由要过 GIL | 全异步，无 GIL，同链路快 0.5–1.5s |
| 部署 | 需要装 Python 3.13 + requests/urllib3 依赖 | 一个 exe，双击即开，无依赖 |
| 界面 | 单文件 HTML，靠轮询 | 内嵌面板 + 桌面窗口（WebView2），5s 增量刷新 |

功能不是"简化版"，是把 Python 版分散在 9000 多行里的逻辑按职责拆开重新实现，
并补上了 Python 版里缺失的几处（能力快照、代理地理标注、签到口径护栏）。

## 目录分层

```
rust_gateway/
├── Cargo.toml                  # workspace，四个 crate 严格单向依赖
└── crates/
    ├── gw-core/                # ① 领域层：不碰 IO，纯逻辑，可单测
    │   ├── config.rs           #    配置模型，#[serde(flatten)] 保证无损往返
    │   ├── model.rs            #    模型名归一（版本尾/中转前缀/档位/角标）
    │   ├── error.rs            #    上游错误分类（8 类）+ 假成功识别
    │   └── fingerprint.rs      #    客户端指纹（SDK 版本 × Python 版本）
    ├── gw-runtime/             # ② 运行时层：有状态，但不碰 HTTP 服务
    │   ├── registry.rs         #    配置快照 / 热加载 / 模型索引 / 别名 / 路径路由
    │   ├── picker.rs           #    选号漏斗（主力优先 → 能力 → 声明 → 兜底）
    │   ├── state.rs            #    账号健康度、冷却、熔断、粘滞
    │   ├── caps.rs             #    站方能力快照读取（chat_caps.d/*.json）
    │   ├── probe.rs            #    能力补测：真打一轮上游，产出快照
    │   ├── upstream.rs         #    上游 HTTP 客户端、首字节确认、流式转接
    │   ├── proxy.rs            #    代理池：拉取 / 测速 / 地域打标 / 一账号一出口
    │   └── checkin.rs          #    签到引擎 + 状态存储（口径与 Python 版一致）
    ├── gw-api/                 # ③ 接口层：HTTP 服务 + 内嵌前端
    │   ├── app.rs              #    应用装配、鉴权
    │   ├── relay.rs            #    OpenAI 兼容转发（/v1/chat/completions 等）
    │   ├── admin.rs            #    管理 API（面板用）
    │   ├── tasks.rs            #    后台任务：配置热加载、代理刷新/复测、每日签到
    │   ├── ui.rs               #    内嵌静态资源（rust-embed）
    │   └── web/                #    面板源码（index.html / app.js / style.css）
    ├── gw-cli/                 # ④ 入口 A：控制台模式 `gw-cli serve`
    └── gw-desktop/             # ④ 入口 B：桌面窗口 `relay-gateway`（WebView2）
```

依赖方向只有一条：`gw-desktop / gw-cli → gw-api → gw-runtime → gw-core`。
反过来一律不允许，所以核心逻辑（模型归一、错误分类、指纹、选号）全部可以脱离网络单测。

## 构建

**推荐走 GitHub 云编译**，不用本地 `cargo build --release`（本地一次 4–5 分钟且吃满 CPU）：

```bash
git push                       # 推 main 即触发 .github/workflows/build.yml
```

流水线：`cargo test` 当门禁 → `cargo build --release` → 打包 `relay-gateway-<ver>-windows-x64.zip`
（含 `relay-gateway.exe`、`gw-cli.exe`、两个启动脚本、README）→ 上传 artifact。
打 tag 会自动挂到 Release 页：

```bash
git tag v0.1.0 && git push origin v0.1.0
```

本地构建（离线/急着看效果时）：

```bash
cd rust_gateway
cargo build --release          # 得到 target/release/relay-gateway.exe 与 gw-cli.exe
cargo test                     # 33 个单测
```

Windows 上如果 `cargo build` 报 `failed to remove file ...\gw-cli.exe: 拒绝访问 (os error 5)`，
是旧进程还在跑，先：

```powershell
Get-Process gw-cli,relay-gateway -ErrorAction SilentlyContinue | Stop-Process -Force
```

## 启动

| 方式 | 命令 | 端口 |
|---|---|---|
| 桌面窗口（推荐） | 双击 `启动Rust网关-窗口版.bat` | 8788 |
| 控制台 | 双击 `启动Rust网关-控制台版.bat` | 8789 |
| 手动 | `relay-gateway.exe --port 8788 --config <path>` | 自定 |

面板与 OpenAI 兼容接口同址：`http://127.0.0.1:8788/`。

## 发布包与敏感信息

> 桌面端推荐装**安装包**：`RelayGateway-<ver>-Setup.exe`，双击安装、自动建开始菜单与桌面快捷方式、带卸载器。
> 安装目录是 `%LOCALAPPDATA%\Programs\Relay Gateway`（随升级覆盖、卸载删除），
> **用户数据一律落在 `%LOCALAPPDATA%\RelayGateway`**，升级和重装都不会丢。
> 装完第一次打开如果没有配置，程序会**自动在该数据目录生成一份空配置**（只含 `"groups": {}`，
> 没有入口密钥 = 不校验），面板直接可用，站点/账号在面板里自己加。

压缩包 `relay-gateway-<ver>-windows-x64.zip` 里是免安装版，解压即用：

```
RelayGateway-<ver>-Setup.exe   正式安装包（可选，装了就用不着下面的）
relay-gateway.exe            主程序（前端已内嵌，单文件即可跑）
gw-cli.exe                   命令行：check / roundtrip / serve / pick / explain
启动Rust网关-窗口版.bat       双击开桌面窗口
启动Rust网关-控制台版.bat     双击开控制台
README.md
```

包里**不含任何配置、密钥、签到数据、代理库**——打包脚本只 `Copy-Item` 这几个文件，
`git ls-files` 里也没有 `gateway_config.json` / `checkin_config.json` / `checkin_state.json`
/ `proxy*.db` / `chat_caps.d/`（都在 `.gitignore` 里）。

别人的数据全在他自己机器上：

| 文件 | 位置 | 说明 |
|---|---|---|
| `gateway_config.json` | 配置所在目录 | 分组、账号、key、别名。装安装包时默认在数据目录，也可放任意位置再用「导入现有配置」指过去 |
| `checkin_config.json` | 同上 | 签到站点与账号（生产环境与 Python 版共用同一份，只写不改格式） |
| `checkin_state.json` | 同上 | 签到状态，写入口径与 Python 版逐字段对齐 |
| `proxy_rust.db` / `proxy.db` | 同上 | 出口池；`proxy.db` 首次启动只读导入，之后各管各的 |
| `chat_caps.d/*.json` | 同上 | 站方能力快照，缺了就按站点清单估算 |
| `window.json` | 同上 | 桌面端窗口大小/位置/最大化，纯 UI 偏好，删了无影响 |

「同上」= `gateway_config.json` 所在目录（安装版默认 `%LOCALAPPDATA%\RelayGateway`）。
桌面端在「设置 · 系统」里能看到当前生效的完整路径；已经有一份旧配置时，
点那里的**导入现有配置**选一下即可，程序会记下路径并自动重启，
**不复制、不覆盖**你原来的文件（复制会产生两份互相打架的数据）。

首启行为：找不到配置时**自动在数据目录生成空配置**（`{"groups":{}}`，不是含密钥的模板），
`entry_key` 为空表示不校验，临时入口密钥只在 `GET /api/session`（仅回环）返回，面板打开后自动填入本地存储。
所以**把自己的机器目录整个拷给别人会连密钥一起带走**——只发安装包或 zip，不要发目录。

自己换机器/迁移时保留以上五个文件即可，格式向后兼容（新增字段一律
`#[serde(default, skip_serializing_if = "Option::is_none")]`，`gw-cli roundtrip`
可验证「读入 → 写出」零差异）。

## 升级与更新

- 面板「设置 · 系统与高级」里有 **检查 GitHub 更新**。查到新版本后会直接给出 **下载安装包** 按钮（指向 Release 里
  `RelayGateway-<ver>-Setup.exe`）和 **查看更新说明**，不用自己去网页里翻。
- 版本比较走语义版本（`0.2.10` 比 `0.2.2` 新），不会出现「明明更新了却提示已是最新」。
- 装新版直接覆盖安装即可：程序本体在 `%LOCALAPPDATA%\Programs\Relay Gateway`，
  你的配置/签到/代理库都在 `%LOCALAPPDATA%\RelayGateway`，**升级、重装、卸载都不会动它们**。
- 桌面端会记住上次的窗口大小、位置和是否最大化（存在数据目录的 `window.json`）。
  换了显示器或拔掉外接屏导致旧坐标落在屏幕外时，只恢复尺寸，不会把窗口丢到看不见的地方。

### 内存占用怎么理解

| 跑法 | 常驻内存（任务管理器 Working Set） | 说明 |
|---|---|---|
| `gw-cli.exe serve`（控制台版） | **约 0.3 MB** 空载，跑满流量也就几十 MB | 纯服务，无界面，最省 |
| `relay-gateway.exe`（桌面窗口） | 主进程约 40 MB + WebView2 约 110 MB ≈ **150 MB** | 那 110 MB 是 Windows 自带的 Edge WebView2 运行时，任何 Tauri/Electron 应用都躲不掉 |

想要极省内存、只当网关用，就用「启动-控制台版.bat」（或 `gw-cli.exe serve`），面板照旧用浏览器开
`http://127.0.0.1:8788/` 访问。桌面窗口适合要托盘常驻、开机关机自动起、不想开浏览器的场景。

## 与原 Python 版的关系

**共用（只读）**
- `gateway_config.json` —— 分组、账号、别名、通配规则
- `models_inventory.json` —— 站方 /models 探测结果（8.6MB，3696 组、19.7 万条）
- `chat_caps.d/*.json` —— 站方能力快照（404 个模型）。Rust 版自己也能**产出**：
  网关会挑用得最多、又缺证据的模型，每 5 分钟按需补测一轮（手动入口：
  设置页「能力快照」卡片，或 `POST /api/caps/probe {"model":"..."}`）。
- `proxy.db` —— 首次启动时**只读**导入"曾经真出过字"的出口（3.7 千条），之后各管各的
- `checkin_state.json` —— 签到状态，写入口径与 Python 版逐字段对齐

**各自独立**
- 端口：Python 8787 / Rust 8788（窗口）或 8789（控制台）
- 代理库：Python `proxy.db` / Rust `proxy_rust.db`
- 签到自动执行：**Rust 版默认关闭**（`GW_CHECKIN_AUTO=1` 才开）。
  两个进程同时签到会重复登录、抢同一份状态文件，生产上只让一边跑。

## 控制台能做什么

面板 / 也能调用的写接口（都要 `Authorization: Bearer <entry_key>`，只有 `GET /api/session`
免鉴权且仅限本机回环——桌面版靠它自动填密钥）：

| 场景 | 接口 |
|---|---|
| 新增上游站点（供应商） | `POST /api/groups/new {id, base_url, path?, tier?, account?, key?}` |
| 给站点补账号 | `POST /api/groups/{gid}/new-account {name, key, models?, direct?}` |
| 删账号 / 换 key / 开关账号 | `POST /api/groups/{gid}/drop-account`、`/account {name, key?}`、`/account {name, enabled}` |
| 开关站点、改直连 | `POST /api/groups/{gid} {enabled?, use_proxy?}` |
| 全部换新出口 / 单账号换 | `POST /api/proxy/rebind {account?}` |
| 手动拉黑 / 解除某出口 | `POST /api/proxy/blacklist {url, hours=6}`（`hours=0` 解除） |
| 重置冷却与黑名单 | `POST /api/recheck` |
| 补测某模型真实可用性 | `POST /api/caps/probe {model, limit?, all?, concurrency?}` |
| 发一条真实测试请求 | `POST /api/test {model, prompt?}` |
| 签到站点清单（2.9 万站分页） | `GET /api/checkin/sites?filter=todo&offset=0&limit=120&q=` |
| 需人工过码的站（带账号密码） | `GET /api/checkin/manual` |
| 更新 tokenfaucet 这类 cookie | `POST /api/checkin/cookie {cookie}`（写前备份 `checkin_config.json`） |
| 趋势采样（概览折线） | `GET /api/series?minutes=30` |

所有写盘都走 `Registry::replace`：内容没变化就不重写 10MB 文件；组数掉超 2% 直接拒写；
写前自动留 `gateway_config.json.bak_rust_<ts>`。

### 签到接口的两个细节

- `GET /api/checkin/sites` 的 `total` 恒为站点总数（约 2.9 万），**不是过滤后的条数**；
  `returned` 才是本页实际条数。`dist` 字段只在 `offset=0` 时返回
  （`{done,todo,skip,fail}`，对**全部**站点统计，不是当前页），前端据此画状态分布图。
- `POST /api/checkin/run` 对瞬时性失败（超时、网络、5xx、会话过期）的单站最多再重试 2 轮
  （退避 1.2s / 3s，重试并发 ≤ 4），响应里的 `retried` 是重试过的站数。
  验证码、永久性失败（站点已死）、以及「登录失败」**不重试**——凭据错重试只会把账号推向死标记。

## 反代防风控做了什么

上游中转站大多按客户端特征识别，所以出站请求尽量对齐真实浏览器：

| 层 | 做法 |
|---|---|
| UA / `sec-ch-ua` / `sec-ch-ua-platform` | 按站点配置选 UA 池，Client Hints 与 UA 版本一致 |
| Fetch 元数据 | `sec-fetch-site/mode/dest`、`priority: u=1, i` 与导航类请求一致 |
| 压缩协商 | 只声明本端真能解的 `gzip, deflate, br`（不谎报 zstd） |
| HTTP/2 | 自适应窗口 + 6MB 流窗口 / 15MB 连接窗口，避免小窗口被判定为非浏览器 |
| 分组/并发 | 选号打分含账号级 × 站点级双拥塞因子，不把一个站点的账号同时打满 |
| 熔断 | 连续失败 5/8 次或明确「无此模型」时整组摘除该模型，成功后立即解除 |
| 重试 | 抖动退避（80ms 起翻倍 + 随机抖动，封顶 600ms），避免重试风暴 |

边界说明：`GET /api/settings/masking` 的 `fingerprint` 字段由后端 `FINGERPRINT_CAPS`
自述，面板「设置 · 隐私与伪装」直接渲染。**TLS/JA3 指纹不做**——Rust `rustls`
的 ClientHello 在编译期固定，要改得像 Chrome 需要 BoringSSL 级客户端，收益与风险不划算。

## 界面

![概览](docs/shots/overview.png)



Apple HIG 风格：明暗随系统（`prefers-color-scheme`），侧栏不超过两级，表格列头点击
可排序（`aria-sort` 双向、键盘 Enter/空格也可），所有图标是内联 SVG（无 CDN、无构建步骤，
`cargo build` 直接内嵌进 exe）。

七个视图：概览（趋势折线 / 成功率环 / 热门模型 / 最近调用 / 一键操作）、接入站点
（搜索 + 分页 + 右侧检查器，账号级开关与换 key）、可用模型（按可用账号排序）、调用记录、
代理池（国家分布 / 样本 / 拉黑中）、签到（本轮记录 / 站点凭据 / 需人工过码 / 2.9 万站清单）、
设置与自检（路由、新增站点、能力快照、维护、入口密钥）。

## 关键实现说明（踩过的坑）

1. **上游按客户端指纹识别**。用自己编的 UA（如 `dsh-gateway/1.0`）打中转站，
   对方会把 `model` 读成空并回 `400 Model name not specified`。
   必须发 `User-Agent: OpenAI/Python <ver>` + 全套 `x-stainless-*` 头。
   `gw-core/src/fingerprint.rs` 按账号名稳定分配 10 组版本组合，账号可用
   `"device": "2.54.0/3.12.7"` 钉死。
2. **"无模型清单"不等于"支持任意模型"**。15905 个组里有 14920 个没有清单，若当成
   通配就会让每个冷门模型逐个撞满墙钟。真正判据是三层：
   站方 `/models` 清单 → 组声明 → 账号清单，全都没有才走兜底轮转（每轮最多 400 组）。
3. **主力优先要有边界**。tier=fast 的组里也有 `model_rules: ["*"]` 的坏站，
   无条件提权会让它排在商汤后面第二位、每个请求都撞它。现在只有"确实声明了这个模型"
   的组才进主力优先队列。
4. **签到状态文件不能整体覆盖**。Python 版曾因并发 load/save 把 4158 站截断成 139 站。
   `gw-runtime/src/checkin.rs` 的 `StateStore::apply` 只做字段合并，且落盘前比对
   旧文件站数（旧 > 200 且新 < 旧×0.6 直接拒写并另存 `.rejected.<ts>`）。
5. **一账号一出口按 IP 排除**，不是按 `ip:port` —— 同一 IP 上常挂多个端口的代理，
   按端口排除等于没排除，上游看到的就是一个 IP 在用十几个 key 刷额度。
