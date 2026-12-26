import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranClasses } from "@/features/academic/classes";
import { FicheClasse } from "@/features/academic/fiche-classe";
import type { Classe } from "@/features/academic/types";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { CLASSE, MATIERES, REGLES, STRUCTURE, cours } from "./academic-jeu";
import { documentRecu } from "./documents-jeu";

const GESTION = { permissions: ["academic.class.manage", "student.read"] };
const BASE = {
  "GET /academics/structure": { corps: STRUCTURE },
  "GET /academics/subjects": { corps: { items: MATIERES } },
  "GET /academics/class-settings": { corps: REGLES },
};
const VOISINE: Classe = {
  ...CLASSE,
  id: "c-2",
  display_name: "3e primaire B",
  grade: { id: "g-3p", name: "3e primaire" },
  section: null,
  capacity: 20,
  student_count: 24,
  homeroom_teacher: null,
};

afterEach(() => vi.unstubAllGlobals());

describe("liste des classes", () => {
  it("donne effectif et titulaire, et se filtre par grade dans l'URL", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...BASE,
      "GET /academics/classes": { corps: { items: [CLASSE, VOISINE] } },
    });
    rendreEcran(<EcranClasses />, { url: "/scolarite/classes" });
    // Une tuile par classe : la même information, sans tableau.
    const classes = await screen.findByRole("region", {
      name: "Classes de l'année 2026-2027",
    });
    expect(
      within(classes).getByRole("link", { name: "1re Électronique A" }),
    ).toHaveAttribute("href", "/scolarite/classes/c-1");
    expect(within(classes).getByText("Kalala Grâce")).toBeInTheDocument();
    expect(
      within(classes).getByRole("img", { name: "28 élèves pour 40 places" }),
    ).toBeInTheDocument();
    expect(
      within(classes).getByLabelText("Capacité dépassée"),
    ).toBeInTheDocument();
    expect(screen.getByText("52 élèves")).toBeInTheDocument();
    const lecture = appels.mock.calls.find(
      ([a]) => a.chemin === "/academics/classes",
    )![0];
    expect(lecture.recherche.get("year_id")).toBe("a-2026");

    await user.click(screen.getByRole("combobox", { name: "Grade" }));
    await user.click(await screen.findByRole("option", { name: "3e primaire" }));
    expect(window.location.search).toBe("?grade_id=g-3p");
    expect(
      within(classes).queryByRole("link", { name: "1re Électronique A" }),
    ).toBeNull();
    // Sans droit de gestion, aucune création.
    expect(screen.queryByRole("button", { name: "Créer une classe" })).toBeNull();
  });

  it("passe au tableau quand les classes sont nombreuses, et le trie", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...BASE,
      "GET /academics/classes": {
        corps: {
          items: Array.from({ length: 25 }, (_, rang) => ({
            ...VOISINE,
            id: `c-${rang}`,
            display_name: `Classe ${rang}`,
          })),
        },
      },
    });
    rendreEcran(<EcranClasses />, { url: "/scolarite/classes" });
    const tableau = await screen.findByRole("table", {
      name: "Classes de l'année 2026-2027",
    });
    expect(
      within(tableau).getByRole("link", { name: "Classe 7" }),
    ).toHaveAttribute("href", "/scolarite/classes/c-7");
    expect(within(tableau).getAllByLabelText("Capacité dépassée")).toHaveLength(
      25,
    );
    // L'API trie ; l'ordre demandé reste dans l'adresse.
    const eleves = within(tableau).getByRole("button", { name: "Élèves" });
    await user.click(eleves);
    await user.click(eleves);
    expect(window.location.search).toBe("?sort=-student_count");
    await waitFor(() =>
      expect(
        appels.mock.calls
          .map(([appel]) => appel)
          .filter(({ chemin }) => chemin === "/academics/classes")
          .map(({ recherche }) => recherche.get("sort")),
      ).toEqual([null, "student_count", "-student_count"]),
    );
    expect(
      within(tableau).getByRole("columnheader", { name: "Élèves" }),
    ).toHaveAttribute("aria-sort", "descending");
  });

  it("crée une classe, exige la section du grade et enchaîne les parallèles", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...BASE,
      "GET /academics/classes": { corps: { items: [] } },
      "POST /academics/classes": { statut: 201, corps: CLASSE },
    });
    rendreEcran(<EcranClasses />, {
      url: "/scolarite/classes",
      session: GESTION,
    });
    await user.click(
      await screen.findByRole("button", { name: "Créer une classe" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Créer une classe",
    });
    await user.click(await within(feuille).findByLabelText("Grade"));
    await user.click(await screen.findByRole("option", { name: /1re humanités/ }));
    await user.type(within(feuille).getByLabelText("Parallèle"), "A");
    const continuer = within(feuille).getByRole("button", {
      name: "Créer et continuer",
    });
    await user.click(continuer);
    expect(
      (await within(feuille).findAllByText(/Choisissez une section/)).length,
    ).toBeGreaterThan(0);
    await user.click(within(feuille).getByLabelText("Section"));
    await user.click(await screen.findByRole("option", { name: "Électronique" }));
    await user.click(continuer);

    // La feuille reste ouverte, prête pour le parallèle suivant.
    await waitFor(() =>
      expect(within(feuille).getByLabelText("Parallèle")).toHaveValue(""),
    );
    expect(within(feuille).getByLabelText("Parallèle")).toHaveFocus();
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toMatchObject({
      academic_year_id: "a-2026",
      grade_id: "g-1h",
      section_id: "s-elec",
      parallel_code: "A",
      display_name: null,
      capacity: null,
    });

    await user.type(within(feuille).getByLabelText("Parallèle"), "B{Enter}");
    await waitFor(() =>
      expect(window.location.pathname).toBe("/scolarite/classes/c-1"),
    );
  });

  it("rattache un doublon au champ du parallèle", async () => {
    const user = userEvent.setup();
    simulerApi({
      ...BASE,
      "GET /academics/classes": { corps: { items: [CLASSE] } },
      "POST /academics/classes": {
        statut: 409,
        corps: {
          code: "CLASS_ALREADY_EXISTS",
          message: "La classe « 3e primaire A » existe déjà pour cette année.",
          details: [
            "parallel_code : La classe « 3e primaire A » existe déjà pour cette année.",
          ],
        },
      },
    });
    rendreEcran(<EcranClasses />, {
      url: "/scolarite/classes",
      session: GESTION,
    });
    await user.click(
      await screen.findByRole("button", { name: "Créer une classe" }),
    );
    const feuille = await screen.findByRole("dialog");
    await user.click(await within(feuille).findByLabelText("Grade"));
    await user.click(await screen.findByRole("option", { name: /3e primaire/ }));
    await user.type(within(feuille).getByLabelText("Parallèle"), "A");
    await user.click(
      within(feuille).getByRole("button", { name: "Créer la classe" }),
    );
    await waitFor(() =>
      expect(
        within(feuille).getByLabelText("Parallèle"),
      ).toHaveAccessibleDescription(/existe déjà/),
    );
    expect(within(feuille).getByLabelText("Parallèle")).toHaveValue("A");
  });
});

describe("fiche d'une classe", () => {
  const COURS = [
    cours("cs-1", "m-math", {
      coefficient: "3.00",
      coefficient_override: "3.00",
      teacher: { id: "t-1", display_name: "Kalala Grâce" },
    }),
    cours("cs-2", "m-fr"),
    cours("cs-3", "m-mus", { active: false, is_optional: true }),
  ];
  const ELEVES = {
    items: [
      {
        enrollment_id: "i-1",
        student: {
          id: "e-1",
          matricule: "ELV-2026-00001",
          display_name: "Kabila Aline",
        },
        gender: "F",
        birth_date: "2012-03-04",
        enrollment_date: "2026-09-07",
      },
    ],
  };
  const reponses = {
    ...BASE,
    "GET /academics/classes/c-1": { corps: CLASSE },
    "GET /academics/classes/c-1/subjects": { corps: { items: COURS } },
    "GET /academics/classes/c-1/students": { corps: ELEVES },
  };
  const url = "/scolarite/classes/c-1";

  it("garde les documents de la classe, et n'en ajoute plus une fois l'année close", async () => {
    const DOCUMENTS = {
      corps: {
        items: [documentRecu({ title: "Liste des fournitures" })],
        page: 1,
        page_size: 100,
        total: 1,
      },
    };
    const session = {
      permissions: [
        ...GESTION.permissions,
        "document.read",
        "document.upload",
      ],
    };
    const appels = simulerApi({ ...reponses, "GET /documents": DOCUMENTS });
    const { unmount } = rendreEcran(<FicheClasse id="c-1" />, { url, session });
    const section = await screen.findByRole("region", { name: "Documents" });
    expect(
      await within(section).findByText("Liste des fournitures"),
    ).toBeInTheDocument();
    expect(
      within(section).getByRole("button", { name: "Ajouter un document" }),
    ).toBeInTheDocument();
    const { recherche } = appels.mock.calls.find(
      ([a]) => a.chemin === "/documents",
    )![0];
    expect([recherche.get("owner_type"), recherche.get("owner_id")]).toEqual([
      "class",
      "c-1",
    ]);
    unmount();

    simulerApi({
      ...reponses,
      "GET /academics/classes/c-1": {
        corps: { ...CLASSE, year: { ...CLASSE.year, status: "closed" } },
      },
      "GET /documents": DOCUMENTS,
    });
    rendreEcran(<FicheClasse id="c-1" />, { url, session });
    expect(await screen.findByText("Liste des fournitures")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Ajouter un document" }),
    ).not.toBeInTheDocument();
  });

  it("ne nomme le campus que si l'école en a plusieurs", async () => {
    const fiche = async (several_campuses: boolean) => {
      simulerApi({
        ...reponses,
        "GET /academics/classes/c-1": {
          corps: {
            ...CLASSE,
            campus: { id: "k-1", name: "Principal" },
            several_campuses,
          },
        },
      });
      const { unmount } = rendreEcran(<FicheClasse id="c-1" />, {
        url,
        session: GESTION,
      });
      await screen.findByRole("heading", { name: "1re Électronique A" });
      const nomme = screen.queryByText("Principal") !== null;
      unmount();
      return nomme;
    };
    expect(await fiche(false)).toBe(false);
    expect(await fiche(true)).toBe(true);
  });

  it("affiche titulaire, cours, coefficients effectifs et élèves", async () => {
    simulerApi(reponses);
    rendreEcran(<FicheClasse id="c-1" />, { url, session: GESTION });
    const tableau = await screen.findByRole("table", {
      name: "Cours de 1re Électronique A",
    });
    expect(screen.getByText("Titulaire : Kalala Grâce")).toBeInTheDocument();
    const maths = within(tableau).getByText("Mathématiques").closest("tr")!;
    expect(within(maths).getByText("Kalala Grâce")).toBeInTheDocument();
    expect(within(maths).getByText(/^3/)).toHaveTextContent(
      "3* propre à la classe",
    );
    const francais = within(tableau).getByText("Français").closest("tr")!;
    expect(within(francais).getByText("À affecter")).toBeInTheDocument();
    // Le cours retiré n'entre ni dans la liste ni dans le total.
    expect(within(tableau).queryByText("Musique")).toBeNull();
    expect(within(tableau).getByText("Total : 2 cours")).toBeInTheDocument();
    const eleves = await screen.findByRole("table", {
      name: "Élèves de 1re Électronique A",
    });
    expect(within(eleves).getByText("Kabila Aline")).toBeInTheDocument();
  });

  it("retire un cours après confirmation et garde l'erreur dans le dialogue", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...reponses,
      "POST /academics/class-subjects/cs-2/deactivate": {
        statut: 409,
        corps: {
          code: "COURSE_HAS_PUBLISHED_MARKS",
          message:
            "Français a des notes publiées dans cette classe : ce cours ne peut plus être retiré.",
          details: [],
        },
      },
    });
    rendreEcran(<FicheClasse id="c-1" />, { url, session: GESTION });
    const tableau = await screen.findByRole("table", {
      name: "Cours de 1re Électronique A",
    });
    await user.click(
      within(tableau).getByRole("button", { name: "Actions pour Français" }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Retirer de la classe" }),
    );
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Retirer Français de la classe ?",
    });
    await user.click(
      within(dialogue).getByRole("button", { name: "Retirer le cours" }),
    );
    expect(
      await within(dialogue).findByText(/a des notes publiées/),
    ).toBeInTheDocument();
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toEqual({ version: 1 });
  });

  it("ajoute un cours optionnel parmi les matières que la classe ne suit pas", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...reponses,
      "POST /academics/classes/c-1/subjects": { statut: 201, corps: COURS[2] },
    });
    rendreEcran(<FicheClasse id="c-1" />, { url, session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Ajouter un cours" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter un cours",
    });
    await user.click(await within(feuille).findByLabelText("Matière"));
    const options = await screen.findAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual(["MusiqueMUS"]);
    await user.click(options[0]!);
    await user.type(within(feuille).getByLabelText(/Coefficient/), "0,5");
    await user.click(
      within(feuille).getByRole("button", { name: "Ajouter le cours" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([a]) => a.methode === "POST")![0];
    expect(envoi.corps).toEqual({
      subject_id: "m-mus",
      is_optional: true,
      coefficient: "0.5",
      weekly_hours: null,
    });
  });

  it("mène une classe vide vers l'offre du grade quand celle-ci n'existe pas", async () => {
    const user = userEvent.setup();
    simulerApi({
      ...reponses,
      "GET /academics/classes/c-1": { corps: { ...CLASSE, student_count: 0 } },
      "GET /academics/classes/c-1/subjects": { corps: { items: [] } },
      "GET /academics/classes/c-1/students": { corps: { items: [] } },
      "POST /academics/classes/c-1/subjects/apply-offering": {
        corps: { added: 0 },
      },
    });
    rendreEcran(<FicheClasse id="c-1" />, {
      url,
      session: {
        permissions: [
          "academic.class.manage",
          "academic.subject.manage",
          "attendance.create",
        ],
      },
    });
    expect(await screen.findByText("0 élève pour 40 places")).toBeInTheDocument();
    // Personne à appeler : l'action n'est pas proposée.
    expect(screen.queryByRole("link", { name: "Prendre l'appel" })).toBeNull();
    await user.click(
      await screen.findByRole("button", { name: "Reprendre l'offre du grade" }),
    );
    expect(
      await screen.findByText(/^Aucune matière n'est au programme de/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Définir l'offre du grade" }),
    ).toHaveAttribute(
      "href",
      `/configuration/matieres?onglet=offres&grade=${CLASSE.grade.id}`,
    );
  });

  it("se consulte sans se modifier quand l'année est clôturée", async () => {
    simulerApi({
      ...reponses,
      "GET /academics/classes/c-1": {
        corps: { ...CLASSE, year: { ...CLASSE.year, status: "closed" } },
      },
    });
    rendreEcran(<FicheClasse id="c-1" />, { url, session: GESTION });
    expect(
      await screen.findByText("L'année 2026-2027 est clôturée."),
    ).toBeInTheDocument();
    await screen.findByRole("table", { name: "Cours de 1re Électronique A" });
    expect(screen.queryByRole("button", { name: "Modifier" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Ajouter un cours" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Actions pour/ })).toBeNull();
  });

  it("dit qu'une classe hors du périmètre est introuvable", async () => {
    simulerApi({
      ...BASE,
      "GET /academics/classes/c-9": {
        statut: 404,
        corps: { code: "NOT_FOUND", message: "Classe introuvable.", details: [] },
      },
    });
    rendreEcran(<FicheClasse id="c-9" />, { url: "/scolarite/classes/c-9" });
    expect(
      await screen.findByText("Cette classe est introuvable."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Réessayer" })).toBeNull();
  });
});
