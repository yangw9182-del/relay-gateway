import { useEffect, useRef, useState } from 'react';
import { useModalFocus } from '../lib/modal-focus';

export interface SheetField {
  id: string;
  label: string;
  value?: string;
  placeholder?: string;
  type?: string;
}

export interface SheetConfig {
  title: string;
  desc?: string;
  fields?: SheetField[];
  okText?: string;
  danger?: boolean;
  verifyText?: string;
  onVerify?: (values: Record<string, string>) => Promise<{ ok: boolean; msg: string }>;
  onConfirm: (values: Record<string, string>) => void | Promise<void>;
}

export function SheetModal({
  config,
  onClose,
}: {
  config: SheetConfig | null;
  onClose: () => void;
}) {
  const [vals, setVals] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [verifying, setVerifying] = useState(false);
  const [verifyMsg, setVerifyMsg] = useState<{ ok: boolean; msg: string } | null>(null);

  useEffect(() => {
    if (!config) return;
    const init: Record<string, string> = {};
    for (const f of config.fields || []) {
      init[f.id] = f.value || '';
    }
    setVals(init);
    setBusy(false);
    setVerifying(false);
    setVerifyMsg(null);
  }, [config]);

  /* §4.132：Esc / Tab 循环 / 归还焦点统一收进 useModalFocus。
     原来是手写一份 Esc 监听、没有焦点陷阱 —— 打开后 Tab 会穿到遮罩底下。 */
  const panelRef = useRef<HTMLDivElement | null>(null);
  useModalFocus(panelRef, onClose, !!config);

  if (!config) return null;

  const submit = async () => {
    setBusy(true);
    try {
      await config.onConfirm(vals);
      onClose();
    } finally {
      setBusy(false);
    }
  };

  const runVerify = async () => {
    if (!config.onVerify) return;
    setVerifying(true);
    setVerifyMsg(null);
    try {
      const res = await config.onVerify(vals);
      setVerifyMsg(res);
    } catch (e: any) {
      setVerifyMsg({ ok: false, msg: e?.message || '验证请求失败' });
    } finally {
      setVerifying(false);
    }
  };

  return (
    <div
      /* §4.132：遮罩补 rg-veil（160ms 压暗），与三个导入弹层统一；面板本就有 sheetIn。 */
      className="rg-veil fixed inset-0 z-[80] grid place-items-center bg-black/35 p-4 backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        ref={panelRef}
        tabIndex={-1}
        /* §4.130：补对话框语义，标题即 aria-labelledby 目标（h3 在下面）。 */
        role="dialog"
        aria-modal="true"
        aria-labelledby="rg-sheet-title"
        className="apple-glass w-full max-w-[420px] rounded-2xl p-5 outline-none [animation:sheetIn_220ms_cubic-bezier(0.33,1,0.68,1)]"
        onClick={(e) => e.stopPropagation()}
      >
        <h2 id="rg-sheet-title" className="text-[15.5px] font-semibold text-ink">
          {config.title}
        </h2>
        {config.desc && (
          <p className="mt-1.5 text-[12.5px] leading-relaxed text-muted">
            {config.desc}
          </p>
        )}

        <div className="mt-3.5 space-y-3">
          {(config.fields || []).map((f, idx) => (
            <div key={f.id}>
              <label className="mb-1 block text-[11.5px] font-medium text-[#86868B]">
                {f.label}
              </label>
              <input
                aria-label={f.label}
                autoFocus={idx === 0}
                type={f.type || 'text'}
                value={vals[f.id] ?? ''}
                onChange={(e) => {
                  setVals((prev) => ({ ...prev, [f.id]: e.target.value }));
                  if (verifyMsg) setVerifyMsg(null);
                }}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    void submit();
                  }
                }}
                placeholder={f.placeholder || ''}
                className="h-8 w-full rounded-[10px] border border-hairline bg-elevated/80 px-3 font-mono text-[12.5px] text-ink outline-none focus:border-sky-500 focus:bg-surface focus:ring-2 focus:ring-sky-500/20"
              />
            </div>
          ))}
        </div>

        {verifyMsg && (
          <div
            className={`mt-3 rounded-lg border px-2.5 py-1.5 text-[11.5px] ${
              verifyMsg.ok
                ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400'
                : 'border-rose-500/30 bg-rose-500/10 text-rose-500'
            }`}
          >
            {verifyMsg.msg}
          </div>
        )}

        <div className="mt-5 flex items-center justify-end gap-2">
          {config.onVerify && (
            <button
              type="button"
              className="btn-apple-secondary mr-auto"
              onClick={() => void runVerify()}
              disabled={verifying || busy}
            >
              {verifying ? '验证中…' : config.verifyText || '验证有效性'}
            </button>
          )}
          <button type="button" className="btn-apple-secondary" onClick={onClose} disabled={busy}>
            取消
          </button>
          <button
            type="button"
            className={config.danger ? 'btn-apple-danger' : 'btn-apple-primary'}
            onClick={() => void submit()}
            disabled={busy}
          >
            {busy ? '处理中…' : config.okText || '确定'}
          </button>
        </div>
      </div>
    </div>
  );
}
