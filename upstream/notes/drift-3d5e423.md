# 上游漂移报告

- 生成时间：2026-12-12 10:17:37 UTC
- 基线文件：`upstream/PINS.json`（updated_at 2026-12-07）
- 代码库：2

> 由 `gw-cli upstream-check --md` 生成。**建议移植**=命中协议实现，需按契约改我们的代码；**常量核查**=只需对表；**仅文档参考**=可以先不动。

## trae_work_assistant（建议移植）

- 仓库：https://github.com/smart-open/TraeWorkAssistant
- 基线 pin：`3d5e423` → HEAD：`3d5e423`
- 新增提交：6 条
- 命中 watch：协议 5 / 常量 0 / 文档 1 / 测试 0

<details><summary>提交列表</summary>

```
7352287 feat(release): 3.9.11——Buddy 积分差额兜底（#260）+ Trae 快照新鲜度下发（#261）+ TUN 限流更新检查回退（#264）
7f0b855 Merge PR #263: CodeArts OAuth 回调准入只认 ticket_id，修复浏览器登录恒失败
87d6519 fix(codearts): OAuth 回调不再拿 state 当校验标记，修好浏览器登录恒定失败
3b2aca4 fix(review): 全量问题清单核对修复批（25 条 + 四轮审查）
a1fbf73 chore(release): 3.9.11 并入 3.9.10 版本段，当前版本调回 3.9.10
6b93e0c feat(checkin): 定时签到可关闭（#255）+ Trae 缓存命中率实时回查（#251）+ 夜间卡死治理收尾与 Qoder 签到开关布局调整
```

</details>

| 分类 | 文件 | 增删 |
| --- | --- | --- |
| contract | `src-tauri/src/tasks/random_checkin.rs` | +97 / -10 |
| contract | `src-tauri/src/api_server/routes.rs` | +47 / -7 |
| contract | `src-tauri/src/commands/workbuddy/credits.rs` | +26 / -4 |
| contract | `src-tauri/src/commands/oauth.rs` | +13 / -1 |
| contract | `src-tauri/src/api_server/pool.rs` | +8 / -0 |
| docs | `CHANGELOG.md` | +19 / -11 |

## magpie（建议移植）

- 仓库：https://github.com/yetone/magpie
- 基线 pin：`7eb2342` → HEAD：`7eb23421`（最新 tag `v0.1.5903`）
- 新增提交：100 条
- 命中 watch：协议 80 / 常量 1 / 文档 5 / 测试 72

<details><summary>提交列表</summary>

```
9f0b6b6b gateway: a request's tools are checked for root unions without decoding them
3435edf0 agent: Infinitary's row picks the protocol of magpie's connection file (#9814)
13d5cfc7 imgmask: a value read with a look-alike letter is still found and covered (#9954)
0afa57b4 gui: the window lets go of finished animations, and the context map glides its tiles in px (windy on Discord)
63364af6 about: Memory in use, what magpie and its window and plugin host hold, and which part of magpie holds its heap (windy on Discord)
13b5dac2 gateway: a non-Claude model's thinking display is cut in the model's one copy
540c7512 gui: the window brought back to a page keeps the sheet being filled in
47b14ccb lessons: the lazy-move lesson cites its fix by the sha on main
f90324ef lessons: code moved into a lazily loaded file runs later and throws elsewhere
f97fcd23 gui: Providers' left-alone lines draw when /api/providers has no excluded list
4418fb4a gateway: tools with object roots aren't decoded on every request to find nothing to fold
afecfca7 imgmask: an animated GIF is refused before its frames are decoded
b81e12ed redact: text in images is covered before a request leaves (rigentei on X)
ba7358c3 gateway: a Claude Code request's model and billing line are rewritten in one copy
720ef5a6 plugins: a README's TeX math is drawn (KaCli on Discord)
52cc39e7 update: push an update to a Remote magpie from here (KaCli on Discord)
5ba617a4 gateway: the loop guard's first look reads the conversation alone
565353ab provider: WorkBuddy's mover needs 0.2.70 (plugins#2381, plugins#2394)
7d521a93 gui: GPT-5.4 and later are marked 1M by their whole window (plugins#2380)
3fb7d9b7 deck: the deck's spring takes long frames in steps, so reduced motion holds
```

</details>

| 分类 | 文件 | 增删 |
| --- | --- | --- |
| contract | `internal/gateway/fallback.go` | +357 / -67 |
| contract | `internal/agent/juggler.go` | +404 / -0 |
| contract | `internal/gateway/affinity.go` | +250 / -61 |
| contract | `internal/agent/infinitary.go` | +290 / -0 |
| contract | `internal/agent/nextai.go` | +279 / -0 |
| contract | `internal/agent/t3code.go` | +254 / -14 |
| contract | `internal/agent/claude.go` | +200 / -10 |
| contract | `internal/agent/openclaw.go` | +163 / -34 |
| contract | `internal/gateway/routing.go` | +170 / -25 |
| contract | `internal/agent/dsh_protocol_pick.go` | +183 / -0 |
| contract | `internal/agent/alma.go` | +159 / -15 |
| contract | `internal/agent/detectwait.go` | +137 / -0 |
| contract | `internal/agent/dsh.go` | +121 / -5 |
| contract | `internal/agent/claudedesktop.go` | +106 / -17 |
| contract | `internal/agent/kimi_statusline.go` | +115 / -0 |
| contract | `internal/agent/claude_dirs.go` | +110 / -0 |
| contract | `internal/agent/agents.go` | +81 / -18 |
| contract | `internal/agent/codex.go` | +81 / -10 |
| contract | `internal/gateway/ir.go` | +71 / -10 |
| contract | `internal/agent/agent.go` | +75 / -1 |
| contract | `internal/agent/codebuddy.go` | +62 / -13 |
| contract | `internal/provider/signin.go` | +61 / -12 |
| contract | `internal/agent/omp.go` | +45 / -27 |
| contract | `internal/agent/route.go` | +48 / -24 |
| contract | `internal/agent/opencode_discover.go` | +55 / -9 |
| contract | `internal/agent/sync.go` | +55 / -6 |
| contract | `internal/agent/cliupdate.go` | +51 / -9 |
| contract | `internal/agent/claudedesktop_isolated.go` | +53 / -0 |
| contract | `internal/agent/rename.go` | +52 / -1 |
| contract | `internal/agent/openchamber.go` | +46 / -3 |
| contract | `internal/agent/preview.go` | +45 / -4 |
| contract | `internal/agent/connectinfo.go` | +41 / -2 |
| contract | `internal/agent/scope_gone.go` | +28 / -11 |
| contract | `internal/gateway/codeassist.go` | +29 / -8 |
| contract | `internal/agent/opencode_v2.go` | +36 / -0 |
| contract | `internal/agent/gone.go` | +27 / -5 |
| contract | `internal/agent/reach.go` | +31 / -0 |
| contract | `internal/agent/opencode_protocol.go` | +23 / -7 |
| contract | `internal/agent/pi.go` | +19 / -6 |
| contract | `internal/agent/applied.go` | +23 / -1 |
| contract | `internal/agent/desktopapp.go` | +22 / -2 |
| contract | `internal/agent/grok.go` | +21 / -3 |
| contract | `internal/agent/stash.go` | +18 / -4 |
| contract | `internal/agent/antigravity.go` | +12 / -7 |
| contract | `internal/agent/apprestart.go` | +18 / -1 |
| contract | `internal/agent/hermes.go` | +13 / -6 |
| contract | `internal/agent/wsl.go` | +19 / -0 |
| contract | `internal/agent/zcode.go` | +17 / -2 |
| contract | `internal/agent/zed_credential_other.go` | +17 / -2 |
| contract | `internal/agent/kimi.go` | +16 / -2 |
| contract | `internal/agent/reseat.go` | +14 / -2 |
| contract | `internal/agent/codex_proxy.go` | +15 / -0 |
| contract | `internal/agent/fx.go` | +15 / -0 |
| contract | `internal/agent/cursorlocal.go` | +12 / -2 |
| contract | `internal/agent/opencode_models.js` | +10 / -3 |
| contract | `internal/agent/copilotjetbrains.go` | +9 / -2 |
| contract | `internal/agent/zed.go` | +9 / -2 |
| contract | `internal/agent/tune.go` | +6 / -2 |
| contract | `internal/agent/minimax.go` | +3 / -4 |
| contract | `internal/agent/orca.go` | +4 / -3 |
| contract | `internal/agent/avibe.go` | +2 / -4 |
| contract | `internal/agent/gen.go` | +3 / -3 |
| contract | `internal/agent/claudescience.go` | +5 / -0 |
| contract | `internal/agent/claudescience_wsl.go` | +5 / -0 |
| contract | `internal/agent/popagent.go` | +5 / -0 |
| contract | `internal/agent/tinycast.go` | +5 / -0 |
| contract | `internal/agent/hanako.go` | +2 / -2 |
| contract | `internal/agent/shelley.go` | +2 / -2 |
| contract | `internal/agent/dim_daemon.go` | +3 / -0 |
| contract | `internal/agent/miniq.go` | +3 / -0 |
| contract | `internal/agent/bub.go` | +1 / -1 |
| contract | `internal/agent/codex_quit_relay.go` | +0 / -2 |
| contract | `internal/agent/kun.go` | +1 / -1 |
| contract | `internal/agent/nowledgemem.go` | +1 / -1 |
| contract | `internal/agent/paseo.go` | +1 / -1 |
| contract | `internal/agent/qwenpaw.go` | +0 / -2 |
| contract | `internal/gateway/cors.go` | +1 / -1 |
| contract | `internal/provider/google.go` | +1 / -1 |
| contract | `internal/agent/codex_profile.go` | +1 / -0 |
| contract | `internal/agent/uninstall.go` | +1 / -0 |
| constant | `internal/masking/masking.go` | +59 / -1 |
| docs | `docs/subsystems/gateway-routing.md` | +408 / -59 |
| docs | `docs/subsystems/gateway-sessions.md` | +267 / -16 |
| docs | `docs/subsystems/providers-accounts.md` | +159 / -34 |
| docs | `docs/subsystems/agent-wiring.md` | +38 / -28 |
| docs | `docs/subsystems/gateway-middleware.md` | +3 / -3 |
| test | `internal/agent/infinitary_test.go` | +442 / -9 |
| test | `internal/agent/juggler_test.go` | +436 / -0 |
| test | `internal/agent/nextai_test.go` | +372 / -0 |
| test | `internal/agent/kimi_statusline_test.go` | +285 / -0 |
| test | `internal/agent/openclaw_test.go` | +236 / -1 |
| test | `internal/agent/dsh_protocol_pick_test.go` | +233 / -0 |
| test | `internal/agent/leftover_test.go` | +232 / -0 |
| test | `internal/agent/preview_live_test.go` | +213 / -0 |
| test | `internal/agent/claude_dir_key_test.go` | +204 / -0 |
| test | `internal/agent/detectwait_test.go` | +186 / -0 |
| test | `internal/agent/omp_own_test.go` | +184 / -0 |
| test | `internal/agent/wsl_openclaw_test.go` | +179 / -0 |
| test | `internal/agent/alma_seen_lean_test.go` | +170 / -0 |
| test | `internal/agent/cliupdate_fresh_test.go` | +155 / -0 |
| test | `internal/agent/openchamber_models_test.go` | +155 / -0 |
| test | `internal/agent/alma_test.go` | +145 / -2 |
| test | `internal/agent/t3code_window_test.go` | +147 / -0 |
| test | `internal/agent/codex_app_route_out_test.go` | +145 / -0 |
| test | `internal/agent/sync_yaml_kept_test.go` | +141 / -0 |
| test | `internal/agent/listed_images_test.go` | +139 / -0 |
| test | `internal/agent/alma_default_test.go` | +137 / -0 |
| test | `internal/agent/claudedesktop_isolated_test.go` | +137 / -0 |
| test | `internal/agent/codebuddy_test.go` | +135 / -0 |
| test | `internal/agent/pi_offered_entry_test.go` | +128 / -0 |
| test | `internal/agent/claude_dirs_test.go` | +127 / -0 |
| test | `internal/agent/dsh_hand_reseat_test.go` | +107 / -0 |
| test | `internal/agent/hermes_anthropic_test.go` | +101 / -5 |
| test | `internal/agent/opencode_channel_test.go` | +104 / -0 |
| test | `internal/agent/claudedesktop_installed_test.go` | +94 / -0 |
| test | `internal/agent/claude_gone_tier_test.go` | +91 / -0 |
| test | `internal/agent/rename_group_test.go` | +88 / -0 |
| test | `internal/agent/connect_stale_test.go` | +87 / -0 |
| test | `internal/agent/claude_compact_cap_test.go` | +75 / -2 |
| test | `internal/agent/grok_url_memo_test.go` | +77 / -0 |
| test | `internal/agent/claude_picker_below_test.go` | +76 / -0 |
| test | `internal/agent/orca_test.go` | +65 / -3 |
| test | `internal/agent/codex_proxy_test.go` | +67 / -0 |
| test | `internal/agent/shown_kept_test.go` | +56 / -0 |
| test | `internal/agent/claude_budget_reclaim_test.go` | +53 / -0 |
| test | `internal/agent/picker_whole_test.go` | +53 / -0 |
| test | `internal/agent/copilotjetbrains_linux_test.go` | +52 / -0 |
| test | `internal/agent/dsh_desktop_cli_test.go` | +50 / -0 |
| test | `internal/agent/dsh_hand_route_test.go` | +50 / -0 |
| test | `internal/agent/stash_test.go` | +46 / -0 |
| test | `internal/agent/install_missing_test.go` | +0 / -37 |
| test | `internal/agent/claudescience_wsl_test.go` | +35 / -0 |
| test | `internal/agent/antigravity_own_models_test.go` | +24 / -9 |
| test | `internal/agent/fx_test.go` | +31 / -0 |
| test | `internal/agent/copilotjetbrains_test.go` | +28 / -0 |
| test | `internal/agent/claude_context_test.go` | +14 / -8 |
| test | `internal/agent/claude_desktop_own_window_test.go` | +15 / -7 |
| test | `internal/agent/window_typed_test.go` | +13 / -9 |
| test | `internal/agent/claude_beside_test.go` | +19 / -0 |
| test | `internal/agent/codex_async_test.go` | +19 / -0 |
| test | `internal/agent/handwired_test.go` | +19 / -0 |
| test | `internal/agent/opencode_protocol_test.go` | +10 / -3 |
| test | `internal/agent/alma_seen_test.go` | +6 / -6 |
| test | `internal/agent/claude_desktop_window_test.go` | +7 / -3 |
| test | `internal/agent/codex_relay_levels_test.go` | +10 / -0 |
| test | `internal/agent/dsh_route_test.go` | +9 / -0 |
| test | `internal/agent/zed_credential_other_test.go` | +8 / -1 |
| test | `internal/agent/agy_shell_test.go` | +7 / -0 |
| test | `internal/agent/claude_tiereffort_test.go` | +4 / -2 |
| test | `internal/agent/testdata/opencode/drive-plugin.mjs` | +4 / -2 |
| test | `internal/agent/wsl_more_test.go` | +4 / -1 |
| test | `internal/agent/claudedesktop_test.go` | +4 / -0 |
| test | `internal/agent/standin_test.go` | +3 / -0 |
| test | `internal/agent/lists_models_test.go` | +1 / -1 |
| test | `internal/agent/preview_test.go` | +1 / -1 |
| test | `internal/agent/wsl_off_test.go` | +2 / -0 |
| test | `internal/agent/wsl_claude_test.go` | +1 / -0 |
| test | `internal/agent/zcode_test.go` | +1 / -0 |
