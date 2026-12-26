import { readFileSync } from "node:fs";
import type { Page } from "@playwright/test";
import { expect, manquements, seConnecter, test } from "./outils";

const TITRES =
  "Nom;Post-nom;Prénom;Sexe;Date de naissance;Classe;Tuteur 1 : nom;Tuteur 1 : prénom;Tuteur 1 : lien;Tuteur 1 : téléphone";

/** Lisible par tous, et sans défilement de côté sur un téléphone étroit. */
async function ecranCorrect(page: Page, titre: string): Promise<void> {
  await expect(page.getByRole("heading", { level: 1 })).toContainText(titre);
  expect(await manquements(page), titre).toEqual([]);
  const taille = page.viewportSize()!;
  await page.setViewportSize({ width: 360, height: 780 });
  const debord = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(debord, `${titre} : largeur qui déborde`).toBeLessThanOrEqual(0);
  await page.setViewportSize(taille);
}

test("une école importe sa liste, la corrige, puis revient en arrière", async ({ page }) => {
  test.setTimeout(240_000);
  // Un nom qu'aucun autre essai n'a porté, sans chiffre.
  const nom = `Essai${[...String(Date.now())].map((chiffre) => "abcdefghij"[Number(chiffre)]).join("")}`;
  await seConnecter(page, "directeur");
  await page.goto("/eleves");
  await page.getByRole("button", { name: "Autres actions sur les élèves" }).click();
  await page.getByRole("menuitem", { name: "Importer un fichier" }).click();
  await ecranCorrect(page, "Importer des élèves");

  const [modele] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: "Télécharger le modèle Excel" }).click(),
  ]);
  expect(modele.suggestedFilename()).toBe("modele-eleves.xlsx");
  expect(readFileSync(await modele.path()).subarray(0, 2).toString()).toBe("PK");

  // Ce qu'écrit un tableur en français : points-virgules, accents de Windows. Deux sœurs,
  // un nom de classe que l'école n'emploie pas, et une date impossible.
  const liste = [
    TITRES,
    `${nom};Wa;Élodie;Fille;14/03/2012;1re Électronique A;${nom};Marc;Père;0812 345 670`,
    `${nom};;Benoîte;F;2 mai 2013;1 Elec;${nom};Marc;papa;812345670`,
    `${nom};;Zacharie;M;31/02/2011;1re Électronique A;${nom};Rose;Mère;0998 765 432`,
  ].join("\r\n");
  await page.locator('input[type="file"]').setInputFiles({
    name: "liste.csv",
    mimeType: "text/csv",
    buffer: Buffer.from(liste, "latin1"),
  });
  await ecranCorrect(page, "Relire l'import");
  await expect(page.getByRole("button", { name: "Importer 1 élève" })).toBeVisible();

  await page.getByRole("combobox", { name: "Classe de l'école pour « 1 Elec »" }).click();
  await page.getByRole("option", { name: /^1re Électronique A/ }).click();
  await expect(page.getByRole("button", { name: "Importer 2 élèves" })).toBeVisible();

  await page.getByRole("button", { name: /Zacharie, corriger la ligne 4/ }).click();
  const feuille = page.getByRole("dialog", { name: "Ligne 4" });
  await expect(feuille.getByText("Date illisible : « 31/02/2011 ».", { exact: false })).toBeVisible();
  await feuille.getByLabel(/^Date de naissance/).fill("28/02/2011");
  await feuille.getByRole("button", { name: "Enregistrer la ligne" }).click();
  await expect(feuille).toHaveCount(0);

  await page.getByRole("button", { name: "Importer 3 élèves" }).click();
  const fenetre = page.getByRole("dialog", { name: "Importer 3 élèves ?" });
  await fenetre.getByRole("button", { name: "Importer 3 élèves" }).click();
  await expect(page.getByText("3 élèves importés.")).toBeVisible();
  const importe = page.url();

  // De vrais élèves : la fiche de l'un, avec sa classe et le père qu'il partage.
  await page.getByRole("table").getByRole("link", { name: `${nom} Benoîte` }).click();
  await expect(page.getByRole("heading", { level: 1 })).toContainText(`${nom} Benoîte`);
  await expect(page.getByText("1re Électronique A").first()).toBeVisible();

  // Le mauvais fichier : tout se retire d'un geste, tant que rien n'a été fait.
  await page.goto(importe);
  await page.getByRole("button", { name: "Autres actions", exact: true }).click();
  await page.getByRole("menuitem", { name: "Annuler l'import" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Annuler l'import" }).click();
  await ecranCorrect(page, "Import annulé");
  await page.goto(`/eleves?q=${nom}`);
  await expect(page.getByText(`Aucun résultat pour « ${nom} »`)).toBeVisible();
});
