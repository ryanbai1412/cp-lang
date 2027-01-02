'use client';

import { ChevronDown, ChevronLeft, ChevronRight, RotateCcw, Square } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Button } from './ui/button';
import { DiagnosticText } from './diagnostic-text';
import type { PlayTools } from './use-play-tools';
import { describeEvent, history } from '@/lib/history';
import { ran, type RunResult } from '@/lib/cpl';

type Execution = Extract<RunResult, { kind: 'ran' }>;

export type Recording = {
  id: number;
  version: string;
  limits: { steps: number; outputBytes: number };
  timeout: number;
  source: string;
  input: string;
  number?: number;
  /** Tests selection when recording began, even for a Stress input. */
  selectedCase: number;
  result: Execution;
  trace: NonNullable<Execution['recording']>;
};

type Props = {
  recording?: Recording;
  error: string;
  source: string;
  input: string;
  number?: number;
  tools: PlayTools;
  record: (input: string, number?: number) => void;
  highlight: (line?: number) => void;
};

const block = 'max-h-32 overflow-auto rounded-md bg-muted p-2 font-mono text-xs';

type Visit = ReturnType<typeof history>['visits'][number];

function EventActions({ selected, filter, jump, choose }: {
  selected: Visit;
  filter: string;
  jump: (position: number) => void;
  choose: (key: string) => void;
}) {
  const call = selected.call;
  const parent = call?.parent;
  const exit = call?.exit;
  const binding = selected.binding;
  return <div className="flex flex-wrap gap-1 px-2 pb-1.5">
    {call && <>
      {parent && <Button size="xs" variant="ghost" onClick={() => jump(parent.entry)}>Caller</Button>}
      {selected.index !== call.entry && <Button size="xs" variant="ghost" onClick={() => jump(call.entry)}>Entry</Button>}
      {exit !== undefined && selected.index !== exit &&
        <Button size="xs" variant="ghost" onClick={() => jump(exit)}>Return</Button>}
    </>}
    {filter && <Button size="xs" variant="ghost" onClick={() => choose('')}>All events</Button>}
    {binding && filter !== binding &&
      <Button size="xs" variant="ghost" onClick={() => choose(binding)}>Follow {selected.event.name}</Button>}
    {selected.line && filter !== String(selected.line) &&
      <Button size="xs" variant="ghost" onClick={() => choose(String(selected.line))}>Line {selected.line} history</Button>}
  </div>;
}

function Timeline({ recording, highlight, stale, busy }: {
  recording: Recording;
  highlight: Props['highlight'];
  stale: boolean;
  busy: boolean;
}) {
  const { result, source } = recording;
  const { events, truncated } = recording.trace;
  const { visits, bindings, lines } = useMemo(() => history(events), [events]);
  // A long loop can produce thousands of locals. Keep the picker stable
  // while scrubbing through the recording.
  const options = useMemo(() => <>
    <SelectItem value="all">All events</SelectItem>
    <SelectGroup><SelectLabel>Values</SelectLabel>
      {Array.from(bindings, ([key, group]) => {
        const { event, line } = group[0];
        const scope = event.kind === 'write' ? '' : ` · ${event.func} #${event.frame} · L${line ?? '?'}`;
        return <SelectItem key={key} value={key}>{event.name}{scope} ({group.length})</SelectItem>;
      })}
    </SelectGroup>
    <SelectGroup><SelectLabel>Source lines</SelectLabel>
      {Array.from(lines).sort(([a], [b]) => a - b).map(([n, group]) =>
        <SelectItem key={n} value={String(n)}>Line {n} ({group.length})</SelectItem>)}
    </SelectGroup>
  </>, [bindings, lines]);
  const sourceLines = useMemo(() => source.split('\n'), [source]);
  const [filter, setFilter] = useState('');
  const [index, setIndex] = useState(visits.length - 1);
  const rows = bindings.get(filter) ?? lines.get(Number(filter)) ?? visits;
  const selected = rows[index];
  const trapLine = result.trap?.location?.range.start.line;
  const [atTrap, setTrap] = useState(trapLine !== undefined);
  const line = atTrap && trapLine !== undefined ? trapLine + 1 : selected?.line;

  useEffect(() => {
    highlight(stale ? undefined : line);
    return () => highlight(undefined);
  }, [highlight, line, stale]);

  function move(position: number) {
    setTrap(false);
    setIndex(position);
  }
  function jump(position: number) {
    setFilter('');
    move(position);
  }
  function choose(key: string) {
    const group = bindings.get(key) ?? lines.get(Number(key)) ?? visits;
    setFilter(key);
    const current = group.indexOf(selected);
    move(current < 0 ? group.length - 1 : current);
  }

  const start = Math.max(0, Math.min(index - 3, rows.length - 7));
  const output = useMemo(() => ran(result), [result]);
  return <>
    {output.stderr && <pre tabIndex={0} className="max-h-32 overflow-auto whitespace-pre-wrap break-words text-destructive">
      {result.trap ? <DiagnosticText text={output.stderr} /> : output.stderr}
    </pre>}
    {trapLine !== undefined && !atTrap && <Button size="xs" variant="outline" onClick={() => {
      jump(visits.length - 1);
      setTrap(true);
    }}>Jump to trap</Button>}
    <div className="flex items-baseline gap-2">
      <span className="font-medium">Output</span>
      <pre aria-label="Recorded output" tabIndex={0} className="max-h-28 min-w-0 flex-1 overflow-auto font-mono text-sm">{output.stdout || 'Empty'}</pre>
    </div>
    {truncated && <p role="status">Recording limit reached. History ends after {events.length.toLocaleString()} events.</p>}
    {!visits.length ? <p>No calls or writes recorded.</p> : <>
      <label className="flex items-center gap-2 font-medium">History
        <Select disabled={busy} value={filter || 'all'} onValueChange={value => choose(value === 'all' ? '' : value)}>
          <SelectTrigger size="sm" aria-label="History" className="min-w-0 flex-1 font-mono"><SelectValue /></SelectTrigger>
          <SelectContent position="popper" className="max-w-[94vw]">{options}</SelectContent>
        </Select>
      </label>
      {rows.length > 1 && <div className="flex items-center gap-2">
        <Button size="icon-sm" variant="outline" aria-label="Previous event" disabled={index <= 0} onClick={() => move(index - 1)}><ChevronLeft /></Button>
        <input type="range" aria-label="Event" className="min-w-0 flex-1 accent-primary"
          min={1} max={rows.length} value={index + 1} onChange={e => move(Number(e.target.value) - 1)} />
        <span className="tabular-nums">{index + 1} / {rows.length}</span>
        <Button size="icon-sm" variant="outline" aria-label="Next event" disabled={index >= rows.length - 1} onClick={() => move(index + 1)}><ChevronRight /></Button>
      </div>}
      <div role="group" aria-label="Recorded events">
        {rows.slice(start, start + 7).map((visit, i) => {
          const active = visit === selected && !atTrap;
          const context = visit.call && visit.event.kind !== 'enter' && describeEvent(visits[visit.call.entry]);
          return <div key={visit.index} className={active ? 'border-l-2 border-[var(--cp-type)] bg-[color-mix(in_oklab,var(--cp-type)_10%,transparent)]' : 'border-l-2 border-transparent'}>
            <button aria-current={active} tabIndex={0} className="block max-h-32 w-full overflow-auto px-2 py-2 text-left font-mono hover:bg-muted/70"
              onClick={() => move(start + i)}>
              <span role={active ? 'status' : undefined} className="flex items-baseline gap-3">
                <span className="shrink-0 text-muted-foreground">{visit.line && 'L' + visit.line}</span>
                <span className={active ? 'flex min-w-0 flex-1 flex-wrap justify-between gap-x-3 break-all text-sm font-semibold' : 'flex min-w-0 flex-1 justify-between gap-3'}>
                  <span className={active ? 'whitespace-pre-wrap' : 'truncate'}>{describeEvent(visit)}</span>
                  {context && <span className={active ? 'text-[var(--cp-type)]' : 'truncate text-muted-foreground'}>{context}</span>}
                </span>
              </span>
            </button>
            {active && <>
              {stale && visit.line && <pre tabIndex={0} className="overflow-auto px-3 pb-2 text-muted-foreground">{sourceLines[visit.line - 1]?.trim()}</pre>}
              <EventActions selected={visit} filter={filter} jump={jump} choose={choose} />
            </>}
          </div>;
        })}
      </div>
    </>}
  </>;
}

export default function DebugPanel({ recording, error, source, input, number, tools, record, highlight }: Props) {
  const stale = recording && source !== recording.source;
  const different = recording && (number !== recording.number || input !== recording.input);
  const earlier = stale && different ? 'Earlier code and input' : stale ? 'Earlier code' : 'Earlier input';
  const [expanded, setExpanded] = useState(false);
  const target = number ? 'case ' + number : 'Stress input';
  const action = !recording || different ? 'Record' : 'Re-record';
  return <section aria-label="Debugger" className="flex h-full flex-col text-xs">
    <div className="flex flex-wrap items-center gap-1 border-b px-2 py-1">
      {recording && <Button variant="ghost" size="xs" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
        <ChevronDown className={expanded ? '' : '-rotate-90'} />
        {recording.number ? 'Case ' + recording.number : 'Stress input'} · {recording.result.steps.toLocaleString()} steps
      </Button>}
      {tools.busy ? <>
        <span role="status" className="ml-auto">Recording…</span>
        <Button size="sm" variant="ghost" onClick={tools.stop}><Square />Stop</Button>
      </> : <Button size="sm" className="ml-auto" variant="ghost" aria-label={action + ' ' + target}
        onClick={() => record(input, number)}>
        <RotateCcw />{action}{different || !recording ? ' ' + target : ''}
      </Button>}
    </div>
    <div tabIndex={0} className="min-h-0 flex-1 space-y-3 overflow-auto p-3">
      {error && <pre role="alert" className="whitespace-pre-wrap break-words text-destructive"><DiagnosticText text={error} /></pre>}
      {!recording && !tools.busy && !error && <p>Choose Record to inspect this input.</p>}
      {recording && <>
        {(stale || different) && <div className="flex flex-wrap items-center justify-between gap-1">
          <span role="status">{earlier}</span>
          {different && <Button size="xs" variant="outline" disabled={tools.busy}
            onClick={() => record(recording.input, recording.number)}>Replay recorded input</Button>}
        </div>}
        {expanded && <div className="space-y-2 border-b pb-3">
          <p>Input</p><pre aria-label="Recorded input" tabIndex={0} className={block}>{recording.input || 'Empty'}</pre>
          <p>Recorded source</p><pre tabIndex={0} className={block}>{recording.source}</pre>
          <p>{recording.version}</p>
          <p>Limits · {recording.limits.steps.toLocaleString()} steps · {recording.limits.outputBytes.toLocaleString()} output bytes · {recording.timeout / 1000} seconds</p>
        </div>}
        <Timeline busy={tools.busy} recording={recording} stale={!!stale} highlight={highlight} />
      </>}
    </div>
  </section>;
}
