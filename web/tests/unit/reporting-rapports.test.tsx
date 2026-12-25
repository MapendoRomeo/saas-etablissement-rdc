import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  dessinerTableau,
  formatMois,
  formatValeur,
} from "@/features/reporting/affichage";
import { lienSur } from "@/features/reporting/liens";
import { EcranRapports } from "@/features/reporting/rapports";
import type {
  ExportRapport,
  Rapport,
  TableauDeRapport,
} from "@/features/reporting/types";
import {
  rendreEcran,
  simulerApi as simuler,
  type ReponsesApi,
} from "../aide/ecran";
import { allerA } from "../aide/navigation";

const DIRECTION = [
  "report.read",
  "report.export",
  "enrollment.read",
  "attendance.read",
  "grade.read",
  "invoice.read",
  "payment.read",
  "employee.read",
  "payroll.read",
];

const PAR_CLASSE: TableauDeRapport = {
  code: "by_class",
  title: "Par classe",
  columns: [
    { key: "class", label: "Classe", type: "text" },
    { key: "girls", label: "Filles", type: "integer" },
    { key: "total", label: "Total", type: "integer" },
    { key: "occupancy", label: "Occupation", type: "percent" },
  ],
  rows: [
    {
      values: { class: "1re A", girls: 12, total: 28, occupancy: "70.00" },
      href: null,
    },
    { values: { class: "1re B", girls: 9, total: 25, occupancy: null }, href: null },
  ],
  totals: [
    {
      values: { class: "Total général", girls: 21, total: 53, occupancy: null },
      href: null,
    },
  ],
  chart: null,
};

const EFFECTIFS: Rapport = {
  report: "enrollments",
  title: "Effectifs",
  school: "Institut Lumière",
  year: {
    id: "a-2026",
    name: "2026-2027",
    status: "active",
    start_date: "2026-09-07",
    end_date: "2027-07-02",
  },
  generated_at: "2026-12-24T07:42:00Z",
  filters: [],
  tables: [PAR_CLASSE],
  lists: [{ code: "students", title: "Liste des élèves" }],
  definitions: [{ term: "Effectif", text: "Inscriptions actives de l'année." }],
  notices: [],
  options: { classes: [{ id: "k-1", name: "1re A" }] },
  export: { allowed: true, max_rows: { csv: 20_000, pdf: 2_000 } },
};

const FINANCES: Rapport = {
  ...EFFECTIFS,
  report: "finance",
  title: "Finances",
  filters: ["Année 2026-2027, à ce jour"],
  tables: [
    {
      code: "by_class",
      title: "Recouvrement par classe",
      columns: [
        { key: "class", label: "Classe", type: "text" },
        { key: "balance", label: "Reste dû", type: "money" },
      ],
      rows: [
        {
          values: {
            class: "1re A",
            balance: { amount_minor: 8_000, currency: "USD" },
          },
          href: "/ecran-inexistant",
        },
        {
          values: {
            class: "1re A",
            balance: { amount_minor: 280_000, currency: "CDF" },
          },
          href: "/ecran-inexistant",
        },
      ],
      totals: [
        {
          values: {
            class: "Total général USD",
            balance: { amount_minor: 8_000, currency: "USD" },
          },
          href: null,
        },
        {
          values: {
            class: "Total général CDF",
            balance: { amount_minor: 280_000, currency: "CDF" },
          },
          href: null,
        },
      ],
      chart: null,
    },
  ],
  lists: [{ code: "payments", title: "Journal des encaissements" }],
  notices: ["1 paiement annulé dans cet intervalle : non compté."],
  options: {
    classes: [{ id: "k-1", name: "1re A" }],
    payment_methods: [{ id: "m-1", name: "Espèces" }],
  },
};

/** L'écran lit toujours les fichiers préparés ; aucun par défaut. */
const simulerApi = (reponses: ReponsesApi) =>
  simuler({ "GET /reports/exports": { corps: { items: [] } }, ...reponses });

/** Journal des encaissements préparé, prêt à télécharger. */
const FICHIER: ExportRapport = {
  id: "x-1",
  report: "finance",
  table: "payments",
  format: "csv",
  filters: { year_id: "a-2026" },
  status: "completed",
  row_count: 45_000,
  size_bytes: 3_355_443,
  error: null,
  requested_at: "2026-12-25T09:00:00Z",
  expires_at: "2027-01-01T09:01:00Z",
  downloadable: true,
};

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("rapports", () => {
  it("n'offre que les rapports permis et ouvre le premier", async () => {
    simulerApi({ "GET /reports/enrollments": { corps: EFFECTIFS } });
    rendreEcran(<EcranRapports />, {
      url: "/rapports",
      session: { permissions: DIRECTION },
    });
    const choix = await screen.findByRole("navigation", {
      name: "Rapports disponibles",
    });
    // La paie exige aussi `salary.read`.
    expect(
      within(choix).getAllByRole("link").map((lien) => lien.textContent),
    ).toEqual(["Effectifs", "Assiduité", "Résultats", "Finances", "Personnel"]);
    expect(within(choix).getByRole("link", { name: "Effectifs" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    const tableau = await screen.findByRole("table", { name: "Par classe" });
    expect(within(tableau).getByText("70,0 %")).toBeInTheDocument();
    expect(within(tableau).getByText("Total général")).toBeInTheDocument();
    expect(within(tableau).getByText("53")).toBeInTheDocument();
  });

  it("explique l'absence de rapport à qui n'en a aucun", async () => {
    rendreEcran(<EcranRapports />, {
      url: "/rapports",
      session: { permissions: ["report.read"] },
    });
    expect(
      await screen.findByText("Aucun rapport ne vous est ouvert."),
    ).toBeInTheDocument();
  });

  it("place les filtres dans l'URL, les envoie à l'API et les efface", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({ "GET /reports/finance": { corps: FINANCES } });
    rendreEcran(<EcranRapports />, {
      url: "/rapports?rapport=finance&class_id=k-1",
      session: { permissions: DIRECTION },
    });
    await screen.findByRole("table", { name: "Recouvrement par classe" });
    const demandes = () =>
      appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ chemin }) => chemin === "/reports/finance");
    expect(demandes()[0]!.recherche.get("class_id")).toBe("k-1");

    const du = screen.getByLabelText("Du");
    await user.type(du, "2026-10-01");
    await user.tab();
    await waitFor(() =>
      expect(demandes().at(-1)!.recherche.get("from")).toBe("2026-10-01"),
    );
    expect(window.location.search).toContain("from=2026-10-01");

    await user.click(screen.getByRole("button", { name: "Effacer" }));
    expect(window.location.search).toBe("?rapport=finance");
  });

  it("donne un total par devise et signale ce qui n'est pas compté", async () => {
    simulerApi({ "GET /reports/finance": { corps: FINANCES } });
    rendreEcran(<EcranRapports />, {
      url: "/rapports?rapport=finance",
      session: { permissions: DIRECTION },
    });
    const tableau = await screen.findByRole("table", {
      name: "Recouvrement par classe",
    });
    const ligneDe = (libelle: string) =>
      within(tableau).getByText(libelle).closest("tr")!;
    expect(ligneDe("Total général USD")).toHaveTextContent(/80,00\sUSD/);
    expect(ligneDe("Total général CDF")).toHaveTextContent(/280\s000\sCDF/);
    expect(within(tableau).queryByRole("link")).not.toBeInTheDocument();
    expect(
      screen.getByText("1 paiement annulé dans cet intervalle : non compté."),
    ).toBeInTheDocument();
  });

  it("exporte avec les filtres affichés et montre un refus dans la page", async () => {
    const user = userEvent.setup();
    let refus = false;
    const appels = simulerApi({
      "GET /reports/finance": { corps: FINANCES },
      "GET /reports/enrollments": { corps: EFFECTIFS },
      "GET /reports/finance/export": () =>
        refus
          ? {
              statut: 422,
              corps: {
                code: "EXPORT_TOO_LARGE",
                message: "Cet export dépasse 20000 lignes.",
                details: [],
                request_id: "req_7",
              },
            }
          : new Response("contenu", {
              headers: {
                "Content-Disposition": 'attachment; filename="rapport.csv"',
              },
            }),
    });
    vi.stubGlobal(
      "URL",
      Object.assign(URL, {
        createObjectURL: () => "blob:essai",
        revokeObjectURL: () => undefined,
      }),
    );
    const clic = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(() => undefined);
    rendreEcran(<EcranRapports />, {
      url: "/rapports?rapport=finance&currency=CDF",
      session: { permissions: DIRECTION },
    });
    await user.click(await screen.findByRole("button", { name: "Exporter" }));
    expect(
      screen.getByText(/Au-delà de 20\s000 lignes en CSV ou de 2\s000 en PDF/),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("menuitem", { name: "Journal des encaissements" }),
    );
    await waitFor(() => expect(clic).toHaveBeenCalledOnce());
    const { recherche } = appels.mock.calls.at(-1)![0];
    expect(Object.fromEntries(recherche)).toMatchObject({
      format: "csv",
      table: "payments",
      currency: "CDF",
    });

    refus = true;
    await user.click(screen.getByRole("button", { name: "Exporter" }));
    await user.click(
      screen.getByRole("menuitem", { name: "Rapport complet (PDF)" }),
    );
    expect(
      await screen.findByText("Cet export dépasse 20000 lignes."),
    ).toBeInTheDocument();
    // Un autre rapport n'a rien refusé : son bandeau préparerait le mauvais.
    act(() => allerA("/rapports?rapport=enrollments"));
    await screen.findByRole("table", { name: "Par classe" });
    expect(screen.queryByText("Cet export dépasse 20000 lignes.")).toBeNull();
  });

  it("redemande le mot de passe avant de réunir autant de données", async () => {
    const user = userEvent.setup();
    let confirme = false;
    const appels = simulerApi({
      "GET /reports/finance": { corps: FINANCES },
      "GET /reports/finance/export": {
        statut: 422,
        corps: { code: "EXPORT_TOO_LARGE", message: "Trop long.", details: [], request_id: "r" },
      },
      "GET /reports/exports": { corps: { items: [] } },
      "POST /reports/finance/exports": () =>
        confirme
          ? { statut: 202, corps: { id: "x-1", status: "queued" } }
          : {
              statut: 401,
              corps: { code: "STEP_UP_REQUIRED", message: "Confirmez.", details: [], request_id: "r" },
            },
      "POST /api/auth/step-up": () => {
        confirme = true;
        return { corps: { verified: true, expires_in: 300 } };
      },
    });
    rendreEcran(<EcranRapports />, {
      url: "/rapports?rapport=finance",
      session: { permissions: DIRECTION },
    });
    await user.click(await screen.findByRole("button", { name: "Exporter" }));
    await user.click(screen.getByRole("menuitem", { name: "Journal des encaissements" }));
    await user.click(await screen.findByRole("button", { name: "Préparer le fichier" }));
    const identite = await screen.findByRole("dialog", { name: "Confirmer votre identité" });
    expect(identite).toHaveTextContent("les données de nombreuses personnes");
    await user.type(
      within(identite).getByLabelText(/Mot de passe/),
      "mot-de-passe-de-test{Enter}",
    );
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Préparer le fichier" })).toBeNull(),
    );
    const envois = appels.mock.calls.filter(([a]) => a.chemin === "/reports/finance/exports");
    expect(envois).toHaveLength(2);
  });

  it("prépare un export trop long, le suit sans recharger et le télécharge", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    let fichiers: ExportRapport[] = [];
    const appels = simulerApi({
      "GET /reports/finance": { corps: FINANCES },
      "GET /reports/finance/export": {
        statut: 422,
        corps: {
          code: "EXPORT_TOO_LARGE",
          message: "Cet export dépasse 20 000 lignes.",
          details: [],
          request_id: "req_8",
        },
      },
      "GET /reports/exports": () => ({ corps: { items: fichiers } }),
      "POST /reports/finance/exports": () => {
        fichiers = [
          {
            ...FICHIER,
            status: "queued",
            row_count: null,
            size_bytes: null,
            expires_at: null,
            downloadable: false,
          },
        ];
        return { statut: 202, corps: { id: "x-1", status: "queued" } };
      },
      "GET /reports/exports/x-1/download": {
        corps: {
          url: "https://stockage.test/tenants/t-1/exports/x-1.csv?X-Amz-Signature=s",
          file_name: "rapport-finances.csv",
          expires_at: "2026-12-25T09:10:00Z",
        },
      },
    });
    const adresses: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(
      function (this: HTMLAnchorElement) {
        adresses.push(`${this.href} ${this.download}`);
      },
    );
    rendreEcran(<EcranRapports />, {
      url: "/rapports?rapport=finance&currency=CDF",
      session: { permissions: DIRECTION },
    });
    await user.click(await screen.findByRole("button", { name: "Exporter" }));
    await user.click(
      screen.getByRole("menuitem", { name: "Journal des encaissements" }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Préparer le fichier" }),
    );
    expect(await screen.findByText("En préparation")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Préparer le fichier" }),
    ).toBeNull();
    const demande = appels.mock.calls
      .map(([appel]) => appel)
      .find(({ methode }) => methode === "POST")!;
    expect(demande.corps).toEqual({
      format: "csv",
      table: "payments",
      filters: { currency: "CDF" },
    });
    expect(demande.entetes.get("Idempotency-Key")).toBeTruthy();

    fichiers = [FICHIER];
    await vi.advanceTimersByTimeAsync(5_000);
    const liste = await screen.findByRole("region", {
      name: "Fichiers préparés",
    });
    expect(
      await within(liste).findByText(
        /CSV · 45\s000 lignes · 3,2\sMo · disponible jusqu'au 01\/01\/2027/,
      ),
    ).toBeInTheDocument();
    await user.click(
      within(liste).getByRole("button", {
        name: "Télécharger Finances, Journal des encaissements",
      }),
    );
    await waitFor(() =>
      expect(adresses).toEqual([
        "https://stockage.test/tenants/t-1/exports/x-1.csv?X-Amz-Signature=s rapport-finances.csv",
      ]),
    );
    // Plus rien n'est attendu : la liste n'est plus relue.
    const lectures = appels.mock.calls.length;
    await vi.advanceTimersByTimeAsync(20_000);
    expect(appels.mock.calls).toHaveLength(lectures);
    vi.useRealTimers();
  });

  it("explique un échec ou une expiration et permet de recommencer", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /reports/enrollments": { corps: EFFECTIFS },
      "GET /reports/exports": {
        corps: {
          items: [
            {
              ...FICHIER,
              id: "x-2",
              status: "failed",
              error: "Vos droits ont changé depuis la demande.",
              expires_at: null,
              downloadable: false,
            },
            { ...FICHIER, id: "x-3", status: "expired", downloadable: false },
            // Remis aussitôt : rien à suivre.
            { ...FICHIER, id: "x-4", expires_at: null, downloadable: false },
          ],
        },
      },
      "POST /reports/finance/exports": {
        statut: 409,
        corps: {
          code: "TOO_MANY_EXPORTS",
          message: "Vous avez déjà 3 fichiers en préparation.",
          details: [],
          request_id: "req_9",
        },
      },
    });
    rendreEcran(<EcranRapports />, {
      url: "/rapports",
      session: { permissions: DIRECTION },
    });
    const liste = await screen.findByRole("region", {
      name: "Fichiers préparés",
    });
    expect(within(liste).getAllByRole("listitem")).toHaveLength(2);
    expect(
      within(liste).getByText("Échec. Vos droits ont changé depuis la demande."),
    ).toBeInTheDocument();
    expect(within(liste).getByText(/effacé le 01\/01\/2027/)).toBeInTheDocument();
    await user.click(
      within(liste).getAllByRole("button", { name: /^Recommencer/ })[0]!,
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Vous avez déjà 3 fichiers en préparation.",
    );
    expect(appels.mock.calls.at(-1)![0].corps).toEqual({
      format: "csv",
      table: "payments",
      filters: { year_id: "a-2026" },
    });
  });

  it("propose de recommencer un fichier que l'API ne remet plus", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /reports/enrollments": { corps: EFFECTIFS },
      "GET /reports/exports": { corps: { items: [FICHIER] } },
      "GET /reports/exports/x-1/download": {
        statut: 409,
        corps: {
          code: "EXPORT_RIGHTS_CHANGED",
          message: "Vos droits ont changé. Préparez-le de nouveau.",
          details: [],
          request_id: "req_10",
        },
      },
      "POST /reports/finance/exports": {
        statut: 202,
        corps: { id: "x-5", status: "queued" },
      },
    });
    rendreEcran(<EcranRapports />, {
      url: "/rapports",
      session: { permissions: DIRECTION },
    });
    await user.click(
      await screen.findByRole("button", { name: /^Télécharger Finances/ }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Vos droits ont changé. Préparez-le de nouveau.",
    );
    await user.click(
      screen.getByRole("button", { name: /^Recommencer Finances/ }),
    );
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(
      appels.mock.calls.some(
        ([{ methode, chemin }]) =>
          methode === "POST" && chemin === "/reports/finance/exports",
      ),
    ).toBe(true);
  });

  it("garde visible tout fichier encore disponible", async () => {
    const items = Array.from({ length: 7 }, (_, rang) => ({
      ...FICHIER,
      id: `x-${rang}`,
      // Six échecs récents, puis un fichier prêt et plus ancien.
      ...(rang < 6
        ? { status: "failed" as const, expires_at: null, downloadable: false }
        : {}),
    }));
    simulerApi({
      "GET /reports/enrollments": { corps: EFFECTIFS },
      "GET /reports/exports": { corps: { items } },
    });
    rendreEcran(<EcranRapports />, {
      url: "/rapports",
      session: { permissions: DIRECTION },
    });
    expect(
      await screen.findByRole("button", { name: /^Télécharger Finances/ }),
    ).toBeInTheDocument();
    expect(
      screen.getAllByRole("button", { name: /^Recommencer/ }),
    ).toHaveLength(5);
  });

  it("ne lit pas les fichiers préparés de qui ne peut pas exporter", async () => {
    const appels = simulerApi({
      "GET /reports/enrollments": { corps: EFFECTIFS },
    });
    rendreEcran(<EcranRapports />, {
      url: "/rapports",
      session: { permissions: DIRECTION.filter((p) => p !== "report.export") },
    });
    await screen.findByRole("table", { name: "Par classe" });
    expect(
      appels.mock.calls.some(([appel]) => appel.chemin === "/reports/exports"),
    ).toBe(false);
  });

  it("distingue les lignes d'un même cycle de paie versé en deux devises", async () => {
    const erreurs = vi.spyOn(console, "error").mockImplementation(() => {});
    const cycle = (net: { amount_minor: number; currency: "USD" | "CDF" }) => ({
      values: { cycle: "Décembre 2026", from: "2026-12-01", to: "2026-12-31", status: "Versé", net },
      href: null,
    });
    const paie: Rapport = {
      ...EFFECTIFS,
      report: "payroll",
      tables: [
        {
          code: "runs",
          title: "Cycles de paie",
          columns: [
            { key: "cycle", label: "Cycle", type: "text" },
            { key: "from", label: "Du", type: "date" },
            { key: "to", label: "Au", type: "date" },
            { key: "status", label: "État", type: "text" },
            { key: "net", label: "Net à payer", type: "money" },
          ],
          rows: [
            cycle({ amount_minor: 494_115, currency: "USD" }),
            cycle({ amount_minor: 650_000, currency: "CDF" }),
          ],
          totals: [],
          chart: null,
        },
      ],
    };
    simulerApi({ "GET /reports/payroll": { corps: paie } });
    rendreEcran(<EcranRapports />, {
      url: "/rapports?rapport=payroll",
      session: { permissions: [...DIRECTION, "salary.read"] },
    });
    const tableau = await screen.findByRole("table", { name: "Cycles de paie" });
    expect(within(tableau).getAllByText("Décembre 2026")).toHaveLength(2);
    expect(erreurs.mock.calls.flat().join(" ")).not.toContain("same key");
    erreurs.mockRestore();
  });

  it("cache l'export à qui ne peut que lire", async () => {
    simulerApi({
      "GET /reports/enrollments": {
        corps: {
          ...EFFECTIFS,
          export: { ...EFFECTIFS.export, allowed: false },
        },
      },
    });
    rendreEcran(<EcranRapports />, {
      url: "/rapports",
      session: { permissions: DIRECTION },
    });
    await screen.findByRole("table", { name: "Par classe" });
    expect(screen.queryByRole("button", { name: "Exporter" })).toBeNull();
  });

  it("dit pourquoi un rapport est vide", async () => {
    simulerApi({
      "GET /reports/results": {
        corps: {
          ...EFFECTIFS,
          report: "results",
          tables: [],
          notices: ["Aucun bulletin n'est encore publié pour cette année."],
        },
      },
    });
    rendreEcran(<EcranRapports />, {
      url: "/rapports?rapport=results",
      session: { permissions: DIRECTION },
    });
    expect(
      await screen.findByText(
        "Aucun bulletin n'est encore publié pour cette année.",
      ),
    ).toBeInTheDocument();
  });
});

describe("mise en forme des rapports", () => {
  it("distingue une valeur absente de zéro", () => {
    expect(formatValeur(null, "percent")).toBe("—");
    expect(formatValeur(0, "integer")).toBe("0");
    expect(formatValeur("95.50", "percent")).toBe("95,5 %");
    expect(
      formatValeur({ amount_minor: -500, currency: "USD" }, "money"),
    ).toBe("\u22125,00\u00a0USD");
    expect(formatMois("2026-10")).toBe("oct. 2026");
  });

  it("titre un graphique par sa conclusion et l'écarte s'il n'éclaire rien", () => {
    const mois = (month: string, rate: string) => ({
      values: { month, rate },
      href: null,
    });
    const tableau: TableauDeRapport = {
      code: "by_month",
      title: "Par mois",
      columns: [
        { key: "month", label: "Mois", type: "month" },
        { key: "rate", label: "Présence", type: "percent" },
      ],
      rows: [mois("2026-10", "91.00"), mois("2026-11", "95.10")],
      totals: [],
      chart: { x: "month", y: "rate" },
    };
    expect(dessinerTableau(tableau)?.titre).toBe(
      "95,1 % de présence en nov. 2026",
    );
    expect(dessinerTableau({ ...tableau, rows: tableau.rows.slice(1) })).toBeNull();
  });

  it("retire les tranches vides aux extrémités d'une répartition", () => {
    const tranche = (range: string, count: number) => ({
      values: { range, count },
      href: null,
    });
    const dessin = dessinerTableau({
      code: "distribution",
      title: "Répartition",
      columns: [
        { key: "range", label: "Pourcentage", type: "text" },
        { key: "count", label: "Bulletins", type: "integer" },
      ],
      rows: [
        tranche("40 à moins de 50 %", 0),
        tranche("50 à moins de 60 %", 3),
        tranche("60 à moins de 70 %", 0),
        tranche("70 à moins de 80 %", 9),
        tranche("80 à moins de 90 %", 0),
      ],
      totals: [],
      chart: { x: "range", y: "count" },
    });
    expect(dessin?.points).toHaveLength(3);
    expect(dessin?.titre).toBe("9 bulletins sur 12 entre 70 et 80 %");
  });

  it("ne relie que des écrans existants, fiches comprises", () => {
    expect(lienSur("/espace")).toBe("/espace");
    expect(lienSur("/nulle-part?x=1")).toBeUndefined();
    expect(lienSur(null)).toBeUndefined();
    const classe = "/scolarite/classes/01a2a94f-f4cf-7224-9b45-f48b86f8cc56";
    expect(lienSur(classe)).toBe(classe);
  });
});
