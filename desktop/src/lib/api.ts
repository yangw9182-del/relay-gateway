import { invoke } from '@tauri-apps/api/core';
import type { GatewayInfo } from '../types';
import { APP_VERSION } from './version';

/**
 * 同步推导网关地址（不能等到 `initGatewayBridge()` 里再定）。
 *
 * React 的 effect 是**子组件先跑、父组件后跑**，所以各页面首次 `api()`
 * 一定早于 `App` 里的 `initGatewayBridge()`。早期 `gatewayBase` 初始为空、
 * `getGatewayBase()` 回落到写死的 `127.0.0.1:8788`，于是打开 `/ui?gw=8799`
 * 时首屏所有请求都打到没人监听的 8788：列表全空、卡片全是 0/—，
 * 而侧栏徽标（走 App 自己的 stats）却是正常数字。
 */
function detectGatewayBase(): string {
  if (typeof window === 'undefined') return 'http://127.0.0.1:8788';
  // Tauri 内嵌窗口的 origin 是 tauri:// 之类，不能用；等 initGatewayBridge 从后端取。
  if ('__TAURI_INTERNALS__' in window) return 'http://127.0.0.1:8788';
  const q = new URLSearchParams(window.location.search).get('gw');
  if (q) return q.replace(/\/$/, '');
  const origin = window.location && window.location.origin;
  if (origin && origin !== 'null' && !origin.startsWith('file:')) return origin;
  return 'http://127.0.0.1:8788';
}

let gatewayBase = detectGatewayBase();
let gatewayKey = localStorage.getItem('rg.key') || '';
/** 桌面端由 `get_gateway_info` 带回来的配置文件绝对路径，浏览器模式为空。 */
let gatewayConfigPath = '';

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function initGatewayBridge(): Promise<GatewayInfo> {
  if (isTauri()) {
    const info = await invoke<GatewayInfo>('get_gateway_info');
    gatewayBase = info.baseUrl.replace(/\/$/, '');
    gatewayConfigPath = info.configPath || '';
    if (!localStorage.getItem('rg.nokey') && info.entryKey) {
      gatewayKey = info.entryKey;
      localStorage.setItem('rg.key', info.entryKey);
    }
    return info;
  }
  const qGw =
    typeof window !== 'undefined'
      ? new URLSearchParams(window.location.search).get('gw')
      : null;
  gatewayBase = (qGw || detectGatewayBase()).replace(/\/$/, '');
  // 浏览器模式下没有 Tauri 注入的 entryKey，而控制台多数接口都要鉴权
  // （例如调用历史会直接回 401「invalid root api key」）。入口密钥就摆在
  // `/api/session` 上且本地回环无需鉴权，所以首次打开时自动取一次；
  // 用户手动清空过密钥（rg.nokey）就尊重其选择，不再覆盖。
  if (!gatewayKey && !localStorage.getItem('rg.nokey')) {
    try {
      const r = await fetch(gatewayBase + '/api/session', {
        headers: { accept: 'application/json' },
      });
      if (r.ok) {
        const j = (await r.json()) as { key?: string };
        if (j && typeof j.key === 'string' && j.key) setEntryKey(j.key);
      }
    } catch {
      // 取不到就保持空，各页面会自己提示未鉴权
    }
  }
  return {
    baseUrl: gatewayBase,
    entryKey: gatewayKey,
    version: APP_VERSION,
    listen: gatewayBase.replace(/^https?:\/\//, ''),
    configPath: '',
  };
}

export function getEntryKey(): string {
  return gatewayKey;
}

export function setEntryKey(k: string): void {
  gatewayKey = k.trim();
  localStorage.setItem('rg.key', gatewayKey);
  if (gatewayKey) localStorage.removeItem('rg.nokey');
  else localStorage.setItem('rg.nokey', '1');
}

export function getGatewayBase(): string {
  return gatewayBase || detectGatewayBase();
}

/** 当前生效的配置文件路径（浏览器模式为空串）。 */
export function getConfigPath(): string {
  return gatewayConfigPath;
}

export async function api<T = unknown>(path: string, opts: RequestInit = {}): Promise<T> {
  const base = getGatewayBase();
  const headers: Record<string, string> = {
    accept: 'application/json',
    ...((opts.headers as Record<string, string>) || {}),
  };
  if (gatewayKey) headers['authorization'] = 'Bearer ' + gatewayKey;
  const r = await fetch(base + path, { ...opts, headers });
  const txt = await r.text();
  let body: any = null;
  try {
    body = txt ? JSON.parse(txt) : null;
  } catch {
    body = { raw: txt };
  }
  if (!r.ok) {
    const msg = body?.error?.message || body?.message || `HTTP ${r.status}`;
    throw new Error(msg);
  }
  return body as T;
}

export async function post<T = unknown>(path: string, body?: unknown): Promise<T> {
  return api<T>(path, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body ?? {}),
  });
}

export async function del<T = unknown>(path: string): Promise<T> {
  return api<T>(path, { method: 'DELETE' });
}

export async function minimizeToTray(): Promise<void> {
  if (isTauri()) await invoke('minimize_to_tray');
}

export async function quitApp(): Promise<void> {
  if (isTauri()) await invoke('quit_app');
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!url) return;
  if (isTauri()) await invoke('open_external', { url });
  else window.open(url, '_blank', 'noreferrer');
}

export async function openConfigDir(): Promise<void> {
  if (isTauri()) await invoke('open_config_dir');
}

/**
 * 让用户挑一份已有配置并切过去（桌面端专用）。
 *
 * 返回 `true` 表示已写入待生效路径并触发重启，调用方不要再刷新界面——
 * 进程马上会退出重开；`false` 表示用户取消了选择框。
 */
export async function switchConfigFile(): Promise<boolean> {
  if (!isTauri()) return false;
  const picked = await invoke<string | null>('pick_config_file');
  if (!picked) return false;
  await invoke('attach_config', { path: picked });
  return true;
}

export async function setMiniMode(mini: boolean): Promise<void> {
  if (isTauri()) await invoke('set_mini_mode', { mini });
}

export async function syncTrayTooltip(summary: string): Promise<void> {
  if (isTauri()) {
    try {
      await invoke('update_tray_tooltip', { text: summary });
    } catch {
      /* ignore */
    }
  }
}
