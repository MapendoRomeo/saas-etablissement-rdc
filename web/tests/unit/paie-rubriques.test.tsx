/** Rubriques, avances et fiches de paie. */

import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranRubriquesAvances } from "@/features/paie/configuration";
import { EcranFiche, EcranMesFiches } from "@/features/paie/fiches";
import { texteCalcul } from "@/features/paie/rubriques";
import { formatMontant } from "@/lib/format";
import type {
  Avance,
  EmployePaye,
  Fiche,
  Rubrique,
  RubriqueContrat,
} from "@/features/paie/types";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { FauxEnvoi, REGLAGES, documentRecu, enAnalyse } from "./documents-jeu";

const GESTION = {
  permissions: ["payroll.read", "salary.read", "salary.manage"],
};

const RETENUE: Rubrique = {
  id: "r-1",
  code: "RET",
  name: "Retenue d'essai",
  kind: "deduction",
  calculation_type: "percentage",
  base: "gross",
  default_percentage: "5",
  default_amount_minor: null,
  currency: null,
  unit_label: null,
  mandatory: false,
  sequence: 1,
  active: true,
  contract_count: 3,
  used: true,
  version: 2,
};

const EMPLOYE: EmployePaye = {
  id: "e-1",
  display_name: "Kabila Aline",
  employee_number: "EMP-00001",
  function_title: "Enseignante",
  status: "active",
  contract: {
    id: "k-1",
    status: "active",
    start_date: "2024-09-02",
    end_date: null,
    currency: "USD",
    salary_minor: 40_000,
  },
  components_count: 1,
  advances_remaining_minor: 0,
};

const page = (items: unknown[]) => ({
  corps: { items, page: 1, page_size: 25, total: items.length },
});

afterEach(() => vi.unstubAllGlobals());

describe("rubriques de paie", () => {
  it("dit clairement qu'aucun taux légal n'est fourni", async () => {
    simulerApi({
      "GET /payroll/components": {
        corps: { items: [RETENUE], amounts_visible: true },
      },
    });
    rendreEcran(<EcranRubriquesAvances />, {
      url: "/personnel/paie/rubriques",
      session: GESTION,
    });
    expect(
      await screen.findByText("Aucun taux légal n'est fourni"),
    ).toBeInTheDocument();
    const tableau = await screen.findByRole("table");
    expect(within(tableau).getByText("5 % du brut")).toBeInTheDocument();
  });

  it("écrit le calcul de chaque type de rubrique", () => {
    const base = {
      kind: "earning",
      base: "base_salary",
      taux: null,
      montant: null,
      devise: null,
    } as const;
    expect(
      texteCalcul({ ...base, calculation_type: "percentage", taux: "7.5" }),
    ).toBe("7,5 % du salaire de base");
    expect(
      texteCalcul({
        ...base,
        calculation_type: "fixed",
        montant: 3_000,
        devise: "USD",
      }),
    ).toBe(formatMontant(3_000, "USD"));
    expect(texteCalcul({ ...base, calculation_type: "fixed" })).toBe(
      "Montant fixe, à préciser",
    );
    const heure = {
      ...base,
      calculation_type: "per_unit",
      devise: "USD",
      unite: "heure",
    } as const;
    expect(texteCalcul({ ...heure, montant: 500 })).toBe(
      `${formatMontant(500, "USD")} par heure`,
    );
    expect(texteCalcul({ ...heure, masque: true })).toBe(
      "Prix par heure, masqué",
    );
  });

  it("crée une retenue sur le brut sans proposer de taux", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /payroll/components": {
        corps: { items: [], amounts_visible: true },
      },
      "POST /payroll/components": { statut: 201, corps: RETENUE },
    });
    rendreEcran(<EcranRubriquesAvances />, {
      url: "/personnel/paie/rubriques",
      session: GESTION,
    });
    await user.click(
      (await screen.findAllByRole("button", {
        name: "Ajouter une rubrique",
      }))[0]!,
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter une rubrique",
    });
    expect(
      within(feuille).getByLabelText(/Pourcentage habituel/),
    ).toHaveValue("");
    await user.type(within(feuille).getByLabelText("Libellé"), "Retenue d'essai");
    await user.type(within(feuille).getByLabelText("Code"), "RET");
    await user.click(within(feuille).getByLabelText("Nature"));
    await user.click(await screen.findByRole("option", { name: "Retenue" }));
    await user.click(await within(feuille).findByText("Brut"));
    await user.type(
      within(feuille).getByLabelText(/Pourcentage habituel/),
      "4,5",
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer la rubrique" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toMatchObject({
      code: "RET",
      kind: "deduction",
      calculation_type: "percentage",
      base: "gross",
      default_percentage: "4.5",
      default_amount_minor: null,
    });
  });

  it("applique une rubrique à tous les contrats et annonce le résultat", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /payroll/components": {
        corps: { items: [RETENUE], amounts_visible: true },
      },
      "POST /payroll/components/r-1/apply": {
        corps: { applied: 3, unchanged: 1, other_currency: 0 },
      },
      "GET /documents": page([
        documentRecu({ id: "d-3", title: "Décision du conseil" }),
      ]),
    });
    rendreEcran(<EcranRubriquesAvances />, {
      url: "/personnel/paie/rubriques",
      session: { permissions: [...GESTION.permissions, "document.read"] },
    });
    await user.click(
      (await screen.findAllByRole("button", {
        name: "Actions sur Retenue d'essai",
      }))[0]!,
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Appliquer aux contrats…" }),
    );
    const feuille = await screen.findByRole("dialog");
    const appliquer = within(feuille).getByRole("button", {
      name: "Appliquer aux contrats",
    });
    // Une retenue dit toujours pourquoi (FR-HR-007).
    await user.click(appliquer);
    expect(
      await within(feuille).findByText(
        "Indiquez pourquoi cette retenue est faite.",
      ),
    ).toBeInTheDocument();
    await user.type(
      within(feuille).getByLabelText("Motif"),
      "Règlement intérieur",
    );
    // Une décision vaut pour tous : elle se range à l'école, pas dans un contrat.
    await user.click(
      within(feuille).getByRole("button", { name: "Joindre une pièce" }),
    );
    await user.click(
      await within(feuille).findByRole("combobox", {
        name: /Pièce justificative/,
      }),
    );
    await user.click(
      await screen.findByRole("option", { name: /Décision du conseil/ }),
    );
    expect(
      appels.mock.calls
        .find(([a]) => a.chemin === "/documents")![0]
        .recherche.get("owner_type"),
    ).toBe("school");
    await user.click(appliquer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toMatchObject({
      percentage: "5",
      reason: "Règlement intérieur",
      document_id: "d-3",
    });
    expect((envoi.corps as { effective_from: string }).effective_from).toMatch(
      /-01$/,
    );
  });

  it("ouvre les rubriques d'un contrat et protège celles déjà payées", async () => {
    const user = userEvent.setup();
    const payee: RubriqueContrat = {
      id: "l-1",
      component: RETENUE,
      percentage: "5",
      amount_minor: null,
      currency: "USD",
      reason: null,
      document_id: null,
      effective_from: "2026-01-01",
      effective_to: null,
      current: true,
      used: true,
    };
    simulerApi({
      "GET /payroll/employees": page([EMPLOYE]),
      "GET /payroll/contracts/k-1/components": { corps: { items: [payee] } },
    });
    rendreEcran(<EcranRubriquesAvances />, {
      url: "/personnel/paie/rubriques?onglet=contrats",
      session: GESTION,
    });
    await user.click(
      (await screen.findAllByRole("button", {
        name: "Rubriques de Kabila Aline",
      }))[0]!,
    );
    const feuille = await screen.findByRole("dialog", { name: "Kabila Aline" });
    expect(await within(feuille).findByText(/5 % du brut/)).toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("button", {
        name: "Actions sur Retenue d'essai",
      }),
    );
    expect(
      await screen.findByRole("menuitem", { name: "Fixer une date de fin…" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("menuitem", { name: "Retirer du contrat…" }),
    ).not.toBeInTheDocument();
  });

  it("exige le motif d'une prime, joint sa pièce sur place et la rouvre", async () => {
    FauxEnvoi.envois = [];
    vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
    const user = userEvent.setup();
    const prime: Rubrique = {
      ...RETENUE,
      id: "r-2",
      code: "PRI",
      name: "Prime de rentrée",
      kind: "earning",
      base: "base_salary",
      default_percentage: "10",
      mandatory: false,
    };
    const contrat = (lignes: RubriqueContrat[]) => ({ corps: { items: lignes } });
    let lignes: RubriqueContrat[] = [];
    const appels = simulerApi({
      "GET /payroll/employees": page([EMPLOYE]),
      "GET /payroll/components": {
        corps: { items: [prime], amounts_visible: true },
      },
      "GET /payroll/contracts/k-1/components": () => contrat(lignes),
      "GET /documents/settings": { corps: REGLAGES },
      "POST /documents": {
        statut: 201,
        corps: {
          document: enAnalyse({ id: "d-9" }),
          upload: {
            method: "PUT",
            url: "http://stockage.test/depot/d-9",
            headers: {},
            expires_in: 900,
          },
        },
      },
      "POST /documents/d-9/complete": { corps: enAnalyse({ id: "d-9" }) },
      "GET /documents/d-9": {
        corps: documentRecu({ id: "d-9", title: "Prime de rentrée, Kabila Aline" }),
      },
      "GET /documents/d-9/download": {
        statut: 409,
        corps: {
          code: "DOCUMENT_PENDING",
          message: "Analyse antivirus en cours.",
          details: [],
        },
      },
      "POST /payroll/contracts/k-1/components": () => {
        lignes = [
          {
            id: "l-2",
            component: prime,
            percentage: "10",
            amount_minor: null,
            currency: "USD",
            reason: "Rentrée scolaire",
            document_id: "d-9",
            effective_from: "2026-12-01",
            effective_to: null,
            current: true,
            used: false,
          },
        ];
        return { statut: 201, corps: lignes[0] };
      },
    });
    rendreEcran(<EcranRubriquesAvances />, {
      url: "/personnel/paie/rubriques?onglet=contrats",
      session: {
        permissions: [
          ...GESTION.permissions,
          "contract.read",
          "document.read",
          "document.upload",
        ],
      },
    });
    await user.click(
      (await screen.findAllByRole("button", {
        name: "Rubriques de Kabila Aline",
      }))[0]!,
    );
    const feuille = await screen.findByRole("dialog", { name: "Kabila Aline" });
    await user.click(
      await within(feuille).findByRole("button", {
        name: "Ajouter une prime ou une retenue",
      }),
    );
    await user.click(await within(feuille).findByLabelText("Rubrique"));
    await user.click(
      await screen.findByRole("option", { name: "Prime de rentrée" }),
    );
    const ajouter = within(feuille).getByRole("button", {
      name: "Ajouter au contrat",
    });
    await user.click(ajouter);
    expect(
      await within(feuille).findByText(
        "Indiquez pourquoi cette prime est versée.",
      ),
    ).toBeInTheDocument();
    await user.type(within(feuille).getByLabelText("Motif"), "Rentrée scolaire");
    await user.click(
      within(feuille).getByRole("button", { name: "Joindre une pièce" }),
    );
    await user.upload(
      await within(feuille).findByLabelText("Choisir un fichier"),
      new File(["%PDF-1.7"], "decision.pdf", { type: "application/pdf" }),
    );
    await waitFor(() => expect(FauxEnvoi.envois).toHaveLength(1));
    act(() => FauxEnvoi.envois[0]!.terminer(200));
    await within(feuille).findByText(/^Fichier reçu/);
    await user.click(ajouter);
    // Listée avec son motif, sa pièce s'ouvre sans quitter l'écran.
    await user.click(
      await within(feuille).findByRole("button", {
        name: "Ouvrir la pièce de Prime de rentrée",
      }),
    );
    const visionneuse = await screen.findByRole("dialog", {
      name: "Prime de rentrée, Kabila Aline",
    });
    expect(
      await within(visionneuse).findByText(/Analyse antivirus en cours/),
    ).toBeInTheDocument();
    const [depot, rattachement] = ["/documents", "/payroll/contracts/k-1/components"].map(
      (chemin) =>
        appels.mock.calls.find(
          ([a]) => a.methode === "POST" && a.chemin === chemin,
        )![0].corps,
    );
    expect(depot).toMatchObject({
      owner_type: "contract",
      owner_id: "k-1",
      category: "other",
      access_level: "restricted",
      title: "Prime de rentrée, Kabila Aline",
    });
    expect(rattachement).toMatchObject({
      reason: "Rentrée scolaire",
      document_id: "d-9",
    });
  });
});

describe("avances", () => {
  const avance: Avance = {
    id: "a-1",
    employee: EMPLOYE,
    amount_minor: null,
    remaining_minor: null,
    reserved_minor: null,
    installment_minor: null,
    currency: "USD",
    request_date: "2026-12-02",
    reason: "Soins",
    status: "requested",
    requested_by: { user_id: "u-2", label: "Grâce Kalala" },
    approved_by: null,
    approved_at: null,
    cancel_reason: null,
    origin_run_id: null,
    document_id: null,
    repayments: [],
    can_repay: false,
    can_approve: true,
    can_cancel: true,
  };

  it("approuve une avance et prévient que le montant est masqué", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /payroll/advances": page([avance]),
      "POST /payroll/advances/a-1/approve": { corps: avance },
    });
    rendreEcran(<EcranRubriquesAvances />, {
      url: "/personnel/paie/rubriques?onglet=avances",
      session: { permissions: ["payroll.read", "payroll.approve"] },
    });
    await user.click(
      (await screen.findAllByRole("button", {
        name: "Actions sur l'avance de Kabila Aline",
      }))[0]!,
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Approuver…" }),
    );
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent("Le montant est masqué pour votre rôle.");
    await user.click(
      within(dialogue).getByRole("button", { name: "Approuver l'avance" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    expect(
      appels.mock.calls.filter(([a]) => a.methode === "POST"),
    ).toHaveLength(1);
  });

  it("trie par colonne, sauf par un montant masqué", async () => {
    const user = userEvent.setup();
    let lisible = false;
    const appels = simulerApi({
      "GET /payroll/advances": () =>
        page([
          lisible
            ? { ...avance, amount_minor: 10_000, remaining_minor: 10_000 }
            : avance,
        ]),
    });
    const ouvrir = () =>
      rendreEcran(<EcranRubriquesAvances />, {
        url: "/personnel/paie/rubriques?onglet=avances",
        session: { permissions: ["payroll.read", "payroll.approve"] },
      });
    const { unmount } = ouvrir();
    const tableau = await screen.findByRole("table");
    const triables = () =>
      within(screen.getByRole("table"))
        .getAllByRole("columnheader")
        .filter((entete) => within(entete).queryByRole("button"))
        .map((entete) => entete.textContent);
    expect(triables()).toEqual(["Employé", "Accordée le"]);
    await user.click(
      within(tableau).getByRole("button", { name: /Accordée le/ }),
    );
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("sort")).toMatch(
        /^-?request_date$/,
      ),
    );
    unmount();
    lisible = true;
    ouvrir();
    await screen.findAllByText("100,00 USD");
    expect(triables()).toEqual([
      "Employé",
      "Accordée le",
      "Montant",
      "Reste dû",
    ]);
  });

  it("range la pièce d'une avance dans le contrat de l'employé choisi", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /payroll/advances": page([]),
      "GET /payroll/employees": page([EMPLOYE]),
      "GET /documents": page([
        documentRecu({ id: "d-3", title: "Demande signée" }),
      ]),
      "POST /payroll/advances": { statut: 201, corps: avance },
    });
    rendreEcran(<EcranRubriquesAvances />, {
      url: "/personnel/paie/rubriques?onglet=avances",
      session: {
        // Sans droit de déposer : la pièce se choisit parmi celles du contrat.
        permissions: [...GESTION.permissions, "contract.read", "document.read"],
      },
    });
    await screen.findByText("Aucune avance n'est enregistrée.");
    await user.click(
      screen.getByRole("button", { name: "Enregistrer une avance" }),
    );
    const feuille = await screen.findByRole("dialog");
    expect(
      within(feuille).queryByRole("button", { name: "Joindre une pièce" }),
      "sans employé, on ne sait pas où la ranger",
    ).not.toBeInTheDocument();
    await user.click(within(feuille).getByLabelText("Employé"));
    await user.click(await screen.findByRole("option", { name: /Kabila Aline/ }));
    await user.type(
      await within(feuille).findByLabelText("Montant en USD"),
      "50",
    );
    await user.type(within(feuille).getByLabelText("Motif"), "Soins");
    await user.click(
      within(feuille).getByRole("button", { name: "Joindre une pièce" }),
    );
    await user.click(
      await within(feuille).findByRole("combobox", {
        name: /Pièce justificative/,
      }),
    );
    await user.click(await screen.findByRole("option", { name: /Demande signée/ }));
    const lu = appels.mock.calls.find(([a]) => a.chemin === "/documents")![0];
    expect(Object.fromEntries(lu.recherche)).toMatchObject({
      owner_type: "contract",
      owner_id: "k-1",
    });
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer l'avance" }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.find(([a]) => a.methode === "POST")?.[0].corps,
      ).toMatchObject({ reason: "Soins", document_id: "d-3" }),
    );
  });
});

const FICHE: Fiche = {
  id: "f-1",
  number: "FDP-2026-00001",
  own: true,
  currency: "CDF",
  base_currency: "USD",
  run: { id: "c-1", period_label: "Décembre 2026" },
  employee: EMPLOYE,
  lines: [
    {
      kind: "base",
      label: "Salaire de base",
      percentage: null,
      base_amount_minor: null,
      amount_minor: 1_000_000,
      note: null,
    },
  ],
  totals: {
    gross_minor: 1_000_000,
    deductions_minor: 0,
    advances_minor: 0,
    already_settled_minor: 0,
    overpaid_minor: 0,
    net_minor: 1_000_000,
    base_net_minor: 35_088,
  },
  payment_status: "paid",
  payment: {
    date: "2026-12-28",
    method: "Virement",
    reference: "VIR-1",
    document_id: null,
    currency: "CDF",
    amount_minor: 1_000_000,
    rounding_minor: 0,
    exchange_rate: null,
  },
  cancelled_on: null,
};

describe("fiches de paie", () => {
  it("liste les fiches de l'utilisateur", async () => {
    simulerApi({
      "GET /payroll/me/payslips": {
        corps: {
          items: [
            {
              id: "f-1",
              number: "FDP-2026-00001",
              period_label: "Décembre 2026",
              currency: "USD",
              gross_minor: 44_000,
              net_minor: 31_800,
              payment_status: "paid",
              payment_date: "2026-12-28",
              correction: false,
            },
            {
              id: "f-2",
              number: "FDP-2026-00002",
              period_label: "Novembre 2026",
              currency: "USD",
              gross_minor: 44_000,
              net_minor: 30_000,
              payment_status: "pending",
              payment_date: null,
              correction: false,
            },
          ],
        },
      },
    });
    rendreEcran(<EcranMesFiches />, { url: "/compte/fiches-de-paie" });
    const tableau = await screen.findByRole("table");
    expect(
      within(tableau).getByRole("link", { name: "Décembre 2026" }),
    ).toHaveAttribute("href", "/compte/fiches-de-paie/f-1");
    expect(within(tableau).getByText("318,00 USD")).toBeInTheDocument();
    expect(
      within(tableau).getByText("Versée le 28/12/2026"),
    ).toBeInTheDocument();
    expect(
      within(tableau).getByText("En attente de versement"),
    ).toBeInTheDocument();
  });

  it("marque une fiche annulée et la garde imprimable", async () => {
    simulerApi({
      "GET /payroll/payslips/f-3": {
        corps: { ...FICHE, id: "f-3", payment_status: "cancelled", cancelled_on: "2026-12-30" },
      },
      "GET /payroll/payslips/f-3/pdf": () =>
        new Response("%PDF-1.7", {
          status: 200,
          headers: { "Content-Type": "application/pdf" },
        }),
    });
    vi.stubGlobal(
      "URL",
      Object.assign(URL, {
        createObjectURL: () => "blob:fiche",
        revokeObjectURL: () => undefined,
      }),
    );
    rendreEcran(<EcranFiche id="f-3" />, { url: "/compte/fiches-de-paie/f-3" });
    expect(
      await screen.findByText("Fiche annulée le 30/12/2026"),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole("button", { name: "Imprimer" }),
    ).toBeEnabled();
  });

  it("montre le résumé et le document à imprimer", async () => {
    vi.stubGlobal(
      "URL",
      Object.assign(URL, {
        createObjectURL: () => "blob:fiche",
        revokeObjectURL: () => undefined,
      }),
    );
    const piece = { name: "Ouvrir la pièce du versement" };
    let document_id: string | null = null;
    simulerApi({
      "GET /payroll/payslips/f-1": () => ({
        corps: { ...FICHE, payment: { ...FICHE.payment, document_id } },
      }),
      "GET /documents/d-42": {
        corps: documentRecu({ id: "d-42", title: "Bordereau de décembre" }),
      },
      "GET /documents/d-42/download": {
        corps: {
          url: "http://stockage.test/objet",
          original_filename: "bordereau.pdf",
          expires_in: 300,
        },
      },
      "GET /objet": () => new Response("%PDF-1.7"),
      "GET /payroll/payslips/f-1/pdf": () =>
        new Response("%PDF-1.7", {
          status: 200,
          headers: { "Content-Type": "application/pdf" },
        }),
    });
    const { unmount } = rendreEcran(<EcranFiche id="f-1" />, {
      url: "/personnel/paie/fiches/f-1",
    });
    expect(
      await screen.findByRole("heading", {
        name: "Fiche de paie, décembre 2026",
      }),
    ).toBeInTheDocument();
    expect(screen.getByText(/Équivalent/)).toHaveTextContent("350,88 USD");
    expect(
      await screen.findByTitle("Fiche de paie FDP-2026-00001"),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Imprimer" })).toBeEnabled();
    expect(screen.queryByRole("button", piece)).not.toBeInTheDocument();
    unmount();

    // La preuve du versement, pour qui peut la lire.
    document_id = "d-42";
    rendreEcran(<EcranFiche id="f-1" />, { url: "/personnel/paie/fiches/f-1" });
    await userEvent.click(await screen.findByRole("button", piece));
    expect(
      await screen.findByRole("dialog", { name: "Bordereau de décembre" }),
    ).toBeInTheDocument();
  });

  it("dit la somme remise, le taux et l'arrondi, même sans contrat", async () => {
    vi.stubGlobal(
      "URL",
      Object.assign(URL, {
        createObjectURL: () => "blob:fiche",
        revokeObjectURL: () => undefined,
      }),
    );
    simulerApi({
      "GET /payroll/payslips/f-4": {
        corps: {
          ...FICHE,
          id: "f-4",
          currency: "USD",
          contract: null,
          lines: [
            {
              kind: "earning",
              label: "Versement exceptionnel",
              percentage: null,
              base_amount_minor: null,
              amount_minor: 7_550,
              note: "Surveillance des examens",
            },
          ],
          totals: {
            ...FICHE.totals,
            gross_minor: 7_550,
            net_minor: 7_550,
            base_net_minor: 7_550,
          },
          payment: {
            ...FICHE.payment,
            amount_minor: 212_200,
            rounding_minor: 45,
            exchange_rate: {
              id: "x-1",
              from_currency: "USD",
              to_currency: "CDF",
              rate: "2810",
              effective_at: "2026-12-20T08:00:00Z",
            },
          },
        },
      },
      "GET /payroll/payslips/f-4/pdf": () =>
        new Response("%PDF-1.7", {
          status: 200,
          headers: { "Content-Type": "application/pdf" },
        }),
    });
    rendreEcran(<EcranFiche id="f-4" />, { url: "/compte/fiches-de-paie/f-4" });
    expect(await screen.findByText(/^Somme remise/)).toHaveTextContent(
      "Somme remise : 212 200 CDF, pour 75,50 USD, à 1 USD = 2 810 CDF, en vigueur le 20/12/2026. Arrondi au billet supérieur : 45 CDF de plus.",
    );
  });
});
