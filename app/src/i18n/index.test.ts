import { describe, expect, it } from "vitest";
import { resolveLang } from ".";

describe("resolveLang", () => {
  it("follows the system until a language is chosen", () => {
    expect(resolveLang("auto", "pt-BR")).toBe("pt");
    expect(resolveLang("auto", "pt-PT")).toBe("pt");
    expect(resolveLang("auto", "de-DE")).toBe("en");
    expect(resolveLang(undefined, "pt-BR")).toBe("pt");
  });

  it("puts the choice over the system", () => {
    expect(resolveLang("en", "pt-BR")).toBe("en");
    expect(resolveLang("pt-BR", "en-US")).toBe("pt");
  });
});
