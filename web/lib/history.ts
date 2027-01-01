import type { TraceEvent } from './cpl';

type Call = {
  entry: number;
  event: TraceEvent;
  exit?: number;
  parent?: Call;
};

type Visit = {
  event: TraceEvent;
  index: number;
  line?: number;
  previous?: TraceEvent;
  call?: Call;
  binding?: string;
};

function append<K>(map: Map<K, Visit[]>, key: K, visit: Visit) {
  const group = map.get(key);
  if (group) group.push(visit);
  else map.set(key, [visit]);
  return group?.at(-2)?.event;
}

// Index once per recording. A recursive invocation owns its own locals,
// but a global's history spans every invocation that wrote to it.
export function history(events: TraceEvent[]) {
  const bindings = new Map<string, Visit[]>();
  const lines = new Map<number, Visit[]>();
  let call: Call | undefined;
  const visits = events.map((event, index) => {
    if (event.kind === 'enter') call = { entry: index, event, parent: call };
    const line = event.range && event.range.start.line + 1;
    const visit: Visit = { index, event, line, call };
    if (line !== undefined) append(lines, line, visit);
    if (event.kind === 'write' || event.kind === 'bind') {
      const scope = event.kind === 'write' ? 'global' : event.frame;
      visit.binding = scope + ':' + (event.binding ?? event.name);
      visit.previous = append(bindings, visit.binding, visit);
    }
    if (event.kind === 'exit' && call) {
      call.exit = index;
      call = call.parent;
    }
    return visit;
  });
  return { visits, bindings, lines };
}

export function describeEvent({ event, previous }: Visit) {
  const shown = event.values.join(', ');
  switch (event.kind) {
    case 'enter': return `${event.func}(${shown})`;
    case 'exit': return shown ? `${event.func} returned ${shown}` : `${event.func} returned`;
    default: {
      const before = previous ? previous.values.join(', ') + ' → ' : '';
      return `${event.name} = ${before}${shown || 'unavailable'}`;
    }
  }
}
