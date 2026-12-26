/** Vérifier un bulletin imprimé (UX-RCP-03) : la page publique et son relais. */

import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { GET } from "@/app/api/report-card-verifications/[code]/route";
import { metadata } from "@/app/(public)/verifier/[code]/page";
import type { BulletinVerifie } from "@/features/reportcard/types";
import { VerificationBulletin } from "@/features/reportcard/verification";
import { rendreEcran, simulerApi } from "../aide/ecran";

const CODE = "0f8fad5bd9cb469fa16570867728950e";
const ROUTE = `GET /api/report-card-verifications/${CODE}`;

const VERIFIE: BulletinVerifie = {
  status: "authentic",
  school: "Institut Lumière",
  year: "2026-2027",
  period: "Semestre 1",
  class: "1re Électronique A",
  number: "BUL-2026-00001",
  issued_on: "2026-12-20",
  percentage: "73.9",
  student_initials: "K. A.",
};

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe("page de vérification", () => {
  it("dit authentique et donne de quoi comparer le papier", async () => {
    simulerApi({ [ROUTE]: { corps: VERIFIE } });
    rendreEcran(<VerificationBulletin code={CODE} />);
    expect(
      await screen.findByRole("heading", {
        name: "Ce bulletin est authentique.",
      }),
    ).toBeInTheDocument();
    const lignes = screen
      .getAllByRole("definition")
      .map((valeur) => valeur.textContent);
    expect(lignes).toEqual([
      "Institut Lumière",
      "K. A.",
      "1re Électronique A",
      "Semestre 1, 2026-2027",
      "73,9 %",
      "BUL-2026-00001",
      "20 décembre 2026",
    ]);
  });

  it("dit qu'un avenant l'a remplacé", async () => {
    simulerApi({ [ROUTE]: { corps: { ...VERIFIE, status: "amended" } } });
    rendreEcran(<VerificationBulletin code={CODE} />);
    expect(
      await screen.findByRole("heading", {
        name: "Ce bulletin a été remplacé.",
      }),
    ).toBeInTheDocument();
  });

  it("distingue un bulletin inconnu d'une panne", async () => {
    const user = userEvent.setup();
    let essais = 0;
    simulerApi({
      [ROUTE]: () => {
        essais += 1;
        return essais === 1
          ? {
              statut: 503,
              corps: {
                code: "SERVICE_UNAVAILABLE",
                message: "Réessayez dans un instant.",
                details: [],
              },
            }
          : {
              statut: 404,
              corps: {
                code: "REPORT_CARD_UNKNOWN",
                message: "Aucun bulletin publié ne porte ce code.",
                details: [],
              },
            };
      },
    });
    rendreEcran(<VerificationBulletin code={CODE} />);
    expect(
      await screen.findByText("Le bulletin n'a pas pu être vérifié."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/inconnu/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Réessayer/ }));
    expect(
      await screen.findByRole("heading", { name: "Ce bulletin est inconnu." }),
    ).toBeInTheDocument();
  });

  it("reste hors des moteurs de recherche", () => {
    expect(metadata.robots).toMatchObject({ index: false, follow: false });
  });
});

describe("relais de vérification", () => {
  const appeler = (code: string) =>
    GET(
      new Request(`http://localhost:3000/api/report-card-verifications/${code}`, {
        headers: { "X-Forwarded-For": "203.0.113.7", cookie: "saas_access=secret" },
      }),
      { params: Promise.resolve({ code }) },
    );

  it("transmet le code et l'adresse du visiteur, sans aucun cookie", async () => {
    vi.stubEnv("API_URL", "http://api.test/");
    const amont = vi.fn<(url: string, init: RequestInit) => Promise<Response>>(
      async () => Response.json(VERIFIE),
    );
    vi.stubGlobal("fetch", amont);
    const reponse = await appeler(CODE);
    expect(await reponse.json()).toEqual(VERIFIE);
    expect(reponse.headers.get("Cache-Control")).toBe("no-store");
    expect(reponse.headers.get("X-Robots-Tag")).toBe("noindex, nofollow");
    const [url, init] = amont.mock.calls[0]!;
    expect(url).toBe(`http://api.test/api/v1/report-card-verifications/${CODE}`);
    const entetes = new Headers(init.headers);
    expect(entetes.get("X-Forwarded-For")).toBe("203.0.113.7");
    expect(entetes.get("Cookie")).toBeNull();
  });

  it("refuse, sans appeler l'API, ce qui n'est pas un code", async () => {
    const amont = vi.fn();
    vi.stubGlobal("fetch", amont);
    for (const code of ["abc", "../platform/tenants", `${CODE}00000`]) {
      const reponse = await appeler(code);
      expect(reponse.status, code).toBe(404);
      expect((await reponse.json()).code).toBe("REPORT_CARD_UNKNOWN");
    }
    expect(amont).not.toHaveBeenCalled();
  });
});
