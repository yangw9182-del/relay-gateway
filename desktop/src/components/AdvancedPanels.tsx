import { useCallback, useEffect, useState } from 'react';
import {
  Activity,
  Bell,
  Bot,
  Cpu,
  Globe,
  HardDrive,
  KeyRound,
  RefreshCw,
  ShieldCheck,
  Terminal,
  Zap,
} from 'lucide-react';
import { api, openExternalUrl, post } from '../lib/api';
import { fmtCompact } from '../lib/format';
import { APP_VERSION } from '../lib/version';
import { AppleCheckbox, AppleSwitch, Pill } from './Controls';
import { ArmButton, SlideToConfirm } from './Interactions';
import { Num } from './overview/CountUp';

type ToastFn = (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;

export function SubscriptionsExtrasPanel({
  providers,
  onToast,
  onAskKey,
  onRefresh,
}: {
  providers: Array<{ id: string; name: string; accounts: Array<{ id: string; label: string }> }>;
  onToast: ToastFn;
  onAskKey: () => void;
  onRefresh: () => void;
}) {
  const [ides, setIdes] = useState<any[]>([]);
  const [probeProv, setProbeProv] = useState('workbuddy');
  const [probeModel, setProbeModel] = useState('glm-4.7');
  const [probeOut, setProbeOut] = useState('');
  const [jwtTxt, setJwtTxt] = useState('');
  const [jwtRes, setJwtRes] = useState('');
  const [ccUri, setCcUri] = useState('');
  const [doubaoCookie, setDoubaoCookie] = useState('');
  const [swIde, setSwIde] = useState('trae');
  const [swProv, setSwProv] = useState('trae');
  const [swAcct, setSwAcct] = useState('');
  const [ccParseTxt, setCcParseTxt] = useState('');
  const [batchTxt, setBatchTxt] = useState('');
  const [showBatch, setShowBatch] = useState(false);

  const loadIdes = useCallback(async () => {
    try {
      const r = await api<{ ides: any[] }>('/api/switcher/ides');
      setIdes(r.ides || []);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    void loadIdes();
  }, [loadIdes]);

  const errToast = (e: any) => {
    const msg = String(e?.message || '操作失败');
    if (msg.includes('401')) onAskKey();
    onToast(msg, 'bad');
  };

  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <div className="apple-card space-y-3 p-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2 font-semibold text-ink">
            <ShieldCheck size={15} className="text-sky-500" />
            <span>IDE 一键切号 & 6 层设备重置 / ccswitch://（B5）</span>
          </div>
          {/* §4.105：纯图标按钮，原来只有 30x22 且没有可访问名 ——
              屏幕阅读器读不出它是做什么的，热区也小于 24。统一到 24x24 并补 title/aria-label。 */}
          <button
            type="button"
            title="刷新 IDE 列表"
            aria-label="刷新 IDE 列表"
            className="btn-apple-secondary h-6 w-6 p-0"
            onClick={() => void loadIdes()}
          >
            <RefreshCw size={12} />
          </button>
        </div>
        <div className="space-y-1.5 text-[12px]">
          {ides.map((it) => (
            <div key={it.ide} className="flex items-center justify-between rounded-lg border border-hairline/60 px-2.5 py-1.5">
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="font-semibold text-ink">{it.ide}</span>
                  <Pill tone={it.exists ? 'ok' : 'neutral'}>{it.exists ? '已安装' : '未发现'}</Pill>
                </div>
                <div className="truncate font-mono text-[10.5px] text-muted">
                  machineid: {it.current_machine_id || '—'}
                </div>
              </div>
              <div className="flex items-center gap-1.5">
                <ArmButton
                  label="重置设备 ID"
                  armedLabel="确认重置"
                  disabled={!it.exists}
                  className="btn-apple-secondary px-2 py-1 text-[11px]"
                  onConfirm={async () => {
                    try {
                      await post('/api/switcher/reset-device', { ide: it.ide, include_registry: true });
                      onToast(`${it.ide} 6 层设备指纹已重置`);
                      void loadIdes();
                    } catch (e) {
                      errToast(e);
                    }
                  }}
                />
              </div>
            </div>
          ))}
        </div>
        <div className="grid grid-cols-3 gap-1.5 pt-1 text-[11.5px]">
          <select
            value={swIde}
            onChange={(e) => setSwIde(e.target.value)}
            aria-label="选择 IDE"
            className="h-7 rounded-[10px] border border-hairline bg-elevated px-2 text-ink"
          >
            {['trae', 'cursor', 'kiro', 'windsurf', 'antigravity'].map((k) => (
              <option key={k} value={k}>
                IDE: {k}
              </option>
            ))}
          </select>
          <select
            value={swProv}
            onChange={(e) => {
              setSwProv(e.target.value);
              setSwAcct('');
            }}
            aria-label="选择号池"
            className="h-7 rounded-[10px] border border-hairline bg-elevated px-2 text-ink"
          >
            {providers.map((p) => (
              <option key={p.id} value={p.id}>
                池: {p.id}
              </option>
            ))}
          </select>
          <select
            value={swAcct}
            onChange={(e) => setSwAcct(e.target.value)}
            aria-label="选择账号"
            className="h-7 rounded-[10px] border border-hairline bg-elevated px-2 text-ink"
          >
            <option value="">选号切换…</option>
            {(providers.find((p) => p.id === swProv)?.accounts || []).map((a) => (
              <option key={a.id} value={a.id}>
                {a.label}
              </option>
            ))}
          </select>
        </div>
        <div className="flex flex-wrap gap-2 pt-1 text-[11.5px]">
          <button
            type="button"
            disabled={!swAcct}
            className="btn-apple-primary px-2.5 py-1"
            onClick={async () => {
              try {
                await post('/api/switcher/switch', { ide: swIde, provider: swProv, account_id: swAcct });
                onToast(`已将 ${swIde} 切号并刷新凭证`);
                void loadIdes();
              } catch (e) {
                errToast(e);
              }
            }}
          >
            一键注入切号
          </button>
          <button
            type="button"
            className="btn-apple-secondary px-2.5 py-1"
            onClick={async () => {
              try {
                const r = await api<{ uri: string }>('/api/switcher/ccswitch');
                setCcUri(r.uri);
                onToast('已生成 ccswitch:// 深链');
              } catch (e) {
                errToast(e);
              }
            }}
          >
            导出 ccswitch://
          </button>
          <button
            type="button"
            className="btn-apple-secondary px-2.5 py-1"
            onClick={async () => {
              try {
                const r = await api<any>('/api/subs/export');
                await navigator.clipboard.writeText(JSON.stringify(r, null, 2));
                onToast('订阅账号快照 JSON 已复制到剪贴板');
              } catch (e) {
                errToast(e);
              }
            }}
          >
            导出订阅快照 (B7)
          </button>
          <button
            type="button"
            className="btn-apple-secondary px-2.5 py-1"
            onClick={() => setShowBatch((v) => !v)}
          >
            {showBatch ? '收起导入' : '导入 ccswitch:// / 快照'}
          </button>
        </div>
        {ccUri && (
          <input
            aria-label="ccswitch 深链回显"
            readOnly
            value={ccUri}
            className="h-7 w-full rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-[10.5px] text-muted"
          />
        )}
        {showBatch && (
          <div className="space-y-1.5 rounded-lg border border-hairline/60 p-2 text-[11.5px]">
            <div className="flex gap-1.5">
              <input
                aria-label="粘贴 ccswitch 深链"
                value={ccParseTxt}
                onChange={(e) => setCcParseTxt(e.target.value)}
                placeholder="粘贴 ccswitch:// 深链解析…"
                className="h-7 flex-1 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-ink"
              />
              <button
                type="button"
                className="btn-apple-secondary px-2"
                onClick={async () => {
                  try {
                    const r = await post<any>('/api/switcher/ccswitch', { uri: ccParseTxt });
                    setProbeOut(JSON.stringify(r.payload, null, 2));
                    onToast('ccswitch:// 解析成功');
                  } catch (e) {
                    errToast(e);
                  }
                }}
              >
                解析深链
              </button>
            </div>
            <div className="flex gap-1.5">
              <textarea
                aria-label="批量导入 SubStoreFile JSON"
                rows={2}
                value={batchTxt}
                onChange={(e) => setBatchTxt(e.target.value)}
                placeholder="粘贴 /api/subs/export 导出的 SubStoreFile JSON 批量导入…"
                className="flex-1 rounded-[10px] border border-hairline bg-elevated p-1.5 font-mono text-[10.5px] text-ink"
              />
              <button
                type="button"
                className="btn-apple-secondary px-2"
                onClick={async () => {
                  try {
                    const payload = JSON.parse(batchTxt);
                    const r = await post<{ imported: number }>('/api/subs/import-batch', payload);
                    onToast(`已批量导入 ${r.imported || 0} 个订阅账号`);
                    setBatchTxt('');
                    onRefresh();
                  } catch (e) {
                    errToast(e);
                  }
                }}
              >
                批量导入
              </button>
            </div>
          </div>
        )}
      </div>

      <div className="apple-card space-y-3 p-4">
        <div className="flex items-center gap-2 font-semibold text-ink">
          <KeyRound size={15} className="text-amber-500" />
          <span>11128 风控探测 · JWT 检视 · 豆包 Cookie 查账</span>
        </div>
        <div className="flex gap-2 text-[12px]">
          <select
            value={probeProv}
            onChange={(e) => setProbeProv(e.target.value)}
            aria-label="探测站点"
            className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 text-ink"
          >
            {providers.map((p) => (
              <option key={p.id} value={p.id}>
                {p.id}
              </option>
            ))}
          </select>
          <input
            aria-label="探测模型名"
            value={probeModel}
            onChange={(e) => setProbeModel(e.target.value)}
            className="h-8 min-w-0 flex-1 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-ink"
          />
          <button
            type="button"
            className="btn-apple-primary px-3 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<any>(`/api/subs/${probeProv}/probe-11128`, { model: probeModel });
                setProbeOut(JSON.stringify(r, null, 2));
                onToast('11128 两步探测完成');
              } catch (e) {
                errToast(e);
              }
            }}
          >
            11128 探测
          </button>
        </div>
        {probeOut && (
          <pre className="max-h-24 overflow-auto rounded-lg bg-elevated p-2 font-mono text-[10.5px] text-ink">{probeOut}</pre>
        )}
        <div className="flex gap-2 text-[12px]">
          <input
            aria-label="JWT 令牌"
            value={jwtTxt}
            onChange={(e) => setJwtTxt(e.target.value)}
            placeholder="粘贴 JWT 令牌解析 Claims / 过期时间…"
            className="h-8 min-w-0 flex-1 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-ink"
          />
          <button
            type="button"
            className="btn-apple-secondary px-2.5 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<any>('/api/subs/decode-jwt', { token: jwtTxt });
                setJwtRes(JSON.stringify(r.jwt, null, 2));
              } catch (e) {
                errToast(e);
              }
            }}
          >
            JWT 解析
          </button>
        </div>
        {jwtRes && (
          <pre className="max-h-24 overflow-auto rounded-lg bg-elevated p-2 font-mono text-[10.5px] text-ink">{jwtRes}</pre>
        )}
        <div className="flex gap-2 text-[12px]">
          <input
            aria-label="豆包 Cookie"
            value={doubaoCookie}
            onChange={(e) => setDoubaoCookie(e.target.value)}
            placeholder="豆包 Cookie (sessionid=...; sid_guard=...)"
            className="h-8 min-w-0 flex-1 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-ink"
          />
          <button
            type="button"
            className="btn-apple-secondary px-2.5 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<any>('/api/subs/doubao/quota', { cookie: doubaoCookie });
                onToast(`豆包额度返回成功`);
                setProbeOut(JSON.stringify(r.data, null, 2));
              } catch (e) {
                errToast(e);
              }
            }}
          >
            查额度
          </button>
          <button
            type="button"
            className="btn-apple-secondary px-2.5 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<any>('/api/subs/doubao/checkin', { cookie: doubaoCookie });
                onToast(`豆包签到执行完成`);
                setProbeOut(JSON.stringify(r.data, null, 2));
                onRefresh();
              } catch (e) {
                errToast(e);
              }
            }}
          >
            豆包签到
          </button>
        </div>
      </div>
    </div>
  );
}

export function LocalProxyForwardCard({ onToast, onAskKey }: { onToast: ToastFn; onAskKey: () => void }) {
  const [st, setSt] = useState<any>(null);
  const [bind, setBind] = useState('127.0.0.1:8890');
  const [exe, setExe] = useState('');

  const load = useCallback(async () => {
    try {
      const r = await api<any>('/api/proxy/forward');
      setSt(r);
      if (r.bind) setBind(r.bind);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <div className="apple-card space-y-3 p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Globe size={15} className="text-sky-500" />
          <div>
            <div className="font-semibold text-ink">本地统一混合代理口 HTTP + SOCKS5（P1）</div>
            <div className="text-[11.5px] text-muted">
              关闭状态 0 监听 0 缓冲；开启后绑定本地端口并自动轮换池中活出口
            </div>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <input
            aria-label="混合代理绑定地址"
            value={bind}
            onChange={(e) => setBind(e.target.value)}
            className="h-8 w-36 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-[12px] text-ink"
          />
          {/* §4.131：AppleSwitch 不传 label 时 aria-label 会退化成 "toggle"，
              读屏一律念「toggle」，下面这 17 个开关就是这么裸着的。
              这里按各自卡片的标题/同行说明补上中文名。 */}
          <AppleSwitch
            label="启用本地混合代理"
            checked={!!st?.running}
            onChange={async (v) => {
              try {
                const r = await post<{ status: any }>('/api/proxy/forward', {
                  enabled: v,
                  bind,
                  allow_direct_fallback: true,
                });
                setSt(r.status);
                onToast(v ? `统一代理已监听 ${r.status.bind}` : '统一代理已停止并释放内存');
              } catch (e: any) {
                if (String(e?.message).includes('401')) onAskKey();
                onToast(e?.message || '切换失败', 'bad');
              }
            }}
          />
        </div>
      </div>
      {st && (
        <div className="flex flex-wrap items-center gap-3 text-[11.5px] text-muted">
          <Pill tone={st.running ? 'ok' : 'neutral'}>{st.running ? `运行中 ${st.bind}` : '已停止'}</Pill>
          <span>累计连接 {st.total_conns || 0}</span>
          <span>当前并发 {st.active_conns || 0}</span>
          <span>最近出口 {st.last_exit || '—'}</span>
        </div>
      )}
      <div className="flex gap-2 text-[12px]">
        <input
          aria-label="外部程序完整路径"
          value={exe}
          onChange={(e) => setExe(e.target.value)}
          placeholder="外部程序完整路径（如 C:\\Program Files\\Trae\\Trae.exe）"
          className="h-8 min-w-0 flex-1 rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-ink"
        />
        <button
          type="button"
          className="btn-apple-secondary px-3 text-[11.5px]"
          onClick={async () => {
            try {
              const r = await post<{ pid: number; proxy: string }>('/api/proxy/launch', { exe_path: exe });
              onToast(`已带代理 (${r.proxy}) 启动 PID ${r.pid}`);
            } catch (e: any) {
              onToast(e?.message || '启动失败', 'bad');
            }
          }}
        >
          带代理启动
        </button>
      </div>
    </div>
  );
}

export function RandomCheckinAndPythonRescueCard({
  onToast,
  onAskKey,
}: {
  onToast: ToastFn;
  onAskKey: () => void;
}) {
  const [rc, setRc] = useState<any>(null);
  const [plugins, setPlugins] = useState<any[]>([]);
  const [pyOut, setPyOut] = useState('');

  const load = useCallback(async () => {
    try {
      const r = await api<any>('/api/checkin/random');
      setRc(r);
    } catch {
      /* ignore */
    }
    try {
      const p = await api<any>('/api/checkin/plugins');
      setPlugins(p?.plugins || []);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <div className="apple-card space-y-3 p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Bot size={15} className="text-emerald-500" />
          <div>
            <div className="font-semibold text-ink">防风控随机错峰签到 & 按需 Python CDP 救号（B4 + P2）</div>
            <div className="text-[11.5px] text-muted">
              FNV-1a 每日确定性 [08:30–18:00) + 晚间档错峰，同日已签/风控号自动跳过
            </div>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <AppleSwitch
            label="启用随机错峰签到"
            checked={!!rc?.enabled}
            onChange={async (v) => {
              try {
                await post('/api/checkin/random', {
                  action: 'save',
                  enabled: v,
                  skip_on_risk_control: true,
                });
                onToast(v ? '随机错峰调度已启用' : '随机错峰调度已关闭');
                void load();
              } catch (e: any) {
                if (String(e?.message).includes('401')) onAskKey();
                onToast(e?.message || '保存失败', 'bad');
              }
            }}
          />
          <button
            type="button"
            className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<any>('/api/checkin/random', { action: 'run_due', force_now: false });
                setPyOut(JSON.stringify(r.results, null, 2));
                onToast('已按防风控排期执行到期签到与活动');
                void load();
              } catch (e: any) {
                onToast(e?.message || '执行失败', 'bad');
              }
            }}
          >
            执行到期签到与活动
          </button>
          <button
            type="button"
            className="btn-apple-primary px-2.5 py-1 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<any>('/api/checkin/random', { action: 'run_due', force_now: true });
                setPyOut(JSON.stringify(r.results, null, 2));
                onToast(`全员签到与活动完成（${(r.results || []).length} 个账号）`);
                void load();
              } catch (e: any) {
                onToast(e?.message || '执行失败', 'bad');
              }
            }}
          >
            立即全部签到 & 领活动
          </button>
          <button
            type="button"
            className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<any>('/api/rescue/python', { script: 'auto_rescue.py', args: ['--dry-run'] });
                setPyOut(r.stdout || r.stderr || JSON.stringify(r));
                onToast('Python CDP 救号脚本已执行');
              } catch (e: any) {
                onToast(e?.message || '执行失败', 'bad');
              }
            }}
          >
            运行 Python CDP 救号 (auto_rescue)
          </button>
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-4 text-[11.5px] text-muted">
        {[
          ['include_activities', '全平台活动扫描 (Qoder/CodeArts/WB)'],
          ['wb_travel', 'WorkBuddy 巡游 (Travel)'],
          ['wb_lottery', 'WorkBuddy 盲盒抽奖'],
          ['wb_tasks', 'WorkBuddy 成长任务'],
        ].map(([key, label]) => (
          /* §4.110：这里原来直接用浏览器原生 <input type="checkbox">（13×13，外观由 UA
             决定，深色主题下是一块自带白底的方块）。全站其它 20 处勾选都用 AppleCheckbox
             （16×16 圆角、走语义色、深色主题反色），只有这两处漏了。 */
          <AppleCheckbox
            key={key}
            checked={rc ? rc[key] !== false : true}
            onChange={async (next) => {
              try {
                await post('/api/checkin/random', { action: 'save', [key]: next });
                void load();
              } catch (err: any) {
                if (String(err?.message).includes('401')) onAskKey();
                onToast(err?.message || '保存设置失败', 'bad');
              }
            }}
            label={label}
          />
        ))}
      </div>
      {plugins.length > 0 && (
        <div className="rounded-lg border border-hairline/60 bg-elevated/50 p-2 text-[11px]">
          <div className="mb-1.5 flex items-center justify-between">
            <span className="font-medium text-muted">签到插件清单（{plugins.length} 个）</span>
            <span className="text-muted">
              {plugins.filter((p: any) => p.plugin_ready).length} 个已配账号
            </span>
          </div>
          <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2 lg:grid-cols-3">
            {plugins.map((p: any) => (
              <div
                key={p.id}
                className="flex items-start justify-between gap-2 rounded-md border border-hairline/50 bg-surface/60 px-2 py-1.5"
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <span className="truncate font-medium text-ink">{p.label}</span>
                    {p.supports_activities && <Pill tone="info">活动</Pill>}
                    {p.needs_device && <Pill tone="warn">需设备</Pill>}
                  </div>
                  <div className="mt-0.5 truncate text-[10.5px] text-muted" title={p.note}>
                    {p.id} · {p.note}
                  </div>
                </div>
                <Pill tone={p.plugin_ready ? 'ok' : 'neutral'}>
                  {p.accounts > 0 ? `${p.accounts} 号` : '未配置'}
                </Pill>
              </div>
            ))}
          </div>
        </div>
      )}
      {rc?.plans && Object.keys(rc.plans).length > 0 && (
        <div className="rounded-lg border border-hairline/60 bg-elevated/50 p-2 text-[11px]">
          <div className="mb-1 font-medium text-muted">今日 ({rc.date}) 确定性错峰排期：</div>
          <div className="flex flex-wrap gap-1.5 font-mono">
            {Object.entries(rc.plans).flatMap(([pid, m]: [string, any]) =>
              Object.entries(m || {}).map(([aid, slot]: [string, any]) => (
                <Pill key={`${pid}:${aid}`} tone="neutral">
                  {pid}:{aid.slice(-6)} → {String(slot)}
                </Pill>
              ))
            )}
          </div>
        </div>
      )}
      {pyOut && (
        <pre className="max-h-28 overflow-auto rounded-lg bg-elevated p-2 font-mono text-[11px] text-ink">{pyOut}</pre>
      )}
    </div>
  );
}

export function GroupBulkSyncCard({
  onToast,
  onAskKey,
  onReload,
}: {
  onToast: ToastFn;
  onAskKey: () => void;
  onReload: () => void;
}) {
  const [gid, setGid] = useState('');
  const [bulkText, setBulkText] = useState('');
  const [syncRes, setSyncRes] = useState('');

  return (
    <div className="apple-card space-y-2.5 p-4">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2 text-[13px] font-semibold text-ink">
          <Cpu size={14} className="text-sky-500" />
          <span>并发 /v1/models 同步 & 剪贴板/TOML 批量导入 Key（P3）</span>
        </div>
        <div className="flex items-center gap-2">
          <input
            /* §4.133：placeholder 会随输入消失、部分读屏器不念，补一个显式无障碍名。 */
            aria-label="目标分组 ID"
            value={gid}
            onChange={(e) => setGid(e.target.value)}
            placeholder="目标分组 ID (如 sensenova)"
            className="h-7 w-44 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-[11.5px] text-ink"
          />
          <button
            type="button"
            className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<any>(`/api/groups/${encodeURIComponent(gid)}/sync-models`, {});
                setSyncRes((r.models || []).join(', '));
                onToast(`同步到 ${r.count} 个模型`);
              } catch (e: any) {
                if (String(e?.message).includes('401')) onAskKey();
                onToast(e?.message || '同步失败', 'bad');
              }
            }}
          >
            拉取 /v1/models
          </button>
          <button
            type="button"
            className="btn-apple-primary px-2.5 py-1 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<{ parsed: number; added: number }>('/api/groups/import-bulk', {
                  text: bulkText,
                  gid: gid.trim() || undefined,
                });
                onToast(`解析出 ${r.parsed} 个 Key，写入分组 ${r.added} 个`);
                onReload();
              } catch (e: any) {
                onToast(e?.message || '批量导入失败', 'bad');
              }
            }}
          >
            批量导入 Key
          </button>
        </div>
      </div>
      <textarea
        rows={2}
        aria-label="批量导入 Key 文本"
        value={bulkText}
        onChange={(e) => setBulkText(e.target.value)}
        placeholder="粘贴含 https://... 与 sk-... / AIza... / ck_... 的多行文本、TOML 或环境变量…"
        className="w-full rounded-[10px] border border-hairline bg-elevated p-2 font-mono text-[11px] text-ink outline-none"
      />
      {syncRes && <div className="truncate font-mono text-[11px] text-muted">模型列表：{syncRes}</div>}
    </div>
  );
}

export function RoutingExplainCard({
  onToast,
  onAskKey,
  freeFirst,
}: {
  onToast: ToastFn;
  onAskKey: () => void;
  freeFirst: boolean;
}) {
  const [model, setModel] = useState('gpt-4o-mini');
  const [pool, setPool] = useState('');
  const [data, setData] = useState<any>(null);
  const [busy, setBusy] = useState(false);

  const run = useCallback(async () => {
    const m = model.trim();
    if (!m) return;
    setBusy(true);
    try {
      const qs = new URLSearchParams({ model: m, limit: '8' });
      if (pool) qs.set('pool', pool);
      setData(await api<any>('/api/routing/explain?' + qs.toString()));
    } catch (e: any) {
      const msg = String(e?.message || '查询失败');
      if (msg.includes('401')) onAskKey();
      onToast(msg, 'bad');
    } finally {
      setBusy(false);
    }
  }, [model, pool, onToast, onAskKey]);

  const rows: any[] = data?.rows || [];
  return (
    <div className="apple-card space-y-2.5 p-4">
      <div className="flex items-center gap-2 font-semibold text-ink">
        <Activity size={15} className="text-violet-500" />
        <span>路由解释（这个模型会先发给谁）</span>
      </div>
      <div className="flex gap-2 text-[12px]">
        <input
          aria-label="路由解释模型名"
          value={model}
          onChange={(e) => setModel(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void run();
          }}
          placeholder="模型名，如 gpt-4o-mini"
          className="h-8 min-w-0 flex-1 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-ink outline-none"
        />
        <select
          value={pool}
          onChange={(e) => setPool(e.target.value)}
          aria-label="路由目标池"
          className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 text-ink"
        >
          <option value="">全部池</option>
          <option value="fast">fast 主力</option>
          <option value="slow">slow 慢池</option>
        </select>
        <button
          type="button"
          disabled={busy}
          onClick={() => void run()}
          className="btn-apple-primary px-3 py-1 text-[12px] disabled:opacity-50"
        >
          {busy ? '计算中' : '解释'}
        </button>
      </div>
      <div className="text-[11px] text-muted">
        只读预览：按当前调度公式给候选账号打分，不占用任何账号。免费优先当前
        <span className="mx-1 font-mono">{freeFirst ? '开' : '关'}</span>
        （与保存后的策略一致）。
      </div>
      {data && !data.known && (
        <div className="rounded-lg border border-hairline bg-elevated p-2 text-[11px] text-muted">
          全池没有组声明支持该模型。
        </div>
      )}
      {rows.length > 0 && (
        <div className="overflow-hidden rounded-lg border border-hairline">
<table aria-label="路由打分预览" className="w-full text-[11px]">
            <thead className="bg-elevated text-muted">
              <tr>
                <th className="px-2 py-1 text-left font-medium">组 / 账号</th>
                <th className="px-2 py-1 text-right font-medium">分数</th>
                <th className="px-2 py-1 text-left font-medium">乘数</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r, i) => (
                <tr key={i} className="border-t border-hairline align-top transition-colors hover:bg-elevated/60">
                  <td className="px-2 py-1 font-mono text-ink">
                    <div className="truncate">{r.gid}</div>
                    <div className="truncate text-muted">{r.acct}</div>
                    <div className="mt-0.5 flex flex-wrap gap-1">
                      {/* §4.172 这四个小徽章是全站唯一「浅色语义档 + 无深色配对」的地方：
                          深色四主题实测 1.57~3.55，全部跌破 4.5。这里配 `dark:text-*-300`
                          而不是全站惯用的 400：它们坐在同色系 15% 浅底上、又是 10.5px 小字，
                          400 档在 forest 的 violet / rose 只有 4.37 / 4.56，贴线；
                          300 档同底实测 6.44~7.30，与既有 `text-violet-400 → violet-300`
                          的取向一致。nord 再亮一档，由 `index.css` 的
                          `.text-*-600` → 200 档规则兜底（同底 5.51~5.70）。 */}
                      {r.primary && <span className="rounded bg-sky-500/15 px-1 text-sky-600 dark:text-sky-300">主力</span>}
                      {r.caps_ok && <span className="rounded bg-emerald-500/15 px-1 text-emerald-600 dark:text-emerald-300">实测OK</span>}
                      {r.soft && <span className="rounded bg-amber-500/15 px-1 text-amber-600 dark:text-amber-300">垫底</span>}
                      {r.declares && <span className="rounded bg-violet-500/15 px-1 text-violet-600 dark:text-violet-300">声明</span>}
                    </div>
                  </td>
                  <td className="px-2 py-1 text-right font-mono text-ink">{r.score}</td>
                  <td className="px-2 py-1 font-mono text-[10px] text-muted">
                    {(r.factors || []).map((f: any) => (
                      <span key={f.name} className="mr-1 whitespace-nowrap">
                        {f.name}×{f.mul}
                      </span>
                    ))}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

export function SystemAdvancedSettingsCard({ onToast, onAskKey }: { onToast: ToastFn; onAskKey: () => void }) {
  const [routing, setRouting] = useState<any>({ strategy: 'smart', affinity: '', pseudo_stream: false, ttft_fallback_secs: 10, hedge_max_bytes: 128 * 1024, hedge_delay_ms: 800, free_first: true, nodes: [] });
  const [bunStatus, setBunStatus] = useState<any>(null);
  const [pluginCode, setPluginCode] = useState(
    'exports.onRequest = (payload) => {\n  return payload;\n};'
  );
  const [httpsSt, setHttpsSt] = useState<any>(null);
  const [mitmCaptures, setMitmCaptures] = useState<any[]>([]);
  const [sysSt, setSysSt] = useState<any>(null);
  const [alertsCfg, setAlertsCfg] = useState<any>({ enabled: false, bark_url: '', feishu_webhook: '', dingtalk_webhook: '', wecom_webhook: '' });
  const [upstreams, setUpstreams] = useState<any[]>([]);
  const [updateInfo, setUpdateInfo] = useState<any>(null);
  const [storage, setStorage] = useState<any>(null);
  const [storageBusy, setStorageBusy] = useState(false);
  /** 哪一类清理正在等用户滑动确认（null = 没有） */
  const [purgeAsk, setPurgeAsk] = useState<'caps' | 'backups' | null>(null);

  const loadAll = useCallback(async () => {
    try {
      const [r, b, h, cap, s, a] = await Promise.all([
        api<any>('/api/settings/routing'),
        api<any>('/api/plugins/bun'),
        api<any>('/api/https'),
        api<any>('/api/https/captures'),
        api<any>('/api/sys/status'),
        api<any>('/api/ops/alerts'),
      ]);
      setRouting(r);
      setBunStatus(b);
      if (b?.config?.plugins?.[0]?.code) setPluginCode(b.config.plugins[0].code);
      setHttpsSt(h);
      setMitmCaptures(cap?.captures || []);
      setSysSt(s);
      if (a?.config) setAlertsCfg(a.config);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const loadStorage = useCallback(async () => {
    try {
      setStorage(await api<any>('/api/sys/storage'));
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    void loadStorage();
  }, [loadStorage]);

  const purgeStorage = async (target: 'caps' | 'backups') => {
    if (storageBusy) return;
    setStorageBusy(true);
    try {
      const r = await post<any>('/api/sys/storage', { target });
      if (r?.after) setStorage(r.after);
      onToast(`已释放 ${fmtCompact(r?.freed_bytes || 0)}，${target === 'caps' ? '探测快照' : '历史备份'}已瘦身`);
    } catch (e) {
      errToast(e);
    } finally {
      setStorageBusy(false);
      setPurgeAsk(null);
    }
  };

  const errToast = (e: any) => {
    const msg = String(e?.message || '操作失败');
    if (msg.includes('401')) onAskKey();
    onToast(msg, 'bad');
  };

  return (
    <div className="space-y-4">
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        {/* M2 弹性路由 + P4 */}
        <div className="apple-card space-y-3 p-4">
          <div className="flex items-center gap-2 font-semibold text-ink">
            <Zap size={15} className="text-sky-500" />
            <span>弹性多策略路由 · 伪流式 · 首字对冲（M2）</span>
          </div>
          <div className="grid grid-cols-2 gap-2 text-[12px]">
            <select
              value={routing.strategy || 'smart'}
              onChange={(e) => setRouting({ ...routing, strategy: e.target.value })}
              aria-label="路由策略"
              className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 text-ink"
            >
              <option value="smart">smart (默认智能加权)</option>
              <option value="order">order (顺位优先)</option>
              <option value="rotate">rotate (轮转均衡)</option>
              <option value="pace">pace (配额均速)</option>
              <option value="speed_first">speed_first (极速优先)</option>
              <option value="usage">usage (低占用优先)</option>
              <option value="fair">fair (公平配额)</option>
            </select>
            <input
              aria-label="首字超时降级秒数"
              type="number"
              min={0}
              value={routing.ttft_fallback_secs ?? 10}
              onChange={(e) => setRouting({ ...routing, ttft_fallback_secs: Number(e.target.value) || 0 })}
              placeholder="首字超时降级秒 (0=关闭)"
              className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-ink"
            />
          </div>
          <div className="grid grid-cols-2 gap-2 text-[12px]">
            <input
              aria-label="首字对冲上限 KiB"
              type="number"
              min={0}
              value={Math.round((routing.hedge_max_bytes ?? 0) / 1024)}
              onChange={(e) => setRouting({ ...routing, hedge_max_bytes: Math.max(0, Number(e.target.value) || 0) * 1024 })}
              placeholder="首字对冲上限 (KiB, 0=关闭)"
              className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-ink"
            />
            <input
              aria-label="对冲延迟毫秒"
              type="number"
              min={50}
              value={routing.hedge_delay_ms ?? 800}
              onChange={(e) => setRouting({ ...routing, hedge_delay_ms: Math.max(50, Number(e.target.value) || 800) })}
              placeholder="对冲延迟 (毫秒, 默认 800)"
              className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-ink"
            />
          </div>
          <div className="text-[11px] leading-relaxed text-muted">
            首字对冲：小包流式请求在延迟后并行第二路，谁先出首字用谁。默认 128 KiB（填 0 关闭）；
            只对小于上限的请求生效，大包自动跳过；带账号节流/共享池的组不参与对冲，避免自己撞自己。
          </div>
          <div className="flex items-center justify-between text-[12px]">
            <span className="text-ink">开启伪流式（订阅内聚合后吐 SSE，防半途断流）</span>
            <AppleSwitch
              label="开启伪流式"
              checked={!!routing.pseudo_stream}
              onChange={(v) => setRouting({ ...routing, pseudo_stream: v })}
            />
          </div>
          <div className="flex items-center justify-between text-[12px]">
            <span className="text-ink">
              同模型免费优先
              <span className="ml-1 text-[11px] text-muted">（`:free` 站点加权 3×，默认开）</span>
            </span>
            <AppleSwitch
              label="同模型免费优先"
              checked={!!routing.free_first}
              onChange={(v) => setRouting({ ...routing, free_first: v })}
            />
          </div>
          <div className="flex items-center justify-between text-[12px]">
            <span className="text-ink">
              会话粘滞（亲和）
              <span className="ml-1 text-[11px] text-muted">（同一会话尽量落回同一账号，保住上游 prompt 缓存）</span>
            </span>
            <select
              aria-label="会话粘滞模式"
              value={routing.affinity || ''}
              onChange={(e) => setRouting({ ...routing, affinity: e.target.value })}
              className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 text-ink"
            >
              <option value="">off (关闭, 仅认 prompt_cache_key)</option>
              <option value="session">session (按会话标识粘滞)</option>
              <option value="strict">strict (严格, 分叉会话也回找原账号)</option>
            </select>
          </div>
          <div className="text-[11px] leading-relaxed text-muted">
            关闭时保持旧行为：主力组还有活号就回主力。开成 session / strict 后会话优先——
            客户端带 <span className="font-mono">prompt_cache_key</span> / 会话 header 时按它粘；
            都没有时退化为「首轮问答的哈希」，strict 额外维护一张分叉表（对话被改名/分叉后
            仍能回找原账号，避免整段缓存写到另一个账号上重建）。子代理（agent id）自动与主会话分键。
          </div>
          <button
            type="button"
            className="btn-apple-primary px-3 py-1 text-[12px]"
            onClick={async () => {
              try {
                await post('/api/settings/routing', routing);
                onToast('弹性路由策略已保存');
              } catch (e) {
                errToast(e);
              }
            }}
          >
            保存路由策略
          </button>
        </div>

        <RoutingExplainCard onToast={onToast} onAskKey={onAskKey} freeFirst={!!routing.free_first} />

        {/* C2 按需 Bun/JS 插件宿主 */}
        <div className="apple-card space-y-2.5 p-4">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2 font-semibold text-ink">
              <Terminal size={15} className="text-amber-500" />
              <span>Bun / JS 请求中间件宿主（C2 · 关=0内存）</span>
            </div>
            <AppleSwitch
              label="启用 Bun 请求中间件宿主"
              checked={!!bunStatus?.enabled}
              onChange={async (v) => {
                try {
                  const cfg = {
                    enabled: v,
                    bun_bin: '',
                    plugins: [{ id: 'custom-hook', name: 'Custom JS Hook', enabled: v, code: pluginCode }],
                  };
                  const r = await post<any>('/api/plugins/bun', cfg);
                  setBunStatus(r.status);
                  onToast(v ? 'Bun/JS 插件宿主已启用' : '已停止子进程并回收工作集');
                } catch (e) {
                  errToast(e);
                }
              }}
            />
          </div>
          <div className="text-[11px] text-muted">
            运行时检测：{bunStatus?.detected_runtime || '未检测到 bun/node'} · 进程存活：{bunStatus?.worker_alive ? '运行中' : '休眠 (0 MB)'}
          </div>
          <textarea
            aria-label="Bun 中间件插件代码"
            rows={3}
            value={pluginCode}
            onChange={(e) => setPluginCode(e.target.value)}
            className="w-full rounded-[10px] border border-hairline bg-elevated p-2 font-mono text-[11px] text-ink outline-none"
          />
          <button
            type="button"
            className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
            onClick={async () => {
              try {
                const r = await post<any>('/api/plugins/bun/test', { model: 'gpt-4o', test: true });
                onToast(`JS 钩子测试返回: ${JSON.stringify(r.output)}`);
              } catch (e) {
                errToast(e);
              }
            }}
          >
            保存并测试 onRequest 钩子
          </button>
        </div>
      </div>

      {/* M4 HTTPS CA/MITM + C9 Alerts + C10/B8 系统控制 */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <div className="apple-card space-y-2.5 p-4">
          <div className="flex items-center justify-between">
            <span className="font-semibold text-ink">自签名 HTTPS 端口 & 可选 MITM 捕获（M4）</span>
            <AppleSwitch
              label="启用本地 HTTPS 端口"
              checked={!!httpsSt?.status?.running}
              onChange={async (v) => {
                try {
                  const r = await post<any>('/api/https', { enabled: v, bind: '127.0.0.1:8443' });
                  setHttpsSt(r);
                  onToast(v ? '本地 HTTPS TLS 已开启' : '本地 HTTPS 已停止');
                } catch (e) {
                  errToast(e);
                }
              }}
            />
          </div>
          <div className="flex items-center justify-between text-[12px]">
            <span className="text-muted">启用 HTTPS 请求元数据嗅探记录（默认关）</span>
            <AppleSwitch
              label="HTTPS 请求元数据嗅探记录"
              checked={!!httpsSt?.status?.capture_enabled}
              onChange={async (v) => {
                await post('/api/https/captures', { enabled: v });
                void loadAll();
              }}
            />
          </div>
          {httpsSt?.trust?.windows_cmd && (
            <input
              aria-label="Windows 信任证书命令"
              readOnly
              value={httpsSt.trust.windows_cmd}
              className="h-7 w-full rounded-[10px] border border-hairline bg-elevated px-2 font-mono text-[10.5px] text-muted"
            />
          )}
          {(httpsSt?.status?.capture_enabled || mitmCaptures.length > 0) && (
            <div className="max-h-24 space-y-1 overflow-auto rounded-lg border border-hairline/60 bg-elevated/40 p-2 font-mono text-[10.5px]">
              <div className="flex items-center justify-between text-muted">
                <span>MITM 嗅探记录 ({mitmCaptures.length})</span>
                <button type="button" className="hover:text-ink" onClick={() => void loadAll()}>
                  刷新
                </button>
              </div>
              {mitmCaptures.slice(0, 10).map((c, idx) => (
                <div key={idx} className="truncate text-ink">
                  {c.host}
                  {c.path} — <span className="text-muted">{c.hint}</span>
                </div>
              ))}
            </div>
          )}
          <div className="flex items-center justify-between border-t border-hairline/50 pt-2 text-[12px]">
            <span>Windows 开机自启</span>
            <AppleSwitch
              label="Windows 开机自启"
              checked={!!sysSt?.autostart}
              onChange={async (v) => {
                try {
                  await post('/api/sys/autostart', { enabled: v });
                  onToast(v ? '已写入开机自启' : '已取消开机自启');
                  void loadAll();
                } catch (e) {
                  errToast(e);
                }
              }}
            />
          </div>
          <div className="flex items-center justify-between text-[12px]">
            <span>系统防休眠守护 (SetThreadExecutionState)</span>
            <AppleSwitch
              label="系统防休眠守护"
              checked={!!sysSt?.awake}
              onChange={async (v) => {
                try {
                  await post('/api/sys/awake', { enabled: v });
                  void loadAll();
                } catch (e) {
                  errToast(e);
                }
              }}
            />
          </div>
          <div className="flex flex-wrap gap-2 pt-1 text-[11.5px]">
            <button
              type="button"
              className="btn-apple-secondary px-2.5 py-1"
              onClick={async () => {
                try {
                  const r = await post<any>('/api/sys/wsl-sync', {});
                  onToast(`已同步接线到 ${(r.distros || []).length} 个 WSL2 发行版`);
                } catch (e) {
                  errToast(e);
                }
              }}
            >
              WSL2 双端同步
            </button>
            <button
              type="button"
              className="btn-apple-secondary inline-flex items-center gap-1 px-2.5 py-1"
              onClick={async () => {
                const r = await api<{ upstreams: any[] }>('/api/sys/upstreams');
                setUpstreams(r.upstreams || []);
              }}
            >
              <Activity size={12} /> 探测上游可用性
            </button>
            <button
              type="button"
              className="btn-apple-secondary px-2.5 py-1"
              onClick={async () => {
                const r = await api<any>('/api/sys/check-update');
                setUpdateInfo(r);
                onToast(r.has_update ? `发现新版本 ${r.latest_tag}` : `已是最新版 v${r.current_version}`);
              }}
            >
              检查 GitHub 更新 (v{sysSt?.version || APP_VERSION})
            </button>
          </div>
          {upstreams.length > 0 && (
            <div className="flex flex-wrap gap-1.5 pt-1 text-[11px]">
              {upstreams.map((u) => (
                <Pill key={u.name} tone={u.ok ? 'ok' : 'bad'}>
                  {u.name} ({u.ms}ms)
                </Pill>
              ))}
            </div>
          )}
          {updateInfo && (
            <div className="space-y-1.5 rounded-[10px] border border-hairline bg-elevated/55 p-2.5 text-[11.5px]">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-muted">当前</span>
                <span className="font-mono text-ink">v{updateInfo.current_version}</span>
                <span className="text-muted">·</span>
                {updateInfo.has_update ? (
                  <Pill tone="warn">可升级到 {updateInfo.latest_tag}</Pill>
                ) : (
                  <Pill tone="ok">已是最新版</Pill>
                )}
              </div>
              {updateInfo.has_update && (
                <div className="flex flex-wrap gap-1.5 pt-0.5">
                  {updateInfo.setup_url && (
                    <button
                      type="button"
                      className="btn-apple-primary px-2.5 py-1"
                      onClick={() => {
                        void openExternalUrl(updateInfo.setup_url).catch((e) =>
                          onToast(String(e), 'bad'),
                        );
                      }}
                    >
                      下载安装包（{updateInfo.latest_tag}）
                    </button>
                  )}
                  {updateInfo.html_url && (
                    <button
                      type="button"
                      className="btn-apple-secondary px-2.5 py-1"
                      onClick={() => {
                        void openExternalUrl(updateInfo.html_url).catch((e) =>
                          onToast(String(e), 'bad'),
                        );
                      }}
                    >
                      查看更新说明
                    </button>
                  )}
                  <span className="self-center text-[11px] text-muted">
                    装完启动会沿用本机数据，不会被覆盖
                  </span>
                </div>
              )}
            </div>
          )}
        </div>

        <div className="apple-card space-y-2.5 p-4">
          <div className="flex items-center gap-2 font-semibold text-ink">
            {/* §4.172 图标同样不达标：emerald-600 在 nord elevated 只有 2.29，
                暗色四主题一味用 600 档会整片发闷；补 `dark:text-emerald-400`。 */}
            <HardDrive size={15} className="text-emerald-600 dark:text-emerald-400" />
            <span>存储占用与安全瘦身（快照 / 备份 / 数据库）</span>
          </div>
          {!storage ? (
            <div className="space-y-1.5">
              <div className="h-3.5 w-2/3 animate-pulse rounded bg-elevated" />
              <div className="h-3.5 w-1/2 animate-pulse rounded bg-elevated" />
            </div>
          ) : (
            <div className="space-y-2 text-[11.5px]">
              <div className="flex items-start justify-between gap-2 rounded-[10px] border border-hairline bg-elevated/55 p-2.5">
                <div className="min-w-0 space-y-0.5">
                  <div className="font-semibold text-ink">
                    能力探测快照 · <Num value={storage.caps?.bytes || 0} fmt={fmtCompact} />
                  </div>
                  <div className="text-muted">
                    {fmtCompact(storage.caps?.files || 0)} 个模型 · 超过 {storage.caps?.ttl_hours ?? 12}h 的{' '}
                    <span className="text-ink">{fmtCompact(storage.caps?.stale_files || 0)} 个 / {fmtCompact(storage.caps?.stale_bytes || 0)}</span>
                  </div>
                </div>
                <button
                  type="button"
                  className="btn-apple-secondary shrink-0 px-2.5 py-1"
                  disabled={storageBusy || !(storage.caps?.stale_files > 0)}
                  onClick={() => setPurgeAsk((v) => (v === 'caps' ? null : 'caps'))}
                >
                  清陈旧快照{storage.caps?.stale_files ? `（释放 ${fmtCompact(storage.caps.stale_bytes || 0)}）` : ''}
                </button>
              </div>
              {purgeAsk === 'caps' && (
                <div className="flex items-center gap-2 rounded-[10px] border border-rose-500/30 bg-rose-500/[0.06] px-2.5 py-2">
                  <span className="min-w-0 flex-1 text-[11px] leading-relaxed text-muted">
                    过期快照会被删掉，之后按需重测。按住滑块拖到最右端确认。
                  </span>
                  <div className="w-[168px] shrink-0">
                    <SlideToConfirm
                      label="拖到右端清理"
                      doneLabel="正在清理"
                      onConfirm={() => void purgeStorage('caps')}
                    />
                  </div>
                  <button
                    type="button"
                    className="btn-apple-secondary shrink-0 px-2 py-1"
                    onClick={() => setPurgeAsk(null)}
                  >
                    取消
                  </button>
                </div>
              )}
              <div className="flex items-start justify-between gap-2 rounded-[10px] border border-hairline bg-elevated/55 p-2.5">
                <div className="min-w-0 space-y-0.5">
                  <div className="font-semibold text-ink">
                    历史备份 · <Num value={storage.backups?.bytes || 0} fmt={fmtCompact} />
                  </div>
                  <div className="text-muted">
                    {fmtCompact(storage.backups?.files || 0)} 份 / {storage.backups?.groups?.length ?? 0} 组 · 每组保留最新一份；
                    现在清理会删{' '}
                    <span className="text-ink">
                      {fmtCompact(storage.backups?.purgeable_files || 0)} 份 / 释放 {fmtCompact(storage.backups?.purgeable_bytes || 0)}
                    </span>
                  </div>
                  {(storage.backups?.groups || []).length > 0 && (
                    <div className="text-[11px] text-muted">
                      {(storage.backups?.groups || []).slice(0, 3).map((g: any) => (
                        <span key={g.prefix || g.name} className="mr-1.5 font-mono">
                          {g.prefix || '(无名)'}×{g.files}
                        </span>
                      ))}
                      {(storage.backups?.groups || []).length > 3 && (
                        <span className="text-muted">等 {(storage.backups?.groups || []).length} 组</span>
                      )}
                    </div>
                  )}
                </div>
                <button
                  type="button"
                  className="btn-apple-secondary shrink-0 px-2.5 py-1"
                  disabled={storageBusy || !(storage.backups?.purgeable_files > 0)}
                  onClick={() => setPurgeAsk((v) => (v === 'backups' ? null : 'backups'))}
                >
                  清历史备份{storage.backups?.purgeable_files ? `（释放 ${fmtCompact(storage.backups.purgeable_bytes || 0)}）` : ''}
                </button>
              </div>
              {purgeAsk === 'backups' && (
                <div className="flex items-center gap-2 rounded-[10px] border border-rose-500/30 bg-rose-500/[0.06] px-2.5 py-2">
                  <span className="min-w-0 flex-1 text-[11px] leading-relaxed text-muted">
                    每组只保留最新一份备份，其余删除且不可恢复。按住滑块拖到最右端确认。
                  </span>
                  <div className="w-[168px] shrink-0">
                    <SlideToConfirm
                      label="拖到右端清理"
                      doneLabel="正在清理"
                      onConfirm={() => void purgeStorage('backups')}
                    />
                  </div>
                  <button
                    type="button"
                    className="btn-apple-secondary shrink-0 px-2 py-1"
                    onClick={() => setPurgeAsk(null)}
                  >
                    取消
                  </button>
                </div>
              )}
              <div className="rounded-[10px] border border-hairline bg-elevated/55 p-2.5">
                <div className="font-semibold text-ink">
                  站方模型清单 · {fmtCompact(storage.inventory?.bytes || 0)}
                </div>
                <div className="text-muted">{storage.inventory?.note}</div>
              </div>
              {(storage.dbs || []).length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {(storage.dbs || []).map((d: any) => (
                    <Pill key={d.name}>{d.name} {fmtCompact(d.bytes)}</Pill>
                  ))}
                </div>
              )}
              <div className="text-[11px] leading-relaxed text-muted">
                只删两类可再生文件：过期探测快照（会自动按需重测）与历史备份（每组留最新一份）。
                正式配置、签到状态、数据库不在清理范围内。
              </div>
              <button
                type="button"
                className="btn-apple-ghost px-1 py-0.5 text-[11.5px]"
                onClick={() => void loadStorage()}
              >
                重新盘点
              </button>
            </div>
          )}
        </div>

        <div className="apple-card space-y-2.5 p-4">
          <div className="flex items-center gap-2 font-semibold text-ink">
            <Bell size={15} className="text-rose-500" />
            <span>多通道通知告警（Bark / 飞书 / 钉钉 / 企微 / Webhook / Telegram · C9）</span>
          </div>
          <div className="space-y-2 text-[12px]">
            <input
              aria-label="Bark 推送 URL"
              value={alertsCfg.bark_url || ''}
              onChange={(e) => setAlertsCfg({ ...alertsCfg, bark_url: e.target.value })}
              placeholder="Bark URL (https://api.day.app/your_key)"
              className="h-8 w-full rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-ink"
            />
            <input
              aria-label="飞书机器人 Webhook URL"
              value={alertsCfg.feishu_webhook || ''}
              onChange={(e) => setAlertsCfg({ ...alertsCfg, feishu_webhook: e.target.value })}
              placeholder="飞书机器人 Webhook URL"
              className="h-8 w-full rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-ink"
            />
            <input
              aria-label="钉钉机器人 Webhook URL"
              value={alertsCfg.dingtalk_webhook || ''}
              onChange={(e) => setAlertsCfg({ ...alertsCfg, dingtalk_webhook: e.target.value })}
              placeholder="钉钉机器人 Webhook URL"
              className="h-8 w-full rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-ink"
            />
            <input
              aria-label="企业微信机器人 Webhook URL"
              value={alertsCfg.wecom_webhook || ''}
              onChange={(e) => setAlertsCfg({ ...alertsCfg, wecom_webhook: e.target.value })}
              placeholder="企业微信机器人 Webhook URL"
              className="h-8 w-full rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-ink"
            />
            <input
              aria-label="通用 Webhook URL"
              value={alertsCfg.generic_webhook || ''}
              onChange={(e) => setAlertsCfg({ ...alertsCfg, generic_webhook: e.target.value })}
              placeholder="通用 Webhook（POST JSON，可接 PushPlus / n8n / 自建机器人）"
              className="h-8 w-full rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-ink"
            />
            <div className="flex gap-2">
              <input
                aria-label="Telegram Bot Token"
                value={alertsCfg.telegram_bot || ''}
                onChange={(e) => setAlertsCfg({ ...alertsCfg, telegram_bot: e.target.value })}
                placeholder="Telegram Bot Token（可省 bot 前缀）"
                className="h-8 min-w-0 flex-1 rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-ink"
              />
              <input
                aria-label="Telegram chat_id"
                value={alertsCfg.telegram_chat_id || ''}
                onChange={(e) => setAlertsCfg({ ...alertsCfg, telegram_chat_id: e.target.value })}
                placeholder="chat_id"
                className="h-8 w-36 rounded-[10px] border border-hairline bg-elevated px-2.5 font-mono text-ink"
              />
            </div>
            <div className="flex items-center gap-2">
              <input
                aria-label="月度预算 USD"
                type="number"
                min={0}
                step={1}
                value={alertsCfg.monthly_budget_usd ?? 0}
                onChange={(e) => setAlertsCfg({ ...alertsCfg, monthly_budget_usd: parseFloat(e.target.value) || 0 })}
                placeholder="月度预算 (USD, 0=不告警)"
                className="h-8 w-52 rounded-[10px] border border-hairline bg-elevated px-2.5 text-ink"
              />
              {/* §4.110：原生 checkbox → AppleCheckbox，与全站勾选一致。
                  原来外面还套了一层 <label>，而 AppleCheckbox 自己就是 <label>，
                  嵌两层 label 是非法 HTML（点击会触发两次 toggle），所以一起去掉。 */}
              <AppleCheckbox
                checked={!!alertsCfg.notify_checkin}
                onChange={(next) => setAlertsCfg({ ...alertsCfg, notify_checkin: next })}
                label="签到结果也推送"
              />
            </div>
            <div className="text-[11px] leading-relaxed text-muted">
              月度预算按用量账本（需在「生态」页开启用量账本）的当月花费判断，超预算自动推送一次；
              签到推送只包含成功/失败概览与失败明细。
            </div>
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              className="btn-apple-primary px-3 py-1 text-[12px]"
              onClick={async () => {
                try {
                  await post('/api/ops/alerts', { ...alertsCfg, enabled: true });
                  onToast('通知渠道配置已保存');
                } catch (e) {
                  errToast(e);
                }
              }}
            >
              保存通知配置
            </button>
            <button
              type="button"
              className="btn-apple-secondary px-3 py-1 text-[12px]"
              onClick={async () => {
                try {
                  await post('/api/ops/alerts/test', {});
                  onToast('已向已配置通道发送测试消息');
                } catch (e) {
                  errToast(e);
                }
              }}
            >
              发送测试推送
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
