import { invoke } from '@tauri-apps/api/core';
import type { GatewayInfo } from '../types';

let gatewayBase = '';
let gatewayKey = localStorage.getItem('rg.key') || '';

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function initGatewayBridge(): Promise<GatewayInfo> {
  if (isTauri()) {
    const info = await invoke<GatewayInfo>('get_gateway_info');
    gatewayBase = info.baseUrl.replace(/\/$/, '');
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
  gatewayBase = (qGw || 'http://127.0.0.1:8788').replace(/\/$/, '');
  return {
    baseUrl: gatewayBase,
    entryKey: gatewayKey,
    version: '0.2.2',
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
  return gatewayBase || 'http://127.0.0.1:8788';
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
