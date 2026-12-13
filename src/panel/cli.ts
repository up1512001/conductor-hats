/**
 * Talking to hats through Conductor's own `execute_shell_command`,
 * which the webview can invoke without the invoke key.
 */

const CLI = '"${CONDUCTOR_ACCOUNTS_ROOT:-$HOME/.conductor-accounts}/bin/hats"';

export interface DesktopInternals {
  invoke?: (
    cmd: string,
    args?: Record<string, unknown>,
    options?: unknown
  ) => Promise<unknown>;
}

interface ShellResult {
  code?: number;
  stdout?: string;
  stderr?: string;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: DesktopInternals;
    __CONDUCTOR_DESKTOP_INTERNALS__?: DesktopInternals;
    __conductorHats?: { version: string };
    __conductorHatsDebug?: boolean;
  }
}

export function log(...parts: unknown[]): void {
  if (window.__conductorHatsDebug) {
    console.log("[multi-account]", ...parts);
  }
}

export function sh(command: string): Promise<string> {
  const electron = window.__CONDUCTOR_DESKTOP_INTERNALS__;
  const internals = electron ?? window.__TAURI_INTERNALS__;
  if (!internals || !internals.invoke) {
    return Promise.reject(new Error("no Conductor desktop bridge"));
  }
  const args = electron
    ? { shell: "bash", command }
    : { shell: "/bin/zsh", command, noRcs: true };
  return Promise.resolve()
    .then(() => internals.invoke!("execute_shell_command", args))
    .then((result) => {
      const r = result as ShellResult | null;
      if (!r || r.code !== 0) {
        throw new Error((r?.stderr || "").trim() || "exit " + (r?.code ?? "unknown"));
      }
      return (r.stdout || "").trim();
    });
}

/** The archive records the data mode before the panel or boot guard runs. */
export function sharedDataMode(): boolean {
  return !!window.__CONDUCTOR_DESKTOP_INTERNALS__ &&
    document.querySelector('meta[name="hats-data-mode"][content="shared"]') !== null;
}

export function acct(args: string): Promise<string> {
  const shared = sharedDataMode();
  const appId = shared ? "com.conductor.app" : "com.conductor.app.hats";
  const copyData = '"$HOME/Library/Application Support/' + appId + '"';
  const scope = window.__CONDUCTOR_DESKTOP_INTERNALS__
    ? "CONDUCTOR_APP_IDENTIFIER=" + appId + " CONDUCTOR_APP_DATA_DIR=" +
      copyData + " CONDUCTOR_DB=" + copyData + "/conductor.db " +
      "CONDUCTOR_HATS_SHARED_DATA=" + (shared ? "1" : "0") + " "
    : "";
  return sh(scope + CLI + " " + args);
}

/** Shell-quote a value. Workspace paths come from a database and can be anything. */
export function q(s: string): string {
  return "'" + String(s).replace(/'/g, "'\\''") + "'";
}

export function cliPath(): string {
  return CLI;
}

export function message(e: unknown): string {
  if (e instanceof Error) return e.message;
  return String(e);
}
