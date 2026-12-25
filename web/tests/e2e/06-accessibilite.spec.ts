import { expect, manquements, seConnecter, test, type Compte } from "./outils";

/** Un écran de chaque famille : accueil, liste, fiche, formulaire, grille, chiffres. */
const ECRANS: Record<string, readonly string[]> = {
  directeur: [
    "/espace",
    "/eleves",
    "/personnel",
    "/scolarite/classes",
    "/scolarite/emploi-du-temps",
    "/scolarite/presences",
    "/enseignement/resultats",
    "/enseignement/bulletins",
    "/finances",
    "/rapports",
    "/documents",
    "/configuration",
    "/administration/utilisateurs",
  ],
  comptable: ["/finances/factures", "/finances/paiements/nouveau", "/finances/caisse", "/personnel/paie"],
  parent: ["/famille", "/notifications"],
};

test("connexion lisible par tous, en clair et en sombre", async ({ page }) => {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    await page.goto("/connexion");
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
    expect(await manquements(page), `/connexion ${colorScheme}`).toEqual([]);
  }
});

for (const [compte, chemins] of Object.entries(ECRANS)) {
  test(`aucun manquement WCAG AA sur les écrans du compte ${compte}`, async ({ page }) => {
    test.setTimeout(240_000);
    await page.emulateMedia({ reducedMotion: "reduce" });
    await seConnecter(page, compte as Compte);
    const releves: string[] = [];
    for (const chemin of chemins) {
      for (const colorScheme of ["light", "dark"] as const) {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.goto(chemin);
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await page.waitForLoadState("networkidle");
        for (const m of await manquements(page)) {
          releves.push(`${chemin} (${colorScheme}) ${m.impact} ${m.id} : ${m.aide} → ${m.cibles.join(" | ")}`);
        }
      }
    }
    expect(releves).toEqual([]);
  });
}
