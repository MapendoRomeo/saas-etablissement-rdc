import { expect, seConnecter, test } from "./outils";

test("l'appel : noter une absence, valider, puis le retrouver validé", async ({ page }) => {
  await seConnecter(page, "surveillant");
  await page.goto("/scolarite/presences?onglet=appels");
  const premier = page.getByRole("button", { name: /^Faire l'appel de/ }).first();
  await expect(premier).toBeVisible();
  const classe = (await premier.getAttribute("aria-label"))!.replace("Faire l'appel de ", "");
  await premier.click();

  await expect(page).toHaveURL(/\/scolarite\/presences\/[0-9a-f-]{36}/);
  await expect(page.getByRole("heading", { level: 1, name: classe })).toBeVisible();
  // Personne n'est présumé présent.
  await expect(page.getByText(/^0 présent · 0 absent · \d+ sans statut$/)).toBeVisible();
  const groupes = page.getByRole("radiogroup", { name: /^Présence de/ });
  const absent = (await groupes.first().getAttribute("aria-label"))!.replace("Présence de ", "");
  await groupes.first().getByText("Absent", { exact: true }).click();
  await expect(groupes.first().getByRole("radio", { name: "Absent" })).toBeChecked();

  await page.getByRole("button", { name: "Valider l'appel" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Noter présents et valider" }).click();
  await expect(page.getByText("Validé", { exact: true })).toBeVisible();

  // Relu depuis le serveur, pas depuis l'écran.
  await page.reload();
  const ligne = page.getByRole("row").filter({ hasText: absent });
  await expect(ligne.getByText("Absent")).toBeVisible();

  await page.goto("/scolarite/presences?onglet=appels");
  await expect(page.getByRole("button", { name: `Faire l'appel de ${classe}` })).toHaveCount(0);
});
