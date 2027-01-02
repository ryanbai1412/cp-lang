'use client';

import { useSyncExternalStore } from 'react';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from './select';

const nativePicker = '(pointer: coarse), (width < 40rem)';
function subscribe(notify: () => void) {
  const media = matchMedia(nativePicker);
  media.addEventListener('change', notify);
  return () => media.removeEventListener('change', notify);
}

export function ChoiceSelect({ options, value, onChange, ...aria }: {
  options: readonly { value: string; label: string }[];
  value: string;
  onChange: (value: string) => void;
  'aria-label': string;
  'aria-describedby'?: string;
}) {
  const native = useSyncExternalStore(subscribe, () => matchMedia(nativePicker).matches, () => true);
  if (native) return (
    <select {...aria} value={value} onChange={e => onChange(e.target.value)}
      className="h-9 rounded-md border border-input bg-background px-2 text-base shadow-xs">
      {options.map(o => <option key={o.value} value={o.value}>{o.label}</option>)}
    </select>
  );
  return (
    <Select value={value} onValueChange={onChange}>
      <SelectTrigger size="sm" {...aria}><SelectValue /></SelectTrigger>
      <SelectContent>
        {options.map(o => <SelectItem key={o.value} value={o.value}>{o.label}</SelectItem>)}
      </SelectContent>
    </Select>
  );
}
