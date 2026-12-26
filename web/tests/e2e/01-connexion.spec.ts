import { expect, seConnecter, test } from "./outils";

test("un mauvais mot de passe ne dit pas si l'adresse existe", async ({ page }) => {
  await page.goto("/connexion");
  for (const adresse of ["directeur@demo.rdc", "inconnu@demo.rdc"]) {
    await page.getByLabel("Adresse e-mail").fill(adresse);
    await page.getByLabel("Mot de passe", { exact: true }).fill("pas-le-bon-mot-de-passe");
    await page.getByRole("button", { name: "Se connecter" }).click();
    await expect(page.getByText("Adresse e-mail ou mot de passe incorrect.")).toBeVisible();
  }
});

test("sans session, la page demandée s'ouvre après la connexion", async ({ page }) => {
  await page.goto("/eleves");
  await expect(page).toHaveURL(/\/connexion/);
  await seConnecter(page, "directeur", { depuisIci: true });
  await expect(page).toHaveURL(/\/eleves$/);
  await expect(page.getByRole("heading", { level: 1, name: "Élèves" })).toBeVisible();
});

test("se déconnecter ferme l'accès, même par le bouton Précédent", async ({ page }) => {
  await seConnecter(page, "directeur");
  await page.goto("/eleves");
  await expect(page.getByRole("heading", { level: 1, name: "Élèves" })).toBeVisible();
  await page.getByRole("button", { name: /^Compte de/ }).click();
  await page.getByRole("menuitem", { name: "Se déconnecter" }).click();
  await expect(page).toHaveURL(/\/connexion/);
  await page.goBack();
  await expect(page).toHaveURL(/\/connexion/);
});
