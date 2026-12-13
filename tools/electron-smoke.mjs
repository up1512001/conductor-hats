/** Generate a diagnostic renderer probe for the isolated, signed-out CI copy.
 * It uses the vendor's existing bridge, touches only temporary status markers
 * and never requests credentials, a debugger or new permissions.
 */

const marker = process.argv[2];
if (!marker || !marker.startsWith("/") || marker.includes("\n")) {
  throw new Error("expected an absolute marker path");
}

console.log(
  "(" + (async function smoke(marker) {
    const quote = (value) => "'" + value.replaceAll("'", "'\\''") + "'";
    const bridge = window.__CONDUCTOR_DESKTOP_INTERNALS__;
    if (!bridge || typeof bridge.invoke !== "function") {
      throw new Error("Hats Electron smoke: missing desktop invoke bridge");
    }
    const stage = async (name) => {
      const command = "printf '%s\\n' " + quote(name) + " > " + quote(marker);
      const result = await bridge.invoke("execute_shell_command", { shell: "bash", command });
      if (result?.code !== 0) throw new Error("Hats Electron smoke: shell command failed");
      console.info("Hats Electron smoke: " + name);
    };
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
    await stage("bridge-ok");
    await until(() => window.__conductorHats &&
      document.querySelector('script[src="/hats-panel.js"]') &&
      document.querySelector('script[src="/hats-guard.js"]') &&
      document.getElementById("cma-style")?.sheet,
      30000, "installed panel or styles not loaded");
    await stage("panel-loaded");
    const trigger = await until(() => {
      const node = document.getElementById("cma-toolbar-btn") ||
        document.getElementById("cma-chip");
      return node && !node.hidden && node.isConnected && node;
    }, 30000, "account control not mounted");
    trigger.click();
    const panel = await until(() => {
      const node = document.querySelector(".cma-panel");
      return node && node.querySelectorAll("button.cma-card").length >= 3 &&
        /Claude/i.test(node.textContent || "") && /Codex/i.test(node.textContent || "") && node;
    }, 15000, "provider menu did not load");
    await stage("providers-loaded");
    for (const provider of ["Claude Code", "Codex"]) {
      const card = Array.from(panel.querySelectorAll("button.cma-card"))
        .find(node => node.querySelector(".cma-name")?.textContent === provider);
      if (!card) throw new Error("Hats Electron smoke: missing provider " + provider);
      card.click();
      await until(() => panel.querySelector(".cma-title")?.textContent.includes(provider) &&
        panel.querySelector("button.cma-add"), 3000, "provider view did not load");
      panel.querySelector("button.cma-back").click();
      await until(() => panel.querySelectorAll("button.cma-card").length >= 3,
        3000, "provider back navigation failed");
    }
    await stage("hats-electron-smoke-ok");
  }).toString() + ")(" + JSON.stringify(marker) + ").catch(error => console.error(error));"
);
