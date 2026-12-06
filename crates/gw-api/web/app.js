/* ============================================================
   Relay Gateway 控制台 · Apple HIG Interaction Layer
   ------------------------------------------------------------
   原则：按下即反馈、零阻塞（Apple Sheet 替代原生 prompt）、
   保持与既有 /api/* 与 /v1/chat/completions 测试接口完全一致。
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
  callsFilter: '',
  groups: { offset: 0, limit: 50, total: 0, rows: [], q: '', alive: true, enabled: false, tier: '' },
  models: { rows: [], q: '', onlyLive: false },
  pool: null,
  checkin: null,
  csFilter: 'all',
  csOffset: 0,
  csReturned: 0,
  calls: [],
  inspGid: null,
};

const VIEW_META = {
  overview: ['概览', '实时吞吐、健康度与调度摘要'],
  groups: ['接入站点', '按层级浏览、检查详情与逐账号开关'],
  models: ['可用模型', '全池去重模型清单与活号容量'],
  logs: ['调用记录', '最近两百次转发请求的落点与耗时'],
  pool: ['代理池', '出口库存、地区分布与节点测速'],
  checkin: ['自动签到', '站点每日签到进度与今日入账'],
  settings: ['设置与自检', '路由策略、接口清单与真实连通性测试'],
};

/* ---------- 格式化工具 ---------- */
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
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = s % 60;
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

function fmtHm(ts) {
  const d = new Date(ts < 1e12 ? ts * 1000 : ts);
  if (isNaN(d)) return '—';
  const p = (x) => String(x).padStart(2, '0');
  return `${p(d.getHours())}:${p(d.getMinutes())}`;
}

const esc = (s) =>
  String(s == null ? '' : s).replace(/[&<>"']/g, (c) =>
    ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c])
  );

const pct = (a, b) => (b > 0 ? (a / b) * 100 : 0);

function svgIcon(id) {
  return `<svg class="icon"><use href="#${id}"/></svg>`;
}

function copyText(txt, label) {
  if (!txt) return;
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(txt).then(
      () => toast((label || '内容') + '已复制'),
      () => toast('复制失败', 'bad')
    );
  }
}

/* ---------- 网络请求 ---------- */
async function api(path, opts) {
  opts = opts || {};
  const h = Object.assign({ accept: 'application/json' }, opts.headers || {});
  if (st.key) h['authorization'] = 'Bearer ' + st.key;
  const r = await fetch(path, Object.assign({}, opts, { headers: h }));
  const txt = await r.text();
  let body = null;
  try {
    body = txt ? JSON.parse(txt) : null;
  } catch (e) {
    body = { raw: txt };
  }
  if (!r.ok) {
    const msg = (body && (body.error?.message || body.message)) || `HTTP ${r.status}`;
    if (r.status === 401) toast('入口密钥无效，点击右上角钥匙图标设置', 'bad');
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

/* ---------- Apple Sheet Modal（替代原生 prompt / confirm） ---------- */
let sheetResolve = null;

function closeSheet(result) {
  const bd = $('sheetBackdrop');
  bd.classList.remove('is-on');
  if (sheetResolve) {
    const res = sheetResolve;
    sheetResolve = null;
    res(result);
  }
}

function openSheet(opts) {
  // opts: { title, desc, fields: [{ id, label, value, placeholder, type }], okText, danger }
  return new Promise((resolve) => {
    if (sheetResolve) sheetResolve(null);
    sheetResolve = resolve;
    $('sheetTitle').textContent = opts.title || '确认操作';
    $('sheetDesc').textContent = opts.desc || '';
    $('sheetDesc').style.display = opts.desc ? '' : 'none';
    const fields = opts.fields || [];
    $('sheetFields').innerHTML = fields
      .map(
        (f) => `<div class="sheet-field">
          <label for="sf_${esc(f.id)}">${esc(f.label)}</label>
          <input class="input ${f.mono === false ? '' : 'mono'}" id="sf_${esc(f.id)}"
            type="${esc(f.type || 'text')}" value="${esc(f.value || '')}"
            placeholder="${esc(f.placeholder || '')}" autocomplete="off" />
        </div>`
      )
      .join('');

    const okBtn = $('sheetOk');
    okBtn.textContent = opts.okText || '确定';
    okBtn.className = opts.danger ? 'btn btn-danger-soft' : 'btn btn-primary';
    $('sheetBackdrop').classList.add('is-on');

    const firstInput = $('sheetFields').querySelector('input');
    if (firstInput) {
      setTimeout(() => {
        firstInput.focus();
        firstInput.select();
      }, 30);
    } else {
      setTimeout(() => okBtn.focus(), 30);
    }

    const submit = () => {
      if (!fields.length) {
        closeSheet(true);
        return;
      }
      const out = {};
      for (const f of fields) {
        out[f.id] = ($('sf_' + f.id).value || '').trim();
      }
      closeSheet(out);
    };

    okBtn.onclick = submit;
    $('sheetCancel').onclick = () => closeSheet(null);
    $('sheetFields').querySelectorAll('input').forEach((inp) => {
      inp.addEventListener('keydown', (ev) => {
        if (ev.key === 'Enter') {
          ev.preventDefault();
          submit();
        }
      });
    });
  });
}

/* ---------- 表格排序 ---------- */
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

new MutationObserver((list) => {
  for (const m of list) {
    for (const n of m.addedNodes) {
      if (n.nodeType !== 1) continue;
      const ths = n.matches && n.matches('.tbl thead th') ? [n] : n.querySelectorAll ? n.querySelectorAll('.tbl thead th') : [];
      ths.forEach((th) => {
        if (!th.hasAttribute('tabindex')) th.setAttribute('tabindex', '0');
      });
    }
  }
}).observe(document.body, { childList: true, subtree: true });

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

/* ---------- Toast ---------- */
function toast(msg, kind) {
  const n = el('div', 'toast' + (kind ? ' is-' + kind : ''));
  const dotCls = kind === 'bad' ? 'bad' : kind === 'warn' ? 'warn' : 'ok';
  n.innerHTML = `<i class="dot ${dotCls}"></i><span>${esc(msg)}</span>`;
  $('toasts').appendChild(n);
  setTimeout(() => {
    n.classList.add('is-gone');
    setTimeout(() => n.remove(), 240);
  }, kind === 'bad' ? 4200 : 2500);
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

/* ---------- 侧栏与底部状态栏 ---------- */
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
  $('sbSync').textContent = '同步于 ' + fmtClock(Date.now());
}

function renderMetrics(targetId, items) {
  // items: [label, val, sub, tone, iconId]
  $(targetId).innerHTML = items
    .map(
      ([k, v, sub, tone, iconId]) => `<div class="metric">
        <div class="metric-top">
          <span class="metric-label">${esc(k)}</span>
          <span class="metric-ico ${tone || ''}">${svgIcon(iconId || 'i-activity')}</span>
        </div>
        <div class="metric-val ${tone || ''}">${v}</div>
        <div class="metric-sub">${esc(sub)}</div>
      </div>`
    )
    .join('');
}

/* ---------- 概览 ---------- */
async function loadOverview() {
  let s;
  try {
    s = await api('/api/stats?lite=1');
  } catch (e) {
    return;
  }
  st.stats = s;
  paintRail(s);

  const t = s.totals || {};
  const p = s.pool || {};
  const ck = s.checkin || {};
  const req = s.req || {};
  const okN = req.ok || 0;
  const failN = req.fail || 0;

  renderMetrics('ovMetrics', [
    ['活跃站点', fmtCompact(t.groups_alive), `共 ${fmtCompact(t.groups)} 站 · 已启用 ${fmtCompact(t.groups_enabled)}`, 'ok', 'i-server'],
    ['托管账号', fmtCompact(t.accounts), '跨全部上游站点', 'info', 'i-users'],
    ['可用模型', fmtCompact(t.models), '全池自动去重', 'info', 'i-cpu'],
    ['可用出口 IP', fmtCompact(p.alive), `库存 ${fmtCompact(p.total)} · 国内 ${fmtCompact(p.cn)}`, p.alive > 0 ? 'ok' : 'warn', 'i-globe'],
    ['今日签到', fmtCompact(ck.ok_today), ck.running ? '正在分批执行…' : `覆盖 ${fmtCompact(ck.sites)} 站`, 'purple', 'i-calendar-check'],
    ['今日入账', fmtCompact(ck.today_in), '按各站倍率折算', 'purple', 'i-coin'],
    ['请求成功', fmtCompact(okN), okN + failN > 0 ? `成功率 ${pct(okN, okN + failN).toFixed(1)}%` : '尚无调用', okN > 0 ? 'ok' : '', 'i-circle-check'],
    ['请求失败', fmtCompact(failN), '含上游错误与超时', failN > 0 ? 'bad' : '', 'i-alert-triangle'],
  ]);

  paintCalls(s.calls || []);
  paintHot(s.routes || []);
  paintSys(s);
  paintActions();
  paintRing();
  if (!st.series.length) {
    $('ovChart').innerHTML = `<div class="skel" style="width:100%;height:140px;border-radius:12px"></div>`;
  }
  loadSeries();
}

async function loadSeries() {
  let d;
  try {
    d = await api('/api/series?minutes=' + st.seriesWin);
  } catch (e) {
    return;
  }
  st.series = (d && d.series) || [];
  $('ovSeriesHint').textContent = `近 ${st.seriesWin} 分钟`;
  paintChart();
  paintRing();
}

function smoothPath(pts) {
  if (!pts.length) return '';
  if (pts.length === 1) return `M${pts[0][0].toFixed(1)},${pts[0][1].toFixed(1)}`;
  let d = `M${pts[0][0].toFixed(1)},${pts[0][1].toFixed(1)}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const [x0, y0] = pts[i];
    const [x1, y1] = pts[i + 1];
    const cx = ((x0 + x1) / 2).toFixed(1);
    d += ` C${cx},${y0.toFixed(1)} ${cx},${y1.toFixed(1)} ${x1.toFixed(1)},${y1.toFixed(1)}`;
  }
  return d;
}

function paintChart() {
  const box = $('ovChart');
  const data = st.series || [];
  if (!data.length) {
    box.innerHTML = `<div class="empty"><b>暂无流量采样</b><span>收到客户端请求后每分钟记录一个时间桶</span></div>`;
    return;
  }
  const W = 620, H = 152, P = { l: 32, r: 12, t: 12, b: 22 };
  const iw = W - P.l - P.r;
  const ih = H - P.t - P.b;
  const vals = data.map((x) => (x.ok || 0) + (x.fail || 0));
  const fails = data.map((x) => x.fail || 0);
  const max = Math.max(1, ...vals);
  const n = data.length;
  const X = (i) => P.l + (n === 1 ? iw / 2 : (i / (n - 1)) * iw);
  const Y = (v) => P.t + ih - (v / max) * ih;

  const pts = vals.map((v, i) => [X(i), Y(v)]);
  const fpts = fails.map((v, i) => [X(i), Y(v)]);
  const line = smoothPath(pts);
  const fline = smoothPath(fpts);
  const area = n === 1
    ? ''
    : `${line} L${X(n - 1).toFixed(1)},${P.t + ih} L${X(0).toFixed(1)},${P.t + ih} Z`;

  const ticks = [0, 0.5, 1]
    .map((f) => {
      const y = P.t + ih - f * ih;
      return `<line class="grid-l" x1="${P.l}" x2="${W - P.r}" y1="${y.toFixed(1)}" y2="${y.toFixed(1)}"/>
              <text class="axis" x="${P.l - 7}" y="${(y + 3).toFixed(1)}" text-anchor="end">${Math.round(max * f)}</text>`;
    })
    .join('');

  const step = Math.max(1, Math.floor(n / 6));
  const xlab = data
    .map((x, i) => {
      if (i % step && i !== n - 1) return '';
      return `<text class="axis" x="${X(i).toFixed(1)}" y="${H - 4}" text-anchor="middle">${fmtHm(x.ts)}</text>`;
    })
    .join('');

  const last = vals[n - 1] || 0;
  const lastX = X(n - 1);
  const lastY = Y(last);

  box.innerHTML = `<svg class="chart" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">
      <defs>
        <linearGradient id="rgAreaGrad" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="var(--rg-accent)" stop-opacity="0.24"/>
          <stop offset="100%" stop-color="var(--rg-accent)" stop-opacity="0.0"/>
        </linearGradient>
      </defs>
      ${ticks}
      ${area ? `<path fill="url(#rgAreaGrad)" d="${area}"/>` : ''}
      ${n > 1 ? `<path class="line" d="${line}"/>` : `<line class="line" x1="${P.l}" x2="${W - P.r}" y1="${lastY.toFixed(1)}" y2="${lastY.toFixed(1)}" stroke-opacity="0.22"/>`}
      ${n > 1 && fails.some((v) => v > 0) ? `<path class="line-fail" d="${fline}"/>` : ''}
      <line class="hover-line" id="chartHoverLine" x1="0" x2="0" y1="${P.t}" y2="${P.t + ih}"/>
      <circle class="pt-halo" cx="${lastX.toFixed(1)}" cy="${lastY.toFixed(1)}" r="7"/>
      <circle class="pt" id="chartDot" cx="${lastX.toFixed(1)}" cy="${lastY.toFixed(1)}" r="3.5"/>
      ${xlab}
    </svg>
    <div class="chart-tip" id="chartTip"></div>`;

  const svg = box.querySelector('svg');
  const tip = $('chartTip');
  const hLine = $('chartHoverLine');
  const dot = $('chartDot');

  svg.addEventListener('mousemove', (ev) => {
    const rect = svg.getBoundingClientRect();
    const rx = ((ev.clientX - rect.left) / rect.width) * W;
    let best = 0;
    let dist = Infinity;
    for (let i = 0; i < n; i++) {
      const d = Math.abs(X(i) - rx);
      if (d < dist) {
        dist = d;
        best = i;
      }
    }
    const item = data[best];
    const px = X(best);
    const py = Y(vals[best]);
    hLine.setAttribute('x1', px.toFixed(1));
    hLine.setAttribute('x2', px.toFixed(1));
    hLine.style.opacity = '1';
    dot.setAttribute('cx', px.toFixed(1));
    dot.setAttribute('cy', py.toFixed(1));
    tip.innerHTML = `<span class="mono">${fmtHm(item.ts)}</span> · 总 <b>${fmtInt(vals[best])}</b> (成 ${fmtInt(item.ok || 0)} / 败 ${fmtInt(item.fail || 0)})`;
    tip.classList.add('is-on');
  });

  svg.addEventListener('mouseleave', () => {
    hLine.style.opacity = '0';
    dot.setAttribute('cx', lastX.toFixed(1));
    dot.setAttribute('cy', lastY.toFixed(1));
    tip.classList.remove('is-on');
  });
}

function paintRing() {
  const s = st.stats || {};
  const req = s.req || {};
  const ok = req.ok || 0;
  const fail = req.fail || 0;
  const total = ok + fail;
  const rate = total > 0 ? pct(ok, total) : 0;
  const R = 42;
  const C = 2 * Math.PI * R;
  const off = total > 0 ? C * (1 - rate / 100) : C;
  const tone = total === 0 ? 'var(--rg-accent)' : rate >= 95 ? 'var(--rg-ok-ring)' : rate >= 70 ? 'var(--rg-warn-ring)' : 'var(--rg-bad-ring)';

  $('ovRing').innerHTML = `<div class="ringrow">
    <div class="ring-box">
      <svg class="ring" viewBox="0 0 104 104">
        <circle class="track" cx="52" cy="52" r="${R}"/>
        <circle class="val" cx="52" cy="52" r="${R}" stroke="${tone}"
          stroke-dasharray="${C.toFixed(1)}" stroke-dashoffset="${off.toFixed(1)}"
          transform="rotate(-90 52 52)"/>
      </svg>
      <div class="ring-center">${total > 0 ? rate.toFixed(1) + '%' : '—'}</div>
    </div>
    <div class="ringtxt">
      <div class="ring-stat"><span>成功响应</span><b style="color:var(--rg-ok)">${fmtCompact(ok)}</b></div>
      <div class="ring-stat"><span>上游失败</span><b style="color:${fail > 0 ? 'var(--rg-bad)' : 'var(--rg-text-2)'}">${fmtCompact(fail)}</b></div>
      <div class="ring-stat"><span>最近请求</span><b class="mono small">${req.last_client_ts ? fmtClock(req.last_client_ts) : '尚无'}</b></div>
    </div>
  </div>`;
}

function callsTable(rows) {
  if (!rows.length) {
    return `<div class="empty"><b>还没有调用记录</b><span>客户端首次请求后会实时显示在这里</span></div>`;
  }
  const body = rows
    .map((c) => {
      const okc = c.ok ? 'ok' : 'bad';
      return `<tr>
        <td class="nowrap dim mono">${fmtClock(c.ts)}</td>
        <td class="clip"><span class="mono strong">${esc(c.model || '—')}</span></td>
        <td class="clip dim">${esc(c.gid || '—')}</td>
        <td class="clip dim">${esc(c.account || '—')}</td>
        <td class="num nowrap mono">${fmtMs(c.ms)}</td>
        <td class="nowrap"><span class="pill ${okc}">${c.ok ? '成功' : '失败'}</span></td>
        <td class="clip dim">${esc(c.note || '')}</td>
      </tr>`;
    })
    .join('');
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
  const rows = (routes || [])
    .slice()
    .sort((a, b) => (b.attempts || 0) - (a.attempts || 0))
    .slice(0, 8);
  if (!rows.length) {
    $('ovHot').innerHTML = `<div class="empty"><b>还没有模型调用</b><span>发起对话请求后会统计热门模型分布</span></div>`;
    return;
  }
  const max = Math.max(1, ...rows.map((r) => r.attempts || 0));
  $('ovHot').innerHTML =
    `<div class="bars">` +
    rows
      .map((r) => {
        const okr = r.attempts > 0 ? pct(r.ok || 0, r.attempts) : 0;
        return `<div class="bar-row">
          <div class="bar-name mono">${esc(r.model || '—')}</div>
          <div class="bar-val">${fmtInt(r.attempts)} 次 · ${okr.toFixed(0)}%</div>
          <div class="bar-track"><i style="width:${(((r.attempts || 0) / max) * 100).toFixed(1)}%"></i></div>
        </div>`;
      })
      .join('') +
    `</div>`;
}

function kv(k, v) {
  return `<div class="kv"><k>${k}</k><v>${v}</v></div>`;
}

function paintSys(s) {
  const pool = s.pool || {};
  const ck = s.checkin || {};
  const set = s.settings || {};
  $('ovSys').innerHTML = `<div class="kvlist">
    ${kv('转发内核', '<span class="strong">Rust · axum + reqwest</span>')}
    ${kv('启动时间', `<span class="mono">${fmtClock(s.boot_ts)}</span>`)}
    ${kv('监听地址', `<span class="mono">${esc(set.listen || '—')}</span>`)}
    ${kv('账号池模式', `<span class="pill info">${esc(set.balance_pool || '—')}</span>`)}
    ${kv('通配兜底', set.wildcard_fallback ? '<span class="pill ok">已开启</span>' : '<span class="pill">已关闭</span>')}
    ${kv('代理范围', `<span>${esc(pool.scope || '—')}</span>`)}
    ${kv('签到覆盖', `<span>${fmtInt(ck.sites)} 站 · 状态 ${fmtInt(ck.state_sites)} 条</span>`)}
    ${kv('反复失败站', ck.failing > 0 ? `<span class="pill bad">${fmtInt(ck.failing)}</span>` : '<span class="pill ok">无异常</span>')}
  </div>`;
}

function paintActions() {
  const acts = [
    ['重新加载配置', '热重载 gateway_config.json', 'act-reload', 'i-refresh'],
    ['拉取新出口', '从公开源补充代理节点', 'act-fetch', 'i-globe'],
    ['测速 300 节点', '按延迟排序验证可用性', 'act-verify', 'i-bolt'],
    ['自动签到面板', '查看入账并触发本轮签到', 'act-checkin', 'i-calendar-check'],
    ['连通性自检', '真实打一发请求查落点', 'act-test', 'i-terminal'],
    ['全部换新出口', '解绑全部账号当前出口 IP', 'act-rebind', 'i-network'],
    ['重置冷却黑名单', '清理失效与限流冷却状态', 'act-recheck', 'i-shield'],
    ['浏览可用模型', '按活号数检索全池模型', 'act-models', 'i-cpu'],
  ];
  $('ovActions').innerHTML =
    `<div class="act-grid">` +
    acts
      .map(
        ([t, s, a, ico]) => `<button class="act-tile" data-act="${a}">
          <span class="act-ico">${svgIcon(ico)}</span>
          <span class="act-txt"><b>${t}</b><span>${s}</span></span>
          <span class="act-chev">${svgIcon('i-chevron-right')}</span>
        </button>`
      )
      .join('') +
    `</div>`;
}

/* ---------- 接入站点 ---------- */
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
  try {
    d = await api('/api/groups?' + qs.toString());
  } catch (e) {
    return;
  }
  g.total = d.total || 0;
  g.rows = d.data || [];
  $('gCount').textContent = `共 ${fmtInt(g.total)} 个匹配站点`;

  if (!g.rows.length) {
    $('gBody').innerHTML = `<div class="empty"><b>没有匹配的站点</b><span>尝试放宽层级或「仅可用」筛选条件</span></div>`;
  } else {
    const body = g.rows
      .map((r) => {
        const alive = r.alive || 0;
        const acc = r.accounts || 0;
        const tierName = { fast: '快速', normal: '普通', slow: '慢速' }[r.tier] || '未分级';
        const tierCls = r.tier === 'fast' ? 'ok' : r.tier === 'slow' ? 'warn' : '';
        const statePill = !r.enabled
          ? '<span class="pill">已停用</span>'
          : alive > 0
            ? `<span class="pill ok">${alive} 活</span>`
            : r.cooled > 0
              ? `<span class="pill warn">冷却 ${r.cooled}</span>`
              : '<span class="pill bad">无活号</span>';
        return `<tr class="is-click" data-gid="${esc(r.id)}">
          <td><div class="cell2"><b>${esc(r.name || r.id)}</b><span class="mono">${esc(r.path || '')}</span></div></td>
          <td><span class="pill ${tierCls}">${tierName}</span></td>
          <td class="num">${fmtInt(acc)}</td>
          <td class="num strong">${fmtInt(alive)}</td>
          <td class="num dim">${fmtInt(Math.max(0, acc - alive))}</td>
          <td class="num dim">${fmtInt(r.ok)}</td>
          <td class="num dim">${fmtInt(r.fail)}</td>
          <td>${r.use_proxy ? '<span class="pill info">代理</span>' : '<span class="pill">直连</span>'}</td>
          <td>${statePill}</td>
        </tr>`;
      })
      .join('');

    $('gBody').innerHTML = `<table class="tbl"><thead><tr>
      <th>站点</th><th>层级</th><th class="num">账号</th><th class="num">活号</th>
      <th class="num">冷却</th><th class="num">成功</th><th class="num">失败</th><th>出口</th><th>状态</th>
    </tr></thead><tbody>${body}</tbody></table>`;

    $('gBody')
      .querySelectorAll('tr[data-gid]')
      .forEach((tr) => tr.addEventListener('click', () => openInspector(tr.dataset.gid)));
  }

  const from = g.total ? g.offset + 1 : 0;
  const to = Math.min(g.offset + g.limit, g.total);
  $('gRange').textContent = `第 ${fmtInt(from)}–${fmtInt(to)} 条 · 共 ${fmtInt(g.total)}`;
  $('gPrev').disabled = g.offset <= 0;
  $('gNext').disabled = g.offset + g.limit >= g.total;
}

/* ---------- 可用模型 ---------- */
async function loadModels() {
  let d;
  try {
    d = await api('/api/models');
  } catch (e) {
    return;
  }
  st.models.rows = (d && d.data) || [];
  paintModels();
}

function paintModels() {
  const m = st.models;
  const q = m.q.toLowerCase();
  const rows = m.rows.filter((r) => {
    if (m.onlyLive && !(r.accounts_alive > 0)) return false;
    if (!q) return true;
    return (r.model || '').toLowerCase().includes(q) || (r.key || '').includes(q);
  });
  $('mCount').textContent = `${fmtInt(rows.length)} / ${fmtInt(m.rows.length)} 个模型`;
  if (!rows.length) {
    $('mBody').innerHTML = `<div class="empty"><b>没有匹配的模型</b><span>换个关键词或取消「仅有活号」过滤</span></div>`;
    return;
  }
  const max = Math.max(1, ...rows.map((r) => r.accounts_alive || 0));
  const body = rows
    .slice(0, 500)
    .map((r) => {
      const al = r.accounts_alive || 0;
      const raw = Array.isArray(r.spellings) ? r.spellings : [];
      const sp = raw.filter((x) => x !== r.model);
      const shown = sp.slice(0, 4);
      const more = sp.length > 4 ? `<span class="chip">+${sp.length - 4}</span>` : '';
      return `<tr>
        <td><span class="mono strong">${esc(r.model || r.key)}</span></td>
        <td class="dim"><div class="chipline">${shown.length ? shown.map((s) => `<span class="chip mono">${esc(s)}</span>`).join('') + more : '<span class="dim">—</span>'}</div></td>
        <td class="num"><span class="pill ${al > 0 ? 'ok' : 'bad'}">${fmtInt(al)}</span></td>
        <td style="width:150px"><div class="bar-track"><i style="width:${((al / max) * 100).toFixed(1)}%"></i></div></td>
      </tr>`;
    })
    .join('');

  $('mBody').innerHTML = `<table class="tbl"><thead><tr>
    <th>模型</th><th>别名与变体</th><th class="num">可用账号</th><th>全池占比</th>
  </tr></thead><tbody>${body}</tbody></table>`;
}

/* ---------- 调用记录 ---------- */
async function loadLogs() {
  let s;
  try {
    s = await api('/api/stats?lite=1');
  } catch (e) {
    return;
  }
  st.calls = s.calls || [];
  paintRail(s);
  let rows = st.calls;
  const f = st.callsFilter;
  if (f === 'ok') rows = rows.filter((c) => c.ok);
  if (f === 'fail') rows = rows.filter((c) => !c.ok);
  $('lHint').textContent = `当前筛选 ${fmtInt(rows.length)} 条记录`;
  $('lBody').innerHTML = callsTable(rows);
}

/* ---------- 代理池 ---------- */
async function loadPool() {
  let d;
  try {
    d = await api('/api/proxy');
  } catch (e) {
    return;
  }
  st.pool = d;
  const s = d.stats || {};
  const badN = Math.max(0, (s.total || 0) - (s.alive || 0));

  renderMetrics('pMetrics', [
    ['代理库存', fmtCompact(s.total), '含待验证节点', 'info', 'i-globe'],
    ['可用出口', fmtCompact(s.alive), '已通过延迟验证', s.alive > 0 ? 'ok' : 'warn', 'i-circle-check'],
    ['国内出口', fmtCompact(s.cn), 'CN 地区节点', '', 'i-network'],
    ['海外出口', fmtCompact(s.foreign), '非 CN 地区节点', '', 'i-globe'],
    ['拉黑 / 冷却', fmtCompact(badN), '暂不参与挑选', badN > 0 ? 'warn' : '', 'i-shield'],
    ['末次拉取', s.last_refresh ? fmtClock(s.last_refresh * 1000) : '—', '每 30 分钟自动同步', '', 'i-refresh'],
  ]);

  document.querySelectorAll('#pScope button').forEach((b) => b.classList.toggle('is-on', b.dataset.scope === d.scope));

  const cs = s.countries || [];
  if (!cs.length) {
    $('pCountries').innerHTML = `<div class="empty"><b>暂无地区分布数据</b><span>点击下方「测速验证」后会自动识别出口国家</span></div>`;
  } else {
    const max = Math.max(1, ...cs.map((c) => c.n || 0));
    $('pCountries').innerHTML =
      `<div class="chipline">` +
      cs
        .map(
          (c) =>
            `<span class="chip"><b>${esc(c.code === '' ? '未知' : c.code)}</b>${fmtInt(c.n)}<i style="width:${Math.max(4, (c.n / max) * 36).toFixed(0)}px"></i></span>`
        )
        .join('') +
      `</div>`;
  }

  $('pMeta').textContent = `末次测速 ${s.last_verify ? fmtClock(s.last_verify * 1000) : '—'}`;

  const blk = d.blocked || [];
  $('pBlockedCard').hidden = !blk.length;
  if (blk.length) {
    $('pBlockedHint').textContent = `${fmtInt(blk.length)} 个出口处于冷却期`;
    $('pBlocked').innerHTML =
      `<table class="tbl"><thead><tr>
      <th>出口地址</th><th>国家</th><th class="num">连续失败</th><th>解除时间</th><th></th>
    </tr></thead><tbody>` +
      blk
        .map(
          (r) => `<tr>
        <td class="mono clip">${esc(r.url)}</td>
        <td class="nowrap">${r.country ? `<span class="pill info">${esc(r.country)}</span>` : '<span class="dim">—</span>'}</td>
        <td class="num">${fmtInt(r.fail_streak)}</td>
        <td class="nowrap dim mono">${fmtClock(r.bad_until * 1000)}</td>
        <td class="num"><button class="btn btn-sm btn-ghost" data-unblk="${esc(r.url)}">解除</button></td>
      </tr>`
        )
        .join('') +
      `</tbody></table>`;
  }

  const rows = d.samples || [];
  if (!rows.length) {
    $('pBody').innerHTML = `<div class="empty"><b>代理池中暂无样本</b><span>点击「拉取新出口」从公开源抓取节点</span></div>`;
    bindPool();
    return;
  }

  const body = rows
    .map((r) => {
      const reg = { cn: '国内', foreign: '海外', unknown: '未知' }[r.region] || r.region || '—';
      const latCls = r.latency_ms > 0 && r.latency_ms < 350 ? 'ok' : r.latency_ms < 1000 ? 'warn' : 'dim';
      return `<tr>
        <td class="mono clip">${esc(r.url)}</td>
        <td><span class="pill">${esc((r.scheme || 'http').toUpperCase())}</span></td>
        <td class="nowrap">${r.country ? `<span class="pill info">${esc(r.country)}</span>` : '<span class="dim">—</span>'}</td>
        <td class="nowrap dim">${esc(reg)}</td>
        <td class="num mono"><span class="${latCls}">${fmtMs(r.latency_ms)}</span></td>
        <td class="num ${r.fail_streak > 2 ? 'strong' : 'dim'}">${fmtInt(r.fail_streak)}</td>
        <td class="dim clip">${esc(r.source || '')}</td>
        <td class="num"><button class="btn btn-sm btn-ghost" data-blk="${esc(r.url)}">拉黑</button></td>
      </tr>`;
    })
    .join('');

  $('pBody').innerHTML = `<table class="tbl"><thead><tr>
    <th>出口地址</th><th>协议</th><th>国家</th><th>地域</th><th class="num">延迟</th><th class="num">失败</th><th>来源</th><th></th>
  </tr></thead><tbody>${body}</tbody></table>`;
  bindPool();
}

function bindPool() {
  $('pBody')
    .querySelectorAll('[data-blk]')
    .forEach((btn) => {
      btn.addEventListener('click', async () => {
        if (!st.key) {
          await askKey();
          if (!st.key) return;
        }
        try {
          await post('/api/proxy/blacklist', { url: btn.dataset.blk, hours: 6 });
          toast('已拉黑该出口 6 小时');
          loadPool();
        } catch (e) {
          toast(e.message, 'bad');
        }
      });
    });

  $('pBlocked')
    .querySelectorAll('[data-unblk]')
    .forEach((btn) => {
      btn.addEventListener('click', async () => {
        if (!st.key) {
          await askKey();
          if (!st.key) return;
        }
        try {
          await post('/api/proxy/blacklist', { url: btn.dataset.unblk, hours: 0 });
          toast('已解除拉黑');
          loadPool();
        } catch (e) {
          toast(e.message, 'bad');
        }
      });
    });
}

/* ---------- 自动签到 ---------- */
async function loadCheckin() {
  let d;
  try {
    d = await api('/api/checkin/status');
  } catch (e) {
    return;
  }
  st.checkin = d;

  renderMetrics('cMetrics', [
    ['配置站点', fmtCompact(d.sites), `状态记录 ${fmtCompact(d.state_sites)} 条`, 'info', 'i-server'],
    ['今日成功', fmtCompact(d.ok_today), d.running ? '正在执行签到…' : '本轮已完成', d.ok_today > 0 ? 'ok' : '', 'i-circle-check'],
    ['今日入账', fmtCompact(d.today_in), '折算后额度', 'purple', 'i-coin'],
    ['反复失败', fmtCompact(d.failing), d.failing > 0 ? '连续失败三次以上' : '运行正常', d.failing > 0 ? 'bad' : 'ok', 'i-alert-triangle'],
  ]);

  $('cHint').textContent = d.running ? '正在分批执行签到…' : `最近 ${fmtInt((d.recent || []).length)} 条记录`;
  $('cRun').disabled = !!d.running;
  $('cRun').textContent = d.running ? '运行中…' : '立即签到';

  let rows = d.recent || [];
  if ($('cOnlyFail').checked) rows = rows.filter((r) => !r.ok);
  if (!rows.length) {
    $('cBody').innerHTML = `<div class="empty"><b>没有符合条件的签到记录</b><span>点击「立即签到」运行一轮</span></div>`;
  } else {
    const body = rows
      .slice(0, 300)
      .map(
        (r) => `<tr>
        <td class="clip"><span class="strong">${esc(r.name)}</span></td>
        <td class="nowrap"><span class="pill ${r.ok ? 'ok' : 'bad'}">${r.ok ? '成功' : '失败'}</span></td>
        <td class="clip dim">${esc(r.message || '')}</td>
        <td class="num ${r.today_in > 0 ? 'strong' : 'dim'}">${r.today_in > 0 ? fmtCompact(r.today_in) : '—'}</td>
        <td class="nowrap dim mono">${fmtClock(r.ts)}</td>
      </tr>`
      )
      .join('');
    $('cBody').innerHTML = `<table class="tbl"><thead><tr>
      <th>站点</th><th>结果</th><th>消息</th><th class="num">入账</th><th>时间</th>
    </tr></thead><tbody>${body}</tbody></table>`;
  }

  loadCheckinSites();
}

async function loadCheckinSites() {
  const f = st.csFilter || 'all';
  const off = st.csOffset || 0;
  const q = ($('csQ') || {}).value || '';
  let d;
  try {
    d = await api(
      `/api/checkin/sites?filter=${encodeURIComponent(f)}&offset=${off}&limit=120&q=${encodeURIComponent(q.trim())}`
    );
  } catch (e) {
    $('csBody').innerHTML = `<div class="empty"><b>读取失败</b><span>${esc(e.message)}</span></div>`;
    return;
  }
  const rows = d.data || [];
  st.csReturned = rows.length;
  const labels = { all: '全部', todo: '今日未跑', skip: '已跳过', fail: '失败', gateway: '转发组' };
  $('csHint').textContent = `${fmtInt(d.total)} 个站 · ${labels[f] || '全部'}`;
  $('csRange').textContent = rows.length ? `第 ${off + 1}–${off + rows.length} 条` : '0 条';
  $('csPrev').disabled = off <= 0;
  $('csNext').disabled = rows.length < 120;

  if (!rows.length) {
    $('csBody').innerHTML = `<div class="empty"><b>没有匹配的签到站点</b><span>换个筛选标签或关键词试试</span></div>`;
    return;
  }
  const body = rows
    .map((x) => {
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
    })
    .join('');

  $('csBody').innerHTML = `<table class="tbl"><thead><tr>
    <th>站点</th><th>域名</th><th>类型</th><th class="num">账号</th><th>状态</th><th>上次消息</th><th class="num">冷却</th>
  </tr></thead><tbody>${body}</tbody></table>`;
}

async function loadManual() {
  const card = $('cManualCard');
  card.hidden = false;
  const q = ($('cmQ').value || '').trim().toLowerCase();
  let d;
  try {
    d = await api('/api/checkin/manual');
  } catch (e) {
    $('cmBody').innerHTML = `<div class="empty"><b>读取失败</b><span>${esc(e.message)}</span></div>`;
    return;
  }
  const rows = (d.list || []).filter(
    (x) => !q || (x.name || '').toLowerCase().includes(q) || (x.base_url || '').toLowerCase().includes(q)
  );
  $('cmHint').textContent = `${rows.length} / ${d.count} 个站需手动处理`;
  if (!rows.length) {
    $('cmBody').innerHTML = `<div class="empty"><b>没有需要人工过码的站点</b><span>今天该签的都已完成</span></div>`;
    return;
  }
  $('cmBody').innerHTML = `<table class="tbl"><thead><tr>
    <th>站点</th><th>账号</th><th>密码</th><th>原因</th><th></th>
  </tr></thead><tbody>${rows
    .map(
      (x) => `<tr>
      <td class="clip"><span class="strong">${esc(x.name)}</span><div class="dim small mono">${esc(x.login_page || '')}</div></td>
      <td class="clip mono small">${esc(x.username || '')}</td>
      <td class="clip mono small dim">${esc(x.password || '')}</td>
      <td class="clip dim small">${esc(x.reason || '')}</td>
      <td class="nowrap"><a class="btn btn-sm btn-secondary" href="${esc(x.login_page || '#')}" target="_blank" rel="noreferrer">打开登录页</a></td>
    </tr>`
    )
    .join('')}</tbody></table>`;
}

/* ---------- 设置与自检 ---------- */
async function loadSettings() {
  let s;
  try {
    s = await api('/api/stats?lite=1');
  } catch (e) {
    return;
  }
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
    ['POST', '/<站点路径>/v1/chat/completions', '定点站点'],
    ['GET', '/api/stats', '控制台数据'],
  ]
    .map(
      ([m, p, h]) => `<div class="endpoint">
        <span class="m ${m === 'POST' ? 'post' : ''}">${m}</span>
        <code>${esc(p)}</code><em>${h}</em>
        <button class="btn btn-sm btn-ghost" data-copy-path="${esc(p)}" title="复制路径">${svgIcon('i-copy')}</button>
      </div>`
    )
    .join('');

  $('sEndpoints')
    .querySelectorAll('[data-copy-path]')
    .forEach((b) => b.addEventListener('click', () => copyText(b.dataset.copyPath, '接口路径')));

  $('sKernel').innerHTML = `<div class="kvlist">
    ${kv('引擎', '<span>Rust · axum + reqwest</span>')}
    ${kv('版本', '<span class="mono">0.2.2</span>')}
    ${kv('运行时长', `<span>${fmtDur(s.uptime_ms)}</span>`)}
    ${kv('监听地址', `<span class="mono">${esc(set.listen || '—')}</span>`)}
    ${kv('入口鉴权', set.entry_key_set ? '<span class="pill ok">已启用</span>' : '<span class="pill warn">未设置</span>')}
  </div>`;

  loadCaps();
}

/* ---------- 能力快照 ---------- */
async function loadCaps() {
  let d;
  try {
    d = await api('/api/caps');
  } catch (e) {
    return;
  }
  const ttlH = Math.round((d.ttl_secs || 0) / 3600);
  const need = (d.hot || []).filter((x) => x.needs_probe).length;
  $('sCaps').innerHTML = `
    ${kv('快照目录', `<span class="mono small trunc" title="${esc(d.dir || '')}">${esc(d.dir || '—')}</span>`)}
    ${kv('已测模型', `<span class="strong">${fmtInt(d.snapshots || 0)}</span>`)}
    ${kv('缓存有效期', `<span>${ttlH} 小时</span>`)}
    ${kv('热模型待补测', need ? `<span class="pill warn">${need} 个</span>` : '<span class="pill ok">全部已覆盖</span>')}`;

  $('kHot').innerHTML = (d.hot || [])
    .slice(0, 30)
    .map((x) => `<option value="${esc(x.model)}"></option>`)
    .join('');
  const top = (d.hot || [])[0];
  $('kHint').textContent = d.exists
    ? `目录已有 ${fmtInt(d.snapshots || 0)} 份能力快照；补测将真实请求上游，仅对冷门模型按需执行。`
    : '暂无快照文件，冷门模型仅按站点清单估算支持度。';
  if (!$('kModel').value && top) $('kModel').value = top.needs_probe ? top.model : '';
}

async function doCaps() {
  const model = ($('kModel').value || '').trim();
  if (!model) {
    toast('先填写模型名', 'warn');
    return;
  }
  if (!st.key) {
    await askKey();
    if (!st.key) return;
  }
  const b = $('kRun');
  b.disabled = true;
  const old = b.textContent;
  b.textContent = '探测中…';
  $('kHint').textContent = `正在对 ${model} 并发探测，站点较多时可能需要一两分钟…`;
  const t0 = Date.now();
  try {
    const r = await post('/api/caps/probe', { model, concurrency: 24 });
    const sec = ((Date.now() - t0) / 1000).toFixed(1);
    $('kHint').textContent = `实测 ${fmtInt(r.probed || 0)} 家，真实可用 ${fmtInt(r.available || 0)} 家，耗时 ${sec}s，快照${r.path ? '已更新' : '未落盘'}。`;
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

/* ---------- 浮动检查器（站点详情） ---------- */
async function openInspector(gid) {
  st.inspGid = gid;
  $('inspTitle').textContent = gid;
  $('inspSub').textContent = '正在读取详情…';
  $('inspBody').innerHTML = `<div class="skel" style="width:65%;margin-bottom:10px"></div><div class="skel" style="width:45%"></div>`;
  showInspector(true);

  let d;
  try {
    d = await api('/api/groups/' + encodeURIComponent(gid));
  } catch (e) {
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
      <h4>基础属性</h4>
      <div class="kvlist">
        ${kv('运行状态', d.enabled ? '<span class="pill ok">启用中</span>' : '<span class="pill">已停用</span>')}
        ${kv('站点层级', `<span>${esc(d.tier || '未分级')}</span>`)}
        ${kv('出口策略', d.use_proxy ? '<span class="pill info">走代理池</span>' : '<span class="pill">直连</span>')}
        ${kv('权重 / 速度', `<span class="mono">${d.weight ?? 1} / ${d.speed ?? 1}</span>`)}
        ${kv('默认模型', `<span class="mono">${esc(d.default || '—')}</span>`)}
        ${kv('对话端点', `<span class="mono trunc" title="${esc(d.chat_url || '')}">${esc(d.chat_url || '—')}</span>`)}
      </div>
      <div class="btnrow">
        <button class="btn btn-sm btn-secondary" data-toggle="site-enabled">${d.enabled ? '停用站点' : '启用站点'}</button>
        <button class="btn btn-sm btn-secondary" data-toggle="site-proxy">${d.use_proxy ? '改为直连' : '改为代理'}</button>
      </div>
    </div>

    <div class="insp-sec">
      <h4>声明模型 · ${models.length}</h4>
      <div class="chipline">${
        models.length
          ? models.slice(0, 60).map((m) => `<span class="chip mono">${esc(m)}</span>`).join('')
          : '<span class="dim small">该站点未声明模型清单（支持通配或按调度回退）</span>'
      }</div>
    </div>

    ${
      rw.length
        ? `<div class="insp-sec">
            <h4>模型改写规则 · ${rw.length}</h4>
            <div class="chipline">${rw.slice(0, 40).map((k) => `<span class="chip mono">${esc(k)} → ${esc(rewrite[k])}</span>`).join('')}</div>
          </div>`
        : ''
    }

    <div class="insp-sec">
      <div class="insp-sec-head">
        <h4>绑定账号 · ${(d.accounts || []).length}</h4>
        <button class="btn btn-sm btn-primary" data-addacct="1">${svgIcon('i-plus')} 添加账号</button>
      </div>
      <div id="inspAccts"></div>
    </div>`;

  const accts = d.accounts || [];
  const box = $('inspAccts');
  if (!accts.length) {
    box.innerHTML = `<div class="empty"><b>还没有绑定账号</b><span>点击右上角「添加账号」补入密钥</span></div>`;
  } else {
    box.innerHTML = accts
      .map((a) => {
        const h = Math.max(0, Math.min(100, (a.health || 0) * 100));
        const tone = h > 80 ? 'var(--rg-ok-ring)' : h > 45 ? 'var(--rg-warn-ring)' : 'var(--rg-bad-ring)';
        const cool = a.cool_left_s > 0 ? `<span class="pill warn">冷却 ${a.cool_left_s}s</span>` : '';
        const mc = (a.models || []).length;
        return `<div class="acct ${a.enabled ? '' : 'is-off'}" data-acct="${esc(a.name)}">
          <span class="dot ${a.enabled ? (a.cool_left_s > 0 ? 'warn' : 'ok') : ''}"></span>
          <span class="an">
            <b>${esc(a.name)}</b>
            <span class="mono">${esc(a.key_tail || '')}${mc ? ' · ' + mc + ' 模型' : ''}${a.direct ? ' · 直连' : ''}</span>
          </span>
          <span class="av">
            ${cool}
            <span class="chip" title="健康度 ${h.toFixed(0)}%"><i style="width:${Math.max(4, h / 3).toFixed(0)}px;background:${tone}"></i></span>
            <span class="dim small mono">${fmtInt(a.ok)}/${fmtInt(a.fail)}</span>
            <button class="btn btn-sm btn-secondary" data-rekey="${esc(a.name)}" title="更新该账号密钥">换 Key</button>
            <button class="btn btn-sm btn-ghost" data-dropacct="${esc(a.name)}" title="删除账号">${svgIcon('i-trash')}</button>
            <button class="switch ${a.enabled ? 'is-on' : ''}" data-toggle="acct" aria-label="开关账号"></button>
          </span>
        </div>`;
      })
      .join('');
  }

  const addBtn = $('inspBody').querySelector('[data-addacct]');
  if (addBtn) {
    addBtn.addEventListener('click', async () => {
      if (!st.key) {
        await askKey();
        if (!st.key) return;
      }
      const res = await openSheet({
        title: '添加账号',
        desc: `为站点 ${d.name || gid} 新增或覆盖账号密钥`,
        fields: [
          { id: 'name', label: '账号名称', placeholder: '例如 acct-02' },
          { id: 'key', label: 'API 密钥', placeholder: 'sk-...' },
        ],
        okText: '保存账号',
      });
      if (!res || !res.name || !res.key) return;
      try {
        await post('/api/groups/' + encodeURIComponent(gid) + '/new-account', {
          name: res.name,
          key: res.key,
        });
        toast('账号已保存');
        openInspector(gid);
        refresh();
      } catch (e) {
        toast(e.message || '添加失败', 'bad');
      }
    });
  }

  $('inspBody')
    .querySelectorAll('[data-rekey]')
    .forEach((btn) => {
      btn.addEventListener('click', async () => {
        if (!st.key) {
          await askKey();
          if (!st.key) return;
        }
        const name = btn.dataset.rekey;
        const res = await openSheet({
          title: '更换账号密钥',
          desc: `替换账号「${name}」的 API Key，同时清除历史失效标记`,
          fields: [{ id: 'key', label: '新密钥', placeholder: 'sk-...' }],
          okText: '更新密钥',
        });
        if (!res || !res.key) return;
        try {
          await post('/api/groups/' + encodeURIComponent(gid) + '/account', {
            name,
            key: res.key,
          });
          toast(`账号 ${name} 的密钥已更新`);
          openInspector(gid);
        } catch (e) {
          toast(e.message || '换 Key 失败', 'bad');
        }
      });
    });

  $('inspBody')
    .querySelectorAll('[data-dropacct]')
    .forEach((btn) => {
      btn.addEventListener('click', async () => {
        if (!st.key) {
          await askKey();
          if (!st.key) return;
        }
        const name = btn.dataset.dropacct;
        const ok = await openSheet({
          title: '删除账号',
          desc: `确定要从「${d.name || gid}」中移除账号「${name}」吗？配置写入前会自动备份。`,
          okText: '确认删除',
          danger: true,
        });
        if (!ok) return;
        try {
          await post('/api/groups/' + encodeURIComponent(gid) + '/drop-account', { name });
          toast(`已移除账号 ${name}`);
          openInspector(gid);
          refresh();
        } catch (e) {
          toast(e.message || '删除失败', 'bad');
        }
      });
    });

  $('inspBody')
    .querySelectorAll('[data-toggle]')
    .forEach((btn) => {
      btn.addEventListener('click', async () => {
        if (!st.key) {
          await askKey();
          if (!st.key) return;
        }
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
        } catch (e) {
          toast(e.message, 'bad');
        }
      });
    });
}

function showInspector(on) {
  $('scrim').classList.toggle('is-on', on);
  $('inspector').classList.toggle('is-on', on);
}

/* ---------- Spotlight 命令面板 ---------- */
const PAL = [
  { t: '概览视图', k: 'View', a: () => setView('overview') },
  { t: '接入站点', k: 'View', a: () => setView('groups') },
  { t: '可用模型', k: 'View', a: () => setView('models') },
  { t: '调用记录', k: 'View', a: () => setView('logs') },
  { t: '代理池管理', k: 'View', a: () => setView('pool') },
  { t: '自动签到', k: 'View', a: () => setView('checkin') },
  { t: '设置与自检', k: 'View', a: () => setView('settings') },
  { t: '重新加载配置', k: 'Run', a: () => doReload() },
  { t: '拉取新出口 IP', k: 'Run', a: () => doFetch(false) },
  { t: '测速 300 个出口', k: 'Run', a: () => doFetch(true) },
  { t: '全部换新出口', k: 'Run', a: () => doRebind() },
  { t: '重置冷却与黑名单', k: 'Run', a: () => doRecheck() },
  { t: '立即执行签到', k: 'Run', a: () => doCheckin(false) },
  { t: '发送连通性自检请求', k: 'Run', a: () => { setView('settings'); setTimeout(doTest, 350); } },
  { t: '切换明暗外观', k: 'Theme', a: () => toggleTheme() },
  { t: '设置入口密钥', k: 'Auth', a: () => askKey() },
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
  const items = PAL.filter((p) => !q || p.t.toLowerCase().includes(q));
  if (q) {
    items.push({
      t: `在站点中搜索「${q}」`,
      k: 'Search',
      a: () => {
        st.groups.q = q;
        st.groups.offset = 0;
        setView('groups');
      },
    });
  }
  if (!items.length) {
    $('palList').innerHTML = `<div class="pal-empty">没有匹配的命令或视图</div>`;
    return;
  }
  palSel = Math.min(palSel, items.length - 1);
  $('palList').innerHTML = items
    .map((p, i) => `<div class="pal-item ${i === palSel ? 'is-sel' : ''}" data-i="${i}"><span>${esc(p.t)}</span><em>${p.k}</em></div>`)
    .join('');
  $('palList')
    .querySelectorAll('.pal-item')
    .forEach((n) => {
      n.addEventListener('mousedown', (e) => {
        e.preventDefault();
        items[+n.dataset.i].a();
        closePalette();
      });
    });
  $('palList')._items = items;
}

/* ---------- 运维动作 ---------- */
async function doReload() {
  const btn = $('btnReload');
  btn.classList.add('is-busy');
  try {
    await post('/api/reload');
    toast('配置已热重载');
    refresh();
  } catch (e) {
    toast(e.message, 'bad');
  } finally {
    setTimeout(() => btn.classList.remove('is-busy'), 600);
  }
}

async function doFetch(verify) {
  const btn = verify ? $('pVerify') : $('pRefresh');
  const label = btn ? btn.textContent : '';
  if (btn) {
    btn.disabled = true;
    btn.textContent = verify ? '测速中…' : '拉取中…';
  }
  try {
    const r = await post('/api/proxy/refresh', { verify: !!verify, limit: verify ? 300 : 600 });
    const got = r.fetched || 0;
    const good = r.verified || 0;
    toast(verify ? `测速完成，可用 ${good} 个` : `已入池 ${fmtInt(r.total || got)} 个出口`);
    refresh();
  } catch (e) {
    toast(e.message, 'bad');
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = label;
    }
  }
}

async function doCheckin(dry) {
  const btn = $('cRun');
  if (btn) btn.disabled = true;
  try {
    const r = await post('/api/checkin/run', { dry: !!dry, force: false, only_names: [], concurrency: 16 });
    toast(`签到完成：成功 ${r.ok || 0} · 失败 ${r.fail || 0} · 跳过 ${r.skipped || 0}`);
    loadCheckin();
  } catch (e) {
    toast(e.message, 'bad');
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function doRebind() {
  if (!st.key) {
    await askKey();
    if (!st.key) return;
  }
  try {
    const r = await post('/api/proxy/rebind', {});
    toast(r.cleared > 0 ? `已解绑 ${r.cleared} 个账号的出口` : '当前没有被绑定的出口');
    if (st.view === 'pool') loadPool();
    else loadOverview();
  } catch (e) {
    toast(e.message || '换出口失败', 'bad');
  }
}

async function doRecheck() {
  if (!st.key) {
    await askKey();
    if (!st.key) return;
  }
  try {
    const r = await post('/api/recheck', {});
    toast(`已重置 ${r.accounts_cleared} 个账号的冷却，解绑 ${r.bindings_cleared} 个出口`);
    refresh();
  } catch (e) {
    toast(e.message || '重置失败', 'bad');
  }
}

async function doTest() {
  const model = ($('tModel').value || '').trim();
  if (!model) return;
  $('tRun').disabled = true;
  $('tMeta').textContent = '正在向调度核心发请求…';
  $('tOut').hidden = false;
  $('tOut').textContent = '';
  try {
    const r = await post('/api/test', { model, prompt: 'ping' });
    $('tMeta').innerHTML = r.ok
      ? `<span class="pill ok">${r.status}</span> <span class="mono">${fmtMs(r.ms)}</span> · ${esc(r.gid || '')} / ${esc(r.account || '')}`
      : `<span class="pill bad">${r.status || '失败'}</span>`;
    $('tOut').textContent = r.reply || JSON.stringify(r, null, 2);
  } catch (e) {
    $('tMeta').innerHTML = `<span class="pill bad">失败</span>`;
    $('tOut').textContent = e.message;
  } finally {
    $('tRun').disabled = false;
  }
}

async function askKey() {
  const res = await openSheet({
    title: '设置入口密钥',
    desc: '写操作与受保护接口将使用此 Bearer Token；留空确认则清除本地保存的密钥。',
    fields: [{ id: 'key', label: 'Gateway Entry Key', value: st.key || '', placeholder: 'sk-gw-...', type: 'text' }],
    okText: '保存密钥',
  });
  if (!res) return;
  st.key = res.key;
  localStorage.setItem('rg.key', st.key);
  if (st.key) localStorage.removeItem('rg.nokey');
  else localStorage.setItem('rg.nokey', '1');
  const f = $('sKey');
  if (f) f.value = st.key;
  toast(st.key ? '入口密钥已保存' : '已清除本地密钥');
  refresh();
}

/* ---------- 事件绑定 ---------- */
function bind() {
  document.querySelectorAll('.rg-nav-item').forEach((b) => {
    b.addEventListener('click', () => setView(b.dataset.view));
  });

  $('q').addEventListener(
    'input',
    debounce((e) => {
      const v = e.target.value.trim();
      st.groups.q = v;
      st.groups.offset = 0;
      if (v && st.view !== 'groups') setView('groups');
      else if (st.view === 'groups') loadGroups();
    }, 320)
  );

  $('btnPalette').addEventListener('click', openPalette);
  $('btnReload').addEventListener('click', doReload);
  $('btnTheme').addEventListener('click', toggleTheme);
  $('btnKey').addEventListener('click', askKey);

  $('ovSeriesSeg')
    .querySelectorAll('button')
    .forEach((b) => {
      b.addEventListener('click', () => {
        st.seriesWin = +b.dataset.min;
        $('ovSeriesSeg')
          .querySelectorAll('button')
          .forEach((x) => x.classList.toggle('is-on', x === b));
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
    else if (a === 'act-test') {
      setView('settings');
      setTimeout(doTest, 320);
    } else if (a === 'act-rebind') doRebind();
    else if (a === 'act-recheck') doRecheck();
    else if (a === 'act-models') setView('models');
  });

  $('gTier')
    .querySelectorAll('button')
    .forEach((b) => {
      b.addEventListener('click', () => {
        st.groups.tier = b.dataset.tier;
        st.groups.offset = 0;
        $('gTier')
          .querySelectorAll('button')
          .forEach((x) => x.classList.toggle('is-on', x === b));
        loadGroups();
      });
    });

  $('gAlive').addEventListener('change', (e) => {
    st.groups.alive = e.target.checked;
    st.groups.offset = 0;
    loadGroups();
  });
  $('gEnabled').addEventListener('change', (e) => {
    st.groups.enabled = e.target.checked;
    st.groups.offset = 0;
    loadGroups();
  });
  $('gPrev').addEventListener('click', () => {
    st.groups.offset = Math.max(0, st.groups.offset - st.groups.limit);
    loadGroups();
  });
  $('gNext').addEventListener('click', () => {
    st.groups.offset += st.groups.limit;
    loadGroups();
  });

  $('mQ').addEventListener(
    'input',
    debounce((e) => {
      st.models.q = e.target.value;
      paintModels();
    }, 180)
  );
  $('mOnlyLive').addEventListener('change', (e) => {
    st.models.onlyLive = e.target.checked;
    paintModels();
  });

  $('pScope')
    .querySelectorAll('button')
    .forEach((b) => {
      b.addEventListener('click', async () => {
        if (!st.key) {
          await askKey();
          if (!st.key) return;
        }
        try {
          await post('/api/proxy/scope', { scope: b.dataset.scope });
          toast('出口范围已切换');
          loadPool();
        } catch (e) {
          toast(e.message, 'bad');
        }
      });
    });
  $('pRefresh').addEventListener('click', () => doFetch(false));
  $('pVerify').addEventListener('click', () => doFetch(true));
  $('pUnblockAll').addEventListener('click', async () => {
    if (!st.key) {
      await askKey();
      if (!st.key) return;
    }
    const urls = ((st.pool && st.pool.blocked) || []).map((r) => r.url);
    if (!urls.length) {
      toast('没有待解除的出口', 'warn');
      return;
    }
    let n = 0;
    for (const url of urls) {
      try {
        await post('/api/proxy/blacklist', { url, hours: 0 });
        n += 1;
      } catch (e) {
        /* 单个失败不影响其余 */
      }
    }
    toast(`已解除 ${n} 个出口冷却`);
    loadPool();
  });

  $('cOnlyFail').addEventListener('change', loadCheckin);
  $('csFilter')
    .querySelectorAll('button')
    .forEach((b) => {
      b.addEventListener('click', () => {
        st.csFilter = b.dataset.f;
        st.csOffset = 0;
        $('csFilter')
          .querySelectorAll('button')
          .forEach((x) => x.classList.toggle('is-on', x === b));
        loadCheckinSites();
      });
    });

  $('csQ').addEventListener(
    'input',
    debounce(() => {
      st.csOffset = 0;
      loadCheckinSites();
    }, 260)
  );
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
    if (!cookie) {
      toast('先粘贴 Cookie', 'warn');
      return;
    }
    if (!st.key) {
      await askKey();
      if (!st.key) return;
    }
    try {
      const r = await post('/api/checkin/cookie', { cookie });
      toast(r.msg || 'Cookie 已更新');
      $('ckCookie').value = '';
    } catch (e) {
      toast(e.message || '保存失败', 'bad');
    }
  });
  $('cManual').addEventListener('click', loadManual);
  $('cmClose').addEventListener('click', () => {
    $('cManualCard').hidden = true;
  });
  $('cmQ').addEventListener('input', debounce(loadManual, 240));

  $('lFilter')
    .querySelectorAll('button')
    .forEach((b) => {
      b.addEventListener('click', () => {
        st.callsFilter = b.dataset.f;
        $('lFilter')
          .querySelectorAll('button')
          .forEach((x) => x.classList.toggle('is-on', x === b));
        loadLogs();
      });
    });

  $('sPool')
    .querySelectorAll('button')
    .forEach((b) => {
      b.addEventListener('click', async () => {
        if (!st.key) {
          await askKey();
          if (!st.key) return;
        }
        try {
          await post('/api/settings/pool', { pool: b.dataset.pool });
          toast('账号池范围已更新');
          loadSettings();
        } catch (e) {
          toast(e.message, 'bad');
        }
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
    if (!id) {
      toast('请填写组 ID', 'warn');
      return;
    }
    if (!base) {
      toast('请填写 Base URL', 'warn');
      return;
    }
    if (!st.key) {
      await askKey();
      if (!st.key) return;
    }
    $('nHint').textContent = '正在写入配置…';
    try {
      await post('/api/groups/new', {
        id,
        base_url: base,
        tier: nTierPick,
        path: $('nPath').value.trim() || undefined,
        account: $('nAcct').value.trim() || undefined,
        key: $('nKey').value.trim() || undefined,
      });
      $('nHint').textContent = '已成功添加站点 ' + id;
      toast('站点已添加');
      ['nId', 'nPath', 'nBase', 'nAcct', 'nKey'].forEach((k) => {
        $(k).value = '';
      });
      loadSettings();
    } catch (e) {
      $('nHint').textContent = e.message || '写入失败';
      toast(e.message || '写入失败', 'bad');
    }
  });

  $('sWildcard').addEventListener('click', async () => {
    if (!st.key) {
      await askKey();
      if (!st.key) return;
    }
    const on = !$('sWildcard').classList.contains('is-on');
    try {
      await post('/api/settings/wildcard', { on });
      toast(on ? '已开启通配兜底' : '已关闭通配兜底');
      loadSettings();
    } catch (e) {
      toast(e.message, 'bad');
    }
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

  $('sKeyCopy').addEventListener('click', () => {
    const val = ($('sKey').value || st.key || '').trim();
    if (!val) toast('当前没有密钥可复制', 'warn');
    else copyText(val, '入口密钥');
  });

  $('tRun').addEventListener('click', doTest);
  $('tModel').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') doTest();
  });

  $('kRun').addEventListener('click', doCaps);
  $('mRebind').addEventListener('click', doRebind);
  $('mRecheck').addEventListener('click', doRecheck);
  $('mReload').addEventListener('click', doReload);

  $('inspClose').addEventListener('click', () => showInspector(false));
  $('scrim').addEventListener('click', () => showInspector(false));

  $('palette').addEventListener('click', (e) => {
    if (e.target === $('palette')) closePalette();
  });
  $('sheetBackdrop').addEventListener('click', (e) => {
    if (e.target === $('sheetBackdrop')) closeSheet(null);
  });

  $('palInput').addEventListener('input', (e) => {
    palSel = 0;
    paintPalette(e.target.value);
  });
  $('palInput').addEventListener('keydown', (e) => {
    const items = $('palList')._items || [];
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      palSel = Math.min(items.length - 1, palSel + 1);
      paintPalette($('palInput').value);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      palSel = Math.max(0, palSel - 1);
      paintPalette($('palInput').value);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (items[palSel]) {
        items[palSel].a();
        closePalette();
      }
    } else if (e.key === 'Escape') {
      closePalette();
    }
  });

  document.addEventListener('keydown', (e) => {
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      $('palette').classList.contains('is-on') ? closePalette() : openPalette();
    } else if (e.key === 'Escape') {
      if ($('sheetBackdrop').classList.contains('is-on')) closeSheet(null);
      else if ($('palette').classList.contains('is-on')) closePalette();
      else if ($('inspector').classList.contains('is-on')) showInspector(false);
    } else if (mod && e.key.toLowerCase() === 'r' && e.shiftKey) {
      e.preventDefault();
      doReload();
    } else if (e.altKey && e.key.toLowerCase() === 't') {
      e.preventDefault();
      toggleTheme();
    }
  });

  window.addEventListener('hashchange', () => {
    const v = location.hash.replace('#', '');
    if (v && v !== st.view) setView(v, false);
  });
}

/* ---------- 明暗主题 ---------- */
function applyTheme(mode) {
  const dark = mode === 'dark';
  document.documentElement.dataset.bsTheme = dark ? 'dark' : 'light';
  const btn = $('btnTheme');
  if (btn) {
    const use = btn.querySelector('use');
    if (use) use.setAttribute('href', dark ? '#i-sun' : '#i-moon');
    btn.setAttribute('aria-label', dark ? '切换到浅色外观' : '切换到深色外观');
  }
  const m = document.querySelector('meta[name="theme-color"]');
  if (m) m.setAttribute('content', dark ? '#0b0b0d' : '#f5f5f7');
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
    const a = arguments;
    const s = this;
    t = setTimeout(() => fn.apply(s, a), ms);
  };
}

/* ---------- 轮询 ---------- */
function tick() {
  if (document.hidden) return;
  if (st.view === 'overview') {
    loadOverview();
  } else {
    api('/api/stats?lite=1')
      .then((s) => {
        paintRail(s);
      })
      .catch(() => {});
    if (st.view === 'groups') loadGroups();
    else if (st.view === 'pool') loadPool();
    else if (st.view === 'checkin') loadCheckin();
    else if (st.view === 'logs') loadLogs();
  }
}

/* ---------- 启动 ---------- */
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
  } catch (e) {
    /* 非本机访问时拿不到，正常 */
  }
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
