/** Années scolaires, périodes et calendrier (UX-SET-01, US-06-03). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  EcranCalendrier,
  EcranNouvelleAnnee,
} from "@/features/tenant/annee-edition";
import { EcranAnnees } from "@/features/tenant/annees";
import { versDateLocale, versInstant } from "@/features/tenant/fuseau";
import type { Annee, ModeleAnnee, Periode } from "@/features/tenant/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { routeur } from "../aide/navigation";

function periode(partiel: Partial<Periode> & Pick<Periode, "id" | "name">): Periode {
  return {
    academic_year_id: "a-1",
    parent_period_id: "s-1",
    sequence: 1,
    period_type: "term",
    start_date: "2026-09-07",
    end_date: "2026-11-22",
    status: "planned",
    grading_open_at: null,
    grading_close_at: null,
    version: 1,
    evaluation_count: 0,
    unpublished_count: 0,
    ...partiel,
  };
}

const ANNEE: Annee = {
  id: "a-1",
  name: "2026-2027",
  start_date: "2026-09-07",
  end_date: "2027-07-02",
  status: "active",
  closed_at: null,
  version: 2,
  periods: [
    periode({
      id: "s-1",
      name: "1er semestre",
      parent_period_id: null,
      period_type: "semester",
      end_date: "2027-02-07",
      status: "open",
    }),
    periode({
      id: "p-1",
      name: "1re période",
      status: "open",
      evaluation_count: 9,
      unpublished_count: 3,
    }),
    periode({
      id: "p-2",
      name: "2e période",
      start_date: "2026-11-23",
      end_date: "2027-02-07",
    }),
  ],
};

const GESTION = {
  permissions: ["academic.year.manage", "academic.class.read"],
};
const url = "/configuration/annees";

function api(annee: Annee, partiel: ReponsesApi = {}) {
  return simulerApi({
    "GET /academics/years": { corps: { items: [annee] } },
    [`GET /academics/years/${annee.id}`]: { corps: annee },
    ...partiel,
  });
}

const envois = (appels: ReturnType<typeof simulerApi>, methode: string) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel) => appel.methode === methode);

const refus = (statut: number, code: string, message: string, details: string[] = []) => ({
  statut,
  corps: { code, message, details, request_id: "req_3" },
});

/** Ouvre le menu d'une ligne du tableau (et non de la liste mobile). */
async function ouvrirMenu(
  user: ReturnType<typeof userEvent.setup>,
  libelle: string,
) {
  const [menu] = await screen.findAllByRole("button", { name: libelle });
  await user.click(menu!);
}

afterEach(() => vi.unstubAllGlobals());

describe("années scolaires", () => {
  it("invite à créer la première année", async () => {
    simulerApi({ "GET /academics/years": { corps: { items: [] } } });
    rendreEcran(<EcranAnnees />, { url, session: GESTION });
    expect(
      await screen.findByText("Aucune année scolaire n'est définie."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Créer la première année" }),
    ).toHaveAttribute("href", "/configuration/annees/nouvelle");
  });

  it("montre le calendrier de l'année et l'état de chaque période", async () => {
    api(ANNEE);
    rendreEcran(<EcranAnnees />, { url, session: GESTION });
    const tableau = await screen.findByRole("table", {
      name: "Périodes de l'année 2026-2027",
    });
    expect(screen.getByRole("heading", { name: "2026-2027" })).toBeInTheDocument();
    expect(
      screen.getByText("Année en cours · Du 7 septembre 2026 au 2 juillet 2027"),
    ).toBeInTheDocument();
    const lignes = within(tableau).getAllByRole("row").slice(1);
    expect(lignes).toHaveLength(3);
    expect(lignes[1]).toHaveTextContent("1re période");
    expect(lignes[1]).toHaveTextContent("7 sept. 2026 – 22 nov. 2026");
    expect(lignes[1]).toHaveTextContent("Ouverte");
    expect(lignes[2]).toHaveTextContent("Planifiée");
    expect(document.querySelector('[data-slot="frise"]')).toHaveAttribute(
      "aria-hidden",
      "true",
    );
  });

  it("ouvre une période à la saisie des notes", async () => {
    const user = userEvent.setup();
    const appels = api(ANNEE, {
      "POST /academics/periods/p-2/status": { corps: ANNEE.periods[2] },
    });
    rendreEcran(<EcranAnnees />, { url, session: GESTION });
    const [ouvrir] = await screen.findAllByRole("button", {
      name: "Ouvrir « 2e période »",
    });
    await user.click(ouvrir!);
    await waitFor(() =>
      expect(envois(appels, "POST")[0]?.corps).toEqual({ status: "open" }),
    );
  });

  it("avertit des notes non publiées avant de clôturer et garde le refus affiché", async () => {
    const user = userEvent.setup();
    const appels = api(ANNEE, {
      "POST /academics/periods/p-1/status": refus(
        409,
        "CONCURRENT_UPDATE",
        "Une autre opération est en cours sur ces données. Réessayez.",
      ),
    });
    rendreEcran(<EcranAnnees />, { url, session: GESTION });
    const [cloturer] = await screen.findAllByRole("button", {
      name: "Clôturer « 1re période »",
    });
    await user.click(cloturer!);
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Clôturer « 1re période » ?",
    });
    expect(dialogue).toHaveTextContent(
      "Les notes de 3 évaluations ne sont pas publiées.",
    );
    expect(envois(appels, "POST")).toHaveLength(0);
    await user.click(
      within(dialogue).getByRole("button", { name: "Clôturer la période" }),
    );
    expect(
      await within(dialogue).findByText(/Une autre opération est en cours/),
    ).toBeInTheDocument();
    expect(envois(appels, "POST")[0]?.corps).toEqual({ status: "closed" });
  });

  it("exige un motif pour rouvrir une période", async () => {
    const user = userEvent.setup();
    const cloturee = {
      ...ANNEE,
      periods: ANNEE.periods.map((p) =>
        p.id === "p-1" ? { ...p, status: "closed" as const } : p,
      ),
    };
    const appels = api(cloturee, {
      "POST /academics/periods/p-1/status": { corps: ANNEE.periods[1] },
    });
    rendreEcran(<EcranAnnees />, { url, session: GESTION });
    await ouvrirMenu(user, "Actions pour 1re période");
    await user.click(
      await screen.findByRole("menuitem", { name: "Rouvrir la période" }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Rouvrir « 1re période » ?",
    });
    await user.click(
      within(dialogue).getByRole("button", { name: "Rouvrir la période" }),
    );
    expect(within(dialogue).getByLabelText("Motif")).toHaveAccessibleDescription(
      "Indiquez le motif, en 5 caractères au moins.",
    );
    expect(envois(appels, "POST")).toHaveLength(0);
    await user.type(
      within(dialogue).getByLabelText("Motif"),
      "Notes de français oubliées",
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Rouvrir la période" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels, "POST")[0]?.corps).toEqual({
      status: "open",
      reason: "Notes de français oubliées",
    });
  });

  it("active une année en préparation après confirmation", async () => {
    const user = userEvent.setup();
    const planifiee = { ...ANNEE, status: "planned" as const };
    const appels = api(planifiee, {
      "POST /academics/years/a-1/activate": { corps: ANNEE },
    });
    rendreEcran(<EcranAnnees />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Activer l'année" }),
    );
    // Rien ne s'ouvre tant que l'année n'est pas active.
    expect(
      screen.queryByRole("button", { name: "Ouvrir « 2e période »" }),
    ).not.toBeInTheDocument();
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Activer l'année 2026-2027 ?",
    });
    await user.click(
      within(dialogue).getByRole("button", { name: "Activer l'année" }),
    );
    await waitFor(() => expect(envois(appels, "POST")).toHaveLength(1));
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
  });

  it("sépare les années en onglets, l'année en cours d'abord", async () => {
    const suivante: Annee = {
      ...ANNEE,
      id: "a-2",
      name: "2027-2028",
      status: "planned",
      start_date: "2027-09-06",
      end_date: "2028-07-02",
      periods: [],
    };
    const user = userEvent.setup();
    simulerApi({
      "GET /academics/years": { corps: { items: [suivante, ANNEE] } },
      "GET /academics/years/a-1": { corps: ANNEE },
      "GET /academics/years/a-2": { corps: suivante },
    });
    rendreEcran(<EcranAnnees />, { url, session: GESTION });
    const onglets = await screen.findAllByRole("tab");
    expect(onglets.map((onglet) => onglet.textContent)).toEqual([
      "2026-2027",
      "2027-2028",
    ]);
    await user.click(onglets[1]!);
    expect(
      await screen.findByText("Cette année n'a pas encore de période."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/une fois l'année 2026-2027 clôturée/),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Activer l'année" }),
    ).not.toBeInTheDocument();
  });

  it("se consulte sans action pour un enseignant", async () => {
    api(ANNEE);
    rendreEcran(<EcranAnnees />, {
      url,
      session: { permissions: ["academic.class.read"] },
    });
    await screen.findByRole("table", { name: "Périodes de l'année 2026-2027" });
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Modifier le calendrier" }),
    ).not.toBeInTheDocument();
  });
});

function modele(debut: string, fin: string): ModeleAnnee {
  return {
    name: "2026-2027",
    start_date: debut,
    end_date: fin,
    periods: [
      {
        name: "1er semestre",
        period_type: "semester",
        start_date: debut,
        end_date: "2027-02-07",
        periods: [
          {
            name: "1re période",
            period_type: "term",
            start_date: debut,
            end_date: "2026-11-22",
          },
        ],
      },
    ],
  };
}

describe("calendrier d'une année", () => {
  it("propose un calendrier qui suit les dates de l'année, puis le crée", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /academics/years/template": ({ recherche }) => ({
        corps: modele(
          recherche.get("start_date") ?? "2026-09-07",
          recherche.get("end_date") ?? "2027-07-02",
        ),
      }),
      "POST /academics/years": { statut: 201, corps: ANNEE },
    });
    rendreEcran(<EcranNouvelleAnnee />, {
      url: "/configuration/annees/nouvelle",
      session: GESTION,
    });
    const debuts = await screen.findAllByLabelText("Premier jour");
    expect(debuts).toHaveLength(3);
    expect(debuts[2]).toHaveValue("2026-09-07");

    await user.clear(debuts[0]!);
    await user.type(debuts[0]!, "2026-09-14");
    await waitFor(() =>
      expect(screen.getAllByLabelText("Premier jour")[2]).toHaveValue(
        "2026-09-14",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Créer l'année" }));
    await waitFor(() =>
      expect(routeur.push).toHaveBeenCalledWith(
        "/configuration/annees?voir=a-1",
      ),
    );
    expect(envois(appels, "POST")[0]?.corps).toEqual(
      modele("2026-09-14", "2027-07-02"),
    );
  });

  it("garde les dates retouchées à la main", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /academics/years/template": ({ recherche }) => ({
        corps: modele(
          recherche.get("start_date") ?? "2026-09-07",
          recherche.get("end_date") ?? "2027-07-02",
        ),
      }),
    });
    rendreEcran(<EcranNouvelleAnnee />, { session: GESTION });
    const fins = await screen.findAllByLabelText("Dernier jour");
    await user.clear(fins[2]!);
    await user.type(fins[2]!, "2026-11-14");
    const debut = screen.getAllByLabelText("Premier jour")[0]!;
    await user.clear(debut);
    await user.type(debut, "2026-09-14");
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Recalculer les dates" }),
      ).toBeInTheDocument(),
    );
    expect(screen.getAllByLabelText("Dernier jour")[2]).toHaveValue("2026-11-14");
    await user.click(
      screen.getByRole("button", { name: "Recalculer les dates" }),
    );
    expect(screen.getAllByLabelText("Dernier jour")[2]).toHaveValue("2026-11-22");
  });

  it("envoie toutes les périodes ensemble et place les refus sous leur champ", async () => {
    const user = userEvent.setup();
    const appels = api(ANNEE, {
      "PUT /academics/years/a-1": refus(
        409,
        "PERIOD_OVERLAP",
        "Deux périodes de même niveau ne peuvent pas se chevaucher.",
        [
          "periods.0.periods.0.end_date : Chevauche « 2e période », du 23 novembre 2026 au 7 février 2027.",
        ],
      ),
    });
    rendreEcran(<EcranCalendrier id="a-1" />, {
      url: "/configuration/annees/a-1",
      session: GESTION,
    });
    const semestre = await screen.findByRole("group", { name: "1er semestre" });
    const fin = within(semestre).getAllByLabelText("Dernier jour")[1]!;
    await user.clear(fin);
    await user.type(fin, "2026-12-05");
    // Une période déjà enregistrée ne se retire pas depuis ce formulaire.
    expect(
      screen.queryByRole("button", { name: /^Retirer/ }),
    ).not.toBeInTheDocument();
    await user.click(
      within(semestre).getByRole("button", {
        name: "Ajouter une période dans « 1er semestre »",
      }),
    );
    await user.click(
      screen.getByRole("button", { name: "Retirer « Période 3 »" }),
    );
    await user.click(
      screen.getByRole("button", { name: "Enregistrer le calendrier" }),
    );
    await waitFor(() =>
      expect(
        within(semestre).getAllByLabelText("Dernier jour")[1],
      ).toHaveAccessibleDescription(/Chevauche « 2e période »/),
    );
    expect(envois(appels, "PUT")[0]?.corps).toMatchObject({
      name: "2026-2027",
      version: 2,
      periods: [
        {
          id: "s-1",
          version: 1,
          periods: [
            { id: "p-1", version: 1, end_date: "2026-12-05" },
            { id: "p-2", version: 1, end_date: "2027-02-07" },
          ],
        },
      ],
    });
  });

  it("n'ouvre pas le formulaire d'une année clôturée", async () => {
    api({ ...ANNEE, status: "closed" });
    rendreEcran(<EcranCalendrier id="a-1" />, { session: GESTION });
    expect(
      await screen.findByText("Cette année est clôturée."),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Enregistrer le calendrier" }),
    ).not.toBeInTheDocument();
  });
});

describe("dates de saisie des notes", () => {
  it("convertit un jour de l'école en instant, dans ses deux fuseaux", () => {
    expect(versInstant("2026-11-23", "00:00:00", "Africa/Kinshasa")).toBe(
      "2026-11-22T23:00:00.000Z",
    );
    expect(versInstant("2026-11-23", "23:59:59", "Africa/Lubumbashi")).toBe(
      "2026-11-23T21:59:59.000Z",
    );
    expect(versDateLocale("2026-11-22T23:00:00Z", "Africa/Kinshasa")).toBe(
      "2026-11-23",
    );
    expect(versDateLocale(null, "Africa/Kinshasa")).toBe("");
  });

  it("enregistre la fenêtre sans toucher aux dates de la période", async () => {
    const user = userEvent.setup();
    const appels = api(ANNEE, {
      "PUT /academics/periods/p-1": { corps: ANNEE.periods[1] },
    });
    rendreEcran(<EcranAnnees />, { url, session: GESTION });
    await ouvrirMenu(user, "Actions pour 1re période");
    await user.click(
      await screen.findByRole("menuitem", { name: "Dates de saisie des notes" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Dates de saisie des notes",
    });
    await user.type(
      within(feuille).getByLabelText(/^Premier jour/),
      "2026-11-09",
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer les dates" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels, "PUT")[0]?.corps).toEqual({
      name: "1re période",
      start_date: "2026-09-07",
      end_date: "2026-11-22",
      version: 1,
      grading_open_at: "2026-11-08T23:00:00.000Z",
      grading_close_at: null,
    });
  });

  it("refuse la création et le calendrier à qui ne gère pas les années", () => {
    const appels = simulerApi({});
    const session = { permissions: ["academic.class.read"] };
    const { unmount } = rendreEcran(<EcranNouvelleAnnee />, { session });
    expect(
      screen.getByText("Vous n'avez pas accès à cette page"),
    ).toBeInTheDocument();
    unmount();
    rendreEcran(<EcranCalendrier id="a-1" />, { session });
    expect(
      screen.getByText("Vous n'avez pas accès à cette page"),
    ).toBeInTheDocument();
    expect(appels).not.toHaveBeenCalled();
  });
});
