/* ============================================================
   Relay Gateway 控制台
   交互原则：按下即反馈（不等 click）、可中断、不阻塞输入
   数据：只读接口免鉴权，写接口带 Bearer
   ============================================================ */
'use strict';

const $ = (id) => document.getElementById(id);
const el = (tag, cls, html) => {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (html != null) n.innerHTML = html;
  return n;
};

/* ---------- 状态 ---------- */
const st = {
  view: 'overview',
  key: localStorage.getItem('rg.key') || '',
  stats: null,
  series: [],
  seriesWin: 30,
  timer: null,
  busy: false,
  callsFilter: '',
  groups: { offset: 0, limit: 50, total: 0, rows: [], q: '', alive: true, enabled: false, tier: '' },
  models: { rows: [], q: '', onlyLive: false },
  pool: null,
  checkin: null,
  calls: [],
  inspGid: null,
};

const VIEW_META = {
  overview: ['概览', '实时吞吐、成功率与最近调用'],
  groups: ['接入站点', '按层级浏览、逐账号开关'],
  models: ['可用模型', '全池模型清单与可用账号数'],
  logs: ['调用记录', '最近两百次请求的结果与耗时'],
  pool: ['代理池', '出口 IP 库存、国家分布与测速'],
  checkin: ['签到', '站点签到状态与今日入账'],
  settings: ['设置与自检', '路由参数、接口清单与连通性测试'],
};

/* ---------- 工具 ---------- */
const nf = new Intl.NumberFormat('en-US');
const fmtInt = (n) => (n == null || isNaN(n) ? '—' : nf.format(Math.round(n)));

function fmtCompact(n) {
  if (n == null || isNaN(n)) return '—';
  const a = Math.abs(n);
  if (a >= 1e8) return (n / 1e8).toFixed(a >= 1e9 ? 0 : 1) + ' 亿';
  if (a >= 1e4) return (n / 1e4).toFixed(a >= 1e5 ? 0 : 1) + ' 万';
  return fmtInt(n);
}

function fmtMs(ms) {
  if (ms == null || ms <= 0) return '—';
  if (ms < 1000) return Math.round(ms) + 'ms';
  return (ms / 1000).toFixed(ms < 10000 ? 2 : 1) + 's';
}

function fmtDur(ms) {
  if (ms == null || ms < 0) return '—';
  const s = Math.floor(ms / 1000);
  const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600),
    m = Math.floor((s % 3600) / 60), ss = s % 60;
  if (d) return `${d} 天 ${h} 小时`;
  if (h) return `${h} 小时 ${m} 分`;
  if (m) return `${m} 分 ${ss} 秒`;
  return `${ss} 秒`;
}

function fmtClock(ts) {
  if (!ts) return '—';
  const d = new Date(ts < 1e12 ? ts * 1000 : ts);
  if (isNaN(d)) return '—';
  const p = (x) => String(x).padStart(2, '0');
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) =>
  ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

const pct = (a, b) => (b > 0 ? (a / b) * 100 : 0);

/* ---------- 网络 ---------- */
async function api(path, opts) {
  opts = opts || {};
  const h = Object.assign({ accept: 'application/json' }, opts.headers || {});
  if (st.key) h['authorization'] = 'Bearer ' + st.key;
  const r = await fetch(path, Object.assign({}, opts, { headers: h }));
  const txt = await r.text();
  let body = null;
  try { body = txt ? JSON.parse(txt) : null; } catch (e) { body = { raw: txt }; }
  if (!r.ok) {
    const msg = (body && (body.error?.message || body.message)) || `HTTP ${r.status}`;
    if (r.status === 401) toast('入口密钥无效，点右上角钥匙图标设置', 'bad');
    throw new Error(msg);
  }
  return body;
}

async function post(path, body) {
  return api(path, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body || {}),
  });
}

/* ---------- 提示 ---------- */
// 表格点击表头排序（HIG：桌面端多列表格应能按列排序，再点反向）。
// 数字列按数值排，其余按本地化字符串；空的排最后，不论升降序。
const SORTABLE_SKIP = new Set(['', '操作']);
function cellKey(td) {
  const raw = (td.dataset.v !== undefined ? td.dataset.v : td.textContent) || '';
  const t = raw.replace(/[\s,]/g, '').replace(/[^0-9.\-+eE]/g, '');
  if (t && /^-?\d+(\.\d+)?([eE][-+]?\d+)?$/.test(t)) return { n: parseFloat(t), s: '' };
  return { n: null, s: raw.trim().toLowerCase() };
}
function sortTable(tbl, th) {
  const head = th.parentElement;
  const idx = Array.from(head.children).indexOf(th);
  const label = (th.textContent || '').trim();
  if (SORTABLE_SKIP.has(label)) return;
  const dir = th.getAttribute('aria-sort') === 'ascending' ? -1 : 1;
  Array.from(head.children).forEach((h) => h.removeAttribute('aria-sort'));
  th.setAttribute('aria-sort', dir === 1 ? 'ascending' : 'descending');
  const tb = tbl.tBodies[0];
  if (!tb) return;
  const rows = Array.from(tb.rows);
  rows.sort((a, b) => {
    const ka = cellKey(a.cells[idx] || a.cells[a.cells.length - 1]);
    const kb = cellKey(b.cells[idx] || b.cells[b.cells.length - 1]);
    const ea = ka.n === null && !ka.s;
    const eb = kb.n === null && !kb.s;
    if (ea !== eb) return ea ? 1 : -1;
    if (ka.n !== null && kb.n !== null) return (ka.n - kb.n) * dir;
    return ka.s.localeCompare(kb.s, 'zh-Hans-CN') * dir;
  });
  rows.forEach((r) => tb.appendChild(r));
}

// 表头可聚焦：表格重绘后用 MutationObserver 补 tabindex，保证键盘能排序。
new MutationObserver((list) => {
  for (const m of list) {
    for (const n of m.addedNodes) {
      if (n.nodeType !== 1) continue;
      const ths = n.matches && n.matches('.tbl thead th') ? [n] : (n.querySelectorAll ? n.querySelectorAll('.tbl thead th') : []);
      ths.forEach((th) => {
        if (!th.hasAttribute('tabindex')) th.setAttribute('tabindex', '0');
      });
    }
  }
}).observe(document.body, { childList: true, subtree: true });

// 不逐个表头绑定：表格是整块重绘的，用事件委托一次管住所有表。
document.addEventListener('click', (ev) => {
  const th = ev.target.closest && ev.target.closest('.tbl thead th');
  if (!th) return;
  const tbl = th.closest('table');
  if (tbl) sortTable(tbl, th);
});
document.addEventListener('keydown', (ev) => {
  if (ev.key !== 'Enter' && ev.key !== ' ') return;
  const th = ev.target.closest && ev.target.closest('.tbl thead th');
  if (!th) return;
  ev.preventDefault();
  const tbl = th.closest('table');
  if (tbl) sortTable(tbl, th);
});

function toast(msg, kind) {
  const n = el('div', 'toast' + (kind ? ' is-' + kind : ''));
  n.innerHTML = `<i class="dot ${kind === 'bad' ? 'bad' : kind === 'warn' ? 'warn' : 'ok'}"></i><span>${esc(msg)}</span>`;
  $('toasts').appendChild(n);
  setTimeout(() => {
    n.classList.add('is-gone');
    setTimeout(() => n.remove(), 240);
  }, kind === 'bad' ? 4200 : 2400);
}

/* ---------- 视图切换 ---------- */
function setView(v, push) {
  if (!VIEW_META[v]) v = 'overview';
  st.view = v;
  document.querySelectorAll('.rg-nav-item').forEach((b) => b.classList.toggle('is-on', b.dataset.view === v));
  document.querySelectorAll('.view').forEach((s) => s.classList.toggle('is-on', s.id === 'view-' + v));
  const [t, sub] = VIEW_META[v];
  $('tbTitle').textContent = t;
  $('tbSub').textContent = sub;
  localStorage.setItem('rg.view', v);
  if (push !== false && location.hash !== '#' + v) history.replaceState(null, '', '#' + v);
  $('content').scrollTop = 0;
  refresh();
}

function refresh() {
  const v = st.view;
  if (v === 'overview') loadOverview();
  else if (v === 'groups') loadGroups();
  else if (v === 'models') loadModels();
  else if (v === 'logs') loadLogs();
  else if (v === 'pool') loadPool();
  else if (v === 'checkin') loadCheckin();
  else if (v === 'settings') loadSettings();
}

/* ---------- 侧栏与状态栏 ---------- */
function paintRail(s) {
  if (!s) return;
  const t = s.totals || {};
  $('navGroups').textContent = fmtCompact(t.groups_alive || 0);
  $('navModels').textContent = fmtCompact(t.models || 0);
  $('navPool').textContent = fmtCompact((s.pool && s.pool.alive) || 0);
  const ck = s.checkin || {};
  $('navCheckin').textContent = ck.running ? '运行中' : fmtCompact(ck.ok_today || 0);
  $('navCalls').textContent = fmtCompact(((s.req && s.req.ok) || 0) + ((s.req && s.req.fail) || 0));
  $('navUptime').textContent = '';
  $('sbListen').textContent = (s.settings && s.settings.listen) || '—';
  $('sbUptime').textContent = fmtDur(s.uptime_ms);
  const req = s.req || {};
  $('sbReq').textContent = `请求 ${fmtCompact((req.ok || 0) + (req.fail || 0))} · 成功 ${fmtCompact(req.ok || 0)} · 失败 ${fmtCompact(req.fail || 0)}`;
  $('sbPool').textContent = `出口 ${fmtCompact((s.pool && s.pool.alive) || 0)} / ${fmtCompact((s.pool && s.pool.total) || 0)}`;
  const dot = $('sbDot');
  dot.className = 'dot ' + ((req.fail || 0) > 0 && (req.ok || 0) === 0 ? 'bad' : 'ok');
  $('sbState').textContent = '运行中';
  $('sbSync').textContent = '更新 ' + fmtClock(Date.now());
}

/* ---------- 概览 ---------- */
async function loadOverview() {
  let s;
  try { s = await api('/api/stats?lite=1'); } catch (e) { return; }
  st.stats = s;
  paintRail(s);

  const t = s.totals || {}, p = s.pool || {}, ck = s.checkin || {}, req = s.req || {};
  const okN = req.ok || 0, failN = req.fail || 0;
  const met = [
    ['活跃站点', fmtCompact(t.groups_alive), `共 ${fmtCompact(t.groups)} 个，启用 ${fmtCompact(t.groups_enabled)}`, 'ok'],
    ['账号', fmtCompact(t.accounts), '跨全部站点', ''],
    ['可用模型', fmtCompact(t.models), '全池去重', 'info'],
    ['出口 IP', fmtCompact(p.alive), `库存 ${fmtCompact(p.total)}，国内 ${fmtCompact(p.cn)}`, p.alive > 0 ? 'ok' : 'warn'],
    ['今日签到', fmtCompact(ck.ok_today), ck.running ? '正在运行' : `站点 ${fmtCompact(ck.sites)}`, 'purple'],
    ['今日入账', fmtCompact(ck.today_in), '按各站倍率折算', 'purple'],
    ['请求成功', fmtCompact(okN), okN + failN > 0 ? `成功率 ${pct(okN, okN + failN).toFixed(1)}%` : '尚无请求', okN > 0 ? 'ok' : ''],
    ['请求失败', fmtCompact(failN), '含上游错误与超时', failN > 0 ? 'bad' : ''],
  ];
  $('ovMetrics').innerHTML = met.map(([k, v, sub, tone]) =>
    `<div class="metric${tone ? ' is-' + tone : ''}"><k>${k}</k>` +
    `<b class="${tone || ''}">${v}</b><s>${esc(sub)}</s></div>`).join('');

  paintCalls(s.calls || []);
  paintHot(s.routes || []);
  paintSys(s);
  paintActions();
  loadSeries();
}

async function loadSeries() {
  let d;
  try { d = await api('/api/series?minutes=' + st.seriesWin); } catch (e) { return; }
  st.series = (d && d.series) || [];
  $('ovSeriesHint').textContent = `近 ${st.seriesWin} 分钟`;
  paintChart();
  paintRing();
}

function paintChart() {
  const box = $('ovChart');
  const data = st.series || [];
  if (!data.length) {
    box.innerHTML = `<div class="empty"><b>暂无采样</b><span>请求进来后会每分钟记录一次</span></div>`;
    return;
  }
  const W = 620, H = 132, P = { l: 30, r: 8, t: 8, b: 18 };
  const iw = W - P.l - P.r, ih = H - P.t - P.b;
  const vals = data.map((x) => (x.ok || 0) + (x.fail || 0));
  const fails = data.map((x) => x.fail || 0);
  const max = Math.max(1, ...vals);
  const n = data.length;
  const X = (i) => P.l + (n === 1 ? iw / 2 : (i / (n - 1)) * iw);
  const Y = (v) => P.t + ih - (v / max) * ih;

  const line = vals.map((v, i) => `${i ? 'L' : 'M'}${X(i).toFixed(1)},${Y(v).toFixed(1)}`).join(' ');
  const area = `${line} L${X(n - 1).toFixed(1)},${P.t + ih} L${X(0).toFixed(1)},${P.t + ih} Z`;
  const fline = fails.map((v, i) => `${i ? 'L' : 'M'}${X(i).toFixed(1)},${Y(v).toFixed(1)}`).join(' ');

  const ticks = [0, 0.5, 1].map((f) => {
    const y = P.t + ih - f * ih;
    return `<line class="grid-l" x1="${P.l}" x2="${W - P.r}" y1="${y.toFixed(1)}" y2="${y.toFixed(1)}"/>
            <text class="axis" x="${P.l - 6}" y="${(y + 3).toFixed(1)}" text-anchor="end">${Math.round(max * f)}</text>`;
  }).join('');

  const step = Math.max(1, Math.floor(n / 6));
  const xlab = data.map((x, i) => {
    if (i % step && i !== n - 1) return '';
    const d = new Date(x.ts * 1000);
    const p2 = (q) => String(q).padStart(2, '0');
    return `<text class="axis" x="${X(i).toFixed(1)}" y="${H - 4}" text-anchor="middle">${p2(d.getHours())}:${p2(d.getMinutes())}</text>`;
  }).join('');

  const last = vals[n - 1] || 0, lastX = X(n - 1), lastY = Y(last);
  box.innerHTML = `<svg class="chart" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">
    ${ticks}
    <path class="area" d="${area}"/>
    <path class="line" d="${line}"/>
    ${fails.some((v) => v > 0) ? `<path class="line-fail" d="${fline}"/>` : ''}
    <circle class="pt" cx="${lastX.toFixed(1)}" cy="${lastY.toFixed(1)}" r="3"/>
    ${xlab}
  </svg>`;
}

function paintRing() {
  const s = st.stats || {};
  const req = s.req || {};
  const ok = req.ok || 0, fail = req.fail || 0;
  const rate = ok + fail > 0 ? pct(ok, ok + fail) : 0;
  const R = 38, C = 2 * Math.PI * R, off = C * (1 - rate / 100);
  const tone = rate >= 95 ? 'var(--green)' : rate >= 70 ? 'var(--orange)' : 'var(--red)';
  $('ovRing').innerHTML = `<div class="ringrow">
    <svg class="ring" viewBox="0 0 92 92">
      <circle class="track" cx="46" cy="46" r="${R}"/>
      <circle class="val" cx="46" cy="46" r="${R}" stroke="${tone}"
        stroke-dasharray="${C.toFixed(1)}" stroke-dashoffset="${off.toFixed(1)}"
        transform="rotate(-90 46 46)"/>
    </svg>
    <div class="ringtxt">
      <b>${ok + fail > 0 ? rate.toFixed(1) + '%' : '—'}</b>
      <span>成功 ${fmtCompact(ok)} · 失败 ${fmtCompact(fail)}</span>
      <span>最近客户端 ${req.last_client_ts ? fmtClock(req.last_client_ts) : '—'}</span>
    </div>
  </div>`;
}

function callsTable(rows) {
  if (!rows.length) return `<div class="empty"><b>还没有调用</b><span>客户端首次请求后会出现在这里</span></div>`;
  const body = rows.map((c) => {
    const okc = c.ok ? 'ok' : 'bad';
    return `<tr>
      <td class="nowrap dim mono">${fmtClock(c.ts)}</td>
      <td class="clip"><span class="mono">${esc(c.model || '—')}</span></td>
      <td class="clip dim">${esc(c.gid || '—')}</td>
      <td class="clip dim">${esc(c.account || '—')}</td>
      <td class="num nowrap">${fmtMs(c.ms)}</td>
      <td class="nowrap"><span class="pill ${okc}">${c.ok ? '成功' : '失败'}</span></td>
      <td class="clip dim">${esc(c.note || '')}</td>
    </tr>`;
  }).join('');
  return `<table class="tbl"><thead><tr>
      <th>时间</th><th>模型</th><th>站点</th><th>账号</th><th class="num">耗时</th><th>结果</th><th>备注</th>
    </tr></thead><tbody>${body}</tbody></table>`;
}

function paintCalls(calls) {
  st.calls = calls || [];
  let rows = st.calls;
  if ($('ovOnlyFail').checked) rows = rows.filter((c) => !c.ok);
  $('ovCalls').innerHTML = callsTable(rows.slice(0, 24));
}

function paintHot(routes) {
  const rows = (routes || []).slice().sort((a, b) => (b.attempts || 0) - (a.attempts || 0)).slice(0, 9);
  if (!rows.length) {
    $('ovHot').innerHTML = `<div class="empty"><b>还没有模型调用</b><span>热门模型按调用次数排序</span></div>`;
    return;
  }
  const max = Math.max(1, ...rows.map((r) => r.attempts || 0));
  $('ovHot').innerHTML = `<div class="bars">` + rows.map((r) => {
    const okr = r.attempts > 0 ? pct(r.ok || 0, r.attempts) : 0;
    return `<div class="bar-row">
      <div class="bar-name mono">${esc(r.model || '—')}</div>
      <div class="bar-val">${fmtInt(r.attempts)} · ${okr.toFixed(0)}%</div>
      <div class="bar-track"><i style="width:${((r.attempts || 0) / max * 100).toFixed(1)}%"></i></div>
    </div>`;
  }).join('') + `</div>`;
}

function kv(k, v) { return `<div class="kv"><k>${k}</k><v>${v}</v></div>`; }

function paintSys(s) {
  const pool = s.pool || {}, ck = s.checkin || {}, set = s.settings || {};
  $('ovSys').innerHTML = `<div class="kvlist">
    ${kv('引擎', '<span>Rust</span>')}
    ${kv('启动时间', `<span class="mono">${fmtClock(s.boot_ts)}</span>`)}
    ${kv('运行时长', `<span>${fmtDur(s.uptime_ms)}</span>`)}
    ${kv('监听地址', `<span class="mono">${esc(set.listen || '—')}</span>`)}
    ${kv('账号池', `<span>${esc(set.balance_pool || '—')}</span>`)}
    ${kv('通配兜底', set.wildcard_fallback ? '<span class="pill ok">开启</span>' : '<span class="pill">关闭</span>')}
    ${kv('代理范围', `<span>${esc(pool.scope || '—')}</span>`)}
    ${kv('签到站点', `<span>${fmtInt(ck.sites)} 个，状态 ${fmtInt(ck.state_sites)} 条</span>`)}
    ${kv('反复失败', ck.failing > 0 ? `<span class="pill bad">${fmtInt(ck.failing)}</span>` : '<span class="dim">无</span>')}
  </div>`;
}

function paintActions() {
  const acts = [
    ['重新加载配置', '把 gateway_config.json 的改动立刻生效', 'act-reload'],
    ['拉取新出口', '从公开源抓代理 IP 入池', 'act-fetch'],
    ['测速 300 个', '按延迟排序验证出口可用性', 'act-verify'],
    ['跳转签到', '查看签到状态并发起签到', 'act-checkin'],
    ['连通性自检', '真实发一次请求验证链路', 'act-test'],
    ['全部换新出口', '解绑所有账号，重挑代理 IP', 'act-rebind'],
    ['重置冷却与黑名单', '让被摘除的账号重新参与调度', 'act-recheck'],
  ];
  $('ovActions').innerHTML = `<div class="btnrow" style="flex-direction:column;align-items:stretch;gap:6px">` +
    acts.map(([t, s, a]) => `<button class="btn" data-act="${a}" style="justify-content:flex-start;height:auto;padding:7px 10px">
      <span style="text-align:left"><b style="font-weight:500">${t}</b>
      <span style="display:block;font-size:11px;color:var(--label-3);font-weight:400">${s}</span></span>
    </button>`).join('') + `</div>`;
}

/* ---------- 站点 ---------- */
async function loadGroups() {
  const g = st.groups;
  const qs = new URLSearchParams();
  qs.set('offset', g.offset);
  qs.set('limit', g.limit);
  if (g.q) qs.set('q', g.q);
  if (g.alive) qs.set('alive', '1');
  if (g.enabled) qs.set('enabled', '1');
  if (g.tier) qs.set('tier', g.tier);
  let d;
  try { d = await api('/api/groups?' + qs.toString()); } catch (e) { return; }
  g.total = d.total || 0;
  g.rows = d.data || [];
  $('gCount').textContent = `${fmtInt(g.total)} 个站点`;

  if (!g.rows.length) {
    $('gBody').innerHTML = `<div class="empty"><b>没有匹配的站点</b><span>调低筛选条件试试</span></div>`;
  } else {
    const body = g.rows.map((r) => {
      const alive = r.alive || 0, acc = r.accounts || 0;
      const tierName = { fast: '快速', normal: '普通', slow: '慢速' }[r.tier] || '未分级';
      const tierCls = r.tier === 'fast' ? 'ok' : r.tier === 'slow' ? 'warn' : '';
      const statePill = !r.enabled ? '<span class="pill">已停用</span>'
        : alive > 0 ? `<span class="pill ok">${alive} 活</span>`
          : r.cooled > 0 ? `<span class="pill warn">冷却 ${r.cooled}</span>`
            : '<span class="pill bad">无活号</span>';
      return `<tr class="is-click" data-gid="${esc(r.id)}">
        <td><div class="cell2"><b>${esc(r.name || r.id)}</b><span class="mono">${esc(r.path || '')}</span></div></td>
        <td><span class="pill ${tierCls}">${tierName}</span></td>
        <td class="num">${fmtInt(acc)}</td>
        <td class="num">${fmtInt(alive)}</td>
        <td class="num dim">${fmtInt(r.accounts - alive)}</td>
        <td class="num dim">${fmtInt(r.ok)}</td>
        <td class="num dim">${fmtInt(r.fail)}</td>
        <td>${r.use_proxy ? '<span class="pill info">代理</span>' : '<span class="pill">直连</span>'}</td>
        <td>${statePill}</td>
      </tr>`;
    }).join('');
    $('gBody').innerHTML = `<table class="tbl"><thead><tr>
      <th>站点</th><th>层级</th><th class="num">账号</th><th class="num">活号</th>
      <th class="num">冷却</th><th class="num">成功</th><th class="num">失败</th><th>出口</th><th>状态</th>
    </tr></thead><tbody>${body}</tbody></table>`;
    $('gBody').querySelectorAll('tr[data-gid]').forEach((tr) => {
      tr.addEventListener('click', () => openInspector(tr.dataset.gid));
    });
  }

  const from = g.total ? g.offset + 1 : 0;
  const to = Math.min(g.offset + g.limit, g.total);
  $('gRange').textContent = `${fmtInt(from)}–${fmtInt(to)} / ${fmtInt(g.total)}`;
  $('gPrev').disabled = g.offset <= 0;
  $('gNext').disabled = g.offset + g.limit >= g.total;
}

/* ---------- 模型 ---------- */
async function loadModels() {
  let d;
  try { d = await api('/api/models'); } catch (e) { return; }
  st.models.rows = (d && d.data) || [];
  paintModels();
}

function paintModels() {
  const m = st.models;
  const q = m.q.toLowerCase();
  let rows = m.rows.filter((r) => {
    if (m.onlyLive && !(r.accounts_alive > 0)) return false;
    if (!q) return true;
    return (r.model || '').toLowerCase().includes(q) || (r.key || '').includes(q);
  });
  $('mCount').textContent = `${fmtInt(rows.length)} / ${fmtInt(m.rows.length)} 个模型`;
  if (!rows.length) {
    $('mBody').innerHTML = `<div class="empty"><b>没有匹配的模型</b><span>换个关键词试试</span></div>`;
    return;
  }
  const max = Math.max(1, ...rows.map((r) => r.accounts_alive || 0));
  const body = rows.slice(0, 500).map((r) => {
    const al = r.accounts_alive || 0;
    const raw = Array.isArray(r.spellings) ? r.spellings : [];
    const sp = raw.filter((x) => x !== r.model).slice(0, 4);
    return `<tr>
      <td><span class="mono strong">${esc(r.model || r.key)}</span></td>
      <td class="dim"><div class="chipline">${sp.length ? sp.map((s) => `<span class="chip mono">${esc(s)}</span>`).join('') : '<span class="dim">—</span>'}</div></td>
      <td class="num"><span class="pill ${al > 0 ? 'ok' : 'bad'}">${fmtInt(al)}</span></td>
      <td style="width:140px"><div class="bar-track"><i style="width:${(al / max * 100).toFixed(1)}%"></i></div></td>
    </tr>`;
  }).join('');
  $('mBody').innerHTML = `<table class="tbl"><thead><tr>
    <th>模型</th><th>别名与变体</th><th class="num">可用账号</th><th>占比</th>
  </tr></thead><tbody>${body}</tbody></table>`;
}

/* ---------- 调用记录 ---------- */
async function loadLogs() {
  let s;
  try { s = await api('/api/stats?lite=1'); } catch (e) { return; }
  st.calls = s.calls || [];
  paintRail(s);
  let rows = st.calls;
  const f = st.callsFilter;
  if (f === 'ok') rows = rows.filter((c) => c.ok);
  if (f === 'fail') rows = rows.filter((c) => !c.ok);
  $('lHint').textContent = `${fmtInt(rows.length)} 条记录`;
  $('lBody').innerHTML = callsTable(rows);
}

/* ---------- 代理池 ---------- */
async function loadPool() {
  let d;
  try { d = await api('/api/proxy'); } catch (e) { return; }
  st.pool = d;
  const s = d.stats || {};
  const met = [
    ['库存', fmtCompact(s.total), '含未验证', ''],
    ['可用出口', fmtCompact(s.alive), '已验证延迟', s.alive > 0 ? 'ok' : 'warn'],
    ['国内', fmtCompact(s.cn), 'CN 出口', ''],
    ['海外', fmtCompact(s.foreign), '其它地区', ''],
    ['拉黑中', fmtCompact(Math.max(0, (s.total || 0) - (s.alive || 0))), '冷却或失败', ''],
    ['末次拉取', s.last_refresh ? fmtClock(s.last_refresh * 1000) : '—', '每 30 分钟自动', ''],
  ];
  $('pMetrics').innerHTML = met.map(([k, v, sub]) =>
    `<div class="metric"><k>${k}</k><b>${v}</b><s>${esc(sub)}</s></div>`).join('');

  document.querySelectorAll('#pScope button').forEach((b) => b.classList.toggle('is-on', b.dataset.scope === d.scope));

  const cs = s.countries || [];
  if (!cs.length) {
    $('pCountries').innerHTML = `<div class="empty"><b>还没有地理信息</b><span>测速时会给每个出口标注国家</span></div>`;
  } else {
    const max = Math.max(1, ...cs.map((c) => c.n || 0));
    $('pCountries').innerHTML = `<div class="chipline">` + cs.map((c) =>
      `<span class="chip"><b>${esc(c.code === '' ? '未知' : c.code)}</b>${fmtInt(c.n)}<i style="width:${Math.max(3, (c.n / max) * 34).toFixed(0)}px"></i></span>`
    ).join('') + `</div>`;
  }

  $('pMeta').textContent = `末次测速 ${s.last_verify ? fmtClock(s.last_verify * 1000) : '—'}`;

  const blk = d.blocked || [];
  $('pBlockedCard').hidden = !blk.length;
  if (blk.length) {
    $('pBlockedHint').textContent = `${fmtInt(blk.length)} 个出口在冷却`;
    $('pBlocked').innerHTML = `<table class="tbl"><thead><tr>
      <th>出口</th><th>国家</th><th class="num">失败</th><th>解除时间</th><th></th>
    </tr></thead><tbody>` + blk.map((r) => `<tr>
      <td class="mono clip">${esc(r.url)}</td>
      <td class="nowrap">${r.country ? `<span class="pill info">${esc(r.country)}</span>` : '<span class="dim">—</span>'}</td>
      <td class="num">${fmtInt(r.fail_streak)}</td>
      <td class="nowrap dim">${fmtClock(r.bad_until * 1000)}</td>
      <td class="num"><button class="btn btn-sm btn-ghost" data-unblk="${esc(r.url)}">解除</button></td>
    </tr>`).join('') + `</tbody></table>`;
  }
  const rows = d.samples || [];
  if (!rows.length) {
    $('pBody').innerHTML = `<div class="empty"><b>池子里还没有出口</b><span>点「拉取新出口」抓一批回来</span></div>`;
    return;
  }
  const body = rows.map((r) => {
    const reg = { cn: '国内', foreign: '海外', unknown: '未知' }[r.region] || r.region || '—';
    return `<tr>
      <td class="mono clip">${esc(r.url)}</td>
      <td><span class="pill">${esc((r.scheme || 'http').toUpperCase())}</span></td>
      <td class="nowrap">${r.country ? `<span class="pill info">${esc(r.country)}</span>` : '<span class="dim">—</span>'}</td>
      <td class="nowrap dim">${esc(reg)}</td>
      <td class="num">${fmtMs(r.latency_ms)}</td>
      <td class="num ${r.fail_streak > 2 ? 'strong' : 'dim'}">${fmtInt(r.fail_streak)}</td>
      <td class="dim clip">${esc(r.source || '')}</td>
      <td class="num"><button class="btn btn-sm btn-ghost" data-blk="${esc(r.url)}">拉黑</button></td>
    </tr>`;
  }).join('');
  $('pBody').innerHTML = `<table class="tbl"><thead><tr>
    <th>出口</th><th>协议</th><th>国家</th><th>地域</th><th class="num">延迟</th><th class="num">失败</th><th>来源</th><th></th>
  </tr></thead><tbody>${body}</tbody></table>`;
  bindPool();
}

// 样本行的"拉黑"按钮：这次能出字、下次不一定，人工判断比自动规则靠谱。
function bindPool() {
  $('pBody').querySelectorAll('[data-blk]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      if (!st.key) { askKey(); if (!st.key) return; }
      const url = btn.dataset.blk;
      try {
        await api('/api/proxy/blacklist', {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ url, hours: 6 }),
        });
        toast('已拉黑 6 小时');
        loadPool();
      } catch (e) { toast(e.message, 'bad'); }
    });
  });
  $('pBlocked').querySelectorAll('[data-unblk]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      if (!st.key) { askKey(); if (!st.key) return; }
      try {
        await api('/api/proxy/blacklist', {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ url: btn.dataset.unblk, hours: 0 }),
        });
        toast('已解除拉黑');
        loadPool();
      } catch (e) { toast(e.message, 'bad'); }
    });
  });
}

/* ---------- 签到 ---------- */
async function loadCheckin() {
  let d;
  try { d = await api('/api/checkin/status'); } catch (e) { return; }
  st.checkin = d;
  const met = [
    ['站点', fmtCompact(d.sites), `状态记录 ${fmtCompact(d.state_sites)}`, ''],
    ['今日成功', fmtCompact(d.ok_today), d.running ? '正在运行' : '已完成', d.ok_today > 0 ? 'ok' : ''],
    ['今日入账', fmtCompact(d.today_in), '折算后金额', 'purple'],
    ['反复失败', fmtCompact(d.failing), d.failing > 0 ? '连续三次以上' : '无', d.failing > 0 ? 'bad' : ''],
  ];
  $('cMetrics').innerHTML = met.map(([k, v, sub]) =>
    `<div class="metric"><k>${k}</k><b>${v}</b><s>${esc(sub)}</s></div>`).join('');

  $('cHint').textContent = d.running ? '签到进行中…' : `共 ${fmtInt((d.recent || []).length)} 条记录`;
  $('cRun').disabled = !!d.running;
  $('cRun').textContent = d.running ? '运行中…' : '立即签到';

  let rows = d.recent || [];
  if ($('cOnlyFail').checked) rows = rows.filter((r) => !r.ok);
  if (!rows.length) {
    $('cBody').innerHTML = `<div class="empty"><b>没有签到记录</b><span>点「立即签到」跑一轮</span></div>`;
    return;
  }
  const body = rows.slice(0, 300).map((r) => `<tr>
    <td class="clip"><span class="strong">${esc(r.name)}</span></td>
    <td class="nowrap"><span class="pill ${r.ok ? 'ok' : 'bad'}">${r.ok ? '成功' : '失败'}</span></td>
    <td class="clip dim">${esc(r.message || '')}</td>
    <td class="num ${r.today_in > 0 ? 'strong' : 'dim'}">${r.today_in > 0 ? fmtCompact(r.today_in) : '—'}</td>
    <td class="nowrap dim mono">${fmtClock(r.ts)}</td>
  </tr>`).join('');
  $('cBody').innerHTML = `<table class="tbl"><thead><tr>
    <th>站点</th><th>结果</th><th>消息</th><th class="num">入账</th><th>时间</th>
  </tr></thead><tbody>${body}</tbody></table>`;

  loadCheckinSites();
}

/* ---------- 签到站点清单（分页） ---------- */
async function loadCheckinSites() {
  const f = st.csFilter || 'all';
  const off = st.csOffset || 0;
  const q = ($('csQ') || {}).value || '';
  let d;
  try {
    d = await api(`/api/checkin/sites?filter=${encodeURIComponent(f)}&offset=${off}&limit=120&q=${encodeURIComponent(q.trim())}`);
  } catch (e) {
    $('csBody').innerHTML = `<div class="empty"><b>读取失败</b><span>${esc(e.message)}</span></div>`;
    return;
  }
  const rows = d.data || [];
  st.csReturned = rows.length;
  $('csHint').textContent = `${fmtInt(d.total)} 个站 · 当前 ${f === 'all' ? '全部' : f === 'todo' ? '今日未跑' : f === 'skip' ? '已跳过' : f === 'fail' ? '失败' : '转发组'}`;
  $('csRange').textContent = rows.length
    ? `${off + 1}–${off + rows.length}`
    : '0';
  $('csPrev').disabled = off <= 0;
  $('csNext').disabled = rows.length < 120;
  if (!rows.length) {
    $('csBody').innerHTML = `<div class="empty"><b>没有匹配的站点</b><span>换个筛选条件或关键词</span></div>`;
    return;
  }
  const body = rows.map((x) => {
    const state = x.skip
      ? '<span class="pill">今日跳过</span>'
      : x.done_today
        ? '<span class="pill ok">已签到</span>'
        : x.ok === false
          ? '<span class="pill bad">上次失败</span>'
          : '<span class="pill warn">待跑</span>';
    return `<tr>
      <td class="clip"><span class="strong">${esc(x.name)}</span></td>
      <td class="clip dim mono small">${esc((x.base_url || '').replace(/^https?:\/\//, ''))}</td>
      <td class="nowrap dim">${esc(x.type)}</td>
      <td class="num">${x.accounts}</td>
      <td class="nowrap">${state}</td>
      <td class="clip dim">${esc(x.msg || '')}</td>
      <td class="num dim">${x.cool_left_s > 0 ? Math.round(x.cool_left_s / 60) + ' 分' : '—'}</td>
    </tr>`;
  }).join('');
  $('csBody').innerHTML = `<table class="tbl"><thead><tr>
    <th>站点</th><th>域名</th><th>类型</th><th class="num">账号</th><th>状态</th><th>上次消息</th><th class="num">冷却</th>
  </tr></thead><tbody>${body}</tbody></table>`;
}

/* ---------- 需人工过码 ---------- */
async function loadManual() {
  const card = $('cManualCard');
  card.hidden = false;
  const q = ($('cmQ').value || '').trim().toLowerCase();
  let d;
  try { d = await api('/api/checkin/manual'); } catch (e) {
    $('cmBody').innerHTML = `<div class="empty"><b>读取失败</b><span>${esc(e.message)}</span></div>`;
    return;
  }
  const rows = (d.list || []).filter((x) =>
    !q || (x.name || '').toLowerCase().includes(q) || (x.base_url || '').toLowerCase().includes(q));
  $('cmHint').textContent = `${rows.length} / ${d.count} 个站今天还没签上`;
  if (!rows.length) {
    $('cmBody').innerHTML = `<div class="empty"><b>没有要手动处理的站</b><span>今天该签的都签完了</span></div>`;
    return;
  }
  $('cmBody').innerHTML = `<table class="tbl"><thead><tr>
    <th>站点</th><th>账号</th><th>密码</th><th>原因</th><th></th>
  </tr></thead><tbody>${rows.map((x) => `<tr>
    <td class="clip"><span class="strong">${esc(x.name)}</span><div class="dim small mono">${esc(x.login_page || '')}</div></td>
    <td class="clip mono small">${esc(x.username || '')}</td>
    <td class="clip mono small dim">${esc(x.password || '')}</td>
    <td class="clip dim small">${esc(x.reason || '')}</td>
    <td class="nowrap"><a class="btn btn-sm" href="${esc(x.login_page || '#')}" target="_blank" rel="noreferrer">打开登录页</a></td>
  </tr>`).join('')}</tbody></table>`;
}

/* ---------- 设置 ---------- */
async function loadSettings() {
  let s;
  try { s = await api('/api/stats?lite=1'); } catch (e) { return; }
  st.stats = s;
  paintRail(s);
  const set = s.settings || {};
  document.querySelectorAll('#sPool button').forEach((b) => b.classList.toggle('is-on', b.dataset.pool === set.balance_pool));
  $('sWildcard').classList.toggle('is-on', !!set.wildcard_fallback);
  if (!$('sKey').value && st.key) $('sKey').value = st.key;

  $('sEndpoints').innerHTML = [
    ['POST', '/v1/chat/completions', '全局对话'],
    ['POST', '/v1/responses', 'Responses API'],
    ['GET', '/v1/models', '模型清单'],
    ['POST', '/&lt;站点路径&gt;/v1/chat/completions', '定点站点'],
    ['GET', '/api/stats', '控制台数据'],
  ].map(([m, p, h]) => `<div class="endpoint">
      <span class="m ${m === 'POST' ? 'post' : ''}">${m}</span>
      <code>${p}</code><em>${h}</em>
    </div>`).join('');

  $('sKernel').innerHTML = `<div class="kvlist">
    ${kv('引擎', '<span>Rust · axum + reqwest</span>')}
    ${kv('版本', '<span class="mono">0.2.2</span>')}
    ${kv('运行时长', `<span>${fmtDur(s.uptime_ms)}</span>`)}
    ${kv('监听', `<span class="mono">${esc(set.listen || '—')}</span>`)}
    ${kv('入口密钥', set.entry_key_set ? '<span class="pill ok">已设置</span>' : '<span class="pill warn">未设置</span>')}
  </div>`;

  loadCaps();
}

/* ---------- 能力快照 ---------- */
async function loadCaps() {
  let d;
  try { d = await api('/api/caps'); } catch (e) { return; }
  const ttlH = Math.round((d.ttl_secs || 0) / 3600);
  const need = (d.hot || []).filter((x) => x.needs_probe).length;
  $('sCaps').innerHTML = `
    ${kv('快照目录', `<span class="mono small">${esc(d.dir || '—')}</span>`)}
    ${kv('已测模型', `<span>${fmtInt(d.snapshots || 0)}</span>`)}
    ${kv('有效期', `<span>${ttlH} 小时</span>`)}
    ${kv('热模型待补测', need ? `<span class="pill warn">${need} 个</span>` : '<span class="pill ok">都已覆盖</span>')}`;
  $('kHot').innerHTML = (d.hot || [])
    .slice(0, 30)
    .map((x) => `<option value="${esc(x.model)}"></option>`)
    .join('');
  const top = (d.hot || [])[0];
  $('kHint').textContent = d.exists
    ? `目录里已有 ${fmtInt(d.snapshots || 0)} 份快照；补测会真实请求上游，只对冷门模型按需执行。`
    : '目录里还没有快照，冷门模型只能靠站方清单猜，容易撞到假支持。';
  if (!$('kModel').value && top) $('kModel').value = top.needs_probe ? top.model : '';
}

async function doCaps() {
  const model = ($('kModel').value || '').trim();
  if (!model) { toast('先填模型名', 'warn'); return; }
  if (!st.key) { askKey(); if (!st.key) return; }
  const b = $('kRun');
  b.disabled = true;
  const old = b.textContent;
  b.textContent = '探测中…';
  $('kHint').textContent = `正在对 ${model} 跑探测，站点多时可能要一两分钟…`;
  const t0 = Date.now();
  try {
    const r = await post('/api/caps/probe', { model, concurrency: 24 });
    const sec = ((Date.now() - t0) / 1000).toFixed(1);
    $('kHint').textContent =
      `测得 ${fmtInt(r.probed || 0)} 家，真实可用 ${fmtInt(r.available || 0)} 家，` +
      `${sec}s，快照 ${r.path ? '已更新' : '未落盘'}。`;
    toast(r.available > 0 ? `${model}：${r.available} 家可用` : `${model}：全池不可用`, r.available > 0 ? '' : 'bad');
    loadCaps();
  } catch (e) {
    $('kHint').textContent = '探测失败：' + (e.message || e);
    toast('探测失败', 'bad');
  } finally {
    b.disabled = false;
    b.textContent = old;
  }
}

/* ---------- 检查器 ---------- */
async function openInspector(gid) {
  st.inspGid = gid;
  $('inspTitle').textContent = gid;
  $('inspSub').textContent = '读取中…';
  $('inspBody').innerHTML = `<div class="skel" style="width:60%"></div>`;
  showInspector(true);
  let d;
  try { d = await api('/api/groups/' + encodeURIComponent(gid)); } catch (e) {
    $('inspSub').textContent = '读取失败';
    $('inspBody').innerHTML = `<div class="empty"><b>无法读取该站点</b><span>${esc(e.message)}</span></div>`;
    return;
  }
  $('inspTitle').textContent = d.name || d.id;
  $('inspSub').textContent = d.path || '';

  const models = d.models || [];
  const rewrite = d.rewrite || {};
  const rw = Object.keys(rewrite);

  $('inspBody').innerHTML = `
    <div class="insp-sec">
      <h4>基础</h4>
      <div class="kvlist">
        ${kv('状态', d.enabled ? '<span class="pill ok">启用</span>' : '<span class="pill">已停用</span>')}
        ${kv('层级', `<span>${esc(d.tier || '未分级')}</span>`)}
        ${kv('出口', d.use_proxy ? '<span class="pill info">走代理</span>' : '<span class="pill">直连</span>')}
        ${kv('权重 / 速度', `<span class="mono">${d.weight ?? 1} / ${d.speed ?? 1}</span>`)}
        ${kv('默认模型', `<span class="mono">${esc(d.default || '—')}</span>`)}
        ${kv('对话端点', `<span class="mono trunc" title="${esc(d.chat_url || '')}">${esc(d.chat_url || '—')}</span>`)}
      </div>
      <div class="btnrow mt8">
        <button class="btn btn-sm" data-toggle="site-enabled">${d.enabled ? '停用站点' : '启用站点'}</button>
        <button class="btn btn-sm" data-toggle="site-proxy">${d.use_proxy ? '改为直连' : '改为代理'}</button>
      </div>
    </div>

    <div class="insp-sec">
      <h4>可用模型 · ${models.length}</h4>
      <div class="chipline">${models.length ? models.slice(0, 60).map((m) => `<span class="chip mono">${esc(m)}</span>`).join('') : '<span class="dim small">该站点未声明模型清单</span>'}</div>
    </div>

    ${rw.length ? `<div class="insp-sec">
      <h4>模型改写 · ${rw.length}</h4>
      <div class="chipline">${rw.slice(0, 40).map((k) => `<span class="chip mono">${esc(k)} → ${esc(rewrite[k])}</span>`).join('')}</div>
    </div>` : ''}

    <div class="insp-sec">
      <h4>账号 · ${(d.accounts || []).length}</h4>
      <div class="btnrow mb8">
        <button class="btn btn-sm" data-addacct="1">添加账号</button>
      </div>
      <div id="inspAccts"></div>
    </div>`;

  const accts = d.accounts || [];
  const box = $('inspAccts');
  if (!accts.length) {
    box.innerHTML = `<div class="empty"><b>没有账号</b><span>这个站点只有占位配置</span></div>`;
  } else {
    box.innerHTML = accts.map((a) => {
      const h = Math.max(0, Math.min(100, (a.health || 0) * 100));
      const tone = h > 80 ? 'var(--green)' : h > 45 ? 'var(--orange)' : 'var(--red)';
      const cool = a.cool_left_s > 0 ? `<span class="pill warn">冷却 ${a.cool_left_s}s</span>` : '';
      const models = (a.models || []).length;
      return `<div class="acct ${a.enabled ? '' : 'is-off'}" data-acct="${esc(a.name)}">
        <span class="dot ${a.enabled ? (a.cool_left_s > 0 ? 'warn' : 'ok') : ''}"></span>
        <span class="an">
          <b>${esc(a.name)}</b>
          <span>${esc(a.key_tail || '')}${models ? ' · ' + models + ' 模型' : ''}${a.direct ? ' · 直连' : ''}</span>
        </span>
        <span class="av">
          ${cool}
          <span class="chip" title="健康度 ${h.toFixed(0)}%"><i style="width:${Math.max(3, h / 3).toFixed(0)}px;background:${tone}"></i></span>
          <span class="dim small mono">${fmtInt(a.ok)}/${fmtInt(a.fail)}</span>
          <button class="btn btn-sm" data-rekey="${esc(a.name)}" title="换这个账号的密钥">换 key</button>
          <button class="switch ${a.enabled ? 'is-on' : ''}" data-toggle="acct"></button>
        </span>
      </div>`;
    }).join('');
  }

  const addBtn = $('inspBody').querySelector('[data-addacct]');
  if (addBtn) {
    addBtn.addEventListener('click', async () => {
      const name = prompt('新账号名（如 acct-02）：', '');
      if (!name || !name.trim()) return;
      const key = prompt(`账号 ${name.trim()} 的密钥：`, '');
      if (!key || !key.trim()) return;
      try {
        await post('/api/groups/' + encodeURIComponent(gid) + '/new-account', {
          name: name.trim(), key: key.trim(),
        });
        toast('账号已添加');
        openInspector(gid);
      } catch (e) { toast(e.message || '添加失败', 'bad'); }
    });
  }

  $('inspBody').querySelectorAll('[data-rekey]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const name = btn.dataset.rekey;
      const k = prompt(`账号 ${name} 的新密钥（留空取消）：`, '');
      if (k == null || !k.trim()) return;
      try {
        await post('/api/groups/' + encodeURIComponent(gid) + '/account', {
          name, key: k.trim(),
        });
        toast(`账号 ${name} 的密钥已更新`);
        openInspector(gid);
      } catch (e) { toast(e.message || '换 key 失败', 'bad'); }
    });
  });

  $('inspBody').querySelectorAll('[data-toggle]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const kind = btn.dataset.toggle;
      try {
        if (kind === 'site-enabled') {
          await post('/api/groups/' + encodeURIComponent(gid), { enabled: !d.enabled });
          toast(d.enabled ? '站点已停用' : '站点已启用');
        } else if (kind === 'site-proxy') {
          await post('/api/groups/' + encodeURIComponent(gid), { use_proxy: !d.use_proxy });
          toast(d.use_proxy ? '已改为直连' : '已改为走代理');
        } else if (kind === 'acct') {
          const name = btn.closest('.acct').dataset.acct;
          const cur = (d.accounts.find((x) => x.name === name) || {}).enabled;
          await post('/api/groups/' + encodeURIComponent(gid) + '/account', { name, enabled: !cur });
          toast(`账号 ${name} ${cur ? '已停用' : '已启用'}`);
        }
        openInspector(gid);
        refresh();
      } catch (e) { toast(e.message, 'bad'); }
    });
  });
}

function showInspector(on) {
  $('scrim').classList.toggle('is-on', on);
  $('inspector').classList.toggle('is-on', on);
}

/* ---------- 命令面板 ---------- */
const PAL = [
  { t: '概览', k: 'Go', a: () => setView('overview') },
  { t: '接入站点', k: 'Go', a: () => setView('groups') },
  { t: '可用模型', k: 'Go', a: () => setView('models') },
  { t: '调用记录', k: 'Go', a: () => setView('logs') },
  { t: '代理池', k: 'Go', a: () => setView('pool') },
  { t: '签到', k: 'Go', a: () => setView('checkin') },
  { t: '设置与自检', k: 'Go', a: () => setView('settings') },
  { t: '重新加载配置', k: 'Run', a: () => doReload() },
  { t: '拉取新出口', k: 'Run', a: () => doFetch(false) },
  { t: '测速 300 个出口', k: 'Run', a: () => doFetch(true) },
  { t: '立即签到', k: 'Run', a: () => doCheckin(false) },
  { t: '连通性自检', k: 'Run', a: () => { setView('settings'); setTimeout(doTest, 400); } },
  { t: '设置入口密钥', k: 'Set', a: () => askKey() },
];
let palSel = 0;

function openPalette() {
  $('palette').classList.add('is-on');
  $('palInput').value = '';
  palSel = 0;
  paintPalette('');
  setTimeout(() => $('palInput').focus(), 20);
}
function closePalette() {
  $('palette').classList.remove('is-on');
  $('palInput').blur();
}
function paintPalette(q) {
  q = q.trim().toLowerCase();
  let items = PAL.filter((p) => !q || p.t.toLowerCase().includes(q));
  if (q) items.push({ t: `搜索站点「${q}」`, k: 'Search', a: () => { st.groups.q = q; st.groups.offset = 0; setView('groups'); } });
  if (!items.length) { $('palList').innerHTML = `<div class="pal-empty">没有匹配的命令</div>`; return; }
  palSel = Math.min(palSel, items.length - 1);
  $('palList').innerHTML = items.map((p, i) =>
    `<div class="pal-item ${i === palSel ? 'is-sel' : ''}" data-i="${i}"><span>${esc(p.t)}</span><em>${p.k}</em></div>`).join('');
  $('palList').querySelectorAll('.pal-item').forEach((n) => {
    n.addEventListener('mousedown', (e) => { e.preventDefault(); items[+n.dataset.i].a(); closePalette(); });
  });
  $('palList')._items = items;
}

/* ---------- 动作 ---------- */
async function doReload() {
  const btn = $('btnReload');
  btn.classList.add('is-busy');
  try { await post('/api/reload'); toast('配置已重新加载'); refresh(); }
  catch (e) { toast(e.message, 'bad'); }
  finally { setTimeout(() => btn.classList.remove('is-busy'), 600); }
}

async function doFetch(verify) {
  const btn = verify ? $('pVerify') : $('pRefresh');
  const label = btn.textContent;
  btn.disabled = true;
  btn.textContent = verify ? '测速中…' : '拉取中…';
  try {
    const r = await post('/api/proxy/refresh', { verify: !!verify, limit: verify ? 300 : 600 });
    const got = r.fetched || 0, good = r.verified || 0;
    toast(verify ? `测速完成，可用 ${good} 个` : `已入池 ${fmtInt(r.total || got)} 个出口`);
    refresh();
  } catch (e) { toast(e.message, 'bad'); }
  finally { btn.disabled = false; btn.textContent = label; }
}

async function doCheckin(dry) {
  const btn = $('cRun');
  btn.disabled = true;
  try {
    const r = await post('/api/checkin/run', { dry: !!dry, force: false, only_names: [], concurrency: 16 });
    toast(`签到完成：成功 ${r.ok || 0} · 失败 ${r.fail || 0} · 跳过 ${r.skipped || 0}`);
    loadCheckin();
  } catch (e) { toast(e.message, 'bad'); }
  finally { btn.disabled = false; }
}

async function doRebind() {
  if (!st.key) { askKey(); if (!st.key) return; }
  try {
    const r = await post('/api/proxy/rebind', {});
    toast(r.cleared > 0 ? `已解绑 ${r.cleared} 个账号的出口` : '当前没有被绑定的出口');
    if (st.view === 'pool') loadPool();
    else loadOverview();
  } catch (e) { toast(e.message || '换出口失败', 'bad'); }
}

async function doRecheck() {
  if (!st.key) { askKey(); if (!st.key) return; }
  try {
    const r = await post('/api/recheck', {});
    toast(`已重置 ${r.accounts_cleared} 个账号的冷却，解绑 ${r.bindings_cleared} 个出口`);
    refresh();
  } catch (e) { toast(e.message || '重置失败', 'bad'); }
}

async function doTest() {
  const model = ($('tModel').value || '').trim();
  if (!model) return;
  $('tRun').disabled = true;
  $('tMeta').textContent = '请求中…';
  $('tOut').textContent = '';
  try {
    const r = await post('/api/test', { model, prompt: 'ping' });
    $('tMeta').innerHTML = r.ok
      ? `<span class="pill ok">${r.status}</span> ${fmtMs(r.ms)} · ${esc(r.gid || '')} / ${esc(r.account || '')}`
      : `<span class="pill bad">${r.status || '失败'}</span>`;
    $('tOut').textContent = r.reply || JSON.stringify(r, null, 2);
  } catch (e) {
    $('tMeta').innerHTML = `<span class="pill bad">失败</span>`;
    $('tOut').textContent = e.message;
  } finally { $('tRun').disabled = false; }
}

function askKey() {
  const v = prompt('入口密钥（留空表示不带鉴权）：', st.key || '');
  if (v == null) return;
  st.key = v.trim();
  localStorage.setItem('rg.key', st.key);
  // 用户明确清空过，就别在启动时又悄悄从本机把密钥填回来。
  if (st.key) localStorage.removeItem('rg.nokey');
  else localStorage.setItem('rg.nokey', '1');
  const f = $('sKey');
  if (f) f.value = st.key;
  toast(st.key ? '密钥已保存' : '已清除密钥');
  refresh();
}

/* ---------- 事件 ---------- */
function bind() {
  document.querySelectorAll('.rg-nav-item').forEach((b) => {
    b.addEventListener('click', () => setView(b.dataset.view));
  });

  $('q').addEventListener('input', debounce((e) => {
    const v = e.target.value.trim();
    if (!v) return;
    st.groups.q = v;
    st.groups.offset = 0;
    if (st.view !== 'groups') setView('groups');
    else loadGroups();
  }, 320));

  $('btnPalette').addEventListener('click', openPalette);
  $('btnReload').addEventListener('click', doReload);
  $('btnTheme').addEventListener('click', toggleTheme);
  $('btnKey').addEventListener('click', askKey);

  $('ovSeriesSeg').querySelectorAll('button').forEach((b) => {
    b.addEventListener('click', () => {
      st.seriesWin = +b.dataset.min;
      $('ovSeriesSeg').querySelectorAll('button').forEach((x) => x.classList.toggle('is-on', x === b));
      loadSeries();
    });
  });
  $('ovOnlyFail').addEventListener('change', () => paintCalls(st.calls));
  $('ovActions').addEventListener('click', (e) => {
    const b = e.target.closest('[data-act]');
    if (!b) return;
    const a = b.dataset.act;
    if (a === 'act-reload') doReload();
    else if (a === 'act-fetch') doFetch(false);
    else if (a === 'act-verify') doFetch(true);
    else if (a === 'act-checkin') setView('checkin');
    else if (a === 'act-test') { setView('settings'); setTimeout(doTest, 300); }
  });

  $('gTier').querySelectorAll('button').forEach((b) => {
    b.addEventListener('click', () => {
      st.groups.tier = b.dataset.tier;
      st.groups.offset = 0;
      $('gTier').querySelectorAll('button').forEach((x) => x.classList.toggle('is-on', x === b));
      loadGroups();
    });
  });
  $('gAlive').addEventListener('change', (e) => { st.groups.alive = e.target.checked; st.groups.offset = 0; loadGroups(); });
  $('gEnabled').addEventListener('change', (e) => { st.groups.enabled = e.target.checked; st.groups.offset = 0; loadGroups(); });
  $('gPrev').addEventListener('click', () => { st.groups.offset = Math.max(0, st.groups.offset - st.groups.limit); loadGroups(); });
  $('gNext').addEventListener('click', () => { st.groups.offset += st.groups.limit; loadGroups(); });

  $('mQ').addEventListener('input', debounce((e) => { st.models.q = e.target.value; paintModels(); }, 200));
  $('mOnlyLive').addEventListener('change', (e) => { st.models.onlyLive = e.target.checked; paintModels(); });

  $('pScope').querySelectorAll('button').forEach((b) => {
    b.addEventListener('click', async () => {
      try {
        await post('/api/proxy/scope', { scope: b.dataset.scope });
        toast('出口范围已切换');
        loadPool();
      } catch (e) { toast(e.message, 'bad'); }
    });
  });
  $('pRefresh').addEventListener('click', () => doFetch(false));
  $('pVerify').addEventListener('click', () => doFetch(true));

  $('cOnlyFail').addEventListener('change', loadCheckin);
  $('csFilter').querySelectorAll('button').forEach((b) => {
    b.addEventListener('click', () => {
      st.csFilter = b.dataset.f;
      st.csOffset = 0;
      $('csFilter').querySelectorAll('button').forEach((x) => x.classList.toggle('is-on', x === b));
      loadCheckinSites();
    });
  $('pUnblockAll').addEventListener('click', async () => {
    if (!st.key) { askKey(); if (!st.key) return; }
    const urls = ((st.pool && st.pool.blocked) || []).map((r) => r.url);
    if (!urls.length) { toast('没有要解除的出口', 'warn'); return; }
    let n = 0;
    for (const url of urls) {
      try {
        await api('/api/proxy/blacklist', {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ url, hours: 0 }),
        });
        n += 1;
      } catch (e) { /* 单个失败不影响其余 */ }
    }
    toast(`已解除 ${n} 个出口`);
    loadPool();
  });
  });
  $('csQ').addEventListener('input', debounce(() => { st.csOffset = 0; loadCheckinSites(); }, 260));
  $('csPrev').addEventListener('click', () => {
    st.csOffset = Math.max(0, (st.csOffset || 0) - 120);
    loadCheckinSites();
  });
  $('csNext').addEventListener('click', () => {
    st.csOffset = (st.csOffset || 0) + 120;
    loadCheckinSites();
  });
  $('cRun').addEventListener('click', () => doCheckin($('cDry').checked));
  $('ckSave').addEventListener('click', async () => {
    const cookie = $('ckCookie').value.trim();
    if (!cookie) { toast('先粘贴 cookie', 'warn'); return; }
    if (!st.key) { askKey(); if (!st.key) return; }
    try {
      const r = await post('/api/checkin/cookie', { cookie });
      toast(r.msg || 'cookie 已更新');
      $('ckCookie').value = '';
    } catch (e) { toast(e.message || '保存失败', 'bad'); }
  });
  $('cManual').addEventListener('click', loadManual);
  $('cmClose').addEventListener('click', () => { $('cManualCard').hidden = true; });
  $('cmQ').addEventListener('input', debounce(loadManual, 240));

  $('lFilter').querySelectorAll('button').forEach((b) => {
    b.addEventListener('click', () => {
      st.callsFilter = b.dataset.f;
      $('lFilter').querySelectorAll('button').forEach((x) => x.classList.toggle('is-on', x === b));
      loadLogs();
    });
  });

  $('sPool').querySelectorAll('button').forEach((b) => {
    b.addEventListener('click', async () => {
      try { await post('/api/settings/pool', { pool: b.dataset.pool }); toast('账号池已切换'); loadSettings(); }
      catch (e) { toast(e.message, 'bad'); }
    });
  });
  let nTierPick = 'normal';
  document.querySelectorAll('#nTier button').forEach((b) => {
    b.classList.toggle('is-on', b.dataset.tier === nTierPick);
    b.addEventListener('click', () => {
      nTierPick = b.dataset.tier;
      document.querySelectorAll('#nTier button').forEach((x) => x.classList.toggle('is-on', x === b));
    });
  });
  $('nAdd').addEventListener('click', async () => {
    const id = $('nId').value.trim();
    const base = $('nBase').value.trim();
    if (!id) { toast('先填组 id', 'warn'); return; }
    if (!base) { toast('先填 Base URL', 'warn'); return; }
    if (!st.key) { askKey(); if (!st.key) return; }
    $('nHint').textContent = '正在写入…';
    try {
      await post('/api/groups/new', {
        id, base_url: base, tier: nTierPick,
        path: $('nPath').value.trim() || undefined,
        account: $('nAcct').value.trim() || undefined,
        key: $('nKey').value.trim() || undefined,
      });
      $('nHint').textContent = '已添加 ' + id;
      toast('站点已添加');
      ['nId', 'nPath', 'nBase', 'nAcct', 'nKey'].forEach((k) => { $(k).value = ''; });
      loadSettings();
    } catch (e) { $('nHint').textContent = e.message || '写入失败'; toast(e.message || '写入失败', 'bad'); }
  });

  $('sWildcard').addEventListener('click', async () => {
    const on = !$('sWildcard').classList.contains('is-on');
    try { await post('/api/settings/wildcard', { on }); toast(on ? '已开启通配兜底' : '已关闭通配兜底'); loadSettings(); }
    catch (e) { toast(e.message, 'bad'); }
  });
  $('sKey').addEventListener('change', (e) => {
    st.key = e.target.value.trim();
    localStorage.setItem('rg.key', st.key);
    if (st.key) localStorage.removeItem('rg.nokey');
    else localStorage.setItem('rg.nokey', '1');
    toast('密钥已保存');
  });
  $('sKeyShow').addEventListener('click', () => {
    const i = $('sKey');
    if (!i.value && st.key) i.value = st.key;
    i.type = i.type === 'password' ? 'text' : 'password';
    $('sKeyShow').textContent = i.type === 'password' ? '显示' : '隐藏';
  });
  $('tRun').addEventListener('click', doTest);
  document.querySelectorAll('[data-act]').forEach((b) => {
    b.addEventListener('click', () => {
      const a = b.dataset.act;
      if (a === 'act-reload') doReload();
      else if (a === 'act-fetch') doFetch(false);
      else if (a === 'act-verify') doFetch(true);
      else if (a === 'act-checkin') setView('checkin');
      else if (a === 'act-test') setView('settings');
      else if (a === 'act-rebind') doRebind();
      else if (a === 'act-recheck') doRecheck();
    });
  });

  $('kRun').addEventListener('click', doCaps);
  $('mRebind').addEventListener('click', doRebind);
  $('mRecheck').addEventListener('click', doRecheck);
  $('mReload').addEventListener('click', doReload);
  $('tModel').addEventListener('keydown', (e) => { if (e.key === 'Enter') doTest(); });

  $('inspClose').addEventListener('click', () => showInspector(false));
  $('scrim').addEventListener('click', () => showInspector(false));

  $('palInput').addEventListener('input', (e) => { palSel = 0; paintPalette(e.target.value); });
  $('palInput').addEventListener('keydown', (e) => {
    const items = $('palList')._items || [];
    if (e.key === 'ArrowDown') { e.preventDefault(); palSel = Math.min(items.length - 1, palSel + 1); paintPalette($('palInput').value); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); palSel = Math.max(0, palSel - 1); paintPalette($('palInput').value); }
    else if (e.key === 'Enter') { e.preventDefault(); if (items[palSel]) { items[palSel].a(); closePalette(); } }
    else if (e.key === 'Escape') { closePalette(); }
  });

  document.addEventListener('keydown', (e) => {
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === 'k') { e.preventDefault(); $('palette').classList.contains('is-on') ? closePalette() : openPalette(); }
    else if (e.key === 'Escape') {
      if ($('palette').classList.contains('is-on')) closePalette();
      else if ($('inspector').classList.contains('is-on')) showInspector(false);
    } else if (mod && e.key.toLowerCase() === 'r' && e.shiftKey) { e.preventDefault(); doReload(); }
    else if (e.altKey && e.key.toLowerCase() === 't') { e.preventDefault(); toggleTheme(); }
  });

  window.addEventListener('hashchange', () => {
    const v = location.hash.replace('#', '');
    if (v && v !== st.view) setView(v, false);
  });
}

/* ---------------- 明暗主题 ---------------- */
function applyTheme(mode) {
  const dark = mode === 'dark';
  document.documentElement.dataset.bsTheme = dark ? 'dark' : 'light';
  const btn = $('btnTheme');
  if (btn) {
    const use = btn.querySelector('use');
    if (use) use.setAttribute('href', dark ? '#i-sun' : '#i-moon');
    btn.setAttribute('aria-label', dark ? '切换到浅色' : '切换到深色');
  }
  const m = document.querySelector('meta[name="theme-color"]');
  if (m) m.setAttribute('content', dark ? '#141719' : '#f6f7f9');
}

function initTheme() {
  const saved = localStorage.getItem('rg.theme');
  const mode = saved || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
  applyTheme(mode);
}

function toggleTheme() {
  const now = document.documentElement.dataset.bsTheme === 'dark' ? 'dark' : 'light';
  const next = now === 'dark' ? 'light' : 'dark';
  localStorage.setItem('rg.theme', next);
  applyTheme(next);
}

function debounce(fn, ms) {
  let t = 0;
  return function () {
    clearTimeout(t);
    const a = arguments, s = this;
    t = setTimeout(() => fn.apply(s, a), ms);
  };
}

/* ---------- 轮询 ---------- */
function tick() {
  if (document.hidden) return;
  if (st.view === 'overview') { loadOverview(); }
  else {
    api('/api/stats?lite=1').then((s) => { paintRail(s); }).catch(() => {});
    if (st.view === 'groups') loadGroups();
    else if (st.view === 'pool') loadPool();
    else if (st.view === 'checkin') loadCheckin();
    else if (st.view === 'logs') loadLogs();
  }
}

/* ---------- 启动 ---------- */
/**
 * 本机控制台免手填密钥。
 *
 * 双击 exe 打开时 localStorage 是空的，如果不去取一次入口密钥，
 * 界面上所有写操作都会 401，用户得先去配置文件里翻 key 才能点按钮。
 * `/api/session` 只对回环地址 + 同源请求发放，所以这里拿到的是"本机自带权限"，
 * 与直接读配置文件等价。用户手动点「清除密钥」后写 rg.nokey=1，不再自动取。
 */
async function bootstrapKey() {
  if (st.key) return;
  if (localStorage.getItem('rg.nokey') === '1') return;
  try {
    const r = await fetch('/api/session', { headers: { accept: 'application/json' } });
    if (!r.ok) return;
    const d = await r.json();
    if (d && d.key) {
      st.key = d.key;
      localStorage.setItem('rg.key', d.key);
      const f = $('sKey');
      if (f) f.value = d.key;
    }
  } catch (e) { /* 非本机访问时拿不到，正常 */ }
}

function boot() {
  const v = (location.hash || '').replace('#', '') || localStorage.getItem('rg.view') || 'overview';
  initTheme();
  bind();
  setView(v, false);
  bootstrapKey();
  st.timer = setInterval(tick, 5000);
}

if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
else boot();
