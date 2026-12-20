#!/usr/bin/env node
/**
 * Extrai do CHANGELOG.md as notas de uma versão, para o corpo da release no GitHub.
 * Falha (código 1) se a seção da versão não existir ou estiver vazia: uma tag sem changelog
 * não deve virar release.
 *
 * Uso: node scripts/release-notes.mjs v0.2.0 > notas.md
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

/** Texto da seção `## [versão]` até a próxima `## `, ou `null` se ausente ou vazia. */
export function extractNotes(changelog, version) {
  const wanted = version.replace(/^v/, "");
  const lines = changelog.split(/\r?\n/);
  const header = (line) => /^## \[/.test(line);
  const start = lines.findIndex((line) => line.startsWith(`## [${wanted}]`));
  if (start === -1) return null;
  let end = lines.findIndex((line, i) => i > start && header(line));
  if (end === -1) end = lines.length;
  const body = lines.slice(start + 1, end).join("\n").trim();
  return body.length > 0 ? body : null;
}

function main() {
  const version = process.argv[2];
  if (!version) {
    console.error("Informe a versão: node scripts/release-notes.mjs v0.2.0");
    process.exit(1);
  }
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  const notes = extractNotes(readFileSync(join(root, "CHANGELOG.md"), "utf8"), version);
  if (notes === null) {
    console.error(`CHANGELOG.md não tem uma seção "## [${version.replace(/^v/, "")}]" com conteúdo.`);
    process.exit(1);
  }
  process.stdout.write(notes + "\n");
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
