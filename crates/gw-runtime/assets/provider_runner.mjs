// magpie provider 插件运行时（§4.442）
//
// 由网关按需拉起：`node provider_runner.mjs`，通过 stdin/stdout 的 JSON 行通信。
// 只加载 `kind === "provider"` 的插件包（OpenCode 风格 provider/auth 插件），
// 依次调用插件的 `auth.methods[*].authorize()` 完成浏览器 / 设备码 / 本地登录，
// 再用 `auth.loader(getAuth)` 返回的 `fetch` 真正转发请求（签名、免费额度、
// 团队席位、试用模型等全部交给插件自己处理，宿主不复刻）。
//
// stdout 只允许 JSON 行（console.* 全部改道 stderr），与 mw_runner.mjs 一致。

import readline from "node:readline";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { statSync, readFileSync, existsSync } from "node:fs";

console.log = (...a) => console.error(...a);
console.info = (...a) => console.error(...a);
console.warn = (...a) => console.error(...a);
console.debug = (...a) => console.error(...a);

const specs = JSON.parse(process.env.RG_PROVIDER_SPECS || "[]");
const providers = new Map();
const loadErrors = [];
const flows = new Map();

function write(obj) {
  process.stdout.write(JSON.stringify(obj) + "\n");
}

function pickFactories(mod) {
  const out = [];
  for (const [name, fn] of Object.entries(mod)) {
    if (typeof fn !== "function") continue;
    if (!/AuthPlugin$/.test(name)) continue;
    out.push([name, fn]);
  }
  if (out.length) return out;
  if (typeof mod.default === "function") return [["default", mod.default]];
  if (mod.default && typeof mod.default === "object") {
    const d = mod.default;
    const hook = typeof d.server === "function" ? d.server : typeof d.setup === "function" ? d.setup : null;
    if (hook) return [["default", hook]];
  }
  const first = Object.entries(mod).find(([, v]) => typeof v === "function");
  return first ? [first] : [];
}

function normPrompts(list) {
  if (!Array.isArray(list)) return [];
  return list.map((p) => ({
    key: String(p.key || ""),
    type: p.type === "select" ? "select" : "text",
    label: String(p.label || p.message || p.key || ""),
    placeholder: String(p.placeholder || ""),
    options: Array.isArray(p.options)
      ? p.options.map((o) => ({
          value: String(o.value ?? o.label ?? ""),
          label: String(o.label ?? o.value ?? ""),
          hint: String(o.hint || ""),
        }))
      : [],
  }));
}

function normOptions(list) {
  if (!Array.isArray(list)) return [];
  return list.map((o) => ({
    key: String(o.key || ""),
    label: String(o.label || o.key || ""),
    description: String(o.description || ""),
    default: o.default !== false,
  }));
}

for (const s of specs) {
  const dir = s.root || (s.file ? path.dirname(s.file) : "");
  try {
    let mainRel = "./index.mjs";
    const pj = path.join(dir, "package.json");
    if (existsSync(pj)) {
      const meta = JSON.parse(readFileSync(pj, "utf8"));
      if (typeof meta.main === "string" && meta.main.trim()) mainRel = meta.main.trim();
    }
    const file = path.join(dir, mainRel);
    if (!existsSync(file)) throw new Error("入口不存在：" + file);
    const mtime = statSync(file).mtimeMs;
    const mod = await import(pathToFileURL(file).href + "?t=" + mtime);
    const factories = pickFactories(mod);
    if (!factories.length) throw new Error("没有可用的插件工厂导出");
    const client = {
      app: { log: () => {} },
      auth: {
        set: async (payload) => {
          try {
            const body = payload && payload.body;
            if (body && typeof body === "object") {
              write({ event: "auth", package: s.id, auth: body });
            }
          } catch (e) {
            console.error("[rg-pw] auth.set " + String(e));
          }
        },
      },
    };
    const magpie = {
      options: (id) => (s.options && typeof s.options === "object" ? s.options : {}),
      call: async () => null,
    };
    for (const [fnName, fn] of factories) {
      try {
        let inst = fn({ client, magpie }, s.options || {});
        if (inst && typeof inst.then === "function") inst = await inst;
        if (!inst || typeof inst !== "object") continue;
        const auth = inst.auth;
        if (!auth || typeof auth !== "object") continue;
        const pid = String(auth.provider || inst.provider?.id || s.id);
        // 静态读取模型表（不联网）
        let label = pid;
        let models = [];
        try {
          const cfg = {};
          if (typeof inst.config === "function") await inst.config(cfg);
          const prov = cfg?.provider?.[pid];
          if (prov) {
            if (prov.name) label = String(prov.name);
            if (prov.models && typeof prov.models === "object") models = Object.keys(prov.models);
          }
        } catch (e) {
          console.error("[rg-pw] config " + pid + ": " + String(e));
        }
        if (inst.provider && typeof inst.provider === "object" && inst.provider.id) {
          if (label === pid && inst.provider.name) label = String(inst.provider.name);
        }
        if (!models.length && inst.provider && typeof inst.provider.models === "function") {
          try {
            const got = await Promise.race([
              Promise.resolve(inst.provider.models(undefined, { auth: null })),
              new Promise((r) => setTimeout(() => r(null), 4000)),
            ]);
            if (got && typeof got === "object") models = Object.keys(got).filter((k) => !k.startsWith("__"));
          } catch (e) {
            console.error("[rg-pw] models " + pid + ": " + String(e));
          }
        }
        const methods = Array.isArray(auth.methods)
          ? auth.methods.map((m, i) => ({
              index: i,
              type: m.type === "api" ? "api" : "oauth",
              label: String((m.labels && (m.labels.zh || m.labels["zh-CN"])) || m.label || (m.type === "api" ? "API Key" : "OAuth")),
              prompts: normPrompts(m.prompts),
            }))
          : [];
        if (!methods.length) continue;
        const key = String(s.id) + "|" + pid;
        providers.set(key, {
          key,
          package: String(s.id),
          providerID: pid,
          label,
          factory: fnName,
          dir,
          options: s.options || {},
          optionSchema: normOptions(auth.options),
          methods,
          models,
          hasUsage: typeof auth.usage === "function",
          hasCheckin: typeof auth.checkin === "function",
          plugin: inst,
          authObj: auth,
        });
      } catch (e) {
        loadErrors.push({ id: s.id, fn: fnName, error: String((e && e.stack) || e) });
        console.error("[rg-pw] factory " + fnName + " " + s.id + ": " + String(e));
      }
    }
  } catch (e) {
    loadErrors.push({ id: s.id, error: String((e && e.stack) || e) });
    console.error("[rg-pw] load " + s.id + ": " + String(e));
  }
}

function publicView(p) {
  return {
    key: p.key,
    package: p.package,
    providerID: p.providerID,
    label: p.label,
    factory: p.factory,
    methods: p.methods,
    models: p.models,
    options: p.optionSchema,
    hasUsage: p.hasUsage,
    hasCheckin: p.hasCheckin,
  };
}

function catalog() {
  return [...providers.values()].map(publicView);
}

function find(msg) {
  const p = providers.get(String(msg.provider || ""));
  if (!p) throw new Error("未知的 provider： " + String(msg.provider || ""));
  return p;
}

function methodOf(p, index) {
  const m = p.authObj.methods[Number(index) || 0];
  if (!m) throw new Error("未知的登录方式");
  return m;
}

function authOf(v, p) {
  if (!v || typeof v !== "object") return null;
  const out = { type: v.type === "api" ? "api" : "oauth" };
  for (const k of ["access", "refresh", "expires", "accountId", "uid", "enterpriseUrl", "label"]) {
    if (v[k] !== undefined && v[k] !== null) out[k] = v[k];
  }
  if (v.key !== undefined && v.key !== null) out.key = v.key;
  if (v.plan) out.plan = v.plan;
  if (v.metadata && typeof v.metadata === "object") out.metadata = v.metadata;
  if (out.type === "oauth" && out.access === undefined) out.access = "";
  return out;
}

async function loginStart(msg) {
  const p = find(msg);
  const m = methodOf(p, msg.method);
  const inputs = msg.inputs && typeof msg.inputs === "object" ? msg.inputs : {};
  const flowID = "pf" + Date.now().toString(36) + Math.random().toString(36).slice(2, 8);
  const started = await m.authorize(inputs, {});
  if (!started) throw new Error("插件没有返回登录信息");
  const rec = { flowID, provider: p.key, done: false, ok: false, auth: null, error: null };
  const done = (v) => {
    rec.done = true;
    if (v && v.type === "failed") {
      rec.ok = false;
      rec.error = String(v.error || "登录失败");
    } else if (!v) {
      rec.ok = false;
      rec.error = "登录被取消";
    } else {
      rec.ok = true;
      rec.auth = authOf(v, p);
    }
  };
  if (typeof started.callback === "function") {
    Promise.resolve(started.callback()).then(done, (e) => {
      rec.done = true;
      rec.ok = false;
      rec.error = String((e && e.message) || e);
    });
  } else {
    done(started);
  }
  flows.set(flowID, rec);
  return {
    flowID,
    url: String(started.url || ""),
    instructions: String(started.instructions || ""),
    method: String(started.method || "auto"),
    userCode: String(started.user_code || ""),
    verificationUri: String(started.verification_uri || ""),
  };
}

function loginPoll(msg) {
  const rec = flows.get(String(msg.flow || ""));
  if (!rec) return { status: "missing" };
  if (!rec.done) return { status: "pending" };
  if (rec.ok) return { status: "done", auth: rec.auth, provider: rec.provider };
  return { status: "error", error: rec.error || "登录失败" };
}

async function tokenImport(msg) {
  const p = find(msg);
  const inputs = msg.inputs && typeof msg.inputs === "object" ? msg.inputs : {};
  const key = String(inputs.key || "").trim();
  if (!key) throw new Error("请填写 API Key");
  const auth = { type: "api", key };
  if (inputs.site) auth.metadata = { site: String(inputs.site) };
  return { auth: authOf(auth, p) };
}

async function usage(msg) {
  const p = find(msg);
  const auth = msg.auth;
  const fn = p.authObj.usage;
  if (typeof fn !== "function") return { card: null };
  const getAuth = async () => auth;
  const card = await fn(getAuth, { id: p.providerID, models: p.models });
  return { card: card === undefined ? null : card };
}

async function checkin(msg) {
  const p = find(msg);
  if (typeof p.authObj.checkin !== "function") throw new Error("该插件不支持签到");
  const getAuth = async () => msg.auth;
  const r = await p.authObj.checkin(getAuth);
  return { result: r === undefined ? null : r };
}

async function doRequest(msg) {
  const p = find(msg);
  const auth = msg.auth;
  if (!auth) throw new Error("账号未登录");
  const loader = p.authObj.loader;
  if (typeof loader !== "function") throw new Error("该插件不支持转发请求（缺少 auth.loader）");
  const getAuth = async () => auth;
  const loaded = (await loader(getAuth, { id: p.providerID, models: p.models })) || {};
  const fetchFn = typeof loaded.fetch === "function" ? loaded.fetch : globalThis.fetch;
  let base = typeof loaded.baseURL === "string" ? loaded.baseURL.trim() : "";
  if (!base) {
    try {
      const cfg = {};
      if (typeof p.plugin.config === "function") await p.plugin.config(cfg);
      const api = cfg?.provider?.[p.providerID]?.models?.[msg.model]?.provider?.api;
      if (typeof api === "string") base = api.trim();
    } catch (e) {
      console.error("[rg-pw] base url " + String(e));
    }
  }
  if (!base) throw new Error("无法确定上游地址");
  base = base.replace(/\/+$/, "");
  const url = /\/v1$/.test(base) ? base + "/messages" : base + "/v1/messages";
  const body = msg.body;
  const stream = msg.stream === true;
  const payload = { ...body, model: msg.model };
  if (stream) payload.stream = true;
  const res = await fetchFn(url, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      accept: stream ? "text/event-stream" : "application/json",
      "anthropic-version": "2023-06-01",
    },
    body: JSON.stringify(payload),
  });
  const rid = msg.id;
  if (!stream) {
    const text = await res.text();
    return { status: res.status, text };
  }
  if (!res.ok || !res.body) {
    const text = await res.text().catch(() => "");
    const err = new Error("HTTP " + res.status + ": " + String(text || "").slice(0, 400));
    err.httpStatus = res.status;
    throw err;
  }
  write({ id: rid, event: "head", status: res.status });
  for await (const chunk of res.body) {
    write({ id: rid, event: "chunk", b64: Buffer.from(chunk).toString("base64") });
  }
  write({ id: rid, event: "end" });
  return null;
}

write({ id: 0, op: "ready", providers: catalog(), load_errors: loadErrors });

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
for await (const line of rl) {
  if (!line.trim()) continue;
  let msg;
  try {
    msg = JSON.parse(line);
  } catch (e) {
    continue;
  }
  try {
    if (msg.op === "list") {
      write({ id: msg.id, ok: true, providers: catalog() });
    } else if (msg.op === "login_start") {
      write({ id: msg.id, ok: true, ...(await loginStart(msg)) });
    } else if (msg.op === "login_poll") {
      write({ id: msg.id, ok: true, ...loginPoll(msg) });
    } else if (msg.op === "login_cancel") {
      flows.delete(String(msg.flow || ""));
      write({ id: msg.id, ok: true });
    } else if (msg.op === "token") {
      write({ id: msg.id, ok: true, ...(await tokenImport(msg)) });
    } else if (msg.op === "usage") {
      write({ id: msg.id, ok: true, ...(await usage(msg)) });
    } else if (msg.op === "checkin") {
      write({ id: msg.id, ok: true, ...(await checkin(msg)) });
    } else if (msg.op === "request") {
      const m = msg;
      doRequest(m).then(
        (r) => {
          if (r) write({ id: m.id, ok: true, ...r });
        },
        (e) => {
          const out = { id: m.id, ok: false, error: String((e && e.message) || e) };
          if (e && e.httpStatus) out.httpStatus = e.httpStatus;
          write(out);
          if (m.stream) write({ id: m.id, event: "end" });
        }
      );
    } else if (msg.op === "end") {
      write({ id: msg.id, ok: true });
      process.exit(0);
    } else {
      write({ id: msg.id, ok: true });
    }
  } catch (e) {
    const err = String((e && e.message) || e);
    write({ id: msg.id, ok: false, error: err });
  }
}
