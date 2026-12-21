import { readFileSync } from "node:fs";
import type { Plugin } from "vite";

type PackageLock = {
  packages: Record<string, {
    dependencies?: Record<string, string>;
    devDependencies?: Record<string, string>;
    version?: string;
    license?: string;
  }>;
};

function buildCredits() {
  const lock = JSON.parse(
    readFileSync(new URL("../package-lock.json", import.meta.url), "utf8"),
  ) as PackageLock;
  const manifest = lock.packages[""];
  const npmCredits = Object.keys({ ...manifest.dependencies, ...manifest.devDependencies })
    .map((name) => {
      const pkg = lock.packages["node_modules/" + name];
      return { name, version: pkg.version, license: pkg.license, url: "https://www.npmjs.com/package/" + name };
    });

  const cargoLock = readFileSync(new URL("../src-tauri/Cargo.lock", import.meta.url), "utf8");
  const app = cargoLock.split(/^\[\[package\]\]\s*$/m)
    .find((section) => /^name = "scriblers"$/m.test(section));
  const dependencies = app?.match(/^dependencies = \[([\s\S]*?)^\]/m)?.[1];
  if (!dependencies) throw new Error("Could not find the Scriblers package in Cargo.lock");
  const versions = new Map(
    Array.from(cargoLock.matchAll(/^name = "([^"]+)"\r?\nversion = "([^"]+)"/gm),
      ([, name, version]) => [name, version]),
  );
  const rustCredits = Array.from(dependencies.matchAll(/"([^"]+)"/g), ([, dependency]) => {
    const [name, version] = dependency.split(" ");
    return {
      name,
      version: version ?? versions.get(name),
      license: /^(tauri(?:-[\w-]+)?|serde|serde_json)$/.test(name) ? "MIT OR Apache-2.0" : undefined,
      url: "https://crates.io/crates/" + name,
    };
  });

  return [...npmCredits, ...rustCredits, {
    name: "shadcn/ui",
    version: undefined,
    license: "MIT",
    url: "https://github.com/shadcn-ui/ui",
  }].sort((a, b) => a.name.localeCompare(b.name, "en"));
}

export function openSourceCredits(): Plugin {
  const id = "virtual:open-source-credits.json";
  const resolvedId = "\0" + id;
  return {
    name: "scriblers-open-source-credits",
    resolveId(source) {
      if (source === id) return resolvedId;
    },
    load(source) {
      if (source === resolvedId) return JSON.stringify(buildCredits());
    },
  };
}
