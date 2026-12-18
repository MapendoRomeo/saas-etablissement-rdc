import { describe, expect, it } from "vitest";
import { cn } from "@/lib/utils";

describe("cn", () => {
  it("conserve les tailles de texte du design system avec une couleur", () => {
    expect(cn("text-small text-neutral-700")).toBe("text-small text-neutral-700");
    expect(cn("text-caption", "text-danger-600")).toBe(
      "text-caption text-danger-600",
    );
  });

  it("résout les classes conflictuelles", () => {
    expect(cn("bg-brand-700", "bg-brand-600")).toBe("bg-brand-600");
    expect(cn("rounded-md", "rounded-lg")).toBe("rounded-lg");
  });

  it("ignore les valeurs falsy", () => {
    expect(cn("text-small", false && "hidden", undefined, "font-medium")).toBe(
      "text-small font-medium",
    );
  });
});
