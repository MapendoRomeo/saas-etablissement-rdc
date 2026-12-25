import { expect, seConnecter, test, type CompteEcole } from "./outils";

const ECRANS: Record<string, readonly string[]> = {
  directeur: ["/espace", "/eleves", "/scolarite/emploi-du-temps", "/scolarite/presences", "/finances", "/rapports"],
  enseignant: ["/espace", "/enseignement/evaluations", "/scolarite/presences"],
  parent: ["/famille", "/notifications"],
};

for (const [compte, chemins] of Object.entries(ECRANS)) {
  test(`au téléphone et au zoom de 200 %, aucun écran du compte ${compte} ne déborde`, async ({ page }) => {
    await seConnecter(page, compte as CompteEcole);
    // 640 px : un écran de 1 280 px agrandi à 200 %.
    for (const largeur of [360, 412, 640]) {
      await page.setViewportSize({ width: largeur, height: 780 });
      for (const chemin of chemins) {
        await page.goto(chemin);
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await page.waitForLoadState("networkidle");
        const debord = await page.evaluate(
          () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
        );
        expect(debord, `${chemin} à ${largeur} px`).toBeLessThanOrEqual(0);
      }
    }
  });
}
