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
import { documentRecu } from "./documents-jeu";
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
    expect(screen.queryByText(/Une journée ne compte qu'une fois/)).toBeNull();
  });

  it("compte des cours manqués, non des absences, quand l'école n'appelle que ses cours", async () => {
    const cours = { ...ASSIDUITE.records[0]!, status: "absent" as const, minutes_late: null };
    ouvrir("absences", {
      [`${RACINE}/attendance`]: {
        corps: {
          ...ASSIDUITE,
          summary: {
            ...ASSIDUITE.summary,
            absent: 6,
            absent_lessons: 6,
            justified: 1,
            justified_lessons: 1,
          },
          records: Array.from({ length: 6 }, () => cours),
        },
      },
    });
    const six = (await screen.findByText("cours manqués à justifier")).closest("div");
    expect(six).toHaveTextContent("6");
    expect(screen.getByText("cours manqué justifié")).toBeVisible();
    expect(screen.queryByText(/absences? à justifier/)).toBeNull();
  });

  it("explique qu'un cours manqué ne s'ajoute pas à la journée", async () => {
    const cours = { ...ASSIDUITE.records[0]!, status: "absent" as const, minutes_late: null };
    ouvrir("absences", {
      [`${RACINE}/attendance`]: {
        corps: {
          ...ASSIDUITE,
          records: [ASSIDUITE.records[3]!, { ...cours, counted: false }],
        },
      },
    });
    const liste = await screen.findByRole("list", { name: "Absences et retards" });
    expect(within(liste).getAllByRole("listitem")[1]).toHaveTextContent(
      "08:00 · Mathématiques",
    );
    expect(screen.getByText(/Une journée ne compte qu'une fois/)).toBeVisible();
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

  it("dit ce que chaque facture contient, la donne en PDF et montre l'argent rendu", async () => {
    const user = userEvent.setup();
    const [facture] = FINANCES.invoices;
    const appels = ouvrir("paiements", {
      [`${RACINE}/finance`]: {
        corps: {
          ...FINANCES,
          invoices: [
            {
              ...facture!,
              lines: [
                {
                  id: "l-1",
                  description: "Minerval annuel",
                  unit_amount_minor: 20_000,
                  quantity: 1,
                  discount_minor: 3_000,
                  total_minor: 17_000,
                },
                {
                  id: "l-2",
                  description: "Assurance scolaire",
                  unit_amount_minor: 500,
                  quantity: 1,
                  discount_minor: 0,
                  total_minor: 500,
                },
              ],
            },
          ],
          refunds: [
            {
              id: "b-1",
              number: "RMB-2026-00004",
              paid_at: "2026-12-10T09:00:00Z",
              amount_minor: 1_500,
              currency: "USD",
              reason: "Transport abandonné",
              payment: "PAI-2026-00031",
            },
          ],
        },
      },
      [`GET /finance/invoices/${facture!.id}/pdf`]: pdf,
      "GET /finance/refunds/b-1/pdf": pdf,
    });
    const frais = await screen.findByRole("list", { name: `Frais de la facture ${facture!.number}` });
    expect(frais).toHaveTextContent(/Minerval annuel170,00.USD au lieu de 200,00.USD/);
    expect(frais).toHaveTextContent(/Assurance scolaire5,00.USD/);
    await user.click(
      screen.getByRole("button", { name: `Ouvrir la facture ${facture!.number} en PDF` }),
    );
    const rendus = screen.getByRole("region", { name: "Remboursements" });
    expect(rendus).toHaveTextContent("Rendu par l'école · Transport abandonné");
    await user.click(
      within(rendus).getByRole("button", {
        name: "Ouvrir le reçu du remboursement RMB-2026-00004 en PDF",
      }),
    );
    await waitFor(() =>
      expect(cheminsLus(appels)).toEqual(
        expect.arrayContaining([
          `/finance/invoices/${facture!.id}/pdf`,
          "/finance/refunds/b-1/pdf",
        ]),
      ),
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

  it("montre sans un clic les dates accordées par l'école, et pourquoi", async () => {
    const [due] = FINANCES.invoices;
    const echeance = (sequence: number, due_date: string, paid_minor: number) => ({
      sequence,
      label: `Échéance ${sequence}`,
      due_date,
      amount_minor: 13_000,
      paid_minor,
      overdue: false,
    });
    ouvrir("paiements", {
      [`${RACINE}/finance`]: {
        corps: {
          ...FINANCES,
          currency_totals: [
            { ...FINANCES.currency_totals[0]!, paid_minor: 18_000, balance_minor: 12_000, overdue_minor: 0 },
          ],
          invoices: [
            {
              ...due!,
              paid_minor: 18_000,
              // Un avoir a baissé l'échéancier : rien n'y est « soldé » par lui.
              credited_minor: 1_000,
              balance_minor: 12_000,
              overdue: false,
              overdue_minor: 0,
              next_due_date: "2027-02-15",
              payment_plan: {
                amount_minor: 26_000,
                reason: "Perte d'emploi du père",
                granted_at: "2026-12-26T09:00:00Z",
              },
              installments: [
                echeance(1, "2027-01-15", 13_000),
                echeance(2, "2027-02-15", 1_000),
              ],
            },
          ],
        } satisfies FinancesEnfant,
      },
    });
    const factures = await screen.findByRole("region", { name: "Factures" });
    expect(within(factures).getByText("Échéancier accordé : 2 échéances")).toBeVisible();
    expect(factures).toHaveTextContent(
      "L'école a accordé ces dates le 26 décembre 2026. Motif : Perte d'emploi du père",
    );
    const lignes = within(factures.querySelector("details")!).getAllByRole("listitem");
    expect(lignes.map((ligne) => ligne.textContent)).toEqual([
      expect.stringMatching(/^Échéance 1Payée130,00.USD$/),
      expect.stringMatching(/^Échéance 2Avant le 15 février 2027120,00.USDsur 130,00.USD$/),
    ]);
    expect(factures).toHaveTextContent("À payer avant le 15 février 2027");
    // Le prochain paiement annoncé en tête suit ces mêmes dates.
    expect(
      screen.getByText(/^120,00.USD à payer avant le 15 février 2027$/),
    ).toBeInTheDocument();
  });

  describe("remises", () => {
    const FAMILLE: Partial<Session> = { ...SESSION, permissions: ["invoice.read"] };
    const remise = (partiel: object) => ({
      id: "d-1",
      student: ALINE.student,
      class: ALINE.class,
      year: { id: "a-2026", name: "2026-2027" },
      fee: { id: "fr-1", name: "Minerval" },
      discount_type: "percentage",
      percentage: "25.00",
      amount_minor: null,
      currency: null,
      remaining_minor: null,
      applied: [],
      reason: "Troisième enfant inscrit",
      status: "approved",
      requested_by: null,
      decided_by: null,
      decided_at: "2026-12-25T10:12:00Z",
      decision_note: null,
      created_at: "2026-12-20T08:00:00Z",
      ...partiel,
    });
    const page = (items: object[]) => ({
      corps: { items, page: 1, page_size: 100, total: items.length, pending_count: 0 },
    });

    it("dit ce que l'école a accordé ou refusé, quand et pourquoi", async () => {
      const appels = ouvrir(
        "paiements",
        {
          [`${RACINE}/finance`]: { corps: FINANCES },
          "GET /finance/discounts": page([
            remise({ applied: [{ currency: "USD", amount_minor: 3_000, invoice_count: 1 }] }),
            remise({
              id: "d-2",
              fee: null,
              discount_type: "fixed",
              percentage: null,
              amount_minor: 50_000,
              currency: "CDF",
              status: "rejected",
              reason: "Bourse communale",
              decision_note: "La bourse couvre déjà ces frais.",
              year: { id: "a-2025", name: "2025-2026" },
            }),
            // Un parent employé de l'école reçoit aussi les demandes en cours.
            remise({ id: "d-3", status: "pending", decided_at: null, reason: "Encore à décider" }),
          ]),
        },
        FAMILLE,
      );
      const section = await screen.findByRole("region", { name: "Remises" });
      const [accordee, refusee, ...autres] = within(section).getAllByRole("listitem");
      expect(autres).toHaveLength(0);
      expect(accordee).toHaveTextContent("Minerval");
      expect(accordee).toHaveTextContent("Accordée le 25 décembre 2026 · 2026-2027");
      expect(accordee).toHaveTextContent(/25 %/);
      expect(accordee).toHaveTextContent("Motif de la demande : Troisième enfant inscrit");
      expect(accordee).toHaveTextContent(/Déjà déduits de vos factures : 30,00.USD/);

      expect(refusee).toHaveTextContent("Tous les frais de l'année");
      expect(refusee).toHaveTextContent("Refusée le 25 décembre 2026 · 2025-2026");
      expect(refusee).toHaveTextContent(/50.000.CDF/);
      expect(refusee).toHaveTextContent("Réponse de l'école : La bourse couvre déjà ces frais.");
      expect(refusee).toHaveTextContent("Pour en parler, adressez-vous à l'école.");
      const lecture = appels.mock.calls.find(([a]) => a.chemin === "/finance/discounts")![0];
      expect(lecture.recherche.get("student_id")).toBe("e-aline");
    });

    it("se voit avant la première facture, et disparaît quand il n'y en a aucune", async () => {
      const vide = { currency_totals: [], invoices: [], payments: [] };
      ouvrir(
        "paiements",
        {
          [`${RACINE}/finance`]: { corps: vide },
          "GET /finance/discounts": page([
            remise({}),
            remise({ id: "d-9", year: { id: "a-2024", name: "2024-2025" } }),
          ]),
        },
        FAMILLE,
      );
      const section = await screen.findByRole("region", { name: "Remises" });
      // Celle d'une année passée ne se déduira plus : rien n'est promis.
      expect(
        within(section).getAllByText("Elle sera déduite de la prochaine facture."),
      ).toHaveLength(1);
      expect(screen.getByText("Aucune facture n'a encore été émise.")).toBeInTheDocument();
    });

    it.each([
      ["sans remise décidée", page([])],
      ["quand toutes attendent", page([remise({ status: "pending", decided_at: null })])],
    ])("n'a pas de section %s", async (_cas, reponse) => {
      const appels = ouvrir(
        "paiements",
        { [`${RACINE}/finance`]: { corps: FINANCES }, "GET /finance/discounts": reponse },
        FAMILLE,
      );
      await screen.findByRole("region", { name: "Factures" });
      await waitFor(() => expect(cheminsLus(appels)).toContain("/finance/discounts"));
      expect(screen.queryByRole("region", { name: "Remises" })).not.toBeInTheDocument();
    });

    it("dit qu'elles n'ont pas pu être lues et laisse réessayer", async () => {
      const user = userEvent.setup();
      let panne = true;
      ouvrir(
        "paiements",
        {
          [`${RACINE}/finance`]: { corps: FINANCES },
          "GET /finance/discounts": () =>
            panne
              ? { statut: 500, corps: { code: "INTERNAL_ERROR", message: "Panne." } }
              : page([remise({})]),
        },
        FAMILLE,
      );
      expect(
        await screen.findByText("Les remises n'ont pas pu être chargées."),
      ).toBeInTheDocument();
      expect(screen.getByRole("region", { name: "Factures" })).toBeInTheDocument();
      panne = false;
      await user.click(screen.getByRole("button", { name: "Réessayer" }));
      expect(await screen.findByRole("region", { name: "Remises" })).toBeInTheDocument();
    });
  });

  it("ne montre que les documents destinés aux familles, et les ouvre sur place", async () => {
    const user = userEvent.setup();
    const appels = ouvrir("documents", {
      "GET /documents": {
        corps: {
          items: [
            documentRecu({
              title: "Attestation de fréquentation",
              access_level: "family",
            }),
            documentRecu({ id: "d-2", title: "Rapport interne" }),
            documentRecu({
              id: "d-3",
              title: "Liste des fournitures",
              access_level: "family",
              owner: {
                type: "class",
                id: "c-1",
                label: "1re Électronique A",
                year_id: null,
              },
            }),
          ],
          page: 1,
          page_size: 100,
          total: 3,
        },
      },
      "GET /documents/d-1/download": {
        corps: {
          url: "http://stockage.test/objet?signature=x",
          original_filename: "attestation.pdf",
          expires_in: 300,
        },
      },
      "GET /objet": () => new Response("%PDF-1.7"),
    });
    const liste = await screen.findByRole("list", { name: "Documents partagés" });
    expect(screen.queryByText("Rapport interne")).not.toBeInTheDocument();
    // Partagé avec toute la classe : elle est nommée, l'enfant non.
    expect(within(liste).getByText(/1re Électronique A/)).toBeInTheDocument();
    expect(within(liste).queryByText(/KABEYA Ruth/)).not.toBeInTheDocument();
    const lecture = appels.mock.calls.find(([a]) => a.chemin === "/documents")![0];
    expect(lecture.recherche.get("owner_id")).toBe("e-aline");

    await user.click(
      within(liste).getByRole("button", {
        name: "Ouvrir le document Attestation de fréquentation",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Attestation de fréquentation",
    });
    expect(
      await within(feuille).findByTitle("Attestation de fréquentation"),
    ).toHaveAttribute("src", "blob:pdf");
    expect(
      within(feuille).getByRole("link", { name: "Télécharger" }),
    ).toHaveAttribute("download", "attestation.pdf");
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
