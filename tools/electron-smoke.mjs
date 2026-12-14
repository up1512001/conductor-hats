/** Generate a diagnostic renderer probe for a signed-out CI copy.
 * It uses the vendor's existing bridge, touches only temporary status markers
 * and never requests credentials, a debugger or new permissions.
 */

const marker = process.argv[2];
const mode = process.argv[3] ?? "isolated";
if (mode !== "isolated" && mode !== "shared") throw new Error("invalid data mode");
if (!marker || !marker.startsWith("/") || marker.includes("\n")) {
  throw new Error("expected an absolute marker path");
}

console.log(
  "(" + (async function smoke(marker, mode) {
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
    const assertHealthy = () => {
      const text = document.body?.innerText || "";
      const fatal = [
        "Part of Conductor stopped unexpectedly",
        "Failed to start agents",
        "The runner exited during startup",
        "Failed to start authentication",
        "Authentication failed",
        "Couldn't start sign-in",
      ];
      if (fatal.some(message => text.includes(message))) {
        throw new Error("Hats Electron smoke: native startup or authentication error is visible");
      }
    };
    await stage("bridge-ok");
    await until(() => window.__conductorHats &&
      document.querySelector('script[src="/hats-panel.js"]') &&
      document.querySelector('script[src="/hats-guard.js"]') &&
      document.getElementById("cma-style")?.sheet,
      30000, "installed panel or styles not loaded");
    if (!!document.querySelector('meta[name="hats-data-mode"][content="shared"]') !== (mode === "shared")) {
      throw new Error("Hats Electron smoke: wrong data mode marker");
    }
    assertHealthy();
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
        panel.querySelector("button.cma-add") &&
        panel.querySelector(".cma-slot .cma-name")?.textContent === "Smoke-profile",
        10000, "provider view or signed-out account did not load");
      const signin = panel.querySelector("button.cma-signin");
      if (!signin) throw new Error("Hats Electron smoke: signed-out action missing");
      signin.click();
      await until(() => panel.querySelector(".cma-form .cma-name")?.textContent === "Sign in to Smoke-profile",
        10000, "existing-account sign-in form missing");
      panel.querySelector("button.cma-back").click();
      await until(() => panel.querySelectorAll("button.cma-card").length >= 3,
        10000, "provider back navigation failed");
      Array.from(panel.querySelectorAll("button.cma-card"))
        .find(node => node.querySelector(".cma-name")?.textContent === provider).click();
      panel.querySelector("button.cma-add").click();
      const input = panel.querySelector(".cma-form input");
      if (!input) throw new Error("Hats Electron smoke: add-account form missing");
      input.value = "invalid/name";
      panel.querySelector(".cma-form button.cma-go").click();
      await until(() => panel.querySelector(".cma-form .cma-note")?.textContent.includes("Letters, digits"),
        10000, "invalid profile not rejected");
      panel.querySelector("button.cma-back").click();
      await until(() => panel.querySelectorAll("button.cma-card").length >= 3,
        10000, "provider back navigation failed");
    }
    await stage("account-forms-ok");
    const toggle = (label) => Array.from(panel.querySelectorAll("button.cma-card"))
      .find(node => node.querySelector(".cma-name")?.textContent === label);
    toggle("Turn routing off").click();
    await until(() => toggle("Turn routing on"), 15000, "routing was not disabled");
    toggle("Turn routing on").click();
    await until(() => toggle("Turn routing off"), 15000, "routing was not re-enabled");
    await stage("routing-toggle-ok");
    const mobile = await until(() => document.getElementById("cma-mobile-btn"),
      10000, "mobile access control missing");
    mobile.click();
    await until(() => {
      const view = document.querySelector(".cma-panel");
      return view?.querySelector(".cma-title")?.textContent.includes("Mobile access") &&
        view.textContent.includes("Open a workspace");
    }, 10000, "signed-out mobile access view missing");
    assertHealthy();
    if (mode === "isolated") {
      const signup = await until(() => {
        assertHealthy();
        return Array.from(document.querySelectorAll("button")).find(node =>
          !node.disabled && node.getClientRects().length > 0 &&
          node.innerText.trim() === "Sign up"
        );
      }, 30000, "vendor sign-up button unavailable");
      await stage("signup-starting");
      signup.click();
      await until(() => {
        assertHealthy();
        return document.body?.innerText.includes("Finish signing in");
      }, 30000, "vendor authentication did not reach the browser handoff state");
      await stage("signup-start-ok");
      await wait(2000);
      assertHealthy();
    }
    await stage("hats-electron-smoke-ok");
  }).toString() + ")(" + JSON.stringify(marker) + "," + JSON.stringify(mode) + ").catch(error => console.error(error));"
);
