import { dernierJourDeClasse, expect, seConnecter, test, type Compte } from "./outils";

/*
 * Firefox, Safari et iPhone : ce qui dépend du navigateur. Les parcours complets
 * se jouent dans Chromium. Chaque projet se lance à part :
 *   pile.sh npx playwright test --project=firefox --project=safari --project=iphone
 */

const ECRANS = {
  directeur: [
    "/espace",
    "/eleves",
    "/eleves/nouveau",
    "/scolarite/classes",
    "/scolarite/emploi-du-temps",
    "/scolarite/presences",
    "/enseignement/resultats",
    "/enseignement/bulletins",
    "/personnel",
    "/rapports",
    "/documents",
    "/configuration/annees",
    "/configuration/etablissement/identite",
    "/administration/utilisateurs",
  ],
  comptable: [
    "/finances",
    "/finances/factures",
    "/finances/paiements",
    "/finances/caisse",
    "/finances/depenses",
    "/personnel/paie",
  ],
  enseignant: ["/espace", "/scolarite/presences", "/enseignement/evaluations"],
  parent: ["/famille", "/notifications", "/compte", "/compte/sessions"],
} as const satisfies Partial<Record<Compte, readonly string[]>>;

/** Ce qu'un navigateur écrit quand il refuse quelque chose, ou corrige la page. */
const REFUS = /content.security.policy|refused to|blocked|hydrat/i;

for (const compte of Object.keys(ECRANS) as (keyof typeof ECRANS)[]) {
  test(`les écrans du compte ${compte} s'ouvrent et tiennent dans la largeur`, async ({ page }) => {
    test.setTimeout(240_000);
    const refus: string[] = [];
    page.on("console", (message) => {
      if (message.type() === "error" && REFUS.test(message.text())) refus.push(message.text());
    });
    await seConnecter(page, compte);
    for (const ecran of ECRANS[compte]) {
      await page.goto(ecran);
      await expect(page.getByRole("heading", { level: 1 }), ecran).toBeVisible();
      await page.waitForLoadState("networkidle");
      await expect(page.locator('main [aria-busy="true"]'), ecran).toHaveCount(0);
      expect(new URL(page.url()).pathname, ecran).toBe(ecran);
      const debord = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      expect.soft(debord, `${ecran} : largeur qui déborde`).toBeLessThanOrEqual(0);
    }
    expect(refus, "refus du navigateur").toEqual([]);
  });
}

test("faire l'appel d'une classe", async ({ page }) => {
  await seConnecter(page, "surveillant");
  await page.goto(`/scolarite/presences?onglet=appels&date=${dernierJourDeClasse()}`);
  const premier = page.getByRole("button", { name: /^Faire l'appel de/ }).first();
  const classe = (await premier.getAttribute("aria-label"))!.replace("Faire l'appel de ", "");
  await premier.click();
  await expect(page.getByRole("heading", { level: 1, name: classe })).toBeVisible();

  const groupe = page.getByRole("radiogroup", { name: /^Présence de/ }).first();
  await groupe.getByText("Absent", { exact: true }).click();
  await expect(groupe.getByRole("radio", { name: "Absent" })).toBeChecked();
  await page.getByRole("button", { name: "Valider l'appel" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Noter présents et valider" }).click();
  await expect(page.getByText("Validé", { exact: true })).toBeVisible();
});

test("ouvrir un reçu, le télécharger et l'imprimer", async ({ page, isMobile }) => {
  await seConnecter(page, "comptable");
  const reponse = await page.request.get("/api/v1/finance/payments?page_size=50");
  expect(reponse.status()).toBe(200);
  const { items } = (await reponse.json()) as { items: { receipt: { id: string } | null }[] };
  const recu = items.find(({ receipt }) => receipt)?.receipt;
  expect(recu, "un paiement avec son reçu").toBeTruthy();

  await page.goto(`/finances/recus/${recu!.id}`);
  const lien = page.getByRole("link", { name: "Télécharger" });
  await expect(lien).toBeVisible();
  const [fichier] = await Promise.all([page.waitForEvent("download"), lien.click()]);
  expect(fichier.suggestedFilename()).toMatch(/\.pdf$/);

  // Une page qui ne peut pas commander le lecteur de PDF lèverait une erreur ici.
  if (!isMobile) await page.getByRole("button", { name: "Imprimer" }).click();
});

test("chercher un écran, puis changer d'apparence", async ({ page }) => {
  await seConnecter(page, "comptable");
  await page.getByRole("button", { name: /^Rechercher/ }).first().click();
  const champ = page.getByLabel("Rechercher un élève, une classe, une facture ou un écran");
  await champ.fill("caisse");
  await expect(page.getByRole("option", { name: /Caisse/ }).first()).toBeVisible();
  await champ.press("Enter");
  await expect(page).toHaveURL(/\/finances\/caisse/);

  const fond = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  const clair = await fond();
  await page.getByRole("button", { name: /compte/i }).first().click();
  await page.getByText("Sombre", { exact: true }).click();
  await expect.poll(fond).not.toBe(clair);
});
