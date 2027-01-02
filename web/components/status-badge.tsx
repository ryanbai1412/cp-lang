import { Badge } from '@/components/ui/badge';

export type Status = 'runs' | 'checks' | 'spec' | 'rejects';

const variants = { checks: 'secondary', spec: 'outline', rejects: 'destructive' } as const;
const labels = { checks: 'checks', spec: '0.3 spec', rejects: 'error on purpose' };
const titles = {
  checks: 'Passes the type checker; the compiler does not run it yet',
  spec: 'Written to the 0.3 spec; the compiler does not accept it yet',
  rejects: 'A mistake on purpose: run it to see the error or trap, then fix it',
};

// Every gated example runs, so only the exceptions get a badge.
export function StatusBadge({ status }: { status: Status }) {
  if (status === 'runs') return null;
  return (
    <Badge variant={variants[status]} title={titles[status]} className="font-mono text-[11px]">
      {labels[status]}
    </Badge>
  );
}
