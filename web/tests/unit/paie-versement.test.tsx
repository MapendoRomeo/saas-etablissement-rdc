/** Versement des salaires : devise remise, taux, arrondi, motif de l'auteur, preuve. */

import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EcranCycle } from "@/features/paie/cycle";
import type {
  ApercuVersement,
  CycleDetail,
  TauxDeChange,
} from "@/features/paie/types";
import { aujourdhui } from "@/lib/format";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { FauxEnvoi, REGLAGES, enAnalyse } from "./documents-jeu";
import {
  AUCUNE_VARIABLE,
  FICHE_DUE,
  LIGNE,
  MODES,
  OUI,
  cycle,
  incomplet,
  page,
  refus,
  versee,
} from "./paie-jeu";

const TAUX: TauxDeChange = {
  id: "x-1",
  from_currency: "USD",
  to_currency: "CDF",
  rate: "2810.00000000",
  effective_at: "2026-12-20T08:00:00Z",
};

/** 318,00 USD et 500 000 CDF, tout remis en francs. */
const apercu = (taux = TAUX, somme = 893_600): { corps: ApercuVersement } => ({
  corps: {
    exchange_rate: taux,
    rounding_unit_minor: 50,
    totals: [
      {
        contract_currency: "USD",
        currency: "CDF",
        employee_count: 1,
        net_minor: 31_800,
        amount_minor: somme,
        rounding_minor: 20,
      },
      {
        contract_currency: "CDF",
        currency: "CDF",
        employee_count: 1,
        net_minor: 500_000,
        amount_minor: 500_000,
        rounding_minor: 0,
      },
    ],
  },
});

function aVerser(partiel: Partial<CycleDetail> = {}) {
  const base = cycle();
  return cycle({
    status: "approved",
    employee_count: 2,
    actions: { ...base.actions, pay: OUI },
    totals: [
      base.totals[0]!,
      { ...base.totals[0]!, currency: "CDF", net_minor: 500_000 },
    ],
    ...partiel,
  });
}

async function ouvrir(detail: CycleDetail, reponses: ReponsesApi = {}) {
  const appels = simulerApi({
    ...MODES,
    "GET /payroll/runs/c-1": { corps: detail },
    "GET /payroll/runs/c-1/items": page([LIGNE]),
    "GET /payroll/variables": { corps: AUCUNE_VARIABLE },
    ...reponses,
  });
  rendreEcran(<EcranCycle id="c-1" />, {
    url: "/personnel/paie/c-1",
    session: {
      permissions: [
        "payroll.read",
        "salary.read",
        "document.read",
        "document.upload",
      ],
    },
  });
  return {
    user: userEvent.setup(),
    appels,
    envois: () =>
      appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ chemin }) => /\/(pay|payment)$/.test(chemin)),
  };
}

async function ouvrirVersement(user: ReturnType<typeof userEvent.setup>) {
  await user.click(
    await screen.findByRole("button", { name: "Enregistrer le versement" }),
  );
  const feuille = await screen.findByRole("dialog", {
    name: "Enregistrer le versement des salaires",
  });
  await user.type(
    await within(feuille).findByLabelText("Référence"),
    "BORD-12",
  );
  return feuille;
}

async function remettreEn(
  user: ReturnType<typeof userEvent.setup>,
  feuille: HTMLElement,
  devise: string,
) {
  await user.click(
    within(feuille).getByRole("combobox", { name: /^Devise remise/ }),
  );
  await user.click(await screen.findByRole("option", { name: devise }));
}

const enregistrer = (feuille: HTMLElement) =>
  within(feuille).getByRole("button", { name: "Enregistrer le versement" });

beforeEach(() => {
  FauxEnvoi.envois = [];
});
afterEach(() => vi.unstubAllGlobals());

describe("devise remise", () => {
  it("montre la somme, le taux et l'arrondi avant de remettre des francs, puis envoie ce taux", async () => {
    const { user, appels, envois } = await ouvrir(aVerser(), {
      "GET /payroll/runs/c-1/payout": apercu(),
      "POST /payroll/runs/c-1/pay": { corps: cycle({ status: "paid" }) },
    });
    const feuille = await ouvrirVersement(user);
    // Rien ne change de devise : ni calcul, ni règle à lire.
    expect(within(feuille).queryByText("À remettre")).not.toBeInTheDocument();
    await remettreEn(user, feuille, "Francs congolais (CDF), pour tous");
    const total = await within(feuille).findByText("À remettre");
    expect(total.parentElement).toHaveTextContent("1 393 600 CDF");
    expect(within(feuille).getByText("Taux").parentElement).toHaveTextContent(
      "1 USD = 2 810 CDF, en vigueur le 20/12/2026",
    );
    expect(
      within(feuille).getByText("Salaires fixés en USD").parentElement,
    ).toHaveTextContent("318,00 USD");
    expect(
      within(feuille).getByText("Arrondi aux billets").parentElement,
    ).toHaveTextContent("20 CDF de plus");
    expect(
      within(feuille).getByText(/monte au billet de 50 CDF suivant/),
    ).toHaveTextContent("personne ne reçoit moins que son dû");
    const lu = appels.mock.calls.find(([a]) => a.chemin.endsWith("/payout"))![0];
    expect(Object.fromEntries(lu.recherche)).toEqual({
      currency: "CDF",
      payment_date: aujourdhui(),
    });
    await user.click(enregistrer(feuille));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(envois()).toHaveLength(1);
    expect(envois()[0]!.corps).toMatchObject({
      currency: "CDF",
      exchange_rate_id: "x-1",
      exception_reason: null,
      document_id: null,
      failures: [],
    });
  });

  it("n'envoie ni devise ni taux quand chacun reçoit celle de son contrat", async () => {
    const { user, appels, envois } = await ouvrir(aVerser(), {
      "POST /payroll/runs/c-1/pay": { corps: cycle({ status: "paid" }) },
    });
    await user.click(enregistrer(await ouvrirVersement(user)));
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({
      currency: null,
      exchange_rate_id: null,
    });
    expect(
      appels.mock.calls.some(([a]) => a.chemin.endsWith("/payout")),
    ).toBe(false);
  });

  it("relit la somme quand un autre taux vient d'être validé, sans rien verser", async () => {
    const nouveau = { ...TAUX, id: "x-2", rate: "2850.00000000" };
    let valide = TAUX;
    const { user, envois } = await ouvrir(aVerser(), {
      "GET /payroll/runs/c-1/payout": () =>
        valide === TAUX ? apercu() : apercu(nouveau, 906_300),
      "POST /payroll/runs/c-1/pay": ({ corps }) => {
        if ((corps as { exchange_rate_id: string }).exchange_rate_id === "x-2") {
          return { corps: cycle({ status: "paid" }) };
        }
        valide = nouveau;
        return refus(
          "EXCHANGE_RATE_CHANGED",
          "Un autre taux de change vient d'être validé. Relisez les montants, puis enregistrez de nouveau.",
        );
      },
    });
    const feuille = await ouvrirVersement(user);
    await remettreEn(user, feuille, "Francs congolais (CDF), pour tous");
    await within(feuille).findByText(/2 810 CDF/);
    await user.click(enregistrer(feuille));
    expect(
      await within(feuille).findByText(/Relisez les montants/),
    ).toBeInTheDocument();
    expect(await within(feuille).findByText(/2 850 CDF/)).toBeInTheDocument();
    expect(
      within(feuille).getByText("À remettre").parentElement,
    ).toHaveTextContent("1 406 300 CDF");
    await user.click(enregistrer(feuille));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(
      envois().map(
        ({ corps }) => (corps as { exchange_rate_id: string }).exchange_rate_id,
      ),
    ).toEqual(["x-1", "x-2"]);
  });

  it("mène aux taux de change quand aucun n'est validé ce jour-là", async () => {
    const { user } = await ouvrir(aVerser(), {
      "GET /payroll/runs/c-1/payout": refus(
        "EXCHANGE_RATE_REQUIRED",
        "Aucun taux de change validé n'était en vigueur ce jour-là.",
        422,
        ["currency : Aucun taux de change validé n'était en vigueur ce jour-là."],
      ),
    });
    const feuille = await ouvrirVersement(user);
    await remettreEn(user, feuille, "Francs congolais (CDF), pour tous");
    expect(
      await within(feuille).findByRole("link", {
        name: "Ouvrir les taux de change",
      }),
    ).toHaveAttribute("href", "/finances/taux");
  });

  it("propose l'autre devise pour un salaire, et garde les deux taux après un échec", async () => {
    const enFrancs = {
      currency: "CDF" as const,
      amount_minor: 893_600,
      rounding_minor: 20,
      exchange_rate: TAUX,
    };
    const due = structuredClone(FICHE_DUE);
    Object.assign(due.payslip!.payments[0]!, enFrancs);
    const { user, envois } = await ouvrir(incomplet(), {
      "GET /payroll/runs/c-1/items": page([due]),
      "GET /payroll/payslips/f-1/payout": {
        corps: { ...apercu().corps, totals: [apercu().corps.totals[0]!] },
      },
      "POST /payroll/payslips/f-1/payment": {
        statut: 201,
        corps: due.payslip,
      },
    });
    // Ce qui était parti, à quel taux : lisible même revenu.
    expect(
      (await screen.findAllByText(/VIR-2026-0042 non abouti/))[0],
    ).toHaveTextContent("893 600 CDF, à 1 USD = 2 810 CDF");
    await user.click(
      screen.getByRole("button", { name: "Verser le salaire de Kabila Aline" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Verser le salaire de Kabila Aline",
    });
    await user.type(
      await within(feuille).findByLabelText("Référence"),
      "BORD-13",
    );
    await user.click(
      within(feuille).getByRole("combobox", { name: /^Devise remise/ }),
    );
    expect(
      (await screen.findAllByRole("option")).map(({ textContent }) => textContent),
    ).toEqual([
      "Dollars américains (USD), comme au contrat",
      "Francs congolais (CDF)",
    ]);
    await user.click(
      screen.getByRole("option", { name: "Francs congolais (CDF)" }),
    );
    expect(
      (await within(feuille).findByText("À remettre")).parentElement,
    ).toHaveTextContent("893 600 CDF");
    await user.click(
      within(feuille).getByRole("button", { name: "Verser ce salaire" }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({
      currency: "CDF",
      exchange_rate_id: "x-1",
    });
  });

  it("dit sur la paie versée ce qui est parti, à quel taux, et sur chaque salaire", async () => {
    const verse = versee();
    Object.assign(verse.payslip!.payments[0]!, {
      currency: "CDF",
      amount_minor: 893_600,
      rounding_minor: 20,
      exchange_rate: TAUX,
    });
    const { user } = await ouvrir(
      cycle({
        status: "paid",
        paid_at: "2026-12-28T09:00:00Z",
        payouts: apercu().corps.totals.map((total, rang) => ({
          ...total,
          exchange_rate: rang === 0 ? TAUX : null,
        })),
      }),
      { "GET /payroll/runs/c-1/items": page([verse]) },
    );
    const sommes = await screen.findByRole("region", { name: "Sommes remises" });
    const [dollars, francs] = within(sommes).getAllByRole("listitem");
    expect(dollars).toHaveTextContent(
      "1 employé, contrat en USDPour 318,00 USD, à 1 USD = 2 810 CDF, en vigueur le 20/12/2026. Arrondi aux billets : 20 CDF de plus893 600 CDF",
    );
    expect(francs).toHaveTextContent("Dans la devise du contrat500 000 CDF");
    const livre = await screen.findByRole("table", { name: /Paies en USD/ });
    await user.click(within(livre).getByRole("button", { name: "Kabila Aline" }));
    const detail = await screen.findByRole("dialog", { name: "Kabila Aline" });
    expect(within(detail).getByText(/^Somme remise/)).toHaveTextContent(
      "Somme remise : 893 600 CDF, pour 318,00 USD, à 1 USD = 2 810 CDF, en vigueur le 20/12/2026. Arrondi au billet supérieur : 20 CDF de plus.",
    );
  });
});

describe("école sans troisième personne", () => {
  const parAuteur = aVerser({
    actions: { ...cycle().actions, pay: { ...OUI, exception: true } },
  });

  it("dit la règle, exige un motif et l'envoie", async () => {
    const { user, envois } = await ouvrir(parAuteur, {
      "POST /payroll/runs/c-1/pay": { corps: cycle({ status: "paid" }) },
    });
    const feuille = await ouvrirVersement(user);
    expect(
      within(feuille).getByText(/une la prépare, une autre l'approuve/),
    ).toHaveTextContent(
      "un motif inscrit au journal et signalé au propriétaire de l'école",
    );
    await user.type(
      within(feuille).getByLabelText("Motif de l'exception"),
      "Seule",
    );
    await user.click(enregistrer(feuille));
    expect(
      await within(feuille).findByText(
        "Expliquez l'exception en 10 caractères au moins.",
      ),
    ).toBeInTheDocument();
    expect(envois()).toHaveLength(0);
    await user.type(
      within(feuille).getByLabelText("Motif de l'exception"),
      " comptable de l'école",
    );
    await user.click(enregistrer(feuille));
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({
      exception_reason: "Seule comptable de l'école",
    });
  });

  it("n'en parle pas à la troisième personne, et garde le motif sur la paie", async () => {
    const { user } = await ouvrir(aVerser());
    const feuille = await ouvrirVersement(user);
    expect(
      within(feuille).queryByLabelText("Motif de l'exception"),
    ).not.toBeInTheDocument();
  });

  it("garde le motif de l'auteur sur la paie versée", async () => {
    await ouvrir(
      cycle({
        status: "paid",
        payment_exception_reason: "Seule comptable de l'école",
      }),
    );
    const suivi = await screen.findByRole("region", { name: "Suivi" });
    expect(
      within(suivi).getByText("Versé par la personne qui l'a préparé"),
    ).toBeInTheDocument();
    expect(
      within(suivi).getByText("Seule comptable de l'école"),
    ).toBeInTheDocument();
  });
});

describe("virements refusés", () => {
  it("oublie les employés cochés quand on coupe l'interrupteur", async () => {
    const { user, envois } = await ouvrir(aVerser(), {
      "POST /payroll/runs/c-1/pay": { corps: cycle({ status: "paid" }) },
    });
    const feuille = await ouvrirVersement(user);
    const interrupteur = within(feuille).getByRole("switch", {
      name: "La banque a refusé des virements",
    });
    await user.click(interrupteur);
    await user.click(
      await within(feuille).findByRole("checkbox", { name: "Kabila Aline" }),
    );
    await user.type(
      within(feuille).getByLabelText("Motif du refus, Kabila Aline"),
      "Compte clôturé",
    );
    await user.click(interrupteur);
    // Rallumé, il ne ramène pas l'ancien choix.
    await user.click(interrupteur);
    expect(
      await within(feuille).findByRole("checkbox", { name: "Kabila Aline" }),
    ).not.toBeChecked();
    await user.click(interrupteur);
    await user.click(enregistrer(feuille));
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({ failures: [] });
  });
});

describe("preuve déposée sur place", () => {
  const DEPOT: ReponsesApi = {
    "GET /documents/settings": { corps: REGLAGES },
    "POST /documents": {
      statut: 201,
      corps: {
        document: enAnalyse({ id: "d-9" }),
        upload: {
          method: "PUT",
          url: "http://stockage.test/depot/d-9?signature=x",
          headers: {},
          expires_in: 900,
        },
      },
    },
    "POST /documents/d-9/complete": { corps: enAnalyse({ id: "d-9" }) },
    "DELETE /documents/d-9": { statut: 204 },
  };

  async function deposer(
    user: ReturnType<typeof userEvent.setup>,
    feuille: HTMLElement,
  ) {
    await user.click(
      within(feuille).getByRole("button", { name: "Joindre une pièce" }),
    );
    await user.upload(
      await within(feuille).findByLabelText("Choisir un fichier"),
      new File(["%PDF-1.7"], "bordereau.pdf", { type: "application/pdf" }),
    );
    await waitFor(() => expect(FauxEnvoi.envois).toHaveLength(1));
  }

  it("part avec le versement, réservée à qui voit les salaires", async () => {
    vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
    const { user, appels, envois } = await ouvrir(aVerser(), {
      ...DEPOT,
      "POST /payroll/runs/c-1/pay": { corps: cycle({ status: "paid" }) },
    });
    const feuille = await ouvrirVersement(user);
    await deposer(user, feuille);
    const demande = appels.mock.calls.find(
      ([a]) => a.methode === "POST" && a.chemin === "/documents",
    )![0];
    expect(demande.corps).toMatchObject({
      owner_type: "school",
      owner_id: null,
      category: "payroll_proof",
      access_level: "restricted",
      title: "Preuve de paiement, décembre 2026",
      original_filename: "bordereau.pdf",
    });
    // Enregistrer avant la fin de l'envoi perdrait la pièce.
    await user.click(enregistrer(feuille));
    expect(
      await within(feuille).findByText(
        "Attendez la fin de l'envoi de la pièce.",
      ),
    ).toBeInTheDocument();
    expect(envois()).toHaveLength(0);
    act(() => FauxEnvoi.envois[0]!.terminer(200));
    expect(
      await within(feuille).findByText(
        "Fichier reçu. Il s'ouvrira après l'analyse antivirus.",
      ),
    ).toBeInTheDocument();
    await user.click(enregistrer(feuille));
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({ document_id: "d-9" });
    expect(appels.mock.calls.some(([a]) => a.methode === "DELETE")).toBe(false);
  });

  it("ne laisse pas un fichier sans objet quand le versement est abandonné", async () => {
    vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
    const { user, appels } = await ouvrir(aVerser(), DEPOT);
    const feuille = await ouvrirVersement(user);
    await deposer(user, feuille);
    act(() => FauxEnvoi.envois[0]!.terminer(200));
    await within(feuille).findByText(/^Fichier reçu/);
    await user.click(within(feuille).getByRole("button", { name: "Annuler" }));
    await waitFor(() =>
      expect(
        appels.mock.calls
          .filter(([a]) => a.methode === "DELETE")
          .map(([a]) => a.chemin),
      ).toEqual(["/documents/d-9"]),
    );
  });
});
