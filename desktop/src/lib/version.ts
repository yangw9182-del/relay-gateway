// 版本号的唯一来源：构建时由 vite define 从 desktop/package.json 注入。
// 面板里所有显示版本的位置都用这里，避免各处硬编码导致升级后仍显示旧版本。
export const APP_VERSION: string =
  typeof __APP_VERSION__ === 'string' ? __APP_VERSION__ : '0.0.0';

/** 展示用：带 v 前缀，如 v0.2.3 */
export const APP_VERSION_LABEL = `v${APP_VERSION}`;
