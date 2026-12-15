import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Activity,
  CheckCircle2,
  ChevronRight,
  Clock,
  KeyRound,
  Network,
  Power,
  PowerOff,
  Search,
  Shield,
  Users,
} from 'lucide-react';
import { api, getEntryKey, post } from '../lib/api';
import { fmtCompact, fmtInt, fmtMs } from '../lib/format';
import type { AccountPoolRow } from '../types';
import { AppleCheckbox, AppleSwitch, EmptyState, ErrorState, LoadingState, Pill, SegmentedControl, StatCard } from '../components/Controls';
import { Num } from '../components/overview/CountUp';
import { ArmButton } from '../components/Interactions';
import type { SheetConfig } from '../components/SheetModal';

export function AccountsPage({
  onInspect,
  onToast,
  onAskKey,
  onOpenSheet,
  onAction,
}: {
  onInspect: (gid: string) => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
  onOpenSheet: (cfg: SheetConfig) => void;
  onAction: (act: 'rebind' | 'recheck') => void;
}) {
  const [rows, setRows] = useState<AccountPoolRow[]>([]);
  const [total, setTotal] = useState(0);
  const [summary, setSummary] = useState({ all: 0, alive: 0, cooled: 0, disabled: 0 });
  const [q, setQ] = useState('');
  const [tier, setTier] = useState('');
  const [status, setStatus] = useState('all');
  const [offset, setOffset] = useState(0);
  const [selected, setSelected] = useState<Record<string, boolean>>({});
  const [busyBatch, setBusyBatch] = useState(false);
  /** 'loading' | 'ok' | 'error'：首屏请求在飞时不要显示「没有匹配的账号」 */
  const [phase, setPhase] = useState<'loading' | 'ok' | 'error'>('loading');
  const limit = 100;

  const load = useCallback(async () => {
    const qs = new URLSearchParams();
    qs.set('offset', String(offset));
    qs.set('limit', String(limit));
    qs.set('status', status);
    if (tier) qs.set('tier', tier);
    if (q.trim()) qs.set('q', q.trim());
    try {
      const d = await api<{
        total: number;
        summary: { all: number; alive: number; cooled: number; disabled: number };
        data: AccountPoolRow[];
      }>('/api/accounts?' + qs.toString());
      setTotal(d.total || 0);
      if (d.summary) setSummary(d.summary);
      setRows(d.data || []);
      setSelected({});
      setPhase('ok');
    } catch {
      setPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, [offset, status, tier, q]);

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

  const rowKey = (r: AccountPoolRow) => `${r.gid}\0${r.name}`;
  const selectedItems = useMemo(
    () =>
      rows
        .filter((r) => selected[rowKey(r)])
        .map((r) => ({ gid: r.gid, name: r.name })),
    [rows, selected]
  );

  const allChecked = rows.length > 0 && selectedItems.length === rows.length;

  const toggleAll = (next: boolean) => {
    const map: Record<string, boolean> = {};
    if (next) {
      for (const r of rows) map[rowKey(r)] = true;
    }
    setSelected(map);
  };

  const toggleOne = async (r: AccountPoolRow, enabled: boolean) => {
    if (!requireKey()) return;
    try {
      await post('/api/groups/' + encodeURIComponent(r.gid) + '/account', {
        name: r.name,
        enabled,
      });
      onToast(`账号 ${r.name} ${enabled ? '已启用' : '已停用'}`);
      await load();
    } catch (e: any) {
      onToast(e?.message || '操作失败', 'bad');
    }
  };

  const runBatch = async (enabled: boolean) => {
    if (!requireKey()) return;
    const targets = selectedItems.length
      ? selectedItems
      : rows.map((r) => ({ gid: r.gid, name: r.name }));
    if (!targets.length) return;
    setBusyBatch(true);
    try {
      const res = await post<{ updated?: number }>('/api/accounts/batch', {
        items: targets,
        enabled,
      });
      onToast(`已${enabled ? '启用' : '停用'} ${fmtInt(res.updated || targets.length)} 个账号`);
      await load();
    } catch (e: any) {
      onToast(e?.message || '批量操作失败', 'bad');
    } finally {
      setBusyBatch(false);
    }
  };

  const openRekey = (r: AccountPoolRow) => {
    if (!requireKey()) return;
    onOpenSheet({
      title: '更换账号密钥',
      desc: `替换「${r.group_name} / ${r.name}」的 API 密钥并清除失效标记`,
      fields: [{ id: 'key', label: '新 API 密钥', placeholder: 'sk-...' }],
      okText: '更新密钥',
      verifyText: '先在线验证 Key',
      onVerify: async (vals) => {
        const k = (vals.key || '').trim();
        if (!k) return { ok: false, msg: '请先输入 API Key 再验证' };
        const res = await post<{ ok: boolean; msg?: string; ms?: number }>(
          '/api/groups/' + encodeURIComponent(r.gid) + '/verify-key',
          { key: k }
        );
        return { ok: !!res.ok, msg: `${res.msg || (res.ok ? '验证有效' : '验证失败')}${res.ms ? ` (${res.ms}ms)` : ''}` };
      },
      onConfirm: async (vals) => {
        if (!vals.key?.trim()) return;
        try {
          await post('/api/groups/' + encodeURIComponent(r.gid) + '/account', {
            name: r.name,
            key: vals.key.trim(),
          });
          onToast(`已更新 ${r.name} 密钥`);
          await load();
        } catch (e: any) {
          onToast(e?.message || '更新失败', 'bad');
        }
      },
    });
  };

  const from = total ? offset + 1 : 0;
  const to = Math.min(offset + limit, total);

  /* §4.88：页面根容器改成弹性三段，表格卡吃掉剩余高度 —— 详见 index.css
     里的 .rg-page-fit 注释。原来这里是 space-y-4 + 表格盒
     max-h-[calc(100vh-355px)]，355 是手算的「标题行+四张指标卡+筛选行」高度，
     960×620 窗口下整页还要多滚 251px，拖高窗口表格又不会跟着长。 */
  return (
    <div className="rg-page-fit">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight text-ink">账号运维</h1>
          <p className="text-[12px] text-muted">
            跨站点密钥全览 · 启停、换 Key、出口绑定与健康度诊断
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <ArmButton
            label="全部换新 IP"
            armedLabel="确认全部换新"
            className="btn-apple-secondary"
            icon={
              <span className="inline-flex items-center gap-1.5">
                <Network size={13.5} /> 全部换新 IP
              </span>
            }
            onConfirm={() => onAction('rebind')}
          />
          <ArmButton
            label="清除所有冷却"
            armedLabel="确认清除"
            className="btn-apple-secondary"
            icon={
              <span className="inline-flex items-center gap-1.5">
                <Shield size={13.5} /> 清除所有冷却
              </span>
            }
            onConfirm={() => onAction('recheck')}
          />
          <button
            type="button"
            disabled={busyBatch || !rows.length}
            onClick={() => void runBatch(true)}
            className="btn-apple-primary"
          >
            <Power size={13.5} />
            {selectedItems.length ? `批量启用 (${selectedItems.length})` : '启用当前页'}
          </button>
          <button
            type="button"
            disabled={busyBatch || !rows.length}
            onClick={() => void runBatch(false)}
            className="btn-apple-danger"
          >
            <PowerOff size={13.5} />
            {selectedItems.length ? `批量停用 (${selectedItems.length})` : '停用当前页'}
          </button>
        </div>
      </div>

      {/* Summary KPIs */}
      {/* §4.90：四张卡原先要到 lg(1024) 才并成一行，960~1023 这段（Tauri 默认最小
          宽度就在这区间）是 2 列 2 行，占掉 223px 高度白白多出一行。实测 880px 窗口
          下四列每张卡 143px 宽，四个标签（全池账号总数 / 健康在线 / 冷却暂避 /
          已停用密钥）零截断，768px 才会截，所以闸门放在 880px。 */}
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4 min-[880px]:grid-cols-4">
        <StatCard
          label="全池账号总数"
          value={<Num value={summary.all} fmt={fmtCompact} />}
          hint="跨全部网关接入站点"
          tone="blue"
          icon={Users}
          onClick={() => {
            setStatus('all');
            setOffset(0);
          }}
        />
        <StatCard
          label="健康在线"
          value={<Num value={summary.alive} fmt={fmtCompact} />}
          hint="可随时参与转发"
          tone="green"
          icon={CheckCircle2}
          onClick={() => {
            setStatus('alive');
            setOffset(0);
          }}
        />
        <StatCard
          label="冷却暂避"
          value={<Num value={summary.cooled} fmt={fmtCompact} />}
          hint="429 / 临时失败冷却中"
          tone="amber"
          icon={Clock}
          onClick={() => {
            setStatus('cooled');
            setOffset(0);
          }}
        />
        <StatCard
          label="已停用密钥"
          value={<Num value={summary.disabled} fmt={fmtCompact} />}
          hint="人工停用或空密钥"
          tone="red"
          icon={Activity}
          onClick={() => {
            setStatus('disabled');
            setOffset(0);
          }}
        />
      </div>

      {/* Filter Bar + Table —— §4.88：整卡吃满剩余高度，卡内滚动盒再填满卡片 */}
      <div className="apple-card rg-fill overflow-hidden">
        <div className="flex flex-wrap items-center gap-2.5 border-b border-hairline/70 px-4 py-3">
          <SegmentedControl
            ariaLabel="账号状态筛选"
            value={status}
            onChange={(v) => {
              setStatus(v);
              setOffset(0);
            }}
            options={[
              { value: 'all', label: '全部' },
              { value: 'alive', label: '在线' },
              { value: 'cooled', label: '冷却中' },
              { value: 'failing', label: '异常' },
              { value: 'disabled', label: '已停用' },
            ]}
          />
          <SegmentedControl
            ariaLabel="站点层级筛选"
            value={tier}
            onChange={(v) => {
              setTier(v);
              setOffset(0);
            }}
            options={[
              { value: '', label: '全部层级' },
              { value: 'fast', label: '快池' },
              { value: 'normal', label: '普通' },
              { value: 'slow', label: '慢池' },
            ]}
          />
          <div className="flex-1" />
          <label className="flex h-[30px] w-48 items-center gap-1.5 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 text-muted focus-within:border-sky-500">
            <Search size={13} />
            <input
              /* §4.133：placeholder 不是可靠无障碍名，显式补一个。 */
              aria-label="搜索站点、账号或尾号"
              type="search"
              value={q}
              onChange={(e) => {
                setQ(e.target.value);
                setOffset(0);
              }}
              placeholder="搜站点、账号或尾号…"
              className="min-w-0 flex-1 bg-transparent text-[12px] text-ink outline-none"
            />
          </label>
        </div>

        <div className="rg-fill-body">
          {phase === 'loading' && !rows.length ? (
            <LoadingState text="正在加载账号池…" />
          ) : phase === 'error' && !rows.length ? (
            <ErrorState desc="账号池没能取到，检查网关是否可达、入口密钥是否有效。" onRetry={() => void load()} />
          ) : !rows.length ? (
            <EmptyState title="没有匹配的账号" desc="放宽筛选或更换关键词试试" />
          ) : (
<table aria-label="账号池" className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                  <th className="sticky top-0 w-9 bg-surface px-2.5 py-2.5">
                    {/* §4.131：原来 label="" —— 外层 <label> 的 textContent 为空，
                        读屏只念「复选框」。表头这个只管全选，给固定文案。 */}
                    <AppleCheckbox
                      checked={allChecked}
                      onChange={toggleAll}
                      label=""
                      ariaLabel="全选账号"
                    />
                  </th>
                  <th className="sticky top-0 bg-surface px-2 py-2.5">启用</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5">站点 / 账号</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5">层级</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5 text-right">成/败</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5 text-right">延迟</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5">健康度</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5">绑定出口</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5 text-right">操作</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => {
                  const k = rowKey(r);
                  const hp = Math.max(0, Math.min(100, (r.health || 0) * 100));
                  const barCls = hp > 80 ? 'bg-emerald-500' : hp > 45 ? 'bg-amber-500' : 'bg-rose-500';
                  return (
                    <tr
                      key={k}
                      className={`border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55 ${
                        r.enabled ? '' : 'opacity-65'
                      }`}
                    >
                      <td className="px-2.5 py-2">
                        {/* §4.131：行内勾选同样 label=""，读屏听不出是哪个账号。
                            文案带站点 + 账号，勾选前能确认勾的是谁。 */}
                        <AppleCheckbox
                          checked={!!selected[k]}
                          onChange={(next) => setSelected((prev) => ({ ...prev, [k]: next }))}
                          label=""
                          ariaLabel={`选择 ${r.name}`}
                        />
                      </td>
                      <td className="px-2 py-2">
                        <AppleSwitch
                          checked={r.enabled}
                          label={`开关 ${r.name}`}
                          onChange={(next) => void toggleOne(r, next)}
                        />
                      </td>
                      <td className="px-2.5 py-2">
                        <button
                          type="button"
                          onClick={() => onInspect(r.gid)}
                          /* §4.167：表格单元格里的 w-full 整块按钮，挂 rg-no-press
                             跳过全局按下缩放 —— 站点名 + 账号名一起缩会被读成抖动。 */
                          className="rg-no-press group flex w-full min-w-0 max-w-[158px] items-center gap-1 text-left lg:max-w-[220px] xl:max-w-[300px]"
                        >
                          {/* 这两行原来都无宽度上限：站点名截到 160px，但账号名与
                              副标题是「一行完整文本」，长账号（实测 40+ 字符的 key 名）
                              会把整列撑到 407px——9 列合计超出可用宽度 239px，
                              表格因此横向滚动，右侧「健康度/绑定出口/操作」被推出视口。
                              §4.81：960 最小窗口下该表外层滚动容器 669~677px，
                              9 列 padding 合计 108px 让表宽停在 671.3px，仍多 2.3px
                              ——滚动条刚好露一条边，看着像没对齐。整表 9 列
                              th/td 各收 2px（px-3→px-2.5、px-2.5→px-2）后
                              表宽 668.8px，名字列反而由 153 涨到 157（省下的边距回到内容）。
                              被截掉的账号名由 lib/auto-title.ts 悬停显示全文兜住。
                              §4.83：上面那些上限原来是死值 130/112/62，只够 960 那一档，
                              而且这层 div 是 flex 项、宽度取内容 max-content，内容短就
                              不长 —— 窗口拉宽到 1340，名字列 td 已有 370px，按钮却还
                              停在 157px，表越宽、右边留白越多，看着像内容没铺满。
                              三处一起改：按钮 w-full 用满列宽（仍有 max-w 封顶）；
                              内层 div 加 flex-1 主动吃掉剩余空间；
                              账号名 span 加 flex-1 min-w-0 把多出来的宽度接住，
                              群组名 span 改 shrink-0 让短的群组名不再被「/」挤掉。
                              上限三档 158/220/300（lg=1024、xl=1280）：
                              960 档实测 158 是「刚好不溢出」的上限（166 溢 3px、
                              174 溢 11px、182 溢 19px），1024 档 220（230 溢 3px）、
                              1280 档 300（320 只再少 1 处截断，不值）。九档实测表溢出全 0，
                              截图核对 960/1340 均无横滚；截断文字由 auto-title 悬停兜底。 */}
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-1.5 font-semibold text-ink group-hover:text-sky-500">
                              <span className="shrink-0 truncate max-w-[86px] lg:max-w-[100px] xl:max-w-[120px]">{r.group_name}</span>
                              <span className="shrink-0 text-muted">/</span>
                              <span className="min-w-0 flex-1 truncate font-mono text-[12px]">{r.name}</span>
                            </div>
                            <div className="truncate font-mono text-[11px] text-muted">
                              尾号 {r.key_tail || '—'} ·{' '}
                              {r.models_count ? `${r.models_count} 模型` : '通配模型'}
                              {r.cool_left_s > 0 && ` · 冷却 ${r.cool_left_s}s`}
                            </div>
                          </div>
                          <ChevronRight size={13} className="shrink-0 opacity-0 transition-opacity group-hover:opacity-70" />
                        </button>
                      </td>
                      <td className="px-2.5 py-2">
                        <Pill tone={r.tier === 'fast' ? 'ok' : r.tier === 'slow' ? 'warn' : 'neutral'}>
                          {r.tier === 'fast' ? '快池' : r.tier === 'normal' ? '普通' : r.tier === 'slow' ? '慢池' : '未分级'}
                        </Pill>
                      </td>
                      <td className="whitespace-nowrap px-2 py-2 text-right font-mono tabular-nums text-ink">
                        {fmtInt(r.ok)} / <span className="text-muted">{fmtInt(r.fail)}</span>
                      </td>
                      <td className="whitespace-nowrap px-2 py-2 text-right font-mono tabular-nums text-muted">
                        {r.last_ms > 0 ? fmtMs(r.last_ms) : '—'}
                      </td>
                      <td className="px-2 py-2">
                        <div className="flex w-[68px] items-center gap-1.5">
                          <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-elevated">
                            <div className={`h-full rounded-full ${barCls}`} style={{ width: `${Math.max(10, hp)}%` }} />
                          </div>
                          <span className="font-mono text-[11px] text-muted">{hp.toFixed(0)}%</span>
                        </div>
                      </td>
                      <td className="max-w-[104px] truncate px-2 py-2 font-mono text-[11px] text-muted">
                        {r.direct || !r.use_proxy ? '直连' : r.bound_proxy || '自动分配'}
                      </td>
                      <td className="px-2 py-2 text-right">
                        <button
                          type="button"
                          onClick={() => openRekey(r)}
                          className="btn-apple-ghost px-2 py-1 text-[11.5px] text-sky-500"
                        >
                          <KeyRound size={12} /> 换 Key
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
            第 {fmtInt(from)}–{fmtInt(to)} 条 · 共 {fmtInt(total)} 个账号
          </span>
          <div className="flex gap-2">
            <button
              type="button"
              className="btn-apple-secondary px-3 py-1 text-[11.5px]"
              disabled={offset <= 0}
              onClick={() => setOffset((o) => Math.max(0, o - limit))}
            >
              上一页
            </button>
            <button
              type="button"
              className="btn-apple-secondary px-3 py-1 text-[11.5px]"
              disabled={offset + limit >= total}
              onClick={() => setOffset((o) => o + limit)}
            >
              下一页
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
