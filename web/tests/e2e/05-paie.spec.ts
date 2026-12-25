import type { Page } from "@playwright/test";
import { activerSecondFacteur, expect, motDePasse, seConnecter, test, type CompteEcole } from "./outils";

/** Approuver et verser une paie redemandent le mot de passe. */
async function confirmerIdentite(page: Page): Promise<void> {
  const champ = page.locator("#step-up-password");
  await champ.fill(motDePasse());
  await page.getByRole("button", { name: "Confirmer", exact: true }).click();
  await expect(champ).toHaveCount(0);
}

test("la paie passe par trois personnes : préparer, approuver, verser", async ({ browser }) => {
  test.setTimeout(180_000);
  const ouvrir = async (compte: CompteEcole) => {
    const page = await (await browser.newContext()).newPage();
    await seConnecter(page, compte);
    return page;
  };

  // Le comptable prépare et calcule ; approuver n'est pas de son ressort.
  const comptable = await ouvrir("comptable");
  await comptable.goto("/personnel/paie");
  await comptable.getByRole("button", { name: "Préparer un cycle" }).first().click();
  const preparation = comptable.getByRole("dialog", { name: "Préparer un cycle de paie" });
  await preparation.getByRole("combobox", { name: "Mois à payer" }).click();
  // Le mois en cours : un salaire ne se verse pas avant le début de sa période.
  const mois = new Intl.DateTimeFormat("fr-FR", {
    month: "long",
    year: "numeric",
    timeZone: "Africa/Kinshasa",
  }).format(new Date());
  await comptable.getByRole("option", { name: new RegExp(mois, "i") }).click();
  await preparation.getByRole("button", { name: "Préparer le cycle" }).click();
  await expect(comptable).toHaveURL(/\/personnel\/paie\/[0-9a-f-]{36}/);
  const cycle = new URL(comptable.url()).pathname;
  await comptable.getByRole("button", { name: "Calculer la paie" }).click();
  await expect(comptable.getByRole("button", { name: "Recalculer" })).toBeVisible();
  await expect(comptable.getByRole("button", { name: "Approuver le cycle" })).toHaveCount(0);

  // Le directeur approuve. Ce cycle le paie aussi : l'exception se motive.
  const directeur = await ouvrir("directeur");
  await directeur.goto(cycle);
  await directeur.getByRole("button", { name: "Approuver le cycle" }).click();
  const approbation = directeur.getByRole("dialog", { name: "Approuver le cycle de paie" });
  const approuver = approbation.getByRole("button", { name: "Approuver le cycle" });
  await approuver.click();
  await confirmerIdentite(directeur);
  await approbation.getByLabel("Motif de l'exception").fill("Seul approbateur de l'école ce mois-ci.");
  await approuver.click();
  await expect(approbation).toHaveCount(0);
  await expect(directeur.getByText("À verser", { exact: true }).first()).toBeVisible();

  // Qui a préparé le cycle ne le verse pas.
  await comptable.reload();
  await expect(comptable.getByRole("button", { name: "Enregistrer le versement" })).toBeDisabled();
  await expect(
    comptable.getByText("Vous avez créé ce cycle : une autre personne doit le verser."),
  ).toBeVisible();

  // Le propriétaire de l'école verse ; son compte exige un second facteur.
  const administrateur = await (await browser.newContext()).newPage();
  await activerSecondFacteur(administrateur, "admin");
  await administrateur.goto(cycle);
  await administrateur.getByRole("button", { name: "Enregistrer le versement" }).click();
  const versement = administrateur.getByRole("dialog", { name: "Enregistrer le versement des salaires" });
  await versement.getByRole("combobox", { name: "Mode de paiement" }).click();
  await administrateur.getByRole("option", { name: /virement/i }).click();
  await versement.getByLabel("Référence").fill("VIR-BOUT-EN-BOUT");
  await versement.getByRole("button", { name: "Enregistrer le versement" }).click();
  await confirmerIdentite(administrateur);
  await expect(administrateur.getByText("Versé", { exact: true }).first()).toBeVisible();

  // Chacun lit sa fiche, et seulement la sienne.
  const enseignant = await ouvrir("enseignant");
  await enseignant.goto("/compte/fiches-de-paie");
  const fiche = enseignant.locator('a[href^="/compte/fiches-de-paie/"]').first();
  await expect(fiche).toBeVisible();
  const identifiant = (await fiche.getAttribute("href"))!.split("/").at(-1);
  const pdf = await enseignant.request.get(`/api/v1/payroll/payslips/${identifiant}/pdf`);
  expect(pdf.status()).toBe(200);
  expect((await pdf.body()).subarray(0, 5).toString()).toBe("%PDF-");
  const autres = await enseignant.request.get("/api/v1/payroll/runs");
  expect(autres.status()).toBe(403);
});
