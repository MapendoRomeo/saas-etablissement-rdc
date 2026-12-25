import type { APIRequestContext } from "@playwright/test";
import { PAGES_EXISTANTES } from "../../src/lib/navigation/pages.gen";
import { expect, manquements, seConnecter, test, type Compte } from "./outils";

/** Les pages fixes du site, sans celles d'un autre espace. */
const FIXES = PAGES_EXISTANTES.filter((page) => !page.includes("["));
const PLATEFORME = FIXES.filter((page) => page.startsWith("/plateforme"));
const ECOLE = FIXES.filter((page) => !/^\/(plateforme|famille)/.test(page));

type Objet = Record<string, unknown>;

/** Une fiche de chaque sorte, prise dans l'école de démonstration. */
const FICHES: readonly [liste: string, pages: readonly string[]][] = [
  ["/students?page_size=1", ["/eleves/ID", "/eleves/ID/modifier", "/scolarite/presences/eleves/ID"]],
  ["/academics/classes", ["/scolarite/classes/ID"]],
  ["/academics/years", ["/configuration/annees/ID"]],
  ["/staff/employees?page_size=1", ["/personnel/ID"]],
  ["/staff/teachers?page_size=1", ["/personnel/enseignants/ID"]],
  ["/finance/invoices?page_size=1", ["/finances/factures/ID"]],
  ["/finance/payments?page_size=1", ["/finances/paiements/ID"]],
  ["/finance/fees", ["/configuration/finances/frais/ID"]],
  ["/payroll/runs", ["/personnel/paie/ID"]],
  ["/assessment/evaluations", ["/enseignement/evaluations/ID"]],
  ["/attendance/sessions?page_size=1", ["/scolarite/presences/ID"]],
  ["/users?page_size=1", ["/administration/utilisateurs/ID"]],
];

async function fiches(api: APIRequestContext): Promise<string[]> {
  const pages: string[] = [];
  for (const [liste, modeles] of FICHES) {
    const reponse = await api.get(`/api/v1${liste}`);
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

const COMPTES: readonly [Compte, (api: APIRequestContext) => Promise<readonly string[]>][] = [
  ["directeur", async (api) => [...ECOLE, ...(await fiches(api))]],
  ["comptable", async () => ["/espace", "/finances", "/finances/caisse", "/finances/paiements/nouveau", "/personnel/paie"]],
  ["enseignant", async () => ["/espace", "/scolarite/emploi-du-temps", "/scolarite/presences", "/enseignement/evaluations"]],
  [
    "parent",
    async (api) => {
      const enfants = (await (await api.get("/api/v1/family/children")).json()) as {
        items: { student: { id: string } }[];
      };
      const fiche = `/famille/${enfants.items[0]!.student.id}`;
      return [
        "/famille",
        "/notifications",
        "/compte",
        ...["", "?onglet=notes", "?onglet=bulletins", "?onglet=absences", "?onglet=paiements"].map((o) => fiche + o),
      ];
    },
  ],
  ["superadmin", async () => PLATEFORME],
];

for (const [compte, pages] of COMPTES) {
  test(`aucun manquement WCAG AA sur les écrans du compte ${compte}`, async ({ page }) => {
    test.setTimeout(600_000);
    await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
    await seConnecter(page, compte);
    const releves: string[] = [];
    for (const chemin of await pages(page.request)) {
      await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
      await page.goto(chemin);
      await expect(page.getByRole("heading", { level: 1 }), chemin).toBeVisible();
      await page.waitForLoadState("networkidle");
      for (const colorScheme of ["light", "dark"] as const) {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        // En sombre, seules les couleurs changent.
        const relus = await manquements(page, colorScheme === "dark" ? ["color-contrast"] : undefined);
        releves.push(
          ...relus.map((m) => `${chemin} (${colorScheme}) ${m.id} : ${m.aide} → ${m.cibles.join(" | ")}`),
        );
      }
    }
    expect(releves).toEqual([]);
  });
}
