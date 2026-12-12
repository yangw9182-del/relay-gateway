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
      bodyClass="p-4 pt-2"
      actions={
        <CopyChip
          text={curlSnippet}
          label="cURL 示例"
          copied={copiedKey === 'curl'}
          onCopy={(t, l) => copyItem('curl', t, l)}
          className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
        >
          复制 cURL
        </CopyChip>
      }
    >
      <KvRow label="API Base URL" value={<code className="font-mono text-[12px] font-semibold">{baseEndpoint}</code>} />
      <KvRow label="内核架构" value="Rust · axum + reqwest" />
      <KvRow label="启动时间" value={<span className="font-mono">{fmtClock(stats?.boot_ts)}</span>} />
      <KvRow
        label="快捷维护"
        value={
          <ArmButton
            label="重置冷却状态"
            armedLabel="确认重置"
            icon={
              <span className="inline-flex items-center gap-1 text-[12px] font-medium text-sky-500 hover:underline">
                <Shield size={12} />
                重置冷却状态
              </span>
            }
            onConfirm={() => onAction('recheck')}
            className="inline-flex items-center rounded"
          />
        }
      />
    </ModuleShell>
  );
}
