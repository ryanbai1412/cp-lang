"use client";

import { CheckCircle2, Loader2, Play, RotateCcw, XCircle } from "lucide-react";
import { type ReactNode, useRef, useState } from "react";
import { ReportButton } from "@/components/editor/report-dialog";
import { AfterSolve } from "@/components/learn-progress";
import { recordSolved, useProgress } from "@/lib/progress";
import { CodeEditor } from "@/components/editor/code-editor";
import { SettingsButton } from "@/components/editor/settings";
import { Shortcut } from "@/components/ui/shortcut";
import { formatDiagnostics } from "@/components/runner";
import { DiagnosticText } from "@/components/diagnostic-text";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCaseRunner } from "@/components/use-case-runner";
import { verdict } from "@/lib/cases";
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

export interface SolveProps {
  id: string;
  starter: string;
  reference?: string;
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
          {reference && <Button variant="ghost" size="sm" onClick={() => setShown((s) => !s)}>
            {shown
              ? "Hide the reference solution"
              : "Show the reference solution"}
          </Button>}
        </div>
      )}
      {reference && (solved || shown) && (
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
  const { execute, stop, running } = useCaseRunner(source, tests);
  const busy = running !== null;
  const [failure, setFailure] = useState<ReactNode>();
  const [verdicts, setVerdicts] = useState<Verdict[] | null>(null);
  const edit = (text: string) => {
    stop();
    onEdit();
    setVerdicts(null);
    setFailure('');
    setSource(text);
  };
  const report = useRef<(() => void) | null>(null);
  const submit = () => {
    const rows: Verdict[] = [];
    return execute({
      begin() {
        setVerdicts(null);
        setFailure('');
      },
      finished(i, record) {
        const { result } = record;
        if (result.kind === 'error') {
          setFailure(result.message);
          return;
        }
        if (result.diagnostics.length) {
          setFailure(<>
            <p className="font-medium">Compile error</p>
            <pre tabIndex={0} className="mt-2 max-h-48 overflow-auto whitespace-pre-wrap break-words font-mono text-xs">
              <DiagnosticText text={formatDiagnostics(result.diagnostics)} />
            </pre>
          </>);
          return;
        }
        rows.push({
          test: i + 1,
          ok: verdict('exact-lines', tests[i], source, record).status === 'Pass',
          got: result.stdout,
          expected: tests[i].expected,
          input: record.input,
          error: result.ok ? undefined : result.stderr || 'Run failed',
        });
      },
      complete() {
        if (rows.length) setVerdicts(rows);
        if (rows.length && rows.length === tests.length && rows.every((row) => row.ok)) onSolved();
      },
    });
  };
  return (
    <div className="not-prose overflow-hidden rounded-xl border bg-card shadow-sm">
      <CodeEditor
        value={source}
        onChange={edit}
        onRun={submit}
        reportRef={report}
        minHeight="200px"
        className="border-b"
      />
      <div className="flex flex-wrap items-center gap-2 p-3">
        <Button size="sm" onClick={submit} disabled={busy}>
          {busy ? <Loader2 className="animate-spin" /> : <Play />} Submit
        </Button>
        {busy && <Button size="sm" variant="ghost" onClick={stop}>Stop</Button>}
        <Button size="sm" variant="ghost" onClick={() => edit(starter)} title="Reset">
          <RotateCcw />
        </Button>
        <SettingsButton />
        <ReportButton command={report} />
        <span className="text-sm text-muted-foreground">
          {tests.length} tests · <Shortcut combo="Mod+Enter" />
        </span>
      </div>
      {failure ? <div className="border-t p-3 text-sm text-destructive" role="alert">{failure}</div>
        : verdicts && <Verdicts verdicts={verdicts} total={tests.length} />}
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
            ? `Runtime error on test ${first.test}`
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
            text={first.error ? <DiagnosticText text={first.error} /> : first.got}
          />
        </div>
      )}
    </div>
  );
}

function Labeled({ label, text }: { label: string; text: ReactNode }) {
  return (
    <div className="min-w-0">
      <p className="mb-1 text-xs text-muted-foreground">{label}</p>
      <pre tabIndex={0} className="max-h-48 overflow-auto rounded-md bg-muted p-2 font-mono text-xs whitespace-pre-wrap">
        {text}
      </pre>
    </div>
  );
}
