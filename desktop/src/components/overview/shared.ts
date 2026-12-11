import type { CheckinStatusResponse, GroupRow, SeriesBucket, StatsResponse, ViewKey } from '../../types';
import type { ModuleId } from '../../lib/dashboard';

/** 首页可触发的运维动作（与 App.tsx 的 runAction 一致） */
export type ActionKind = 'reload' | 'fetch' | 'verify' | 'test' | 'rebind' | 'recheck' | 'checkin';

/** 首页各模块共享的上下文（由 Overview 计算一次后下发） */
export interface OverviewCtx {
  stats: StatsResponse | null;
  ready: boolean;
  listen: string;
  series: SeriesBucket[];
  seriesWin: SeriesWin;
  onChangeSeriesWin: (w: SeriesWin) => void;
  onNavigate: (v: ViewKey) => void;
  onInspect: (gid: string) => void;
  onAction: (act: ActionKind) => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  /** 站点列表（供分级图 / 主力站点模块） */
  groups: GroupRow[];
  /** 签到明细（供 KPI / 签到模块） */
  ckExtra: CheckinStatusResponse | null;
  /** 复制按钮的 1.6s 成功态 key */
  copiedKey: string | null;
  copyItem: (id: string, text: string, label: string) => void;
  /** 隐藏模块（参数是**模板 id**：移除该模板的第一块积木） */
  onHide: (id: string) => void;
  /** 添加一块积木（同模板可多块） */
  onAdd: (id: ModuleId) => void;
}

export type SeriesWin = '15' | '30' | '60';

export const TIER_META: Record<string, { label: string; color: string }> = {
  fast: { label: '快速 Fast', color: '#10b981' },
  normal: { label: '普通 Normal', color: '#0ea5e9' },
  slow: { label: '慢速 Slow', color: '#f59e0b' },
  none: { label: '未分级', color: '#71717a' },
};
