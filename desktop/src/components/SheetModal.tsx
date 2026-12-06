import { useEffect, useState } from 'react';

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

  useEffect(() => {
    if (!config) return;
    const init: Record<string, string> = {};
    for (const f of config.fields || []) {
      init[f.id] = f.value || '';
    }
    setVals(init);
    setBusy(false);
  }, [config]);

  useEffect(() => {
    if (!config) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [config, onClose]);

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

  return (
    <div
      className="fixed inset-0 z-[80] grid place-items-center bg-black/35 p-4 backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        className="apple-glass w-full max-w-[400px] rounded-2xl p-5"
        onClick={(e) => e.stopPropagation()}
      >
        <h3 className="text-[15.5px] font-semibold text-[#1D1D1F] dark:text-[#F5F5F7]">
          {config.title}
        </h3>
        {config.desc && (
          <p className="mt-1.5 text-[12.5px] leading-relaxed text-[#515154] dark:text-[#AEAEB2]">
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
                autoFocus={idx === 0}
                type={f.type || 'text'}
                value={vals[f.id] ?? ''}
                onChange={(e) => setVals((prev) => ({ ...prev, [f.id]: e.target.value }))}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    void submit();
                  }
                }}
                placeholder={f.placeholder || ''}
                className="h-8 w-full rounded-[9px] border border-black/[0.1] bg-black/[0.03] px-3 font-mono text-[12.5px] text-[#1D1D1F] outline-none focus:border-[#007AFF] focus:bg-white focus:ring-2 focus:ring-[#007AFF]/20 dark:border-white/[0.12] dark:bg-white/[0.06] dark:text-[#F5F5F7] dark:focus:border-[#0A84FF] dark:focus:bg-[#2C2C2E]"
              />
            </div>
          ))}
        </div>

        <div className="mt-5 flex justify-end gap-2">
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
