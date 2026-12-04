//! gw-core：无 IO 的纯逻辑层。
//!
//! 这一层只知道"模型名怎么归一"、"错误怎么分类"、"配置是什么形状"，
//! 不碰网络、不碰磁盘、不起线程，因此可以被单测完整覆盖，也方便被上层任意复用。

pub mod config;
pub mod error;
pub mod fingerprint;
pub mod model;

pub use error::ErrKind;
