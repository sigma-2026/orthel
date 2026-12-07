/**
 * Zero-dependency Node 22 ESM hook allowing `node --test` to import TypeScript
 * workspace source modules directly (mapping `.js` -> `.ts` and workspace aliases).
 */
import fs from "node:fs";
import module from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const ROOT_DIR = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

const WORKSPACE_ENTRIES = {
  orthel: pathToFileURL(path.join(ROOT_DIR, "packages/orthel/src/index.ts")).href,
  "@orthel/elk-compat": pathToFileURL(path.join(ROOT_DIR, "packages/elk-compat/src/index.ts")).href,
  "@orthel/react-flow": pathToFileURL(path.join(ROOT_DIR, "packages/react-flow/src/index.ts")).href,
};

let installed = false;

export function registerTsWorkspaceLoader() {
  if (installed) return;
  installed = true;

  module.registerHooks({
    resolve(specifier, context, nextResolve) {
      if (specifier in WORKSPACE_ENTRIES) {
        return { url: WORKSPACE_ENTRIES[specifier], shortCircuit: true };
      }

      if (specifier.endsWith(".js") && context.parentURL?.startsWith("file://")) {
        const parentDir = path.dirname(fileURLToPath(context.parentURL));
        const tsCandidate = path.resolve(parentDir, specifier.slice(0, -3) + ".ts");
        if (fs.existsSync(tsCandidate)) {
          return { url: pathToFileURL(tsCandidate).href, shortCircuit: true };
        }
      }

      return nextResolve(specifier, context);
    },
  });
}

registerTsWorkspaceLoader();
