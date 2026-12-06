export type ViewKey =
  | 'overview'
  | 'groups'
  | 'models'
  | 'logs'
  | 'pool'
  | 'checkin'
  | 'settings';

export interface GatewayInfo {
  baseUrl: string;
  entryKey: string;
  version: string;
  listen: string;
  configPath: string;
}

export interface CallItem {
  ts: number;
  gid: string;
  model: string;
  account: string;
  stream: boolean;
  ms: number;
  ok: boolean;
  note: string;
}

export interface RouteItem {
  model: string;
  attempts: number;
  ok: number;
  last_gid?: string;
  last_ts?: number;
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
    proxy_scope: string;
    wildcard_fallback: boolean;
    entry_key_set: boolean;
    listen: string;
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
  default?: string;
  note?: string;
  models: string[];
  rewrite: Record<string, string>;
  accounts: AccountDetail[];
}

export interface ModelRow {
  key: string;
  model: string;
  accounts_alive: number;
  spellings?: string[];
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
  stats: StatsResponse['pool'];
  blocked: ProxyBlocked[];
  samples: ProxySample[];
}

export interface CheckinRecord {
  name: string;
  ok: boolean;
  message?: string;
  today_in: number;
  ts: number;
}

export interface CheckinStatusResponse {
  sites: number;
  state_sites: number;
  ok_today: number;
  today_in: number;
  failing: number;
  running: boolean;
  recent: CheckinRecord[];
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
