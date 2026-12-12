import { useCallback, useEffect, useState } from 'react';
import { getMotion, saveMotion, subscribeMotion, type MotionConfig } from './motion';

/**
 * 全局动效偏好：读一次、订阅变化、提供整体替换入口。
 * 设置页与首页共用同一份状态，改完立刻同步（不用刷新）。
 */
export function useMotion(): [MotionConfig, (next: MotionConfig) => void] {
  const [cfg, setCfg] = useState<MotionConfig>(() => getMotion());

  useEffect(() => {
    // 挂载时再取一次：App 初始化可能已经写过属性
    setCfg(getMotion());
    return subscribeMotion(() => setCfg(getMotion()));
  }, []);

  const update = useCallback((next: MotionConfig) => {
    saveMotion(next);
    setCfg(next);
  }, []);

  return [cfg, update];
}
