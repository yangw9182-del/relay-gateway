import { useCallback, useEffect, useState } from 'react';
import { AlertTriangle, CalendarCheck, CircleCheck, Coins, Play, Search, Server } from 'lucide-react';
import { api, getEntryKey, openExternalUrl, post } from '../lib/api';
import { fmtClock, fmtCompact, fmtInt } from '../lib/format';
import type { CheckinSiteRow, CheckinStatusResponse, ManualCheckinRow } from '../types';
import { AppleCheckbox, EmptyState, Pill, SegmentedControl } from '../components/Controls';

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
  const [cookieTxt, setCookieTxt] = useState('');

  const [showManual, setShowManual] = useState(false);
  const [manualList, setManualList] = useState<ManualCheckinRow[]>([]);
  const [manualCount, setManualCount] = useState(0);
  const [manualQ, setManualQ] = useState('');

  const [siteFilter, setSiteFilter] = useState('all');
  const [siteOffset, setSiteOffset] = useState(0);
  const [siteQ, setSiteQ] = useState('');
  const [siteTotal, setSiteTotal] = useState(0);
  const [sites, setSites] = useState<CheckinSiteRow[]>([]);

  const loadStatus = useCallback(async () => {
    try {
      const d = await api<CheckinStatusResponse>('/api/checkin/status');
      setStatus(d);
    } catch {
      /* ignore */
    }
  }, []);

  const loadSites = useCallback(async () => {
    try {
      const d = await api<{ total: number; data: CheckinSiteRow[] }>(
        `/api/checkin/sites?filter=${encodeURIComponent(siteFilter)}&offset=${siteOffset}&limit=120&q=${encodeURIComponent(siteQ.trim())}`
      );
      setSiteTotal(d.total || 0);
      setSites(d.data || []);
    } catch {
      /* ignore */
    }
  }, [siteFilter, siteOffset, siteQ]);

  const loadManual = useCallback(async () => {
    setShowManual(true);
    try {
      const d = await api<{ count: number; list: ManualCheckinRow[] }>('/api/checkin/manual');
      setManualCount(d.count || 0);
      setManualList(d.list || []);
    } catch (e: any) {
      onToast(e?.message || '读取失败', 'bad');
    }
  }, [onToast]);

  useEffect(() => {
    void loadStatus();
  }, [loadStatus]);

  useEffect(() => {
    void loadSites();
  }, [loadSites]);

  const requireKey = () => {
    if (!getEntryKey()) {
      onToast('请先设置入口密钥', 'warn');
      onAskKey();
      return false;
    }
    return true;
  };

  const runCheckin = async () => {
    if (!requireKey()) return;
    setRunningManual(true);
    try {
      const r = await post<{ ok?: number; fail?: number; skipped?: number }>('/api/checkin/run', {
        dry,
        force: false,
        only_names: [],
        concurrency: 16,
      });
      onToast(`签到完成：成功 ${r.ok || 0} · 失败 ${r.fail || 0} · 跳过 ${r.skipped || 0}`);
      await loadStatus();
      await loadSites();
    } catch (e: any) {
      onToast(e?.message || '签到执行失败', 'bad');
    } finally {
      setRunningManual(false);
    }
  };

  const saveCookie = async () => {
    const cookie = cookieTxt.trim();
    if (!cookie) {
      onToast('请先粘贴 Cookie', 'warn');
      return;
    }
    if (!requireKey()) return;
    try {
      const r = await post<{ msg?: string }>('/api/checkin/cookie', { cookie });
      onToast(r.msg || 'Cookie 已更新');
      setCookieTxt('');
    } catch (e: any) {
      onToast(e?.message || '保存失败', 'bad');
    }
  };

  const recentRows = (status?.recent || []).filter((r) => !onlyFail || !r.ok).slice(0, 300);
  const filteredManual = manualList.filter((x) => {
    const q = manualQ.trim().toLowerCase();
    return !q || (x.name || '').toLowerCase().includes(q) || (x.base_url || '').toLowerCase().includes(q);
  });

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight">自动签到</h1>
          <p className="text-[12px] text-[#86868B]">站点每日签到进度与今日入账统计</p>
        </div>
        <div className="flex items-center gap-2.5">
          <AppleCheckbox checked={dry} onChange={setDry} label="演练模式" />
          <button type="button" className="btn-apple-secondary" onClick={() => void loadManual()}>
            需人工过码
          </button>
          <button
            type="button"
            className="btn-apple-primary"
            disabled={!!status?.running || runningManual}
            onClick={() => void runCheckin()}
          >
            <Play size={13} />
            {status?.running || runningManual ? '签到执行中…' : '立即签到'}
          </button>
        </div>
      </div>

      {/* 4 KPI Strip */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <div className="apple-card flex flex-col gap-1.5 px-4 py-3.5">
          <div className="flex items-center justify-between">
            <span className="text-[12px] font-medium text-[#86868B]">配置站点</span>
            <Server size={15} className="text-[#007AFF]" />
          </div>
          <div className="text-[24px] font-bold tabular-nums">{fmtCompact(status?.sites)}</div>
          <div className="text-[11.5px] text-[#86868B]">
            状态记录 {fmtCompact(status?.state_sites)} 条
          </div>
        </div>

        <div className="apple-card flex flex-col gap-1.5 px-4 py-3.5">
          <div className="flex items-center justify-between">
            <span className="text-[12px] font-medium text-[#86868B]">今日成功</span>
            <CircleCheck size={15} className="text-[#34C759]" />
          </div>
          <div className="text-[24px] font-bold text-[#1F9D3A] tabular-nums dark:text-[#30D158]">
            {fmtCompact(status?.ok_today)}
          </div>
          <div className="text-[11.5px] text-[#86868B]">
            {status?.running ? '正在分批执行…' : '本轮已完成'}
          </div>
        </div>

        <div className="apple-card flex flex-col gap-1.5 px-4 py-3.5">
          <div className="flex items-center justify-between">
            <span className="text-[12px] font-medium text-[#86868B]">今日入账</span>
            <Coins size={15} className="text-[#AF52DE]" />
          </div>
          <div className="text-[24px] font-bold text-[#6E40C9] tabular-nums dark:text-[#BF5AF2]">
            {fmtCompact(status?.today_in)}
          </div>
          <div className="text-[11.5px] text-[#86868B]">按各站折算后额度</div>
        </div>

        <div className="apple-card flex flex-col gap-1.5 px-4 py-3.5">
          <div className="flex items-center justify-between">
            <span className="text-[12px] font-medium text-[#86868B]">反复失败</span>
            <AlertTriangle
              size={15}
              className={(status?.failing || 0) > 0 ? 'text-[#FF3B30]' : 'text-[#34C759]'}
            />
          </div>
          <div
            className={`text-[24px] font-bold tabular-nums ${
              (status?.failing || 0) > 0 ? 'text-[#D92D20] dark:text-[#FF453A]' : ''
            }`}
          >
            {fmtCompact(status?.failing)}
          </div>
          <div className="text-[11.5px] text-[#86868B]">
            {(status?.failing || 0) > 0 ? '连续失败三次以上' : '运行正常'}
          </div>
        </div>
      </div>

      {/* Recent Runs + Cookie Import */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1.6fr_1fr]">
        <div className="apple-card overflow-hidden">
          <div className="flex items-center justify-between border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <div className="flex items-baseline gap-2">
              <h3 className="text-[14px] font-semibold">本轮签到记录</h3>
              <span className="text-[11.5px] text-[#86868B]">
                {status?.running ? '签到进行中…' : `最近 ${fmtInt((status?.recent || []).length)} 条`}
              </span>
            </div>
            <AppleCheckbox checked={onlyFail} onChange={setOnlyFail} label="只看失败" />
          </div>
          <div className="max-h-[260px] overflow-auto">
            {!recentRows.length ? (
              <EmptyState title="没有符合条件的签到记录" desc="点击右上角「立即签到」运行一轮" />
            ) : (
              <table className="w-full border-collapse text-[12px]">
                <thead>
                  <tr className="border-b border-black/[0.07] text-left text-[11px] font-semibold text-[#86868B] dark:border-white/[0.08]">
                    <th className="sticky top-0 bg-white px-3 py-2 dark:bg-[#1C1C1E]">站点</th>
                    <th className="sticky top-0 bg-white px-2.5 py-2 dark:bg-[#1C1C1E]">结果</th>
                    <th className="sticky top-0 bg-white px-2.5 py-2 dark:bg-[#1C1C1E]">消息</th>
                    <th className="sticky top-0 bg-white px-2.5 py-2 text-right dark:bg-[#1C1C1E]">入账</th>
                    <th className="sticky top-0 bg-white px-3 py-2 dark:bg-[#1C1C1E]">时间</th>
                  </tr>
                </thead>
                <tbody>
                  {recentRows.map((r, i) => (
                    <tr
                      key={`${r.name}-${i}`}
                      className="border-b border-black/[0.05] last:border-b-0 dark:border-white/[0.05]"
                    >
                      <td className="max-w-[140px] truncate px-3 py-2 font-semibold">{r.name}</td>
                      <td className="px-2.5 py-2">
                        <Pill tone={r.ok ? 'ok' : 'bad'}>{r.ok ? '成功' : '失败'}</Pill>
                      </td>
                      <td className="max-w-[160px] truncate px-2.5 py-2 text-[#86868B]">{r.message || ''}</td>
                      <td className="px-2.5 py-2 text-right font-semibold tabular-nums">
                        {r.today_in > 0 ? fmtCompact(r.today_in) : '—'}
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 font-mono text-[11.5px] text-[#86868B]">
                        {fmtClock(r.ts)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </div>

        <div className="apple-card flex flex-col overflow-hidden">
          <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <h3 className="text-[14px] font-semibold">站点 Cookie 凭据</h3>
            <span className="text-[11.5px] text-[#86868B]">浏览器登录态快捷导入</span>
          </div>
          <div className="flex flex-1 flex-col p-4">
            <p className="mb-2.5 text-[12px] leading-relaxed text-[#86868B]">
              部分站点需浏览器整串 Cookie 鉴权。粘贴后自动备份并写入 <code>checkin_config.json</code>。
            </p>
            <textarea
              value={cookieTxt}
              onChange={(e) => setCookieTxt(e.target.value)}
              rows={5}
              placeholder="new_api_refresh=...; new_api_has_session=1"
              className="w-full flex-1 resize-y rounded-xl border border-black/[0.09] bg-black/[0.03] p-2.5 font-mono text-[12px] outline-none focus:border-[#007AFF] focus:bg-white focus:ring-2 focus:ring-[#007AFF]/20 dark:border-white/[0.11] dark:bg-white/[0.05] dark:focus:bg-[#2C2C2E]"
            />
            <div className="mt-3 flex justify-end">
              <button type="button" className="btn-apple-primary" onClick={() => void saveCookie()}>
                保存 Cookie
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* Manual Captcha Panel */}
      {showManual && (
        <div className="apple-card overflow-hidden">
          <div className="flex flex-wrap items-center gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <div className="flex items-baseline gap-2">
              <h3 className="text-[14px] font-semibold">需人工过码站点</h3>
              <span className="text-[11.5px] text-[#86868B]">
                {filteredManual.length} / {manualCount} 个站需手动处理
              </span>
            </div>
            <div className="flex-1" />
            <label className="flex h-[29px] w-44 items-center gap-1.5 rounded-[8px] border border-black/[0.08] bg-white px-2.5 text-[#86868B] dark:border-white/[0.1] dark:bg-[#2C2C2E]">
              <Search size={13} />
              <input
                type="search"
                value={manualQ}
                onChange={(e) => setManualQ(e.target.value)}
                placeholder="过滤站点"
                className="min-w-0 flex-1 bg-transparent text-[12px] text-[#1D1D1F] outline-none dark:text-[#F5F5F7]"
              />
            </label>
            <button type="button" className="btn-apple-secondary text-[11.5px]" onClick={() => setShowManual(false)}>
              收起
            </button>
          </div>
          <div className="max-h-[320px] overflow-auto">
            {!filteredManual.length ? (
              <EmptyState title="没有需要人工过码的站点" desc="今天该签的都已完成" />
            ) : (
              <table className="w-full border-collapse text-[12.5px]">
                <thead>
                  <tr className="border-b border-black/[0.07] text-left text-[11px] font-semibold text-[#86868B] dark:border-white/[0.08]">
                    <th className="sticky top-0 bg-white px-4 py-2 dark:bg-[#1C1C1E]">站点</th>
                    <th className="sticky top-0 bg-white px-3 py-2 dark:bg-[#1C1C1E]">账号</th>
                    <th className="sticky top-0 bg-white px-3 py-2 dark:bg-[#1C1C1E]">密码</th>
                    <th className="sticky top-0 bg-white px-3 py-2 dark:bg-[#1C1C1E]">原因</th>
                    <th className="sticky top-0 bg-white px-4 py-2 text-right dark:bg-[#1C1C1E]"></th>
                  </tr>
                </thead>
                <tbody>
                  {filteredManual.map((x) => (
                    <tr
                      key={x.name}
                      className="border-b border-black/[0.05] last:border-b-0 dark:border-white/[0.05]"
                    >
                      <td className="px-4 py-2">
                        <div className="font-semibold">{x.name}</div>
                        <div className="font-mono text-[11px] text-[#86868B]">{x.login_page || ''}</div>
                      </td>
                      <td className="px-3 py-2 font-mono text-[12px]">{x.username || ''}</td>
                      <td className="px-3 py-2 font-mono text-[12px] text-[#86868B]">{x.password || ''}</td>
                      <td className="max-w-[200px] truncate px-3 py-2 text-[#86868B]">{x.reason || ''}</td>
                      <td className="px-4 py-2 text-right">
                        <button
                          type="button"
                          className="btn-apple-secondary text-[11.5px]"
                          onClick={() => void openExternalUrl(x.login_page || '')}
                        >
                          打开登录页
                        </button>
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
        <div className="flex flex-wrap items-center gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
          <div className="flex items-baseline gap-2">
            <h3 className="text-[14px] font-semibold">签到站点清单</h3>
            <span className="text-[11.5px] text-[#86868B]">{fmtInt(siteTotal)} 个站</span>
          </div>
          <div className="flex-1" />
          <SegmentedControl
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
              { value: 'gateway', label: '转发组' },
            ]}
          />
          <label className="flex h-[29px] w-44 items-center gap-1.5 rounded-[8px] border border-black/[0.08] bg-white px-2.5 text-[#86868B] dark:border-white/[0.1] dark:bg-[#2C2C2E]">
            <Search size={13} />
            <input
              type="search"
              value={siteQ}
              onChange={(e) => {
                setSiteQ(e.target.value);
                setSiteOffset(0);
              }}
              placeholder="搜索站点名"
              className="min-w-0 flex-1 bg-transparent text-[12px] text-[#1D1D1F] outline-none dark:text-[#F5F5F7]"
            />
          </label>
        </div>

        <div className="max-h-[420px] overflow-auto">
          {!sites.length ? (
            <EmptyState title="没有匹配的签到站点" desc="换个筛选标签或关键词试试" />
          ) : (
            <table className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-black/[0.07] text-left text-[11px] font-semibold text-[#86868B] dark:border-white/[0.08]">
                  <th className="sticky top-0 bg-white px-4 py-2.5 dark:bg-[#1C1C1E]">站点</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 dark:bg-[#1C1C1E]">域名</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 dark:bg-[#1C1C1E]">类型</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 text-right dark:bg-[#1C1C1E]">账号</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 dark:bg-[#1C1C1E]">状态</th>
                  <th className="sticky top-0 bg-white px-3 py-2.5 dark:bg-[#1C1C1E]">上次消息</th>
                  <th className="sticky top-0 bg-white px-4 py-2.5 text-right dark:bg-[#1C1C1E]">冷却</th>
                </tr>
              </thead>
              <tbody>
                {sites.map((x) => (
                  <tr
                    key={x.name}
                    className="border-b border-black/[0.05] transition hover:bg-black/[0.03] last:border-b-0 dark:border-white/[0.05] dark:hover:bg-white/[0.04]"
                  >
                    <td className="max-w-[180px] truncate px-4 py-2 font-semibold">{x.name}</td>
                    <td className="max-w-[180px] truncate px-3 py-2 font-mono text-[11.5px] text-[#86868B]">
                      {(x.base_url || '').replace(/^https?:\/\//, '')}
                    </td>
                    <td className="px-3 py-2 text-[#86868B]">{x.type}</td>
                    <td className="px-3 py-2 text-right tabular-nums">{x.accounts}</td>
                    <td className="px-3 py-2">
                      {x.skip ? (
                        <Pill>今日跳过</Pill>
                      ) : x.done_today ? (
                        <Pill tone="ok">已签到</Pill>
                      ) : x.ok === false ? (
                        <Pill tone="bad">上次失败</Pill>
                      ) : (
                        <Pill tone="warn">待跑</Pill>
                      )}
                    </td>
                    <td className="max-w-[220px] truncate px-3 py-2 text-[#86868B]">{x.msg || ''}</td>
                    <td className="px-4 py-2 text-right text-[#86868B] tabular-nums">
                      {x.cool_left_s > 0 ? `${Math.round(x.cool_left_s / 60)} 分` : '—'}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>

        <div className="flex items-center justify-between border-t border-black/[0.06] px-4 py-2.5 text-[12px] text-[#86868B] tabular-nums dark:border-white/[0.07]">
          <span>
            {sites.length ? `第 ${siteOffset + 1}–${siteOffset + sites.length} 条` : '0 条'}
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
    </div>
  );
}
