import { useCallback, useEffect, useState } from 'react';
import { CircleCheck, Globe, Network, RefreshCw, Shield } from 'lucide-react';
import { Bar, BarChart, CartesianGrid, Cell, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts';
import { api, getEntryKey, post } from '../lib/api';
import { fmtClock, fmtCompact, fmtInt, fmtMs } from '../lib/format';
import type { ProxyStateResponse } from '../types';
import { EmptyState, ErrorState, LoadingState, Pill, SegmentedControl, StatCard } from '../components/Controls';
import { LocalProxyForwardCard } from '../components/AdvancedPanels';
import { Num } from '../components/overview/CountUp';

export function PoolPage({
  hmsIpMode,
  onReloadStats,
  onToast,
  onAskKey,
}: {
  hmsIpMode?: string | null;
  onReloadStats: () => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
}) {
  const [data, setData] = useState<ProxyStateResponse | null>(null);
  /** 'loading' | 'ok' | 'error'：代理池首屏加载慢，别让「暂无可用样本」冒充「还在拉」 */
  const [phase, setPhase] = useState<'loading' | 'ok' | 'error'>('loading');
  const [target, setTarget] = useState('20');
  const [busyFetch, setBusyFetch] = useState(false);
  const [busyVerify, setBusyVerify] = useState(false);

  const [probeUrl, setProbeUrl] = useState('https://www.cloudflare.com/cdn-cgi/trace');
  const [probeRegion, setProbeRegion] = useState('');
  const [probeCount, setProbeCount] = useState(3);
  const [probingEgress, setProbingEgress] = useState(false);
  const [probeRows, setProbeRows] = useState<
    Array<{
      ok: boolean;
      proxy: string;
      status: number;
      ms: number;
      ip?: string;
      country?: string;
      colo?: string;
      preview?: string;
      error?: string;
    }>
  >([]);

  const load = useCallback(async () => {
    try {
      const [d, t] = await Promise.all([
        api<ProxyStateResponse>('/api/proxy'),
        api<{ pool_cn_target?: number }>('/api/proxy/target').catch(() => ({ pool_cn_target: 20 })),
      ]);
      setData(d);
      if (t?.pool_cn_target != null) setTarget(String(t.pool_cn_target));
      setPhase('ok');
    } catch {
      setPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const requireKey = () => {
    if (!getEntryKey()) {
      onToast('请先设置网关入口密钥', 'warn');
      onAskKey();
      return false;
    }
    return true;
  };

  const setScope = async (scope: string) => {
    if (!requireKey()) return;
    try {
      await post('/api/proxy/scope', { scope });
      onToast('出口区域作用域已更新');
      await load();
    } catch (e: any) {
      onToast(e?.message || '切换失败', 'bad');
    }
  };

  const saveTarget = async () => {
    if (!requireKey()) return;
    const n = Math.max(1, parseInt(target, 10) || 20);
    try {
      const r = await post<{ pool_cn_target: number }>('/api/proxy/target', { pool_cn_target: n });
      setTarget(String(r.pool_cn_target));
      onToast(`已设置国内采集达标阈值：${r.pool_cn_target} 个`);
    } catch (e: any) {
      onToast(e?.message || '保存失败', 'bad');
    }
  };

  const setHmsMode = async (ip_mode: string) => {
    if (!requireKey()) return;
    try {
      await post('/api/groups/hms_100milionseek', { ip_mode });
      onToast(
        `100milionseek 出口策略：${
          ip_mode === 'direct' ? '本机直连' : ip_mode === 'proxy' ? '每 key 换 IP' : '自动'
        }`
      );
      onReloadStats();
      await load();
    } catch (e: any) {
      onToast(e?.message || '切换失败', 'bad');
    }
  };

  const runFetch = async (verify: boolean) => {
    if (!requireKey()) return;
    if (verify) setBusyVerify(true);
    else setBusyFetch(true);
    try {
      const r = await post<{ fetched?: number; verified?: number; total?: number }>(
        '/api/proxy/refresh',
        { verify, limit: verify ? 300 : 600 }
      );
      onToast(
        verify
          ? `测速完成，可用 ${r.verified || 0} 个`
          : `已入池 ${fmtInt(r.total || r.fetched || 0)} 个出口`
      );
      await load();
    } catch (e: any) {
      onToast(e?.message || '操作失败', 'bad');
    } finally {
      setBusyFetch(false);
      setBusyVerify(false);
    }
  };

  const blacklist = async (url: string, hours: number) => {
    if (!requireKey()) return;
    try {
      await post('/api/proxy/blacklist', { url, hours });
      onToast(hours > 0 ? '已拉黑该出口 6 小时' : '已解除拉黑');
      await load();
    } catch (e: any) {
      onToast(e?.message || '操作失败', 'bad');
    }
  };

  const unblockAll = async () => {
    if (!requireKey()) return;
    const urls = (data?.blocked || []).map((b) => b.url);
    if (!urls.length) return;
    let ok = 0;
    for (const url of urls) {
      try {
        await post('/api/proxy/blacklist', { url, hours: 0 });
        ok += 1;
      } catch {
        /* continue */
      }
    }
    onToast(`已解除 ${ok} 个出口冷却`);
    await load();
  };

  const runEgressTest = async (explicitProxy?: string) => {
    setProbingEgress(true);
    try {
      const r = await post<{ results?: typeof probeRows }>('/api/proxy/test', {
        url: probeUrl.trim() || 'https://www.cloudflare.com/cdn-cgi/trace',
        proxy: explicitProxy || undefined,
        region: explicitProxy ? undefined : probeRegion || undefined,
        count: explicitProxy ? 1 : probeCount,
      });
      const rows = r.results || [];
      setProbeRows(rows);
      const okN = rows.filter((x) => x.ok).length;
      onToast(`出口实测完成：${okN}/${rows.length} 成功`, okN > 0 ? 'ok' : 'warn');
    } catch (e: any) {
      onToast(e?.message || '实测失败（请检查入口密钥）', 'bad');
    } finally {
      setProbingEgress(false);
    }
  };

  const s = data?.stats;
  const badN = Math.max(0, (s?.total || 0) - (s?.alive || 0));
  const countries = s?.countries || [];
  const topCountries = countries.slice(0, 10).map((c) => ({
    code: c.code || '未知',
    n: c.n,
  }));

  return (
    <div className="space-y-4">
      {phase === 'error' && (
        // 首屏没拉到代理池数据：给出明确原因 + 重试，而不是一张全空的卡片
        <div className="apple-card flex flex-wrap items-center justify-between gap-3 border-rose-500/30 px-4 py-3">
          <div>
            <b className="text-[13px] font-semibold text-rose-700 dark:text-rose-400">代理池状态未能加载</b>
            <p className="text-[11.5px] text-muted">检查网关是否可达、入口密钥是否有效，或稍后重试。</p>
          </div>
          <button
            type="button"
            className="btn-apple-ghost"
            onClick={() => void load()}
            /* §4.196：本页还有一个 `ErrorState`（代理池样本），两处同时报错时
               读屏器会听到两个一模一样的「重试」。带上各自的对象就不撞了。 */
            aria-label="重试：重新加载代理池状态"
          >
            重试
          </button>
        </div>
      )}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight text-ink">代理出口池</h1>
          <p className="text-[12px] text-muted">HTTP/SOCKS 自动适配 · 地区分布与延迟测速管理</p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {/* §4.212：这个内联控件是页头里唯一手写尺寸的输入组，原来 `py-1 text-[12px]`
              （4+4+18+1.6 = 27.6px），比同行的 `btn-apple-secondary`（32.35px）矮 4.75px，
              视觉上像被压扁了。改成 `py-1.5 text-[12.5px]`（6+6+18.75+1.6 = 32.35px），
              与两个邻居的 top/bottom 完全对齐，不硬编码高度。 */}
          <div className="flex items-center gap-1.5 rounded-[10px] border border-hairline bg-surface px-2.5 py-1.5 text-[12.5px]">
            <span className="text-muted">国内目标</span>
            <input
              aria-label="国内目标出口数量"
              type="number"
              min={1}
              max={5000}
              value={target}
              onChange={(e) => setTarget(e.target.value)}
              className="w-12 bg-transparent text-center font-mono font-semibold text-ink outline-none"
            />
            <button
              type="button"
              onClick={() => void saveTarget()}
              /* §4.151：`hover:underline` 切的是 text-decoration-line，这条属性
                 不可过渡，所以悬停永远硬跳。改成「常驻下划线但颜色透明，悬停
                 换成 currentColor」—— text-decoration-color 在 transition-colors
                 的覆盖范围内（实测 computed 含 text-decoration-color），于是
                 下划线是真的淡入。下划线一直占位，不产生任何布局位移。 */
              /* §4.215：18.8px 高的行内按钮，命中区纵向撑到 24px（视觉不变）。
                 它右邻「拉取新出口」32.35px 的按钮、左侧是「国内目标」输入框，
                 横向绝不能扩，只扩上下。 */
              className="rg-hit24 font-semibold text-sky-500 underline decoration-transparent transition-colors duration-150 hover:decoration-current"
            >
              保存
            </button>
          </div>
          <button
            type="button"
            className="btn-apple-secondary"
            disabled={busyFetch}
            onClick={() => void runFetch(false)}
          >
            <RefreshCw size={13.5} className={busyFetch ? 'animate-spin' : ''} />
            {busyFetch ? '拉取中…' : '拉取新出口'}
          </button>
          <button
            type="button"
            className="btn-apple-primary"
            disabled={busyVerify}
            onClick={() => void runFetch(true)}
          >
            {busyVerify ? '测速中…' : '测速验证'}
          </button>
        </div>
      </div>

      {/* §4.90：五个指标原先要到 lg(1024) 才并成一行，960~1023 这段（Tauri 默认
          最小宽度就在这区间）是 2 列 3 行，五张卡占掉 339px 高度，把下面「出口地域
          Top 10」与活跃节点表全推到首屏之外。960 窗口内容区 677px、每张卡 126px
          实测标签/数值/说明零截断，所以把并行的闸门提前到 960px。

          §4.210：但在 590px（871 主窗的内容宽）下这个闸门够不着，退回
          `sm:grid-cols-2`，5 张卡就变成 2 + 2 + 1 —— 最后一行只有一张卡占半宽、
          另半是空白，看起来像漏放了一块积木。奇数张卡在偶数列布局里必然落单，
          通栏是唯一整齐的收法：`sm:col-span-2` 让第 5 张在 2 列时占满整行，
          `lg:col-span-1` / `min-[960px]:col-span-1` 一归位就恢复单列，
          与上面四张对齐成 5 等分。实测 590px 下第 5 张 289→590、网格高 323→329
          （+6px，因为通栏后最小值字号走 --rg-fluid 的 clamp 上限 27px，
          而 289px 宽时是 22.5px）；960px 以上仍是 5×108px 一行。 */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-5 min-[960px]:grid-cols-5">
        <StatCard label="代理库存" value={<Num value={s?.total} fmt={fmtCompact} />} hint="含待验证节点" tone="slate" icon={Globe} />
        <StatCard
          label="可用出口"
          value={<Num value={s?.alive} fmt={fmtCompact} />}
          hint={`HTTP ${fmtCompact(data?.schemes?.http || 0)} · SOCKS ${fmtCompact(data?.schemes?.socks || 0)}`}
          tone={(s?.alive || 0) > 0 ? 'green' : 'amber'}
          icon={CircleCheck}
        />
        <StatCard label="国内出口 (CN)" value={<Num value={s?.cn} fmt={fmtCompact} />} hint="国内节点总数" tone="blue" icon={Network} />
        <StatCard label="海外出口" value={<Num value={s?.foreign} fmt={fmtCompact} />} hint="非 CN 地域节点" tone="violet" icon={Globe} />
        <StatCard
          label="冷却 / 待测"
          value={<Num value={badN} fmt={fmtCompact} />}
          hint={s?.last_refresh ? `同步于 ${fmtClock(s.last_refresh * 1000)}` : '每 30 分钟同步'}
          tone="amber"
          icon={Shield}
          className="sm:col-span-2 lg:col-span-1 min-[960px]:col-span-1"
        />
      </div>

      {/* 100milionseek Dedicated IP Mode Card (matches Python proxy_app.py) */}
      {/* §4.108：纵向由 py-3.5（14px）收到 py-3（12px），与同页上面的错误条
          （px-4 py-3）以及全站其它紧凑单行条一致。这条卡里是「标题 + 开关控件」
          单行，14px 的上下留白让它比错误条高 4px、比页面标准卡高 8px 的节奏更碎。 */}
      {hmsIpMode != null && (
        <div className="apple-card flex flex-wrap items-center justify-between gap-3 px-4 py-3">
          <div>
            <div className="flex items-center gap-2">
              {/* §4.107：卡内标题统一到 14px。 */}
              <h2 className="text-[14px] font-semibold text-ink">100milionseek 专属出口开关</h2>
              <Pill tone={hmsIpMode === 'direct' ? 'neutral' : 'info'}>
                {hmsIpMode === 'direct' ? '本机直连' : hmsIpMode === 'proxy' ? '每 key 换 IP' : '自动'}
              </Pill>
            </div>
            <p className="mt-0.5 text-[11.5px] text-muted">
              该组风控较严，单独控制本机直连 / 每 key 独立出口，不影响全局其它站点
            </p>
          </div>
          <SegmentedControl
            ariaLabel="该组独立出口模式"
            value={hmsIpMode || 'direct'}
            onChange={(v) => void setHmsMode(v)}
            options={[
              { value: 'direct', label: '本机直连' },
              { value: 'proxy', label: '每 key 换 IP' },
              { value: 'auto', label: '自动' },
            ]}
          />
        </div>
      )}

      <div className="apple-card overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
          <div>
            <h2 className="text-[14px] font-semibold text-ink">出口地域与国家 Top 10</h2>
            <p className="text-[11.5px] text-muted">仅调度所选作用域出口，减少上游异常风控</p>
          </div>
          <SegmentedControl
            ariaLabel="出口地域范围"
            value={data?.scope || 'cn'}
            onChange={(v) => void setScope(v)}
            options={[
              { value: 'cn', label: '仅国内' },
              { value: 'foreign', label: '仅海外' },
              { value: 'all', label: '全部' },
              { value: 'off', label: '直连不用代理' },
            ]}
          />
        </div>
        <div className="p-4">
          {!topCountries.length ? (
            <EmptyState title="暂无地区分布数据" desc="点击右上角「测速验证」后自动识别节点所在地区" />
          ) : (
            <div className="h-[190px]">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart
                  /* §4.202：recharts 会把这类 attrs 原样 spread 到它生成的 <svg> 上
                     （lib/util/types.js 的 SVGElementPropKeys 内含 role 与全套 aria-*），
                     所以名字挂在这里就是挂在图形本身，而不是外层的 div ——
                     挂 div 会把内部的图例、tooltip 一起从无障碍树里抹掉。 */
                  role="img"
                  aria-label="出口地域与国家 Top 10 柱状图"
                  data={topCountries}
                  margin={{ top: 6, right: 12, left: -14, bottom: 0 }}
                  barCategoryGap="24%"
                >
                  <CartesianGrid strokeDasharray="3 3" stroke="rgba(128,128,145,0.16)" vertical={false} />
                  <XAxis dataKey="code" tick={{ fontSize: 11, fill: 'rgb(var(--c-muted))' }} axisLine={false} tickLine={false} />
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
                    formatter={(v: any) => [fmtInt(Number(v)) + ' 节点', '数量']}
                  />
                  <Bar dataKey="n" radius={[5, 5, 0, 0]} maxBarSize={36} isAnimationActive={false}>
                    {topCountries.map((_, idx) => (
                      <Cell key={idx} fill={idx === 0 ? '#10b981' : '#0ea5e9'} fillOpacity={0.85} />
                    ))}
                  </Bar>
                </BarChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>
      </div>

      {(data?.blocked || []).length > 0 && (
        <div className="apple-card overflow-hidden">
          <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-3">
            <div>
              <h2 className="text-[14px] font-semibold text-ink">冷却中出口</h2>
              <p className="text-[11.5px] text-muted">{fmtInt(data?.blocked.length)} 个节点暂不参与选择</p>
            </div>
            <button type="button" className="btn-apple-secondary text-[11.5px]" onClick={() => void unblockAll()}>
              全部解除
            </button>
          </div>
          <div className="max-h-[240px] overflow-auto">
<table aria-label="冷却中出口" className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                  <th className="sticky top-0 bg-surface px-4 py-2">出口地址</th>
                  <th className="sticky top-0 bg-surface px-3 py-2">国家</th>
                  <th className="sticky top-0 bg-surface px-3 py-2 text-right">连续失败</th>
                  <th className="sticky top-0 bg-surface px-3 py-2">解除时间</th>
                  <th className="sticky top-0 bg-surface px-4 py-2 text-right"></th>
                </tr>
              </thead>
              <tbody>
                {data?.blocked.map((r) => (
                  <tr key={r.url} className="border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55">
                    <td className="max-w-[260px] truncate px-4 py-2 font-mono text-ink">{r.url}</td>
                    <td className="px-3 py-2">{r.country ? <Pill tone="info">{r.country}</Pill> : '—'}</td>
                    <td className="px-3 py-2 text-right tabular-nums text-ink">{fmtInt(r.fail_streak)}</td>
                    <td className="px-3 py-2 font-mono text-muted">{fmtClock(r.bad_until * 1000)}</td>
                    <td className="px-4 py-2 text-right">
                      <button
                        type="button"
                        className="btn-apple-ghost text-[11.5px]"
                        onClick={() => void blacklist(r.url, 0)}
                      >
                        解除
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      <div className="apple-card overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
          <div>
            <h2 className="text-[14px] font-semibold text-ink">活跃出口节点与 URL 穿透实测</h2>
            <p className="text-[11.5px] text-muted">
              支持 Cloudflare Trace / 任意目标 URL 实测，或点击样本行直接单条验通
            </p>
          </div>
          <div className="flex items-center gap-2">
            {[
              { label: 'CF Trace', url: 'https://www.cloudflare.com/cdn-cgi/trace' },
              { label: 'IP-API', url: 'http://ip-api.com/json/?fields=status,country,countryCode,query,isp' },
            ].map((p) => (
              <button
                key={p.label}
                type="button"
                className="btn-apple-ghost text-[11px]"
                onClick={() => setProbeUrl(p.url)}
              >
                {p.label}
              </button>
            ))}
            <span className="text-[11.5px] text-muted">
              末次测速 {s?.last_verify ? fmtClock(s.last_verify * 1000) : '—'}
            </span>
          </div>
        </div>
        <div className="space-y-3 border-b border-hairline/70 bg-elevated/35 p-3.5">
          <div className="flex flex-wrap items-center gap-2">
            <input
              aria-label="探测地址 URL"
              value={probeUrl}
              onChange={(e) => setProbeUrl(e.target.value)}
              placeholder="https://www.cloudflare.com/cdn-cgi/trace"
              className="h-8 min-w-[240px] flex-1 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
            />
            <select
              value={probeRegion}
              onChange={(e) => setProbeRegion(e.target.value)}
              aria-label="探测区域"
              className="h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2 text-[12px] text-ink outline-none"
            >
              <option value="">跟随当前作用域</option>
              <option value="cn">仅国内 (CN)</option>
              <option value="foreign">仅海外</option>
              <option value="all">全池轮换</option>
              <option value="direct">本机直连</option>
            </select>
            <select
              value={probeCount}
              onChange={(e) => setProbeCount(Number(e.target.value))}
              aria-label="探测数量"
              className="h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2 text-[12px] text-ink outline-none"
            >
              {[1, 3, 5, 10].map((n) => (
                <option key={n} value={n}>
                  抽测 {n} 个节点
                </option>
              ))}
            </select>
            <button
              type="button"
              className="btn-apple-primary"
              disabled={probingEgress}
              onClick={() => void runEgressTest()}
            >
              {probingEgress ? '探测中…' : '批量实测'}
            </button>
          </div>
          {probeRows.length > 0 && (
            <div className="max-h-[180px] overflow-auto rounded-lg border border-hairline/70 bg-surface">
<table aria-label="批量实测结果" className="w-full border-collapse text-[12px]">
                <thead>
                  {/* §4.118：这张「批量实测结果」表是页面里唯一漏掉 sticky 表头的一张 ——
                      滚动区 max-h-[180px]（约 5 行），行数多于一屏时表头会跟着滚走，
                      用户看不到列名。其余所有表都已在 <th> 上写 `sticky top-0 bg-surface`。 */}
                  <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                    <th className="sticky top-0 bg-surface px-3 py-1.5">代理节点</th>
                    <th className="sticky top-0 bg-surface px-2 py-1.5">状态</th>
                    <th className="sticky top-0 bg-surface px-2 py-1.5 text-right">耗时</th>
                    <th className="sticky top-0 bg-surface px-2 py-1.5">出口 IP / 国家</th>
                    <th className="sticky top-0 bg-surface px-3 py-1.5">信息 / 错误</th>
                  </tr>
                </thead>
                <tbody>
                  {probeRows.map((r, i) => (
                    <tr key={i} className="border-b border-hairline/40 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55">
                      <td className="max-w-[200px] truncate px-3 py-1.5 font-mono text-ink">{r.proxy}</td>
                      <td className="px-2 py-1.5">
                        <Pill tone={r.ok ? 'ok' : 'bad'}>{r.status || 'ERR'}</Pill>
                      </td>
                      <td className="px-2 py-1.5 text-right font-mono tabular-nums text-muted">{fmtMs(r.ms)}</td>
                      <td className="px-2 py-1.5 font-mono text-ink">
                        {r.ip ? `${r.ip}${r.country ? ` (${r.country})` : ''}` : '—'}
                      </td>
                      <td className="max-w-[260px] truncate px-3 py-1.5 text-muted">
                        {r.error || r.colo || r.preview || 'OK'}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
        <div className="max-h-[380px] overflow-auto">
          {phase === 'loading' && !(data?.samples || []).length ? (
            <LoadingState text="正在加载代理池样本…" />
          ) : phase === 'error' && !(data?.samples || []).length ? (
            <ErrorState desc="代理池样本没能取到。" onRetry={() => void load()} />
          ) : !(data?.samples || []).length ? (
            <EmptyState title="代理池暂无可用样本" desc="点击右上角「拉取新出口」后测速入库" />
          ) : (
<table aria-label="代理池样本" className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                  <th className="sticky top-0 bg-surface px-3 py-2.5">出口地址</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">协议</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">国家</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">地域</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5 text-right">延迟</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5 text-right">失败</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">来源</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5 text-right"></th>
                </tr>
              </thead>
              <tbody>
                {data?.samples.map((r) => {
                  const reg = r.region === 'cn' ? '国内' : r.region === 'foreign' ? '海外' : '未知';
                  const ms = r.latency_ms || 0;
                  const msCls =
                    ms > 0 && ms < 350
                      ? 'text-emerald-600 dark:text-emerald-400'
                      : ms < 1000
                        ? 'text-amber-600 dark:text-amber-400'
                        : 'text-muted';
                  return (
                    <tr
                      key={r.url}
                      className="border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55"
                    >
                      <td className="max-w-[142px] truncate px-3 py-2 font-mono text-ink" title={r.url}>
                        {r.url}
                      </td>
                      <td className="px-3 py-2">
                        <Pill>{(r.scheme || 'http').toUpperCase()}</Pill>
                      </td>
                      <td className="px-3 py-2">
                        {r.country ? <Pill tone="info">{r.country}</Pill> : <span className="text-muted">—</span>}
                      </td>
                      <td className="px-3 py-2 text-muted">{reg}</td>
                      <td className={`px-3 py-2 text-right font-mono tabular-nums ${msCls}`}>
                        {fmtMs(r.latency_ms)}
                      </td>
                      <td className="px-3 py-2 text-right tabular-nums text-muted">{fmtInt(r.fail_streak)}</td>
                      <td className="max-w-[110px] truncate px-3 py-2 text-muted" title={r.source || ''}>
                        {r.source || ''}
                      </td>
                      <td className="px-3 py-2 text-right whitespace-nowrap">
                        <button
                          type="button"
                          className="btn-apple-ghost mr-1 text-[11.5px] text-sky-500"
                          disabled={probingEgress}
                          onClick={() => void runEgressTest(r.url)}
                        >
                          实测
                        </button>
                        <button
                          type="button"
                          className="btn-apple-ghost text-[11.5px]"
                          onClick={() => void blacklist(r.url, 6)}
                        >
                          拉黑
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </div>
      <LocalProxyForwardCard onToast={onToast} onAskKey={onAskKey} />
    </div>
  );
}
