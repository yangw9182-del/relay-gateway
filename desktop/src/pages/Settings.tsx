import { useCallback, useEffect, useState } from 'react';
import { Check, Copy, FolderOpen, KeyRound, Palette, ShieldAlert, Trash2 } from 'lucide-react';
import { api, del, getEntryKey, isTauri, openConfigDir, post, setEntryKey } from '../lib/api';
import { fmtDur, fmtInt, fmtMs } from '../lib/format';
import { THEMES, type ThemeId } from '../lib/themes';
import type { CapsStateResponse, StatsResponse } from '../types';
import { AppleSwitch, KvRow, Pill, SegmentedControl } from '../components/Controls';

export function SettingsPage({
  stats,
  themeId,
  onSelectTheme,
  onReloadStats,
  onToast,
  onAskKey,
  onAction,
}: {
  stats: StatsResponse | null;
  themeId: ThemeId;
  onSelectTheme: (id: ThemeId) => void;
  onReloadStats: () => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
  onAction: (act: 'reload' | 'rebind' | 'recheck') => void;
}) {
  const [keyInput, setKeyInput] = useState(getEntryKey());
  const [showKey, setShowKey] = useState(false);

  const [testModel, setTestModel] = useState('glm-flash');
  const [testMeta, setTestMeta] = useState<{
    ok: boolean;
    status: string | number;
    ms?: number;
    gid?: string;
    account?: string;
  } | null>(null);
  const [testOut, setTestOut] = useState('');
  const [testing, setTesting] = useState(false);

  const [nId, setNId] = useState('');
  const [nPath, setNPath] = useState('');
  const [nBase, setNBase] = useState('');
  const [nTier, setNTier] = useState<'fast' | 'normal' | 'slow'>('normal');
  const [nAcct, setNAcct] = useState('');
  const [nKey, setNKey] = useState('');
  const [nHint, setNHint] = useState('写入前自动创建配置备份');

  const [caps, setCaps] = useState<CapsStateResponse | null>(null);
  const [kModel, setKModel] = useState('');
  const [kHint, setKHint] = useState('—');
  const [probing, setProbing] = useState(false);

  const [subKeys, setSubKeys] = useState<
    Array<{
      id: string;
      name: string;
      masked: string;
      enabled: boolean;
      allowed_groups: string[];
      allowed_models: string[];
      daily_limit: number;
      used_today: number;
      expired: boolean;
    }>
  >([]);
  const [skName, setSkName] = useState('');
  const [skLimit, setSkLimit] = useState('500');
  const [skGroups, setSkGroups] = useState('');
  const [skModels, setSkModels] = useState('');
  const [skTtl, setSkTtl] = useState('0');
  const [newToken, setNewToken] = useState('');

  const loadKeys = useCallback(async () => {
    try {
      const r = await api<{ data?: typeof subKeys }>('/api/keys');
      setSubKeys(r.data || []);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    void loadKeys();
  }, [loadKeys]);

  const loadCaps = useCallback(async () => {
    try {
      const d = await api<CapsStateResponse>('/api/caps');
      setCaps(d);
      const top = (d.hot || [])[0];
      if (!kModel && top?.needs_probe) setKModel(top.model);
      setKHint(
        d.exists
          ? `目录已有 ${fmtInt(d.snapshots || 0)} 份能力快照；补测将真实请求上游，仅对冷门模型按需执行。`
          : '暂无快照文件，冷门模型仅按站点清单估算支持度。'
      );
    } catch {
      /* ignore */
    }
  }, [kModel]);

  useEffect(() => {
    void loadCaps();
  }, [loadCaps]);

  const requireKey = () => {
    if (!getEntryKey()) {
      onToast('请先设置网关入口密钥', 'warn');
      onAskKey();
      return false;
    }
    return true;
  };

  const copyTxt = (txt: string, label: string) => {
    if (!txt) return;
    void navigator.clipboard.writeText(txt).then(
      () => onToast(`${label}已复制`),
      () => onToast('复制失败', 'bad')
    );
  };

  const setPool = async (pool: string) => {
    if (!requireKey()) return;
    try {
      await post('/api/settings/pool', { pool });
      onToast('账号池范围已更新');
      onReloadStats();
    } catch (e: any) {
      onToast(e?.message || '切换失败', 'bad');
    }
  };

  const setBalanceMode = async (mode: string) => {
    if (!requireKey()) return;
    try {
      await post('/api/settings/balance', { mode });
      onToast(mode === 'global' ? '已切换为「不分模型均衡」' : '已切换为「同模型均衡」');
      onReloadStats();
    } catch (e: any) {
      onToast(e?.message || '切换失败', 'bad');
    }
  };

  const toggleWildcard = async (on: boolean) => {
    if (!requireKey()) return;
    try {
      await post('/api/settings/wildcard', { on });
      onToast(on ? '已开启通配兜底' : '已关闭通配兜底');
      onReloadStats();
    } catch (e: any) {
      onToast(e?.message || '切换失败', 'bad');
    }
  };

  const toggleMasking = async (on: boolean) => {
    if (stats?.settings?.entry_key_set && !requireKey()) return;
    try {
      await post('/api/settings/masking', { on });
      onToast(on ? '已开启内存态隐私脱敏（规则层）' : '已关闭内存态隐私脱敏');
      onReloadStats();
    } catch (e: any) {
      onToast(e?.message || '切换失败', 'bad');
    }
  };

  const createSubKey = async () => {
    const name = skName.trim();
    if (!name) return onToast('请填写子 Key 名称', 'warn');
    if (stats?.settings?.entry_key_set && !requireKey()) return;
    try {
      const splitList = (v: string) =>
        v
          .split(',')
          .map((x) => x.trim())
          .filter(Boolean);
      const r = await post<{ token?: string }>('/api/keys/new', {
        name,
        daily_limit: Math.max(0, parseInt(skLimit, 10) || 0),
        allowed_groups: splitList(skGroups),
        allowed_models: splitList(skModels),
        ttl_hours: Math.max(0, parseInt(skTtl, 10) || 0) || undefined,
      });
      if (r.token) setNewToken(r.token);
      setSkName('');
      onToast('分级子 Key 已生成（明文仅展示一次，请妥善保存）');
      await loadKeys();
    } catch (e: any) {
      onToast(e?.message || '生成失败', 'bad');
    }
  };

  const toggleSubKey = async (id: string, enabled: boolean) => {
    if (stats?.settings?.entry_key_set && !requireKey()) return;
    try {
      await post(`/api/keys/${encodeURIComponent(id)}/toggle`, { enabled });
      await loadKeys();
    } catch (e: any) {
      onToast(e?.message || '操作失败', 'bad');
    }
  };

  const removeSubKey = async (id: string) => {
    if (stats?.settings?.entry_key_set && !requireKey()) return;
    try {
      await del(`/api/keys/${encodeURIComponent(id)}`);
      onToast('子 Key 已删除');
      await loadKeys();
    } catch (e: any) {
      onToast(e?.message || '删除失败', 'bad');
    }
  };

  const runTest = async () => {
    const model = testModel.trim();
    if (!model) return;
    setTesting(true);
    setTestOut('');
    try {
      const r = await post<any>('/api/test', { model, prompt: 'ping' });
      setTestMeta({
        ok: !!r.ok,
        status: r.status || (r.ok ? 200 : '失败'),
        ms: r.ms,
        gid: r.gid,
        account: r.account,
      });
      setTestOut(r.reply || JSON.stringify(r, null, 2));
    } catch (e: any) {
      setTestMeta({ ok: false, status: '失败' });
      setTestOut(e?.message || '请求失败');
    } finally {
      setTesting(false);
    }
  };

  const addGroup = async () => {
    if (!nId.trim()) return onToast('请填写组 ID', 'warn');
    if (!nBase.trim()) return onToast('请填写 Base URL', 'warn');
    if (!requireKey()) return;
    setNHint('正在写入配置…');
    try {
      await post('/api/groups/new', {
        id: nId.trim(),
        base_url: nBase.trim(),
        tier: nTier,
        path: nPath.trim() || undefined,
        account: nAcct.trim() || undefined,
        key: nKey.trim() || undefined,
      });
      setNHint(`已成功添加站点 ${nId.trim()}`);
      onToast('站点已添加');
      setNId('');
      setNPath('');
      setNBase('');
      setNAcct('');
      setNKey('');
      onReloadStats();
    } catch (e: any) {
      setNHint(e?.message || '写入失败');
      onToast(e?.message || '写入失败', 'bad');
    }
  };

  const runProbe = async () => {
    const model = kModel.trim();
    if (!model) return onToast('先填写模型名', 'warn');
    if (!requireKey()) return;
    setProbing(true);
    setKHint(`正在对 ${model} 并发探测…`);
    const t0 = Date.now();
    try {
      const r = await post<{ probed?: number; available?: number; path?: string }>('/api/caps/probe', {
        model,
        concurrency: 24,
      });
      const sec = ((Date.now() - t0) / 1000).toFixed(1);
      setKHint(
        `实测 ${fmtInt(r.probed || 0)} 家，真实可用 ${fmtInt(r.available || 0)} 家，耗时 ${sec}s，快照${r.path ? '已更新' : '未落盘'}。`
      );
      onToast(
        (r.available || 0) > 0 ? `${model}：${r.available} 家可用` : `${model}：全池不可用`,
        (r.available || 0) > 0 ? 'ok' : 'bad'
      );
      await loadCaps();
    } catch (e: any) {
      setKHint('探测失败：' + (e?.message || e));
      onToast('探测失败', 'bad');
    } finally {
      setProbing(false);
    }
  };

  const s = stats?.settings;
  const endpoints = [
    { m: 'POST', p: '/v1/chat/completions', h: 'OpenAI 对话（含 X-Aiwork-Model-Lock / codearts-cli）' },
    { m: 'POST', p: '/v1/responses', h: 'OpenAI Responses 8-event SSE' },
    { m: 'POST', p: '/v1/messages', h: 'Anthropic Claude SDK（同步兼容 /messages & count_tokens）' },
    { m: 'POST', p: '/v1beta/models/:model:generateContent', h: 'Gemini SDK（含 streamGenerateContent）' },
    { m: 'POST', p: '/v1/completions', h: 'Legacy Completions' },
    { m: 'POST', p: '/v1/embeddings', h: 'Embeddings 向量透传' },
    { m: 'POST', p: '/v1/rerank', h: 'Rerank 重排透传' },
    { m: 'GET', p: '/v1/models', h: '模型清单' },
    { m: 'POST', p: '/<站点路径>/v1/chat/completions', h: '定点站点' },
  ];

  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-[20px] font-bold tracking-tight text-ink">设置与调试</h1>
        <p className="text-[12px] text-muted">外观主题、调度策略、接口清单与连通性测试</p>
      </div>

      {/* Appearance Theme Selector */}
      <div className="apple-card overflow-hidden">
        <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-3">
          <div className="flex items-center gap-2">
            <Palette size={15} className="text-sky-500" />
            <h3 className="text-[14px] font-semibold text-ink">界面主题</h3>
            <span className="text-[11.5px] text-muted">快捷键 ⌥T 也可随时轮换</span>
          </div>
        </div>
        <div className="grid grid-cols-2 gap-2.5 p-4 sm:grid-cols-3 lg:grid-cols-5">
          {THEMES.map((t) => {
            const active = t.id === themeId;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => onSelectTheme(t.id)}
                className={`group flex flex-col gap-2 rounded-xl border p-2.5 text-left transition-transform duration-150 active:scale-[0.98] ${
                  active
                    ? 'border-sky-500 bg-sky-500/[0.06] ring-2 ring-sky-500/20'
                    : 'border-hairline/80 bg-elevated/60 hover:border-sky-400/50 hover:bg-elevated'
                }`}
              >
                <div
                  className="relative flex h-12 w-full overflow-hidden rounded-lg border border-black/10"
                  style={{ backgroundColor: t.preview.canvas }}
                >
                  <div className="w-1/3 border-r border-black/10 p-1.5" style={{ backgroundColor: t.preview.sidebar }}>
                    <div className="h-1.5 w-8 rounded-full opacity-75" style={{ backgroundColor: t.preview.accent }} />
                    <div className="mt-1 h-1 w-6 rounded-full bg-current opacity-20" />
                  </div>
                  <div className="flex-1 p-1.5">
                    <div className="h-full w-full rounded border border-black/5 p-1" style={{ backgroundColor: t.preview.card }}>
                      <div className="h-1.5 w-10 rounded-full" style={{ backgroundColor: t.preview.accent }} />
                    </div>
                  </div>
                  {active && (
                    <span className="absolute right-1.5 top-1.5 grid h-4 w-4 place-items-center rounded-full bg-sky-500 text-white shadow">
                      <Check size={10} strokeWidth={3} />
                    </span>
                  )}
                </div>
                <div>
                  <div className="text-[12.5px] font-semibold text-ink">{t.name}</div>
                  <div className="text-[10.5px] text-muted">{t.desc}</div>
                </div>
              </button>
            );
          })}
        </div>
      </div>

      <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-2">
        {/* Left Column */}
        <div className="space-y-4">
          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-hairline/70 px-4 py-3">
              <h3 className="text-[14px] font-semibold text-ink">路由与鉴权</h3>
              <span className="text-[11.5px] text-muted">全局调度策略与入口密钥</span>
            </div>
            <div className="divide-y divide-hairline/55 px-4">
              <div className="flex items-center justify-between gap-3 py-3">
                <div>
                  <div className="text-[13px] font-medium text-ink">均衡方式</div>
                  <div className="text-[11.5px] text-muted">同模型均衡按模型统计路由 · 不分模型均衡全池均摊</div>
                </div>
                <SegmentedControl
                  value={s?.balance_mode || 'model'}
                  onChange={(v) => void setBalanceMode(v)}
                  options={[
                    { value: 'model', label: '同模型均衡' },
                    { value: 'global', label: '不分模型' },
                  ]}
                />
              </div>
              <div className="flex items-center justify-between gap-3 py-3">
                <div>
                  <div className="text-[13px] font-medium text-ink">账号池范围</div>
                  <div className="text-[11.5px] text-muted">快速模式优先快速站，慢速才回退慢速站</div>
                </div>
                <SegmentedControl
                  value={s?.balance_pool || 'all'}
                  onChange={(v) => void setPool(v)}
                  options={[
                    { value: 'all', label: '全部' },
                    { value: 'fast', label: '快速' },
                    { value: 'slow', label: '慢速' },
                  ]}
                />
              </div>
              <div className="flex items-center justify-between gap-3 py-3">
                <div>
                  <div className="text-[13px] font-medium text-ink">通配兜底</div>
                  <div className="text-[11.5px] text-muted">未在清单中声明的模型也尝试透传下游</div>
                </div>
                <AppleSwitch checked={!!s?.wildcard_fallback} onChange={(v) => void toggleWildcard(v)} />
              </div>
              <div className="flex items-center justify-between gap-3 py-3">
                <div>
                  <div className="flex items-center gap-1.5">
                    <ShieldAlert size={13.5} className="text-amber-500" />
                    <span className="text-[13px] font-medium text-ink">内存态隐私脱敏（零本地大模型）</span>
                  </div>
                  <div className="text-[11.5px] text-muted">
                    请求外发前替身替换 API Key / Token / 私钥 / 邮箱，回传时还原；已脱敏{' '}
                    {fmtInt(stats?.masking?.masked_requests || 0)} 次 / {fmtInt(stats?.masking?.masked_items || 0)} 项
                  </div>
                </div>
                <AppleSwitch
                  checked={!!(stats?.masking?.enabled ?? s?.privacy_masking)}
                  onChange={(v) => void toggleMasking(v)}
                />
              </div>
              <div className="flex items-center justify-between gap-3 py-3">
                <div className="shrink-0">
                  <div className="text-[13px] font-medium text-ink">入口密钥</div>
                  <div className="text-[11.5px] text-muted">客户端需携带的 Bearer Token</div>
                </div>
                <div className="flex min-w-0 flex-1 items-center justify-end gap-1.5">
                  <input
                    type={showKey ? 'text' : 'password'}
                    value={keyInput}
                    onChange={(e) => {
                      setKeyInput(e.target.value);
                      setEntryKey(e.target.value);
                    }}
                    placeholder="留空表示不校验"
                    className="h-8 min-w-[110px] flex-1 max-w-[190px] rounded-[9px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                  <button
                    type="button"
                    className="btn-apple-secondary shrink-0 whitespace-nowrap px-2.5 py-1 text-[11.5px]"
                    onClick={() => setShowKey((v) => !v)}
                  >
                    {showKey ? '隐藏' : '显示'}
                  </button>
                  <button
                    type="button"
                    className="btn-apple-secondary shrink-0 whitespace-nowrap px-2.5 py-1 text-[11.5px]"
                    onClick={() => copyTxt(keyInput.trim(), '入口密钥')}
                  >
                    复制
                  </button>
                </div>
              </div>
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
              <div className="flex items-center gap-2">
                <KeyRound size={14.5} className="text-sky-500" />
                <h3 className="text-[14px] font-semibold text-ink">分级子 Key (`ck_xxx`)</h3>
              </div>
              <span className="text-[11.5px] text-muted">按组 / 模型 / 日限额与有效期隔离分发</span>
            </div>
            <div className="space-y-2.5 p-4">
              {newToken && (
                <div className="flex items-center justify-between gap-2 rounded-lg border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-[12px]">
                  <span className="truncate font-mono text-emerald-700 dark:text-emerald-300">{newToken}</span>
                  <button
                    type="button"
                    className="btn-apple-secondary shrink-0 px-2 py-0.5 text-[11px]"
                    onClick={() => copyTxt(newToken, '新子 Key')}
                  >
                    复制明文（仅显示一次）
                  </button>
                </div>
              )}
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                <input
                  value={skName}
                  onChange={(e) => setSkName(e.target.value)}
                  placeholder="名称（如 cursor-work）"
                  className="h-8 rounded-[9px] border border-hairline bg-elevated/75 px-2.5 text-[12px] text-ink outline-none focus:border-sky-500"
                />
                <input
                  type="number"
                  min={0}
                  value={skLimit}
                  onChange={(e) => setSkLimit(e.target.value)}
                  placeholder="日限额（0=不限）"
                  className="h-8 rounded-[9px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                />
                <input
                  type="number"
                  min={0}
                  value={skTtl}
                  onChange={(e) => setSkTtl(e.target.value)}
                  placeholder="有效小时（0=永久）"
                  className="h-8 rounded-[9px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                />
                <input
                  value={skGroups}
                  onChange={(e) => setSkGroups(e.target.value)}
                  placeholder="允许组（逗号分隔，空=全部）"
                  className="col-span-2 h-8 rounded-[9px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500 sm:col-span-1"
                />
                <input
                  value={skModels}
                  onChange={(e) => setSkModels(e.target.value)}
                  placeholder="允许模型通配（如 gpt-*,claude-*）"
                  className="col-span-2 h-8 rounded-[9px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                />
              </div>
              <div className="flex justify-end">
                <button type="button" className="btn-apple-primary" onClick={() => void createSubKey()}>
                  签发子 Key
                </button>
              </div>
              {subKeys.length > 0 && (
                <div className="max-h-[200px] overflow-auto rounded-lg border border-hairline/70">
                  <table className="w-full border-collapse text-[11.5px]">
                    <thead>
                      <tr className="border-b border-hairline/75 text-left text-[10.5px] text-muted">
                        <th className="bg-surface px-2.5 py-1.5">名称 / 摘要</th>
                        <th className="bg-surface px-2 py-1.5">今日/限额</th>
                        <th className="bg-surface px-2 py-1.5">状态</th>
                        <th className="bg-surface px-2 py-1.5 text-right">操作</th>
                      </tr>
                    </thead>
                    <tbody>
                      {subKeys.map((k) => (
                        <tr key={k.id} className="border-b border-hairline/40 last:border-b-0">
                          <td className="px-2.5 py-1.5">
                            <div className="font-medium text-ink">{k.name}</div>
                            <div className="font-mono text-[10.5px] text-muted">{k.masked}</div>
                          </td>
                          <td className="px-2 py-1.5 font-mono text-muted">
                            {k.used_today} / {k.daily_limit || '∞'}
                          </td>
                          <td className="px-2 py-1.5">
                            <Pill tone={k.expired ? 'bad' : k.enabled ? 'ok' : 'neutral'}>
                              {k.expired ? '已过期' : k.enabled ? '启用' : '停用'}
                            </Pill>
                          </td>
                          <td className="px-2 py-1.5 text-right">
                            <div className="inline-flex items-center gap-1">
                              <button
                                type="button"
                                className="btn-apple-ghost px-1.5 py-0.5 text-[11px]"
                                onClick={() => void toggleSubKey(k.id, !k.enabled)}
                              >
                                {k.enabled ? '停用' : '启用'}
                              </button>
                              <button
                                type="button"
                                className="btn-apple-ghost px-1 py-0.5 text-rose-500"
                                title="删除"
                                onClick={() => void removeSubKey(k.id)}
                              >
                                <Trash2 size={12} />
                              </button>
                            </div>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-hairline/70 px-4 py-3">
              <h3 className="text-[14px] font-semibold text-ink">接口清单</h3>
              <span className="text-[11.5px] text-muted">五协议融合兼容端点</span>
            </div>
            <div className="divide-y divide-hairline/55 px-4">
              {endpoints.map((ep) => (
                <div key={ep.p} className="flex items-center gap-2.5 py-2.5 text-[12.5px]">
                  <span
                    className={`w-11 shrink-0 rounded-md py-0.5 text-center text-[10.5px] font-bold ${
                      ep.m === 'POST'
                        ? 'bg-sky-500/[0.12] text-sky-600 dark:bg-sky-500/20 dark:text-sky-300'
                        : 'bg-elevated text-muted'
                    }`}
                  >
                    {ep.m}
                  </span>
                  <code className="min-w-0 flex-1 truncate font-mono text-[12px] text-ink">{ep.p}</code>
                  <span className="shrink-0 text-[11.5px] text-muted">{ep.h}</span>
                  <button
                    type="button"
                    className="btn-apple-ghost p-1"
                    onClick={() => copyTxt(ep.p, '接口路径')}
                    title="复制路径"
                  >
                    <Copy size={13} />
                  </button>
                </div>
              ))}
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-hairline/70 px-4 py-3">
              <h3 className="text-[14px] font-semibold text-ink">内核信息</h3>
              <span className="text-[11.5px] text-muted">运行环境与进程指标</span>
            </div>
            <div className="px-4 py-1.5">
              <KvRow label="引擎" value="Rust · Tauri 2 + axum + reqwest" />
              <KvRow label="版本" value={<span className="font-mono">0.2.2</span>} />
              <KvRow label="运行时长" value={fmtDur(stats?.uptime_ms)} />
              <KvRow label="监听地址" value={<span className="font-mono">{s?.listen || '—'}</span>} />
              <KvRow
                label="入口鉴权"
                value={s?.entry_key_set ? <Pill tone="ok">已启用</Pill> : <Pill tone="warn">未设置</Pill>}
              />
            </div>
          </div>
        </div>

        {/* Right Column */}
        <div className="space-y-4">
          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-hairline/70 px-4 py-3">
              <h3 className="text-[14px] font-semibold text-ink">连通性自检</h3>
              <span className="text-[11.5px] text-muted">发起真实请求，观测实际落点账号</span>
            </div>
            <div className="p-4">
              <div className="flex items-center justify-between gap-3">
                <div>
                  <div className="text-[13px] font-medium text-ink">测试模型名</div>
                  <div className="text-[11.5px] text-muted">经由调度核心真实转发</div>
                </div>
                <input
                  value={testModel}
                  onChange={(e) => setTestModel(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && void runTest()}
                  className="h-8 w-52 rounded-[9px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12.5px] text-ink outline-none focus:border-sky-500"
                />
              </div>
              <div className="mt-3 flex flex-wrap items-center gap-2.5">
                <button
                  type="button"
                  className="btn-apple-primary"
                  disabled={testing}
                  onClick={() => void runTest()}
                >
                  {testing ? '请求中…' : '发送测试请求'}
                </button>
                {testMeta && (
                  <span className="flex items-center gap-1.5 text-[12px] text-muted">
                    <Pill tone={testMeta.ok ? 'ok' : 'bad'}>{testMeta.status}</Pill>
                    {testMeta.ms != null && <span className="font-mono">{fmtMs(testMeta.ms)}</span>}
                    {testMeta.gid && (
                      <span>
                        · {testMeta.gid} / {testMeta.account}
                      </span>
                    )}
                  </span>
                )}
              </div>
              {testOut && (
                <pre className="mt-3 max-h-[220px] overflow-auto whitespace-pre-wrap break-all rounded-xl border border-hairline bg-elevated/75 p-3 font-mono text-[11.5px] text-ink">
                  {testOut}
                </pre>
              )}
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-hairline/70 px-4 py-3">
              <h3 className="text-[14px] font-semibold text-ink">系统维护</h3>
              <span className="text-[11.5px] text-muted">上游恢复或代理波动时使用</span>
            </div>
            <div className="p-4">
              <div className="flex flex-wrap gap-2">
                <button type="button" className="btn-apple-secondary" onClick={() => onAction('rebind')}>
                  全部换新出口
                </button>
                <button type="button" className="btn-apple-secondary" onClick={() => onAction('recheck')}>
                  重置冷却与黑名单
                </button>
                <button type="button" className="btn-apple-secondary" onClick={() => onAction('reload')}>
                  重载配置
                </button>
                {isTauri() && (
                  <button
                    type="button"
                    className="btn-apple-secondary"
                    onClick={() => void openConfigDir().catch((e) => onToast(String(e), 'bad'))}
                  >
                    <FolderOpen size={13.5} /> 打开配置目录
                  </button>
                )}
              </div>
              <p className="mt-2.5 text-[11.5px] leading-relaxed text-muted">
                换出口：长连后若被上游限流，重绑出口往往比重试更有效。重置：站点补额或恢复服务后，清理遗留冷却与黑名单标记。
              </p>
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-hairline/70 px-4 py-3">
              <h3 className="text-[14px] font-semibold text-ink">新增上游站点</h3>
              <span className="text-[11.5px] text-muted">自动备份后热写入配置</span>
            </div>
            <div className="divide-y divide-hairline/55 px-4">
              {[
                { label: '组 ID', sub: '配置中的唯一键名', val: nId, set: setNId, ph: 'my_site_com' },
                { label: '入口路径', sub: '留空自动取 /组ID', val: nPath, set: setNPath, ph: '/my-site' },
                { label: 'Base URL', sub: '如 https://api.example.com/v1', val: nBase, set: setNBase, ph: 'https://api.example.com/v1' },
              ].map((f) => (
                <div key={f.label} className="flex items-center justify-between gap-3 py-2.5">
                  <div>
                    <div className="text-[12.5px] font-medium text-ink">{f.label}</div>
                    <div className="text-[11px] text-muted">{f.sub}</div>
                  </div>
                  <input
                    value={f.val}
                    onChange={(e) => f.set(e.target.value)}
                    placeholder={f.ph}
                    className="h-8 w-52 rounded-[9px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                </div>
              ))}
              <div className="flex items-center justify-between gap-3 py-2.5">
                <div>
                  <div className="text-[12.5px] font-medium text-ink">站点层级</div>
                  <div className="text-[11px] text-muted">快速站享有最高调度权重</div>
                </div>
                <SegmentedControl
                  value={nTier}
                  onChange={setNTier}
                  options={[
                    { value: 'fast', label: '快速' },
                    { value: 'normal', label: '普通' },
                    { value: 'slow', label: '慢速' },
                  ]}
                />
              </div>
              {[
                { label: '首个账号', sub: '可留空稍后在检查器添加', val: nAcct, set: setNAcct, ph: 'main' },
                { label: 'API 密钥', sub: 'sk-…', val: nKey, set: setNKey, ph: 'sk-...' },
              ].map((f) => (
                <div key={f.label} className="flex items-center justify-between gap-3 py-2.5">
                  <div>
                    <div className="text-[12.5px] font-medium text-ink">{f.label}</div>
                    <div className="text-[11px] text-muted">{f.sub}</div>
                  </div>
                  <input
                    value={f.val}
                    onChange={(e) => f.set(e.target.value)}
                    placeholder={f.ph}
                    className="h-8 w-52 rounded-[9px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                </div>
              ))}
            </div>
            <div className="flex items-center gap-3 border-t border-hairline/55 px-4 py-3">
              <button type="button" className="btn-apple-primary" onClick={() => void addGroup()}>
                添加站点
              </button>
              <span className="text-[11.5px] text-muted">{nHint}</span>
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-hairline/70 px-4 py-3">
              <h3 className="text-[14px] font-semibold text-ink">能力快照</h3>
              <span className="text-[11.5px] text-muted">实测验证各站真实出字模型</span>
            </div>
            <div className="p-4">
              <KvRow
                label="快照目录"
                value={
                  <span className="block max-w-[260px] truncate font-mono text-[11.5px]" title={caps?.dir}>
                    {caps?.dir || '—'}
                  </span>
                }
              />
              <KvRow label="已测模型" value={fmtInt(caps?.snapshots || 0)} />
              <KvRow label="缓存有效期" value={`${Math.round((caps?.ttl_secs || 0) / 3600)} 小时`} />
              <KvRow
                label="热模型待补测"
                value={
                  (caps?.hot || []).filter((x) => x.needs_probe).length ? (
                    <Pill tone="warn">{(caps?.hot || []).filter((x) => x.needs_probe).length} 个</Pill>
                  ) : (
                    <Pill tone="ok">全部已覆盖</Pill>
                  )
                }
              />
              <div className="mt-3 flex items-center justify-between gap-2 border-t border-hairline/55 pt-3">
                <div>
                  <div className="text-[12.5px] font-medium text-ink">按需补测</div>
                  <div className="text-[11px] text-muted">向支持站点发起真实探测</div>
                </div>
                <div className="flex items-center gap-1.5">
                  <input
                    value={kModel}
                    onChange={(e) => setKModel(e.target.value)}
                    list="rgHotModels"
                    placeholder="gpt-5.6-terra"
                    className="h-8 w-44 rounded-[9px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                  <datalist id="rgHotModels">
                    {(caps?.hot || []).slice(0, 30).map((x) => (
                      <option key={x.model} value={x.model} />
                    ))}
                  </datalist>
                  <button
                    type="button"
                    className="btn-apple-secondary"
                    disabled={probing}
                    onClick={() => void runProbe()}
                  >
                    {probing ? '探测中…' : '补测'}
                  </button>
                </div>
              </div>
              <p className="mt-2 text-[11.5px] text-muted">{kHint}</p>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
