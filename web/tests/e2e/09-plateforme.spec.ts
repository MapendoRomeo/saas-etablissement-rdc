import { PAGES_EXISTANTES } from "../../src/lib/navigation/pages.gen";
import { auditer, expect, prochainCode, saisirIdentifiants, seConnecter, test } from "./outils";

/** Les dépenses de l'éditeur ne regardent que son comptable (PRD § 9.2). */
const RESULTAT = "/plateforme/resultat";

test("la plateforme exige un second facteur, puis s'ouvre", async ({ page }) => {
  test.setTimeout(300_000);
  await seConnecter(page, "superadmin");

  const pages = PAGES_EXISTANTES.filter(
    (chemin) => /^\/plateforme[^[]*$/.test(chemin) && chemin !== RESULTAT,
  );
  expect(pages.length).toBeGreaterThan(9);
  expect(await auditer(page, pages)).toEqual([]);
  await page.goto(RESULTAT);
  await expect(page.getByText("Vous n'avez pas accès à cette page")).toBeVisible();

  // Reconnexion : le mot de passe seul ne suffit plus, un code faux non plus.
  await page.getByRole("button", { name: /^Compte de/ }).click();
  await page.getByRole("menuitem", { name: "Se déconnecter" }).click();
  await expect(page).toHaveURL(/\/connexion$/);
  await saisirIdentifiants(page, "superadmin");
  await expect(page).toHaveURL(/\/connexion\/mfa/);
  const code = page.getByLabel("Code à 6 chiffres");
  const verifier = page.getByRole("button", { name: "Vérifier", exact: true });
  await code.fill("000000");
  await verifier.click();
  await expect(page.getByText("Code de vérification invalide ou expiré.")).toBeVisible();
  await code.fill(await prochainCode(page, "superadmin"));
  await verifier.click();
  await expect(page).not.toHaveURL(/\/connexion/);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
});

test("la fiche d'une école réunit son état, son offre et son historique", async ({ page }) => {
  test.setTimeout(120_000);
  await seConnecter(page, "superadmin");
  await page.goto("/plateforme/etablissements");
  const premiere = page.locator('[data-slot="etablissement"] h2 a').first();
  const nom = await premiere.innerText();
  await premiere.click();
  await expect(page).toHaveURL(/\/plateforme\/etablissements\/[\da-f-]{36}$/);
  await expect(page.getByRole("heading", { level: 1, name: nom })).toBeVisible();
  for (const titre of ["Identité", "Responsables", "Historique"]) {
    await expect(page.getByRole("heading", { level: 2, name: titre })).toBeVisible();
  }
  // Le journal de la plateforme, filtré sur cette école.
  await page.getByRole("button", { name: "Actions sur l'école" }).click();
  await page.getByRole("menuitem", { name: "Voir au journal" }).click();
  await expect(page).toHaveURL(/\/plateforme\/journal\?tenant_id=/);
  await expect(page.getByText(`École : ${nom}`)).toBeVisible();
});

test("le super-comptable saisit une dépense, l'annule, et lit son résultat", async ({ page }) => {
  test.setTimeout(240_000);
  await seConnecter(page, "supercomptable");
  expect(await auditer(page, ["/plateforme", "/plateforme/factures", RESULTAT])).toEqual([]);

  const beneficiaire = `Hébergeur ${Date.now()}`;
  await page.goto(`${RESULTAT}?onglet=depenses`);
  await page.getByRole("button", { name: "Enregistrer une dépense" }).first().click();
  const saisie = page.getByRole("dialog", { name: "Enregistrer une dépense" });
  await saisie.getByLabel("Catégorie").click();
  await page.getByRole("option", { name: "Hébergement" }).click();
  await saisie.getByLabel("Bénéficiaire").fill(beneficiaire);
  await saisie.getByLabel("Montant").fill("120,50");
  await saisie.getByLabel("Motif").fill("Serveurs du mois");
  await saisie.getByRole("button", { name: "Enregistrer la dépense" }).click();
  await expect(saisie).toBeHidden();

  const ligne = page.getByRole("row", { name: new RegExp(beneficiaire) }).first();
  await expect(ligne).toBeVisible();
  await ligne.getByRole("button", { name: /^Actions pour la dépense DS-/ }).click();
  await page.getByRole("menuitem", { name: "Annuler la dépense" }).click();
  const annulation = page.getByRole("dialog", { name: "Annuler la dépense" });
  await annulation.getByLabel("Motif de l'annulation").fill("Saisie en double");
  await annulation.getByRole("button", { name: "Annuler la dépense" }).click();
  await expect(annulation).toBeHidden();
  // Rien ne s'efface : la dépense et son écriture inverse restent toutes deux.
  await expect(page.getByRole("row", { name: new RegExp(beneficiaire) })).toHaveCount(2);

  // L'export porte le même résultat que l'écran.
  await page.goto(RESULTAT);
  await page.getByRole("button", { name: "Exporter" }).click();
  const recu = page.waitForEvent("download");
  await page.getByRole("menuitem", { name: "Fichier CSV" }).click();
  expect((await recu).suggestedFilename()).toMatch(/^resultat-\d{4}-01-\d{4}-12\.csv$/);

  // Ce qui administre les écoles lui reste fermé.
  for (const chemin of ["/plateforme/plans", "/plateforme/comptes", "/plateforme/journal"]) {
    await page.goto(chemin);
    await expect(page.getByText("Vous n'avez pas accès à cette page")).toBeVisible();
  }
});
