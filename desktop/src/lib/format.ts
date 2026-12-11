const nf = new Intl.NumberFormat('en-US');

export function fmtInt(n?: number | null): string {
  if (n == null || Number.isNaN(n)) return '—';
  return nf.format(Math.round(n));
}

export function fmtCompact(n?: number | null): string {
  if (n == null || Number.isNaN(n)) return '—';
  const a = Math.abs(n);
  if (a >= 1e8) return (n / 1e8).toFixed(a >= 1e9 ? 0 : 1) + ' 亿';
  if (a >= 1e4) return (n / 1e4).toFixed(a >= 1e5 ? 0 : 1) + ' 万';
  return fmtInt(n);
}

export function fmtMs(ms?: number | null): string {
  if (ms == null || ms <= 0) return '—';
  if (ms < 1000) return `${Math.round(ms)}ms`;
  return `${(ms / 1000).toFixed(ms < 10000 ? 2 : 1)}s`;
}

export function fmtDur(ms?: number | null): string {
  if (ms == null || ms < 0) return '—';
  const s = Math.floor(ms / 1000);
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = s % 60;
  if (d) return `${d} 天 ${h} 小时`;
  if (h) return `${h} 小时 ${m} 分`;
  if (m) return `${m} 分 ${ss} 秒`;
  return `${ss} 秒`;
}

export function fmtClock(ts?: number | null): string {
  if (!ts) return '—';
  const d = new Date(ts < 1e12 ? ts * 1000 : ts);
  if (Number.isNaN(d.getTime())) return '—';
  const p = (x: number) => String(x).padStart(2, '0');
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

export function fmtHm(ts?: number | null): string {
  if (!ts) return '—';
  const d = new Date(ts < 1e12 ? ts * 1000 : ts);
  if (Number.isNaN(d.getTime())) return '—';
  const p = (x: number) => String(x).padStart(2, '0');
  return `${p(d.getHours())}:${p(d.getMinutes())}`;
}

export function pct(a: number, b: number): number {
  return b > 0 ? (a / b) * 100 : 0;
}

/** 人民币金额（自适应精度：小额保留 4 位，大额 2 位） */
export function fmtCny(n?: number | null): string {
  if (n == null || Number.isNaN(n)) return '—';
  const a = Math.abs(n);
  if (a === 0) return '¥0';
  if (a < 0.01) return `¥${n.toFixed(4)}`;
  if (a < 1) return `¥${n.toFixed(3)}`;
  if (a < 1000) return `¥${n.toFixed(2)}`;
  return `¥${fmtCompact(n)}`;
}
