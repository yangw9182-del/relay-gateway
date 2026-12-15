import { useCallback, useEffect, useState } from 'react';
import {
  Archive,
  BookOpen,
  Brain,
  Code2,
  Coins,
  FolderSync,
  RefreshCw,
  Search,
  Sparkles,
  Terminal,
  Trash2,
} from 'lucide-react';
import { api, del, post } from '../lib/api';
import { fmtClock, fmtInt, fmtMs } from '../lib/format';
import { AppleSwitch, EmptyState, ErrorState, LoadingState, Pill, SegmentedControl, StatCard } from '../components/Controls';
import { Num } from '../components/overview/CountUp';
import { ArmButton } from '../components/Interactions';

type EcoTab = 'library' | 'memory' | 'artifacts' | 'sessions' | 'ledger' | 'backup';

/**
 * 各块数据的加载阶段。以前这里全是 `catch { handleErr(...) }`：请求还没回来时列表
 * 已经是空的，用户看到的是「没有内容」，接口挂了同样是「没有内容」—— 两种情况长得
 * 一模一样，既误导用户也没人发现网关出问题。
 *
 * 现在区分三态：loading（转圈）/ error（说明 + 重试）/ ok（空就显示空态）。
 * 失败时若已经成功过就保持 ok：切 tab 回来或手动刷新的偶发失败，不该把已有列表
 * 换成一整块错误页。
 */
type Phase = 'loading' | 'ok' | 'error';
const afterFail = (p: Phase): Phase => (p === 'ok' ? 'ok' : 'error');

/**
 * `/api/usage/ledger` 的返回结构。
 *
 * 之前这里是 `useState<any>` + 渲染时 `(ledger.recent as any[])`，等于把接口契约
 * 完全交给运行时：字段改名（后端很常见的重构）前端不会报错，只会在界面上变成
 * `undefined` 或 `NaN`。这里按实际用到的字段收窄，多出来的字段（后端会带 catalog
 * 之类的大块）仍允许存在 —— 用索引签名兜住，不阻碍后续扩展。
 */
interface LedgerRecentRow {
  ts?: number;
  model?: string;
  provider?: string;
  prompt_tokens?: number;
  completion_tokens?: number;
  cached_tokens?: number;
  ttft_ms?: number;
  total_ms?: number;
  ok?: boolean;
  cost_usd?: number;
  extra?: {
    real_model?: string;
    attempt?: number;
    hedge?: boolean;
    status?: number;
  };
}

interface LedgerState {
  enabled?: boolean;
  pricing_total?: number;
  pricing?: unknown[];
  overview?: {
    requests?: number;
    prompt_tokens?: number;
    completion_tokens?: number;
    cost_usd?: number;
    cost_cny?: number;
  };
  by_model?: Array<{ model: string; requests?: number; cost_usd?: number; cost_cny?: number }>;
  by_provider?: Array<{ provider: string; requests?: number; avg_ms?: number; cost_usd?: number }>;
  recent?: LedgerRecentRow[];
  [extra: string]: unknown;
}

export function EcosystemPage({
  onToast,
  onAskKey,
}: {
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
}) {
  const [tab, setTab] = useState<EcoTab>('library');

  // Library & MCP
  const [libItems, setLibItems] = useState<any[]>([]);
  const [libId, setLibId] = useState('');
  const [libKind, setLibKind] = useState<'instruction' | 'skill' | 'mcp'>('instruction');
  const [libName, setLibName] = useState('');
  const [libContent, setLibContent] = useState('');
  const [mcpTools, setMcpTools] = useState<any[]>([]);

  // Memory FTS5
  const [memQ, setMemQ] = useState('');
  const [memItems, setMemItems] = useState<any[]>([]);
  const [memScope, setMemScope] = useState('global');
  const [memTags, setMemTags] = useState('');
  const [memText, setMemText] = useState('');

  // Artifacts
  const [artItems, setArtItems] = useState<any[]>([]);
  const [artTitle, setArtTitle] = useState('');
  const [artKind, setArtKind] = useState('html');
  const [artContent, setArtContent] = useState('<h1>Hello RelayGateway Artifact</h1>');

  // Sessions & CLI Bridge
  const [cliEnabled, setCliEnabled] = useState(false);
  const [cliTool, setCliTool] = useState<'claude' | 'codex'>('claude');
  const [cliPrompt, setCliPrompt] = useState('');
  const [cliOut, setCliOut] = useState('');
  const [cliBusy, setCliBusy] = useState(false);
  const [oidcTok, setOidcTok] = useState('');
  const [oidcName, setOidcName] = useState('ci-runner');
  const [oidcKeyOut, setOidcKeyOut] = useState('');
  const [sessions, setSessions] = useState<any[]>([]);

  // Ledger
  const [ledger, setLedger] = useState<LedgerState | null>(null);

  // 各块三态（library 的两张卡片共用一份数据，一次请求）
  const [libPhase, setLibPhase] = useState<Phase>('loading');
  const [memPhase, setMemPhase] = useState<Phase>('loading');
  const [artPhase, setArtPhase] = useState<Phase>('loading');
  const [sessPhase, setSessPhase] = useState<Phase>('loading');
  const [ledgerPhase, setLedgerPhase] = useState<Phase>('loading');
  const [fxInput, setFxInput] = useState('7.25');

  // Backup
  const [bakPass, setBakPass] = useState('');
  const [bakBundle, setBakBundle] = useState('');
  const [syncKind, setSyncKind] = useState<'webdav' | 's3' | 'github_gist'>('webdav');
  const [syncUrl, setSyncUrl] = useState('');
  const [syncUser, setSyncUser] = useState('');
  const [syncSecret, setSyncSecret] = useState('');
  const [syncRegion, setSyncRegion] = useState('us-east-1');
  const [syncS3Sk, setSyncS3Sk] = useState('');

  const handleErr = useCallback(
    (e: any, fallback: string) => {
      const msg = String(e?.message || fallback);
      if (msg.includes('401')) onAskKey();
      onToast(msg, 'bad');
    },
    [onAskKey, onToast]
  );

  const loadLibrary = useCallback(async () => {
    setLibPhase('loading');
    try {
      const [r, m] = await Promise.all([
        api<{ items: any[] }>('/api/ecosystem/library'),
        post<{ result?: { tools?: any[] } }>('/mcp', { jsonrpc: '2.0', id: 1, method: 'tools/list', params: {} }).catch(
          () => ({ result: { tools: [] } })
        ),
      ]);
      setLibItems(r.items || []);
      setMcpTools(m.result?.tools || []);
      setLibPhase('ok');
    } catch (e) {
      setLibPhase(afterFail);
      handleErr(e, '加载 Library 失败');
    }
  }, [handleErr]);

  const loadMemory = useCallback(
    async (q = memQ) => {
      setMemPhase('loading');
      try {
        const r = await api<{ items: any[] }>(`/api/ecosystem/memory?q=${encodeURIComponent(q)}`);
        setMemItems(r.items || []);
        setMemPhase('ok');
      } catch (e) {
        setMemPhase(afterFail);
        handleErr(e, '加载记忆失败');
      }
    },
    [handleErr, memQ]
  );

  const loadArtifacts = useCallback(async () => {
    setArtPhase('loading');
    try {
      const r = await api<{ items: any[] }>('/api/ecosystem/artifacts');
      setArtItems(r.items || []);
      setArtPhase('ok');
    } catch (e) {
      setArtPhase(afterFail);
      handleErr(e, '加载 Artifacts 失败');
    }
  }, [handleErr]);

  const loadSessions = useCallback(async () => {
    setSessPhase('loading');
    try {
      const [s, c] = await Promise.all([
        api<{ sessions: any[] }>('/api/ops/sessions'),
        api<{ enabled: boolean }>('/api/cli/status'),
      ]);
      setSessions(s.sessions || []);
      setCliEnabled(!!c.enabled);
      setSessPhase('ok');
    } catch (e) {
      setSessPhase(afterFail);
      handleErr(e, '加载会话失败');
    }
  }, [handleErr]);

  const loadLedger = useCallback(async () => {
    setLedgerPhase('loading');
    try {
      const r = await api<LedgerState & { usd_cny_rate?: number }>('/api/usage/ledger');
      setLedger(r);
      if (r.usd_cny_rate) setFxInput(String(r.usd_cny_rate));
      setLedgerPhase('ok');
    } catch (e) {
      setLedgerPhase(afterFail);
      handleErr(e, '加载用量账本失败');
    }
  }, [handleErr]);

  useEffect(() => {
    if (tab === 'library') void loadLibrary();
    if (tab === 'memory') void loadMemory();
    if (tab === 'artifacts') void loadArtifacts();
    if (tab === 'sessions') void loadSessions();
    if (tab === 'ledger') void loadLedger();
  }, [tab, loadLibrary, loadMemory, loadArtifacts, loadSessions, loadLedger]);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          {/* §4.100：标题原为「共享生态 · 记忆 · 账本 · 云同步」，比同级页面长一倍，
              且在窄窗口会折行。收回侧栏上的「生态与账本」，四块内容留给副标题。
              §4.160：副标题字号原来这里单独写 12.5px，另外 11 页页头都是 12px ——
              切到生态页标题块会比别页高 1.5px，肉眼能看出页头「涨了一下」。统一回 12px。 */}
          <h1 className="text-[20px] font-bold tracking-tight text-ink">生态与账本</h1>
          {/* §4.211：这页右侧是 6 项 SegmentedControl（470px），无论多宽都挤不进
              标题行右侧，所以页头天生两行（标题行 48 + 分段行 34 = 94，与「监控与流水」
              同档）。多出来的那 18px 全在副标题：原文 2 行 36px。删掉「（零向量模型）」
              7 个字（=84px）就够了 —— 它是实现细节注脚，章节标题「FTS5 记忆」里已经
              点明，正文卡片里也有全文。砍后 76 字单行 18px，页头 112 → 94。 */}
          <p className="text-[12px] text-muted">
            统一 /mcp 聚合路由 · FTS5 跨 Agent 记忆 · Artifacts 沙盒 · SQLite 计费账本 · AES-256-GCM 备份
          </p>
        </div>
        <SegmentedControl
          ariaLabel="生态与账本分区"
          value={tab}
          onChange={(v) => setTab(v as EcoTab)}
          options={[
            { value: 'library', label: 'Library & MCP' },
            { value: 'memory', label: 'FTS5 记忆' },
            { value: 'artifacts', label: 'Artifacts' },
            { value: 'sessions', label: '会话 & CLI' },
            { value: 'ledger', label: '用量账本' },
            { value: 'backup', label: '加密备份' },
          ]}
        />
      </div>

      {tab === 'library' && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          <div className="apple-card space-y-3 p-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-semibold text-ink">
                <BookOpen size={15} className="text-sky-500" />
                <span>共享 Library 条目 ({libItems.length})</span>
              </div>
              <button
                type="button"
                className="btn-apple-secondary inline-flex items-center gap-1 px-2.5 py-1 text-[11.5px]"
                onClick={async () => {
                  try {
                    const r = await post<{ synced_files: string[] }>('/api/ecosystem/library/sync', {});
                    onToast(`已同步到 ${(r.synced_files || []).length} 个 Agent 配置文件`);
                  } catch (e) {
                    handleErr(e, '同步失败');
                  }
                }}
              >
                <FolderSync size={13} />
                推送到 Claude/Codex/Gemini
              </button>
            </div>
            <div className="grid grid-cols-3 gap-2 text-[12px]">
              <select
                value={libKind}
                onChange={(e) => setLibKind(e.target.value as typeof libKind)}
                aria-label="资产类型"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 text-ink"
              >
                <option value="instruction">Instruction</option>
                <option value="skill">Skill</option>
                <option value="mcp">MCP</option>
              </select>
              <input
                aria-label="资产唯一 ID"
                value={libId}
                onChange={(e) => setLibId(e.target.value)}
                placeholder="唯一 ID（如 rust-rules）"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-ink outline-none"
              />
              <input
                aria-label="资产显示名称"
                value={libName}
                onChange={(e) => setLibName(e.target.value)}
                placeholder="显示名称"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-ink outline-none"
              />
            </div>
            <textarea
              aria-label="资产内容"
              rows={3}
              value={libContent}
              onChange={(e) => setLibContent(e.target.value)}
              placeholder="Markdown 提示词规则 / Skill 文档 / MCP JSON 描述"
              className="w-full rounded-[10px] border border-hairline bg-elevated p-2.5 font-mono text-[12px] text-ink outline-none"
            />
            <button
              type="button"
              className="btn-apple-primary px-3 py-1.5 text-[12px]"
              onClick={async () => {
                if (!libId.trim() || !libName.trim()) return onToast('请填写 ID 和名称', 'warn');
                try {
                  await post('/api/ecosystem/library', {
                    id: libId.trim(),
                    kind: libKind,
                    name: libName.trim(),
                    content: libContent,
                    enabled: true,
                  });
                  setLibId('');
                  setLibName('');
                  setLibContent('');
                  onToast('已写入共享 Library');
                  void loadLibrary();
                } catch (e) {
                  handleErr(e, '保存失败');
                }
              }}
            >
              保存条目
            </button>
            <div className="max-h-[280px] space-y-2 overflow-auto pt-1">
              {libPhase === 'loading' && !libItems.length ? (
                <LoadingState text="正在读取共享 Library…" />
              ) : libPhase === 'error' && !libItems.length ? (
                <ErrorState desc="无法读取共享 Library 条目" onRetry={() => void loadLibrary()} />
              ) : !libItems.length ? (
                <EmptyState title="还没有共享条目" desc="填写 ID、名称与内容后保存，即可推送到本机各 Agent 配置。" />
              ) : (
                libItems.map((it) => (
                <div key={it.id} className="flex items-start justify-between gap-2 rounded-xl border border-hairline/70 p-2.5">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <Pill tone="info">{it.kind}</Pill>
                      <span className="font-semibold text-[12.5px] text-ink">{it.name}</span>
                      <span className="font-mono text-[11px] text-muted">{it.id}</span>
                    </div>
                    <p className="mt-1 line-clamp-2 font-mono text-[11px] text-muted">{it.content}</p>
                  </div>
                  <ArmButton
                    label="删除条目"
                    armedLabel="确认"
                    className="text-rose-500 hover:opacity-80"
                    icon={<Trash2 size={13.5} />}
                    onConfirm={async () => {
                      await del(`/api/ecosystem/library/${encodeURIComponent(it.id)}`);
                      void loadLibrary();
                    }}
                  />
                </div>
                ))
              )}
            </div>
          </div>

          <div className="apple-card space-y-3 p-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-semibold text-ink">
                <Code2 size={15} className="text-emerald-500" />
                <span>聚合 `/mcp` Router 内置工具 ({mcpTools.length})</span>
              </div>
              <Pill tone="ok">POST /mcp JSON-RPC 2.0</Pill>
            </div>
            <div className="space-y-2">
              {libPhase === 'loading' && !mcpTools.length ? (
                <LoadingState text="正在连接 /mcp Router…" />
              ) : libPhase === 'error' && !mcpTools.length ? (
                <ErrorState desc="无法连接 /mcp JSON-RPC 路由器" onRetry={() => void loadLibrary()} />
              ) : !mcpTools.length ? (
                <EmptyState title="没有返回工具" desc="聚合路由器未暴露任何内置工具，检查 MCP 配置是否启用。" />
              ) : (
                mcpTools.map((t) => (
                <div key={t.name} className="rounded-xl border border-hairline/70 px-3 py-2">
                  <div className="font-mono text-[12.5px] font-semibold text-ink">{t.name}</div>
                  <div className="text-[11.5px] text-muted">{t.description}</div>
                </div>
                ))
              )}
            </div>
          </div>
        </div>
      )}

      {tab === 'memory' && (
        <div className="apple-card space-y-3 p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 font-semibold text-ink">
              <Brain size={15} className="text-violet-500" />
              <span>跨 Agent FTS5 共享记忆（0 向量模型 · 秒级检索）</span>
            </div>
            <div className="flex items-center gap-2">
              <input
                aria-label="资产库关键词"
                value={memQ}
                onChange={(e) => setMemQ(e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && void loadMemory(memQ)}
                placeholder="输入关键词 FTS5 搜索…"
                className="h-8 w-52 rounded-[10px] border border-hairline bg-elevated px-2.5 text-[12px] text-ink outline-none"
              />
              <button
                type="button"
                className="btn-apple-secondary inline-flex items-center gap-1 px-2.5 py-1 text-[11.5px]"
                onClick={() => void loadMemory(memQ)}
              >
                <Search size={13} /> 搜索
              </button>
              <button
                type="button"
                className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
                onClick={async () => {
                  const r = await post<{ removed: number }>('/api/ecosystem/memory/tidy', {});
                  onToast(`已清理重复记忆 ${r.removed} 条`);
                  void loadMemory(memQ);
                }}
              >
                去重整理
              </button>
            </div>
          </div>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-4">
            <input
              aria-label="资产作用域"
              value={memScope}
              onChange={(e) => setMemScope(e.target.value)}
              placeholder="作用域 global/project"
              className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-[12px] text-ink outline-none"
            />
            <input
              aria-label="资产标签"
              value={memTags}
              onChange={(e) => setMemTags(e.target.value)}
              placeholder="标签（逗号分隔）"
              className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-[12px] text-ink outline-none"
            />
            <input
              aria-label="资产正文"
              value={memText}
              onChange={(e) => setMemText(e.target.value)}
              placeholder="记住重要上下文 / 约束 / 经验…"
              className="h-8 sm:col-span-2 rounded-[10px] border border-hairline bg-elevated px-2.5 text-[12px] text-ink outline-none"
            />
          </div>
          <button
            type="button"
            className="btn-apple-primary px-3 py-1 text-[12px]"
            onClick={async () => {
              if (!memText.trim()) return;
              await post('/api/ecosystem/memory', { scope: memScope, tags: memTags, content: memText });
              setMemText('');
              onToast('记忆已写入 SQLite FTS5');
              void loadMemory(memQ);
            }}
          >
            写入共享记忆
          </button>
          <div className="max-h-[340px] space-y-2 overflow-auto">
            {memPhase === 'loading' && !memItems.length ? (
              <LoadingState text="正在检索共享记忆…" />
            ) : memPhase === 'error' && !memItems.length ? (
              <ErrorState desc="无法读取 FTS5 共享记忆" onRetry={() => void loadMemory(memQ)} />
            ) : !memItems.length ? (
              <EmptyState
                title={memQ ? '没有匹配的记忆' : '还没有写入记忆'}
                desc={memQ ? '换一个关键词再试，或清空搜索框查看全部。' : '把重要上下文、约束或经验写进来，各 Agent 都能检索到。'}
              />
            ) : (
              memItems.map((m) => (
              <div key={m.id} className="flex items-start justify-between gap-2 rounded-xl border border-hairline/65 p-2.5 text-[12px]">
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2 text-[11px] text-muted">
                    <Pill tone="info">{m.scope}</Pill>
                    <span>{m.agent}</span>
                    {m.tags && <span className="font-mono">#{m.tags}</span>}
                    <span>{fmtClock(m.created_at * 1000)}</span>
                  </div>
                  <div className="mt-1 text-ink">{m.content}</div>
                </div>
                <ArmButton
                  label="删除记忆"
                  armedLabel="确认"
                  className="text-rose-500"
                  icon={<Trash2 size={13.5} />}
                  onConfirm={async () => {
                    await del(`/api/ecosystem/memory/${m.id}`);
                    void loadMemory(memQ);
                  }}
                />
              </div>
              ))
            )}
          </div>
        </div>
      )}

      {tab === 'artifacts' && (
        <div className="apple-card space-y-3 p-4">
          <div className="flex items-center gap-2 font-semibold text-ink">
            <Sparkles size={15} className="text-amber-500" />
            <span>Artifacts 沙盒预览宿主 (`/artifacts/{'{id}'}`)</span>
          </div>
          <div className="grid grid-cols-3 gap-2">
            <input
              aria-label="沙盒预览标题"
              value={artTitle}
              onChange={(e) => setArtTitle(e.target.value)}
              placeholder="标题"
              className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-[12px] text-ink outline-none"
            />
            <select
              value={artKind}
              onChange={(e) => setArtKind(e.target.value)}
              aria-label="沙箱类型"
              className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 text-[12px] text-ink"
            >
              <option value="html">HTML Sandbox</option>
              <option value="svg">SVG / Diagram</option>
              <option value="markdown">Markdown</option>
            </select>
            <button
              type="button"
              className="btn-apple-primary h-8 text-[12px]"
              onClick={async () => {
                const r = await post<{ url: string }>('/api/ecosystem/artifacts', {
                  title: artTitle || 'Preview',
                  kind: artKind,
                  content: artContent,
                });
                onToast(`已生成沙盒预览: ${r.url}`);
                void loadArtifacts();
              }}
            >
              保存并生成预览地址
            </button>
          </div>
          <textarea
            aria-label="沙盒预览内容"
            rows={4}
            value={artContent}
            onChange={(e) => setArtContent(e.target.value)}
            className="w-full rounded-[10px] border border-hairline bg-elevated p-2.5 font-mono text-[12px] text-ink outline-none"
          />
          <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
            {artPhase === 'loading' && !artItems.length ? (
              <div className="md:col-span-2">
                <LoadingState text="正在读取 Artifacts…" />
              </div>
            ) : artPhase === 'error' && !artItems.length ? (
              <div className="md:col-span-2">
                <ErrorState desc="无法读取 Artifacts 列表" onRetry={() => void loadArtifacts()} />
              </div>
            ) : !artItems.length ? (
              <div className="md:col-span-2">
                <EmptyState title="还没有 Artifact" desc="填入标题与内容后保存，即可生成沙盒预览地址。" />
              </div>
            ) : (
              artItems.map((a) => (
              <div key={a.id} className="flex items-center justify-between rounded-xl border border-hairline/70 px-3 py-2 text-[12px]">
                <div>
                  <div className="font-semibold text-ink">{a.title}</div>
                  <div className="font-mono text-[11px] text-muted">/artifacts/{a.id}</div>
                </div>
                <a
                  href={`/artifacts/${a.id}`}
                  target="_blank"
                  rel="noreferrer"
                  className="btn-apple-secondary px-2.5 py-1 text-[11px]"
                >
                  打开沙盒
                </a>
              </div>
              ))
            )}
          </div>
        </div>
      )}

      {tab === 'sessions' && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          <div className="apple-card space-y-3 p-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-semibold text-ink">
                <Terminal size={15} className="text-sky-500" />
                <span>CLI Bridge / TuiDrive 按需调度</span>
              </div>
              <AppleSwitch
                label="启用 CLI Bridge"
                checked={cliEnabled}
                onChange={async (v) => {
                  await post('/api/cli/status', { enabled: v });
                  setCliEnabled(v);
                  onToast(v ? 'CLI Bridge 已启用' : 'CLI Bridge 已关闭（零内存）');
                }}
              />
            </div>
            <div className="flex gap-2">
              <select
                value={cliTool}
                onChange={(e) => setCliTool(e.target.value as typeof cliTool)}
                aria-label="CLI 工具"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 text-[12px] text-ink"
              >
                <option value="claude">claude -p</option>
                <option value="codex">codex exec</option>
              </select>
              <input
                aria-label="CLI 指令"
                value={cliPrompt}
                onChange={(e) => setCliPrompt(e.target.value)}
                placeholder="输入指令交由本机 CLI 执行…"
                className="h-8 flex-1 rounded-[10px] border border-hairline bg-elevated px-2.5 text-[12px] text-ink outline-none"
              />
              <button
                type="button"
                disabled={cliBusy || !cliEnabled}
                className="btn-apple-primary px-3 py-1 text-[12px]"
                onClick={async () => {
                  setCliBusy(true);
                  try {
                    const r = await post<any>('/api/cli/run', { tool: cliTool, prompt: cliPrompt });
                    setCliOut(r.stdout || r.stderr || JSON.stringify(r));
                  } catch (e) {
                    handleErr(e, 'CLI 运行失败');
                  } finally {
                    setCliBusy(false);
                  }
                }}
              >
                {cliBusy ? '运行中…' : '执行'}
              </button>
            </div>
            {cliOut && (
              <pre className="max-h-[240px] overflow-auto rounded-xl border border-hairline bg-elevated p-2.5 font-mono text-[11.5px] text-ink">
                {cliOut}
              </pre>
            )}
          </div>

          <div className="apple-card space-y-2 p-4">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-ink">统一本机会话查看器 ({sessions.length})</span>
              <button
                type="button"
                title="刷新本机会话列表"
                aria-label="刷新本机会话列表"
                className="btn-apple-secondary h-6 w-6 p-0"
                onClick={() => void loadSessions()}
              >
                <RefreshCw size={12} />
              </button>
            </div>
            <div className="max-h-[300px] space-y-1.5 overflow-auto text-[12px]">
              {sessPhase === 'loading' && !sessions.length ? (
                <LoadingState text="正在扫描本机会话…" />
              ) : sessPhase === 'error' && !sessions.length ? (
                <ErrorState desc="无法扫描本机 Agent 会话目录" onRetry={() => void loadSessions()} />
              ) : !sessions.length ? (
                <EmptyState title="没有找到会话" desc="本机尚未安装 Claude / Codex / Gemini 等 Agent，或它们还没产生会话文件。" />
              ) : (
                sessions.map((s) => (
                <div key={s.path} className="flex items-center justify-between rounded-lg border border-hairline/60 px-2.5 py-1.5">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <Pill tone="info">{s.agent}</Pill>
                      <span className="truncate font-mono text-ink">{s.name}</span>
                    </div>
                    <div className="truncate text-[10.5px] text-muted">{s.path}</div>
                  </div>
                  <span className="ml-2 font-mono text-[11px] text-muted">{Math.round((s.size_bytes || 0) / 1024)} KB</span>
                </div>
                ))
              )}
            </div>
          </div>

          <div className="apple-card space-y-2.5 p-4 lg:col-span-2">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-ink">CI/CD OIDC JWT 换取短效 `ck_` 子密钥（120 分钟 TTL）</span>
              <Pill tone="neutral">POST /api/ops/oidc/exchange</Pill>
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-4">
              <input
                aria-label="子密钥名称"
                value={oidcName}
                onChange={(e) => setOidcName(e.target.value)}
                placeholder="子密钥名称 (ci-runner)"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-[12px] text-ink outline-none"
              />
              <input
                aria-label="OIDC ID Token"
                value={oidcTok}
                onChange={(e) => setOidcTok(e.target.value)}
                placeholder="粘贴 GitHub Actions / GitLab OIDC ID Token (JWT)"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-[12px] text-ink outline-none sm:col-span-2"
              />
              <button
                type="button"
                className="btn-apple-primary px-3 py-1 text-[12px]"
                onClick={async () => {
                  try {
                    const r = await post<{ key: string; id: string }>('/api/ops/oidc/exchange', {
                      id_token: oidcTok,
                      name: oidcName,
                    });
                    setOidcKeyOut(r.key);
                    onToast(`已签发临时子密钥 ${r.id}`);
                  } catch (e) {
                    handleErr(e, 'OIDC 换取失败');
                  }
                }}
              >
                换取 ck_ 子密钥
              </button>
            </div>
            {oidcKeyOut && (
              <input
                aria-label="OIDC 换取的子密钥"
                readOnly
                value={oidcKeyOut}
                className="h-8 w-full rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-[11.5px] text-emerald-500"
              />
            )}
          </div>
        </div>
      )}

      {tab === 'ledger' && (
        <div className="space-y-4">
          <div className="apple-card flex flex-wrap items-center justify-between gap-3 p-4">
            <div className="flex items-center gap-2">
              <Coins size={16} className="text-amber-500" />
              <div>
                <div className="font-semibold text-ink">SQLite 异步用量与成本账本（M1）</div>
                <div className="text-[11.5px] text-muted">关闭时不建库不常驻写协程；开启后按内嵌 models.dev 快照（可一键更新）估算 USD/CNY</div>
              </div>
            </div>
            <div className="flex items-center gap-3">
              <button
                type="button"
                className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
                title="从 models.dev 拉取最新 api.json 并落盘为配置目录下的 models_dev_api.json.gz"
                onClick={async () => {
                  try {
                    const r: any = await post('/api/usage/ledger', { update_catalog: true });
                    const u = r?.catalog_update;
                    if (u && u.ok === false) throw new Error(u.error || '更新失败');
                    onToast(`定价目录已更新（${fmtInt(u?.entries || 0)} 条）`);
                    void loadLedger();
                  } catch (e) {
                    handleErr(e, '更新定价目录失败');
                  }
                }}
              >
                更新定价目录
              </button>
              <button
                type="button"
                className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
                title="按 cfg_dir 下的 models_dev_api.json[.gz] 与自定义价格重建定价表"
                onClick={async () => {
                  try {
                    await post('/api/usage/ledger', { reload_catalog: true });
                    onToast('定价目录已重载');
                    void loadLedger();
                  } catch (e) {
                    handleErr(e, '重载定价失败');
                  }
                }}
              >
                重载定价目录
              </button>
              <input
                aria-label="USD 兑 CNY 汇率"
                value={fxInput}
                onChange={(e) => setFxInput(e.target.value)}
                onBlur={async () => {
                  try {
                    await post('/api/usage/ledger', { usd_cny_rate: parseFloat(fxInput) || 7.25 });
                  } catch {
                    /* 汇率保存失败不阻塞界面 */
                  }
                }}
                className="h-8 w-20 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-[12px] text-ink"
                title="USD/CNY 汇率（失焦即保存）"
              />
              <AppleSwitch
                label="启用用量账本"
                checked={!!ledger?.enabled}
                onChange={async (v) => {
                  await post('/api/usage/ledger', { enabled: v, usd_cny_rate: parseFloat(fxInput) || 7.25 });
                  onToast(v ? '用量账本已开启' : '用量账本已关闭并释放内存');
                  void loadLedger();
                }}
              />
            </div>
          </div>
          {ledgerPhase === 'loading' && !ledger ? (
            <div className="apple-card p-4">
              <LoadingState text="正在读取用量账本…" />
            </div>
          ) : ledgerPhase === 'error' && !ledger ? (
            <div className="apple-card p-4">
              <ErrorState desc="无法读取 SQLite 用量账本（开启账本并产生请求后才有数据）" onRetry={() => void loadLedger()} />
            </div>
          ) : null}
          {ledger && (
            <div className="flex flex-wrap items-center gap-x-4 gap-y-1 px-1 text-[11.5px] text-muted">
              <span>定价条目数：{fmtInt(ledger?.pricing_total ?? (ledger?.pricing || []).length)}</span>
              {ledger?.enabled && (
                <span>
                  累计估算费用：${((ledger?.overview?.cost_usd) || 0).toFixed(4)}
                  <span className="ml-1 text-[10.5px]">（月预算达阈值时自动推送到已启用通道）</span>
                </span>
              )}
            </div>
          )}
          {ledger?.overview && (
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
              <StatCard label="记账请求数" value={<Num value={ledger.overview.requests || 0} fmt={fmtInt} />} />
              <StatCard label="总输入 Token" value={<Num value={ledger.overview.prompt_tokens || 0} fmt={fmtInt} />} />
              <StatCard label="总输出 Token" value={<Num value={ledger.overview.completion_tokens || 0} fmt={fmtInt} />} />
              <StatCard
                label="估算费用"
                value={<Num value={ledger.overview.cost_usd || 0} fmt={(v) => `$${v.toFixed(4)}`} />}
                hint={`≈ ¥${(ledger.overview.cost_cny || 0).toFixed(2)}`}
              />
            </div>
          )}
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
            <div className="apple-card p-4">
              <h2 className="mb-2 text-[13px] font-semibold text-ink">按模型成本分布</h2>
              <div className="max-h-[240px] space-y-1.5 overflow-auto text-[12px]">
                {(ledger?.by_model || []).map((m: any) => (
                  <div key={m.model} className="flex items-center justify-between border-b border-hairline/40 py-1">
                    <span className="font-mono text-ink">{m.model}</span>
                    <span className="font-mono text-muted">
                      {m.requests} 次 · ${(m.cost_usd || 0).toFixed(4)} (¥{(m.cost_cny || 0).toFixed(2)})
                    </span>
                  </div>
                ))}
              </div>
            </div>
            <div className="apple-card p-4">
              <h2 className="mb-2 text-[13px] font-semibold text-ink">按订阅池/上游统计</h2>
              <div className="max-h-[240px] space-y-1.5 overflow-auto text-[12px]">
                {(ledger?.by_provider || []).map((p: any) => (
                  <div key={p.provider} className="flex items-center justify-between border-b border-hairline/40 py-1">
                    <span className="font-semibold text-ink">{p.provider}</span>
                    <span className="font-mono text-muted">
                      {p.requests} 次 · 均耗 {p.avg_ms} ms · ${(p.cost_usd || 0).toFixed(4)}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          </div>
          <div className="apple-card p-4">
            <h2 className="mb-2 text-[13px] font-semibold text-ink">最近 50 条明细（含请求上下文）</h2>
            {(ledger?.recent || []).length === 0 ? (
              <div className="py-2 text-[12px] text-muted">暂无记录（开启账本后有请求才会写入）</div>
            ) : (
              <div className="max-h-[320px] overflow-auto">
<table aria-label="最近 50 条账本明细" className="w-full border-collapse text-[11.5px]">
                  <thead>
                  {/* §4.118：sticky 原来写在 <tr> 上（`sticky top-0 … bg-surface`），
                      但 `position: sticky` 对 `<tr>` 在表格里不走通 —— Chrome 按行盒
                      计算，Safari/Firefox 直接忽略，跨端不一致。移到每个 <th> 上（与
                      其余表同款写法）；z 轴由 index.css 里 `table.border-collapse
                      thead th` 统一抬到 10，这里不再逐个写。 */}
                  <tr className="border-b border-hairline/75 text-left text-[10.5px] text-muted">
                    <th className="sticky top-0 z-10 bg-surface px-2 py-1.5">时间</th>
                    <th className="sticky top-0 z-10 bg-surface px-2 py-1.5">模型 / 实际</th>
                    <th className="sticky top-0 z-10 bg-surface px-2 py-1.5">站点 / 账号</th>
                    <th className="sticky top-0 z-10 bg-surface px-2 py-1.5">Token（入/出/缓存）</th>
                    <th className="sticky top-0 z-10 bg-surface px-2 py-1.5">耗时</th>
                    <th className="sticky top-0 z-10 bg-surface px-2 py-1.5 text-right">费用</th>
                    </tr>
                  </thead>
                  <tbody>
                    {(ledger?.recent ?? []).map((r, i: number) => (
                      <tr key={i} className="border-b border-hairline/40 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55">
                        <td className="whitespace-nowrap px-2 py-1.5 font-mono text-muted">{fmtClock(r.ts)}</td>
                        <td className="px-2 py-1.5">
                          <div className="font-mono text-ink">{r.model || '—'}</div>
                          {r.extra?.real_model && r.extra.real_model !== r.model && (
                            <div className="font-mono text-[10.5px] text-muted">→ {r.extra.real_model}</div>
                          )}
                        </td>
                        <td className="px-2 py-1.5 text-muted">
                          <div>{r.provider || '—'}</div>
                          {(r.extra?.attempt ?? 0) > 1 && (
                            <div className="text-[10.5px] text-amber-500">第 {r.extra?.attempt} 次</div>
                          )}
                        </td>
                        <td className="whitespace-nowrap px-2 py-1.5 font-mono text-muted">
                          {fmtInt(r.prompt_tokens)} / {fmtInt(r.completion_tokens)} / {fmtInt(r.cached_tokens || 0)}
                        </td>
                        <td className="whitespace-nowrap px-2 py-1.5 font-mono text-muted">
                          {fmtMs(r.ttft_ms)} · {fmtMs(r.total_ms)}
                        </td>
                        <td className="whitespace-nowrap px-2 py-1.5 text-right font-mono">
                          <div className={r.ok ? 'text-emerald-600 dark:text-emerald-400' : 'text-rose-500'}>
                            ${(r.cost_usd || 0).toFixed(6)}
                          </div>
                          {r.extra?.hedge && <div className="text-[10px] text-sky-500">对冲胜出</div>}
                          {r.extra?.status && !r.ok && (
                            <div className="text-[10px] text-muted">HTTP {r.extra.status}</div>
                          )}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        </div>
      )}

      {tab === 'backup' && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          <div className="apple-card space-y-3 p-4">
            <div className="flex items-center gap-2 font-semibold text-ink">
              <Archive size={15} className="text-sky-500" />
              <span>AES-256-GCM 本地口令备份与恢复（M3）</span>
            </div>
            <input
              aria-label="备份加密口令"
              type="password"
              value={bakPass}
              onChange={(e) => setBakPass(e.target.value)}
              placeholder="加密/解密口令（至少 4 位）"
              className="h-8 w-full rounded-[10px] border border-hairline bg-elevated px-2.5 text-[12px] text-ink outline-none"
            />
            <div className="flex gap-2">
              <button
                type="button"
                className="btn-apple-primary px-3 py-1 text-[12px]"
                onClick={async () => {
                  try {
                    const r = await post<{ bundle: string }>('/api/backup/export', { passphrase: bakPass });
                    setBakBundle(r.bundle);
                    onToast('已生成加密备份信封');
                  } catch (e) {
                    handleErr(e, '导出失败');
                  }
                }}
              >
                生成加密备份
              </button>
              <button
                type="button"
                className="btn-apple-secondary px-3 py-1 text-[12px]"
                onClick={async () => {
                  try {
                    const r = await post<{ restored: string[] }>('/api/backup/import', {
                      passphrase: bakPass,
                      bundle: bakBundle,
                    });
                    onToast(`已解密恢复 ${(r.restored || []).length} 个配置文件`);
                  } catch (e) {
                    handleErr(e, '恢复失败');
                  }
                }}
              >
                解密并恢复配置
              </button>
            </div>
            <textarea
              aria-label="备份信封或待恢复内容"
              rows={6}
              value={bakBundle}
              onChange={(e) => setBakBundle(e.target.value)}
              placeholder="此处显示导出的 RGWBAK1 加密 JSON 信封，或粘贴待恢复内容…"
              className="w-full rounded-[10px] border border-hairline bg-elevated p-2 font-mono text-[11px] text-ink outline-none"
            />
          </div>

          <div className="apple-card space-y-3 p-4">
            <div className="font-semibold text-ink">云端同步（WebDAV / S3 / GitHub Gist）</div>
            <div className="grid grid-cols-2 gap-2 text-[12px]">
              <select
                value={syncKind}
                onChange={(e) => setSyncKind(e.target.value as typeof syncKind)}
                aria-label="同步方式"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 text-ink"
              >
                <option value="webdav">WebDAV (坚果云/Nextcloud)</option>
                <option value="s3">S3 Compatible (SigV4)</option>
                <option value="github_gist">GitHub Gist</option>
              </select>
              <input
                aria-label="备份目标 URL"
                value={syncUrl}
                onChange={(e) => setSyncUrl(e.target.value)}
                placeholder="目标 URL / Gist API URL"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-ink outline-none"
              />
              <input
                aria-label="备份用户名"
                value={syncUser}
                onChange={(e) => setSyncUser(e.target.value)}
                placeholder="用户名 / S3 AK"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-ink outline-none"
              />
              <input
                aria-label="备份密码或 Token"
                type="password"
                value={syncSecret}
                onChange={(e) => setSyncSecret(e.target.value)}
                placeholder="密码 / GitHub Token"
                className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-ink outline-none"
              />
              {syncKind === 's3' && (
                <>
                  <input
                    aria-label="S3 区域"
                    value={syncRegion}
                    onChange={(e) => setSyncRegion(e.target.value)}
                    placeholder="S3 Region"
                    className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-ink outline-none"
                  />
                  <input
                    aria-label="S3 Secret Key"
                    type="password"
                    value={syncS3Sk}
                    onChange={(e) => setSyncS3Sk(e.target.value)}
                    placeholder="S3 Secret Key"
                    className="h-8 rounded-[10px] border border-hairline bg-elevated px-2.5 text-ink outline-none"
                  />
                </>
              )}
            </div>
            <div className="flex gap-2">
              <button
                type="button"
                className="btn-apple-primary px-3 py-1.5 text-[12px]"
                onClick={async () => {
                  try {
                    await post('/api/backup/sync', {
                      kind: syncKind,
                      direction: 'push',
                      url: syncUrl,
                      username: syncUser,
                      password_or_token: syncSecret,
                      s3_region: syncRegion,
                      s3_secret_key: syncS3Sk,
                      passphrase: bakPass,
                    });
                    onToast('加密配置包已推送至云端');
                  } catch (e) {
                    handleErr(e, '云推送失败');
                  }
                }}
              >
                加密上传至云端
              </button>
              <button
                type="button"
                className="btn-apple-secondary px-3 py-1.5 text-[12px]"
                onClick={async () => {
                  try {
                    const r = await post<{ restored: string[] }>('/api/backup/sync', {
                      kind: syncKind,
                      direction: 'pull',
                      url: syncUrl,
                      username: syncUser,
                      password_or_token: syncSecret,
                      s3_region: syncRegion,
                      s3_secret_key: syncS3Sk,
                      passphrase: bakPass,
                    });
                    onToast(`已从云端拉取并恢复 ${(r.restored || []).length} 个文件`);
                  } catch (e) {
                    handleErr(e, '云拉取失败');
                  }
                }}
              >
                从云端解密恢复
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
