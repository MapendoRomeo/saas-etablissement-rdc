import { describe, expect, it } from "vitest";

import { formatBuildVersion } from "@/lib/version";

describe("formatBuildVersion", () => {
  it("affiche la version et le début du SHA", () => {
    expect(formatBuildVersion("0.1.0", "abcdef1234567890")).toBe(
      "Version 0.1.0 · abcdef1",
    );
  });

  it("conserve un SHA court ou inconnu tel quel", () => {
    expect(formatBuildVersion("0.1.0", "unknown")).toBe("Version 0.1.0 · unknown");
    expect(formatBuildVersion("0.1.0", "abc1234")).toBe("Version 0.1.0 · abc1234");
  });
});
