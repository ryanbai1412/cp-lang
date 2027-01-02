'use client';

import { cn } from '@/lib/utils';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from './select';

type Props = {
  options: readonly { value: string; label: string }[];
  className?: string;
  name?: string;
  'aria-label': string;
  'aria-describedby'?: string;
} & (
  | { value: string; onChange: (value: string) => void; defaultValue?: never }
  | { defaultValue: string; value?: never; onChange?: never }
);

export function ChoiceSelect({ options, value, defaultValue, onChange, className, name, ...aria }: Props) {
  return (
    <Select name={name} value={value} defaultValue={defaultValue} onValueChange={onChange}>
      <SelectTrigger size="sm" className={cn('min-w-0 [&_[data-slot=select-value]]:truncate', className)} {...aria}>
        <SelectValue />
      </SelectTrigger>
      <SelectContent position="popper" className="max-w-[94vw]">
        {options.map(o => <SelectItem key={o.value} value={o.value} className="break-all">{o.label}</SelectItem>)}
      </SelectContent>
    </Select>
  );
}
