// Runs `suite.ts` inside a real extension host with the extension loaded.
// `VSCODE_EXECUTABLE` names the editor to use (VS Code, VSCodium, ...);
// without it the current stable VS Code is downloaded. `CPL` names the
// `cpl` binary; without it the repository's own build is used.

import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { runTests } from '@vscode/test-electron';

async function main(): Promise<void> {
    const extensionRoot = path.resolve(__dirname, '..', '..', '..');
    const { compiler } = require(path.join(extensionRoot, 'scripts', 'language-data.js'));
    const windows = process.platform === 'win32';
    const exe = windows ? 'cpl.exe' : 'cpl';
    const cpl = await compiler();
    if (!fs.existsSync(cpl)) {
        throw new Error('no cpl binary: run `cargo build -p cpl-cli` or set CPL');
    }
    // The tests edit files, so they get a copy of the fixture workspace.
    const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'cp-vscode-'));
    const workspace = path.join(scratch, 'workspace');
    fs.cpSync(path.join(extensionRoot, 'test', 'fixtures', 'workspace'), workspace, { recursive: true });
    try {
        await runTests({
            vscodeExecutablePath: process.env.VSCODE_EXECUTABLE,
            extensionDevelopmentPath: extensionRoot,
            extensionTestsPath: path.join(__dirname, 'suite.js'),
            extensionTestsEnv: {
                CPL_REAL: cpl,
                CPL_STUB: path.join(extensionRoot, 'test', 'fixtures', 'cpl-stub.js'),
            },
            launchArgs: [
                workspace,
                '--disable-extensions',
                '--disable-workspace-trust',
                '--user-data-dir',
                path.join(scratch, 'user-data'),
            ],
        });
        // As a desktop launcher starts it after `cpl setup`: a PATH without
        // `cpl`, and the installer's `.cpl/bin/cpl` recorded in the settings.
        const home = path.join(scratch, 'home');
        const installed = path.join(home, '.cpl', 'bin', exe);
        fs.mkdirSync(path.dirname(installed), { recursive: true });
        fs.copyFileSync(cpl, installed);
        fs.chmodSync(installed, 0o755);
        // macOS' VS Code waits forever on a home with no login keychain.
        if (process.platform === 'darwin') {
            fs.mkdirSync(path.join(home, 'Library'), { recursive: true });
            fs.symlinkSync(path.join(os.homedir(), 'Library', 'Keychains'), path.join(home, 'Library', 'Keychains'));
        }
        const user = path.join(scratch, 'user-data-installed', 'User');
        fs.mkdirSync(user, { recursive: true });
        fs.writeFileSync(path.join(user, 'settings.json'), JSON.stringify({ 'cp.server.path': installed }));
        const bare = path.join(scratch, 'bare');
        fs.cpSync(path.join(extensionRoot, 'test', 'fixtures', 'workspace'), bare, { recursive: true });
        const system = windows ? path.join(process.env.SystemRoot ?? 'C:\\Windows', 'System32') : '/usr/bin:/bin';
        await runTests({
            vscodeExecutablePath: process.env.VSCODE_EXECUTABLE,
            extensionDevelopmentPath: extensionRoot,
            extensionTestsPath: path.join(__dirname, 'installed.js'),
            extensionTestsEnv: {
                // The key Windows spells `Path`, so it is replaced, not doubled.
                [Object.keys(process.env).find(key => key.toUpperCase() === 'PATH') ?? 'PATH']: system,
                [windows ? 'USERPROFILE' : 'HOME']: home,
                // Keep access to the display when HOME no longer contains the X11 cookie.
                ...(process.platform === 'linux' && process.env.DISPLAY
                    ? { XAUTHORITY: process.env.XAUTHORITY ?? path.join(os.homedir(), '.Xauthority') }
                    : {}),
                CPL_HOME: '',
                CPL_INSTALLED: installed,
            },
            launchArgs: [
                bare,
                '--disable-extensions',
                '--disable-workspace-trust',
                '--user-data-dir',
                path.join(scratch, 'user-data-installed'),
                '--extensions-dir',
                path.join(scratch, 'extensions-installed'),
            ],
        });
    } finally {
        fs.rmSync(scratch, { recursive: true, force: true });
    }
}

main().catch(error => {
    console.error(error);
    process.exit(1);
});
