import { useCallback, useEffect, useState } from 'react';
import { Copy } from 'lucide-react';
import { api, getEntryKey, post, setEntryKey } from '../lib/api';
import { fmtDur, fmtInt, fmtMs } from '../lib/format';
import type { CapsStateResponse, StatsResponse } from '../types';
import { AppleSwitch, KvRow, Pill, SegmentedControl } from '../components/Controls';

export function SettingsPage({
  stats,
  onReloadStats,
  onToast,
  onAskKey,
  onAction,
}: {
  stats: StatsResponse | null;
  onReloadStats: () => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
  onAction: (act: 'reload' | 'rebind' | 'recheck') => void;
}) {
  const [keyInput, setKeyInput] = useState(getEntryKey());
  const [showKey, setShowKey] = useState(false);

  const [testModel, setTestModel] = useState('glm-flash');
  const [testMeta, setTestMeta] = useState<{ ok: boolean; status: string | number; ms?: number; gid?: string; account?: string } | null>(null);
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
      onToast('请先设置入口密钥', 'warn');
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

  const runTest = async () => {
    const model = testModel.trim();
    if (!model) return;
    setTesting(true);
    setTestOut('');
    try {
      const r = await post<any>('/api/test', { model, prompt: 'ping' });
      setTestMeta({ ok: !!r.ok, status: r.status || (r.ok ? 200 : '失败'), ms: r.ms, gid: r.gid, account: r.account });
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
      onToast((r.available || 0) > 0 ? `${model}：${r.available} 家可用` : `${model}：全池不可用`, (r.available || 0) > 0 ? 'ok' : 'bad');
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
    { m: 'POST', p: '/v1/chat/completions', h: '全局对话' },
    { m: 'POST', p: '/v1/responses', h: 'Responses API' },
    { m: 'GET', p: '/v1/models', h: '模型清单' },
    { m: 'POST', p: '/<站点路径>/v1/chat/completions', h: '定点站点' },
    { m: 'GET', p: '/api/stats', h: '控制台数据' },
  ];

  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-[20px] font-bold tracking-tight">设置与自检</h1>
        <p className="text-[12px] text-[#86868B]">路由策略、接口清单与真实连通性测试</p>
      </div>

      <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-2">
        {/* Left Column */}
        <div className="space-y-4">
          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
              <h3 className="text-[14px] font-semibold">路由与鉴权</h3>
              <span className="text-[11.5px] text-[#86868B]">全局调度策略与入口密钥</span>
            </div>
            <div className="divide-y divide-black/[0.05] px-4 dark:divide-white/[0.06]">
              <div className="flex items-center justify-between gap-3 py-3">
                <div>
                  <div className="text-[13px] font-medium">账号池范围</div>
                  <div className="text-[11.5px] text-[#86868B]">快速模式仅选快速站，慢速才回退慢速站</div>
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
                  <div className="text-[13px] font-medium">通配兜底</div>
                  <div className="text-[11.5px] text-[#86868B]">未声明在站点清单中的模型也尝试透传下游</div>
                </div>
                <AppleSwitch checked={!!s?.wildcard_fallback} onChange={(v) => void toggleWildcard(v)} />
              </div>
              <div className="flex items-center justify-between gap-3 py-3">
                <div className="shrink-0">
                  <div className="text-[13px] font-medium">入口密钥</div>
                  <div className="text-[11.5px] text-[#86868B]">客户端请求需携带的 Bearer Token</div>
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
                    className="h-8 w-full max-w-[200px] rounded-[8px] border border-black/[0.1] bg-black/[0.03] px-2.5 font-mono text-[12px] outline-none focus:border-[#007AFF] dark:border-white/[0.12] dark:bg-white/[0.06]"
                  />
                  <button
                    type="button"
                    className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
                    onClick={() => setShowKey((v) => !v)}
                  >
                    {showKey ? '隐藏' : '显示'}
                  </button>
                  <button
                    type="button"
                    className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
                    onClick={() => copyTxt(keyInput.trim(), '入口密钥')}
                  >
                    复制
                  </button>
                </div>
              </div>
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
              <h3 className="text-[14px] font-semibold">接口清单</h3>
              <span className="text-[11.5px] text-[#86868B]">OpenAI 协议兼容端点</span>
            </div>
            <div className="divide-y divide-black/[0.05] px-4 dark:divide-white/[0.06]">
              {endpoints.map((ep) => (
                <div key={ep.p} className="flex items-center gap-2.5 py-2.5 text-[12.5px]">
                  <span
                    className={`w-11 shrink-0 rounded-md py-0.5 text-center text-[10.5px] font-bold ${
                      ep.m === 'POST'
                        ? 'bg-[#007AFF]/[0.12] text-[#007AFF] dark:bg-[#0A84FF]/20 dark:text-[#0A84FF]'
                        : 'bg-black/[0.06] text-[#515154] dark:bg-white/[0.1] dark:text-[#AEAEB2]'
                    }`}
                  >
                    {ep.m}
                  </span>
                  <code className="min-w-0 flex-1 truncate font-mono text-[12px]">{ep.p}</code>
                  <span className="shrink-0 text-[11.5px] text-[#86868B]">{ep.h}</span>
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
            <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
              <h3 className="text-[14px] font-semibold">内核信息</h3>
              <span className="text-[11.5px] text-[#86868B]">运行环境与进程指标</span>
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
            <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
              <h3 className="text-[14px] font-semibold">连通性自检</h3>
              <span className="text-[11.5px] text-[#86868B]">发起真实对话请求，观测实际落点账号</span>
            </div>
            <div className="p-4">
              <div className="flex items-center justify-between gap-3">
                <div>
                  <div className="text-[13px] font-medium">测试模型名</div>
                  <div className="text-[11.5px] text-[#86868B]">经由调度核心真实转发</div>
                </div>
                <input
                  value={testModel}
                  onChange={(e) => setTestModel(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && void runTest()}
                  className="h-8 w-52 rounded-[8px] border border-black/[0.1] bg-black/[0.03] px-2.5 font-mono text-[12.5px] outline-none focus:border-[#007AFF] dark:border-white/[0.12] dark:bg-white/[0.06]"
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
                  <span className="flex items-center gap-1.5 text-[12px] text-[#86868B]">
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
                <pre className="mt-3 max-h-[220px] overflow-auto whitespace-pre-wrap break-all rounded-xl border border-black/[0.07] bg-black/[0.03] p-3 font-mono text-[11.5px] dark:border-white/[0.08] dark:bg-white/[0.04]">
                  {testOut}
                </pre>
              )}
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
              <h3 className="text-[14px] font-semibold">系统维护</h3>
              <span className="text-[11.5px] text-[#86868B]">上游恢复或代理波动时使用</span>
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
              </div>
              <p className="mt-2.5 text-[11.5px] leading-relaxed text-[#86868B]">
                换出口：长连后若被上游限流，重绑出口往往比重试更有效。重置：站点补额或恢复服务后，清理遗留冷却与黑名单标记。
              </p>
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
              <h3 className="text-[14px] font-semibold">新增上游站点</h3>
              <span className="text-[11.5px] text-[#86868B]">自动备份后热写入配置</span>
            </div>
            <div className="divide-y divide-black/[0.05] px-4 dark:divide-white/[0.06]">
              {[
                { label: '组 ID', sub: '配置中的唯一键名', val: nId, set: setNId, ph: 'my_site_com' },
                { label: '入口路径', sub: '留空自动取 /组ID', val: nPath, set: setNPath, ph: '/my-site' },
                { label: 'Base URL', sub: '如 https://api.example.com/v1', val: nBase, set: setNBase, ph: 'https://api.example.com/v1' },
              ].map((f) => (
                <div key={f.label} className="flex items-center justify-between gap-3 py-2.5">
                  <div>
                    <div className="text-[12.5px] font-medium">{f.label}</div>
                    <div className="text-[11px] text-[#86868B]">{f.sub}</div>
                  </div>
                  <input
                    value={f.val}
                    onChange={(e) => f.set(e.target.value)}
                    placeholder={f.ph}
                    className="h-8 w-52 rounded-[8px] border border-black/[0.1] bg-black/[0.03] px-2.5 font-mono text-[12px] outline-none focus:border-[#007AFF] dark:border-white/[0.12] dark:bg-white/[0.06]"
                  />
                </div>
              ))}
              <div className="flex items-center justify-between gap-3 py-2.5">
                <div>
                  <div className="text-[12.5px] font-medium">站点层级</div>
                  <div className="text-[11px] text-[#86868B]">快速站享有最高调度权重</div>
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
                    <div className="text-[12.5px] font-medium">{f.label}</div>
                    <div className="text-[11px] text-[#86868B]">{f.sub}</div>
                  </div>
                  <input
                    value={f.val}
                    onChange={(e) => f.set(e.target.value)}
                    placeholder={f.ph}
                    className="h-8 w-52 rounded-[8px] border border-black/[0.1] bg-black/[0.03] px-2.5 font-mono text-[12px] outline-none focus:border-[#007AFF] dark:border-white/[0.12] dark:bg-white/[0.06]"
                  />
                </div>
              ))}
            </div>
            <div className="flex items-center gap-3 border-t border-black/[0.05] px-4 py-3 dark:border-white/[0.06]">
              <button type="button" className="btn-apple-primary" onClick={() => void addGroup()}>
                添加站点
              </button>
              <span className="text-[11.5px] text-[#86868B]">{nHint}</span>
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
              <h3 className="text-[14px] font-semibold">能力快照</h3>
              <span className="text-[11.5px] text-[#86868B]">实测验证各站真实出字模型</span>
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
                    <Pill tone="warn">
                      {(caps?.hot || []).filter((x) => x.needs_probe).length} 个
                    </Pill>
                  ) : (
                    <Pill tone="ok">全部已覆盖</Pill>
                  )
                }
              />
              <div className="mt-3 flex items-center justify-between gap-2 border-t border-black/[0.05] pt-3 dark:border-white/[0.06]">
                <div>
                  <div className="text-[12.5px] font-medium">按需补测</div>
                  <div className="text-[11px] text-[#86868B]">向支持站点发起真实探测</div>
                </div>
                <div className="flex items-center gap-1.5">
                  <input
                    value={kModel}
                    onChange={(e) => setKModel(e.target.value)}
                    list="rgHotModels"
                    placeholder="gpt-5.6-terra"
                    className="h-8 w-44 rounded-[8px] border border-black/[0.1] bg-black/[0.03] px-2.5 font-mono text-[12px] outline-none focus:border-[#007AFF] dark:border-white/[0.12] dark:bg-white/[0.06]"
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
              <p className="mt-2 text-[11.5px] text-[#86868B]">{kHint}</p>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
