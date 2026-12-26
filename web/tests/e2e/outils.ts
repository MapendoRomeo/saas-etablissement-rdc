import { createHmac } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { expect, test as base, type Locator, type Page } from "@playwright/test";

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

/** Second facteur obligatoire (FR-AUTH-006) ; `admin` possède l'école. */
const AVEC_SECOND_FACTEUR: ReadonlySet<Compte> = new Set([
  "admin",
  "comptable",
  "superadmin",
  "supercomptable",
]);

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

/** Connexion complète, second facteur compris pour les comptes qui l'exigent. */
export async function seConnecter(
  page: Page,
  compte: Compte,
  /** `depuisIci` : la page de connexion est déjà ouverte par une redirection. */
  { depuisIci = false }: { depuisIci?: boolean } = {},
): Promise<void> {
  if (!depuisIci) await page.goto("/connexion");
  await saisirIdentifiants(page, compte);
  if (AVEC_SECOND_FACTEUR.has(compte)) await passerSecondFacteur(page, compte);
  await expect(page).not.toHaveURL(/connexion|mfa/);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
}

/** Aujourd'hui à Kinshasa, ou le vendredi d'avant : l'école n'a pas cours le week-end. */
export function dernierJourDeClasse(): string {
  const aujourdhui = new Intl.DateTimeFormat("en-CA", { timeZone: "Africa/Kinshasa" }).format(new Date());
  const jour = new Date(`${aujourdhui}T00:00:00Z`);
  while ([0, 6].includes(jour.getUTCDay())) jour.setUTCDate(jour.getUTCDate() - 1);
  return jour.toISOString().slice(0, 10);
}

/** Une action d'argent sensible redemande le mot de passe. */
export async function confirmerIdentite(page: Page): Promise<void> {
  const champ = page.locator("#step-up-password");
  await champ.fill(motDePasse());
  await page.getByRole("button", { name: "Confirmer", exact: true }).click();
  await expect(champ).toHaveCount(0);
}

/* Fichier jetable de `pile.sh` : un essai manqué relance Playwright, qui doit
   retrouver les clés des comptes déjà équipés. */
const FICHIER_CLES = process.env.E2E_CLES ?? "";
const FENETRE_MS = 30_000;

type SecondFacteur = { cle: string; fenetre: number };

function lireSecondsFacteurs(): Record<string, SecondFacteur | undefined> {
  return existsSync(FICHIER_CLES) ? JSON.parse(readFileSync(FICHIER_CLES, "utf8")) : {};
}

function retenir(compte: string, facteur: SecondFacteur): void {
  writeFileSync(FICHIER_CLES, JSON.stringify({ ...lireSecondsFacteurs(), [compte]: facteur }));
}

/** Clé d'un compte créé pendant le parcours, à donner à `prochainCode`. */
export function retenirCle(compte: string, cle: string): void {
  retenir(compte, { cle, fenetre: 0 });
}

/** Un code qui n'a pas encore servi, dès que le serveur l'accepte. */
export async function prochainCode(page: Page, compte: string): Promise<string> {
  const { cle, fenetre: derniere } = lireSecondsFacteurs()[compte]!;
  const fenetre = Math.max(derniere + 1, Math.floor(Date.now() / FENETRE_MS));
  const attente = (fenetre - 1) * FENETRE_MS - Date.now();
  if (attente > 0) await page.waitForTimeout(attente);
  retenir(compte, { cle, fenetre });
  return codeUnique(cle, fenetre * FENETRE_MS);
}

/** Active le second facteur à la première connexion, le présente ensuite. */
async function passerSecondFacteur(page: Page, compte: Compte): Promise<void> {
  if (lireSecondsFacteurs()[compte]) {
    await expect(page).toHaveURL(/\/connexion\/mfa/);
    await page.getByLabel("Code à 6 chiffres").fill(await prochainCode(page, compte));
    await page.getByRole("button", { name: "Vérifier", exact: true }).click();
    return;
  }
  await expect(page).toHaveURL(/\/mfa\/configuration/);
  await page.getByRole("button", { name: "Configurer l'authentification multifacteur" }).click();
  const cle = await page.locator('[data-slot="cle-manuelle"]').innerText();
  retenirCle(compte, cle);
  await page.getByLabel("Code à 6 chiffres").fill(await prochainCode(page, compte));
  await page.getByRole("button", { name: "Activer l'authentification multifacteur" }).click();
  await expect(page.getByRole("list", { name: "Codes de secours" })).toBeVisible();
  await page.getByRole("button", { name: /^J'ai enregistré mes codes/ }).click();
}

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

/** Efface le repère sans toucher au focus : un contour, ou le trait d'une option de menu. */
const SANS_REPERE = `* { outline-color: transparent !important }
  ::before { border-left-color: transparent !important }`;

/**
 * Épaisseur moyenne du repère de focus, en pixels : ce qui change à l'écran quand
 * on l'efface, à 3 pour 1 au moins sur ce qu'il recouvre, rapporté au tour de
 * l'élément. Le style calculé ne prouve rien : un contour coupé par un cadre, ou
 * posé sur un lien en ligne qui entoure un bloc, n'est jamais peint.
 */
async function lireRepere(page: Page): Promise<{ nom: string; epaisseur: number } | null> {
  const element = await page.evaluate(() => {
    const actif = document.activeElement;
    if (!actif || actif === document.body) return null;
    // Un champ masqué, ou un lien étendu à sa carte, confie son contour à un parent.
    let porteur: Element = actif;
    for (let parent = actif.parentElement; parent; parent = parent.parentElement) {
      if (getComputedStyle(parent).outlineStyle !== "none") porteur = parent;
    }
    const cadre = porteur.getBoundingClientRect();
    const x = Math.max(0, Math.floor(cadre.left));
    const y = Math.max(0, Math.floor(cadre.top));
    return {
      nom:
        (actif.getAttribute("aria-label") ?? actif.textContent?.trim() ?? "").slice(0, 80) ||
        actif.outerHTML.slice(0, 80),
      contour: getComputedStyle(porteur).outlineStyle !== "none",
      x,
      y,
      largeur: Math.min(window.innerWidth, Math.ceil(cadre.right)) - x,
      hauteur: Math.min(window.innerHeight, Math.ceil(cadre.bottom)) - y,
      ecran: { largeur: window.innerWidth, hauteur: window.innerHeight },
    };
  });
  if (!element) return null;
  const { nom, contour, x, y, largeur, hauteur, ecran } = element;
  if (largeur <= 0 || hauteur <= 0) return { nom, epaisseur: 0 };

  // Le repère déborde de l'élément : 8 px autour, sans sortir de l'écran.
  const [gauche, haut] = [Math.max(0, x - 8), Math.max(0, y - 8)];
  const clip = {
    x: gauche,
    y: haut,
    width: Math.min(ecran.largeur, x + largeur + 8) - gauche,
    height: Math.min(ecran.hauteur, y + hauteur + 8) - haut,
  };
  const photo = async () => (await page.screenshot({ clip, scale: "css" })).toString("base64");
  const avec = await photo();
  const style = await page.addStyleTag({ content: SANS_REPERE });
  const sans = await photo();
  await style.evaluate((balise) => (balise as Element).remove());

  const nets = await page.evaluate(async (photos) => {
    const [avec, sans] = await Promise.all(
      photos.map(async (photo) => {
        const octets = Uint8Array.from(atob(photo), (lettre) => lettre.charCodeAt(0));
        const image = await createImageBitmap(new Blob([octets]));
        const toile = new OffscreenCanvas(image.width, image.height).getContext("2d")!;
        toile.drawImage(image, 0, 0);
        const { data } = toile.getImageData(0, 0, image.width, image.height);
        const lineaire = (canal = 0) => {
          const part = canal / 255;
          return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
        };
        return Array.from(
          { length: data.length / 4 },
          (_, i) =>
            0.2126 * lineaire(data[i * 4]) +
            0.7152 * lineaire(data[i * 4 + 1]) +
            0.0722 * lineaire(data[i * 4 + 2]),
        );
      }),
    );
    return avec!.filter((luminance, i) => {
      const dessous = sans![i]!;
      return (Math.max(luminance, dessous) + 0.05) / (Math.min(luminance, dessous) + 0.05) >= 3;
    }).length;
  }, [avec, sans]);
  return { nom, epaisseur: nets / (contour ? 2 * (largeur + hauteur) : hauteur) };
}

/**
 * Le focus se voit : à l'écran, un repère peint et contrasté (WCAG 2.4.7 et
 * 1.4.11). Rend le nom de l'élément.
 */
export async function focusVisible(page: Page): Promise<string> {
  const repere = await lireRepere(page);
  expect(repere, "un élément a le focus").not.toBeNull();
  const { nom, epaisseur } = repere!;
  // Le contour d'un champ fait 2 px, dont un sur sa bordure, qui change aussi de
  // couleur ; des coins ronds raccourcissent le tour.
  expect(epaisseur, `épaisseur peinte du repère de focus de « ${nom} »`).toBeGreaterThan(0.85);
  return nom;
}

/** Avance à la tabulation jusqu'à `cible` ; le focus se voit à chaque arrêt. */
export async function tabulerJusqua(page: Page, cible: Locator): Promise<string[]> {
  await expect(cible).toBeVisible();
  const arrets: string[] = [];
  while (arrets.length < 60) {
    await page.keyboard.press("Tab");
    arrets.push(await focusVisible(page));
    if (await cible.evaluate((element) => element === document.activeElement)) return arrets;
  }
  throw new Error(`Jamais atteint à la tabulation. Arrêts : ${arrets.join(" | ")}`);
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
