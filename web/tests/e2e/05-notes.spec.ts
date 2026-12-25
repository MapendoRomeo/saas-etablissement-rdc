import { expect, seConnecter, test } from "./outils";

test("un enseignant crée une évaluation, saisit une note et la retrouve", async ({ page }) => {
  await seConnecter(page, "enseignant");
  await page.goto("/enseignement/evaluations");
  await page.getByRole("button", { name: "Créer une évaluation" }).first().click();
  const feuille = page.getByRole("dialog", { name: "Créer une évaluation" });
  await feuille.getByRole("combobox", { name: "Cours" }).click();
  await page.getByRole("option").first().click();
  await feuille.getByLabel("Titre").fill("Contrôle de bout en bout");
  await feuille.getByRole("button", { name: "Créer l'évaluation" }).click();

  await expect(page).toHaveURL(/\/enseignement\/evaluations\/[0-9a-f-]{36}/);
  await expect(page.getByRole("heading", { level: 1, name: "Contrôle de bout en bout" })).toBeVisible();
  const note = page.getByRole("textbox", { name: /^Note de .+ sur \d+/ }).first();
  await note.fill("7,5");
  await note.press("Enter");
  await expect(page.getByText("Enregistrée").first()).toBeVisible();

  await page.reload();
  await expect(note).toHaveValue("7,5");
});
