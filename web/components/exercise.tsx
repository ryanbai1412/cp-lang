"use client";

import { CheckCircle2, Loader2, Play, RotateCcw, XCircle } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { AfterSolve } from "@/components/learn-progress";
import { recordSolved, useProgress } from "@/lib/progress";
import { CodeEditor } from "@/components/editor/code-editor";
import { SettingsButton } from "@/components/editor/settings";
import { formatDiagnostics } from "@/components/runner";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { ran, run } from "@/lib/cpl";
import { useDraft } from "@/lib/draft";
import type { Test } from "@/lib/practice";
import { cn } from "@/lib/utils";

type Verdict = {
  test: number;
  ok: boolean;
  got: string;
  expected: string;
  input: string;
  error?: string;
};

const norm = (s: string) =>
  s
    .replace(/\s+$/g, "")
    .split("\n")
    .map((l) => l.trimEnd())
    .join("\n");

async function judge(source: string, tests: Test[], signal: AbortSignal): Promise<Verdict[]> {
  const out: Verdict[] = [];
  for (const [i, t] of tests.entries()) {
    const r = ran(await run(source, t.input, undefined, signal));
    const error = r.ok
      ? undefined
      : formatDiagnostics(r.diagnostics) || r.stderr;
    out.push({
      test: i + 1,
      ok: r.ok && norm(r.stdout) === norm(t.expected),
      got: r.stdout,
      expected: t.expected,
      input: t.input,
      error,
    });
    if (!r.ok && r.diagnostics.length) break;
  }
  return out;
}

export interface SolveProps {
  id: string;
  starter: string;
  reference: string;
  tests: Test[];
  children?: ReactNode;
}

export function Solve({ id, starter, reference, tests, children }: SolveProps) {
  const solved = useProgress().solved.has(id);
  const [shown, setShown] = useState(false);
  const [now, setNow] = useState(false);
  const accept = () => {
    recordSolved([id]);
    setNow(true);
  };
  return (
    <div className="not-prose space-y-4">
      <CodeTask key={id} starter={starter} tests={tests} onSolved={accept} onEdit={() => setNow(false)} />
      {solved ? (
        <Alert>
          <CheckCircle2 />
          <AlertTitle>
            {now ? "Accepted" : "Solved previously"}
          </AlertTitle>
          <AlertDescription>
            <div className="prose prose-sm max-w-none dark:prose-invert [&_ul]:list-disc [&_ul]:pl-5">
              {children}
            </div>
            <AfterSolve id={id} />
          </AlertDescription>
        </Alert>
      ) : (
        <div className="space-y-2">
          {children && (
            <details className="rounded-xl border bg-card px-3 py-2 text-sm">
              <summary className="cursor-pointer font-medium">Hints</summary>
              <div className="prose prose-sm mt-2 max-w-none dark:prose-invert [&_ul]:list-disc [&_ul]:pl-5">
                {children}
              </div>
            </details>
          )}
          <Button variant="ghost" size="sm" onClick={() => setShown((s) => !s)}>
            {shown
              ? "Hide the reference solution"
              : "Show the reference solution"}
          </Button>
        </div>
      )}
      {(solved || shown) && (
        <div className="not-prose overflow-hidden rounded-xl border bg-card shadow-sm">
          <p className="border-b px-3 py-2 text-xs text-muted-foreground">
            Reference solution
          </p>
          <CodeEditor value={reference} readOnly />
        </div>
      )}
    </div>
  );
}

function CodeTask({
  starter,
  tests,
  onSolved,
  onEdit,
}: {
  starter: string;
  tests: Test[];
  onSolved: () => void;
  onEdit: () => void;
}) {
  const [source, setSource] = useDraft(starter, 'judge');
  const pending = useRef<AbortController | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState('');
  const [verdicts, setVerdicts] = useState<Verdict[] | null>(null);
  useEffect(() => () => pending.current?.abort(), []);
  const edit = (text: string) => {
    pending.current?.abort();
    onEdit();
    setVerdicts(null);
    setFailure('');
    setSource(text);
  };
  const submit = async () => {
    if (pending.current) return;
    const controller = new AbortController();
    pending.current = controller;
    setBusy(true);
    setVerdicts(null);
    setFailure('');
    try {
      const v = await judge(source, tests, controller.signal);
      if (controller.signal.aborted) return;
      setVerdicts(v);
      if (v.length && v.length === tests.length && v.every((x) => x.ok)) onSolved();
    } catch (error) {
      if (!controller.signal.aborted) setFailure(error instanceof Error ? error.message : 'Could not run tests. Try again.');
    } finally {
      pending.current = null;
      setBusy(false);
    }
  };
  return (
    <div className="not-prose overflow-hidden rounded-xl border bg-card shadow-sm">
      <CodeEditor
        value={source}
        onChange={edit}
        onRun={submit}
        minHeight="200px"
        className="border-b"
      />
      <div className="flex flex-wrap items-center gap-2 p-3">
        <Button size="sm" onClick={submit} disabled={busy}>
          {busy ? <Loader2 className="animate-spin" /> : <Play />} Submit
        </Button>
        {busy && <Button size="sm" variant="ghost" onClick={() => pending.current?.abort()}>Stop</Button>}
        <Button size="sm" variant="ghost" onClick={() => edit(starter)} title="Reset">
          <RotateCcw />
        </Button>
        <SettingsButton />
        <span className="text-sm text-muted-foreground">
          {tests.length} tests · Ctrl+Enter
        </span>
      </div>
      {failure && <p className="border-t p-3 text-sm text-destructive" role="alert">{failure}</p>}
      {verdicts && <Verdicts verdicts={verdicts} total={tests.length} />}
    </div>
  );
}

function Verdicts({ verdicts, total }: { verdicts: Verdict[]; total: number }) {
  const passed = verdicts.filter((v) => v.ok).length;
  const first = verdicts.find((v) => !v.ok);
  return (
    <div className="space-y-2 border-t p-3 text-sm" role="status">
      <p className="flex items-center gap-2 font-medium">
        {first ? (
          <XCircle className="size-4 text-destructive" />
        ) : (
          <CheckCircle2 className="size-4 text-green-600" />
        )}
        {first
          ? first.error
            ? "Compile or runtime error"
            : `Wrong answer on test ${first.test}`
          : "All tests pass"}{" "}
        · {passed}/{total}
      </p>
      {first && (
        <div className="grid gap-2 sm:grid-cols-3">
          <Labeled label="Input" text={first.input} />
          <Labeled label="Expected" text={first.expected} />
          <Labeled
            label={first.error ? "Error" : "Got"}
            text={first.error ?? first.got}
          />
        </div>
      )}
    </div>
  );
}

function Labeled({ label, text }: { label: string; text: string }) {
  return (
    <div>
      <p className="mb-1 text-xs text-muted-foreground">{label}</p>
      <pre tabIndex={0} className="max-h-48 overflow-auto rounded-md bg-muted p-2 font-mono text-xs whitespace-pre-wrap">
        {text}
      </pre>
    </div>
  );
}
