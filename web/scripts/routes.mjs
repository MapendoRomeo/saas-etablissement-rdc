/**
 * Recense les pages connectées (`src/app/(app)/**\/page.tsx`) dans
 * `src/lib/navigation/pages.gen.ts`, afin que la navigation n'affiche que des
 * écrans qui existent. Lancé avant `dev`, `build` et `test` ; `--veille` le
 * relance à chaque ajout de page pendant le développement.
 */

import { readdirSync, readFileSync, watch, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const racine = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const dossier = path.join(racine, "src", "app", "(app)");
const cible = path.join(racine, "src", "lib", "navigation", "pages.gen.ts");

export function recenserPages(depuis = dossier, prefixe = "") {
  const pages = [];
  for (const entree of readdirSync(depuis, { withFileTypes: true })) {
    if (entree.isDirectory()) {
      if (entree.name.startsWith("_")) continue;
      const segment = /^\(.*\)$/.test(entree.name) ? "" : `/${entree.name}`;
      pages.push(
        ...recenserPages(path.join(depuis, entree.name), prefixe + segment),
      );
    } else if (/^page\.(tsx|ts|jsx|js|mdx)$/.test(entree.name)) {
      pages.push(prefixe || "/");
    }
  }
  return pages.sort();
}

export function contenuGenere(pages) {
  const lignes = pages.map((page) => `  ${JSON.stringify(page)},`).join("\n");
  return `// Fichier généré par scripts/routes.mjs (npm run routes) : ne pas modifier.\n\nexport const PAGES_EXISTANTES: readonly string[] = [\n${lignes}\n];\n`;
}

function ecrire() {
  const contenu = contenuGenere(recenserPages());
  let actuel = "";
  try {
    actuel = readFileSync(cible, "utf8");
  } catch {
    // Première génération.
  }
  if (actuel === contenu) return false;
  writeFileSync(cible, contenu, "utf8");
  return true;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  ecrire();
  if (process.argv.includes("--veille")) {
    let minuterie;
    watch(dossier, { recursive: true }, () => {
      clearTimeout(minuterie);
      minuterie = setTimeout(() => {
        try {
          if (ecrire()) console.log("[routes] navigation mise à jour");
        } catch (erreur) {
          console.error("[routes]", erreur);
        }
      }, 300);
    });
  }
}
