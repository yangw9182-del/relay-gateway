import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Blocks,
  Download,
  ExternalLink,
  Plug,
  Power,
  RefreshCw,
  Search,
  Settings2,
  Trash2,
  Wrench,
  X,
} from 'lucide-react';
import { api, getEntryKey, post } from '../lib/api';
import { fmtClock } from '../lib/format';
import { AppleSwitch, EmptyState, ErrorState, LoadingState, Pill, SegmentedControl } from '../components/Controls';

type MarketPlugin = {
  package: string;
  name: string;
  kind: string;
  summary_zh?: string;
  summary_en?: string;
  icon?: string | null;
  providers?: string[];
  dir?: string;
  community?: boolean;
  installable?: boolean;
};

type InstalledPlugin = {
  package: string;
  name: string;
  kind: string;
  dir: string;
  version: string;
  description: string;
  enabled: boolean;
  entry: string;
  options: Record<string, unknown>;
  default_options: Record<string, unknown>;
  files: string[];
  installed_at: number;
  source: string;
  meta?: unknown;
};

type MarketStatus = {
  enabled: boolean;
  worker_alive: boolean;
  installed_count: number;
  enabled_count: number;
  runtime: string | null;
  last_error: string | null;
  root: string;
};

type MarketResp = {
  plugins: MarketPlugin[];
  installed: InstalledPlugin[];
  status: MarketStatus;
  source: 'bundled' | 'cache' | 'live' | 'cache-fallback' | 'bundled-fallback';
  fetched_at: number;
  error: string | null;
};

const KIND_LABEL: Record<string, string> = {
  '': '其他',
  middleware: '中间件',
  tools: '工具',
  agent: 'Agent',
  page: '页面',
  provider: '接入认证',
};

const KIND_TONE: Record<string, 'ok' | 'info' | 'warn' | 'purple' | 'neutral'> = {
  middleware: 'ok',
  tools: 'info',
  agent: 'purple',
  page: 'warn',
  provider: 'info',
};

const KINDS = [
  { value: '', label: '全部' },
  { value: 'middleware', label: '中间件' },
  { value: 'tools', label: '工具' },
  { value: 'page', label: '页面' },
  { value: 'agent', label: 'Agent' },
  { value: 'provider', label: '接入认证' },
];

function kindHint(kind: string): string {
  switch (kind) {
    case 'tools':
      return '已作为 MCP 工具注册到 /api/mcp（名称为 插件短名_工具名），启用后即可调用。';
    case 'page':
      return '页面插件资源由网关本地托管，可点「打开页面」直接查看。';
    case 'agent':
      return 'Agent 插件提供 OpenCode 代理定义（入口与配置已保存），供 OpenCode 兼容客户端读取。';
    case 'provider':
      return '接入认证插件（OpenCode 兼容 provider），导出在入口文件中，供 OpenCode / MCP 客户端接入。';
    case 'middleware':
      return '启用后在请求转发时依次执行 onRequest / onResponse / onEvent。';
    default:
      return '';
  }
}

type PageMeta = { page?: { title?: unknown; titles?: Record<string, unknown>; icon?: unknown; file?: unknown } };

function pageTitle(it: InstalledPlugin): string {
  const pm = (it.meta ?? {}) as PageMeta;
  const titles = pm.page?.titles;
  const lang = (typeof navigator !== 'undefined' && navigator.language) || 'zh';
  const zh = lang.toLowerCase().startsWith('zh');
  const t = zh
    ? (titles?.zh ?? titles?.['zh-TW'] ?? titles?.en)
    : (titles?.en ?? titles?.zh);
  return String(t || pm.page?.title || it.name || it.package);
}

function kindLabel(kind: string): string {
  return KIND_LABEL[kind] ?? (kind || '其他');
}

function summarize(p: MarketPlugin): string {
  return (p.summary_zh || '').trim() || (p.summary_en || '').trim() || '（暂无简介）';
}

export function PluginsPage({
  onToast,
  onAskKey,
}: {
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey?: () => void;
}) {
  const [phase, setPhase] = useState<'loading' | 'ok' | 'error'>('loading');
  const [errMsg, setErrMsg] = useState('');
  const [data, setData] = useState<MarketResp | null>(null);
  const [q, setQ] = useState('');
  const [kind, setKind] = useState('');
  const [onlyInstalled, setOnlyInstalled] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [editPkg, setEditPkg] = useState<string | null>(null);
  const [editText, setEditText] = useState('');
  const [openPage, setOpenPage] = useState<{ pkg: string; title: string } | null>(null);

  useEffect(() => {
    if (!openPage) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpenPage(null);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [openPage]);

  const requireKey = useCallback((): boolean => {
    if (!getEntryKey()) {
      onToast('插件市场操作需要先设置入口密钥', 'warn');
      onAskKey?.();
      return false;
    }
    return true;
  }, [onToast, onAskKey]);

  const load = useCallback(
    async (refresh = false) => {
      if (refresh) {
        setRefreshing(true);
      } else {
        setPhase((p) => (p === 'ok' ? p : 'loading'));
      }
      try {
        const r = await api<MarketResp>(`/api/plugins/market${refresh ? '?refresh=1' : ''}`);
        setData(r);
        setPhase('ok');
        setErrMsg('');
        if (refresh) {
          if (r.error) {
            onToast(`刷新失败：${r.error}`, 'bad');
          } else {
            onToast(`插件市场已同步：${r.plugins.length} 个插件`, 'ok');
          }
        }
      } catch (e: any) {
        const msg = e?.message || '插件市场加载失败';
        setErrMsg(msg);
        setPhase('error');
        if (refresh) onToast(msg, 'bad');
      } finally {
        setRefreshing(false);
      }
    },
    [onToast]
  );

  useEffect(() => {
    void load(false);
  }, [load]);

  const installedMap = useMemo(() => {
    const m = new Map<string, InstalledPlugin>();
    for (const it of data?.installed || []) m.set(it.package, it);
    return m;
  }, [data]);

  const filtered = useMemo(() => {
    const list = data?.plugins || [];
    const k = q.trim().toLowerCase();
    return list.filter((p) => {
      if (kind && p.kind !== kind) return false;
      if (onlyInstalled && !installedMap.has(p.package)) return false;
      if (!k) return true;
      return (
        p.name.toLowerCase().includes(k) ||
        p.package.toLowerCase().includes(k) ||
        (p.summary_zh || '').toLowerCase().includes(k) ||
        (p.summary_en || '').toLowerCase().includes(k)
      );
    });
  }, [data, q, kind, onlyInstalled, installedMap]);

  const applyResult = (r: { status?: MarketStatus; installed?: InstalledPlugin[] }) => {
    setData((prev) =>
      prev
        ? {
            ...prev,
            status: r.status ?? prev.status,
            installed: r.installed ?? prev.installed,
          }
        : prev
    );
  };

  const doInstall = async (p: MarketPlugin) => {
    if (!requireKey()) return;
    setBusy(`install:${p.package}`);
    try {
      const r = await post<{ ok: boolean; status: MarketStatus; installed: InstalledPlugin[] }>(
        '/api/plugins/market/install',
        { package: p.package }
      );
      applyResult(r);
      const kindWord = p.kind === 'provider' ? '接入认证' : kindLabel(p.kind);
      onToast(`已安装 ${p.name}（${kindWord}），已默认启用`, 'ok');
    } catch (e: any) {
      onToast(e?.message || `安装 ${p.name} 失败`, 'bad');
    } finally {
      setBusy(null);
    }
  };

  const doToggle = async (it: InstalledPlugin, enabled: boolean) => {
    if (!requireKey()) return;
    setBusy(`toggle:${it.package}`);
    try {
      const r = await post<{ ok: boolean; status: MarketStatus; installed: InstalledPlugin[] }>(
        '/api/plugins/market/toggle',
        { package: it.package, enabled }
      );
      applyResult(r);
      onToast(enabled ? `已启用 ${it.name}` : `已停用 ${it.name}`, 'ok');
    } catch (e: any) {
      onToast(e?.message || '切换插件状态失败', 'bad');
    } finally {
      setBusy(null);
    }
  };

  const doUninstall = async (it: InstalledPlugin) => {
    if (!requireKey()) return;
    setBusy(`uninstall:${it.package}`);
    try {
      const r = await post<{ ok: boolean; status: MarketStatus; installed: InstalledPlugin[] }>(
        '/api/plugins/market/uninstall',
        { package: it.package }
      );
      applyResult(r);
      if (editPkg === it.package) setEditPkg(null);
      onToast(`已卸载 ${it.name}`, 'ok');
    } catch (e: any) {
      onToast(e?.message || '卸载失败', 'bad');
    } finally {
      setBusy(null);
    }
  };

  const openOptions = (it: InstalledPlugin) => {
    if (editPkg === it.package) {
      setEditPkg(null);
      return;
    }
    setEditPkg(it.package);
    setEditText(JSON.stringify(it.options ?? {}, null, 2));
  };

  const saveOptions = async (it: InstalledPlugin) => {
    if (!requireKey()) return;
    let parsed: unknown;
    try {
      parsed = JSON.parse(editText || '{}');
    } catch (e: any) {
      onToast(`选项不是合法 JSON：${e?.message || '解析失败'}`, 'bad');
      return;
    }
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      onToast('插件选项必须是 JSON 对象（{...}）', 'bad');
      return;
    }
    setBusy(`options:${it.package}`);
    try {
      const r = await post<{ ok: boolean; status: MarketStatus; installed: InstalledPlugin[] }>(
        '/api/plugins/market/options',
        { package: it.package, options: parsed }
      );
      applyResult(r);
      setEditPkg(null);
      onToast(`已保存 ${it.name} 的选项`, 'ok');
    } catch (e: any) {
      onToast(e?.message || '保存选项失败', 'bad');
    } finally {
      setBusy(null);
    }
  };

  const st = data?.status;
  const installedList = data?.installed || [];
  const sourceText =
    data?.source === 'live'
      ? '在线同步'
      : data?.source === 'cache-fallback' || data?.source === 'bundled-fallback'
        ? `内置离线快照${data?.error ? '（联网刷新失败）' : ''}`
        : data?.source === 'bundled'
          ? '内置快照 · 可点「刷新市场」在线同步'
          : data?.fetched_at
            ? `本地缓存（${fmtClock(data.fetched_at * 1000)}）`
            : '本地缓存';

  return (
    <div className="rg-page-fit">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight text-ink">插件市场</h1>
          <p className="text-[12px] text-muted">
            喜鹊 magpie 社区插件（{data?.plugins.length ?? 0} 个） · {sourceText}
            {st ? ` · 已装 ${st.installed_count} / 启用 ${st.enabled_count}` : ''}
          </p>
        </div>
        <div className="flex-1" />
        <label className="flex h-[30px] w-48 items-center gap-1.5 rounded-[10px] border border-hairline bg-surface px-2.5 text-muted focus-within:border-sky-500">
          <Search size={13} />
          <input
            aria-label="搜索插件"
            type="search"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="搜索插件名或简介"
            className="min-w-0 flex-1 bg-transparent text-[12px] text-ink outline-none"
          />
        </label>
        <button
          type="button"
          disabled={refreshing}
          onClick={() => void load(true)}
          className="btn-apple-ghost h-[30px] gap-1.5 px-2.5 text-[12px] text-sky-500"
        >
          <RefreshCw size={13} className={refreshing ? 'animate-spin' : ''} />
          {refreshing ? '同步中' : '刷新市场'}
        </button>
      </div>

      <div className="flex flex-wrap items-center gap-3">
        <SegmentedControl value={kind} onChange={setKind} options={KINDS} ariaLabel="插件类型筛选" />
        <button
          type="button"
          onClick={() => setOnlyInstalled((v) => !v)}
          className={`btn-apple-ghost h-[26px] px-2 text-[11.5px] ${
            onlyInstalled ? 'text-sky-500' : 'text-muted'
          }`}
        >
          仅看已安装
        </button>
        <div className="flex-1" />
        {st && (
          <span className="inline-flex items-center gap-1.5 text-[11.5px] text-muted">
            <Power size={12} className={st.enabled ? 'text-emerald-500' : 'text-muted'} />
            运行时：{st.runtime || '未检测到 node / bun'}
            {st.worker_alive ? ' · 工作进程运行中' : ' · 按需启动'}
          </span>
        )}
      </div>

      {data?.error && (
        <div className="rounded-[10px] border border-amber-500/30 bg-amber-500/[0.08] px-3 py-2 text-[12px] text-amber-700 dark:text-amber-300">
          {data.error}
        </div>
      )}
      {st?.last_error && (
        <div className="rounded-[10px] border border-rose-500/30 bg-rose-500/[0.07] px-3 py-2 font-mono text-[11.5px] text-rose-700 dark:text-rose-300">
          最近一次插件运行错误：{st.last_error}
        </div>
      )}

      <div className="apple-card rg-fill overflow-hidden">
        <div className="rg-fill-body">
          {phase === 'loading' && !data ? (
            <LoadingState text="正在加载喜鹊插件市场…" />
          ) : phase === 'error' && !data ? (
            <ErrorState desc={errMsg || '插件市场索引加载失败，稍后重试。'} onRetry={() => void load(false)} />
          ) : (
            <div className="space-y-4 overflow-y-auto p-3">
              {installedList.length > 0 && (
                <section aria-label="已安装插件" className="space-y-2">
                  <div className="flex items-center gap-2 text-[12px] font-semibold text-ink">
                    <Plug size={14} className="text-emerald-500" />
                    <span>已安装（{installedList.length}）</span>
                  </div>
                  <div className="space-y-2">
                    {installedList.map((it) => {
                      const meta = data?.plugins.find((p) => p.package === it.package);
                      const isBusy = busy?.endsWith(`:${it.package}`) && busy !== null;
                      const editing = editPkg === it.package;
                      return (
                        <div
                          key={it.package}
                          className="rounded-[12px] border border-hairline bg-surface px-3 py-2.5"
                        >
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="text-[13px] font-semibold text-ink">
                              {meta?.name || it.name || it.package}
                            </span>
                            <Pill tone={KIND_TONE[it.kind] || 'neutral'}>{kindLabel(it.kind)}</Pill>
                            {it.version && (
                              <span className="font-mono text-[11px] text-muted">v{it.version}</span>
                            )}
                            <Pill tone={it.enabled ? 'ok' : 'neutral'}>
                              {it.enabled ? '已启用' : '已停用'}
                            </Pill>
                            <div className="flex-1" />
                            <AppleSwitch
                              label={`启用插件 ${meta?.name || it.name || it.package}`}
                              checked={it.enabled}
                              disabled={isBusy}
                              onChange={(next) => void doToggle(it, next)}
                            />
                            {it.kind === 'page' && (
                              <button
                                type="button"
                                disabled={isBusy}
                                onClick={() =>
                                  setOpenPage({
                                    pkg: it.package,
                                    title: pageTitle(it),
                                  })
                                }
                                className="btn-apple-primary inline-flex items-center gap-1 px-2 py-1 text-[11.5px]"
                              >
                                <ExternalLink size={12} />
                                打开页面
                              </button>
                            )}
                            <button
                              type="button"
                              disabled={isBusy}
                              onClick={() => openOptions(it)}
                              className={`btn-apple-ghost px-2 py-1 text-[11.5px] ${
                                editing ? 'text-sky-500' : 'text-muted hover:text-sky-500'
                              }`}
                            >
                              <Settings2 size={12} />
                              选项
                            </button>
                            <button
                              type="button"
                              disabled={isBusy}
                              onClick={() => void doUninstall(it)}
                              className="btn-apple-ghost px-2 py-1 text-[11.5px] text-rose-500"
                            >
                              <Trash2 size={12} />
                              {isBusy ? '处理中' : '卸载'}
                            </button>
                          </div>
                          {(meta ? summarize(meta) : it.description) && (
                            <div className="mt-1 text-[12px] text-muted">
                              {meta ? summarize(meta) : it.description}
                            </div>
                          )}
                          <div className="mt-1 font-mono text-[10.5px] text-muted">
                            {it.package} · 入口 {it.entry} · {it.files.length} 个文件
                          </div>
                          {kindHint(it.kind) && (
                            <div className="mt-1 flex items-start gap-1 text-[11.5px] leading-relaxed text-muted">
                              <Wrench size={11} className="mt-[3px] shrink-0" />
                              <span>
                                {kindHint(it.kind)}
                                {it.kind === 'tools' && ' 工具前缀：'}
                                {it.kind === 'tools' && (
                                  <span className="font-mono">
                                    {String(it.package.split('/').pop() || '').replace(/^tools-/, '')}_
                                  </span>
                                )}
                              </span>
                            </div>
                          )}
                          {editing && (
                            <div className="mt-2 space-y-1.5">
                              <textarea
                                aria-label={`编辑 ${it.name || it.package} 的 JSON 选项`}
                                value={editText}
                                onChange={(e) => setEditText(e.target.value)}
                                spellCheck={false}
                                rows={Math.min(14, Math.max(4, editText.split('\n').length + 1))}
                                className="w-full rounded-[10px] border border-hairline bg-elevated/60 px-2.5 py-2 font-mono text-[11.5px] text-ink outline-none focus:border-sky-500"
                              />
                              <div className="flex items-center gap-2">
                                <button
                                  type="button"
                                  disabled={isBusy}
                                  onClick={() => void saveOptions(it)}
                                  className="btn-apple-primary px-2.5 py-1 text-[11.5px]"
                                >
                                  保存选项
                                </button>
                                <button
                                  type="button"
                                  onClick={() => setEditPkg(null)}
                                  className="btn-apple-ghost px-2.5 py-1 text-[11.5px] text-muted"
                                >
                                  取消
                                </button>
                                <span className="text-[11px] text-muted">
                                  对应 magpie 中间件的 ctx.options，例如 model-map 的 {'{"mapping": {...}}'}
                                </span>
                              </div>
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </section>
              )}

              <section aria-label="市场插件列表" className="space-y-2">
                <div className="flex items-center gap-2 text-[12px] font-semibold text-ink">
                  <Blocks size={14} className="text-sky-500" />
                  <span>喜鹊社区插件（{filtered.length}）</span>
                </div>
                {!filtered.length ? (
                  <EmptyState
                    title="没有匹配的插件"
                    desc="换个关键词、切换类型，或点击「刷新市场」从 magpie-community/plugins 同步索引。"
                  />
                ) : (
                  <div className="grid grid-cols-1 gap-2 xl:grid-cols-2">
                    {filtered.map((p) => {
                      const it = installedMap.get(p.package);
                      const installing = busy === `install:${p.package}`;
                      return (
                        <div
                          key={p.package}
                          className="flex flex-col gap-1.5 rounded-[12px] border border-hairline bg-surface px-3 py-2.5"
                        >
                          <div className="flex items-center gap-2">
                            <span className="truncate text-[13px] font-semibold text-ink" title={p.name}>
                              {p.name}
                            </span>
                            <Pill tone={KIND_TONE[p.kind] || 'neutral'}>{kindLabel(p.kind)}</Pill>
                            {it && (
                              <Pill tone={it.enabled ? 'ok' : 'neutral'}>
                                {it.enabled ? '已启用' : '已安装'}
                              </Pill>
                            )}
                            <div className="flex-1" />
                            {it ? (
                              <span className="text-[11px] text-muted">
                                {!it.enabled
                                  ? '已停用'
                                  : p.kind === 'middleware'
                                    ? '正在代理请求'
                                    : p.kind === 'tools'
                                      ? 'MCP 工具已启用'
                                      : p.kind === 'page'
                                        ? '页面可用'
                                        : '已启用'}
                              </span>
                            ) : (
                              <button
                                type="button"
                                disabled={installing || busy !== null}
                                onClick={() => void doInstall(p)}
                                className="btn-apple-primary inline-flex items-center gap-1 px-2.5 py-1 text-[11.5px]"
                              >
                                <Download size={12} />
                                {installing ? '安装中…' : '安装'}
                              </button>
                            )}
                          </div>
                          <div className="text-[12px] leading-relaxed text-muted">{summarize(p)}</div>
                          <div className="font-mono text-[10.5px] text-muted">{p.package}</div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </section>

              <div className="pb-1 text-[11px] leading-relaxed text-muted">
                插件索引来自 GitHub <span className="font-mono">magpie-community/plugins</span> 的{' '}
                <span className="font-mono">registry.json</span>，全部类型都可安装并落到本机数据目录的{' '}
                <span className="font-mono">plugin_market/packages/</span>：中间件在请求转发时依次执行{' '}
                <span className="font-mono">onRequest</span> / <span className="font-mono">onResponse</span> /{' '}
                <span className="font-mono">onEvent</span>；工具插件把注册的工具并入网关 MCP（
                <span className="font-mono">/api/mcp</span>）；页面插件由 <span className="font-mono">/api/plugins/market/page</span>{' '}
                本地托管并可直接打开；Agent 与接入认证插件保存其清单与入口，供 OpenCode 兼容客户端使用（运行 JS 需要本机有
                Node.js 或 Bun，关闭或未安装时零开销）。
              </div>
            </div>
          )}
        </div>
      </div>
      {openPage && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
          role="dialog"
          aria-modal="true"
          aria-label={openPage.title}
          onClick={(e) => {
            if (e.target === e.currentTarget) setOpenPage(null);
          }}
        >
          <div className="flex h-[86vh] w-[min(1180px,94vw)] flex-col overflow-hidden rounded-[14px] border border-hairline bg-surface shadow-2xl">
            <div className="flex items-center gap-2 border-b border-hairline px-3 py-2">
              <ExternalLink size={14} className="text-sky-500" />
              <span className="truncate text-[13px] font-semibold text-ink">{openPage.title}</span>
              <span className="truncate font-mono text-[10.5px] text-muted">{openPage.pkg}</span>
              <div className="flex-1" />
              <button
                type="button"
                onClick={() => setOpenPage(null)}
                className="btn-apple-ghost inline-flex items-center gap-1 px-2 py-1 text-[11.5px] text-muted hover:text-ink"
              >
                <X size={13} />
                关闭
              </button>
            </div>
            <iframe
              title={openPage.title}
              src={`/api/plugins/market/page?package=${encodeURIComponent(openPage.pkg)}`}
              className="min-h-0 flex-1 border-0 bg-white"
            />
          </div>
        </div>
      )}
    </div>
  );
}
