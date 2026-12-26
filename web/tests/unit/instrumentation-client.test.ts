import { expect, it, vi } from "vitest";
import { z } from "zod";

it("contrôle les formulaires sans jamais évaluer de code, que la politique de sécurité interdit", async () => {
  await import("@/instrumentation-client");
  const evaluer = vi.spyOn(globalThis, "Function");
  const schema = z.object({ nom: z.string().min(1), age: z.number().optional() });
  expect(schema.safeParse({ nom: "Kabeya", age: 12 }).success).toBe(true);
  expect(schema.safeParse({ nom: "" }).success).toBe(false);
  expect(evaluer).not.toHaveBeenCalled();
  evaluer.mockRestore();
});
