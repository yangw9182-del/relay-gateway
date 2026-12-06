import { useCallback, useEffect, useState } from 'react';
import { CircleCheck, Globe, Network, RefreshCw, Shield } from 'lucide-react';
import { Bar, BarChart, CartesianGrid, Cell, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts';
import { api, getEntryKey, post } from '../lib/api';
import { fmtClock, fmtCompact, fmtInt, fmtMs } from '../lib/format';
import type { ProxyStateResponse } from '../types';
import { EmptyState, Pill, SegmentedControl, StatCard } from '../components/Controls';

export function PoolPage({
  onToast,
  onAskKey,
}: {
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
}) {
  const [data, setData] = useState<ProxyStateResponse | null>(null);
  const [busyFetch, setBusyFetch] = useState(false);
  const [busyVerify, setBusyVerify] = useState(false);

  const load = useCallback(async () => {
    try {
      const d = await api<ProxyStateResponse>('/api/proxy');
      setData(d);
    } catch {
      /* ignore */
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

  const s = data?.stats;
  const badN = Math.max(0, (s?.total || 0) - (s?.alive || 0));
  const countries = s?.countries || [];
  const topCountries = countries.slice(0, 10).map((c) => ({
    code: c.code || '未知',
    n: c.n,
  }));

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight text-ink">代理出口池</h1>
          <p className="text-[12px] text-muted">节点库存、国家分布与延迟测速管理</p>
        </div>
        <div className="flex gap-2">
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

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-5">
        <StatCard label="代理库存" value={fmtCompact(s?.total)} hint="含待验证节点" tone="slate" icon={Globe} />
        <StatCard
          label="可用出口"
          value={fmtCompact(s?.alive)}
          hint="已通过延迟校验"
          tone={(s?.alive || 0) > 0 ? 'green' : 'amber'}
          icon={CircleCheck}
        />
        <StatCard label="国内出口 (CN)" value={fmtCompact(s?.cn)} hint="国内节点总数" tone="blue" icon={Network} />
        <StatCard label="海外出口" value={fmtCompact(s?.foreign)} hint="非 CN 地域节点" tone="violet" icon={Globe} />
        <StatCard
          label="冷却 / 待测"
          value={fmtCompact(badN)}
          hint={s?.last_refresh ? `同步于 ${fmtClock(s.last_refresh * 1000)}` : '每 30 分钟同步'}
          tone="amber"
          icon={Shield}
        />
      </div>

      <div className="apple-card overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
          <div>
            <h3 className="text-[14px] font-semibold text-ink">出口地域与国家 Top 10</h3>
            <p className="text-[11.5px] text-muted">仅调度所选作用域出口，减少上游异常风控</p>
          </div>
          <SegmentedControl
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
                <BarChart data={topCountries} margin={{ top: 6, right: 12, left: -14, bottom: 0 }} barCategoryGap="24%">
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
                  <Bar dataKey="n" radius={[5, 5, 0, 0]} maxBarSize={36}>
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
              <h3 className="text-[14px] font-semibold text-ink">冷却中出口</h3>
              <p className="text-[11.5px] text-muted">{fmtInt(data?.blocked.length)} 个节点暂不参与选择</p>
            </div>
            <button type="button" className="btn-apple-secondary text-[11.5px]" onClick={() => void unblockAll()}>
              全部解除
            </button>
          </div>
          <div className="max-h-[240px] overflow-auto">
            <table className="w-full border-collapse text-[12.5px]">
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
                  <tr key={r.url} className="border-b border-hairline/45 last:border-b-0">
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
        <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-3">
          <h3 className="text-[14px] font-semibold text-ink">活跃出口节点样本</h3>
          <span className="text-[11.5px] text-muted">
            末次测速 {s?.last_verify ? fmtClock(s.last_verify * 1000) : '—'}
          </span>
        </div>
        <div className="max-h-[380px] overflow-auto">
          {!(data?.samples || []).length ? (
            <EmptyState title="代理池暂无可用样本" desc="点击右上角「拉取新出口」后测速入库" />
          ) : (
            <table className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                  <th className="sticky top-0 bg-surface px-4 py-2.5">出口地址</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">协议</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">国家</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">地域</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5 text-right">延迟</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5 text-right">失败</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">来源</th>
                  <th className="sticky top-0 bg-surface px-4 py-2.5 text-right"></th>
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
                      className="border-b border-hairline/45 transition last:border-b-0 hover:bg-elevated/55"
                    >
                      <td className="max-w-[260px] truncate px-4 py-2 font-mono text-ink">{r.url}</td>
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
                      <td className="max-w-[140px] truncate px-3 py-2 text-muted">{r.source || ''}</td>
                      <td className="px-4 py-2 text-right">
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
    </div>
  );
}
