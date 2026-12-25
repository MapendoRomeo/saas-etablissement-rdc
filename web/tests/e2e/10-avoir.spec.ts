import { confirmerIdentite, expect, seConnecter, test } from "./outils";

type Facture = {
  id: string;
  currency: string;
  student: { id: string };
  paid_minor: number;
  credited_minor: number;
  balance_minor: number;
  credit_notes?: { id: string; released_minor: number }[];
};

test("corriger une facture payée en partie : l'avoir la solde et rend un crédit au guichet", async ({ page }) => {
  await seConnecter(page, "comptable");
  const lire = async <T,>(chemin: string): Promise<T> => {
    const reponse = await page.request.get(`/api/v1${chemin}`);
    expect(reponse.status(), chemin).toBe(200);
    return (await reponse.json()) as T;
  };
  const { items } = await lire<{ items: Facture[] }>(
    "/finance/invoices?status=partially_paid&page_size=50",
  );
  const facture = items.find(
    (f) => f.currency === "USD" && f.paid_minor >= 1_000 && f.credited_minor === 0,
  );
  expect(facture, "une facture en dollars payée en partie").toBeDefined();
  const { id, student, paid_minor: paye, balance_minor: solde } = facture!;

  // Dix dollars de plus que le solde : cette part a déjà été payée.
  const montant = solde + 1_000;
  await page.goto(`/finances/factures/${id}`);
  await page.getByRole("button", { name: "Autres actions sur la facture" }).click();
  await page.getByRole("menuitem", { name: "Établir un avoir" }).click();
  const dialogue = page.getByRole("dialog", { name: "Établir un avoir" });
  await dialogue
    .getByLabel("Montant de l'avoir")
    .fill((montant / 100).toFixed(2).replace(".", ","));
  await expect(dialogue.getByRole("status")).toContainText(/10,00.USD déjà payés deviendront/);
  await dialogue.getByLabel("Motif").fill("Tarif d'une autre classe appliqué par erreur.");
  await dialogue.getByRole("button", { name: "Établir l'avoir" }).click();
  await confirmerIdentite(page);
  await expect(dialogue).toHaveCount(0);
  await expect(page.getByRole("table", { name: "Avoirs de la facture" })).toContainText(
    /AV-\d{4}-\d{5}/,
  );

  // La facture ne doit plus rien, et dix dollars payés en sont sortis.
  const corrigee = await lire<Facture>(`/finance/invoices/${id}`);
  expect(corrigee).toMatchObject({
    credited_minor: montant,
    paid_minor: paye - 1_000,
    balance_minor: 0,
  });
  const avoir = corrigee.credit_notes![0]!;
  expect(avoir.released_minor).toBe(1_000);
  const pdf = await page.request.get(`/api/v1/finance/credit-notes/${avoir.id}/pdf`);
  expect(pdf.status()).toBe(200);
  expect((await pdf.body()).subarray(0, 5).toString()).toBe("%PDF-");

  // Rien n'est sorti de la caisse : le guichet propose ce crédit pour une autre facture.
  await page.goto(`/finances/paiements/nouveau?eleve=${student.id}`);
  await expect(page.getByText(/^Crédit disponible :/)).toBeVisible();
});
