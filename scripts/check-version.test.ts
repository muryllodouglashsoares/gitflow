import { describe, expect, it } from "vitest";
import { cargoPackageVersion, findVersionProblems } from "./check-version.mjs";

const cargo = (name: string, version: string) => `[package]\nname = "${name}"\nversion = "${version}"\n`;
const lockOf = (v: string, root = v) =>
  JSON.stringify({ version: v, packages: { "": { version: root } } });

function files(over: Record<string, string> = {}) {
  return {
    packageJson: JSON.stringify({ version: "1.2.3" }),
    packageLock: lockOf("1.2.3"),
    rootCargo: cargo("gitflow-desktop", "1.2.3"),
    gitCoreCargo: cargo("gitflow-git", "1.2.3"),
    cargoLock:
      '[[package]]\nname = "gitflow-desktop"\nversion = "1.2.3"\n\n[[package]]\nname = "gitflow-git"\nversion = "1.2.3"\n',
    ...over,
  };
}

describe("check-version", () => {
  it("aceita versões consistentes, com e sem tag", () => {
    expect(findVersionProblems(files(), undefined)).toEqual([]);
    expect(findVersionProblems(files(), "v1.2.3")).toEqual([]);
  });

  it("aponta cada arquivo com versão diferente", () => {
    const problems: string[] = findVersionProblems(
      files({ rootCargo: cargo("gitflow-desktop", "1.2.4"), packageLock: lockOf("1.2.3", "1.0.0") }),
      undefined,
    );
    expect(problems).toHaveLength(2);
    expect(problems.join("\n")).toMatch(/src-tauri\/Cargo\.toml: 1\.2\.4/);
    expect(problems.join("\n")).toMatch(/packages\[''\]\): 1\.0\.0/);
  });

  it("recusa uma tag diferente da versão do produto ou fora do formato", () => {
    expect(findVersionProblems(files(), "v1.2.4").join()).toMatch(/não corresponde/);
    expect(findVersionProblems(files(), "release-1").join()).toMatch(/vX\.Y\.Z/);
  });

  it("recusa versão do produto inválida e Cargo.lock desatualizado", () => {
    expect(findVersionProblems(files({ packageJson: JSON.stringify({ version: "1.2" }) }), undefined).join()).toMatch(
      /inválida/,
    );
    const stale = '[[package]]\nname = "gitflow-desktop"\nversion = "1.2.2"\n';
    expect(findVersionProblems(files({ cargoLock: stale }), undefined).join()).toMatch(/Cargo\.lock/);
  });

  it("lê a versão do pacote certo mesmo com CRLF", () => {
    expect(cargoPackageVersion('name = "a"\r\nversion = "9.9.9"\r\n', "a")).toBe("9.9.9");
    expect(cargoPackageVersion('name = "b"\nversion = "1.0.0"\n', "a")).toBeNull();
  });
});
