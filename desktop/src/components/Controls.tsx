import React from 'react';

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
}: {
  options: { value: T; label: string }[];
  value: T;
  onChange: (v: T) => void;
}) {
  return (
    <div className="inline-flex rounded-[9px] bg-black/[0.06] p-[2.5px] dark:bg-white/[0.09]">
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            onClick={() => onChange(opt.value)}
            className={`h-[26px] whitespace-nowrap rounded-[7px] px-2.5 text-[12px] transition ${
              active
                ? 'bg-white font-semibold text-[#1D1D1F] shadow-[0_1px_3px_rgba(0,0,0,0.12)] dark:bg-[#3A3A3C] dark:text-white'
                : 'font-medium text-[#6E6E73] hover:text-[#1D1D1F] dark:text-[#AEAEB2] dark:hover:text-white'
            }`}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}

export function AppleSwitch({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label || 'toggle'}
      onClick={() => onChange(!checked)}
      className={`relative h-[24px] w-[42px] shrink-0 rounded-full transition-colors duration-200 ${
        checked ? 'bg-[#34C759] dark:bg-[#30D158]' : 'bg-black/[0.16] dark:bg-white/[0.22]'
      }`}
    >
      <span
        className={`absolute left-[2px] top-[2px] h-[20px] w-[20px] rounded-full bg-white shadow-[0_2px_5px_rgba(0,0,0,0.22)] transition-transform duration-200 ${
          checked ? 'translate-x-[18px]' : 'translate-x-0'
        }`}
      />
    </button>
  );
}

export function AppleCheckbox({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
}) {
  return (
    <label className="inline-flex cursor-pointer select-none items-center gap-1.5 whitespace-nowrap text-[12px] font-medium text-[#515154] dark:text-[#AEAEB2]">
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        className="sr-only"
      />
      <span
        className={`grid h-4 w-4 place-items-center rounded-[5px] border transition ${
          checked
            ? 'border-[#007AFF] bg-[#007AFF] text-white dark:border-[#0A84FF] dark:bg-[#0A84FF]'
            : 'border-black/20 bg-white dark:border-white/20 dark:bg-[#2C2C2E]'
        }`}
      >
        {checked && (
          <svg viewBox="0 0 12 12" className="h-2.5 w-2.5 fill-none stroke-current stroke-[2.2]">
            <path d="M2.5 6.2 5 8.7 9.5 3.5" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        )}
      </span>
      <span>{label}</span>
    </label>
  );
}

export function Pill({
  tone = 'neutral',
  children,
}: {
  tone?: 'neutral' | 'ok' | 'warn' | 'bad' | 'info' | 'purple';
  children: React.ReactNode;
}) {
  const styles: Record<string, string> = {
    neutral: 'bg-black/[0.06] text-[#515154] dark:bg-white/[0.1] dark:text-[#AEAEB2]',
    ok: 'bg-[#34C759]/[0.14] text-[#1F9D3A] dark:bg-[#30D158]/[0.18] dark:text-[#30D158]',
    warn: 'bg-[#FF9500]/[0.14] text-[#C77700] dark:bg-[#FF9F0A]/[0.18] dark:text-[#FF9F0A]',
    bad: 'bg-[#FF3B30]/[0.12] text-[#D92D20] dark:bg-[#FF453A]/[0.18] dark:text-[#FF453A]',
    info: 'bg-[#007AFF]/[0.12] text-[#007AFF] dark:bg-[#0A84FF]/20 dark:text-[#0A84FF]',
    purple: 'bg-[#AF52DE]/[0.12] text-[#6E40C9] dark:bg-[#BF5AF2]/[0.18] dark:text-[#BF5AF2]',
  };
  return (
    <span
      className={`inline-flex h-[21px] items-center gap-1 whitespace-nowrap rounded-full px-2.5 text-[11.5px] font-medium ${styles[tone]}`}
    >
      {children}
    </span>
  );
}

export function EmptyState({ title, desc }: { title: string; desc: string }) {
  return (
    <div className="flex flex-col items-center justify-center gap-1 px-4 py-10 text-center">
      <b className="text-[13px] font-semibold text-[#515154] dark:text-[#AEAEB2]">{title}</b>
      <span className="text-[12px] text-[#86868B]">{desc}</span>
    </div>
  );
}

export function KvRow({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-3 border-b border-black/[0.055] py-2 text-[12.5px] last:border-b-0 dark:border-white/[0.06]">
      <span className="shrink-0 text-[#86868B]">{label}</span>
      <span className="min-w-0 text-right text-[#1D1D1F] dark:text-[#F5F5F7]">{value}</span>
    </div>
  );
}
