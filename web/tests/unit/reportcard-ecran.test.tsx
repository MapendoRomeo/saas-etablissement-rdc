import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranBulletins } from "@/features/reportcard/ecran-bulletins";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import {
  ANNEE,
  CLASSE,
  MBUYI,
  bulletin,
  controles,
} from "./reportcard-donnees";

const DIRECTION = [
  "reportcard.read",
  "reportcard.generate",
  "reportcard.publish",
];

function rendre(reponses: ReponsesApi, permissions = DIRECTION, url = "") {
  const appels = simulerApi({
    "GET /academics/classes": { corps: { items: [CLASSE] } },
    "GET /academics/years/a-2026": { corps: ANNEE },
    "GET /report-cards/checks": { corps: controles() },
    ...reponses,
  });
  rendreEcran(<EcranBulletins />, {
    url: `/enseignement/bulletins${url}`,
    session: { permissions },
  });
  const envois = (chemin: string) =>
    appels.mock.calls
      .map(([appel]) => appel)
      .filter((appel) => appel.chemin === chemin);
  return { envois };
}

afterEach(() => vi.unstubAllGlobals());

describe("écran des bulletins d'une classe", () => {
  it("propose de générer le dernier semestre clôturé et dit ce qui a été fait", async () => {
    const user = userEvent.setup();
    const { envois } = rendre({
      "GET /report-cards": { corps: { items: [] } },
      "POST /report-cards/generate": {
        corps: {
          created: 2,
          updated: 0,
          unchanged: 0,
          already_published: 0,
          without_result: [],
          provisional: false,
        },
      },
    });
    expect(
      await screen.findByText("Aucun bulletin généré pour cette période."),
    ).toBeInTheDocument();
    expect(
      await screen.findByText("Rien ne bloque la publication."),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Générer les bulletins" }),
    );
    await waitFor(() =>
      expect(envois("/report-cards/generate")).toHaveLength(1),
    );
    expect(envois("/report-cards/generate")[0]!.corps).toEqual({
      class_id: "c-1",
      period_id: "s-1",
      allow_open_period: false,
    });
    // La liste et les contrôles sont relus.
    await waitFor(() => expect(envois("/report-cards")).toHaveLength(2));
    expect(envois("/report-cards/checks")).toHaveLength(2);
  });

  it("trie la classe entière par résultat, dans les deux sens", async () => {
    const user = userEvent.setup();
    const { envois } = rendre({
      "GET /report-cards": { corps: { items: [bulletin(), MBUYI], total: 2 } },
    });
    const tableau = await screen.findByRole("table", {
      name: "Bulletins de 1re Électronique A",
    });
    const noms = () =>
      within(tableau)
        .getAllByRole("link")
        .map((lien) => lien.textContent);
    expect(noms()).toEqual(["Kabila Aline", "Mbuyi Benoît"]);
    const titre = within(tableau).getByRole("button", { name: "Résultat" });
    await user.click(titre);
    expect(noms()).toEqual(["Mbuyi Benoît", "Kabila Aline"]);
    await user.click(titre);
    expect(noms()).toEqual(["Kabila Aline", "Mbuyi Benoît"]);
    expect(envois("/report-cards"), "rien n'est redemandé").toHaveLength(1);
  });

  it("n'autorise une génération provisoire qu'après confirmation", async () => {
    const user = userEvent.setup();
    const { envois } = rendre({
      "GET /report-cards": { corps: { items: [] } },
      "GET /report-cards/checks": {
        corps: controles({
          can_publish: false,
          period_open: true,
          blocking: [
            {
              code: "PERIOD_OPEN",
              message: "Période non clôturée : Semestre 1.",
              count: 1,
              href: "/configuration/annees",
              students: [],
            },
          ],
        }),
      },
      "POST /report-cards/generate": {
        statut: 409,
        corps: {
          code: "CONCURRENT_UPDATE",
          message: "Une autre opération est en cours sur ces données.",
          details: [],
          request_id: "req_7",
        },
      },
    });
    expect(
      await screen.findByText(/Période non clôturée : Semestre 1\./, {
        selector: "p",
      }),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^Corriger/ })).toHaveAttribute(
      "href",
      "/configuration/annees",
    );
    await user.click(
      await screen.findByRole("button", { name: "Générer les bulletins" }),
    );
    expect(envois("/report-cards/generate")).toHaveLength(0);
    const dialogue = await screen.findByRole("alertdialog");
    await user.click(within(dialogue).getByRole("button", { name: "Générer" }));
    // Le refus reste dans le dialogue, rien n'est perdu.
    expect(await within(dialogue).findByRole("alert")).toHaveTextContent(
      "Une autre opération est en cours",
    );
    expect(envois("/report-cards/generate")[0]!.corps).toMatchObject({
      allow_open_period: true,
    });
  });

  it("mène à la relecture, puis publie sans les incomplets sauf accord explicite", async () => {
    const user = userEvent.setup();
    const relus = [
      bulletin({ status: "reviewed" }),
      { ...MBUYI, status: "reviewed" as const, missing_marks: 2 },
    ];
    const { envois } = rendre({
      "GET /report-cards": { corps: { items: relus } },
      "POST /report-cards/publish": {
        corps: { published: 2, notified_accounts: 3 },
      },
    });
    const tableau = await screen.findByRole("table", {
      name: `Bulletins de ${CLASSE.display_name}`,
    });
    expect(within(tableau).getByText("73,9 %")).toBeInTheDocument();
    expect(within(tableau).getByText("1er / 2")).toBeInTheDocument();
    expect(within(tableau).getByText("2 notes manquantes")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Publier 2 bulletins" }));
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Publier ce bulletin ?",
    });
    // Par défaut, seul le bulletin complet part.
    expect(
      within(dialogue).getByRole("button", { name: "Publier (1)" }),
    ).toBeInTheDocument();
    await user.click(
      within(dialogue).getByLabelText(/bulletin incomplet de Mbuyi Benoît/),
    );
    await user.click(
      within(dialogue).getByRole("button", { name: "Publier (2)" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    expect(envois("/report-cards/publish")[0]!.corps).toEqual({
      ids: ["b-1", "b-2"],
      accept_incomplete: true,
    });
  });

  it("commence par le premier bulletin à relire", async () => {
    rendre({
      "GET /report-cards": {
        corps: { items: [bulletin({ status: "reviewed" }), MBUYI] },
      },
    });
    expect(
      await screen.findByRole("link", { name: "Relire (1)" }),
    ).toHaveAttribute("href", "/enseignement/bulletins/b-2");
    expect(
      screen.queryByRole("button", { name: /^Publier/ }),
    ).not.toBeInTheDocument();
  });

  it("montre la synthèse annuelle avant même de générer les bulletins", async () => {
    const { envois } = rendre(
      {
        "GET /report-cards": { corps: { items: [] } },
        "GET /report-cards/annual": {
          corps: {
            semesters: [
              { id: "s-1", name: "Semestre 1", status: "closed", has_results: true },
              { id: "s-2", name: "Semestre 2", status: "closed", has_results: true },
            ],
            items: [
              {
                enrollment_id: "i-1",
                student: bulletin().student,
                semesters: [
                  { period_id: "s-1", percentage: "70.5" },
                  { period_id: "s-2", percentage: null },
                ],
                percentage: "70.5",
                rank: 1,
                decision: "Satisfaisant",
              },
            ],
          },
        },
      },
      DIRECTION,
      "?period_id=annuel",
    );
    const tableau = await screen.findByRole("table");
    const cellules = within(tableau).getAllByRole("cell");
    expect(cellules.map((cellule) => cellule.textContent)).toEqual(
      expect.arrayContaining(["70,5 %", "—", "À générer"]),
    );
    expect(envois("/report-cards")[0]!.recherche.get("type")).toBe("annual");
    expect(envois("/report-cards/checks")[0]!.recherche.has("period_id")).toBe(
      false,
    );
  });

  it("ne montre ni contrôle ni action à qui ne fait que consulter", async () => {
    const { envois } = rendre(
      { "GET /report-cards": { corps: { items: [bulletin({ status: "published" })] } } },
      ["reportcard.read"],
    );
    await screen.findByRole("table");
    expect(envois("/report-cards/checks")).toHaveLength(0);
    expect(
      screen.queryByRole("heading", { name: "Contrôles" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /Générer|Publier|Relire/ }),
    ).not.toBeInTheDocument();
  });
});
