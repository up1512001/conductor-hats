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
  for (const path of relevant.slice(0, 300)) {
    const source = read(path);
    if (!source) continue;
    const found = [...new Set(interfaces.flatMap(re =>
      [...source.matchAll(re)].map(match => match[1] ?? match[0])
    ))];
    if (found.length) console.log("interfaces", path, JSON.stringify(found.slice(0, 100)));
    if (path.endsWith(".html")) {
      const scripts = [...source.matchAll(/<script\b[^>]*\bsrc=["']([^"']+)["']/g)]
        .map(match => match[1]).filter(value => /^[A-Za-z0-9_./-]+$/.test(value));
      console.log("html scripts", path, JSON.stringify(scripts));
    }
  }
} finally {
  closeSync(fd);
}
