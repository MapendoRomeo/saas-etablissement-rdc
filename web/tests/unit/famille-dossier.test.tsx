/** Dossier d'un enfant (UX-PAR-02 à 06). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DossierEnfant } from "@/features/famille/dossier-enfant";
import { jourInitial } from "@/features/famille/horaires-enfant";
import { formatMontant } from "@/lib/format";
import type { FinancesEnfant } from "@/features/famille/types";
import type { Session } from "@/lib/session/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import {
  ALINE,
  ASSIDUITE,
  BULLETIN,
  CHANTAL,
  FINANCES,
  HORAIRES,
  NOTES,
  enfants,
} from "./famille-jeu";

const RACINE = "GET /family/children/e-aline";
const SESSION: Partial<Session> = {
  profiles: {
    teacher_id: null,
    student_id: null,
    guardian_id: "g-1",
    employee_id: null,
  },
};
const pdf = () =>
  new Response("%PDF-1.7", { headers: { "Content-Type": "application/pdf" } });

function ouvrir(onglet: string, reponses: ReponsesApi, session = SESSION) {
  const appels = simulerApi({
    "GET /family/children": enfants(CHANTAL, ALINE),
    [`${RACINE}/marks`]: { corps: NOTES },
    ...reponses,
  });
  rendreEcran(<DossierEnfant eleveId="e-aline" />, {
    url: `/famille/e-aline${onglet ? `?onglet=${onglet}` : ""}`,
    session,
  });
  return appels;
}

const cheminsLus = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls.map(([appel]) => appel.chemin);

beforeEach(() => {
  URL.createObjectURL = vi.fn(() => "blob:pdf");
  URL.revokeObjectURL = vi.fn();
  // jsdom n'ouvre pas les liens de téléchargement.
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("dossier d'un enfant", () => {
  it("change d'enfant en tête de page sans quitter la rubrique", async () => {
    ouvrir("bulletins", { [`${RACINE}/report-cards`]: { corps: { items: [] } } });
    const choix = await screen.findByRole("navigation", {
      name: "Changer d'enfant",
    });
    expect(within(choix).getByRole("link", { name: "Aline" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(within(choix).getByRole("link", { name: "Chantal" })).toHaveAttribute(
      "href",
      "/famille/e-chantal?onglet=bulletins",
    );
    expect(
      screen.getByRole("heading", { level: 1, name: "Kabila Aline" }),
    ).toBeInTheDocument();
  });

  it("ne charge que la rubrique ouverte", async () => {
    const appels = ouvrir("", {});
    await screen.findByRole("heading", { name: "Mathématiques" });
    expect(cheminsLus(appels).sort()).toEqual([
      "/family/children",
      "/family/children/e-aline/marks",
    ]);
  });

  it("montre les notes de la dernière période, puis celles choisies", async () => {
    const user = userEvent.setup();
    ouvrir("", {});
    const maths = await screen.findByRole("region", { name: "Mathématiques" });
    expect(maths).toHaveTextContent("Coefficient 2,5 · Kalala Grâce");
    // `textContent` garde les insécables, que `toHaveTextContent` réduit.
    expect(maths.textContent).toContain("14,5\u00a0/\u00a020");
    expect(maths).toHaveTextContent("« Bon travail »");
    expect(maths).toHaveTextContent("Non noté");
    expect(screen.queryByText("Interrogation")).not.toBeInTheDocument();

    const periode = screen.getByLabelText("Période");
    // Une période sans note publiée n'est pas proposée.
    expect(within(periode).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Période 1",
      "Période 2",
      "Toute l'année",
    ]);
    await user.selectOptions(periode, "Période 1");
    expect(screen.getByRole("region", { name: "Français" })).toHaveTextContent(
      "Absent",
    );
    expect(screen.queryByText("Devoir")).not.toBeInTheDocument();
  });

  it("ouvre un bulletin en PDF, qui cesse alors d'être nouveau", async () => {
    const user = userEvent.setup();
    let lu = false;
    const appels = ouvrir("bulletins", {
      [`${RACINE}/report-cards`]: () => ({
        corps: { items: [{ ...BULLETIN, unread: !lu }] },
      }),
      "GET /report-cards/b-1/pdf": () => {
        lu = true;
        return pdf();
      },
    });
    expect(await screen.findByText("Nouveau")).toBeInTheDocument();
    const liste = screen.getByRole("list", { name: "Bulletins publiés" });
    expect(liste).toHaveTextContent("3e sur 28 · Réussite");
    expect(liste).toHaveTextContent(/70,5\s%/);

    await user.click(
      screen.getByRole("button", {
        name: "Ouvrir le bulletin en PDF : Période 1, 2026-2027",
      }),
    );
    await waitFor(() =>
      expect(screen.queryByText("Nouveau")).not.toBeInTheDocument(),
    );
    expect(URL.createObjectURL).toHaveBeenCalledOnce();
    // L'accueil relira ses alertes.
    expect(
      cheminsLus(appels).filter((chemin) => chemin === "/family/children"),
    ).toHaveLength(2);
  });

  it("explique pourquoi un document ne s'ouvre pas", async () => {
    const user = userEvent.setup();
    ouvrir("bulletins", {
      [`${RACINE}/report-cards`]: { corps: { items: [BULLETIN] } },
      "GET /report-cards/b-1/pdf": { statut: 503, corps: { request_id: "req_9" } },
    });
    await user.click(await screen.findByRole("button", { name: /bulletin en PDF/ }));
    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent("Le service est momentanément indisponible.");
    expect(alerte).toHaveTextContent("req_9");
    expect(screen.getByText("Nouveau")).toBeInTheDocument();
  });

  it("détaille absences et retards en toutes lettres", async () => {
    const user = userEvent.setup();
    const anciennes = Array.from({ length: 22 }, () => ASSIDUITE.records[3]!);
    ouvrir("absences", {
      [`${RACINE}/attendance`]: {
        corps: { ...ASSIDUITE, records: [...ASSIDUITE.records, ...anciennes] },
      },
    });
    const liste = await screen.findByRole("list", { name: "Absences et retards" });
    const lignes = within(liste).getAllByRole("listitem");
    expect(lignes[0]).toHaveTextContent("Lundi 16 novembre 2026");
    expect(lignes[0]).toHaveTextContent("08:00 · Mathématiques · 12 min de retard");
    expect(lignes[0]).toHaveTextContent("Retard");
    expect(lignes[1]).toHaveTextContent("Matin");
    expect(lignes[1]).toHaveTextContent("Absent");
    expect(lignes[2]).toHaveTextContent("Justifiée");
    expect(screen.getByText(/Présent à 94,6\s% des appels/)).toBeInTheDocument();
    expect(screen.getByText(/adressez-vous à l'école/)).toBeInTheDocument();

    expect(lignes).toHaveLength(20);
    await user.click(
      screen.getByRole("button", { name: "Afficher les 6 plus anciennes" }),
    );
    expect(within(liste).getAllByRole("listitem")).toHaveLength(26);
  });

  it("présente l'emploi du temps jour par jour", async () => {
    const user = userEvent.setup();
    ouvrir("horaires", { [`${RACINE}/timetable`]: { corps: HORAIRES } });
    await user.click(await screen.findByRole("radio", { name: "Mercredi" }));
    const mercredi = screen.getByRole("region", { name: "Mercredi" });
    expect(mercredi).toHaveTextContent("Français");
    expect(mercredi).toHaveTextContent("Salle 12 · Kalala Grâce");
    // Au téléphone, seul le jour choisi est visible.
    expect(mercredi).not.toHaveClass("max-md:hidden");
    expect(screen.getByRole("region", { name: "Lundi" })).toHaveClass(
      "max-md:hidden",
    );
  });

  it("ouvre le jour courant, sinon le prochain jour de classe", () => {
    expect(jourInitial([1, 3, 5], "2026-12-23")).toBe(3); // mercredi
    expect(jourInitial([1, 3, 5], "2026-12-24")).toBe(5); // jeudi
    expect(jourInitial([1, 3, 5], "2026-12-27")).toBe(1); // dimanche
  });

  it("dit ce qui reste à payer, ce qui est en retard et donne le reçu", async () => {
    const user = userEvent.setup();
    const appels = ouvrir("paiements", {
      [`${RACINE}/finance`]: { corps: FINANCES },
      "GET /finance/receipts/r-1/pdf": pdf,
    });
    const solde = (await screen.findByText("Reste à payer en dollars")).closest(
      "div",
    )!;
    expect(within(solde).getAllByRole("definition")[0]!.textContent).toBe(
      formatMontant(26_000, "USD"),
    );
    expect(solde.textContent).toContain(
      `dont ${formatMontant(6_000, "USD")} en retard`,
    );
    expect(solde.textContent).toContain(
      `Avance disponible : ${formatMontant(1_000, "USD")}`,
    );

    const factures = screen.getByRole("region", { name: "Factures" });
    expect(factures).toHaveTextContent("FAC-2026-00012");
    // La remise accordée se voit, une seule fois : l'autre facture n'en a pas.
    expect(within(factures).getAllByText(/^Remise déjà comprise/)).toHaveLength(1);
    expect(factures).toHaveTextContent(/Remise déjà comprise : 30,00.USD/);
    expect(factures).toHaveTextContent("En retard");
    expect(factures).toHaveTextContent("Annulée");
    await user.click(within(factures).getByText("Voir les 2 échéances"));
    expect(factures).toHaveTextContent("En retard depuis le 14 décembre 2026");
    expect(factures).toHaveTextContent("Avant le 13 janvier 2027");
    // Une tranche entamée dit ce qu'il en reste, pas son montant d'origine.
    expect(factures.textContent).toContain(
      `${formatMontant(6_000, "USD")}sur ${formatMontant(10_000, "USD")}`,
    );

    await user.click(
      screen.getByRole("button", { name: "Ouvrir le reçu REC-2026-00031 en PDF" }),
    );
    await waitFor(() =>
      expect(cheminsLus(appels)).toContain("/finance/receipts/r-1/pdf"),
    );
  });

  it("explique un avoir et garde des sommes justes", async () => {
    const [entamee, annulee] = FINANCES.invoices;
    const avoir = {
      id: "av-1",
      number: "AV-2026-00001",
      amount_minor: 10_000,
      released_minor: 0,
      reason: "Tarif d'une autre classe",
      issued_at: "2026-11-25T09:00:00Z",
    };
    ouvrir("paiements", {
      [`${RACINE}/finance`]: {
        corps: {
          ...FINANCES,
          // 350,00 facturés, 150,00 d'avoirs, 40,00 payés : 160,00 restent dus.
          currency_totals: [
            {
              ...FINANCES.currency_totals[0]!,
              invoiced_minor: 35_000,
              credited_minor: 15_000,
              balance_minor: 16_000,
            },
          ],
          invoices: [
            {
              ...entamee!,
              credited_minor: 10_000,
              balance_minor: 16_000,
              credit_notes: [{ ...avoir, released_minor: 2_000 }],
              installments: [
                { ...entamee!.installments[0]!, paid_minor: 10_000, overdue: false },
                { ...entamee!.installments[1]!, paid_minor: 4_000 },
              ],
            },
            {
              ...annulee!,
              id: "f-2",
              number: "FAC-2026-00020",
              status: "paid",
              credited_minor: 5_000,
              balance_minor: 0,
              credit_notes: [
                { ...avoir, id: "av-2", amount_minor: 5_000, reason: "Départ de l'élève" },
              ],
            },
            annulee!,
          ],
        } satisfies FinancesEnfant,
      },
    });
    const solde = (await screen.findByText("Reste à payer en dollars")).closest("div")!;
    expect(solde).toHaveTextContent(/40,00.USD payés sur 350,00.USD/);
    expect(solde).toHaveTextContent(/Avoirs déduits : 150,00.USD/);

    const factures = screen.getByRole("region", { name: "Factures" });
    // Rien pour la facture sans avoir : celle qui a été annulée.
    expect(within(factures).getAllByText(/^Avoir déduit/)).toHaveLength(2);
    expect(factures).toHaveTextContent(
      /Avoir déduit : 100,00.USD \(Tarif d'une autre classe\), dont 20,00.USD ajoutés à l'avance/,
    );
    expect(factures).toHaveTextContent(/160,00.USDsur 300,00.USD/);
    expect(factures).toHaveTextContent(/Avoir déduit : 50,00.USD \(Départ de l'élève\)/);
    expect(factures).toHaveTextContent(/1re trancheSoldée100,00.USD/);
    // Personne n'a payé cette facture : elle ne se lit pas « Payée ».
    expect(within(factures).getByText("Soldée par avoir")).toBeInTheDocument();
    expect(within(factures).queryByText("Payée")).not.toBeInTheDocument();
  });

  it("ne montre que les documents destinés aux familles", async () => {
    const document = {
      id: "d-1",
      title: "Attestation de fréquentation",
      category_label: "Attestation",
      size_bytes: 182_000,
      access_level: "family",
      created_at: "2026-10-01T08:00:00Z",
      can_download: true,
    };
    const appels = ouvrir("documents", {
      "GET /documents": {
        corps: {
          items: [
            document,
            { ...document, id: "d-2", title: "Rapport interne", access_level: "staff" },
          ],
          page: 1,
          page_size: 100,
          total: 2,
        },
      },
    });
    expect(
      await screen.findByText("Attestation de fréquentation"),
    ).toBeInTheDocument();
    expect(screen.queryByText("Rapport interne")).not.toBeInTheDocument();
    const lecture = appels.mock.calls.find(([a]) => a.chemin === "/documents")![0];
    expect(lecture.recherche.get("owner_id")).toBe("e-aline");
  });

  it("ne révèle rien d'un élève qui n'est pas lié au compte", async () => {
    simulerApi({
      "GET /family/children": enfants(CHANTAL),
      [`${RACINE}/marks`]: {
        statut: 404,
        corps: { code: "NOT_FOUND", message: "Élève introuvable." },
      },
    });
    rendreEcran(<DossierEnfant eleveId="e-aline" />, {
      url: "/famille/e-aline",
      session: SESSION,
    });
    expect(
      await screen.findByText("Ce dossier n'est pas accessible avec votre compte."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voir mes enfants" })).toHaveAttribute(
      "href",
      "/famille",
    );
    expect(screen.queryByRole("tab")).not.toBeInTheDocument();
  });

  it("n'ouvre pas les paiements au compte de l'élève", async () => {
    simulerApi({
      "GET /family/children": enfants({
        ...ALINE,
        relationship_type: "self",
        balances: null,
      }),
      [`${RACINE}/marks`]: { corps: NOTES },
    });
    rendreEcran(<DossierEnfant eleveId="e-aline" />, {
      url: "/famille/e-aline",
      session: { profiles: { ...SESSION.profiles!, guardian_id: null, student_id: "e-aline" } },
    });
    await screen.findByRole("heading", { name: "Kabila Aline" });
    expect(screen.getAllByRole("tab").map((o) => o.textContent)).toEqual([
      "Notes",
      "Bulletins",
      "Absences",
      "Emploi du temps",
      "Documents",
    ]);
  });
});
