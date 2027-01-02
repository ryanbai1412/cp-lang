import { EditorInput } from '@/components/ui/editor-input';
import {
  closeSearchPanel, findNext, findPrevious, getSearchQuery, openSearchPanel, replaceAll, replaceNext,
  search, SearchQuery, selectMatches, setSearchQuery,
} from '@codemirror/search';
import { type EditorView, keymap, runScopeHandlers } from '@codemirror/view';
import {
  ArrowDown, ArrowUp, CaseSensitive, ChevronDown, ChevronRight, ListChecks,
  type LucideIcon, Regex, Replace, ReplaceAll, WholeWord, X,
} from 'lucide-react';
import { type ReactNode, useMemo } from 'react';
import { createPortal } from 'react-dom';
import { Hint } from '@/components/hint';
import { Button } from '@/components/ui/button';

// Dock above the scroller so even a match on line one stays visible.
export function findPanel(render: (panel: ReactNode) => void) {
  let expand: ((show: boolean) => void) | undefined;
  const shortcuts = keymap.of([{
    key: 'Ctrl-h', mac: 'Cmd-Alt-f', scope: 'editor search-panel',
    run(view) {
      if (view.state.readOnly) return false;
      openSearchPanel(view);
      expand?.(true);
      return true;
    },
  }]);
  return [shortcuts, search({
    top: true,
    createPanel(view) {
      const dom = document.createElement('div');
      dom.className = 'cm-search';
      let expanded = false;
      function toggle(show: boolean) {
        expanded = show;
        draw();
      }
      function draw() {
        render(createPortal(<Find view={view} query={getSearchQuery(view.state)} expanded={expanded} expand={toggle} />, dom));
      }
      expand = toggle;
      return {
        top: true, dom, mount: draw,
        update({ startState, state }) {
          if (startState.doc !== state.doc || !startState.selection.eq(state.selection) ||
              getSearchQuery(startState) !== getSearchQuery(state)) draw();
        },
        destroy() {
          expand = undefined;
          render(null);
        },
      };
    },
  })];
}

function Action({ label, icon: Icon, click, pressed, name, shortcut, expanded }: {
  label: string; icon: LucideIcon; click: () => void; pressed?: boolean;
  name?: string; shortcut?: string; expanded?: boolean;
}) {
  return (
    <Hint label={label} shortcut={shortcut}>
      <Button type="button" variant="ghost" size="icon-xs" name={name} aria-label={label}
        aria-pressed={pressed} aria-expanded={expanded} onClick={click}
        className="aria-pressed:bg-accent aria-pressed:ring-1 aria-pressed:ring-inset aria-pressed:ring-ring">
        <Icon className="size-3.5" />
      </Button>
    </Hint>
  );
}

function Find({ view, query, expanded, expand }: {
  view: EditorView; query: SearchQuery; expanded: boolean; expand: (show: boolean) => void;
}) {
  const state = view.state;
  const matches = useMemo(() => {
    const hits = [];
    if (query.valid) {
      const cursor = query.getCursor(state);
      for (let hit = cursor.next(); !hit.done && hits.length <= 1000; hit = cursor.next()) hits.push(hit.value);
    }
    return hits;
  }, [query, state.doc]);
  const { from, to } = state.selection.main;
  const index = matches.findIndex(hit => hit.from === from && hit.to === to);
  const count = matches.length > 1000 ? '1000+' : matches.length;
  function change(patch: Partial<SearchQuery>) {
    view.dispatch({ effects: setSearchQuery.of(new SearchQuery({ ...query, ...patch })) });
  }
  const field = 'min-w-0 flex-1 px-2 font-mono text-xs placeholder:text-muted-foreground';
  const group = 'flex min-w-0 flex-1 items-center rounded-md border border-input bg-background p-0.5 focus-within:border-ring';
  return (
    <div role="search" aria-label="Find in code" className="ml-auto flex max-w-[28rem] flex-col gap-1" onKeyDown={e => {
      if (e.nativeEvent.isComposing) return;
      if (runScopeHandlers(view, e.nativeEvent, 'search-panel')) e.preventDefault();
      else if (e.key === 'Enter' && e.altKey) {
        e.preventDefault();
        if (selectMatches(view)) closeSearchPanel(view);
      } else if (e.key === 'Enter' && e.target instanceof HTMLInputElement) {
        e.preventDefault();
        if (e.target.name === 'replace') replaceNext(view);
        else (e.shiftKey ? findPrevious : findNext)(view);
      }
    }}>
      <div className="flex items-center gap-0.5">
        {!view.state.readOnly && <Action label="Toggle replace" icon={expanded ? ChevronDown : ChevronRight}
          expanded={expanded} click={() => expand(!expanded)} />}
        <div className={group}>
          <EditorInput name="search" main-field="true" autoFocus onFocus={e => e.target.select()} spellCheck={false}
            className={field} placeholder="Find" aria-label="Find" value={query.search}
            aria-invalid={!!query.search && !query.valid} onChange={e => change({ search: e.target.value })} />
          <Action label="Match case" icon={CaseSensitive} pressed={query.caseSensitive}
            click={() => change({ caseSensitive: !query.caseSensitive })} />
          <Action label="Match whole word" icon={WholeWord} pressed={query.wholeWord}
            click={() => change({ wholeWord: !query.wholeWord })} />
          <Action label="Use regular expression" icon={Regex} pressed={query.regexp}
            click={() => change({ regexp: !query.regexp })} />
        </div>
        {query.search && <span role="status" className="mx-1 whitespace-nowrap text-xs tabular-nums text-muted-foreground">
          {!query.valid ? 'Invalid regex' : index < 0 ? `${count} ${count === 1 ? 'hit' : 'hits'}` : `${index + 1} of ${count}`}
        </span>}
        <Action label="Previous match" shortcut="Shift+Enter" icon={ArrowUp} click={() => findPrevious(view)} />
        <Action label="Next match" shortcut="Enter" icon={ArrowDown} click={() => findNext(view)} />
        <Action label="Select all matches" icon={ListChecks} click={() => selectMatches(view)} />
        <Action label="Close find" name="close" shortcut="Esc" icon={X} click={() => closeSearchPanel(view)} />
      </div>
      {expanded && <div className="flex items-center gap-0.5 pl-[26px] pr-[52px]">
        <div className={group}>
          <EditorInput name="replace" className={`${field} h-6`} spellCheck={false} placeholder="Replace"
            aria-label="Replace" value={query.replace} onChange={e => change({ replace: e.target.value })} />
        </div>
        <Action label="Replace next" shortcut="Enter" icon={Replace} click={() => replaceNext(view)} />
        <Action label="Replace all" name="replaceAll" icon={ReplaceAll} click={() => replaceAll(view)} />
      </div>}
    </div>
  );
}
