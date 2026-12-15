import { createContext, useContext } from 'react';
import type { ModuleId } from '../../lib/dashboard';
import type { FxId } from '../../lib/motion';
import { useViewMode, type ViewMode } from '../../lib/view-mode';

/**
 * 积木实例作用域。
 *
 * 首页一个模板可以摆多块（`kpi` / `kpi-2`），每块要记住自己的展示形态、
 * 要能单独复制、移除、改名。但 14 个模块组件里写的都是模板 id（`useViewMode('kpi')`、
 * `onHide('kpi')`）——如果给每个组件都加 `instanceKey` 参数，等于把 14 个文件
 * 全改一遍，容易漏也容易把已有布局改坏。
 *
 * 这里改用一个作用域：Overview 渲染每一块时用 `<InstanceScope.Provider>` 包住，
 * 模块内部的 `useModuleViewMode()` 会自动把模板 id 解析成当前实例 key，
 * `ModuleShell` 也直接从这里拿「复制 / 移除 / 改名」。组件本身几乎没有改动。
 */
export interface InstanceScopeValue {
  /** 实例 key（`kpi`、`kpi-2`） */
  key: string;
  /** 模板 id（`kpi`） */
  id: ModuleId;
  /** 用户给这一块起的自定义标题；空则用模板标题 */
  title?: string;
  /** 改这一块的自定义标题（传空串 = 恢复模板标题） */
  setTitle: (title: string) => void;
  /** 这一块最终生效的动效集合（已按全局开关/省电模式过滤） */
  fx: FxId[];
  /** 移除这一块 */
  remove: () => void;
  /** 复制这一块（形态一起带走） */
  duplicate: () => void;
  /**
   * §4.191：键盘调整这一块的位置与尺寸。
   *
   * 单位是栅格（列 / 行），不是像素：把「左移一格」翻译成像素是栅格自己的事。
   * 传 `dx`/`dy` 是移动，传 `dw`/`dh` 是改尺寸；约束（最小宽高、列越界）由
   * 调用方处理 —— 这里只负责把「用户按了什么」交给它，保持 ModuleShell 与
   * 栅格实现无关。
   */
  nudge: (delta: { dx?: number; dy?: number; dw?: number; dh?: number }) => void;
  /** 布局是否已锁定：锁定时拖动、缩放、键盘微调全部不可用 */
  locked: boolean;
}

export const InstanceScope = createContext<InstanceScopeValue | null>(null);

/** 当前积木实例；不在首页栅格里（比如单测/预览）时为 null */
export function useInstanceScope(): InstanceScopeValue | null {
  return useContext(InstanceScope);
}

/**
 * 模块级展示形态。
 *
 * 第一个参数仍是模板 id（保持各模块调用点不变），实际存储键会自动换成
 * 当前实例 key —— 于是同模板的两块积木可以一块看明细、一块看环形。
 */
export function useModuleViewMode(id: ModuleId, fallback: ViewMode = 'detail') {
  const scope = useInstanceScope();
  return useViewMode(scope?.key ?? id, fallback);
}

/** 该块的显示标题：自定义优先，否则回落到模板标题 */
export function useInstanceTitle(fallback: string): string {
  const scope = useInstanceScope();
  return scope?.title?.trim() || fallback;
}
