/** Read-only inspection of an Electron ASAR. Prints metadata and narrowly scoped
 * interface names, not source code, credentials, or bundled third-party files.
 */

import { openSync, readSync, closeSync, fstatSync } from "node:fs";

const file = process.argv[2];
if (!file) throw new Error("usage: inspect-electron.mjs path/to/app.asar");

const fd = openSync(file, "r");
try {
  const size = fstatSync(fd).size;
  const prefix = Buffer.alloc(16);
  if (readSync(fd, prefix, 0, 16, 0) !== 16) throw new Error("short ASAR header");
  const headerSize = prefix.readUInt32LE(4);
  const jsonSize = prefix.readUInt32LE(12);
  if (headerSize < 8 || headerSize > 64 * 1024 * 1024 ||
      jsonSize > headerSize - 8 || 8 + headerSize > size) {
    throw new Error("invalid ASAR header");
  }
  const raw = Buffer.alloc(jsonSize);
  if (readSync(fd, raw, 0, jsonSize, 16) !== jsonSize) throw new Error("short ASAR JSON");
  const header = JSON.parse(raw.toString("utf8"));
  const entries = new Map();
  function walk(node, parent = "") {
    for (const [name, item] of Object.entries(node.files ?? {})) {
      const path = parent ? parent + "/" + name : name;
      if (item.files) walk(item, path);
      else entries.set(path, item);
    }
  }
  walk(header);
  function read(path) {
    const entry = entries.get(path);
    if (!entry || entry.unpacked || entry.link || entry.size > 24 * 1024 * 1024) return "";
    const offset = Number(entry.offset);
    const start = 8 + headerSize + offset;
    if (!Number.isSafeInteger(offset) || offset < 0 ||
        !Number.isSafeInteger(entry.size) || entry.size < 0 || start + entry.size > size) {
      throw new Error("invalid entry bounds: " + path);
    }
    const data = Buffer.alloc(entry.size);
    if (readSync(fd, data, 0, entry.size, start) !== entry.size) throw new Error("short ASAR entry");
    return data.toString("utf8");
  }

  if (process.argv.includes("--layout-only")) {
    const main = read("main.cjs");
    const find = (pattern) => [...main.matchAll(pattern)].map(match => match.index);
    const routes = new Set();
    for (const path of entries.keys()) {
      if (!path.startsWith("frontend/assets/") || !path.endsWith(".js")) continue;
      const source = read(path);
      for (const match of source.matchAll(/\/(?:project|projects|repository|repositories)\/\$[A-Za-z][A-Za-z0-9_]*\/(?:workspace|workspaces)\/\$[A-Za-z][A-Za-z0-9_]*/g)) {
        routes.add(match[0]);
      }
    }
    console.log("Electron layout metadata", JSON.stringify({
      singleInstanceLockCalls: find(/\.requestSingleInstanceLock\s*\(/g),
      secondInstanceHandlers: find(/["']second-instance["']/g),
      userDataSetup: find(/\.setPath\s*\(\s*["']userData["']/g),
      sessionDataSetup: find(/\.setPath\s*\(\s*["']sessionData["']/g),
      appReadyCalls: find(/\.whenReady\s*\(/g),
      nativeServerStarts: find(/\b(?:startNativeServer|launchNativeServer|spawnNativeServer)\s*\(/g),
      identitySetup: main.indexOf("var identity = resolveIdentity();"),
      projectWorkspaceRoutes: [...routes].sort(),
    }));
  } else {
  const pkg = JSON.parse(read("package.json"));
  console.log(JSON.stringify({
    archiveBytes: size,
    entries: entries.size,
    name: pkg.name,
    version: pkg.version,
    main: pkg.main,
    productName: pkg.productName,
    dependencies: Object.keys(pkg.dependencies ?? {}),
    unpackedCount: [...entries.values()].filter(item => item.unpacked).length,
    integrityCount: [...entries.values()].filter(item => item.integrity).length,
  }, null, 2));

  const relevant = [...entries.keys()].filter(path =>
    !path.startsWith("node_modules/") && /(?:\.html$|\.js$|\.cjs$|\.mjs$|\.json$)/.test(path)
  );
  console.log("Renderer, main and preload candidates:");
  for (const path of relevant.filter(p =>
    /(?:preload|renderer|main|index|electron|package\.json)/i.test(p)
  ).slice(0, 90)) {
    console.log(path, entries.get(path).size);
  }
  const interfaces = [
    /(?:exposeInMainWorld|ipcMain\.handle|ipcRenderer\.invoke)\s*\(\s*["'`]([A-Za-z0-9_:./-]{1,100})["'`]/g,
    /\b(?:execute_shell_command|executeShellCommand|claudePath|codexPath|claude_path|codex_path|userData|setPath|setName|setAppUserModelId|setAsDefaultProtocolClient|loadFile|loadURL|autoUpdater|contextIsolation|nodeIntegration|sandbox)\b/g,
  ];
  const priority = [pkg.main, 'preload.cjs', 'frontend/index.html', ...relevant.filter(path => path.startsWith('frontend/assets/main-'))];
  for (const path of new Set([...priority, ...relevant])) {
    const source = read(path);
    if (!source) continue;
    const found = [...new Set(interfaces.flatMap(re =>
      [...source.matchAll(re)].map(match => match[1] ?? match[0])
    ))];
    if (found.length && (priority.includes(path) || found.some(name => /shell|claudePath|codexPath|executeShell/i.test(name)))) console.log("interfaces", path, JSON.stringify(found.slice(0, 100)));
    if (priority.includes(path)) {
      const probes = [
        /\b(?:execute_shell_command|executeShellCommand|exposeInMainWorld|ipcMain\.handle|ipcRenderer\.invoke|setPath|setName|setAsDefaultProtocolClient|userData|appData|preload|contextIsolation|nodeIntegration|sandbox|autoUpdater|conductor-native-server|CONDUCTOR_[A-Z_]+|com\.conductor\.app|claudePath|codexPath|claude_path|codex_path|settings\.toml|conductor\.db)\b/g,
      ];
      const counts = new Map();
      for (const re of probes) for (const hit of source.matchAll(re)) {
        const name = hit[0];
        counts.set(name, (counts.get(name) ?? 0) + 1);
        if (counts.get(name) > 3) continue;
        const before = source.slice(Math.max(0, hit.index - 48), hit.index);
        const after = source.slice(hit.index + name.length, hit.index + name.length + 96);
        const shape = (before + name + after).replace(/[\r\n]+/g, " ");
        if (/key|token|secret|password|auth/i.test(shape)) continue;
        console.log("probe", path, JSON.stringify(shape));
      }
      console.log("counts", path, JSON.stringify(Object.fromEntries(counts)));
    }
    if (path.endsWith(".html")) {
      const scripts = [...source.matchAll(/<script\b[^>]*\bsrc=["']([^"']+)["']/g)]
        .map(match => match[1]).filter(value => /^[A-Za-z0-9_./-]+$/.test(value));
      console.log("html scripts", path, JSON.stringify(scripts));
    }
  }
  const structural = {
    "main.cjs": [
      "function resolveIdentity", "function readIdentity", "function packagedIdentity",
      "var identity =", "const identity =", "function getAppIdentity", "function resolveAppIdentity",
      "function createIdentity", "function buildIdentity", "function identityFor",
      "function installIpc", "var APP_ORIGIN_URL", "var IPC_INVOKE",
      "function nativeServerEnv", "function systemDirs", "function createPaths",
      "function frontendSource", "function resolveChannel", "function distributionChannel",
    ],
    "preload.cjs": [
      "function installDesktopBridge", "function readBootstrap", "var IPC_INVOKE",
      "exposeInMainWorld", "__TAURI_INTERNALS__", "__TAURI__", "__CONDUCTOR", "contextBridge",
    ],
    "frontend/assets/main-DcdccCQA.js": [
      "__TAURI_INTERNALS__", "__TAURI__", "__CONDUCTOR", "window.conductor",
      "window.desktop", "window.electron", "execute_shell_command",
    ],
  };
  for (const [path, needles] of Object.entries(structural)) {
    const source = read(path);
    for (const needle of needles) {
      const at = source.indexOf(needle);
      if (at < 0) continue;
      const end = Math.min(source.length, at + (path === "main.cjs" || needle === "function installDesktopBridge" ? 1250 : 300));
      const snippet = source.slice(at, end).replace(/[\r\n]+/g, " ");
      console.log("structure", path, needle, JSON.stringify(snippet));
    }
  }
  const html = read("frontend/index.html");
  console.log("html shape", JSON.stringify({
    head: html.includes("</head>"),
    body: html.includes("</body>"),
    cspMeta: /Content-Security-Policy/i.test(html),
  }));
  const entriesForIdentity = ["main.cjs", "preload.cjs", "frontend/index.html"];
  for (const path of entriesForIdentity) {
    const item = entries.get(path);
    console.log("integrity metadata", path, JSON.stringify(item.integrity));
  }
  }
} finally {
  closeSync(fd);
}
