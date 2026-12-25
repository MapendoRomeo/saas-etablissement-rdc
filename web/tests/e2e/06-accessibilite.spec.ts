import type { APIRequestContext } from "@playwright/test";
import { PAGES_EXISTANTES } from "../../src/lib/navigation/pages.gen";
import { auditer, expect, manquements, seConnecter, test } from "./outils";

/** Les pages fixes de l'école ; la plateforme a son propre parcours. */
const ECOLE = PAGES_EXISTANTES.filter((page) => !/\[|^\/(plateforme|famille)/.test(page));

/** Fermées à la direction : qui décide des comptes ne les tient pas. */
const DU_COMPTABLE = [
  "/configuration/finances/frais/nouveau",
  "/finances/factures/facturer",
  "/finances/paiements/nouveau",
  "/finances/taux",
];

type Objet = Record<string, unknown>;

/** Une fiche de chaque sorte, prise dans l'école de démonstration. */
const FICHES: readonly [liste: string, pages: readonly string[]][] = [
  ["/v1/students?page_size=1", ["/eleves/ID", "/eleves/ID/modifier", "/scolarite/presences/eleves/ID"]],
  ["/v1/academics/classes", ["/scolarite/classes/ID"]],
  ["/v1/academics/years", ["/configuration/annees/ID"]],
  ["/v1/staff/employees?page_size=1", ["/personnel/ID"]],
  ["/v1/staff/teachers?page_size=1", ["/personnel/enseignants/ID"]],
  ["/v1/finance/invoices?page_size=1", ["/finances/factures/ID"]],
  ["/v1/finance/payments?page_size=1", ["/finances/paiements/ID"]],
  ["/v1/finance/fees", ["/configuration/finances/frais/ID"]],
  ["/v1/payroll/runs", ["/personnel/paie/ID"]],
  ["/v1/assessment/evaluations", ["/enseignement/evaluations/ID"]],
  ["/v1/attendance/sessions?page_size=1", ["/scolarite/presences/ID"]],
  ["/users", ["/administration/utilisateurs/ID"]],
];

async function fiches(api: APIRequestContext): Promise<string[]> {
  const pages: string[] = [];
  for (const [liste, modeles] of FICHES) {
    const reponse = await api.get(`/api${liste}`);
    expect(reponse.status(), liste).toBe(200);
    const corps = (await reponse.json()) as Objet | Objet[];
    const elements = (Array.isArray(corps) ? corps : (corps.items ?? corps.users)) as Objet[];
    const id = elements[0]?.id;
    expect(id, `un élément dans ${liste}`).toBeTruthy();
    pages.push(...modeles.map((modele) => modele.replace("ID", String(id))));
  }
  return pages;
}

test("connexion lisible par tous, en clair et en sombre", async ({ page }) => {
  for (const colorScheme of ["light", "dark"] as const) {
    // La page se mesure au repos, pas pendant son entrée.
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.goto("/connexion");
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
    expect(await manquements(page), `/connexion ${colorScheme}`).toEqual([]);
  }
});

const COMPTES = {
  directeur: async (api) => [
    ...ECOLE.filter((page) => !DU_COMPTABLE.includes(page)),
    ...(await fiches(api)),
  ],
  comptable: async () => ["/espace", "/finances", "/finances/caisse", "/personnel/paie", ...DU_COMPTABLE],
  enseignant: async () => [
    "/espace",
    "/scolarite/emploi-du-temps",
    "/scolarite/presences",
    "/enseignement/evaluations",
  ],
  parent: async (api) => {
    const enfants = (await (await api.get("/api/v1/family/children")).json()) as {
      items: { student: { id: string } }[];
    };
    const fiche = `/famille/${enfants.items[0]!.student.id}`;
    const onglets = ["", "?onglet=notes", "?onglet=bulletins", "?onglet=absences", "?onglet=paiements"];
    return ["/famille", "/notifications", "/compte", ...onglets.map((onglet) => fiche + onglet)];
  },
} satisfies Record<string, (api: APIRequestContext) => Promise<readonly string[]>>;

for (const compte of Object.keys(COMPTES) as (keyof typeof COMPTES)[]) {
  test(`aucun manquement WCAG AA sur les écrans du compte ${compte}`, async ({ page }) => {
    test.setTimeout(600_000);
    await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
    await seConnecter(page, compte);
    expect(await auditer(page, await COMPTES[compte](page.request))).toEqual([]);
  });
}
