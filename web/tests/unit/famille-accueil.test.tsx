/** Accueil famille (UX-PAR-01) : une requête, les actions d'abord. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AccueilFamille } from "@/features/famille/accueil-famille";
import { formatMontant } from "@/lib/format";
import type { Session } from "@/lib/session/types";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { ALINE, CHANTAL, enfants } from "./famille-jeu";

const profils = (partiel: Partial<Session["profiles"]>) => ({
  profiles: {
    teacher_id: null,
    student_id: null,
    guardian_id: null,
    employee_id: null,
    ...partiel,
  },
});
const PARENT = profils({ guardian_id: "g-1" });
const rendre = (session: Partial<Session> = PARENT) =>
  rendreEcran(<AccueilFamille />, { url: "/famille", session });

afterEach(() => vi.unstubAllGlobals());

describe("accueil famille", () => {
  it("montre d'abord ce qui demande une action, en une seule requête", async () => {
    const appels = simulerApi({
      "GET /family/children": enfants(CHANTAL, ALINE),
    });
    rendre();
    const actions = await screen.findByRole("region", { name: "À traiter" });
    const liens = within(actions).getAllByRole("link");
    expect(liens.map((lien) => lien.textContent)).toEqual([
      "Nouveau bulletin à lire",
      "2 absences non justifiées",
      "60,00\u00a0USD en retard",
    ]);
    expect(liens.map((lien) => lien.getAttribute("href"))).toEqual([
      "/famille/e-aline?onglet=bulletins",
      "/famille/e-aline?onglet=absences",
      "/famille/e-aline?onglet=paiements",
    ]);
    expect(within(actions).queryByText(/Ilunga/)).not.toBeInTheDocument();
    expect(screen.getAllByRole("heading").map((t) => t.textContent)).toEqual([
      "Mes enfants",
      "À traiter",
      "Ilunga Chantal",
      "Kabila Aline",
    ]);
    expect(appels).toHaveBeenCalledTimes(1);
  });

  it("résume le dossier de chaque enfant, chiffres compris", async () => {
    simulerApi({ "GET /family/children": enfants(CHANTAL, ALINE) });
    rendre();
    const aline = await screen.findByRole("region", { name: "Kabila Aline" });
    expect(aline).toHaveTextContent("1re Électronique A · 2026-2027");
    expect(aline).toHaveTextContent("Période 1 · 3e sur 28");
    expect(aline).toHaveTextContent(/70,5\s%/);
    expect(aline).toHaveTextContent("2 absences, 1 retard");
    // `textContent` garde les insécables, que `toHaveTextContent` réduit.
    expect(aline.textContent).toContain(formatMontant(26_000, "USD"));

    const chantal = screen.getByRole("region", { name: "Ilunga Chantal" });
    expect(chantal).toHaveTextContent("Aucun bulletin publié");
    expect(chantal).toHaveTextContent("Rien à payer");
  });

  it("compte des cours manqués quand l'école n'appelle que ses cours", async () => {
    const alerts = { ...ALINE.alerts, absences_30d: 6, absent_lessons_30d: 6 };
    simulerApi({ "GET /family/children": enfants({ ...ALINE, alerts }) });
    rendre();
    expect(
      await screen.findByRole("link", { name: /^6 cours manqués non justifiés/ }),
    ).toBeVisible();
    expect(screen.getByRole("region", { name: "Kabila Aline" })).toHaveTextContent(
      "6 cours manqués, 1 retard",
    );
  });

  it("le dit clairement quand rien ne demande d'action", async () => {
    simulerApi({ "GET /family/children": enfants(CHANTAL) });
    rendre();
    expect(
      await screen.findByText("Rien ne demande votre attention."),
    ).toBeInTheDocument();
  });

  it("explique quoi faire sans enfant rattaché, et relit à la demande", async () => {
    const user = userEvent.setup();
    let verifie = false;
    simulerApi({
      "GET /family/children": () => (verifie ? enfants(ALINE) : enfants()),
    });
    rendre();
    expect(
      await screen.findByText("Aucun enfant n'est encore rattaché à votre compte."),
    ).toBeInTheDocument();
    verifie = true;
    await user.click(screen.getByRole("button", { name: "Actualiser" }));
    expect(
      await screen.findByRole("region", { name: "Kabila Aline" }),
    ).toBeInTheDocument();
  });

  it("propose de réessayer après un échec, avec la référence", async () => {
    const user = userEvent.setup();
    let panne = true;
    simulerApi({
      "GET /family/children": () =>
        panne
          ? {
              statut: 500,
              corps: { code: "INTERNAL_ERROR", message: "x", request_id: "req_7" },
            }
          : enfants(ALINE),
    });
    rendre();
    expect(await screen.findByRole("alert")).toHaveTextContent("req_7");
    panne = false;
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    await waitFor(() =>
      expect(screen.queryByRole("alert")).not.toBeInTheDocument(),
    );
  });

  it("cache les finances au compte de l'élève lui-même", async () => {
    simulerApi({
      "GET /family/children": enfants({
        ...ALINE,
        relationship_type: "self",
        balances: null,
        alerts: { ...ALINE.alerts, overdue_invoices: null },
      }),
    });
    rendre(profils({ student_id: "e-aline" }));
    const dossier = await screen.findByRole("region", { name: "Kabila Aline" });
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(
      "Mon dossier",
    );
    expect(within(dossier).queryByText("Paiements")).not.toBeInTheDocument();
    expect(screen.queryByText(/en retard/)).not.toBeInTheDocument();
  });
});
