import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { confirmerIdentite, expect, manquements, seConnecter, test } from "./outils";

/** Le message reçu à cette adresse qui contient ce texte, dans la boîte d'essai de `pile.sh`. */
async function courriel(adresse: string, extrait: string): Promise<string> {
  const dossier = process.env.E2E_COURRIELS ?? "";
  let message: string | undefined;
  // Le message part après la réponse.
  await expect
    .poll(
      () => {
        message = readdirSync(dossier)
          .map((nom) => readFileSync(join(dossier, nom), "utf8"))
          .find((texte) => texte.startsWith(`À: ${adresse}\r\n`) && texte.includes(extrait));
        return message !== undefined;
      },
      { message: `« ${extrait} » reçu à ${adresse}` },
    )
    .toBe(true);
  return message!;
}

/** Lisible par tous, et sans défilement de côté sur un téléphone étroit. */
async function etapeCorrecte(page: Page, titre: string): Promise<void> {
  await expect(page.getByRole("heading", { level: 1 })).toContainText(titre);
  const debord = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(debord, `${titre} : largeur qui déborde`).toBeLessThanOrEqual(0);
  expect(await manquements(page), titre).toEqual([]);
}

/** Dépose une demande et rend sa référence. */
async function deposer(page: Page, ecole: string, adresse: string): Promise<string> {
  await etapeCorrecte(page, "Votre école");
  await page.getByLabel("Nom de l'école").fill(ecole);
  await page.getByLabel("Primaire").click();
  await page.getByLabel("Secondaire").click();
  await page.getByLabel("Nombre d'élèves").fill("420");
  await page.keyboard.press("Enter");

  await etapeCorrecte(page, "Son adresse");
  await page.getByLabel("Province").selectOption("Sud-Kivu");
  await page.getByLabel("Ville ou territoire").fill("Bukavu");
  await page.getByLabel("Adresse").fill("12, avenue des Palmiers");
  // Le bouton de retour du téléphone mène à l'étape précédente, sans rien perdre.
  await page.goBack();
  await expect(page.getByLabel("Nom de l'école")).toHaveValue(ecole);
  await page.goForward();
  await expect(page.getByLabel("Ville ou territoire")).toHaveValue("Bukavu");
  await page.getByLabel("Adresse").press("Enter");

  await etapeCorrecte(page, "Et vous");
  await page.getByLabel("Votre nom complet").fill("Aline Mapendo");
  await page.getByLabel("Votre fonction").fill("Directrice des études");
  await page.getByLabel("Votre adresse e-mail").fill(adresse);
  await page.getByLabel("Votre téléphone").fill("0812 345 678");
  await page.getByLabel(/^Un mot à ajouter/).fill("Nous ouvrons une maternelle en mai.");
  await page.getByLabel(/^J'accepte/).click();
  await page.getByRole("button", { name: "Envoyer ma demande" }).click();
  await etapeCorrecte(page, "Votre demande est envoyée.");
  return /[A-Z2-9]{4}-[A-Z2-9]{4}/.exec(await page.locator('[data-slot="demande-envoyee"] + *').innerText())![0];
}

/** Ouvre la fiche d'une demande depuis la liste, par sa référence. */
async function ouvrirFiche(page: Page, reference: string, ecole: string): Promise<void> {
  await page.goto(`/plateforme/demandes?q=${reference}`);
  await page.getByRole("link", { name: new RegExp(ecole) }).click();
  await expect(page.getByRole("heading", { level: 1, name: ecole })).toBeVisible();
}

/** Valide le panneau ouvert. L'identité, confirmée une fois, le reste cinq minutes. */
async function valider(page: Page, bouton: string, suite: string): Promise<void> {
  await page.getByRole("dialog").getByRole("button", { name: bouton, exact: true }).click();
  // Exact : le titre du panneau contient déjà « en attente ».
  const fait = page.getByText(suite, { exact: true }).first();
  await expect(page.locator("#step-up-password").or(fait)).toBeVisible();
  if (await page.locator("#step-up-password").isVisible()) await confirmerIdentite(page);
  await expect(fait).toBeVisible();
}

async function motiver(page: Page, geste: string, bouton: string, motif: string, suite: string) {
  await page.getByRole("button", { name: "Autres décisions" }).click();
  await page.getByRole("menuitem", { name: geste }).click();
  await page.getByRole("dialog").getByLabel("Motif").fill(motif);
  await valider(page, bouton, suite);
}

const lienDeSuivi = (message: string) =>
  /https?:\/\/\S+\/inscription-ecole\/suivi\?token=\S+/.exec(message)![0];

test("une école demande son inscription, la plateforme tranche, son responsable le sait", async ({ page, browser }) => {
  test.setTimeout(300_000);
  const ecole = `Institut des Palmiers ${Date.now()}`;
  const domaine = `palmiers-${Date.now()}.cd`;
  const adresse = `direction@${domaine}`;

  // Au téléphone, depuis la connexion, sans compte.
  const telephone = await browser.newContext({
    locale: "fr-FR",
    viewport: { width: 360, height: 780 },
    reducedMotion: "reduce",
  });
  const sienne = await telephone.newPage();
  await sienne.goto("/connexion");
  await sienne.getByRole("link", { name: "Inscrire mon école" }).click();
  const reference = await deposer(sienne, ecole, adresse);

  // L'adresse peut être celle d'un tiers : l'accusé ne reprend rien de la saisie.
  const accuse = await courriel(adresse, "/inscription-ecole/suivi?token=");
  expect(accuse).toContain(reference);
  expect(accuse).not.toContain(ecole);
  expect(accuse).not.toContain("Aline");
  const suivi = lienDeSuivi(accuse);
  // Sans le message, la référence et l'adresse suffisent à redemander un lien. Dans les
  // deux minutes, rien ne repart : le premier vaut toujours.
  await sienne.goto("/inscription-ecole");
  await sienne.getByRole("link", { name: "Suivre ma demande" }).click();
  await etapeCorrecte(sienne, "Suivre ma demande");
  await sienne.getByLabel("Référence").fill(reference.toLowerCase());
  await sienne.getByLabel("Adresse e-mail").fill(adresse);
  await sienne.keyboard.press("Enter");
  await etapeCorrecte(sienne, "Regardez vos e-mails.");

  await sienne.goto(suivi);
  await etapeCorrecte(sienne, "Votre demande est bien arrivée.");
  await expect(sienne.getByText(reference)).toBeVisible();

  // La plateforme la voit dans son menu, puis la met en attente.
  await seConnecter(page, "superadmin");
  await page.goto("/plateforme/demandes");
  await expect(page.getByRole("link", { name: /^Demandes ?\(\d+ à traiter\)$/ })).toBeVisible();
  await ouvrirFiche(page, reference, ecole);
  await expect(page.getByText("Nous ouvrons une maternelle en mai.")).toBeVisible();
  expect(await manquements(page), "fiche d'une demande").toEqual([]);
  await motiver(page, "Mettre en attente", "Mettre en attente", "Quel est votre numéro d'agrément ?", "En attente");

  // Le message porte le lien où répondre ; la demande revient alors parmi celles à traiter.
  await sienne.goto(lienDeSuivi(await courriel(adresse, "Quel est votre numéro d'agrément ?")));
  await etapeCorrecte(sienne, "Votre demande est en attente.");
  await expect(sienne.getByText("Quel est votre numéro d'agrément ?")).toBeVisible();
  await sienne.getByLabel("Votre réponse").fill("Agrément 114, de mai 2019.");
  await sienne.getByRole("button", { name: "Envoyer ma réponse" }).click();
  await etapeCorrecte(sienne, "Votre réponse est envoyée.");
  await ouvrirFiche(page, reference, ecole);
  await expect(page.getByText("Agrément 114, de mai 2019.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Accepter", exact: true })).toBeVisible();

  // Une seconde demande de la même école est rapprochée de la première, puis refusée.
  await sienne.goto("/inscription-ecole");
  const seconde = await deposer(sienne, ecole, adresse);
  await ouvrirFiche(page, seconde, ecole);
  await expect(page.getByText("même nom et même adresse e-mail")).toBeVisible();
  await motiver(page, "Refuser", "Refuser la demande", "La première demande suffit", "Refusée");
  await expect(page.getByRole("button", { name: "Accepter" })).toHaveCount(0);
  const refus = await courriel(adresse, "La première demande suffit");
  expect(refus).toContain(seconde);

  // La première est acceptée : l'école naît, et l'invitation arrive.
  await ouvrirFiche(page, reference, ecole);
  await page.getByRole("button", { name: "Accepter", exact: true }).click();
  await page.getByRole("dialog").getByLabel("Domaine").fill(domaine);
  await valider(page, "Accepter et créer l'école", `${ecole} est créé.`);
  await expect(page.getByRole("button", { name: "Ouvrir l'établissement" })).toBeVisible();
  await courriel(adresse, "/activation?token=");
  await sienne.goto(suivi);
  await etapeCorrecte(sienne, "Votre école est acceptée.");
  await telephone.close();
});
