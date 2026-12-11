/**
 * 首页模块「展示形态」注册表 · 按积木实例记忆。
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
 * - 记忆键是**实例 key**（`kpi` / `kpi-2`），所以同一模块放两块可以各用各的形态，
 *   这就是「一个模块多种玩法」；
 * - 形态切换不重新拉数据，纯本地重渲染（数据只请求一次）。
 */
import { useCallback, useEffect, useState } from 'react';

export type ViewMode = 'detail' | 'bar' | 'column' | 'donut' | 'line';

export const VIEW_MODE_META: { id: ViewMode; label: string }[] = [
  { id: 'detail', label: '明细' },
  { id: 'bar', label: '条形' },
  { id: 'column', label: '柱状' },
  { id: 'donut', label: '环形' },
  { id: 'line', label: '折线' },
];

const LS_KEY = 'rg.viewmode.v2';
const LS_KEY_V1 = 'rg.viewmode.v1';

type ModeMap = Record<string, ViewMode>;

function valid(v: unknown): v is ViewMode {
  return typeof v === 'string' && VIEW_MODE_META.some((m) => m.id === v);
}

function read(): ModeMap {
  try {
    const out: ModeMap = {};
    const raw = localStorage.getItem(LS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as unknown;
      if (parsed && typeof parsed === 'object') {
        for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
          if (valid(v)) out[k] = v;
        }
      }
      return out;
    }
    // v1 键是模板 id，v2 键是实例 key；首块实例 key 与模板 id 同名，直接沿用即可。
    const old = localStorage.getItem(LS_KEY_V1);
    if (old) {
      const parsed = JSON.parse(old) as unknown;
      if (parsed && typeof parsed === 'object') {
        for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
          if (valid(v)) out[k] = v;
        }
        write(out);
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

/** 模块级视图偏好（按实例 key 本地持久化，跨会话记住） */
export function useViewMode(key: string, fallback: ViewMode = 'detail') {
  const [mode, setMode] = useState<ViewMode>(() => read()[key] || fallback);
  // 其他标签页改了同一个 key 时同步
  useEffect(() => {
    setMode(read()[key] || fallback);
    const onStorage = (e: StorageEvent) => {
      if (e.key !== LS_KEY) return;
      setMode(read()[key] || fallback);
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, [key, fallback]);
  const update = useCallback(
    (next: ViewMode) => {
      setMode(next);
      const map = read();
      map[key] = next;
      write(map);
    },
    [key]
  );
  return [mode, update] as const;
}

/** 复制积木时把形态一起带走，免得复制出来的那块还得重新点一遍。 */
export function copyViewMode(from: string, to: string): void {
  const map = read();
  if (!map[from]) return;
  map[to] = map[from];
  write(map);
}

/** 移除积木时清掉它的形态，避免以后新加的实例"继承"旧偏好。 */
export function dropViewMode(key: string): void {
  const map = read();
  if (!(key in map)) return;
  delete map[key];
  write(map);
}

/** 全局面板：一次性清空所有形态偏好（模块管理里的"恢复默认"会顺带调用） */
export function resetViewModes(): void {
  try {
    localStorage.removeItem(LS_KEY);
    localStorage.removeItem(LS_KEY_V1);
  } catch {
    /* ignore */
  }
}
