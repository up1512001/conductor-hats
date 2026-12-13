//! Pinned shared-data startup, using the original signed native executable.
//!
//! The stock application and candidate contend on the same Electron lock, but
//! browser session data and the patched bundle identity remain separate.
//! The candidate retains the vendor-signed native executable and its stock
//! native identity. It does not copy, extract or reset credentials. Pin both
//! source fingerprints so a different vendor release is refused.

use std::path::Path;

use super::archive::sha256;

pub(super) const MARKER: &str = "const __hatsSharedData = true;";
const ASAR_HASH: &str = "4c77bdf80cf70cebcd5e2331fceb8e4672fdc13e4405bae28fa4fc09bb22208b";
const NATIVE_HASH: &str = "2966b389a4fc1e396da677082cf196cdd42008e724fe896fe25dd11269b2687e";
const PATHS: &str =
    "var paths = resolveAppPaths({ identifier: identity.identifier, resourceDir });";
const MKDIR: &str = "__hatsCopyFs.mkdirSync(paths.appData, { recursive: true, mode: 0o700 });";
const USER_DATA: &str = ".setPath(\"userData\", paths.appData);";
const SESSION_DATA: &str =
    "var electronDataDir = import_node_path15.default.join(paths.appData, \"electron\");";

fn replace_once(source: String, before: &str, after: &str) -> Result<String, String> {
    if source.matches(before).count() != 1 {
        return Err(format!("unrecognized shared layout anchor: {before}"));
    }
    Ok(source.replacen(before, after, 1))
}

pub(super) fn prepare(stock: &Path) -> Result<(), String> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("shared-data mode supports Apple Silicon macOS only".into());
    }
    super::ensure_stopped(stock)?;
    let home = crate::paths::home().canonicalize().map_err(|e| e.to_string())?;
    let db = home.join("Library/Application Support/com.conductor.app/conductor.db");
    crate::workspace_snapshot::offline(&db)
}

pub(super) fn verify_native(app: &Path, main: &str) -> Result<(), String> {
    if main.matches(MARKER).count() != 1
        || !main.contains("CONDUCTOR_HATS_SHARED_DATA: \"1\"")
        || !main.contains("__hatsSharedPrepare()")
    {
        return Err("invalid shared-data startup guard".into());
    }
    let native = app.join("Contents/Resources/conductor-native-server");
    crate::sign::verify(&native)?;
    if sha256(&std::fs::read(&native).map_err(|e| e.to_string())?)? != NATIVE_HASH {
        return Err("shared copy does not retain the pinned vendor native server".into());
    }
    Ok(())
}

pub(super) fn rewrite(main: &str, stock: &Path) -> Result<String, String> {
    if crate::devapp::plist_get(
        &stock.join("Contents/Info.plist"),
        "CFBundleShortVersionString",
    )
    .as_deref()
        != Some("0.105.0")
    {
        return Err("shared-data candidate supports only the pinned 0.105.0 layout".into());
    }
    let resources = stock.join("Contents/Resources");
    let asar = sha256(&std::fs::read(resources.join("app.asar")).map_err(|e| e.to_string())?)?;
    let native_path = resources.join("conductor-native-server");
    crate::sign::verify(&native_path)?;
    let native = sha256(&std::fs::read(native_path).map_err(|e| e.to_string())?)?;
    if asar != ASAR_HASH || native != NATIVE_HASH {
        return Err("shared-data candidate requires the exact tested ARM64 release".into());
    }
    println!("Shared source fingerprints: ASAR={asar}, native={native}");
    let resources = serde_json::to_string(&resources).map_err(|e| e.to_string())?;
    let setup = r#"
const __hatsSharedData = true;
const __hatsSharedFs = require("original-fs");
const __hatsSharedPath = require("node:path");
const __hatsSharedCrypto = require("node:crypto");
const __hatsStockResources = __STOCK_RESOURCES__;
const __hatsSharedHash = name => __hatsSharedCrypto.createHash("sha256").update(
  __hatsSharedFs.readFileSync(__hatsSharedPath.join(__hatsStockResources, name))
).digest("hex");
const __hatsPrivatePaths = resolveAppPaths({ identifier: identity.identifier, resourceDir });
var paths = resolveAppPaths({ identifier: "com.conductor.app", resourceDir });
function __hatsSharedExit(code, reason) {
  console.error("[hats-shared] " + reason);
  import_electron25.app.exit(code);
  process.exit(code);
}
let __hatsPreflightStage = "stock-asar";
try {
  if (__hatsSharedHash("app.asar") !== "__ASAR_HASH__") {
    __hatsSharedExit(1, "stock-asar-fingerprint-mismatch");
  }
  __hatsPreflightStage = "stock-native-server";
  if (__hatsSharedHash("conductor-native-server") !== "__NATIVE_HASH__") {
    __hatsSharedExit(1, "stock-native-fingerprint-mismatch");
  }
  __hatsPreflightStage = "candidate-native-server";
  const candidateNative = __hatsSharedPath.join(process.resourcesPath, "conductor-native-server");
  const candidateHash = __hatsSharedCrypto.createHash("sha256").update(
    __hatsSharedFs.readFileSync(candidateNative)
  ).digest("hex");
  if (candidateHash !== "__NATIVE_HASH__") {
    __hatsSharedExit(1, "candidate-native-fingerprint-mismatch");
  }
  __hatsPreflightStage = "stock-path-resolution";
  const expectedData = __hatsSharedPath.join(require("node:os").homedir(), "Library/Application Support/com.conductor.app");
  if (paths.appData !== expectedData || paths.appData !== paths.appConfig) {
    __hatsSharedExit(1, "unexpected-stock-path-resolution");
  }
  __hatsPreflightStage = "stock-directory";
  const dataStat = __hatsSharedFs.lstatSync(paths.appData);
  if (!dataStat.isDirectory() || dataStat.isSymbolicLink() ||
      dataStat.uid !== process.getuid() ||
      __hatsSharedFs.realpathSync(paths.appData) !== paths.appData) {
    __hatsSharedExit(1, "unsafe-stock-directory");
  }
  __hatsPreflightStage = "stock-database";
  const dbStat = __hatsSharedFs.lstatSync(__hatsSharedPath.join(paths.appData, "conductor.db"));
  if (!dbStat.isFile() || dbStat.isSymbolicLink() ||
      dbStat.nlink !== 1 || dbStat.uid !== process.getuid()) {
    __hatsSharedExit(1, "unsafe-stock-database");
  }
  for (const suffix of ["-wal", "-shm", "-journal"]) {
    const journal = __hatsSharedPath.join(paths.appData, "conductor.db" + suffix);
    try {
      const stat = __hatsSharedFs.lstatSync(journal);
      if (!stat.isFile() || stat.isSymbolicLink() ||
          stat.nlink !== 1 || stat.uid !== process.getuid()) {
        __hatsSharedExit(1, "unsafe-stock-journal");
      }
    } catch (error) {
      if (error?.code !== "ENOENT") throw error;
    }
  }
  paths.appLog = __hatsPrivatePaths.appLog;
  console.info("[hats-shared] preflight-ok");
} catch (error) {
  __hatsSharedExit(1, "preflight-failed:" + __hatsPreflightStage + ":" + (error?.code || error?.name || "unknown"));
}
function __hatsSharedPrepare() {
  try {
    const db = __hatsSharedPath.join(paths.appData, "conductor.db");
    const files = [db];
    for (const suffix of ["-wal", "-shm", "-journal"]) {
      const file = db + suffix;
      try {
        const stat = __hatsSharedFs.lstatSync(file);
        if (!stat.isFile() || stat.isSymbolicLink() || stat.nlink !== 1 ||
            stat.uid !== process.getuid()) __hatsSharedExit(1, "unsafe-stock-journal");
        files.push(file);
      } catch (error) {
        if (error?.code !== "ENOENT") throw error;
      }
    }
    const owner = require("node:child_process").spawnSync("/usr/sbin/lsof", ["-t", ...files], {
      encoding: "utf8", timeout: 15000
    });
    if (owner.error || owner.status !== 1 || owner.stdout.trim() || owner.stderr.trim()) {
      __hatsSharedExit(1, "stock-database-still-open");
    }
    const privateDir = __hatsPrivatePaths.appData;
    __hatsSharedFs.mkdirSync(privateDir, { recursive: true, mode: 0o700 });
    const browserDir = __hatsSharedPath.join(privateDir, "electron-shared");
    __hatsSharedFs.mkdirSync(browserDir, { recursive: true, mode: 0o700 });
    for (const directory of [privateDir, browserDir]) {
      const stat = __hatsSharedFs.lstatSync(directory);
      if (!stat.isDirectory() || stat.isSymbolicLink() ||
          stat.uid !== process.getuid() ||
          __hatsSharedFs.realpathSync(directory) !== directory) {
        __hatsSharedExit(1, "unsafe-private-directory");
      }
    }
  } catch (error) {
    __hatsSharedExit(1, "shared-preparation-failed:" + (error?.code || error?.name || "unknown"));
  }
}
"#;
    let setup = setup
        .replace("__STOCK_RESOURCES__", &resources)
        .replace("__ASAR_HASH__", &asar)
        .replace("__NATIVE_HASH__", &native);
    let main = replace_once(main.to_string(), PATHS, &setup)?;
    let main = replace_once(main, MKDIR, "")?;
    let main = replace_once(
        main,
        "if (__hatsCopyFs.lstatSync(paths.appData).isSymbolicLink()) throw new Error(\"Hats copy data directory must not be a symlink\");",
        "",
    )?;
    /* Acquire once, using the vendor's exact app instance. The original startup
     * branch checks the result rather than attempting a second acquisition. */
    let main = replace_once(
        main,
        ".requestSingleInstanceLock()",
        ".hasSingleInstanceLock()",
    )?;
    let main = replace_once(
        main,
        USER_DATA,
        ".setPath(\"userData\", paths.appData);\nconsole.info(\"[hats-shared] acquiring-lock\");\nif (!import_electron25.app.requestSingleInstanceLock()) __hatsSharedExit(0, \"lock-rejected\");\nconsole.info(\"[hats-shared] lock-acquired\");\n__hatsSharedPrepare();",
    )?;
    let main = replace_once(
        main,
        "CONDUCTOR_APP_IDENTIFIER: identity.identifier,",
        "CONDUCTOR_APP_IDENTIFIER: \"com.conductor.app\", CONDUCTOR_HATS_SHARED_DATA: \"1\",",
    )?;
    replace_once(
        main,
        SESSION_DATA,
        "var electronDataDir = import_node_path15.default.join(__hatsPrivatePaths.appData, \"electron-shared\");",
    )
}
