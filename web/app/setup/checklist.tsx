"use client";

import { Check, Download } from "lucide-react";
import Link from "next/link";
import { useEffect, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import facts from "@/lib/facts.json";
import { cn } from "@/lib/utils";

const key = "cpl-setup";

function Code({ children }: { children: string }) {
  return (
    <pre tabIndex={0} className="mt-2 overflow-x-auto rounded-md border bg-muted/40 p-3 text-xs">
      {children}
    </pre>
  );
}

type Channel = { jetbrains?: { url: string; size: number } };

type Channels = Record<string, Channel>;

function JetBrainsDownloads({ channels }: { channels: Channels }) {
  return (
    <div className="mt-2 flex flex-wrap gap-2">
      {Object.entries(channels).map(([name, { jetbrains }]) =>
        jetbrains && (
          <a key={name} href={jetbrains.url} className={downloadClass}>
            <Download className="size-3.5" />
            Download cp-lang-jetbrains.zip ({name}, {Math.round(jetbrains.size / 1024)} KB)
          </a>
        ),
      )}
    </div>
  );
}

const downloadClass =
  "inline-flex items-center gap-1.5 rounded-md border bg-primary px-3 py-1.5 text-xs font-medium text-primary-foreground hover:opacity-90";

function Soon() {
  return (
    <Badge variant="outline" className="ml-2 align-middle text-[10px]">
      not published yet
    </Badge>
  );
}

const editorChoices = (channels: Channels) => [
  {
    id: "vscode",
    name: "VS Code",
    body: (
      <>
        {process.env.NEXT_PUBLIC_PLAY_PREVIEW ? (
          <p>Run <code>pnpm --dir web package:editor</code> to build <code>web/public/cp-lang.vsix</code> locally.</p>
        ) : (
          <a href="/cp-lang.vsix" download className={downloadClass}>
            <Download className="size-3.5" />
            Download cp-lang.vsix
          </a>
        )}
        <p className="mt-3">
          In VS Code, Cursor, Windsurf or VSCodium, open Extensions → ⋯ →
          Install from VSIX… and select the VSIX file.
        </p>
        <p className="mt-3">
          Open a saved <code>.cp</code> file in a trusted folder. Click the play
          button or choose <strong>CP: Run File…</strong> and select an input file, paste a
          sample in the terminal or choose <strong>No input</strong>.
          Finish pasted input with Ctrl+D on a new line (Ctrl+Z then Enter on Windows).
        </p>
        <p className="mt-3">
          If the editor can’t find <code>cpl</code>, set <code>cp.server.path</code>{" "}
          to the executable’s full path in User Settings.
        </p>
      </>
    ),
  },
  {
    id: "neovim",
    name: "Neovim",
    body: (
      <>
        <p>
          With Neovim 0.11 or later, add this line to <code>init.lua</code>.
          Replace the path with your checkout and restart Neovim.
        </p>
        <Code>{'vim.opt.rtp:append("/path/to/cp-lang/editors/neovim")'}</Code>
        <p className="mt-3">
          In a <code>.cp</code> file, use <code>gd</code> to go to a definition
          and <code>:lua vim.lsp.buf.format()</code> to format the file.
        </p>
      </>
    ),
  },
  {
    id: "vim",
    name: "Vim",
    body: (
      <>
        <p>
          In Vim 8.2 or later, add these lines to your vimrc.
          Replace the path with your checkout.
        </p>
        <Code>{"set runtimepath+=/path/to/cp-lang/editors/neovim\nfiletype plugin on"}</Code>
        <p className="mt-3">
          Save the file, then use <code>:make</code> to run <code>cpl check</code>{" "}
          and <code>:copen</code> to see the errors. Use <code>gggqG</code> to
          format the whole file.
        </p>
      </>
    ),
  },
  {
    id: "helix",
    name: "Helix",
    body: (
      <>
        <p>
          Append <code>editors/helix/languages.toml</code> to{" "}
          <code>~/.config/helix/languages.toml</code>, set the grammar path to your checkout and run
        </p>
        <Code>
          {
            "mkdir -p ~/.config/helix/runtime/queries\nln -s /path/to/cp-lang/editors/helix/runtime/queries/cp ~/.config/helix/runtime/queries/cp\nhx --grammar build\nhx --health cp"
          }
        </Code>
      </>
    ),
  },
  {
    id: "zed",
    name: "Zed",
    body: (
      <p>
        Registry install <Soon />. Until then, run{" "}
        <code>zed: install dev extension</code> and pick{" "}
        <code>editors/zed</code> (needs Rust with the <code>wasm32-wasip1</code>{" "}
        target).
      </p>
    ),
  },
  {
    id: "emacs",
    name: "Emacs",
    body: (
      <>
        <p>For Emacs 29 or later, add this to your init file and restart Emacs.</p>
        <Code>{String.raw`(require 'eglot)
(define-derived-mode cp-mode prog-mode "CP Lang"
  (setq-local comment-start "// "))
(add-to-list 'auto-mode-alist '("\\.cp\\'" . cp-mode))
(add-to-list 'eglot-server-programs '(cp-mode . ("cpl" "lsp")))
(add-hook 'cp-mode-hook #'eglot-ensure)`}</Code>
      </>
    ),
  },
  {
    id: "jetbrains",
    name: "JetBrains",
    body: (
      <>
        <p>
          Any JetBrains IDE, 2024.3 or later. The commercial ones run{" "}
          <code>cpl lsp</code> through their own language server client; free
          IntelliJ IDEA and the Community editions run it through the LSP4IJ
          plugin, which you install from the Marketplace first.
          Marketplace install <Soon />.
        </p>
        <JetBrainsDownloads channels={channels} />
        <p className="mt-3">
          Then Settings → Plugins → ⚙ → Install Plugin from Disk, pick the zip
          as it is, and restart. A <code>.cp</code> file gets diagnostics,
          completion, go to definition and formatting from <code>cpl lsp</code>;
          set the path to <code>cpl</code> under Settings → Tools → CP Lang if
          it is not on the <code>PATH</code>. Open the folder as a project:
          a file opened on its own goes to LightEdit mode, which has no
          language server, and an untrusted project opens in Safe Mode until
          you choose Trust Project.
        </p>
      </>
    ),
  },
];

const setupSteps = (editors: ReturnType<typeof editorChoices>) => [
  {
    id: "install",
    title: "Install cpl",
    body: (
      <>
        <p>
          Open{" "}
          <a href="https://github.com/ryanbai1412/cp-lang/releases">
            GitHub Releases
          </a>{" "}
          and choose the newest <code>edge-</code> prerelease with a full
          commit hash. Download the archive for your platform, verify its
          SHA-256 against <code>SHA256SUMS</code>, then extract it and add
          the directory containing <code>cpl</code> to your PATH.
        </p>
        <p className="mt-3">
          You can also build from source with a Rust toolchain.
        </p>
        <Code>{`${facts.install.clone}\n${facts.install.source}`}</Code>
        <p className="mt-3">
          Open a new terminal and run <code>cpl --version</code>. For an edge
          build, check that the suffix after <code>-edge+</code> matches the
          first 12 characters of the release commit.
        </p>
      </>
    ),
  },
  {
    id: "editor",
    title: "Connect your editor",
    body: (
      <>
        <p>
          For live diagnostics, completion and navigation, connect your editor
          to <code>cpl lsp</code>. For instructions that use a source checkout,
          clone the repository first.
        </p>
        <Tabs defaultValue="vscode" className="mt-3">
          <TabsList aria-label="Editor" className="flex-wrap group-data-[orientation=horizontal]/tabs:h-auto">
            {editors.map((e) => (
              <TabsTrigger key={e.id} value={e.id} className="h-9 flex-auto">
                {e.name}
              </TabsTrigger>
            ))}
          </TabsList>
          {editors.map((e) => (
            <TabsContent
              key={e.id}
              value={e.id}
              className="text-sm text-muted-foreground"
            >
              {e.body}
            </TabsContent>
          ))}
        </Tabs>
      </>
    ),
  },
  {
    id: "verify",
    title: "Check it works",
    body: (
      <>
        <p>
          Save <code>print("hi")</code> as <code>hi.cp</code> and create an
          empty file named <code>empty.in</code> beside it. In that directory, run
        </p>
        <Code>{"cpl check hi.cp\ncpl run hi.cp empty.in"}</Code>
        <p className="mt-2">
          Look for <code>hi</code>. To check the language server, remove the
          closing parenthesis and undo the edit once the error appears.
        </p>
      </>
    ),
  },
  {
    id: "loop",
    title: "Set up the contest loop",
    body: (
      <>
        <p>
          Check a solution as you write it, run it on the sample, and keep it
          formatted:
        </p>
        <Code>{"cpl check a.cp\ncpl run a.cp sample.in\ncpl fmt a.cp"}</Code>
        <p className="mt-2">
          In the <Link href="/play" prefetch={false} className="underline">Playground</Link>,
          save samples in <strong>Tests</strong>, compare with a brute in{" "}
          <Link className="underline" href="/docs/guides/stress">Stress</Link>{" "}
          and inspect a failing input in <strong>Debug</strong>. Choose{" "}
          <Link className="underline" href="/learn/language/cpp-and-the-judge">Copy C++</Link>{" "}
          to submit.
        </p>
      </>
    ),
  },
  {
    id: "ai",
    title: "Optional: point your AI assistant at the docs",
    body: (
      <p>
        <Link className="underline" href="/llms.txt">
          /llms.txt
        </Link>{" "}
        indexes the docs and{" "}
        <Link className="underline" href="/llms-full.txt">
          /llms-full.txt
        </Link>{" "}
        is all of them in one file, ready to paste into a rules file.
      </p>
    ),
  },
];

export function Checklist({ channels }: { channels: Channels }) {
  const steps = setupSteps(editorChoices(channels));
  const [done, setDone] = useState<Record<string, boolean>>({});
  useEffect(() => {
    try {
      setDone(JSON.parse(localStorage.getItem(key) ?? "{}"));
    } catch {}
  }, []);
  const toggle = (id: string) => {
    const next = { ...done, [id]: !done[id] };
    setDone(next);
    localStorage.setItem(key, JSON.stringify(next));
  };
  const count = steps.filter((s) => done[s.id]).length;
  return (
    <>
      <p className="mt-4 text-sm text-muted-foreground" aria-live="polite">
        {count} of {steps.length} done
      </p>
      <ol className="mt-6 space-y-4">
        {steps.map((s, i) => (
          <li key={s.id} className="rounded-xl border p-4">
            <div className="flex items-start gap-3">
              <button
                type="button"
                onClick={() => toggle(s.id)}
                aria-pressed={!!done[s.id]}
                aria-label={`Mark "${s.title}" ${done[s.id] ? "not done" : "done"}`}
                className={cn(
                  "mt-0.5 flex size-5 shrink-0 items-center justify-center rounded border transition-colors",
                  done[s.id] &&
                    "border-primary bg-primary text-primary-foreground",
                )}
              >
                {done[s.id] && <Check className="size-3.5" />}
              </button>
              <div className="min-w-0 flex-1">
                <h2
                  className={cn(
                    "font-semibold",
                    done[s.id] && "text-muted-foreground line-through",
                  )}
                >
                  {i + 1}. {s.title}
                </h2>
                <div className="mt-1 text-sm text-muted-foreground">
                  {s.body}
                </div>
              </div>
            </div>
          </li>
        ))}
      </ol>
    </>
  );
}
