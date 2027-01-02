import { useState } from 'react';
import { Dialog } from 'radix-ui';
import { Cloud, CloudCheck, X } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { cloud } from '@/lib/library-store';
import type { Workspace } from './use-library';

async function post(action: string, data?: unknown) {
  const response = await fetch('/api/library/' + action + '/', {
    method: 'POST', headers: { 'X-Workspace': 'passkey', 'Content-Type': 'application/json' },
    signal: AbortSignal.timeout(15000), body: JSON.stringify(data ?? {}),
  });
  if (response.status === 429) throw Error('Too many attempts. Try again in a minute.');
  if (!response.ok) throw Error('Account request failed. Try again with your CP Lang passkey.');
  return response.json();
}

export function Account({ ws }: { ws: Workspace }) {
  const [open, show] = useState(false);
  const [busy, wait] = useState(false);
  const [error, report] = useState('');
  const [bring, setBring] = useState(false);
  const files = Object.values(ws.items).filter(e => e.kind === 'file');
  const { account, store } = ws;

  async function connect(action: 'register' | 'login' | 'logout') {
    if (!store) return;
    wait(true);
    report('');
    try {
      if (ws.busy()) throw Error('Wait for the current save to finish.');
      if (action === 'logout') {
        if (store.dirty) throw Error('Sync pending edits before signing out.');
        await post('logout');
        await store.switchAccount('');
      } else {
        const { startRegistration, startAuthentication } = await import('@simplewebauthn/browser');
        const optionsJSON = await post(action);
        const assertion = action === 'register'
          ? await startRegistration({ optionsJSON }) : await startAuthentication({ optionsJSON });
        const result = await post('verify', assertion);
        if (account) {
          if (result.account !== account) {
            await post('logout');
            throw Error('Use the passkey for this workspace (' + account.slice(0, 8) + ').');
          }
          await ws.sync();
          show(false);
          return;
        }
        const remote = await cloud(result.account);
        if (!remote || ws.busy()) throw Error('Workspace changed. Sign in again.');
        await store.switchAccount(result.account, remote.items, remote.etag, action === 'register' || bring);
      }
      new BroadcastChannel('cpl-account').postMessage('reload');
      location.assign('/play/');
    } catch (e) {
      report((e as Error).message);
    } finally { wait(false); }
  }

  return <Dialog.Root open={open} onOpenChange={value => { if (!busy) { show(value); report(''); } }}>
    <Dialog.Trigger asChild>
      <Button size="sm" variant="outline" disabled={!store} title={ws.status}>
        {account ? <CloudCheck /> : <Cloud />}{account ? 'Account' : 'Sign in'}
      </Button>
    </Dialog.Trigger>
    <Dialog.Portal>
      <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
      <Dialog.Content tabIndex={0} className="fixed left-1/2 top-1/2 z-50 grid max-h-[90dvh] w-[min(26rem,94vw)] -translate-x-1/2 -translate-y-1/2 gap-4 overflow-auto rounded-xl border bg-popover p-5 text-sm text-popover-foreground shadow-xl">
        <Dialog.Title className="flex justify-between text-base font-semibold">
          {account ? 'CP Lang · ' + account.slice(0, 8) : 'Sync your workspace'}
          <Dialog.Close aria-label="Close"><X size={16} /></Dialog.Close>
        </Dialog.Title>
        <Dialog.Description className="text-muted-foreground">
          {account ? ws.status + '. Signing out removes this account’s files from this browser.' :
            'Use a passkey available on your other devices. Keep access to it to recover your workspace. New accounts sync all local files, tests, history, notes and Trash.'}
        </Dialog.Description>
        {process.env.NEXT_PUBLIC_PLAY_PREVIEW && <p>Preview accounts and data are local to this preview server.</p>}
        {account ? <>
          <Button disabled={busy} onClick={() => void ws.sync()}>Sync now</Button>
          <Button disabled={busy} variant="outline" onClick={() => connect('login')}>Sign in again</Button>
          <Button disabled={busy} variant="outline" onClick={() => connect('logout')}>Sign out</Button>
        </> : <>
          <details>
            <summary className="cursor-pointer">{files.length} local files</summary>
            {files.map(f => <p key={f.id} className="truncate">{f.name}{f.trashed && ' · Trash'}</p>)}
          </details>
          <Button disabled={busy} onClick={() => connect('register')}>Create account and sync</Button>
          <label className="flex items-center gap-2 border-t pt-4">
            <input type="checkbox" checked={bring} onChange={e => setBring(e.target.checked)} />
            Also copy local work into my existing account
          </label>
          <Button disabled={busy} variant="outline" onClick={() => connect('login')}>Sign in with a passkey</Button>
        </>}
        {error && <p role="alert" className="text-destructive">{error}</p>}
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>;
}
