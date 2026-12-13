/** Generate a diagnostic renderer probe for the isolated, signed-out CI copy.
 * It uses the vendor's existing bridge, touches only a temporary marker and
 * never requests credentials, network access, a debugger or new permissions.
 */

const marker = process.argv[2];
if (!marker || !marker.startsWith("/") || marker.includes("\n")) {
  throw new Error("expected an absolute marker path");
}

const quote = (value) => "'" + value.replaceAll("'", "'\\''") + "'";
const command = "printf '%s\\n' hats-electron-smoke-ok > " + quote(marker);
console.log(
  "(" + (async function smoke(command) {
    const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
    const until = async (predicate, timeout, description) => {
      const end = Date.now() + timeout;
      while (Date.now() < end) {
        const value = predicate();
        if (value) return value;
        await wait(100);
      }
      throw new Error("Hats Electron smoke: " + description);
    };
    const bridge = window.__CONDUCTOR_DESKTOP_INTERNALS__;
    if (!bridge || typeof bridge.invoke !== "function") {
      throw new Error("Hats Electron smoke: missing desktop invoke bridge");
    }
    await until(() => window.__conductorHats && document.getElementById("cma-style")?.sheet,
      30000, "panel or styles not loaded");
    const trigger = await until(() => document.getElementById("cma-toolbar-btn") ||
      document.getElementById("cma-chip"), 30000, "account control not mounted");
    await until(() => !trigger.hidden && trigger.isConnected, 10000, "account control hidden");
    trigger.click();
    await until(() => {
      const panel = document.querySelector(".cma-panel");
      return panel && panel.querySelectorAll("button.cma-card").length >= 3 &&
        /Claude/i.test(panel.textContent || "") && /Codex/i.test(panel.textContent || "");
    }, 15000, "provider menu did not load");
    const result = await bridge.invoke("execute_shell_command", { shell: "bash", command });
    if (result?.code !== 0) throw new Error("Hats Electron smoke: shell command failed");
  }).toString() + ")(" + JSON.stringify(command) + ").catch(error => console.error(error));"
);
