import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranAffectations } from "@/features/personnel/ecran-affectations";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { REMPLACEMENT, VUE, enPage, enseignant } from "./personnel-jeu";

const ENSEIGNANTS = [
  enseignant("t-1", "Kalala Grâce"),
  enseignant("t-3", "Tshala Marie", { assigned_hours: "12.0" }),
];

function ouvrir(reponses: ReponsesApi = {}) {
  const appels = simulerApi({
    "GET /staff/assignments/overview": { corps: VUE },
    "GET /staff/teachers": ({ recherche }) =>
      enPage(
        ENSEIGNANTS.filter(({ display_name }) =>
          display_name
            .toLowerCase()
            .includes((recherche.get("q") ?? "").toLowerCase()),
        ),
      ),
    "POST /staff/assignments/courses": {
      statut: 201,
      corps: { warnings: [] },
    },
    "POST /staff/assignments/homeroom": {
      statut: 201,
      corps: { warnings: [] },
    },
    ...reponses,
  });
  rendreEcran(<EcranAffectations />, {
    url: "/personnel/affectations",
    session: { permissions: ["assignment.manage", "teacher.read"] },
  });
  return () =>
    appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ methode }) => methode === "POST");
}

const champ = (nom: string) => screen.getByRole("combobox", { name: nom });

/** Sans pause entre les frappes : une seule recherche part, celle du nom entier. */
const clavier = () => userEvent.setup({ delay: null });

/** Retient les écritures jusqu'à l'appel de la fonction rendue. */
function retenirLesEnvois(): () => void {
  const simule = globalThis.fetch;
  let liberer = () => {};
  const accord = new Promise<void>((resoudre) => {
    liberer = resoudre;
  });
  vi.stubGlobal("fetch", async (...appel: Parameters<typeof fetch>) => {
    if (appel[1]?.method === "POST") await accord;
    return simule(...appel);
  });
  return liberer;
}

afterEach(() => vi.unstubAllGlobals());

describe("affectations par classe", () => {
  it("ouvre la première classe incomplète et met les postes vacants en évidence", async () => {
    ouvrir();
    const postes = await screen.findByRole("list", {
      name: "Postes de 1re Électronique A",
    });
    expect(screen.getByText("2 cours sans enseignant")).toBeInTheDocument();
    expect(screen.getByText("1 classe sans titulaire")).toBeInTheDocument();
    const lignes = within(postes).getAllByRole("listitem");
    expect(lignes[0]).toHaveTextContent("Sans titulaire");
    expect(lignes[1]).toHaveTextContent("Depuis le 07/09/2026");
    expect(lignes[2]).toHaveTextContent("Sans enseignant");
    expect(lignes[3]).toHaveTextContent("Ngoy Henri est suspendu");
    expect(champ("Enseignant du cours Mathématiques")).toHaveValue("Kalala Grâce");
  });

  it("affecte au clavier et passe au poste vacant suivant", async () => {
    const user = clavier();
    const envois = ouvrir();
    await screen.findByRole("list", { name: "Postes de 1re Électronique A" });
    champ("Enseignant du cours Français").focus();
    await user.keyboard("tsha");
    await waitFor(() =>
      expect(screen.getAllByRole("option")).toHaveLength(1),
    );
    expect(screen.getByRole("option")).toHaveTextContent(
      "12 h confiées sur 20 h",
    );
    await user.keyboard("{Enter}");
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toEqual({
      class_subject_id: "cs-fr",
      teacher_id: "t-3",
      replaces_id: null,
    });
    await waitFor(() =>
      expect(champ("Enseignant du cours Informatique")).toHaveFocus(),
    );
    expect(screen.getByText("Français : Tshala Marie.")).toBeInTheDocument();
  });

  it("ne montre que ce qui reste à pourvoir, et garde l'alerte du dernier poste", async () => {
    const user = clavier();
    const [incomplete, complete] = VUE.items;
    const [maths, francais] = incomplete!.courses;
    let pourvu = false;
    ouvrir({
      "GET /staff/assignments/overview": () => ({
        corps: {
          ...VUE,
          items: [
            {
              ...incomplete!,
              homeroom: complete!.homeroom,
              courses: [
                maths!,
                pourvu ? { ...francais!, assignment: maths!.assignment } : francais!,
              ],
              unassigned_count: pourvu ? 0 : 1,
            },
            complete!,
          ],
        },
      }),
      "POST /staff/assignments/courses": () => {
        pourvu = true;
        return {
          statut: 201,
          corps: {
            warnings: [
              {
                code: "TEACHER_BUSY",
                message:
                  "Tshala Marie a déjà cours à la même heure : mardi à 8 h 20, Français en 1re B.",
              },
            ],
          },
        };
      },
    });
    const postes = await screen.findByRole("list", {
      name: "Postes de 1re Électronique A",
    });
    expect(within(postes).getAllByRole("listitem")).toHaveLength(3);
    await user.click(screen.getByRole("radio", { name: "Sans enseignant (1)" }));
    expect(window.location.search).toBe("?filtre=sans-enseignant");
    const [reste, ...autres] = within(postes).getAllByRole("listitem");
    expect(reste).toHaveTextContent("Français");
    expect(autres).toHaveLength(0);
    const classes = screen.getByRole("navigation", { name: "Classes" });
    expect(
      within(classes).queryByRole("button", { name: /1re Électronique B/ }),
    ).not.toBeInTheDocument();

    champ("Enseignant du cours Français").focus();
    await user.keyboard("tsha");
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
    await user.keyboard("{Enter}");
    // Pourvu, le poste quitte la liste ; la classe reste, avec ce qu'il faut vérifier.
    expect(
      await screen.findByText("Tous les cours de cette classe ont un enseignant."),
    ).toBeInTheDocument();
    expect(screen.getByText("Français : Tshala Marie.")).toBeVisible();
    expect(
      screen.getByText(/^Tshala Marie a déjà cours à la même heure/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("radio", { name: "Sans enseignant (0)" }),
    ).toBeChecked();
    await user.click(screen.getByRole("radio", { name: "Toutes" }));
    expect(
      within(classes).getByRole("button", { name: /1re Électronique B/ }),
    ).toBeInTheDocument();
  });

  it("rend le focus au champ quand il ne reste aucun poste vacant", async () => {
    const user = clavier();
    const [classe, ...autres] = VUE.items;
    const [maths, francais] = classe!.courses;
    const envois = ouvrir({
      "GET /staff/assignments/overview": {
        corps: {
          ...VUE,
          items: [
            {
              ...classe!,
              homeroom: VUE.items[1]!.homeroom,
              courses: [maths!, francais!],
              unassigned_count: 1,
            },
            ...autres,
          ],
        },
      },
      "POST /staff/assignments/courses/ta-1/end": { corps: {} },
    });
    // La réponse attend : le champ est donc vraiment inactif pendant l'envoi.
    const repondre = retenirLesEnvois();
    await screen.findByRole("list", { name: "Postes de 1re Électronique A" });
    const vacant = champ("Enseignant du cours Français");
    vacant.focus();
    await user.keyboard("tsha");
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
    await user.keyboard("{Enter}");
    await waitFor(() => expect(vacant).toBeDisabled());
    // Un navigateur retire le focus d'un champ désactivé ; jsdom, non.
    act(() => vacant.blur());
    repondre();
    await waitFor(() => expect(vacant).toHaveFocus());
    expect(envois()).toHaveLength(1);

    // Même exigence après un retrait : « Effacer le choix » a disparu.
    const pourvu = champ("Enseignant du cours Mathématiques");
    await user.click(
      within(pourvu.closest("li")!).getByRole("button", {
        name: "Effacer le choix",
      }),
    );
    await user.click(await screen.findByRole("button", { name: "Retirer" }));
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    expect(pourvu).toHaveFocus();
  });

  it("demande confirmation avant de remplacer, avec l'affectation affichée", async () => {
    const user = clavier();
    const envois = ouvrir({
      "POST /staff/assignments/courses": {
        statut: 201,
        corps: {
          warnings: [
            {
              code: "TIMETABLE_OUTDATED",
              message:
                "L'emploi du temps de cette classe prévoit encore l'ancien enseignant.",
            },
          ],
        },
      },
    });
    await screen.findByRole("list", { name: "Postes de 1re Électronique A" });
    await user.click(champ("Enseignant du cours Mathématiques"));
    await user.click(await screen.findByRole("option", { name: /Tshala Marie/ }));
    const confirmation = await screen.findByRole("alertdialog", {
      name: "Remplacer Kalala Grâce ?",
    });
    expect(envois()).toHaveLength(0);
    await user.click(
      within(confirmation).getByRole("button", { name: "Remplacer" }),
    );
    await waitFor(() => expect(envois()).toHaveLength(1));
    expect(envois()[0]!.corps).toMatchObject({ replaces_id: "ta-1" });
    expect(
      await screen.findByText(/prévoit encore l'ancien enseignant/),
    ).toBeInTheDocument();
  });

  it("retire un enseignant après confirmation et affiche un refus sans rien perdre", async () => {
    const user = clavier();
    const envois = ouvrir({
      "POST /staff/assignments/courses/ta-1/end": {
        statut: 409,
        corps: {
          code: "ASSIGNMENT_NOT_ACTIVE",
          message: "Cette affectation est déjà terminée.",
        },
      },
    });
    const postes = await screen.findByRole("list", {
      name: "Postes de 1re Électronique A",
    });
    await user.click(
      within(within(postes).getAllByRole("listitem")[1]!).getByRole("button", {
        name: "Effacer le choix",
      }),
    );
    const confirmation = await screen.findByRole("alertdialog", {
      name: "Retirer Kalala Grâce ?",
    });
    await user.click(
      within(confirmation).getByRole("button", { name: "Retirer" }),
    );
    expect(
      await within(confirmation).findByText(
        "Cette affectation est déjà terminée.",
      ),
    ).toBeInTheDocument();
    expect(envois()).toHaveLength(1);
  });

  it("montre sans la modifier une classe hors du périmètre de gestion", async () => {
    const user = clavier();
    ouvrir();
    await screen.findByRole("list", { name: "Postes de 1re Électronique A" });
    await user.click(
      within(screen.getByRole("navigation", { name: "Classes" })).getByRole(
        "button",
        { name: /1re Électronique B/ },
      ),
    );
    expect(window.location.search).toBe("?classe=cl-b");
    expect(
      await screen.findByText(/pas de la modifier/),
    ).toBeInTheDocument();
    expect(screen.getByText("Ngoy Henri")).toBeInTheDocument();
    expect(
      screen.queryByRole("combobox", { name: /Titulaire/ }),
    ).not.toBeInTheDocument();
  });

  it("ouvre tout l'historique d'une classe, page après page", async () => {
    const user = clavier();
    const lignes = Array.from({ length: 51 }, (_, rang) => ({
      id: `h-${rang}`,
      class: { id: "cl-a", display_name: "1re Électronique A" },
      teacher: { id: `t-${rang}`, display_name: `Enseignant ${rang + 1}` },
      start_date: "2026-09-07",
      end_date: "2026-09-08",
      status: "replaced",
    }));
    ouvrir({
      "GET /staff/assignments/homeroom": ({ recherche }) => {
        const debut = (Number(recherche.get("page")) - 1) * 50;
        return {
          corps: {
            items: lignes.slice(debut, debut + 50),
            page: Number(recherche.get("page")),
            page_size: 50,
            total: lignes.length,
          },
        };
      },
      "GET /staff/assignments/courses": enPage([]),
      "GET /staff/replacements": enPage([
        { ...REMPLACEMENT, state: "past" as const, reason: "Formation" },
      ]),
    });
    await user.click(await screen.findByRole("button", { name: "Historique" }));
    const feuille = await screen.findByRole("dialog", {
      name: "Historique des affectations",
    });
    expect(
      await within(feuille).findByText("Aucun cours n'a encore été confié."),
    ).toBeInTheDocument();
    const remplacements = await within(feuille).findByRole("list", {
      name: "Remplacements",
    });
    expect(remplacements).toHaveTextContent("Mwamba Joël");
    expect(remplacements).toHaveTextContent(
      "Mathématiques · à la place de Kalala Grâce, du 02/11/2026 au 13/11/2026 · Formation",
    );
    expect(remplacements).toHaveTextContent("Terminé");
    const pages = await within(feuille).findByRole("navigation", {
      name: "Pagination : titulaires",
    });
    expect(within(feuille).queryByText("Enseignant 51")).toBeNull();
    await user.click(within(pages).getByRole("button", { name: "Suivant" }));
    expect(
      await within(feuille).findByText("Enseignant 51"),
    ).toBeInTheDocument();
  });
});
