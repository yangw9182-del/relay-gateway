import { useMemo, useState } from 'react';
import { fmtInt } from '../lib/format';
import type { CallItem } from '../types';
import { SegmentedControl } from '../components/Controls';
import { CallsTable } from './Overview';

export function LogsPage({ calls }: { calls: CallItem[] }) {
  const [filter, setFilter] = useState<'all' | 'ok' | 'fail'>('all');

  const rows = useMemo(() => {
    if (filter === 'ok') return calls.filter((c) => c.ok);
    if (filter === 'fail') return calls.filter((c) => !c.ok);
    return calls;
  }, [calls, filter]);

  return (
    <div className="space-y-3.5">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight">调用记录</h1>
          <p className="text-[12px] text-[#86868B]">当前筛选 {fmtInt(rows.length)} 条请求流水</p>
        </div>
        <div className="flex-1" />
        <SegmentedControl
          value={filter}
          onChange={setFilter}
          options={[
            { value: 'all', label: '全部' },
            { value: 'ok', label: '成功' },
            { value: 'fail', label: '失败' },
          ]}
        />
      </div>

      <div className="apple-card overflow-hidden">
        <div className="max-h-[calc(100vh-195px)] overflow-auto">
          <CallsTable rows={rows} />
        </div>
      </div>
    </div>
  );
}
