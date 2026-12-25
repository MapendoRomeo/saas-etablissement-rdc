import { createHmac } from "node:crypto";
import type { Page } from "@playwright/test";
import { PAGES_EXISTANTES } from "../../src/lib/navigation/pages.gen";
import { auditer, expect, saisirIdentifiants, test, type Compte } from "./outils";

/** Code à usage unique d'une clé en base 32 (RFC 6238), comme le fait un téléphone. */
function codeUnique(cle: string, instant: number): string {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
  const bits = [...cle.toUpperCase().replace(/[^A-Z2-7]/g, "")]
    .map((lettre) => alphabet.indexOf(lettre).toString(2).padStart(5, "0"))
    .join("");
  const secret = Buffer.from(bits.match(/.{8}/g)!.map((octet) => Number.parseInt(octet, 2)));
  const compteur = Buffer.alloc(8);
  compteur.writeBigUInt64BE(BigInt(Math.floor(instant / 30_000)));
  const empreinte = createHmac("sha1", secret).update(compteur).digest();
  const valeur = empreinte.readUInt32BE(empreinte.at(-1)! & 0xf) & 0x7fffffff;
  return String(valeur % 1_000_000).padStart(6, "0");
}

/** Première connexion : le compte se dote d'un second facteur ; rend sa clé. */
async function activerSecondFacteur(page: Page, compte: Compte): Promise<string> {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/connexion");
  await saisirIdentifiants(page, compte);
  await expect(page).toHaveURL(/\/mfa\/configuration/);
  await page.getByRole("button", { name: "Configurer l'authentification multifacteur" }).click();
  const cle = await page.locator('[data-slot="cle-manuelle"]').innerText();
  await page.getByLabel("Code à 6 chiffres").fill(codeUnique(cle, Date.now()));
  await page.getByRole("button", { name: "Activer l'authentification multifacteur" }).click();
  await expect(page.getByRole("list", { name: "Codes de secours" })).toBeVisible();
  await page.getByRole("button", { name: /^J'ai enregistré mes codes/ }).click();
  await expect(page).not.toHaveURL(/\/mfa\//);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  return cle;
}

const FACTURATION = "/plateforme/factures";

test("la plateforme exige un second facteur, puis s'ouvre", async ({ page }) => {
  test.setTimeout(300_000);
  const cle = await activerSecondFacteur(page, "superadmin");

  const pages = PAGES_EXISTANTES.filter(
    (chemin) => /^\/plateforme[^[]*$/.test(chemin) && chemin !== FACTURATION,
  );
  expect(pages.length).toBeGreaterThan(4);
  expect(await auditer(page, pages)).toEqual([]);

  // Reconnexion : le mot de passe seul ne suffit plus, un code faux non plus.
  await page.getByRole("button", { name: /^Compte de/ }).click();
  await page.getByRole("menuitem", { name: "Se déconnecter" }).click();
  await expect(page).toHaveURL(/\/connexion$/);
  await saisirIdentifiants(page, "superadmin");
  await expect(page).toHaveURL(/\/connexion\/mfa/);
  const code = page.getByLabel("Code à 6 chiffres");
  const verifier = page.getByRole("button", { name: "Vérifier", exact: true });
  await code.fill("000000");
  await verifier.click();
  await expect(page.getByText("Code de vérification invalide ou expiré.")).toBeVisible();
  // Un code ne sert qu'une fois : on prend celui de la fenêtre suivante.
  await code.fill(codeUnique(cle, Date.now() + 30_000));
  await verifier.click();
  await expect(page).not.toHaveURL(/\/connexion/);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
});

test("la facturation de la plateforme n'ouvre qu'au super-comptable", async ({ page }) => {
  test.setTimeout(120_000);
  await activerSecondFacteur(page, "supercomptable");
  expect(await auditer(page, [FACTURATION])).toEqual([]);
  await page.goto("/plateforme/plans");
  await expect(page.getByText("Vous n'avez pas accès à cette page")).toBeVisible();
});
