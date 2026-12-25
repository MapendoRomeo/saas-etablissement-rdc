import { expect, seConnecter, test } from "./outils";

type Factures = {
  items: {
    student: { id: string; display_name: string };
    currency: string;
    balance_minor: number;
  }[];
};

test("encaisser : ouvrir la caisse, recevoir des dollars, obtenir le reçu", async ({ page }) => {
  await seConnecter(page, "comptable");

  // Des espèces s'encaissent dans une caisse ouverte, tenue dans la même devise.
  await page.goto("/finances/caisse");
  await page
    .getByRole("listitem")
    .filter({ hasText: "Caisse principale (USD)" })
    .getByRole("button", { name: "Ouvrir la caisse" })
    .click();
  const ouverture = page.getByRole("dialog");
  await ouverture.getByLabel("Fonds de caisse compté").fill("50");
  await ouverture.getByRole("button", { name: "Ouvrir la caisse" }).click();
  const caisse = page.getByRole("region", { name: "Caisse principale (USD)" });
  await expect(caisse).toContainText("50,00");

  const reponse = await page.request.get("/api/v1/finance/invoices?overdue=true&page_size=50");
  expect(reponse.status()).toBe(200);
  const due = ((await reponse.json()) as Factures).items.find(
    (facture) => facture.currency === "USD" && facture.balance_minor > 2_000,
  );
  expect(due, "une facture en dollars en retard dans l'école de démonstration").toBeDefined();

  await page.goto(`/finances/paiements/nouveau?eleve=${due!.student.id}`);
  await page.getByRole("radio", { name: "USD" }).check({ force: true });
  await page.getByLabel("Montant reçu").fill("10");
  const recapitulatif = page.getByRole("complementary", { name: "Récapitulatif" });
  await expect(recapitulatif).toContainText("10,00");
  await recapitulatif.getByRole("button", { name: /^Encaisser/ }).click();
  const dialogue = page.getByRole("alertdialog");
  await expect(dialogue).toContainText("Un paiement enregistré ne se modifie plus.");
  await dialogue.getByRole("button", { name: "Enregistrer le paiement" }).click();

  await expect(page.getByRole("heading", { level: 1, name: "Paiement enregistré" })).toBeVisible();
  await expect(page.getByText(/REC-\d{4}-\d{5}/).first()).toBeVisible();
  await page.getByRole("link", { name: "Voir le paiement" }).click();
  await expect(page).toHaveURL(/\/finances\/paiements\/[0-9a-f-]{36}/);
  await expect(page.getByText(due!.student.display_name).first()).toBeVisible();

  // La caisse compte ces dix dollars en plus.
  await page.goto("/finances/caisse");
  await expect(caisse).toContainText("60,00");
});
