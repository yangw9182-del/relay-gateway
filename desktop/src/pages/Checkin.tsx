import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  Bot,
  CalendarCheck,
  CheckCircle2,
  Coins,
  Cookie,
  ExternalLink,
  Flame,
  KeyRound,
  Play,
  RefreshCw,
  RotateCw,
  Search,
  Server,
  ShieldAlert,
  Sparkles,
  X,
} from 'lucide-react';
import { Bar, BarChart, CartesianGrid, Cell, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts';
import { api, getEntryKey, openExternalUrl, post } from '../lib/api';
import { fmtClock, fmtCompact, fmtInt, pct } from '../lib/format';
import type {
  BgJobState,
  CheckinAutoConfig,
  CheckinDist,
  CheckinSitesResponse,
  CheckinSiteRow,
  CheckinStatusResponse,
  ManualCheckinRow,
} from '../types';
import {
  AppleCheckbox,
  AppleSwitch,
  EmptyState,
  ErrorState,
  LoadingState,
  Pill,
  SegmentedControl,
  StatCard,
} from '../components/Controls';
import { BarView, ColumnView, DonutView, ViewModeSwitch } from '../components/overview/ModuleViews';
import { Num } from '../components/overview/CountUp';
import { RandomCheckinAndPythonRescueCard } from '../components/AdvancedPanels';
import { useModalFocus } from '../lib/modal-focus';

export function CheckinPage({
  onToast,
  onAskKey,
}: {
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
}) {
  const [status, setStatus] = useState<CheckinStatusResponse | null>(null);
  const [onlyFail, setOnlyFail] = useState(false);
  const [dry, setDry] = useState(false);
  const [runningManual, setRunningManual] = useState(false);
  const [runningSite, setRunningSite] = useState<string | null>(null);

  const [showCookieModal, setShowCookieModal] = useState(false);
  const [cookieTxt, setCookieTxt] = useState('');
  const cookiePanelRef = useRef<HTMLDivElement | null>(null);
  useModalFocus(cookiePanelRef, () => setShowCookieModal(false), showCookieModal);

  const [showAutoPanel, setShowAutoPanel] = useState(false);
  const [autoCfg, setAutoCfg] = useState<CheckinAutoConfig>({
    rescue: true,
    register: false,
    register_per_day: 20,
    renew_keys: false,
    renew_per_day: 10,
  });
  const [regCapInput, setRegCapInput] = useState('20');
  const [cmKey, setCmKey] = useState('');
  const [cmInfo, setCmInfo] = useState<{ configured: boolean; balance: number | null } | null>(null);
  const [rescueJob, setRescueJob] = useState<BgJobState | null>(null);
  const [failoverJob, setFailoverJob] = useState<BgJobState | null>(null);

  const [showManual, setShowManual] = useState(false);
  const [manualList, setManualList] = useState<ManualCheckinRow[]>([]);
  const [manualCount, setManualCount] = useState(0);
  const [manualQ, setManualQ] = useState('');

  const [siteFilter, setSiteFilter] = useState('all');
  const [siteOffset, setSiteOffset] = useState(0);
  const [siteQ, setSiteQ] = useState('');
  const [siteTotal, setSiteTotal] = useState(0);
  const [sites, setSites] = useState<CheckinSiteRow[]>([]);
  /** 'loading' | 'ok' | 'error'：站点列表的加载/失败要和「筛选后为空」区分开 */
  const [sitesPhase, setSitesPhase] = useState<'loading' | 'ok' | 'error'>('loading');
  /** 顶部四个统计卡的加载态：status 为 null 时不能一律显示 0（那是「确实没有」的样子） */
  const [statusPhase, setStatusPhase] = useState<'loading' | 'ok' | 'error'>('loading');
  /** 后端给出的全量站点分布（只在 offset==0 时返回），用于画图表 */
  const [siteDist, setSiteDist] = useState<CheckinDist | null>(null);
  /** 分布图展示形态 */
  const [distView, setDistView] = useState<'bar' | 'column' | 'donut'>('bar');

  const loadStatus = useCallback(async () => {
    try {
      const d = await api<CheckinStatusResponse>('/api/checkin/status');
      setStatus(d);
      setStatusPhase('ok');
    } catch {
      // 保留上一份统计（已有数据时后台刷新失败不该把数字清零），只标记状态
      setStatusPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, []);

  const loadSites = useCallback(async () => {
    try {
      const d = await api<CheckinSitesResponse>(
        `/api/checkin/sites?filter=${encodeURIComponent(siteFilter)}&offset=${siteOffset}&limit=120&q=${encodeURIComponent(siteQ.trim())}`
      );
      setSiteTotal(d.total || 0);
      setSites(d.data || []);
      // dist 只在首屏给出；翻页时不要把它清空，图表继续显示全量分布
      if (d.dist) setSiteDist(d.dist);
      setSitesPhase('ok');
    } catch {
      setSitesPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, [siteFilter, siteOffset, siteQ]);

  const loadAutoExtras = useCallback(async () => {
    try {
      const [rc, rj, fj] = await Promise.all([
        api<{ checkin_auto: CheckinAutoConfig }>('/api/checkin/rescue/config'),
        api<{ job: BgJobState }>('/api/checkin/rescue').catch(() => null),
        api<{ job: BgJobState }>('/api/checkin/failover').catch(() => null),
      ]);
      if (rc?.checkin_auto) {
        setAutoCfg(rc.checkin_auto);
        setRegCapInput(String(rc.checkin_auto.register_per_day || 20));
      }
      if (rj?.job) setRescueJob(rj.job);
      if (fj?.job) setFailoverJob(fj.job);
      if (getEntryKey()) {
        const cm = await api<{ configured: boolean; balance: number | null }>('/api/checkin/capmonster').catch(() => null);
        if (cm) setCmInfo(cm);
      }
    } catch {
      /* ignore */
    }
  }, []);

  const loadManual = useCallback(
    async (openPanel = true) => {
      if (!openPanel && !getEntryKey()) return;
      if (openPanel) setShowManual(true);
      try {
        const d = await api<{ count: number; list: ManualCheckinRow[] }>('/api/checkin/manual');
        setManualCount(d.count || 0);
        setManualList(d.list || []);
      } catch (e: any) {
        if (openPanel) onToast(e?.message || '读取需人工过码列表失败', 'bad');
      }
    },
    [onToast]
  );

  useEffect(() => {
    void loadStatus();
    void loadManual(false);
    void loadAutoExtras();
  }, [loadStatus, loadManual, loadAutoExtras]);

  useEffect(() => {
    void loadSites();
  }, [loadSites]);

  const requireKey = () => {
    if (!getEntryKey()) {
      onToast('请先设置网关入口密钥', 'warn');
      onAskKey();
      return false;
    }
    return true;
  };

  const runCheckin = async (onlyNames: string[] = [], force = false) => {
    if (!requireKey()) return;
    if (onlyNames.length === 1) setRunningSite(onlyNames[0]);
    else setRunningManual(true);
    try {
      const r = await post<{
        attempted?: number;
        success?: number;
        failed?: number;
        skipped?: number;
      }>('/api/checkin/run', {
        dry,
        force: force || onlyNames.length > 0,
        only_names: onlyNames,
        concurrency: 16,
      });
      const okN = r.success ?? 0;
      const failN = r.failed ?? 0;
      const skipN = r.skipped ?? 0;
      onToast(
        onlyNames.length === 1
          ? `${onlyNames[0]}：成功 ${okN} · 失败 ${failN}`
          : dry
            ? `演练模式完成：可登录 ${okN} · 失败 ${failN} · 跳过 ${skipN}`
            : `签到完成：成功 ${okN} · 失败 ${failN} · 跳过 ${skipN}`
      );
      await loadStatus();
      await loadSites();
    } catch (e: any) {
      onToast(e?.message || '签到执行失败', 'bad');
    } finally {
      setRunningManual(false);
      setRunningSite(null);
    }
  };

  const saveCookie = async () => {
    const cookie = cookieTxt.trim();
    if (!cookie) {
      onToast('请先粘贴 Cookie 字符串', 'warn');
      return;
    }
    if (!requireKey()) return;
    try {
      const r = await post<{ msg?: string }>('/api/checkin/cookie', { cookie });
      onToast(r.msg || 'Cookie 凭据已更新');
      setCookieTxt('');
      setShowCookieModal(false);
    } catch (e: any) {
      onToast(e?.message || '保存失败', 'bad');
    }
  };

  const patchAuto = async (patch: Partial<CheckinAutoConfig>) => {
    if (!requireKey()) return;
    try {
      const r = await post<{ checkin_auto: CheckinAutoConfig }>('/api/checkin/rescue/config', patch);
      setAutoCfg(r.checkin_auto);
      onToast('自动化抢救策略已更新');
    } catch (e: any) {
      onToast(e?.message || '更新失败', 'bad');
    }
  };

  const triggerRescue = async () => {
    if (!requireKey()) return;
    try {
      const r = await post<{ msg?: string }>('/api/checkin/rescue', {});
      onToast(r.msg || '自动抢救已在后台启动');
      void loadAutoExtras();
    } catch (e: any) {
      onToast(e?.message || '触发抢救失败', 'bad');
    }
  };

  const triggerFailover = async (site?: string) => {
    if (!requireKey()) return;
    try {
      const r = await post<{ msg?: string }>('/api/checkin/failover', { site });
      onToast(r.msg || '浏览器自动接管已在后台启动');
      void loadAutoExtras();
    } catch (e: any) {
      onToast(e?.message || '启动接管失败', 'bad');
    }
  };

  const saveCapmonster = async () => {
    if (!requireKey()) return;
    try {
      await post('/api/checkin/capmonster', { key: cmKey.trim() });
      onToast(cmKey.trim() ? 'CapMonster Key 已保存' : 'CapMonster Key 已清空');
      setCmKey('');
      void loadAutoExtras();
    } catch (e: any) {
      onToast(e?.message || '保存失败', 'bad');
    }
  };

  const manualOpenAll = async () => {
    if (!filteredManual.length) {
      onToast('今日暂无需要人工过码的站点');
      return;
    }
    const batch = filteredManual.slice(0, 5);
    for (const item of batch) {
      const url = item.login_page || (item.base_url ? `${item.base_url.replace(/\/$/, '')}/sign-in` : '');
      if (url) await openExternalUrl(url);
    }
    const first = batch[0];
    if (first && (first.username || first.password)) {
      void navigator.clipboard
        .writeText(`${first.username || ''}\n${first.password || ''}`)
        .catch(() => {});
    }
    onToast(
      `已打开前 ${batch.length} 个登录页（共 ${filteredManual.length} 个），并复制首组账号密码到剪贴板`
    );
  };

  const openSingleManual = async (x: ManualCheckinRow) => {
    const url = x.login_page || (x.base_url ? `${x.base_url.replace(/\/$/, '')}/sign-in` : '');
    if (url) await openExternalUrl(url);
    if (x.username || x.password) {
      void navigator.clipboard
        .writeText(`${x.username || ''}\n${x.password || ''}`)
        .then(() => onToast(`已打开 ${x.name} 并复制账密`))
        .catch(() => {});
    }
  };

  const recentRows = (status?.recent || []).filter((r) => !onlyFail || !r.ok).slice(0, 300);
  const filteredManual = manualList.filter((x) => {
    const q = manualQ.trim().toLowerCase();
    return !q || (x.name || '').toLowerCase().includes(q) || (x.base_url || '').toLowerCase().includes(q);
  });

  const totalSites = status?.sites || 0;
  const doneSites = status?.ok_today || 0;
  const completionPct = totalSites > 0 ? Math.min(100, pct(doneSites, totalSites)) : 0;

  const distributionData = useMemo(() => {
    // 优先用后端给的全量分布（28,809 站），拿不到时才退回当前分页统计
    if (siteDist) {
      return [
        { key: 'all', name: '今日已签', count: siteDist.done, color: '#10b981' },
        { key: 'todo', name: '今日待跑', count: siteDist.todo, color: '#f59e0b' },
        { key: 'skip', name: '今日跳过', count: siteDist.skip, color: '#64748b' },
        { key: 'fail', name: '上次失败', count: siteDist.fail, color: '#f43f5e' },
      ];
    }
    let done = 0;
    let skip = 0;
    let fail = 0;
    let todo = 0;
    for (const s of sites) {
      if (s.skip) skip += 1;
      else if (s.done_today) done += 1;
      else if (s.ok === false) fail += 1;
      else todo += 1;
    }
    return [
      { key: 'all', name: '今日已签', count: done, color: '#10b981' },
      { key: 'todo', name: '今日待跑', count: todo, color: '#f59e0b' },
      { key: 'skip', name: '今日跳过', count: skip, color: '#64748b' },
      { key: 'fail', name: '上次失败', count: fail, color: '#f43f5e' },
    ];
  }, [siteDist, sites]);

  /** 通用图形视图用的切片 */
  const distSlices = useMemo(
    () => distributionData.map((d) => ({ label: d.name, value: d.count, color: d.color })),
    [distributionData]
  );
  const distTotal = useMemo(() => distSlices.reduce((a, s) => a + s.value, 0), [distSlices]);

  return (
    <div className="space-y-4">
      {/* §4.100：页头从 Hero 卡里提出来，与其它页面统一成「画布上的 h1 + 副标题」。
          之前标题在卡内 p-5 里，h1 顶边比别的页面低 21px，切页时标题会往下跳。 */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-[20px] font-bold tracking-tight text-ink">签到中心</h1>
          <p className="text-[12px] text-muted">
            全站批量签到 · 自动打码与失败抢救 · 校验「今日已达标」而非仅登录
          </p>
        </div>
      </div>

      {/* Hero Checkin Console Banner */}
      <div className="apple-card relative overflow-hidden p-4 sm:p-5">
        <div className="pointer-events-none absolute -right-12 -top-12 h-40 w-40 rounded-full bg-violet-500/10 blur-2xl" />
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="min-w-0 space-y-2">
            <div className="flex flex-wrap items-center gap-2">
              {status?.running || runningManual ? (
                <Pill tone="info">
                  <RefreshCw size={11} className="animate-spin" />
                  正在分批签到…
                </Pill>
              ) : (
                <Pill tone={doneSites > 0 ? 'ok' : 'neutral'}>
                  今日完成 {completionPct.toFixed(0)}%
                </Pill>
              )}
              {manualCount > 0 && <Pill tone="warn">需人工过码 {fmtInt(manualCount)} 站</Pill>}
              {(status?.normal_tokens || 0) > 0 && (
                <Pill tone="ok">常规池约 {fmtCompact(status?.normal_tokens)} Token</Pill>
              )}
              {(status?.big_count || 0) > 0 && (
                <Pill tone="purple">
                  公益大额 {fmtInt(status?.big_count)} 站（约 {fmtCompact(status?.big_tokens)}）
                </Pill>
              )}
              {cmInfo?.configured && (
                <Pill tone="purple">
                  CapMonster{cmInfo.balance != null ? ` $${cmInfo.balance.toFixed(2)}` : ' 已配置'}
                </Pill>
              )}
            </div>
            <div className="flex items-center gap-3">
              {/* §4.119：进度条只有 width 会变，`transition-all` 会把 background/gradient
                  之类无关属性也一并补间。收窄到 width。 */}
              <div className="h-2 w-48 overflow-hidden rounded-full bg-elevated sm:w-64">
                {/* §4.237：`rg-bar` 只供 index.css 做省电/关动效门控（transition: none），
                    正常态仍走这里的 duration-300；width 是 layout 属性，补间每帧重排。 */}
                <div
                  className="rg-bar h-full rounded-full bg-gradient-to-r from-emerald-500 to-teal-400 transition-[width] duration-300 ease-out"
                  style={{ width: `${completionPct}%` }}
                />
              </div>
              <span className="text-[12px] tabular-nums text-muted">
                {fmtInt(doneSites)} / {fmtInt(totalSites)} 站今日已达标
              </span>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <AppleCheckbox checked={dry} onChange={setDry} label="确认模式(只登录)" />
            <button
              type="button"
              className="btn-apple-secondary"
              onClick={() => setShowAutoPanel((v) => !v)}
            >
              <Sparkles size={14} className="text-sky-500" />
              抢救与打码
            </button>
            <button
              type="button"
              className="btn-apple-secondary"
              onClick={() => setShowCookieModal(true)}
            >
              <Cookie size={14} className="text-amber-500" />
              导入 Cookie
            </button>
            <button
              type="button"
              className="btn-apple-secondary"
              onClick={() => void loadManual(true)}
            >
              <ShieldAlert size={14} className="text-rose-500" />
              人工过码{manualCount > 0 ? ` (${manualCount})` : ''}
            </button>
            <button
              type="button"
              className="btn-apple-secondary"
              disabled={!!status?.running || runningManual}
              title="忽略今日已签冷却，全部重新校验一遍"
              onClick={() => void runCheckin([], true)}
            >
              <Flame size={13.5} className="text-amber-500" />
              强制重签
            </button>
            <button
              type="button"
              className="btn-apple-primary"
              disabled={!!status?.running || runningManual}
              onClick={() => void runCheckin([], false)}
            >
              <Play size={13.5} />
              {status?.running || runningManual ? '执行中…' : '立即全站签到'}
            </button>
          </div>
        </div>
      </div>

      {/* Collapsible Automation, Rescue & CapMonster Deck (Matches Python checkin page) */}
      {showAutoPanel && (
        <div className="apple-card overflow-hidden">
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
            <div>
              <h2 className="text-[14px] font-semibold text-ink">自动抢救 · 自动注册 · CapMonster 打码</h2>
              <p className="text-[11.5px] text-muted">与 gateway_config.json / checkin_config.json 共享自动化参数</p>
            </div>
            <div className="flex gap-2">
              <button type="button" className="btn-apple-secondary text-[12px]" onClick={() => void triggerFailover()}>
                <Bot size={13.5} /> 浏览器自动过码(CDP)
              </button>
              <button type="button" className="btn-apple-primary text-[12px]" onClick={() => void triggerRescue()}>
                <Sparkles size={13.5} /> 立即抢救一轮
              </button>
            </div>
          </div>
          <div className="grid grid-cols-1 gap-4 p-4 lg:grid-cols-2">
            <div className="space-y-3">
              <div className="flex items-center justify-between rounded-xl border border-hairline/65 bg-elevated/55 px-3.5 py-2.5">
                <div>
                  <div className="text-[12.5px] font-semibold text-ink">自动抢救失败站</div>
                  <div className="text-[11px] text-muted">失败站自动重试与浏览器救活</div>
                </div>
                <AppleSwitch
                  label="自动抢救失败站"
                  checked={autoCfg.rescue}
                  onChange={(v) => void patchAuto({ rescue: v })}
                />
              </div>
              <div className="flex items-center justify-between rounded-xl border border-hairline/65 bg-elevated/55 px-3.5 py-2.5">
                <div>
                  <div className="text-[12.5px] font-semibold text-ink">自动注册新站账号</div>
                  <div className="text-[11px] text-muted">新站自动注册并入池（默认关闭）</div>
                </div>
                <AppleSwitch
                  label="自动注册新站账号"
                  checked={autoCfg.register}
                  onChange={(v) => void patchAuto({ register: v })}
                />
              </div>
              <div className="flex items-center justify-between rounded-xl border border-hairline/65 bg-elevated/55 px-3.5 py-2.5">
                <div>
                  <div className="text-[12.5px] font-semibold text-ink">失效密钥自愈 (Renew Keys)</div>
                  <div className="text-[11px] text-muted">检测到 401/403 自动重登刷新令牌</div>
                </div>
                <AppleSwitch
                  label="失效密钥自愈"
                  checked={autoCfg.renew_keys}
                  onChange={(v) => void patchAuto({ renew_keys: v })}
                />
              </div>
            </div>

            <div className="space-y-3">
              <div className="rounded-xl border border-hairline/65 bg-elevated/55 p-3.5">
                <div className="text-[12.5px] font-semibold text-ink">每日自动注册上限</div>
                <div className="mt-2 flex items-center gap-2">
                  <input
                    aria-label="每日自动注册上限"
                    type="number"
                    min={1}
                    max={500}
                    value={regCapInput}
                    onChange={(e) => setRegCapInput(e.target.value)}
                    className="h-8 w-24 rounded-[10px] border border-hairline bg-surface px-2.5 font-mono text-[12px] text-ink outline-none"
                  />
                  <button
                    type="button"
                    className="btn-apple-secondary text-[12px]"
                    onClick={() =>
                      void patchAuto({
                        register_per_day: Math.max(1, parseInt(regCapInput, 10) || 20),
                      })
                    }
                  >
                    保存上限
                  </button>
                  <span className="text-[11.5px] text-muted">当前 {autoCfg.register_per_day}/日</span>
                </div>
              </div>

              <div className="rounded-xl border border-hairline/65 bg-elevated/55 p-3.5">
                <div className="flex items-center justify-between">
                  <span className="text-[12.5px] font-semibold text-ink">CapMonster 自动过码 Key</span>
                  <span className="text-[11.5px] text-muted">
                    {cmInfo?.configured
                      ? `已配置${cmInfo.balance != null ? ` · 余额 $${cmInfo.balance.toFixed(2)}` : ''}`
                      : '未配置'}
                  </span>
                </div>
                <div className="mt-2 flex items-center gap-2">
                  <input
                    aria-label="CapMonster API Key"
                    type="password"
                    value={cmKey}
                    onChange={(e) => setCmKey(e.target.value)}
                    placeholder="输入新 CapMonster API Key…"
                    className="h-8 min-w-0 flex-1 rounded-[10px] border border-hairline bg-surface px-2.5 font-mono text-[12px] text-ink outline-none"
                  />
                  <button type="button" className="btn-apple-primary text-[12px]" onClick={() => void saveCapmonster()}>
                    保存 Key
                  </button>
                </div>
              </div>

              {(rescueJob?.output || failoverJob?.output) && (
                <div className="rounded-xl border border-hairline/65 bg-surface p-2.5 font-mono text-[11px] text-muted">
                  {rescueJob?.state === 'running' && <div>[自动抢救] 正在运行…</div>}
                  {failoverJob?.state === 'running' && <div>[浏览器接管] 正在运行…</div>}
                  {rescueJob?.output && <div className="line-clamp-2">{rescueJob.output}</div>}
                  {failoverJob?.output && <div className="line-clamp-2">{failoverJob.output}</div>}
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {/* 状态接口失败：顶部统计会停在 0，和「今天确实没签到」长一样，必须显式说出来 */}
      {statusPhase === 'error' && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-rose-500/35 bg-rose-500/[0.07] px-3.5 py-2.5">
          <div className="flex items-center gap-2 text-[12.5px] text-rose-600 dark:text-rose-300">
            <AlertTriangle size={14} />
            <span>
              签到统计读取失败，下面四个数字可能是 0 或旧值
              {status ? '（上一次成功读取的数据仍在显示）' : ''}。
            </span>
          </div>
          <button
            type="button"
            className="btn-apple-ghost shrink-0 text-[12px]"
            onClick={() => void loadStatus()}
            /* §4.196：同页下方还有 `ErrorState`（签到站点列表）也带「重试」，
               两处同时失败时名字会撞；这里限定为「签到统计」。 */
            aria-label="重试：重新读取签到统计"
          >
            重试
          </button>
        </div>
      )}

      {/* 4 Bento KPI Cards */}
      {/* §4.90：四张卡原先要到 xl(1280) 才并成一行，960~1279 全是 2 列 2 行。
          实测 900px 下四列每张卡 146px，四个标签（配置站点总数 / 今日签到成功 /
          今日折算入账 / 连续异常站点）零截断；768px 才截，故闸门放在 900px。 */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4 min-[900px]:grid-cols-4">
        <StatCard
          label="配置站点总数"
          value={<Num value={status?.sites} fmt={fmtCompact} />}
          hint={`状态追踪记录 ${fmtCompact(status?.state_sites)} 条`}
          tone="blue"
          icon={Server}
        />
        <StatCard
          label="今日签到成功"
          value={<Num value={status?.ok_today} fmt={fmtCompact} />}
          hint={status?.running ? '分批任务运行中…' : `状态记录 ${fmtCompact(status?.state_sites)} 条`}
          tone="green"
          icon={CheckCircle2}
          aurora
        />
        <StatCard
          label="今日折算入账"
          value={<Num value={status?.today_in} fmt={fmtCompact} />}
          hint={
            (status?.normal_balance || 0) > 0
              ? `常规余额 $${fmtCompact(status?.normal_balance)} · 约 ${fmtCompact(status?.normal_tokens)} Token`
              : '按各站汇率折算合计额度'
          }
          tone="violet"
          icon={Coins}
          aurora
        />
        <StatCard
          label="连续异常站点"
          value={<Num value={status?.failing} fmt={fmtCompact} />}
          hint={(status?.failing || 0) > 0 ? '连续失败 ≥3 次需排查凭据' : '全部站点运行健康'}
          tone={(status?.failing || 0) > 0 ? 'red' : 'green'}
          icon={AlertTriangle}
        />
      </div>

      {/* Middle Row: Status Distribution Chart + Live Run Stream */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1fr_1.45fr]">
        <div className="apple-card flex flex-col overflow-hidden">
          <div className="flex items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
            <div className="min-w-0">
              <h2 className="text-[14px] font-semibold text-ink">当前清单状态分布</h2>
              <p className="truncate text-[11.5px] text-muted">
                {siteDist
                  ? `全部 ${fmtInt(siteTotal)} 个站点状态统计`
                  : `基于当前页 ${fmtInt(sites.length)} 个站点状态统计`}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-2">
              <SegmentedControl<'bar' | 'column' | 'donut'>
                ariaLabel="状态分布图表形态"
                options={[
                  { value: 'bar', label: '柱状' },
                  { value: 'column', label: '竖排' },
                  { value: 'donut', label: '环形' },
                ]}
                value={distView}
                onChange={setDistView}
              />
              <CalendarCheck size={16} className="text-violet-500" />
            </div>
          </div>
          <div className="h-[220px] p-4">
            {!distributionData.some((d) => d.count > 0) ? (
              <EmptyState title="暂无站点状态数据" desc="加载 checkin_config.json 后展示分布" />
            ) : distView === 'donut' ? (
              <DonutView
                rows={distSlices}
                fmt={fmtInt}
                centerLabel="站点总数"
                centerValue={fmtInt(distTotal)}
              />
            ) : distView === 'column' ? (
              <ColumnView rows={distSlices} fmt={fmtInt} />
            ) : (
              <ResponsiveContainer width="100%" height="100%">
                <BarChart
                  /* §4.202：这张卡的图表有三种形态（柱状 / 竖排 / 环形），名字跟着形态走，
                     否则读屏在同一个位置听到三种不同的东西却没有一个说得出它是什么。
                     attrs 会被 recharts spread 到生成的 <svg> 上。 */
                  role="img"
                  aria-label="当前清单状态分布柱状图"
                  data={distributionData}
                  margin={{ top: 8, right: 10, left: -18, bottom: 0 }}
                  barCategoryGap="28%"
                >
                  <CartesianGrid strokeDasharray="3 3" stroke="rgba(128,128,145,0.16)" vertical={false} />
                  <XAxis dataKey="name" tick={{ fontSize: 11.5, fill: 'rgb(var(--c-muted))' }} axisLine={false} tickLine={false} />
                  <YAxis tick={{ fontSize: 11, fill: 'rgb(var(--c-muted))' }} axisLine={false} tickLine={false} allowDecimals={false} />
                  <Tooltip
                    cursor={{ fill: 'rgba(128,128,145,0.08)' }}
                    contentStyle={{
                      borderRadius: 12,
                      border: '1px solid rgb(var(--c-border))',
                      backgroundColor: 'rgb(var(--c-surface))',
                      color: 'rgb(var(--c-ink))',
                      fontSize: 12,
                    }}
                    formatter={(v: any) => [fmtInt(Number(v)) + ' 站', '数量']}
                  />
                  <Bar
                    dataKey="count"
                    radius={[6, 6, 0, 0]}
                    maxBarSize={42}
                    isAnimationActive={false}
                    onClick={(d: any) => {
                      if (d?.key) {
                        setSiteFilter(d.key);
                        setSiteOffset(0);
                      }
                    }}
                    className="cursor-pointer"
                  >
                    {distributionData.map((entry) => (
                      <Cell key={entry.name} fill={entry.color} fillOpacity={0.9} />
                    ))}
                  </Bar>
                </BarChart>
              </ResponsiveContainer>
            )}
          </div>
        </div>

        <div className="apple-card flex flex-col overflow-hidden">
          <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-3">
            <div>
              <h2 className="text-[14px] font-semibold text-ink">本轮签到流水</h2>
              <p className="text-[11.5px] text-muted">
                {status?.running ? '正在实时写入结果…' : `最近 ${fmtInt((status?.recent || []).length)} 条执行结果`}
              </p>
            </div>
            <AppleCheckbox checked={onlyFail} onChange={setOnlyFail} label="只看失败" />
          </div>
          {/* §4.82：这张卡在 lg（1024px）以上被放进 grid-cols-[1fr_1.45fr] 的右列，
              1024 窗口下整张卡只有 430px、滚动区 420px，而 5 列原来合计 540.5px
              ——1024~1220 区间内一直横向滚动（1024 溢 121px、1180 溢 29px）。
              窄列 max-w 用 lg:/xl: 两档收：断点与上面那个 grid 的 lg 完全重合，
              所以「单列时宽松、双列时收紧」不会出现第三种状态。
              收法同 §4.81 账号运维表：横向 padding 每列收 2~4px。
              1024 窗口实测 540.5 → 420 归零；截断文本由 lib/auto-title.ts 悬停兜住。 */}
          <div className="max-h-[220px] flex-1 overflow-auto">
            {!recentRows.length ? (
              <EmptyState
                title="暂无本轮执行记录"
                desc="点击右上角「立即全站签到」即可实时查看各站返奖与状态"
                action={
                  <button
                    type="button"
                    className="btn-apple-secondary text-[11.5px]"
                    onClick={() => void runCheckin([], false)}
                  >
                    <Play size={12} /> 立即试跑一轮
                  </button>
                }
              />
            ) : (
<table aria-label="本轮签到流水" className="w-full border-collapse text-[12px]">
                <thead>
                  <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                    <th className="sticky top-0 bg-surface px-2 py-2">站点</th>
                    <th className="sticky top-0 bg-surface px-2 py-2">结果</th>
                    <th className="sticky top-0 bg-surface px-2 py-2">详情</th>
                    <th className="sticky top-0 bg-surface px-2 py-2 text-right">入账</th>
                    <th className="sticky top-0 bg-surface px-2.5 py-2">时间</th>
                  </tr>
                </thead>
                <tbody>
                  {recentRows.map((r, i) => (
                    <tr
                      key={`${r.name}-${i}`}
                      className="border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55"
                    >
                      <td className="max-w-[140px] truncate px-2 py-2 font-semibold text-ink lg:max-w-[96px] xl:max-w-[130px]">
                        {r.name}
                      </td>
                      <td className="px-2 py-2">
                        <Pill tone={r.ok ? 'ok' : 'bad'}>{r.ok ? '成功' : '失败'}</Pill>
                      </td>
                      <td className="max-w-[180px] truncate px-2 py-2 text-muted lg:max-w-[112px] xl:max-w-[160px]">
                        {r.message || ''}
                      </td>
                      <td className="px-2 py-2 text-right font-mono font-semibold tabular-nums text-emerald-600 dark:text-emerald-400">
                        {r.today_in > 0 ? `+${fmtCompact(r.today_in)}` : '—'}
                      </td>
                      <td className="whitespace-nowrap px-2.5 py-2 font-mono text-[11.5px] text-muted">
                        {fmtClock(r.ts)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </div>
      </div>

      {/* Collapsible Manual Captcha Panel */}
      {showManual && (
        <div className="apple-card overflow-hidden">
          <div className="flex flex-wrap items-center gap-2 border-b border-hairline/70 px-4 py-3">
            <div>
              <h2 className="text-[14px] font-semibold text-ink">需人工过码站点</h2>
              <p className="text-[11.5px] text-muted">
                {filteredManual.length} / {manualCount} 个站点需要浏览器验证码或手动登录
              </p>
            </div>
            <div className="flex-1" />
            <label className="flex h-[30px] w-44 items-center gap-1.5 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 text-muted">
              <Search size={13} />
              <input
                type="search"
                value={manualQ}
                onChange={(e) => setManualQ(e.target.value)}
                aria-label="过滤手动验证站点"
                placeholder="过滤站点"
                className="min-w-0 flex-1 bg-transparent text-[12px] text-ink outline-none"
              />
            </label>
            <button
              type="button"
              className="btn-apple-primary text-[11.5px]"
              onClick={() => void manualOpenAll()}
            >
              一键全部打开并复制账密
            </button>
            <button
              type="button"
              className="btn-apple-secondary text-[11.5px]"
              onClick={() => void triggerFailover()}
            >
              CDP 自动填表
            </button>
            <button type="button" className="btn-apple-ghost text-[11.5px]" onClick={() => setShowManual(false)}>
              收起
            </button>
          </div>
          <div className="max-h-[300px] overflow-auto">
            {!filteredManual.length ? (
              <EmptyState title="没有需要人工过码的站点" desc="今天需手工验证的站点已清空" />
            ) : (
<table aria-label="需人工过码站点" className="w-full border-collapse text-[12.5px]">
                <thead>
                  <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                    <th className="sticky top-0 bg-surface px-4 py-2">站点与登录入口</th>
                    <th className="sticky top-0 bg-surface px-3 py-2">账号</th>
                    <th className="sticky top-0 bg-surface px-3 py-2">密码</th>
                    <th className="sticky top-0 bg-surface px-3 py-2">拦截原因</th>
                    <th className="sticky top-0 bg-surface px-4 py-2 text-right">操作</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredManual.map((x) => (
                    <tr key={x.name} className="border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55">
                      <td className="px-4 py-2">
                        <div className="font-semibold text-ink">{x.name}</div>
                        <div className="font-mono text-[11px] text-muted">{x.login_page || ''}</div>
                      </td>
                      <td className="px-3 py-2 font-mono text-[12px] text-ink">{x.username || ''}</td>
                      <td className="px-3 py-2 font-mono text-[12px] text-muted">{x.password || ''}</td>
                      <td className="max-w-[200px] truncate px-3 py-2 text-muted">{x.reason || ''}</td>
                      <td className="px-4 py-2 text-right">
                        <div className="inline-flex gap-1.5">
                          <button
                            type="button"
                            className="btn-apple-secondary text-[11.5px]"
                            onClick={() => void openSingleManual(x)}
                          >
                            <ExternalLink size={12} /> 打开并复制
                          </button>
                          <button
                            type="button"
                            className="btn-apple-ghost text-[11.5px]"
                            onClick={() => void triggerFailover(x.name)}
                          >
                            CDP
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </div>
      )}

      {/* Paginated Site Inventory */}
      <div className="apple-card overflow-hidden">
        <div className="flex flex-wrap items-center gap-2.5 border-b border-hairline/70 px-4 py-3">
          <div>
            <h2 className="text-[14px] font-semibold text-ink">签到站点清单</h2>
            <p className="text-[11.5px] text-muted">共 {fmtInt(siteTotal)} 个匹配站点 · 支持单站立即补签</p>
          </div>
          <div className="flex-1" />
          <SegmentedControl
            ariaLabel="签到状态筛选"
            value={siteFilter}
            onChange={(f) => {
              setSiteFilter(f);
              setSiteOffset(0);
            }}
            options={[
              { value: 'all', label: '全部' },
              { value: 'todo', label: '今日未跑' },
              { value: 'skip', label: '已跳过' },
              { value: 'fail', label: '失败' },
              { value: 'human', label: '人机窗' },
              { value: 'gateway', label: '转发组' },
              { value: 'big', label: '公益大额' },
            ]}
          />
          <label className="flex h-[30px] w-44 items-center gap-1.5 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 text-muted">
            <Search size={13} />
            <input
              aria-label="搜索站点名"
              type="search"
              value={siteQ}
              onChange={(e) => {
                setSiteQ(e.target.value);
                setSiteOffset(0);
              }}
              placeholder="搜索站点名"
              className="min-w-0 flex-1 bg-transparent text-[12px] text-ink outline-none"
            />
          </label>
        </div>

        <div className="max-h-[430px] overflow-auto">
          {sitesPhase === 'loading' && !sites.length ? (
            <LoadingState text="正在加载签到站点…" />
          ) : sitesPhase === 'error' && !sites.length ? (
            <ErrorState desc="签到站点列表没能取到。" onRetry={() => void loadSites()} />
          ) : !sites.length ? (
            <EmptyState title="没有匹配的签到站点" desc="尝试切换筛选条件或清除搜索关键词" />
          ) : (
<table aria-label="签到站点清单" className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                  <th className="sticky top-0 bg-surface px-3 py-2.5">站点 / 域名</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5 text-right">账号</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5 text-right">余额</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5">状态</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5">最近消息</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5 text-right">冷却</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5 text-right">操作</th>
                </tr>
              </thead>
              <tbody>
                {sites.map((x) => {
                  const isBig = (x.balance || 0) > 500000;
                  return (
                  <tr
                    key={x.name}
                    className="border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55"
                  >
                    <td className="px-3 py-2.5">
                      <div className="max-w-[110px] truncate font-semibold text-ink" title={x.name}>
                        {x.name}
                        {isBig && (
                          <span className="ml-1.5 rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-600 dark:text-amber-400">
                            大额
                          </span>
                        )}
                      </div>
                      <div className="max-w-[150px] truncate font-mono text-[10.5px] text-muted" title={x.base_url || ''}>
                        {(x.base_url || '').replace(/^https?:\/\//, '')}
                      </div>
                    </td>
                    <td className="px-2.5 py-2.5 text-right font-mono tabular-nums text-ink">{x.accounts}</td>
                    <td className="px-2.5 py-2.5 text-right font-mono tabular-nums">
                      {x.balance != null && x.balance > 0 ? (
                        <div className="inline-block text-right">
                          <div className={`text-[12px] font-semibold ${isBig ? 'text-amber-500' : 'text-ink'}`}>
                            {isBig ? fmtCompact(x.balance) : `$${x.balance >= 100 ? x.balance.toFixed(0) : x.balance.toFixed(2)}`}
                          </div>
                          <div className="text-[10.5px] text-muted">
                            约 {fmtCompact(x.est_tokens || 0)}
                            {(x.today_in || 0) > 0 && (
                              <span className="ml-1 text-emerald-500">+{fmtCompact(x.today_in)}</span>
                            )}
                          </div>
                        </div>
                      ) : (x.today_in || 0) > 0 ? (
                        <span className="text-[11.5px] text-emerald-500">+{fmtCompact(x.today_in)}</span>
                      ) : (
                        <span className="text-muted">—</span>
                      )}
                    </td>
                    <td className="whitespace-nowrap px-2.5 py-2.5">
                      {x.human_until ? (
                        <span title={`人机验证窗口至 ${x.human_until}，期间不自动签到`}>
                          <Pill tone="warn">人机窗 · {x.human_until.slice(5)}</Pill>
                        </span>
                      ) : x.skip ? (
                        <Pill>今日跳过</Pill>
                      ) : x.need_manual ? (
                        <Pill tone="warn">需人工过码</Pill>
                      ) : x.done_today ? (
                        <Pill tone="ok">已签到</Pill>
                      ) : x.ok === false ? (
                        <Pill tone="bad">上次失败</Pill>
                      ) : (
                        <Pill tone="warn">待跑</Pill>
                      )}
                    </td>
                    <td className="max-w-[150px] truncate px-2.5 py-2.5 text-muted">
                      <div className="truncate" title={x.msg || ''}>{x.msg || '—'}</div>
                      {x.last_run && <div className="font-mono text-[10px]">{x.last_run}</div>}
                    </td>
                    <td className="px-2.5 py-2.5 text-right font-mono tabular-nums text-muted">
                      {x.cool_left_s > 0 ? `${Math.round(x.cool_left_s / 60)}m` : '—'}
                    </td>
                    <td className="px-3 py-2.5 text-right">
                      <button
                        type="button"
                        disabled={runningSite === x.name || !!status?.running}
                        onClick={() => void runCheckin([x.name], true)}
                        /* §4.172 `hover:text-sky-600` 在深色是「越悬越暗」：sky-600 在
                           obsidian surface 4.41 / forest elevated 3.33 / nord 2.11，
                           悬停反而跌破阈值；补 `dark:hover:text-sky-300`（全主题 ≥8.19）。 */
                        className="btn-apple-ghost px-2 py-1 text-[11.5px] text-sky-500 hover:text-sky-600 dark:hover:text-sky-300"
                      >
                        <RotateCw size={12} className={runningSite === x.name ? 'animate-spin' : ''} />
                        {runningSite === x.name ? '执行中' : '重签'}
                      </button>
                    </td>
                  </tr>
                );
                })}
              </tbody>
            </table>
          )}
        </div>

        <div className="flex items-center justify-between border-t border-hairline/70 px-4 py-2.5 text-[12px] text-muted tabular-nums">
          <span>
            {sites.length ? `第 ${siteOffset + 1}–${siteOffset + sites.length} 条 · 共 ${fmtInt(siteTotal)} 站` : '0 条'}
          </span>
          <div className="flex gap-2">
            <button
              type="button"
              className="btn-apple-secondary px-3 py-1 text-[11.5px]"
              disabled={siteOffset <= 0}
              onClick={() => setSiteOffset((o) => Math.max(0, o - 120))}
            >
              上一页
            </button>
            <button
              type="button"
              className="btn-apple-secondary px-3 py-1 text-[11.5px]"
              disabled={sites.length < 120}
              onClick={() => setSiteOffset((o) => o + 120)}
            >
              下一页
            </button>
          </div>
        </div>
      </div>

      {/* Cookie Import Modal */}
      {showCookieModal && (
        <div
          /* §4.130：Cookie 导入弹层补对话框语义（标题 h3 在下面，用 aria-labelledby 指过去）。
             §4.132：补入场动画 —— 遮罩 rg-veil 160ms 先压暗，面板 sheetIn 220ms 落下。 */
          role="dialog"
          aria-modal="true"
          aria-labelledby="rg-cookie-title"
          className="rg-veil fixed inset-0 z-[75] grid place-items-center bg-black/40 p-4 backdrop-blur-sm"
          onClick={() => setShowCookieModal(false)}
        >
          <div
            ref={cookiePanelRef}
            tabIndex={-1}
            className="apple-glass w-full max-w-[480px] rounded-2xl p-5 outline-none [animation:sheetIn_220ms_cubic-bezier(0.33,1,0.68,1)]"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <KeyRound size={16} className="text-amber-500" />
                <h2 id="rg-cookie-title" className="text-[15px] font-semibold text-ink">
                  导入站点 Cookie 凭据
                </h2>
              </div>
              <button
                type="button"
                title="关闭"
                aria-label="关闭 Cookie 凭据弹层"
                className="btn-apple-ghost h-6 w-6 p-0"
                onClick={() => setShowCookieModal(false)}
              >
                <X size={15} />
              </button>
            </div>
            <p className="mt-1.5 text-[12px] leading-relaxed text-muted">
              部分站点（如 tokenfaucet）使用浏览器会话 Cookie 鉴权。粘贴后自动备份并写入 <code>checkin_config.json</code>。
            </p>
            {/* §4.216：全站表单框圆角统一 10px（与 btn-apple-* 同档）。这里原来是
                rounded-xl（12px）—— 同一个弹层里的按钮是 10px，输入框比按钮更圆。 */}
            <textarea
              value={cookieTxt}
              onChange={(e) => setCookieTxt(e.target.value)}
              rows={5}
              autoFocus
              aria-label="站点 Cookie 凭据"
              placeholder="new_api_refresh=...; new_api_has_session=1"
              className="mt-3 w-full resize-y rounded-[10px] border border-hairline bg-elevated/80 p-3 font-mono text-[12px] text-ink outline-none focus:border-sky-500 focus:bg-surface focus:ring-2 focus:ring-sky-500/20"
            />
            <div className="mt-4 flex justify-end gap-2">
              <button type="button" className="btn-apple-ghost" onClick={() => setShowCookieModal(false)}>
                取消
              </button>
              <button type="button" className="btn-apple-primary" onClick={() => void saveCookie()}>
                保存并写入
              </button>
            </div>
          </div>
        </div>
      )}
      <RandomCheckinAndPythonRescueCard onToast={onToast} onAskKey={onAskKey} />
    </div>
  );
}
