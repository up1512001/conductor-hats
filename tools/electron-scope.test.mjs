/** The renderer must use the correct database even when a shell drops app env. */

import assert from "node:assert/strict";
import { test } from "node:test";
import { acct, sharedDataMode } from "../src/panel/cli.ts";

test("shared and isolated renderer commands select only their own data source", async () => {
  for (const shared of [false, true]) {
    let command = "";
    globalThis.window = {
      __CONDUCTOR_DESKTOP_INTERNALS__: {
        invoke: async (_name, args) => {
          command = args.command;
          return { code: 0, stdout: "" };
        },
      },
    };
    globalThis.document = { querySelector: () => shared ? {} : null };
    assert.equal(sharedDataMode(), shared);
    await acct("workspaces");
    const id = shared ? "com.conductor.app" : "com.conductor.app.hats";
    assert.ok(command.startsWith("CONDUCTOR_APP_IDENTIFIER=" + id + " "));
    assert.ok(command.includes('CONDUCTOR_DB="$HOME/Library/Application Support/' + id + '"/conductor.db'));
    assert.ok(command.includes("CONDUCTOR_HATS_SHARED_DATA=" + (shared ? "1" : "0") + " "));
  }
  delete globalThis.window;
  delete globalThis.document;
});
