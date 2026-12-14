/** Guard the copied application's updater and preserve the existing sign-in handover.
 * Do not change Electron's sandbox, permissions, or minimum-version check.
 */

import { opensSignIn, quietly } from "./signin.js";

const CHECK = "plugin:updater|check";
const REFUSED = new Set([
  "plugin:updater|download",
  "plugin:updater|install",
  "plugin:updater|download_and_install",
]);

export function installElectronGuards(): void {
  const bridge = window.__CONDUCTOR_DESKTOP_INTERNALS__;
  if (!bridge?.invoke) return;
  const invoke = bridge.invoke.bind(bridge);
  try {
    bridge.invoke = async (cmd, args, options) => {
      if (cmd === CHECK) return null;
      if (REFUSED.has(cmd)) throw new Error("Hats copies update through hats repatch");
      if (cmd === "plugin:opener|open_url" && opensSignIn(JSON.stringify(args ?? {}))) {
        await quietly("signin --begin");
      }
      const sent = invoke(cmd, args, options);
      if (cmd === "plugin:http|fetch" &&
          typeof args?.url === "string" &&
          args.url.includes("/api/desktop-auth/token")) {
        void sent.finally(() => quietly("signin --end")).catch(() => undefined);
      }
      return sent;
    };
  } catch {
    console.warn("[hats] Electron desktop bridge is not writable; sign in manually");
  }
}
