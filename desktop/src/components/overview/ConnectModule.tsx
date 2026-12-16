import { Shield } from 'lucide-react';
import { fmtClock } from '../../lib/format';
import { getEntryKey } from '../../lib/api';
import { KvRow } from '../Controls';
import { ArmButton } from '../Interactions';
import { ModuleShell, CopyChip } from './ModuleShell';
import type { OverviewCtx } from './shared';

/** ⑧ 客户端接入凭证 */
export function ConnectModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, listen, onAction, copiedKey, copyItem } = ctx;
  const baseEndpoint = `http://${listen || '127.0.0.1:8788'}/v1`;
  const entryKey = getEntryKey();
  const curlSnippet = `curl ${baseEndpoint}/chat/completions \\
  -H "Content-Type: application/json" \\
  ${entryKey ? `-H "Authorization: Bearer ${entryKey}" \\\n  ` : ''}-d '{"model":"glm-flash","messages":[{"role":"user","content":"hi"}]}'`;

  return (
    <ModuleShell
      title="客户端接入凭证"
      sub="适用于 Cherry Studio / Cursor / OpenAI SDK"
      /* §4.220：`p-4 pt-2` → `px-3 pt-2 pb-3`。上边 8 是刻意的（二维码
         要紧贴卡头，不然后面 cURL 那行会被顶下去），保留；左右 16→12、
         下 16→12 与首页其余卡统一，左缘才能对齐。 */
      bodyClass="px-3 pt-2 pb-3"
      actions={
        <CopyChip
          text={curlSnippet}
          label="cURL 示例"
          copied={copiedKey === 'curl'}
          onCopy={(t, l) => copyItem('curl', t, l)}
          className="btn-apple-secondary rg-hit24 px-2.5 py-1 rg-t-md"
        >
          复制 cURL
        </CopyChip>
      }
    >
      {/* §4.176：卡被拖到 minW（4 列 = 189px 卡宽）时这一行只剩 63px 给 URL，
          http://127.0.0.1:8788/v1（139px）被截掉 76px，只剩协议头。
          两件事一起做：label 从「API Base URL」(80px) 收到「API 地址」(48px)，
          并且窄卡（容器 ≤240px）下这一行改竖排，URL 独占整行 165px 放得下。
          宽卡（>=287px 容器）保持原来的左右两栏，视觉不变。 */}
      <KvRow
        className="rg-kv-url"
        label="API 地址"
        value={
          /* `block min-w-0 truncate`：这段 URL 比卡片宽度稳定地长一点点（420px 卡里越界 79px），
             省略号 + hover title 比把卡片顶破要好。 */
          <code className="block min-w-0 truncate font-mono rg-t-md font-semibold" title={baseEndpoint}>
            {baseEndpoint}
          </code>
        }
      />
      <KvRow label="内核架构" value="Rust · axum + reqwest" />
      <KvRow label="启动时间" value={<span className="font-mono">{fmtClock(stats?.boot_ts)}</span>} />
      <KvRow
        label="快捷维护"
        value={
          <ArmButton
            label="重置冷却状态"
            armedLabel="确认重置"
            icon={
              <span className="inline-flex items-center gap-1 rg-t-md font-medium text-sky-500 underline decoration-transparent transition-colors duration-150 hover:decoration-current">
                <Shield size={12} />
                重置冷却状态
              </span>
            }
            onConfirm={() => onAction('recheck')}
            /* §4.215：这个武装确认按钮的内容（14.5px 高的一行图标 + 文字）只有
               15.8px，"重置冷却状态" 又在 KvRow 右侧、上下是对称留白，属于最容易
               点偏的控件之一。`rg-hit24` 把命中区纵向撑到 24px，视觉不变。 */
            className="rg-hit24 inline-flex items-center rounded"
          />
        }
      />
    </ModuleShell>
  );
}
