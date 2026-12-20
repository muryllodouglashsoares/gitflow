#!/usr/bin/env node
/**
 * Garante que a versão do produto é a mesma em todos os lugares onde ela aparece e, quando
 * informada, que corresponde à tag da release (`vX.Y.Z`).
 *
 * Uso:
 *   node scripts/check-version.mjs            # confere só a consistência entre arquivos
 *   node scripts/check-version.mjs v0.2.0     # confere também a tag
 *
 * A fonte da versão do instalador é o `package.json` (`tauri.conf.json` aponta para ele).
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;

/** Versão de um pacote dentro de um Cargo.toml (`[package]`) ou Cargo.lock (`[[package]]`). */
export function cargoPackageVersion(text, name) {
  const pattern = new RegExp(`name = "${name}"\\r?\\nversion = "([^"]+)"`);
  return text.match(pattern)?.[1] ?? null;
}

/**
 * @param {{packageJson: string, packageLock: string, rootCargo: string, gitCoreCargo: string,
 *          cargoLock: string}} files conteúdo bruto dos arquivos
 * @param {string | undefined} tag tag da release (com ou sem o "v")
 * @returns {string[]} problemas encontrados (vazio = tudo consistente)
 */
export function findVersionProblems(files, tag) {
  const lock = JSON.parse(files.packageLock);
  const versions = {
    "package.json": JSON.parse(files.packageJson).version,
    "package-lock.json": lock.version,
    "package-lock.json (packages[''])": lock.packages?.[""]?.version,
    "src-tauri/Cargo.toml": cargoPackageVersion(files.rootCargo, "gitflow-desktop"),
    "src-tauri/git-core/Cargo.toml": cargoPackageVersion(files.gitCoreCargo, "gitflow-git"),
    "Cargo.lock (gitflow-desktop)": cargoPackageVersion(files.cargoLock, "gitflow-desktop"),
    "Cargo.lock (gitflow-git)": cargoPackageVersion(files.cargoLock, "gitflow-git"),
  };

  const problems = [];
  const reference = versions["package.json"];
  if (!reference || !SEMVER.test(reference)) {
    problems.push(`package.json: versão ausente ou inválida (${reference ?? "nenhuma"}); use X.Y.Z.`);
    return problems;
  }
  for (const [where, version] of Object.entries(versions)) {
    if (version !== reference) {
      problems.push(`${where}: ${version ?? "não encontrada"} (esperado ${reference}, a do package.json).`);
    }
  }
  if (tag !== undefined) {
    const wanted = tag.replace(/^v/, "");
    if (!SEMVER.test(wanted)) {
      problems.push(`Tag "${tag}" não segue o formato vX.Y.Z.`);
    } else if (wanted !== reference) {
      problems.push(`Tag ${tag} não corresponde à versão do produto (${reference}).`);
    }
  }
  return problems;
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  const read = (path) => readFileSync(join(root, path), "utf8");
  const problems = findVersionProblems(
    {
      packageJson: read("package.json"),
      packageLock: read("package-lock.json"),
      rootCargo: read("src-tauri/Cargo.toml"),
      gitCoreCargo: read("src-tauri/git-core/Cargo.toml"),
      cargoLock: read("src-tauri/Cargo.lock"),
    },
    process.argv[2],
  );
  if (problems.length > 0) {
    console.error("Versões inconsistentes:\n" + problems.map((p) => `  - ${p}`).join("\n"));
    process.exit(1);
  }
  console.log(`Versões consistentes${process.argv[2] ? ` com a tag ${process.argv[2]}` : ""}.`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
