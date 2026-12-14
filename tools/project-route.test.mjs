/** Exercise the same route matcher included in the injected renderer bundle. */

import assert from "node:assert/strict";
import { test } from "node:test";
import { projectWorkspacePath } from "../src/panel/router.ts";

function installRoutes(paths) {
  globalThis.self = {
    __TSR_ROUTER__: {
      routesByPath: Object.fromEntries(paths.map((path) => [path, {}])),
    },
  };
}

test("uses an exact project workspace route exposed by the desktop router", () => {
  installRoutes(["/project/$projectId/workspace/$localWorkspaceId"]);
  assert.equal(projectWorkspacePath("project-one", "workspace-two"),
    "/project/project-one/workspace/workspace-two");

  installRoutes(["/projects/$projectId/workspaces/$workspaceId"]);
  assert.equal(projectWorkspacePath("a/b", "c/d"),
    "/projects/a%2Fb/workspaces/c%2Fd");
});

test("never substitutes a project identifier into a legacy repository route", () => {
  installRoutes(["/repository/$repositoryId/workspace/$localWorkspaceId"]);
  assert.equal(projectWorkspacePath("project-one", "workspace-two"), null);
});

test("unknown, ambiguous and unavailable router layouts fail closed", () => {
  installRoutes([
    "/project/$projectId/workspace/$localWorkspaceId",
    "/projects/$projectId/workspaces/$workspaceId",
  ]);
  assert.equal(projectWorkspacePath("project-one", "workspace-two"), null);
  installRoutes([]);
  assert.equal(projectWorkspacePath("project-one", "workspace-two"), null);
  delete globalThis.self;
  assert.equal(projectWorkspacePath("project-one", "workspace-two"), null);
});
