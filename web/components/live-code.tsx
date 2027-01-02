"use client";

import { Loader2, Pencil, Play } from "lucide-react";
import { type ReactNode, useRef, useState } from "react";
import { ReportButton } from "@/components/editor/report-dialog";
import { CodeEditor } from "@/components/editor/code-editor";
import { SettingsButton } from "@/components/editor/settings";
import { Output, reportOutput } from "./run-output";
import { encodeShare } from "@/lib/share";
import { useCaseRunner } from "@/components/use-case-runner";
import { Button } from "@/components/ui/button";
import type { CaseResult } from "@/lib/cases";

// A guide's highlighted block plus Run (when the gate ran it with its input) and a playground link.
// The compiler loads on the first Run, so a page of these fetches no WASM until then.
// Edit swaps the block for an editor with diagnostics, hover and completion.
export function LiveCode({
  source: original,
  stdin = "",
  ran,
  children,
}: {
  source: string;
  stdin?: string;
  ran?: boolean;
  children: ReactNode;
}) {
  const [source, setSource] = useState(original);
  const [editing, setEditing] = useState(false);
  const [out, setOut] = useState<CaseResult>();
  const { execute, running, phase, stop } = useCaseRunner(source, [{ input: stdin }]);
  const report = useRef<(() => void) | null>(null);
  const run = () => execute({
    begin: () => setOut(undefined),
    finished: (_, record) => setOut(record.result),
  });
  const edit = (text: string) => {
    stop();
    setOut(undefined);
    setSource(text);
  };
  return (
    <div className="live-code my-4 [&>figure]:my-0">
      {editing ? (
        <div className="not-prose rounded-md border">
          <CodeEditor value={source} onChange={edit} onRun={run} reportRef={report}
            reportContext={{ sample: { input: stdin }, output: out && reportOutput(out) }} />
        </div>
      ) : (
        children
      )}
      <div className="not-prose mt-1.5 flex flex-wrap items-center gap-2 text-xs">
        {ran && (
          <Button
            size="sm"
            variant="outline"
            className="h-7"
            onClick={run}
            disabled={running !== null}
          >
            {running !== null ? (
              <Loader2 className="animate-spin" />
            ) : (
              <Play />
            )}
            Run
          </Button>
        )}
        {editing && <SettingsButton />}
        {editing && <ReportButton command={report} />}
        {!editing && (
          <Button
            size="sm"
            variant="ghost"
            className="h-7 text-muted-foreground"
            onClick={() => setEditing(true)}
          >
            <Pencil />
            Edit
          </Button>
        )}
        <Button
          size="sm"
          variant="ghost"
          className="h-7 text-muted-foreground"
          asChild
        >
          <a
            href={`/play#${typeof window === "undefined" ? "" : encodeShare(source, stdin)}`}
            suppressHydrationWarning
          >
            Open in playground
          </a>
        </Button>
        {stdin && (
          <span className="text-muted-foreground">
            input: {stdin.trim().split("\n").join(" / ")}
          </span>
        )}
      </div>
      {(running !== null || out) && (
        <div className="not-prose mt-1.5">
          <Output result={out ?? { kind: "running", phase }} empty="(no output)" />
        </div>
      )}
    </div>
  );
}
