import { useCallback, useEffect, useState } from 'react';
import { CircleCheck, Globe, Network, RefreshCw, Shield } from 'lucide-react';
import { api, getEntryKey, post } from '../lib/api';
import { fmtClock, fmtCompact, fmtInt, fmtMs } from '../lib/format';
import type { ProxyStateResponse } from '../types';
import { EmptyState, Pill, SegmentedControl } from '../components/Controls';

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
      onToast('请先设置入口密钥', 'warn');
      onAskKey();
      return false;
    }
    return true;
  };

  const setScope = async (scope: string) => {
    if (!requireKey()) return;
    try {
      await post('/api/proxy/scope', { scope });
      onToast('出口范围已切换');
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
  const maxC = Math.max(1, ...countries.map((c) => c.n || 0));

  const cards = [
    { label: '代理库存', val: fmtCompact(s?.total), sub: '含待验证节点', icon: Globe },
    {
      label: '可用出口',
      val: fmtCompact(s?.alive),
      sub: '已通过延迟验证',
      icon: CircleCheck,
      ok: (s?.alive || 0) > 0,
    },
    { label: '国内出口', val: fmtCompact(s?.cn), sub: 'CN 地区节点', icon: Network },
    { label: '海外出口', val: fmtCompact(s?.foreign), sub: '非 CN 地区节点', icon: Globe },
    { label: '拉黑 / 冷却', val: fmtCompact(badN), sub: '暂不参与挑选', icon: Shield },
    {
      label: '末次拉取',
      val: s?.last_refresh ? fmtClock(s.last_refresh * 1000) : '—',
      sub: '每 30 分钟自动同步',
      icon: RefreshCw,
      small: true,
    },
  ];

  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-[20px] font-bold tracking-tight">代理池</h1>
        <p className="text-[12px] text-[#86868B]">出口库存、地区分布与节点测速</p>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {cards.map((c) => {
          const Icon = c.icon;
          return (
            <div key={c.label} className="apple-card flex flex-col gap-1.5 px-4 py-3.5">
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium text-[#86868B]">{c.label}</span>
                <Icon size={15} className={c.ok ? 'text-[#34C759]' : 'text-[#86868B]'} />
              </div>
              <div
                className={`${c.small ? 'font-mono text-[17px]' : 'text-[23px]'} font-bold tabular-nums ${
                  c.ok ? 'text-[#1F9D3A] dark:text-[#30D158]' : ''
                }`}
              >
                {c.val}
              </div>
              <div className="text-[11.5px] text-[#86868B]">{c.sub}</div>
            </div>
          );
        })}
      </div>

      <div className="apple-card overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
          <div className="flex items-baseline gap-2">
            <h3 className="text-[14px] font-semibold">出口区域与国家分布</h3>
            <span className="text-[11.5px] text-[#86868B]">仅使用所选地区的出口节点，降低上游风控拦截</span>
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
          {!countries.length ? (
            <EmptyState title="暂无地区分布数据" desc="点击下方「测速验证」后会自动识别出口国家" />
          ) : (
            <div className="flex flex-wrap gap-2">
              {countries.map((c) => (
                <span
                  key={c.code || 'unknown'}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-black/[0.05] px-2.5 py-1 text-[11.5px] dark:bg-white/[0.08]"
                >
                  <b className="font-semibold">{c.code === '' ? '未知' : c.code}</b>
                  <span className="text-[#86868B] tabular-nums">{fmtInt(c.n)}</span>
                  <span
                    className="block h-1 rounded-full bg-[#007AFF]/70"
                    style={{ width: `${Math.max(4, (c.n / maxC) * 34)}px` }}
                  />
                </span>
              ))}
            </div>
          )}
        </div>
      </div>

      {(data?.blocked || []).length > 0 && (
        <div className="apple-card overflow-hidden">
          <div className="flex items-center justify-between border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <div className="flex items-baseline gap-2">
              <h3 className="text-[14px] font-semibold">冷却中的出口</h3>
              <span className="text-[11.5px] text-[#86868B]">
                {fmtInt(data?.blocked.length)} 个出口处于冷却期
              </span>
            </div>
            <button type="button" className="btn-apple-secondary text-[11.5px]" onClick={() => void unblockAll()}>
              全部解除
            </button>
          </div>
          <div className="max-h-[260px] overflow-auto">
            <table className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-black/[0.07] text-left text-[11px] font-semibold text-[#86868B] dark:border-white/[0.08]">
                  <th className="sticky top-0 bg-white px-4 py-2 dark:bg-[#1C1C1E]">出口地址</th>
                  <th className="sticky top-0 bg-white px-3 py-2 dark:bg-[#1C1C1E]">国家</th>
                  <th className="sticky top-0 bg-white px-3 py-2 text-right dark:bg-[#1C1C1E]">连续失败</th>
                  <th className="sticky top-0 bg-white px-3 py-2 dark:bg-[#1C1C1E]">解除时间</th>
                  <th className="sticky top-0 bg-white px-4 py-2 text-right dark:bg-[#1C1C1E]"></th>
                </tr>
              </thead>
              <tbody>
                {data?.blocked.map((r) => (
                  <tr
                    key={r.url}
                    className="border-b border-black/[0.05] last:border-b-0 dark:border-white/[0.05]"
                  >
                    <td className="max-w-[260px] truncate px-4 py-2 font-mono">{r.url}</td>
                    <td className="px-3 py-2">{r.country ? <Pill tone="info">{r.country}</Pill> : '—'}</td>
                    <td className="px-3 py-2 text-right tabular-nums">{fmtInt(r.fail_streak)}</td>
                    <td className="px-3 py-2 font-mono text-[#86868B]">{fmtClock(r.bad_until * 1000)}</td>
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
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
          <div className="flex items-baseline gap-2">
            <h3 className="text-[14px] font-semibold">出口节点样本</h3>
            <span className="text-[11.5px] text-[#86868B]">
              末次测速 {s?.last_verify ? fmtClock(s.last_verify * 1000) : '—'}
            </span>
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              className="btn-apple-secondary text-[12px]"
              disabled={busyFetch}
              onClick={() => void runFetch(false)}
            >
              {busyFetch ? '拉取中…' : '拉取新出口'}
            </button>
            <button
              type="button"
              className="btn-apple-primary text-[12px]"
              disabled={busyVerify}
              onClick={() => void runFetch(true)}
            >
              {busyVerify ? '测速中…' : '测速验证'}
            </button>
          </div>
        </div>
        <div className="max-h-[400px] overflow-auto">
          {!(data?.samples || []).length ? (
            <EmptyState title="代理池中暂无样本" desc="点击「拉取新出口」从公开源抓取节点" />
          ) : (
            <table className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-black/[0.07] text-left text-[11px] font-semibold text-[#86868B] dark:border-white/[0.08]">
                  <th className="sticky top-0 bg-white px-4 py-2.5 dark:bg-[#1C1C1E]">出口地址</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 dark:bg-[#1C1C1E]">协议</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 dark:bg-[#1C1C1E]">国家</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 dark:bg-[#1C1C1E]">地域</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 text-right dark:bg-[#1C1C1E]">延迟</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 text-right dark:bg-[#1C1C1E]">失败</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 dark:bg-[#1C1C1E]">来源</th>
                  <th className="sticky top-0 bg-white px-4 py-2.5 text-right dark:bg-[#1C1C1E]"></th>
                </tr>
              </thead>
              <tbody>
                {data?.samples.map((r) => {
                  const reg =
                    r.region === 'cn' ? '国内' : r.region === 'foreign' ? '海外' : '未知';
                  const ms = r.latency_ms || 0;
                  const msCls =
                    ms > 0 && ms < 350
                      ? 'text-[#1F9D3A] dark:text-[#30D158]'
                      : ms < 1000
                        ? 'text-[#C77700] dark:text-[#FF9F0A]'
                        : 'text-[#86868B]';
                  return (
                    <tr
                      key={r.url}
                      className="border-b border-black/[0.05] transition hover:bg-black/[0.03] last:border-b-0 dark:border-white/[0.05] dark:hover:bg-white/[0.04]"
                    >
                      <td className="max-w-[260px] truncate px-4 py-2 font-mono">{r.url}</td>
                      <td className="px-3 py-2">
                        <Pill>{(r.scheme || 'http').toUpperCase()}</Pill>
                      </td>
                      <td className="px-3 py-2">
                        {r.country ? <Pill tone="info">{r.country}</Pill> : <span className="text-[#86868B]">—</span>}
                      </td>
                      <td className="px-3 py-2 text-[#86868B]">{reg}</td>
                      <td className={`px-3 py-2 text-right font-mono tabular-nums ${msCls}`}>
                        {fmtMs(r.latency_ms)}
                      </td>
                      <td className="px-3 py-2 text-right tabular-nums text-[#86868B]">
                        {fmtInt(r.fail_streak)}
                      </td>
                      <td className="max-w-[140px] truncate px-3 py-2 text-[#86868B]">{r.source || ''}</td>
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
