//! gw-runtime：有 IO 的一层。
//!
//! 负责把 `gw-core` 的纯逻辑接到真实世界上：读配置、挑账号、发 HTTP、
//! 管代理、跑签到。所有副作用都收敛在这里，`gw-api` 只做协议适配。

pub mod affinity;
pub mod base64fix;
pub mod bodycap;
pub mod bodyhas;
pub mod bodyroom;
pub mod bun_host;
pub mod caps;
pub mod checkin;
pub mod checkin_engine;
pub mod cli_bridge;
pub mod compact;
pub mod compactguard;
pub mod extra_providers;
pub mod farreset;
pub mod harness_sanitize;
pub mod local_proxy;
pub mod memprof;
pub mod pace;
pub mod picker;
pub mod plugin_market;
pub mod probe;
pub mod proxy;
pub mod provider_host;
pub mod random_checkin;
pub mod registry;
pub mod state;
pub mod sub_checkin;
pub mod subscriptions;
pub mod trae_auth;
pub mod upstream;
pub mod workbuddy;

pub use registry::{Registry, Snapshot};
pub use state::State;
