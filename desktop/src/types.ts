export type ViewKey =
  | 'overview'
  | 'groups'
  | 'accounts'
  | 'subscriptions'
  | 'clients'
  | 'models'
  | 'logs'
  | 'callhistory'
  | 'pool'
  | 'checkin'
  | 'ecosystem'
  | 'plugins'
  | 'settings';

export interface GatewayInfo {
  baseUrl: string;
  entryKey: string;
  version: string;
  listen: string;
  configPath: string;
}

export interface CallItem {
  /**
   * SQLite `call_history` 的 AUTOINCREMENT 主键，**只有 `/api/calls/history`
   * （持久化源）带这个字段**；`/api/calls`（内存实时窗口）没有，故为可选。
   * 表格拿它当行身份（展开/已复制），比「数组下标」稳定 —— 见 CallsTable 注释。
   */
  id?: number;
  ts: number;
  gid: string;
  model: string;
  account: string;
  stream: boolean;
  ms: number;
  ok: boolean;
  note: string;
  protocol?: string;
  req_model?: string;
  real_model?: string;
  status?: number;
  ttft_ms?: number;
  prompt_tokens?: number;
  completion_tokens?: number;
  cached_tokens?: number;
  client_key?: string;
  proxy?: string;
  attempt?: number;
  err_kind?: string;
  /** 商家（由 base_url 主机名派生） */
  provider?: string;
  /** 单次估算成本（USD） */
  cost_usd?: number;
}

export interface RouteItem {
  model: string;
  attempts: number;
  ok: number;
  last_gid?: string;
  last_ts?: number;
  primary_attempts?: number;
  primary_ok?: number;
  other_attempts?: number;
  other_ok?: number;
  ttft_avg_ms?: number;
}

export interface SelftestResult {
  ok: boolean;
  status: number;
  ms: number;
  ts?: number;
  model: string;
  gid?: string | null;
  account?: string | null;
  reply?: string;
}

export interface StatsResponse {
  ts: number;
  boot_ts: number;
  uptime_ms: number;
  engine: string;
  req: {
    ok: number;
    fail: number;
    last_client_ts: number;
  };
  totals: {
    groups: number;
    groups_enabled: number;
    groups_alive: number;
    accounts: number;
    models: number;
  };
  settings: {
    balance_pool: string;
    balance_mode?: 'model' | 'global' | string;
    proxy_scope: string;
    pool_cn_target?: number;
    wildcard_fallback: boolean;
    privacy_masking?: boolean;
    entry_key_set: boolean;
    listen: string;
    hms_ip_mode?: string | null;
  };
  masking?: {
    enabled: boolean;
    masked_requests: number;
    masked_items: number;
    fingerprint?: { key: string; desc: string }[];
  };
  rescue?: {
    checkin_auto?: CheckinAutoConfig;
  };
  pool: {
    total: number;
    alive: number;
    cn: number;
    foreign: number;
    last_refresh?: number;
    last_verify?: number;
    countries?: { code: string; n: number }[];
  };
  checkin: {
    sites: number;
    state_sites?: number;
    running: boolean;
    degraded?: boolean;
    ok_today: number;
    failing: number;
    today_in: number;
    ran_today: number;
  };
  routes: RouteItem[];
  calls: CallItem[];
  selftest?: SelftestResult | null;
}

export interface SeriesBucket {
  ts: number;
  ok: number;
  fail: number;
}

export interface GroupRow {
  id: string;
  name?: string;
  path?: string;
  tier?: string;
  enabled: boolean;
  use_proxy: boolean;
  accounts: number;
  alive: number;
  cooled: number;
  ok: number;
  fail: number;
  /** 账号级节流（组配置 extra.pace_acct） */
  pace_acct?: boolean;
  /** 共享池发车槽（组配置 extra.pool_shared） */
  pool_shared?: boolean;
  /** 该组声明了免费模型（`:free` 尾巴） */
  free?: boolean;
}

export interface AccountDetail {
  idx: number;
  name: string;
  enabled: boolean;
  direct: boolean;
  models: string[];
  key_tail: string;
  inflight: number;
  ok: number;
  fail: number;
  health: number;
  cool_left_s: number;
  last_ms?: number;
  bound_proxy?: string;
  models_blocked?: string[];
}

export interface GroupDetail {
  id: string;
  name?: string;
  path?: string;
  chat_url?: string;
  models_url?: string;
  enabled: boolean;
  tier?: string;
  weight?: number;
  speed?: number;
  use_proxy: boolean;
  ip_mode?: string;
  daily_tokens?: number;
  daily_used?: number;
  balance_mode?: string;
  default?: string;
  note?: string;
  models: string[];
  rewrite: Record<string, string>;
  /** 调度特性（只读） */
  pace_acct?: boolean;
  pool_shared?: boolean;
  max_inflight?: number;
  max_group_inflight?: number;
  free?: boolean;
  accounts: AccountDetail[];
}

export interface ModelRow {
  key: string;
  model: string;
  accounts_alive: number;
  spellings?: string[];
  exposed?: boolean;
}

export interface ProxySample {
  url: string;
  scheme?: string;
  country?: string;
  region?: string;
  latency_ms?: number;
  fail_streak: number;
  source?: string;
}

export interface ProxyBlocked {
  url: string;
  country?: string;
  fail_streak: number;
  bad_until: number;
}

export interface ProxyStateResponse {
  scope: string;
  schemes?: { http: number; socks: number };
  stats: StatsResponse['pool'];
  blocked: ProxyBlocked[];
  samples: ProxySample[];
}

export interface AccountPoolRow {
  gid: string;
  group_name: string;
  tier: string;
  group_enabled: boolean;
  use_proxy: boolean;
  name: string;
  enabled: boolean;
  direct: boolean;
  key_tail: string;
  models_count: number;
  ok: number;
  fail: number;
  inflight: number;
  health: number;
  cool_left_s: number;
  last_ms: number;
  bound_proxy: string;
}

export interface MatrixRow {
  gid: string;
  site: string;
  model: string;
  ok: number;
  fail: number;
  rate: number;
}

export interface TrendPoint {
  hour: number;
  ts: number;
  tokens: number;
  reqs: number;
}

export interface TokenTrendResponse {
  ok: boolean;
  win: number;
  series: TrendPoint[];
  total_tokens: number;
  total_reqs: number;
  max_tokens: number;
  avg_tps: number;
}

export interface CheckinAutoConfig {
  rescue: boolean;
  register: boolean;
  register_per_day: number;
  renew_keys: boolean;
  renew_per_day: number;
}

export interface BgJobState {
  state: 'idle' | 'running' | 'done' | string;
  target?: string | null;
  started: number;
  finished: number;
  ok?: boolean | null;
  output: string;
}

export interface CheckinRecord {
  name: string;
  ok: boolean;
  message?: string;
  today_in: number;
  ts: number;
  last_run?: string;
  balance?: number | null;
  est_tokens?: number;
  need_manual?: boolean;
}

export interface CheckinStatusResponse {
  sites: number;
  state_sites: number;
  ok_today: number;
  today_in: number;
  failing: number;
  running: boolean;
  normal_balance?: number;
  big_balance?: number;
  normal_tokens?: number;
  big_tokens?: number;
  big_count?: number;
  recent: CheckinRecord[];
}

export interface CheckinDist {
  done: number;
  todo: number;
  skip: number;
  fail: number;
}

/** `/api/checkin/sites` 响应；`dist` 只在 offset==0 时给出（全量 2.8 万站分布） */
export interface CheckinSitesResponse {
  total: number;
  offset: number;
  limit: number;
  returned: number;
  filter: string;
  dist?: CheckinDist | null;
  data: CheckinSiteRow[];
}

export interface CheckinSiteRow {
  name: string;
  base_url?: string;
  type: string;
  accounts: number;
  skip: boolean;
  done_today: boolean;
  ok?: boolean;
  msg?: string;
  today_in?: number;
  balance?: number | null;
  est_tokens?: number;
  last_run?: string;
  need_manual?: boolean;
  /** 人机验证窗口结束日（YYYY-MM-DD），空串表示不在窗口内 */
  human_until?: string;
  cool_left_s: number;
}

export interface ManualCheckinRow {
  name: string;
  login_page?: string;
  base_url?: string;
  username?: string;
  password?: string;
  reason?: string;
}

export interface CapsStateResponse {
  dir?: string;
  exists: boolean;
  snapshots: number;
  ttl_secs: number;
  hot: { model: string; needs_probe?: boolean }[];
}

export interface SubAccountView {
  id: string;
  label: string;
  enabled: boolean;
  user_id?: string | null;
  project_id?: string | null;
  has_refresh: boolean;
  expires_at?: number | null;
  ok_count: number;
  fail_count: number;
  cooldown_until: number;
  last_error?: string | null;
  token_tail: string;
  tags?: string[];
}

export interface SubProviderView {
  id: string;
  name: string;
  prefix: string;
  description: string;
  enabled: boolean;
  account_count: number;
  active_count: number;
  base_url_override?: string | null;
  supports_browser_oauth: boolean;
  supports_device_code: boolean;
  supports_local_import: boolean;
  models: string[];
  accounts: SubAccountView[];
}

export interface SubsListResponse {
  any_enabled: boolean;
  active_pools: number;
  total_accounts: number;
  providers: SubProviderView[];
}

export interface LoginFlowStatus {
  flow_id: string;
  provider: string;
  mode: string;
  status: string;
  auth_url?: string | null;
  user_code?: string | null;
  verification_uri?: string | null;
  error?: string | null;
  account_label?: string | null;
}

export interface ClientInfo {
  id: string;
  name: string;
  protocol: string;
  config_path: string;
  installed: boolean;
  status: 'connected' | 'disconnected' | 'drift' | 'not_installed';
  can_auto_wire: boolean;
  subkey_tail?: string | null;
  base_url: string;
  note: string;
}

export interface ClientsListResponse {
  gateway_base: string;
  connected: number;
  clients: ClientInfo[];
}
