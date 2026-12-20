import { describe, expect, it } from "vitest";
import { extractNotes } from "./release-notes.mjs";

const changelog = `# Changelog

## [Unreleased]

### Adicionado
- Algo ainda sem versão.

## [0.2.0] - 2027-01-10

### Corrigido
- Item A.
- Item B.

## [0.1.0]

- Primeira versão.
`;

describe("release-notes", () => {
  it("devolve só a seção da versão pedida, com ou sem o v", () => {
    expect(extractNotes(changelog, "v0.2.0")).toBe("### Corrigido\n- Item A.\n- Item B.");
    expect(extractNotes(changelog, "0.1.0")).toBe("- Primeira versão.");
  });

  it("devolve null para versão inexistente ou seção vazia", () => {
    expect(extractNotes(changelog, "v9.9.9")).toBeNull();
    expect(extractNotes("## [1.0.0]\n\n## [0.9.0]\n- x", "1.0.0")).toBeNull();
  });

  it("não confunde 0.2.0 com 0.2.01 e aceita CRLF", () => {
    expect(extractNotes("## [0.2.01]\n- x", "0.2.0")).toBeNull();
    expect(extractNotes("## [1.0.0]\r\n- a\r\n\r\n## [0.9.0]\r\n- b", "1.0.0")).toBe("- a");
  });
});
