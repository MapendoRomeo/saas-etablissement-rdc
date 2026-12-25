import { PAGES_EXISTANTES } from "../../src/lib/navigation/pages.gen";
import { activerSecondFacteur, auditer, codeUnique, expect, saisirIdentifiants, test } from "./outils";

const FACTURATION = "/plateforme/factures";

test("la plateforme exige un second facteur, puis s'ouvre", async ({ page }) => {
  test.setTimeout(300_000);
  const cle = await activerSecondFacteur(page, "superadmin");

  const pages = PAGES_EXISTANTES.filter(
    (chemin) => /^\/plateforme[^[]*$/.test(chemin) && chemin !== FACTURATION,
  );
  expect(pages.length).toBeGreaterThan(4);
  expect(await auditer(page, pages)).toEqual([]);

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
  // Un code ne sert qu'une fois : on prend celui de la fenêtre suivante.
  await code.fill(codeUnique(cle, Date.now() + 30_000));
  await verifier.click();
  await expect(page).not.toHaveURL(/\/connexion/);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
});

test("la facturation de la plateforme n'ouvre qu'au super-comptable", async ({ page }) => {
  test.setTimeout(120_000);
  await activerSecondFacteur(page, "supercomptable");
  expect(await auditer(page, [FACTURATION])).toEqual([]);
  await page.goto("/plateforme/plans");
  await expect(page.getByText("Vous n'avez pas accès à cette page")).toBeVisible();
});
