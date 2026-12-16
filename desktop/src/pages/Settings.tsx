import { useCallback, useEffect, useState } from 'react';
import { Check, ChevronDown, Copy, Fingerprint, FolderOpen, KeyRound, LockKeyhole, Palette, ShieldAlert, SlidersHorizontal, Trash2 } from 'lucide-react';
import { api, del, getConfigPath, getEntryKey, isTauri, openConfigDir, post, setEntryKey, switchConfigFile } from '../lib/api';
import { fmtDur, fmtInt, fmtMs } from '../lib/format';
import { APP_VERSION_LABEL } from '../lib/version';
import { KBD_THEME } from '../lib/platform';
import { THEMES, type ThemeId } from '../lib/themes';
import type { CapsStateResponse, StatsResponse } from '../types';
import { AppleSwitch, ErrorState, KvRow, LoadingState, Pill, SegmentedControl } from '../components/Controls';
import { ArmButton } from '../components/Interactions';
import { SystemAdvancedSettingsCard } from '../components/AdvancedPanels';
import { MotionSettingsCard } from '../components/MotionPanel';

type Phase = 'loading' | 'ok' | 'error';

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
  const [cfgPath, setCfgPath] = useState(getConfigPath());
  /* §4.102：「接口清单」9 条端点把设置页撑高了 423px，而这一块是「查一次就走」的
     参考信息，不是每次都要读的内容 → 默认收起，点标题展开。 */
  const [epsOpen, setEpsOpen] = useState(false);
  /* §4.102：页尾的「高级系统面板」同理，1340 宽下占 1162px，默认收起。
     advMounted：面板一挂载就会发 6 个 /api 请求（routing / bun / https /
     captures / sys/status / alerts）。不开就不挂载，省掉这 6 个请求；
     但一旦展开过就保持挂载，收起时才有内容可播折叠动画。 */
  const [advOpen, setAdvOpen] = useState(false);
  const [advMounted, setAdvMounted] = useState(false);

  const [testModel, setTestModel] = useState('glm-flash');
  const [testWire, setTestWire] = useState<'chat' | 'responses' | 'anthropic' | 'gemini' | 'completions'>('chat');
  const [testMeta, setTestMeta] = useState<{
    ok: boolean;
    status: string | number;
    wire?: string;
    ms?: number;
    gid?: string;
    account?: string;
  } | null>(null);
  const [testOut, setTestOut] = useState('');
  const [testing, setTesting] = useState(false);

  const [caps, setCaps] = useState<CapsStateResponse | null>(null);
  const [fpCaps, setFpCaps] = useState<{ key: string; desc: string }[]>([]);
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

  const [vault, setVault] = useState<{
    enabled: boolean;
    backend: string;
    count: number;
    names: string[];
    path: string;
    cached: boolean;
  } | null>(null);
  const [vaultNames, setVaultNames] = useState<Array<{ name: string; desc: string }>>([]);
  const [vName, setVName] = useState('sub_refresh_token');
  const [vValue, setVValue] = useState('');
  const [vBusy, setVBusy] = useState(false);

  /**
   * 三态（加载中 / 成功 / 失败）。
   *
   * 早先这三个 `loadXxx` 都是 `catch { /* ignore *\/ }`：请求失败时界面停在
   * 「条目数 0」「状态未启用」「暂无快照」——和「确实没有数据」长得一模一样，
   * 用户根本不知道是网络断了还是保险库真的空的。这里把失败单独标出来，
   * 并给一个就地重试按钮，避免只能整页刷新。
   *
   * 注意失败时用 `p === 'ok' ? 'ok' : 'error'`：已经有数据的情况下偶尔一次
   * 后台刷新失败，不要退回错误页把已有数据糊掉。
   */
  const [vaultPhase, setVaultPhase] = useState<Phase>('loading');
  const [keysPhase, setKeysPhase] = useState<Phase>('loading');
  const [capsPhase, setCapsPhase] = useState<Phase>('loading');

  const loadVault = useCallback(async () => {
    try {
      const r = await api<{ vault: typeof vault; known_names?: Array<{ name: string; desc: string }> }>(
        '/api/vault'
      );
      setVault(r.vault || null);
      if (r.known_names) setVaultNames(r.known_names);
      setVaultPhase('ok');
    } catch {
      setVaultPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, []);

  useEffect(() => {
    void loadVault();
  }, [loadVault]);

  const loadKeys = useCallback(async () => {
    try {
      const r = await api<{ data?: typeof subKeys }>('/api/keys');
      setSubKeys(r.data || []);
      setKeysPhase('ok');
    } catch {
      setKeysPhase((p) => (p === 'ok' ? 'ok' : 'error'));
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
      setCapsPhase('ok');
    } catch {
      setCapsPhase((p) => (p === 'ok' ? 'ok' : 'error'));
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

  // 指纹能力表（后端 FINGERPRINT_CAPS 自述）：只读，随设置页加载一次
  useEffect(() => {
    void api<{ fingerprint?: { key: string; desc: string }[] }>('/api/settings/masking')
      .then((d) => setFpCaps(Array.isArray(d.fingerprint) ? d.fingerprint : []))
      .catch(() => setFpCaps([]));
  }, []);

  const saveVault = async () => {
    if (!requireKey()) return;
    const name = vName.trim();
    if (!name) {
      onToast('请填写条目名', 'warn');
      return;
    }
    if (!vValue) {
      onToast('请填写要加密保存的值', 'warn');
      return;
    }
    setVBusy(true);
    try {
      const r = await post<{ vault: typeof vault }>('/api/vault', { name, value: vValue });
      setVault(r.vault || null);
      setVValue('');
      onToast(`已加密写入「${name}」（不回显明文）`);
    } catch (e: any) {
      onToast(e?.message || '写入失败', 'bad');
    } finally {
      setVBusy(false);
    }
  };

  const removeVault = async (name: string) => {
    if (!requireKey()) return;
    setVBusy(true);
    try {
      const r = await post<{ vault: typeof vault }>('/api/vault', { name, delete: true });
      setVault(r.vault || null);
      onToast(`已删除「${name}」`);
    } catch (e: any) {
      onToast(e?.message || '删除失败', 'bad');
    } finally {
      setVBusy(false);
    }
  };

  const lockVault = async () => {
    if (!requireKey()) return;
    try {
      const r = await post<{ vault: typeof vault }>('/api/vault/lock', {});
      setVault(r.vault || null);
      onToast('已清空内存中的明文副本');
    } catch (e: any) {
      onToast(e?.message || '锁定失败', 'bad');
    }
  };

  const vaultBackendLabel = (() => {
    switch (vault?.backend) {
      case 'dpapi':
        return 'DPAPI（当前 Windows 用户）';
      case 'aes-gcm':
        return 'AES-256-GCM（MachineGuid 派生密钥）';
      case 'unknown':
        return '未知后端';
      default:
        return '未启用（无 vault.bin）';
    }
  })();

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
      const r = await post<any>('/api/test', { model, wire: testWire, prompt: 'ping' });
      setTestMeta({
        ok: !!r.ok,
        status: r.status || (r.ok ? 200 : '失败'),
        wire: r.wire || testWire,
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
            <h2 className="text-[14px] font-semibold text-ink">界面主题</h2>
            <span className="text-[11.5px] text-muted">快捷键 {KBD_THEME} 也可随时轮换</span>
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
                /* §4.185：当前主题只有 border-sky-500 + ring + 右上角对勾三个视觉线索，
                   读屏器听不出「当前选的是哪个」。8 张卡是互斥选项，补 aria-pressed。 */
                aria-pressed={active}
                /* §4.151：`transition-transform` 管不到 hover 的
                   `hover:bg-elevated` / `hover:border-sky-400/50`，
                   7 张主题预览卡悬停时是硬切。改成显式列颜色 + transform。 */
                className={`group flex flex-col gap-2 rounded-xl border p-2.5 text-left transition-[color,background-color,border-color,box-shadow,transform] duration-150 active:scale-[0.98] ${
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

      {/* 动效与性能 */}
      <MotionSettingsCard onToast={onToast} />

      <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-2">
        {/* Left Column: 安全密钥中心 + 接口清单 */}
        <div className="space-y-4">
          <div className="apple-card overflow-hidden">
            <div className="flex items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
              <div className="flex items-center gap-2">
                <KeyRound size={14.5} className="text-sky-500" />
                <h2 className="text-[14px] font-semibold text-ink">安全、鉴权与分级子 Key</h2>
              </div>
              <span className="text-[11.5px] text-muted">主密钥 · 内存态脱敏 · 子 Key 隔离</span>
            </div>
            <div className="divide-y divide-hairline/55 px-4">
              <div className="flex items-center justify-between gap-3 py-3">
                <div className="shrink-0">
                  <div className="text-[13px] font-medium text-ink">入口主密钥</div>
                  <div className="text-[11.5px] text-muted">管理控制台与根 Bearer Token</div>
                </div>
                <div className="flex min-w-0 flex-1 items-center justify-end gap-1.5">
                  <input
                    aria-label="入口主密钥"
                    type={showKey ? 'text' : 'password'}
                    value={keyInput}
                    onChange={(e) => {
                      setKeyInput(e.target.value);
                      setEntryKey(e.target.value);
                    }}
                    placeholder="留空表示不校验"
                    className="h-8 min-w-[110px] flex-1 max-w-[190px] rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                  <button
                    type="button"
                    aria-pressed={showKey}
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
              <div className="flex items-center justify-between gap-3 py-3">
                <div>
                  <div className="flex items-center gap-1.5">
                    <ShieldAlert size={13.5} className="text-amber-500" />
                    <span className="text-[13px] font-medium text-ink">内存态隐私脱敏（零本地大模型）</span>
                  </div>
                  <div className="text-[11.5px] text-muted">
                    请求外发前替身替换 Key / Token / 私钥 / 邮箱，回传时还原；已脱敏{' '}
                    {fmtInt(stats?.masking?.masked_requests || 0)} 次 / {fmtInt(stats?.masking?.masked_items || 0)} 项
                  </div>
                </div>
                <AppleSwitch
                  label="内存态隐私脱敏"
                  checked={!!(stats?.masking?.enabled ?? s?.privacy_masking)}
                  onChange={(v) => void toggleMasking(v)}
                />
              </div>
              {fpCaps.length > 0 && (
                <div className="space-y-2 py-3.5">
                  <div className="flex items-baseline justify-between">
                    <span className="flex items-center gap-1.5 text-[13px] font-medium text-ink">
                      <Fingerprint size={13.5} className="text-sky-500" />
                      浏览器指纹对齐能力（反代防风控）
                    </span>
                    <span className="text-[11px] text-muted">仅 HTTP 层；TLS/JA3 由底层固定</span>
                  </div>
                  <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                    {fpCaps.map((f) => {
                      const off = /不支持|固定/.test(f.desc);
                      return (
                        <div
                          key={f.key}
                          className="flex items-start gap-2 rounded-[10px] border border-hairline bg-elevated/55 px-2.5 py-1.5"
                        >
                          <span
                            className={
                              'mt-1 h-1.5 w-1.5 shrink-0 rounded-full ' +
                              (off ? 'bg-amber-500' : 'bg-emerald-500')
                            }
                          />
                          <div className="min-w-0">
                            <div className="font-mono text-[11.5px] text-ink">{f.key}</div>
                            <div className="text-[11px] leading-snug text-muted">{f.desc}</div>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}
              <div className="space-y-2.5 py-3.5">
                <div className="flex items-baseline justify-between">
                  <span className="text-[13px] font-medium text-ink">签发分级子 Key (`ck_xxx`)</span>
                  <span className="text-[11px] text-muted">按组 / 模型 / 日限额与 TTL 隔离</span>
                </div>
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
                    aria-label="子 Key 名称"
                    value={skName}
                    onChange={(e) => setSkName(e.target.value)}
                    placeholder="名称（如 cursor-work）"
                    className="h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                  <input
                    aria-label="子 Key 日限额"
                    type="number"
                    min={0}
                    value={skLimit}
                    onChange={(e) => setSkLimit(e.target.value)}
                    placeholder="日限额（0=不限）"
                    className="h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                  <input
                    aria-label="子 Key 有效小时"
                    type="number"
                    min={0}
                    value={skTtl}
                    onChange={(e) => setSkTtl(e.target.value)}
                    placeholder="有效小时（0=永久）"
                    className="h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                  <input
                    aria-label="子 Key 允许组"
                    value={skGroups}
                    onChange={(e) => setSkGroups(e.target.value)}
                    placeholder="允许组（逗号分隔，空=全部）"
                    className="col-span-2 h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500 sm:col-span-1"
                  />
                  <input
                    aria-label="子 Key 允许模型通配"
                    value={skModels}
                    onChange={(e) => setSkModels(e.target.value)}
                    placeholder="允许模型通配（如 gpt-*,claude-*）"
                    className="col-span-2 h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                </div>
                <div className="flex justify-end">
                  <button type="button" className="btn-apple-primary" onClick={() => void createSubKey()}>
                    签发子 Key
                  </button>
                </div>
                {keysPhase === 'error' && subKeys.length === 0 && (
                  <ErrorState
                    title="子 Key 列表加载失败"
                    desc="网关没有返回子 Key 清单，可能是连接中断或入口密钥失效。"
                    onRetry={() => void loadKeys()}
                  />
                )}
                {keysPhase === 'loading' && subKeys.length === 0 && <LoadingState text="正在读取子 Key…" />}
                {subKeys.length > 0 && (
                  <div className="max-h-[190px] overflow-auto rounded-lg border border-hairline/70">
<table aria-label="子 Key 清单" className="w-full border-collapse text-[11.5px]">
                      <thead>
                        {/* §4.118：原来 4 个 <th> 只有 `bg-surface`、没有 sticky，
                            滚动区 max-h-[190px] 一滚表头就消失。补齐 `sticky top-0 z-10`。 */}
                        <tr className="border-b border-hairline/75 text-left text-[10.5px] text-muted">
                          <th className="sticky top-0 z-10 bg-surface px-2.5 py-1.5">名称 / 摘要</th>
                          <th className="sticky top-0 z-10 bg-surface px-2 py-1.5">今日/限额</th>
                          <th className="sticky top-0 z-10 bg-surface px-2 py-1.5">状态</th>
                          <th className="sticky top-0 z-10 bg-surface px-2 py-1.5 text-right">操作</th>
                        </tr>
                      </thead>
                      <tbody>
                        {subKeys.map((k) => (
                          <tr key={k.id} className="border-b border-hairline/40 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55">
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
                                <ArmButton
                                  label="删除子 Key"
                                  armedLabel="确认"
                                  className="btn-apple-ghost px-1 py-0.5 text-rose-500"
                                  icon={<Trash2 size={12} />}
                                  onConfirm={() => void removeSubKey(k.id)}
                                />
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
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
              <div className="flex items-center gap-2">
                <LockKeyhole size={14.5} className="text-emerald-500" />
                <h2 className="text-[14px] font-semibold text-ink">本地凭证保险库</h2>
              </div>
              <span className="text-[11.5px] text-muted">独立 vault.bin · 不写入共享配置</span>
            </div>
            <div className="divide-y divide-hairline/55 px-4">
              {vaultPhase === 'error' && (
                <ErrorState
                  title="保险库状态读取失败"
                  desc="拿不到 /api/vault 的返回，下面的条目数与后端信息可能是旧值。"
                  onRetry={() => void loadVault()}
                />
              )}
              {vaultPhase === 'loading' && <LoadingState text="正在读取保险库状态…" />}
              <div className="grid grid-cols-2 gap-x-4 py-3">
                <KvRow label="状态" value={<Pill tone={vault?.enabled ? 'ok' : 'neutral'}>{vault?.enabled ? '已启用' : '未启用'}</Pill>} />
                <KvRow label="条目数" value={fmtInt(vault?.count || 0)} />
                <KvRow label="加密后端" value={<span className="text-[11.5px]">{vaultBackendLabel}</span>} />
                <KvRow label="内存明文" value={vault?.cached ? <Pill tone="warn">已缓存</Pill> : <Pill tone="ok">未缓存</Pill>} />
              </div>
              <div className="space-y-2.5 py-3.5">
                <div className="flex items-baseline justify-between">
                  <span className="text-[13px] font-medium text-ink">写入加密条目</span>
                  <span className="text-[11px] text-muted">值只进密文，永不回显</span>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <input
                    aria-label="条目名"
                    value={vName}
                    onChange={(e) => setVName(e.target.value)}
                    list="rgVaultNames"
                    placeholder="条目名"
                    className="h-8 w-40 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                  <datalist id="rgVaultNames">
                    {vaultNames.map((n) => (
                      <option key={n.name} value={n.name}>
                        {n.desc}
                      </option>
                    ))}
                  </datalist>
                  <input
                    aria-label="待加密的值"
                    type="password"
                    value={vValue}
                    onChange={(e) => setVValue(e.target.value)}
                    placeholder="待加密的值"
                    className="h-8 min-w-[120px] flex-1 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                  />
                  <button
                    type="button"
                    className="btn-apple-primary shrink-0"
                    disabled={vBusy}
                    onClick={() => void saveVault()}
                  >
                    加密保存
                  </button>
                </div>
                {vaultNames.length > 0 && (
                  <div className="flex flex-wrap gap-1.5 pt-0.5">
                    {vaultNames.map((n) => (
                      <button
                        key={n.name}
                        type="button"
                        title={n.desc}
                        className="rg-hit24 btn-apple-ghost px-1.5 py-0.5 font-mono text-[10.5px] text-muted"
                        onClick={() => setVName(n.name)}
                      >
                        {n.name}
                      </button>
                    ))}
                  </div>
                )}
                {vault && vault.names.length > 0 && (
                  <div className="flex flex-wrap items-center gap-1.5 pt-1">
                    {vault.names.map((n) => (
                      <span
                        key={n}
                        className="inline-flex items-center gap-1 rounded-md border border-hairline/70 bg-elevated/60 px-1.5 py-0.5 font-mono text-[10.5px] text-ink"
                      >
                        {n}
                        <ArmButton
                          label="删除该条目"
                          armedLabel="确认"
                          className="px-0.5 text-rose-500"
                          icon={<Trash2 size={10.5} />}
                          onConfirm={() => void removeVault(n)}
                        />
                      </span>
                    ))}
                  </div>
                )}
                <div className="flex items-center justify-between gap-2 pt-0.5">
                  <span className="block max-w-[280px] truncate font-mono text-[10.5px] text-muted" title={vault?.path}>
                    {vault?.path || 'vault.bin'}
                  </span>
                  <ArmButton
                    label="清空内存明文"
                    armedLabel="确认清空"
                    className="btn-apple-secondary shrink-0 whitespace-nowrap px-2.5 py-1 text-[11.5px]"
                    onConfirm={() => void lockVault()}
                  />
                </div>
              </div>
            </div>
          </div>

        </div>

        {/* Right Column: 调度与运维 + 多协议联合诊断 */}
        <div className="space-y-4">
          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-hairline/70 px-4 py-3">
              <h2 className="text-[14px] font-semibold text-ink">调度策略、运维与内核</h2>
              <span className="text-[11.5px] text-muted">全局路由偏好 · 冷却重置 · 运行状态</span>
            </div>
            <div className="divide-y divide-hairline/55 px-4">
              <div className="flex items-center justify-between gap-3 py-3">
                <div>
                  <div className="text-[13px] font-medium text-ink">均衡方式</div>
                  <div className="text-[11.5px] text-muted">同模型均衡按模型统计路由 · 不分模型全池均摊</div>
                </div>
                <SegmentedControl
                  ariaLabel="均衡方式"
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
                  ariaLabel="账号池范围"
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
                <AppleSwitch
                  label="通配兜底"
                  checked={!!s?.wildcard_fallback}
                  onChange={(v) => void toggleWildcard(v)}
                />
              </div>
              <div className="space-y-2.5 py-3">
                <div className="flex flex-wrap gap-2">
                  <ArmButton
                    label="全部换新出口"
                    armedLabel="确认全部换新"
                    className="btn-apple-secondary"
                    onConfirm={() => onAction('rebind')}
                  />
                  <ArmButton
                    label="重置冷却与黑名单"
                    armedLabel="确认重置"
                    className="btn-apple-secondary"
                    onConfirm={() => onAction('recheck')}
                  />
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
                  {isTauri() && (
                    <button
                      type="button"
                      className="btn-apple-secondary"
                      onClick={() => {
                        void (async () => {
                          try {
                            const ok = await switchConfigFile();
                            if (ok) onToast('正在切换到所选配置，应用即将重启…');
                          } catch (e: any) {
                            onToast(e?.message || String(e), 'bad');
                          }
                        })();
                      }}
                    >
                      <FolderOpen size={13.5} /> 导入现有配置
                    </button>
                  )}
                </div>
                <div className="grid grid-cols-2 gap-x-4 pt-1 text-[12px]">
                  <KvRow label="引擎 / 版本" value={<span className="font-mono">Rust {APP_VERSION_LABEL}</span>} />
                  <KvRow label="运行时长" value={fmtDur(stats?.uptime_ms)} />
                  <KvRow label="监听地址" value={<span className="font-mono">{s?.listen || '—'}</span>} />
                  <KvRow
                    label="入口鉴权"
                    value={s?.entry_key_set ? <Pill tone="ok">已启用</Pill> : <Pill tone="warn">未设置</Pill>}
                  />
                </div>
                {cfgPath && (
                  <div className="pt-1 text-[11.5px] text-muted">
                    <span className="mr-1.5">配置文件</span>
                    <span className="break-all font-mono text-ink/85">{cfgPath}</span>
                  </div>
                )}
              </div>
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-hairline/70 px-4 py-3">
              <h2 className="text-[14px] font-semibold text-ink">多协议联合诊断与能力快照</h2>
              <span className="text-[11.5px] text-muted">一处打通 5 协议测试与热模型补测</span>
            </div>
            <div className="divide-y divide-hairline/55 px-4">
              <div className="space-y-2.5 py-3.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <SegmentedControl
                    ariaLabel="诊断协议"
                    value={testWire}
                    onChange={(v) => setTestWire(v as typeof testWire)}
                    options={[
                      { value: 'chat', label: 'Chat' },
                      { value: 'responses', label: 'Responses' },
                      { value: 'anthropic', label: 'Anthropic' },
                      { value: 'gemini', label: 'Gemini' },
                      { value: 'completions', label: 'Legacy' },
                    ]}
                  />
                  <div className="flex items-center gap-1.5">
                    <input
                      aria-label="测试模型名"
                      value={testModel}
                      onChange={(e) => setTestModel(e.target.value)}
                      onKeyDown={(e) => e.key === 'Enter' && void runTest()}
                      placeholder="模型名"
                      className="h-8 w-40 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
                    />
                    <button
                      type="button"
                      className="btn-apple-primary"
                      disabled={testing}
                      onClick={() => void runTest()}
                    >
                      {testing ? '测试中…' : '发送测试'}
                    </button>
                  </div>
                </div>
                {testMeta && (
                  <div className="flex flex-wrap items-center gap-1.5 text-[12px] text-muted">
                    <Pill tone={testMeta.ok ? 'ok' : 'bad'}>{testMeta.status}</Pill>
                    {testMeta.wire && <Pill tone="info">{testMeta.wire}</Pill>}
                    {testMeta.ms != null && <span className="font-mono">{fmtMs(testMeta.ms)}</span>}
                    {testMeta.gid && (
                      <span>
                        · {testMeta.gid} / {testMeta.account}
                      </span>
                    )}
                  </div>
                )}
                {testOut && (
                  <pre className="max-h-[180px] overflow-auto whitespace-pre-wrap break-all rounded-xl border border-hairline bg-elevated/75 p-3 font-mono text-[11.5px] text-ink">
                    {testOut}
                  </pre>
                )}
              </div>

              <div className="space-y-2 py-3.5">
                {capsPhase === 'error' && (
                  <ErrorState
                    title="能力快照读取失败"
                    desc="无法读取 /api/caps，补测进度与快照数量暂不可用。"
                    onRetry={() => void loadCaps()}
                  />
                )}
                {capsPhase === 'loading' && <LoadingState text="正在读取能力快照…" />}
                <KvRow
                  label="快照目录"
                  value={
                    <span className="block max-w-[260px] truncate font-mono text-[11.5px]" title={caps?.dir}>
                      {caps?.dir || '—'}
                    </span>
                  }
                />
                <div className="grid grid-cols-2 gap-x-4">
                  <KvRow label="已测模型" value={fmtInt(caps?.snapshots || 0)} />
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
                </div>
                <div className="flex items-center justify-between gap-2 pt-1">
                  <div>
                    <div className="text-[12.5px] font-medium text-ink">按需模型补测</div>
                    <div className="text-[11px] text-muted">向支持站点发起真实探测（缓存 {Math.round((caps?.ttl_secs || 0) / 3600)}h）</div>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <input
                      aria-label="补测模型名"
                      value={kModel}
                      onChange={(e) => setKModel(e.target.value)}
                      list="rgHotModels"
                      placeholder="gpt-5.6-terra"
                      className="h-8 w-40 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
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
                <p className="text-[11.5px] text-muted">{kHint}</p>
              </div>
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            {/* §4.207：`aria-expanded` 和 `aria-controls` 是一对，只写前者等于
                告诉读屏器「我展开了」却不说是哪个区域展开的。首页那两处面板
                （FxPicker / ModuleManage，见 Overview.tsx）是 expanded + controls +
                id + role 四件齐全的，设置页这两张折叠卡却只做了第一件 —— 同一类
                交互两套 ARIA 完备度，读屏器给出的结构信息也就不一样。
                这里补上引用关系；能不能聚焦到收起的内容里仍由 §4.206 的 `inert`
                负责（`aria-controls` 只建立引用，不改变可访问性树）。 */}
            <button
              type="button"
              onClick={() => setEpsOpen((v) => !v)}
              aria-expanded={epsOpen}
              aria-controls="rg-eps-list"
              className="rg-no-press flex w-full items-center gap-2 px-4 py-3 text-left transition-colors duration-150 hover:bg-elevated/45"
            >
              <span role="heading" aria-level={3} className="shrink-0 text-[14px] font-semibold text-ink">
                接口清单
              </span>
              <span className="min-w-0 flex-1 truncate text-[11.5px] text-muted">
                五协议融合兼容端点（新增站点请至「接入站点」页）
              </span>
              <span className="shrink-0 text-[11px] tabular-nums text-muted">{endpoints.length} 个</span>
              <ChevronDown
                size={14}
                className={'shrink-0 text-muted transition-transform duration-200 ' + (epsOpen ? 'rotate-180' : '')}
              />
            </button>
            {/* 折叠体：grid-template-rows 0fr→1fr 是展开/收起唯一能拿到真实高度的做法，
                200ms 与弹层/页面同档；减少动效时全局 0.001ms 规则会把它压平。 */}
            <div
              id="rg-eps-list"
              className={
                'grid transition-[grid-template-rows] duration-200 ease-out ' +
                (epsOpen ? 'grid-rows-[1fr]' : 'grid-rows-[0fr]')
              }
            >
              {/* §4.206：`inert` 在收起态才挂上。
                  这里 `grid-rows-[0fr]` 只把行高收成 0，子内容仍然在文档流里，
                  于是那 9 个「复制接口路径 …」按钮照样留在 Tab 序列里 —— 实测收起态
                  逐个 focus() 全部成功，第一个按钮的 top 是 2863（远在视口之外：
                  视线不动，焦点却已经跳过整页）。`aria-expanded` 只声明状态，
                  不会把内容从可访问性树和焦点序列里摘掉。
                  用展开表达式而不是 `inert={false}`：React 18 会把未知布尔属性
                  序列化成字符串，展开则只在收起时真正写出 `inert=""`。
                  落盘后实测收起态 focus() 全部失败、展开态恢复正常。 */}
              <div className="overflow-hidden" {...(epsOpen ? {} : { inert: '' })}>
                <div className="divide-y divide-hairline/55 border-t border-hairline/70 px-4">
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
                      {/* §4.150：这两列的主次被写反了。原来是 code 拿 `flex-1`（basis 0），
                          说明文字 `shrink-0`（basis auto）—— 说明越长，越先把 code 挤成
                          「/v1/chat/…」。1340 宽下 9 条路径有 3 条被省略号吃掉（最长那条
                          可用 162px / 需要 244px）。现在反过来：code 走 flex 默认
                          （basis auto，按内容拿宽度，只在整行实在放不下时才 shrink + 省略），
                          说明拿 `flex-1`（basis 0，吃掉所有剩余宽度并自己省略）。
                          结果：路径优先完整，说明短就打点，两者都放不下时路径才打点。 */}
                      <code className="min-w-0 shrink truncate font-mono text-[12px] text-ink">{ep.p}</code>
                      {/* 说明被截断时用 title 兜底：路径完整优先，说明只是注解，
                          截了要能在悬停时看全（1340 宽下 9 条里有 3 条说明会打点）。 */}
                      <span className="min-w-0 flex-1 truncate text-right text-[11.5px] text-muted" title={ep.h}>{ep.h}</span>
                      <button
                        type="button"
                        className="btn-apple-ghost h-6 w-6 p-0"
                        onClick={() => copyTxt(ep.p, '接口路径')}
                        title="复制路径"
                        /* §4.195：这排 9 个图标按钮原本共用 `title="复制路径"`，而 title
                           同时是可访问名的兜底 —— 读屏器的按钮列表里于是出现 9 个一模一样
                           的「复制路径 按钮」，逐条听下来分不出复制的是哪条端点（与 §4.194
                           同族）。可访问名补上方法与路径就唯一了；title 留给鼠标 tooltip。
                           路径本身偏长（`/v1beta/models/:model:generateContent` 有 38 字符），
                           但这里是逐个按钮朗读，宁长勿糊。 */
                        aria-label={`复制接口路径 ${ep.m} ${ep.p}`}
                      >
                        <Copy size={13} />
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* §4.102：高级系统面板（弹性路由 / Bun 中间件 / HTTPS-MITM / 存储瘦身 / 多通道告警）
          一直是设置页最长的一段（1340 宽下 1162px），但日常几乎不动它 ——
          默认收起，标题行给出一句话说明与条数。 */}
      <div className="apple-card overflow-hidden">
        <button
          type="button"
          onClick={() => {
            setAdvMounted((m) => m || !advOpen);
            setAdvOpen((v) => !v);
          }}
          aria-expanded={advOpen}
          aria-controls="rg-adv-panel"
          className="rg-no-press flex w-full items-center gap-2 px-4 py-3 text-left transition-colors duration-150 hover:bg-elevated/45"
        >
          <SlidersHorizontal size={14.5} className="shrink-0 text-violet-500" />
          <span className="shrink-0 text-[14px] font-semibold text-ink">高级系统面板</span>
          {/* §4.176：原文案 510px，871 主窗下这一行只剩 391px，被截 119px（「改完立刻生效，
              日常无需进入」整句消失）。收成 300px 后零截断，且信息项一个没少。 */}
          <span className="min-w-0 flex-1 truncate text-[11.5px] text-muted">
            弹性路由 · Bun 中间件 · HTTPS/MITM · 存储瘦身 · 告警
          </span>
          <span className="shrink-0 text-[11px] tabular-nums text-muted">6 组</span>
          <ChevronDown
            size={14}
            className={'shrink-0 text-muted transition-transform duration-200 ' + (advOpen ? 'rotate-180' : '')}
          />
        </button>
        <div
          id="rg-adv-panel"
          className={
            'grid transition-[grid-template-rows] duration-200 ease-out ' +
            (advOpen ? 'grid-rows-[1fr]' : 'grid-rows-[0fr]')
          }
        >
          {/* §4.206：与上面「接口清单」同一条修法。这一块的子内容默认还没挂载
              （`advMounted` 初始 false），所以收起态本来就量到 0 个可聚焦元素；
              一旦用户点开过一次再收起，`advMounted` 保持 true、内容留在 DOM 里，
              从那一刻起收起的 6 组面板就会重新回到 Tab 序列。加 inert 是为了
              「展开过再收起」这个更常见的路径，而不是首屏。 */}
          <div className="overflow-hidden" {...(advOpen ? {} : { inert: '' })}>
            <div className="border-t border-hairline/70 p-4">
              {advMounted && <SystemAdvancedSettingsCard onToast={onToast} onAskKey={onAskKey} />}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
