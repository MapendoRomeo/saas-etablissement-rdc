/** EN-01-03 : la version déployée se lit dans l'application. */

import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { MenuCompte } from "@/components/shell/menu-compte";
import { formatBuildVersion } from "@/lib/version";
import { rendreEcran, simulerApi } from "../aide/ecran";

describe("version de l'application", () => {
  it("se lit au bas du menu du compte", async () => {
    simulerApi({});
    rendreEcran(<MenuCompte />, { url: "/tableau-de-bord" });
    await userEvent.setup().click(screen.getByRole("button", { name: /compte/i }));
    expect(await screen.findByText(formatBuildVersion())).toBeInTheDocument();
  });

  it("porte la version et l'empreinte données à la construction de l'image", async () => {
    vi.stubEnv("NEXT_PUBLIC_APP_VERSION", "1.4.0");
    vi.stubEnv("NEXT_PUBLIC_GIT_SHA", "0123456789abcdef");
    vi.resetModules();
    const { formatBuildVersion: format } = await import("@/lib/version");
    expect(format()).toBe("Version 1.4.0 · 0123456");
    vi.unstubAllEnvs();
  });
});
