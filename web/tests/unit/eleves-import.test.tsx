import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApercuImport } from "@/features/eleves/import-apercu";
import { ImporterDesEleves } from "@/features/eleves/import-depot";
import type { LigneImport, ResumeImport } from "@/features/eleves/import-types";
import { ListeEleves } from "@/features/eleves/liste-eleves";
import { aujourdhui } from "@/lib/format";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { CLASSE_A, CLASSE_B, DIRECTION, page } from "./eleves-jeu";

const RESUME: ResumeImport = {
  id: "imp-1",
  file_name: "liste.xlsx",
  status: "draft",
  academic_year: { id: "a-2026", name: "2026-2027" },
  created_at: "2026-12-20T09:00:00Z",
  created_by: { user_id: "u-1", label: "Jean Mukendi" },
  confirmed_at: null,
  cancelled_at: null,
  imported_count: 0,
  pending_count: 14,
  version: 4,
  ignored_columns: ["Observations"],
  already_imported_at: null,
  counts: { total: 14, ready: 10, error: 3, duplicate: 1, skipped: 0, imported: 0 },
  noticed: 0,
  without_class: 0,
  unknown_classes: [{ label: "1 B", count: 12 }],
  full_classes: [],
  capacity_blocked: false,
};

const LIGNE: LigneImport = {
  line: 4,
  version: 1,
  state: "error",
  decision: null,
  display_name: "Lukusa Merveille",
  values: {
    last_name: "Lukusa",
    first_name: "Merveille",
    gender: "Fille",
    birth_date: "31/02/2013",
    class: "1re Électronique A",
    guardian1_last_name: "Lukusa",
    guardian1_first_name: "Jean",
    guardian1_relationship: "Oncle ou tante",
    guardian1_phone: "0998765432",
  },
  errors: [
    {
      field: "birth_date",
      column: "Date de naissance",
      message: "Date illisible : « 31/02/2013 ». Écrivez jour/mois/année.",
    },
  ],
  notices: [],
  duplicates: [],
  student: null,
};

const DOUBLON: LigneImport = {
  ...LIGNE,
  line: 9,
  state: "duplicate",
  display_name: "Kabila Aline",
  errors: [],
  duplicates: [
    {
      student: {
        id: "e-1",
        matricule: "ELV-2026-00001",
        last_name: "Kabila",
        middle_name: null,
        first_name: "Aline",
        display_name: "Kabila Aline",
        gender: "F",
        birth_date: "2012-03-14",
        status: "active",
        class: { id: "c-a", display_name: "1re Électronique A" },
        enrollment_id: "i-1",
        category: null,
      },
      line: null,
      reasons: ["Même nom", "Même date de naissance"],
    },
  ],
};

const IMPORT = "/students/imports/imp-1";

function api(resume: ResumeImport, autres: ReponsesApi = {}) {
  return simulerApi({
    [`GET ${IMPORT}`]: { corps: resume },
    [`GET ${IMPORT}/rows`]: page([LIGNE, DOUBLON], 14),
    "GET /academics/classes": { corps: { items: [CLASSE_A, CLASSE_B] } },
    "GET /students/categories": { corps: { items: [] } },
    ...autres,
  });
}

const relire = () =>
  rendreEcran(<ApercuImport id="imp-1" />, {
    url: "/eleves/import/imp-1",
    session: DIRECTION,
  });

/** Corps du dernier envoi vers ce chemin. */
function envoye(appels: ReturnType<typeof simulerApi>, cible: string) {
  const appel = appels.mock.calls
    .map(([recu]) => recu)
    .filter(({ methode, chemin }) => `${methode} ${chemin}` === cible)
    .at(-1);
  return appel ?? expect.fail(`${cible} n'a pas été appelé`);
}

/** Ce qui gênerait un lecteur d'écran. Les contrastes attendent un vrai navigateur. */
async function manquements() {
  const { violations } = await axe.run(document.body, {
    runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] },
    rules: { "color-contrast": { enabled: false } },
  });
  return violations.map(({ id, nodes }) => `${id} : ${nodes.map(({ html }) => html).join(" | ")}`);
}

afterEach(() => vi.unstubAllGlobals());

describe("déposer un fichier d'élèves", () => {
  const vide = {
    "GET /students/imports": page([]),
    "GET /academics/classes": { corps: { items: [CLASSE_A] } },
    "GET /students/categories": {
      corps: { items: [{ id: "k-1", code: "BOURSE", name: "Boursiers", active: true, version: 1 }] },
    },
  };

  it("montre ce que chaque colonne accepte, classes et catégories de l'école comprises", async () => {
    const user = userEvent.setup();
    simulerApi(vide);
    rendreEcran(<ImporterDesEleves />, { url: "/eleves/import", session: DIRECTION });
    await user.click(screen.getByText("Ce que chaque colonne accepte"));
    expect(await screen.findByText("1re Électronique A")).toBeVisible();
    expect(await manquements()).toEqual([]);
    expect(screen.getByText("Boursiers")).toBeVisible();
    expect(screen.getByText(/^Mère, Père, Tuteur légal/)).toBeVisible();
  });

  it("prévient quand aucune classe n'est ouverte, même s'il en reste d'archivées", async () => {
    simulerApi({
      ...vide,
      "GET /academics/classes": { corps: { items: [{ ...CLASSE_A, status: "archived" }] } },
    });
    rendreEcran(<ImporterDesEleves />, { url: "/eleves/import", session: DIRECTION });
    expect(await screen.findByText("Aucune classe n'est ouverte en 2026-2027.")).toBeVisible();
    expect(screen.queryByText("1re Électronique A")).not.toBeInTheDocument();
  });

  it("envoie le fichier avec son année, puis ouvre l'aperçu", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...vide,
      "POST /students/imports": { statut: 201, corps: RESUME },
    });
    rendreEcran(<ImporterDesEleves />, { url: "/eleves/import", session: DIRECTION });
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Importer des élèves");
    await user.upload(
      screen.getByLabelText("Choisir le fichier"),
      new File(["Nom;Prénom"], "liste.csv", { type: "text/csv" }),
    );
    await waitFor(() => expect(window.location.pathname).toBe("/eleves/import/imp-1"));
    const { corps } = envoye(appels, "POST /students/imports");
    expect(corps).toEqual({
      file_name: "liste.csv",
      content_base64: Buffer.from("Nom;Prénom").toString("base64"),
      year_id: "a-2026",
    });
  });

  it("dit pourquoi un fichier est refusé, et laisse en choisir un autre", async () => {
    const user = userEvent.setup();
    const refus = "Colonnes introuvables : Sexe. Ajoutez-les, ou repartez du modèle.";
    const appels = simulerApi({
      ...vide,
      "POST /students/imports": {
        statut: 422,
        corps: { code: "IMPORT_COLUMNS_INVALID", message: refus },
      },
    });
    rendreEcran(<ImporterDesEleves />, { url: "/eleves/import", session: DIRECTION });
    const champ = screen.getByLabelText("Choisir le fichier");
    await user.upload(champ, new File(["x"], "liste.csv", { type: "text/csv" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(refus);
    expect(champ).toBeEnabled();

    // Trop lourd : rien ne part.
    const avant = appels.mock.calls.length;
    const lourd = new File([new Uint8Array(751 * 1024)], "lourd.csv", { type: "text/csv" });
    await user.upload(champ, lourd);
    expect(await screen.findByText(/lourd\.csv : .*au-delà des 750 Ko autorisés/)).toBeVisible();
    expect(appels.mock.calls.length).toBe(avant);
  });

  it("donne le modèle de l'année affichée", async () => {
    const user = userEvent.setup();
    URL.createObjectURL = vi.fn(() => "blob:modele");
    URL.revokeObjectURL = vi.fn();
    const appels = simulerApi({ ...vide, "GET /students/imports/template": { corps: {} } });
    rendreEcran(<ImporterDesEleves />, { url: "/eleves/import", session: DIRECTION });
    await user.click(screen.getByRole("button", { name: "Télécharger le modèle Excel" }));
    await waitFor(() => expect(URL.createObjectURL).toHaveBeenCalled());
    const { recherche } = envoye(appels, "GET /students/imports/template");
    expect(Object.fromEntries(recherche)).toEqual({ format: "xlsx", year_id: "a-2026" });
  });

  it("montre les imports précédents et ce qu'il y reste à faire", async () => {
    simulerApi({
      ...vide,
      "GET /students/imports": page([
        { ...RESUME, status: "imported", imported_count: 380, pending_count: 20 },
        { ...RESUME, id: "imp-0", status: "cancelled", file_name: "essai.csv" },
      ]),
    });
    rendreEcran(<ImporterDesEleves />, { url: "/eleves/import", session: DIRECTION });
    const tableau = await screen.findByRole("table", { name: "Imports précédents" });
    expect(within(tableau).getByRole("link", { name: "liste.xlsx" })).toHaveAttribute(
      "href",
      "/eleves/import/imp-1",
    );
    expect(within(tableau).getByText("380 élèves importés, 20 à régler")).toBeVisible();
    expect(within(tableau).getByText("Annulé")).toBeVisible();
  });

  it("reste fermé à un rôle limité à certaines classes", async () => {
    const droits = ["student.read", "student.create", "enrollment.create"];
    simulerApi({ ...vide, "GET /students": page([]) });
    const limite = { permissions: droits, limited_permissions: droits };
    const { unmount } = rendreEcran(<ImporterDesEleves />, {
      url: "/eleves/import",
      session: limite,
    });
    expect(screen.getByText("Vous n'avez pas accès à cette page")).toBeInTheDocument();
    unmount();
    const liste = rendreEcran(<ListeEleves />, { url: "/eleves", session: limite });
    expect(await screen.findAllByRole("link", { name: "Inscrire un élève" })).not.toHaveLength(0);
    expect(screen.queryByRole("link", { name: "Importer un fichier" })).not.toBeInTheDocument();
    liste.unmount();
    rendreEcran(<ListeEleves />, { url: "/eleves", session: { permissions: droits } });
    expect(await screen.findByRole("link", { name: "Importer un fichier" })).toHaveAttribute(
      "href",
      "/eleves/import",
    );
  });
});

describe("relire un import", () => {
  it("dit pour chaque ligne quoi corriger, et ce qui a été laissé de côté", async () => {
    api(RESUME);
    relire();
    const tableau = await screen.findByRole("table", { name: "Lignes du fichier" });
    expect(within(tableau).getByText(/Date illisible : « 31\/02\/2013 »/)).toBeVisible();
    expect(within(tableau).getByText("Date de naissance :")).toBeVisible();
    const connu = within(tableau).getByRole("link", { name: /Kabila Aline/ });
    expect(connu).toHaveAttribute("href", "/eleves/e-1");
    expect(connu.closest("li")).toHaveTextContent(
      "ELV-2026-00001, 1re Électronique A : même nom, même date de naissance.",
    );
    expect(screen.getByText("Colonne laissée de côté : Observations.")).toBeVisible();
    // Les grands nombres mènent aux lignes qu'ils comptent.
    expect(screen.getByRole("link", { name: "À corriger" })).toHaveAttribute(
      "href",
      "/eleves/import/imp-1?state=error",
    );
    expect(screen.getByRole("button", { name: "Importer 10 élèves" })).toBeEnabled();
    expect(await manquements()).toEqual([]);
  });

  it("associe un nom de classe inconnu à une classe, pour toutes ses lignes", async () => {
    const user = userEvent.setup();
    const appels = api(RESUME, { [`PUT ${IMPORT}/classes`]: { corps: { count: 12 } } });
    relire();
    await user.click(await screen.findByRole("combobox", { name: "Classe de l'école pour « 1 B »" }));
    await user.click(await screen.findByRole("option", { name: /1re Électronique B/ }));
    await waitFor(() =>
      expect(envoye(appels, `PUT ${IMPORT}/classes`).corps).toEqual({
        label: "1 B",
        class_id: "c-b",
      }),
    );
  });

  it("corrige une ligne sur place et garde la fenêtre tant qu'il reste une erreur", async () => {
    const user = userEvent.setup();
    let essais = 0;
    const appels = api(RESUME, {
      [`PUT ${IMPORT}/rows`]: () => {
        essais += 1;
        return essais === 1
          ? {
              corps: {
                ...LIGNE,
                version: 2,
                values: { ...LIGNE.values, birth_date: "28/02/2013" },
                errors: [
                  { field: "guardian1_phone", column: "Tuteur 1 : téléphone", message: "Numéro invalide." },
                ],
              },
            }
          : { corps: { ...LIGNE, version: 3, state: "ready", errors: [] } };
      },
    });
    relire();
    const tableau = await screen.findByRole("table", { name: "Lignes du fichier" });
    await user.click(
      within(tableau).getByRole("button", { name: "Lukusa Merveille, corriger la ligne 4" }),
    );
    const feuille = await screen.findByRole("dialog", { name: "Ligne 4" });
    const date = within(feuille).getByLabelText(/Date de naissance/);
    expect(date).toHaveValue("31/02/2013");
    expect(date).toBeInvalid();
    expect(await manquements()).toEqual([]);
    expect(within(feuille).getByText(/Date illisible/)).toBeVisible();
    // Le fichier dit « Fille » : c'est ce que montre la liste, sans le changer.
    expect(within(feuille).getByRole("combobox", { name: /Sexe/ })).toHaveTextContent("« Fille »");
    await user.clear(date);
    await user.type(date, "28/02/2013");
    await user.click(within(feuille).getByRole("button", { name: "Enregistrer la ligne" }));
    expect(await within(feuille).findByText("Numéro invalide.")).toBeVisible();
    expect(envoye(appels, `PUT ${IMPORT}/rows`).corps).toEqual({
      line: 4,
      version: 1,
      values: { birth_date: "28/02/2013" },
    });
    const tuteur = within(feuille).getByRole("region", { name: "Tuteur principal" });
    const telephone = within(tuteur).getByLabelText(/^Téléphone/);
    await user.clear(telephone);
    await user.type(telephone, "0998765433");
    await user.click(within(feuille).getByRole("button", { name: "Enregistrer la ligne" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(envoye(appels, `PUT ${IMPORT}/rows`).corps).toEqual({
      line: 4,
      version: 2,
      values: { guardian1_phone: "0998765433" },
    });
  });

  it("laisse décider d'un doublon : importer quand même, ou de côté", async () => {
    const user = userEvent.setup();
    const appels = api(RESUME, { [`PUT ${IMPORT}/rows`]: { corps: DOUBLON } });
    relire();
    const tableau = await screen.findByRole("table", { name: "Lignes du fichier" });
    await user.click(within(tableau).getByRole("button", { name: "Actions pour la ligne 9" }));
    await user.click(await screen.findByRole("menuitem", { name: "Importer quand même" }));
    await waitFor(() =>
      expect(envoye(appels, `PUT ${IMPORT}/rows`).corps).toEqual({
        line: 9,
        version: 1,
        decision: "create",
      }),
    );
  });

  it("confirme le nombre affiché, une seule fois, classes pleines comprises", async () => {
    const user = userEvent.setup();
    const pleine = {
      class: { id: "c-a", display_name: "1re Électronique A" },
      capacity: 40,
      student_count: 38,
      requested: 5,
    };
    const appels = api(
      { ...RESUME, full_classes: [pleine] },
      {
        [`POST ${IMPORT}/confirm`]: {
          corps: { ...RESUME, status: "imported", imported_count: 10 },
        },
      },
    );
    relire();
    await user.click(await screen.findByRole("button", { name: "Importer 10 élèves" }));
    const fenetre = await screen.findByRole("dialog", { name: "Importer 10 élèves ?" });
    expect(fenetre).toHaveTextContent("4 autres lignes restent ici");
    expect(fenetre).toHaveTextContent("1re Électronique A : 43 élèves pour 40 places");
    expect(await manquements()).toEqual([]);
    await user.click(within(fenetre).getByRole("button", { name: "Importer 10 élèves" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const { corps, entetes } = envoye(appels, `POST ${IMPORT}/confirm`);
    expect(corps).toEqual({
      enrollment_date: aujourdhui(),
      version: 4,
      count: 10,
      confirm_capacity: true,
    });
    expect(entetes.get("Idempotency-Key")).toMatch(/^[\w-]{8,}$/);
  });

  it("dit combien d'élèves prêts n'ont pas de classe, avant et pendant la confirmation", async () => {
    const user = userEvent.setup();
    const pret = {
      ...RESUME,
      counts: { ...RESUME.counts, total: 10, error: 0, duplicate: 0 },
      unknown_classes: [],
    };
    api({ ...pret, noticed: 7, without_class: 6 });
    const { unmount } = relire();
    expect(await screen.findByText("6 élèves prêts n'ont pas de classe.")).toBeVisible();
    // Ce qui mérite une relecture se trouve sans parcourir tout le fichier.
    expect(screen.getByText("dont 7 avec une remarque à relire")).toBeVisible();
    expect(screen.getByRole("link", { name: "Voir les remarques" })).toHaveAttribute(
      "href",
      "/eleves/import/imp-1?state=noticed",
    );
    await user.click(screen.getByRole("button", { name: "Importer 10 élèves" }));
    const fenetre = await screen.findByRole("dialog");
    expect(fenetre).toHaveTextContent("6 élèves n'ont pas de classe : ils seront enregistrés, puis à inscrire.");
    expect(fenetre).not.toHaveTextContent("Chaque élève entre dans sa classe");
    unmount();

    api(pret);
    relire();
    await user.click(await screen.findByRole("button", { name: "Importer 10 élèves" }));
    expect(await screen.findByRole("dialog")).toHaveTextContent(
      "Chaque élève entre dans sa classe, en 2026-2027.",
    );
    expect(screen.queryByText(/pas de classe/)).not.toBeInTheDocument();
  });

  it("attend le résultat d'un import trop long, sans l'envoyer deux fois", async () => {
    const user = userEvent.setup();
    let envois = 0;
    const appels = api(RESUME, {
      [`POST ${IMPORT}/confirm`]: () => {
        envois += 1;
        return envois === 1
          ? { statut: 504, corps: { code: "REQUEST_TIMEOUT", message: "Délai dépassé." } }
          : { corps: { ...RESUME, status: "imported", imported_count: 10 } };
      },
    });
    relire();
    await user.click(await screen.findByRole("button", { name: "Importer 10 élèves" }));
    const fenetre = await screen.findByRole("dialog");
    await user.click(within(fenetre).getByRole("button", { name: "Importer 10 élèves" }));
    expect(await within(fenetre).findByText(/L'import continue, même si vous quittez/)).toBeVisible();
    expect(within(fenetre).queryByRole("alert")).not.toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const demandes = appels.mock.calls
      .map(([recu]) => recu)
      .filter(({ chemin }) => chemin === `${IMPORT}/confirm`);
    expect(demandes).toHaveLength(2);
    expect(demandes[1]!.corps).toEqual(demandes[0]!.corps);
    expect(demandes[1]!.entetes.get("Idempotency-Key")).toBe(
      demandes[0]!.entetes.get("Idempotency-Key"),
    );
  });

  it("n'importe rien quand l'école refuse de dépasser une classe", async () => {
    const user = userEvent.setup();
    api({
      ...RESUME,
      capacity_blocked: true,
      full_classes: [
        { class: { id: "c-a", display_name: "1re Électronique A" }, capacity: 40, student_count: 38, requested: 5 },
      ],
    });
    relire();
    await user.click(await screen.findByRole("button", { name: "Importer 10 élèves" }));
    const fenetre = await screen.findByRole("dialog");
    expect(fenetre).toHaveTextContent("Une classe n'a plus assez de places.");
    expect(within(fenetre).getByRole("button", { name: "Importer 10 élèves" })).toBeDisabled();
  });

  it("annule tout l'import, ou explique pourquoi c'est trop tard", async () => {
    const user = userEvent.setup();
    const refus = "Cet import ne s'annule plus : un de ses élèves a déjà une facture.";
    api(
      { ...RESUME, status: "imported", imported_count: 10, counts: { ...RESUME.counts, imported: 10, ready: 0 } },
      { [`POST ${IMPORT}/cancel`]: { statut: 409, corps: { code: "IMPORT_IN_USE", message: refus } } },
    );
    relire();
    expect(await screen.findByText("10 élèves sont dans l'école.")).toBeVisible();
    expect(screen.getByRole("link", { name: "Voir les élèves" })).toHaveAttribute("href", "/eleves");
    await user.click(screen.getByRole("button", { name: "Autres actions" }));
    await user.click(await screen.findByRole("menuitem", { name: "Annuler l'import" }));
    const fenetre = await screen.findByRole("alertdialog", { name: "Annuler cet import ?" });
    expect(fenetre).toHaveTextContent("Les 10 élèves importés sont retirés");
    // Les corrections déjà faites sur les autres lignes partent avec : cela se dit avant.
    expect(fenetre).toHaveTextContent("Les 4 lignes qui restent ici sont effacées aussi.");
    await user.click(within(fenetre).getByRole("button", { name: "Annuler l'import" }));
    expect(await within(fenetre).findByRole("alert")).toHaveTextContent(refus);
    // Rien n'est prêt : le bouton d'import n'a plus lieu d'être.
    expect(screen.queryByRole("button", { name: /^Importer/ })).not.toBeInTheDocument();
  });

  it("rend les lignes annotées, et oublie un fichier dont on ne veut plus", async () => {
    const user = userEvent.setup();
    URL.createObjectURL = vi.fn(() => "blob:lignes");
    URL.revokeObjectURL = vi.fn();
    const appels = api(RESUME, {
      [`GET ${IMPORT}/file`]: { corps: {} },
      [`DELETE ${IMPORT}`]: { statut: 204 },
    });
    relire();
    const menu = () => screen.findByRole("button", { name: "Autres actions" });
    await user.click(await menu());
    await user.click(
      await screen.findByRole("menuitem", { name: "Télécharger les lignes annotées (Excel)" }),
    );
    await waitFor(() => expect(URL.createObjectURL).toHaveBeenCalled());
    expect(envoye(appels, `GET ${IMPORT}/file`).recherche.get("format")).toBe("xlsx");
    await user.click(await menu());
    await user.click(await screen.findByRole("menuitem", { name: "Abandonner ce fichier" }));
    const fenetre = await screen.findByRole("alertdialog");
    expect(fenetre).toHaveTextContent("Aucun élève n'a été créé.");
    await user.click(within(fenetre).getByRole("button", { name: "Abandonner" }));
    await waitFor(() => expect(window.location.pathname).toBe("/eleves/import"));
  });
});
