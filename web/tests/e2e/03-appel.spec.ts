import { dernierJourDeClasse, expect, seConnecter, test } from "./outils";

test("l'appel : noter une absence, valider, puis le retrouver validé", async ({ page }) => {
  await seConnecter(page, "surveillant");
  const date = dernierJourDeClasse();
  await page.goto(`/scolarite/presences?onglet=appels&date=${date}`);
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

  await page.goto(`/scolarite/presences?onglet=appels&date=${date}`);
  await expect(page.getByRole("button", { name: `Faire l'appel de ${classe}` })).toHaveCount(0);
});

test("l'appel d'un cours : choisir son heure, valider, puis la retrouver validée", async ({ page }) => {
  const date = dernierJourDeClasse();
  await seConnecter(page, "enseignant");
  await page.goto(`/scolarite/presences?date=${date}`);
  await page.getByRole("radiogroup", { name: "Moment de l'appel" }).getByText("Cours", { exact: true }).click();
  await expect(page).toHaveURL(/moment=cours/);

  // Ses cours d'abord : « 1re Électronique A, Mathématiques, 07:30 ».
  const premier = page.getByRole("button", { name: /^Faire l'appel de .+, \d{2}:\d{2}$/ }).first();
  await expect(premier).toBeVisible();
  const cours = (await premier.getAttribute("aria-label"))!.replace("Faire l'appel de ", "");
  const [classe, matiere, heure] = cours.split(", ") as [string, string, string];
  await premier.click();

  // L'en-tête dit le cours et son heure entière.
  await expect(page).toHaveURL(/\/scolarite\/presences\/[0-9a-f-]{36}/);
  await expect(page.getByRole("heading", { level: 1, name: classe })).toBeVisible();
  await expect(page.getByText(matiere, { exact: true })).toBeVisible();
  await expect(page.getByText(new RegExp(`, ${heure} – \\d{2}:\\d{2}$`))).toBeVisible();
  await page
    .getByRole("radiogroup", { name: /^Présence de/ })
    .first()
    .getByText("Absent", { exact: true })
    .click();
  await page.getByRole("button", { name: "Valider l'appel" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Noter présents et valider" }).click();
  await expect(page.getByText("Validé", { exact: true })).toBeVisible();

  await page.goto(`/scolarite/presences?date=${date}&moment=cours`);
  await expect(page.getByRole("link", { name: cours })).toBeVisible();
  await expect(page.getByRole("button", { name: `Faire l'appel de ${cours}` })).toHaveCount(0);
});
