import { expect, seConnecter, test } from "./outils";

/**
 * JavaScript compressé qu'une page peut demander à un visiteur sans cache, pages
 * voisines préchargées comprises. Mesuré le 25/12/2026 : 186 Ko à la connexion,
 * 418 à 465 Ko ensuite. Au-delà du budget, une dépendance lourde est entrée.
 */
const BUDGET_KO = 500;

test("une page reste légère pour un réseau lent", async ({ browser, page }) => {
  await seConnecter(page, "directeur");
  const session = await page.context().storageState();
  const releves: string[] = [];
  for (const [chemin, connecte] of [
    ["/connexion", false],
    ["/espace", true],
    ["/eleves", true],
    ["/finances", true],
    ["/scolarite/emploi-du-temps", true],
  ] as const) {
    // Un contexte neuf : rien en cache, comme à la première visite.
    const contexte = await browser.newContext(connecte ? { storageState: session } : {});
    const onglet = await contexte.newPage();
    const recus = { script: 0, total: 0 };
    const mesures: Promise<void>[] = [];
    onglet.on("requestfinished", (requete) => {
      mesures.push(
        requete.sizes().then(({ responseBodySize }) => {
          recus.total += responseBodySize;
          if (requete.resourceType() === "script") recus.script += responseBodySize;
        }),
      );
    });
    await onglet.goto(chemin);
    await expect(onglet.getByRole("heading", { level: 1 })).toBeVisible();
    await onglet.waitForLoadState("networkidle");
    await Promise.all(mesures);
    await contexte.close();
    const ko = (octets: number) => Math.round(octets / 1024);
    releves.push(`${chemin} : ${ko(recus.script)} Ko de JavaScript, ${ko(recus.total)} Ko en tout`);
    expect.soft(ko(recus.script), chemin).toBeLessThanOrEqual(BUDGET_KO);
  }
  console.log(`Première visite, sans cache :\n  ${releves.join("\n  ")}`);
});
