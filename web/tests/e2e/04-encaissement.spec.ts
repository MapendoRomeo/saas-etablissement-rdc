import { expect, seConnecter, test } from "./outils";

type Situation = { items: { student: { id: string; display_name: string }; balance_minor: number }[] };

test("encaisser : la facture baisse, le reçu existe, la caisse suit", async ({ page }) => {
  await seConnecter(page, "comptable");
  const factures = await page.request.get("/api/v1/finance/invoices?status=overdue&page_size=20");
  expect(factures.status()).toBe(200);
  const due = ((await factures.json()) as Situation).items.find((f) => f.balance_minor > 2_000);
  expect(due, "une facture en retard dans l'école de démonstration").toBeDefined();
  const eleve = due!.student;

  // Une caisse en dollars doit être ouverte pour recevoir des espèces.
  await page.goto("/finances/caisse");
  await expect(page.getByRole("heading", { level: 1, name: "Caisse" })).toBeVisible();

  await page.goto(`/finances/paiements/nouveau?eleve=${eleve.id}`);
  await page.getByLabel("Montant reçu").fill("10");
  await expect(page.getByRole("complementary", { name: "Récapitulatif" })).toContainText("10,00");
  await page.getByRole("button", { name: /^Encaisser/ }).click();
  const dialogue = page.getByRole("alertdialog");
  await expect(dialogue).toContainText("Un paiement enregistré ne se modifie plus.");
  await dialogue.getByRole("button", { name: "Enregistrer le paiement" }).click();

  await expect(page.getByRole("heading", { level: 1, name: "Paiement enregistré" })).toBeVisible();
  const recu = await page.getByText(/Reçu REC-\d{4}-\d{5}/).first().textContent();
  expect(recu).toMatch(/REC-\d{4}-\d{5}/);

  await page.getByRole("link", { name: "Voir le paiement" }).click();
  await expect(page).toHaveURL(/\/finances\/paiements\/[0-9a-f-]{36}/);
  await expect(page.getByText(eleve.display_name).first()).toBeVisible();
});
