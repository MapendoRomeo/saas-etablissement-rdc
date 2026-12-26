import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Accueil } from "@/features/reporting/accueil";
import type {
  ActionATraiter,
  DonneesAccueil,
} from "@/features/reporting/types";
import * as plan from "@/lib/navigation/plan";
import { rendreEcran, simulerApi } from "../aide/ecran";

const ACCUEIL: DonneesAccueil = {
  view: "management",
  user_name: "Jean Mukendi",
  generated_at: "2026-12-24T07:42:00Z",
  today: "2026-12-24",
  year: {
    id: "a-2026",
    name: "2026-2027",
    status: "active",
    start_date: "2026-09-07",
    end_date: "2027-07-02",
  },
  base_currency: "USD",
  period: { id: "p-2", name: "Période 2", end_date: "2027-01-30", status: "open" },
  actions: [],
  indicators: [],
  chart: null,
  day: null,
  cash: null,
};

const action = (
  code: string,
  title: string,
  reste: Partial<ActionATraiter> = {},
): ActionATraiter => ({
  code,
  title,
  priority: "normal",
  detail: null,
  count: 1,
  href: "/enseignement/bulletins",
  ...reste,
});

function rendre(donnees: Partial<DonneesAccueil>, permissions: string[] = []) {
  const appels = simulerApi({
    "GET /reports/dashboard": { corps: { ...ACCUEIL, ...donnees } },
  });
  rendreEcran(<Accueil />, { url: "/espace", session: { permissions } });
  return appels;
}

/** Fait comme si tous les écrans des autres modules étaient livrés. */
function ecransLivres() {
  vi.spyOn(plan, "pageExiste").mockReturnValue(true);
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("accueil", () => {
  it("montre à la direction cinq actions, puis les autres à la demande", async () => {
    ecransLivres();
    const user = userEvent.setup();
    rendre({
      actions: [
        action("attendance_missing", "3 classes sans appel validé aujourd'hui", {
          priority: "high",
          detail: "1re A, 1re B, 2e C",
          href: "/scolarite/presences",
        }),
        ...["a", "b", "c", "d", "e", "f"].map((c) => action(c, `Demande ${c}`)),
      ],
    });
    const liste = await screen.findByRole("region", { name: "À traiter" });
    expect(within(liste).getAllByRole("listitem")).toHaveLength(5);
    const appel = within(liste).getAllByRole("listitem")[0]!;
    expect(appel).toHaveTextContent("1re A, 1re B, 2e C");
    expect(appel).toHaveTextContent("Aujourd'hui");
    expect(within(appel).getByRole("link")).toHaveAttribute(
      "href",
      "/scolarite/presences",
    );

    await user.click(screen.getByRole("button", { name: "Afficher les 2 autres" }));
    expect(within(liste).getAllByRole("listitem")).toHaveLength(7);
    await user.click(screen.getByRole("button", { name: "Réduire la liste" }));
    expect(within(liste).getAllByRole("listitem")).toHaveLength(5);
  });

  it("n'ouvre jamais un écran qui n'existe pas", async () => {
    vi.spyOn(plan, "pageExiste").mockReturnValue(false);
    rendre({ actions: [action("report_cards_to_publish", "26 bulletins à publier")] });
    expect(await screen.findByText("26 bulletins à publier")).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it("garde chaque devise à part et donne la définition de chaque chiffre", async () => {
    ecransLivres();
    const user = userEvent.setup();
    rendre({
      indicators: [
        {
          code: "outstanding",
          label: "Reste à recouvrer",
          period: "Année 2026-2027",
          type: "money",
          amounts: [
            { currency: "USD", amount_minor: 425_000, rate: "72.40" },
            { currency: "CDF", amount_minor: 1_710_000, rate: "65.10" },
          ],
          details: ["18 élèves en retard"],
          definition: "Solde des factures émises de l'année.",
          href: "/rapports?rapport=finance",
        },
        {
          code: "results",
          label: "Moyenne générale",
          period: "Année 2026-2027",
          type: "percent",
          value: null,
          details: ["Aucun bulletin publié"],
          definition: "Moyenne des bulletins publiés.",
          href: "/rapports?rapport=results",
        },
      ],
    });
    const chiffres = await screen.findByRole("region", { name: "Chiffres clés" });
    expect(chiffres).toHaveTextContent(/4\s250,00\sUSD/);
    expect(chiffres).toHaveTextContent(/1\s710\s000\sCDF/);
    expect(chiffres).toHaveTextContent("72,4 % réglés en USD");
    expect(chiffres).toHaveTextContent("Aucun bulletin publié");
    expect(within(chiffres).getByRole("link", { name: "Reste à recouvrer" })).toHaveAttribute(
      "href",
      "/rapports?rapport=finance",
    );
    await user.click(screen.getByText("Comment ces chiffres sont calculés"));
    expect(
      screen.getByText("Solde des factures émises de l'année."),
    ).toBeVisible();
  });

  it("ouvre la journée de l'enseignant sur ses cours, sans chiffres d'école", async () => {
    ecransLivres();
    rendre({
      view: "teacher",
      actions: [action("marks_missing", "4 notes manquantes")],
      day: {
        date: "2026-12-24",
        courses: [
          {
            slot_id: "c-1",
            start_time: "07:30",
            end_time: "08:20",
            class: { id: "k-1", display_name: "1re A" },
            subject: "Mathématiques",
            room: "Salle 3",
            attendance: "missing",
          },
        ],
        classes: [
          {
            class: { id: "k-1", display_name: "1re A" },
            is_homeroom: true,
            student_count: 28,
            attendance: "done",
          },
        ],
        evaluations: [
          {
            id: "e-1",
            title: "Interrogation 2",
            class: "1re A",
            subject: "Mathématiques",
            missing: 4,
            href: "/enseignement/evaluations/e-1",
          },
        ],
        evaluations_total: 3,
      },
    });
    expect(
      await screen.findByRole("heading", { level: 1, name: "Ma journée" }),
    ).toBeInTheDocument();
    const cours = screen.getByRole("region", { name: "Cours du jour" });
    expect(cours).toHaveTextContent("07:30 – 08:20 · Mathématiques");
    expect(cours).toHaveTextContent("1re A · Salle 3");
    expect(cours).toHaveTextContent("Appel à faire");
    expect(within(cours).getByRole("link")).toHaveAttribute(
      "href",
      "/scolarite/presences?moment=cours&class_id=k-1&slot_id=c-1",
    );
    const classes = screen.getByRole("region", { name: "Mes classes" });
    expect(classes).toHaveTextContent("28 élèves · vous êtes titulaire");
    expect(classes).toHaveTextContent("Appel validé");
    const notes = screen.getByRole("region", { name: "Notes à compléter" });
    expect(within(notes).getByRole("link")).toHaveAttribute(
      "href",
      "/enseignement/evaluations/e-1",
    );
    expect(notes).toHaveTextContent("2 autres évaluations sont incomplètes.");
    expect(notes).toHaveTextContent("4 notes manquantes");
    // Déjà détaillé ci-dessus : pas répété dans « À traiter ».
    expect(screen.getByRole("region", { name: "À traiter" })).toHaveTextContent(
      "Rien n'attend votre intervention.",
    );
    expect(screen.queryByRole("region", { name: "Chiffres clés" })).toBeNull();
  });

  it("montre au comptable l'argent du jour et la caisse à clôturer", async () => {
    ecransLivres();
    rendre({
      view: "finance",
      cash: {
        date: "2026-12-24",
        by_method: [
          {
            method: "M-Pesa",
            currency: "CDF",
            count: 2,
            amount_minor: 56_000,
            base_currency: "USD",
            base_amount_minor: 2_000,
          },
        ],
        sessions: [
          {
            id: "s-1",
            register: "Caisse centrale",
            currency: "USD",
            cashier: "Grâce Kalala",
            opened_at: "2026-12-22T07:12:00Z",
            overdue: true,
          },
        ],
        exchange_rate: {
          from: "USD",
          to: "CDF",
          rate: "2800",
          effective_at: "2026-12-23T06:00:00Z",
        },
      },
    });
    const tableau = await screen.findByRole("table", {
      name: "Encaissements du jour par mode de paiement",
    });
    expect(tableau).toHaveTextContent(/56\s000\sCDF/);
    expect(tableau).toHaveTextContent(/20,00\sUSD/);
    expect(
      screen.getByText(/1 USD = 2\s800 CDF, taux en vigueur depuis le 23\/12\/2026/),
    ).toBeInTheDocument();
    const caisses = screen.getByRole("region", { name: "Caisses ouvertes" });
    expect(caisses).toHaveTextContent("À clôturer");
    expect(caisses).toHaveTextContent("par Grâce Kalala le 22/12/2026 à 08:12");
  });

  it("titre le graphique par sa conclusion", async () => {
    rendre({
      chart: {
        code: "collections",
        type: "money",
        currency: "USD",
        points: [
          { from: "2026-12-14", to: "2026-12-20", value: 100_000 },
          { from: "2026-12-21", to: "2026-12-27", value: 25_050 },
        ],
        definition: "Équivalent figé.",
        href: "/rapports?rapport=finance",
      },
    });
    expect(
      await screen.findByRole("figure", {
        name: /^1\s250,50\sUSD encaissés en 2 semaines$/,
      }),
    ).toBeInTheDocument();
  });

  it("invite à préparer l'année quand aucune n'est active", async () => {
    ecransLivres();
    simulerApi({
      "GET /reports/dashboard": {
        statut: 409,
        corps: {
          code: "NO_ACTIVE_YEAR",
          message: "Aucune année scolaire n'est active.",
          details: [],
          request_id: "req_1",
        },
      },
    });
    const { unmount } = rendreEcran(<Accueil />, {
      url: "/espace",
      session: { permissions: ["academic.year.manage"], current_year: null },
    });
    expect(
      await screen.findByRole("link", { name: "Préparer l'année scolaire" }),
    ).toHaveAttribute("href", "/configuration/annees");
    unmount();
    rendreEcran(<Accueil />, { url: "/espace", session: { current_year: null } });
    expect(
      await screen.findByText("Aucune année scolaire n'est active."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it("oriente la famille vers son espace et rassure quand rien n'attend", async () => {
    ecransLivres();
    rendre({ view: "family" });
    expect(
      await screen.findByRole("link", { name: "Ouvrir l'espace famille" }),
    ).toHaveAttribute("href", "/famille");
    vi.unstubAllGlobals();
    rendre({});
    expect(
      await screen.findByText("Rien n'attend votre intervention."),
    ).toBeInTheDocument();
  });

  it("propose de réessayer après une panne", async () => {
    const user = userEvent.setup();
    let panne = true;
    simulerApi({
      "GET /reports/dashboard": () =>
        panne
          ? { statut: 500, corps: { code: "INTERNAL_ERROR", message: "x", details: [], request_id: "req_9" } }
          : { corps: ACCUEIL },
    });
    rendreEcran(<Accueil />, { url: "/espace" });
    expect(
      await screen.findByText("La vue d'ensemble n'a pas pu être chargée."),
    ).toBeInTheDocument();
    expect(screen.getByText("req_9")).toBeInTheDocument();
    panne = false;
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      await screen.findByText("Rien n'attend votre intervention."),
    ).toBeInTheDocument();
  });
});
