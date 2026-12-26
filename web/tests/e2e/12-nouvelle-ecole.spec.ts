import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, prochainCode, retenirCle, seConnecter, test } from "./outils";

/** Dernier message reçu à cette adresse, dans la boîte d'essai de `pile.sh`. */
async function dernierMessage(adresse: string): Promise<string> {
  const dossier = process.env.E2E_COURRIELS ?? "";
  let message = "";
  // Le message part après la réponse.
  await expect
    .poll(() => {
      message = readdirSync(dossier)
        .map((nom) => readFileSync(join(dossier, nom), "utf8"))
        .filter((texte) => texte.startsWith(`À: ${adresse}\r\n`))
        .join("\n");
      return message;
    })
    .toContain("/activation?token=");
  return message;
}

test("une nouvelle école : de sa création à la première connexion de sa directrice", async ({ page, browser }) => {
  test.setTimeout(240_000);
  const ecole = `École du Lac ${Date.now()}`;
  const domaine = `lac-${Date.now()}.cd`;
  const directrice = `direction@${domaine}`;
  const motDePasse = "Lac-Kivu-2026-ouvert";

  // La plateforme crée l'école et invite sa directrice.
  await seConnecter(page, "superadmin");
  await page.goto("/plateforme/etablissements/nouveau");
  await page.getByLabel(/^Nom de l'établissement/).fill(ecole);
  await page.getByLabel(/^Type d'établissement/).click();
  await page.getByRole("option", { name: "Mixte" }).click();
  await page.getByLabel(/^Pays/).fill("CD");
  await page.getByLabel(/^Domaine/).fill(domaine);
  await page.getByLabel(/^Adresse e-mail de l'administrateur initial/).fill(directrice);
  await page.getByRole("button", { name: /^Créer l'établissement/ }).click();
  await expect(page.getByRole("heading", { name: `${ecole} est créé.` })).toBeVisible();

  // Elle choisit son mot de passe, mais l'école n'est pas encore ouverte.
  const lien = /https?:\/\/\S+\/activation\?token=\S+/.exec(await dernierMessage(directrice))![0];
  const ailleurs = await browser.newContext({ locale: "fr-FR" });
  const sienne = await ailleurs.newPage();
  await sienne.goto(lien);
  await sienne.getByLabel("Mot de passe", { exact: true }).fill(motDePasse);
  await sienne.getByRole("button", { name: "Activer mon compte" }).click();
  await expect(sienne.getByText("Votre compte est prêt.")).toBeVisible();

  // La plateforme l'ouvre : la voilà chez elle, second facteur compris.
  await page.getByRole("button", { name: "Ouvrir l'établissement" }).click();
  await expect(page.getByText("L'établissement est ouvert.")).toBeVisible();
  await sienne.goto("/connexion");
  await sienne.getByLabel("Adresse e-mail").fill(directrice);
  await sienne.getByLabel("Mot de passe", { exact: true }).fill(motDePasse);
  await sienne.getByRole("button", { name: "Se connecter" }).click();
  await expect(sienne).toHaveURL(/\/mfa\/configuration/);
  await sienne.getByRole("button", { name: "Configurer l'authentification multifacteur" }).click();
  retenirCle(directrice, await sienne.locator('[data-slot="cle-manuelle"]').innerText());
  await sienne.getByLabel("Code à 6 chiffres").fill(await prochainCode(sienne, directrice));
  await sienne.getByRole("button", { name: "Activer l'authentification multifacteur" }).click();
  await sienne.getByRole("button", { name: /^J'ai enregistré mes codes/ }).click();

  // Son école est vide : l'accueil la mène à la mise en service.
  await expect(sienne.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(sienne.getByText(ecole).first()).toBeVisible();
  await sienne.goto("/configuration");
  await expect(sienne.getByRole("heading", { level: 1, name: "Mise en service" })).toBeVisible();
  // Identité, année, niveaux, classes : tout reste à faire, et la suite est dite.
  const etapes = sienne.getByRole("list", { name: "Étapes de la configuration" });
  await expect(etapes.getByText("Prochaine étape")).toBeVisible();
  await expect(etapes.getByRole("heading", { name: "Année scolaire : à faire" })).toBeVisible();
  await ailleurs.close();
});
