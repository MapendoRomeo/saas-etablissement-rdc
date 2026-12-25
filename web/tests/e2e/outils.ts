import { createHmac } from "node:crypto";
import { readFileSync } from "node:fs";
import { expect, test as base, type Page } from "@playwright/test";

/** Comptes de l'école de démonstration (`scripts/db/jeu-demo.sql`). */
export type Compte =
  | "admin"
  | "directeur"
  | "prefet"
  | "comptable"
  | "surveillant"
  | "enseignant"
  | "parent"
  | "eleve"
  | "superadmin"
  | "supercomptable";

/** Ceux qui entrent avec leur seul mot de passe ; `admin` possède l'école. */
export type CompteEcole = Exclude<Compte, "admin" | "superadmin" | "supercomptable">;

export function motDePasse(): string {
  const valeur = process.env.E2E_MOT_DE_PASSE;
  if (!valeur) {
    throw new Error("Lancez les parcours par scripts/e2e/pile.sh, qui prépare la base et les comptes.");
  }
  return valeur;
}

/** Adresse et mot de passe, sur la page de connexion déjà ouverte. */
export async function saisirIdentifiants(page: Page, compte: Compte): Promise<void> {
  await page.getByLabel("Adresse e-mail").fill(`${compte}@demo.rdc`);
  await page.getByLabel("Mot de passe", { exact: true }).fill(motDePasse());
  await page.getByRole("button", { name: "Se connecter" }).click();
}

export async function seConnecter(
  page: Page,
  compte: CompteEcole,
  /** `depuisIci` : la page de connexion est déjà ouverte par une redirection. */
  { depuisIci = false }: { depuisIci?: boolean } = {},
): Promise<void> {
  if (!depuisIci) await page.goto("/connexion");
  await saisirIdentifiants(page, compte);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(page).not.toHaveURL(/connexion|mfa/);
}

/** Code à usage unique d'une clé en base 32 (RFC 6238), comme le fait un téléphone. */
export function codeUnique(cle: string, instant: number): string {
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
export async function activerSecondFacteur(page: Page, compte: Compte): Promise<string> {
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

const AXE = readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");

type Manquement = { id: string; impact: string | null; aide: string; cibles: string[] };

/**
 * Manquements WCAG 2.1 A et AA relevés par axe sur la page affichée ; `regles`
 * limite la lecture à quelques règles.
 */
export async function manquements(page: Page, regles?: string[]): Promise<Manquement[]> {
  await page.evaluate(AXE);
  return page.evaluate(async (regles) => {
    const { axe } = window as unknown as {
      axe: {
        run(
          racine: Document,
          options: object,
        ): Promise<{ violations: { id: string; impact: string | null; help: string; nodes: { target: string[]; html: string }[] }[] }>;
      };
    };
    const { violations } = await axe.run(document, {
      runOnly: regles
        ? { type: "rule", values: regles }
        : { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] },
    });
    return violations.map(({ id, impact, help, nodes }) => ({
      id,
      impact,
      aide: help,
      cibles: nodes.slice(0, 8).map((noeud) => `${noeud.target.join(" ")} ${noeud.html.slice(0, 160)}`),
    }));
  }, regles);
}

/** Manquements de plusieurs pages, en clair puis en sombre, une ligne chacun. */
export async function auditer(page: Page, chemins: readonly string[]): Promise<string[]> {
  const releves: string[] = [];
  for (const chemin of chemins) {
    await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
    await page.goto(chemin);
    await expect(page.getByRole("heading", { level: 1 }), chemin).toBeVisible();
    await page.waitForLoadState("networkidle");
    // La page demandée, pas celle de connexion ni un refus d'accès.
    expect(new URL(page.url()).pathname, chemin).toBe(chemin.split("?")[0]);
    if (await page.getByText("Vous n'avez pas accès à cette page").isVisible()) {
      releves.push(`${chemin} : page refusée à ce compte, à confier à un autre`);
      continue;
    }
    for (const colorScheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      // Les nouvelles couleurs sont peintes avant d'être mesurées.
      await page.evaluate(
        () => new Promise((suite) => requestAnimationFrame(() => requestAnimationFrame(suite))),
      );
      // En sombre, seules les couleurs changent.
      const relus = await manquements(page, colorScheme === "dark" ? ["color-contrast"] : undefined);
      releves.push(
        ...relus.map((m) => `${chemin} (${colorScheme}) ${m.id} : ${m.aide} → ${m.cibles.join(" | ")}`),
      );
    }
  }
  return releves;
}

/** Échoue si la page a écrit une erreur pendant le parcours. */
export const test = base.extend<{ sansErreur: void }>({
  sansErreur: [
    async ({ page }, use) => {
      const erreurs: string[] = [];
      page.on("pageerror", (erreur) => erreurs.push(erreur.message));
      await use();
      expect(erreurs, "erreurs JavaScript de la page").toEqual([]);
    },
    { auto: true },
  ],
});

export { expect };
