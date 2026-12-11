/**
 * 首页模块「展示形态」注册表。
 *
 * 同一个数据集合可以用不同形态看：
 * - `detail` 明细行（默认，信息最全）
 * - `bar`    横向条形（比较大小最直观）
 * - `column` 纵向柱状（适合数量少、想看"起伏"）
 * - `donut`  环形占比（适合看构成）
 * - `line`   折线/面积（适合有序序列，比如 Top 排名或时间桶）
 *
 * 设计约束：
 * - 只存 localStorage，不占后端一个字节；
 * - 每个模块独立记忆，互不影响；
 * - 形态切换不重新拉数据，纯本地重渲染（数据只请求一次）。
 */
import { useCallback, useEffect, useState } from 'react';
import type { ModuleId } from './dashboard';

export type ViewMode = 'detail' | 'bar' | 'column' | 'donut' | 'line';

export const VIEW_MODE_META: { id: ViewMode; label: string }[] = [
  { id: 'detail', label: '明细' },
  { id: 'bar', label: '条形' },
  { id: 'column', label: '柱状' },
  { id: 'donut', label: '环形' },
  { id: 'line', label: '折线' },
];

const LS_KEY = 'rg.viewmode.v1';

type ModeMap = Partial<Record<ModuleId, ViewMode>>;

function read(): ModeMap {
  try {
    const raw = localStorage.getItem(LS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== 'object') return {};
    const out: ModeMap = {};
    for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
      if (typeof v === 'string' && VIEW_MODE_META.some((m) => m.id === v)) {
        out[k as ModuleId] = v as ViewMode;
      }
    }
    return out;
  } catch {
    return {};
  }
}

function write(map: ModeMap): void {
  try {
    localStorage.setItem(LS_KEY, JSON.stringify(map));
  } catch {
    /* 隐私模式：仅本次会话生效 */
  }
}

/** 模块级视图偏好（本地持久化，跨会话记住） */
export function useViewMode(id: ModuleId, fallback: ViewMode = 'detail') {
  const [mode, setMode] = useState<ViewMode>(() => read()[id] || fallback);
  // 其他标签页改了同一个 key 时同步
  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key !== LS_KEY) return;
      setMode(read()[id] || fallback);
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, [id, fallback]);
  const update = useCallback(
    (next: ViewMode) => {
      setMode(next);
      const map = read();
      map[id] = next;
      write(map);
    },
    [id]
  );
  return [mode, update] as const;
}

/** 全局面板：一次性清空所有形态偏好（模块管理里的"恢复默认"会顺带调用） */
export function resetViewModes(): void {
  try {
    localStorage.removeItem(LS_KEY);
  } catch {
    /* ignore */
  }
}
