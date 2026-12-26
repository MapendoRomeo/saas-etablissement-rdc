/**
 * Lecture du serveur dans son code : rôles et permissions semés par les
 * migrations, puis routes, droits et contrôles de chaque crate. La matrice des
 * droits et la documentation de l'API partent toutes deux d'ici.
 *
 * Une instruction SQL ou une route que cette lecture ne comprend pas l'arrête :
 * un document incomplet sans le dire serait pire que pas de document.
 */

import { readFileSync, readdirSync } from "node:fs";
import { basename, dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

export const RACINE = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const MIGRATIONS = join(RACINE, "backend", "migrations");
const CRATES = join(RACINE, "backend", "crates");

export function arreter(message) {
  console.error(`${basename(process.argv[1], ".mjs")} : ${message}`);
  process.exit(1);
}

// ---------------------------------------------------------------- migrations

/** Instructions SQL d'un fichier, sans commentaires. */
function instructions(sql) {
  const propre = sql.replace(/--[^\n]*/g, "");
  const resultat = [];
  let courante = "";
  let i = 0;
  while (i < propre.length) {
    const reste = propre.slice(i);
    const dollar = /^\$[a-z_]*\$/i.exec(reste)?.[0];
    if (dollar) {
      const fin = propre.indexOf(dollar, i + dollar.length);
      if (fin === -1) break;
      courante += propre.slice(i, fin + dollar.length);
      i = fin + dollar.length;
    } else if (propre[i] === "'") {
      let fin = i + 1;
      while (fin < propre.length && (propre[fin] !== "'" || propre[fin + 1] === "'")) {
        fin += propre[fin] === "'" ? 2 : 1;
      }
      courante += propre.slice(i, fin + 1);
      i = fin + 1;
    } else if (propre[i] === ";") {
      resultat.push(courante.trim());
      courante = "";
      i += 1;
    } else {
      courante += propre[i];
      i += 1;
    }
  }
  return resultat;
}

const chaines = (texte) =>
  [...texte.matchAll(/'((?:[^']|'')*)'/g)].map(([, valeur]) => valeur.replaceAll("''", "'"));

/** Lignes `(…), (…)` d'une liste VALUES. */
function lignes(texte) {
  const trouvees = [];
  let profondeur = 0;
  let depart = 0;
  let dansTexte = false;
  for (let i = 0; i < texte.length; i += 1) {
    if (texte[i] === "'") dansTexte = !dansTexte;
    if (dansTexte) continue;
    if (texte[i] === "(") {
      if (profondeur === 0) depart = i + 1;
      profondeur += 1;
    } else if (texte[i] === ")") {
      profondeur -= 1;
      if (profondeur === 0) trouvees.push(texte.slice(depart, i));
      if (profondeur < 0) break;
    }
  }
  return trouvees;
}

export function lireMigrations() {
  const permissions = new Map();
  const roles = new Map();
  const rolesPlateforme = new Map();
  const suivies =
    /\b(permissions|system_roles|system_role_permissions|saas_roles|saas_role_permissions)\b/;
  for (const nom of readdirSync(MIGRATIONS).filter((n) => n.endsWith(".sql")).sort()) {
    for (const instruction of instructions(readFileSync(join(MIGRATIONS, nom), "utf8"))) {
      const ecriture = /^\s*(insert\s+into|update|delete\s+from)\s+(?:public\.)?(\w+)/i.exec(
        instruction,
      );
      if (!ecriture || !suivies.test(ecriture[2])) continue;
      const [, verbe, table] = ecriture;
      const inconnue = () => arreter(`${nom} : instruction non prise en charge sur ${table}.`);
      // Un droit retiré à un rôle : `WHERE role_code = '…' AND permission_code IN ('…')`.
      const retrait =
        /^\s*delete\s+from\s+\w+\s+where\s+role_code\s*=\s*'(\w+)'\s+and\s+permission_code\s+in\s*\(([^)]*)\)\s*$/i.exec(
          instruction,
        );
      if (retrait && /_role_permissions$/.test(table)) {
        const role = (table === "system_role_permissions" ? roles : rolesPlateforme).get(retrait[1]);
        for (const permission of chaines(retrait[2])) {
          if (!role?.permissions.delete(permission)) {
            arreter(`${nom} : ${retrait[1]} n'avait pas ${permission}.`);
          }
        }
        continue;
      }
      if (!/^insert/i.test(verbe)) inconnue();
      const valeurs = instruction.slice(instruction.search(/\bvalues\b/i) + 6);
      if (table === "permissions") {
        for (const ligne of lignes(valeurs)) {
          const [code, description] = chaines(ligne);
          permissions.set(code, { code, description, globale: code.startsWith("saas.") });
        }
      } else if (table === "system_roles" || table === "saas_roles") {
        for (const ligne of lignes(valeurs)) {
          const [code, libelle, description] = chaines(ligne);
          const secondaire = /,\s*true\s*$/i.test(ligne);
          (table === "system_roles" ? roles : rolesPlateforme).set(code, {
            code,
            libelle,
            description,
            secondaire,
            permissions: new Set(),
          });
        }
      } else {
        const cible = table === "system_role_permissions" ? roles : rolesPlateforme;
        const tout = /^insert\s+into\s+\w+\s*\([^)]*\)\s*select\s+'(\w+)'\s*,\s*p\.code\s+from\s+permissions\s+p\s+where\s+not\s+p\.is_global\s*$/i.exec(
          instruction,
        );
        if (tout) {
          for (const { code, globale } of permissions.values()) {
            if (!globale) cible.get(tout[1]).permissions.add(code);
          }
        } else if (/\)\s*values\b/i.test(instruction)) {
          for (const ligne of lignes(valeurs)) {
            const [role, permission] = chaines(ligne);
            if (!cible.has(role) || !permissions.has(permission)) {
              arreter(`${nom} : ${role} / ${permission} inconnu.`);
            }
            cible.get(role).permissions.add(permission);
          }
        } else inconnue();
      }
    }
  }
  return { permissions, roles, rolesPlateforme };
}

// --------------------------------------------------------------------- code

function fichiersRust(dossier) {
  return readdirSync(dossier, { withFileTypes: true, recursive: true })
    .filter((entree) => entree.isFile() && entree.name.endsWith(".rs"))
    .filter((entree) => !/_tests?\.rs$|^banc\.rs$|^test_support\.rs$/.test(entree.name))
    .map((entree) => join(entree.parentPath ?? entree.path, entree.name))
    .sort();
}

/** Remplace commentaires et contenu des chaînes par des espaces, à longueur égale. */
export function squelette(source) {
  return source.replace(
    /\/\/[^\n]*|\/\*[\s\S]*?\*\/|"(?:\\[\s\S]|[^"\\])*"|'(?:\\.|[^'\\\n])'/g,
    (texte) => texte.replace(/[^\n]/g, " "),
  );
}

export function finDuBloc(os, ouverture, ouvrant, fermant) {
  let profondeur = 0;
  for (let i = ouverture; i < os.length; i += 1) {
    if (os[i] === ouvrant) profondeur += 1;
    if (os[i] === fermant) {
      profondeur -= 1;
      if (profondeur === 0) return i;
    }
  }
  return os.length;
}

/** Module Rust : fonctions (corps), constantes de permission et imports. */
function lireModule(chemin, base) {
  const source = readFileSync(chemin, "utf8");
  const os = squelette(source);
  const nom = relative(base, chemin)
    .replaceAll("\\", "/")
    .replace(/(\/mod)?\.rs$/, "")
    .replaceAll("/", "::");
  const fonctions = new Map();
  for (const trouvee of os.matchAll(/\bfn\s+(\w+)\s*(?:<[^{;]*?>)?\s*\(/g)) {
    const parametres = finDuBloc(os, trouvee.index + trouvee[0].length - 1, "(", ")");
    const accolade = os.indexOf("{", parametres);
    const pointVirgule = os.indexOf(";", parametres);
    if (accolade === -1 || (pointVirgule !== -1 && pointVirgule < accolade)) continue;
    const fin = finDuBloc(os, accolade, "{", "}");
    const ligne = source.slice(0, trouvee.index).split("\n").length;
    // Les méthodes homonymes d'un même fichier sont lues ensemble.
    const connue = fonctions.get(trouvee[1]);
    fonctions.set(trouvee[1], {
      ligne: connue?.ligne ?? ligne,
      source: `${connue?.source ?? ""}${source.slice(accolade, fin)}`,
      os: `${connue?.os ?? ""}${os.slice(accolade, fin)}`,
      acteur: /\b(?:Acteur|Sortant)\b/.test(os.slice(trouvee.index, parametres)),
      sortant: /\bSortant\b/.test(os.slice(trouvee.index, parametres)),
    });
  }
  const constantes = new Map();
  for (const [, constante, valeur] of source.matchAll(
    /\bconst\s+([A-Z][A-Z0-9_]*)\s*:[^=;]*(?:;\s*\d+\s*\][^=;]*)?=\s*([^;]*);/g,
  )) {
    constantes.set(constante, valeur);
  }
  const imports = new Map();
  for (const [, chemins] of os.matchAll(/\buse\s+((?:crate|super|socle)::[^;]+);/g)) {
    deplier(chemins.replace(/\s+/g, "")).forEach((complet) => {
      const segments = complet.split("::");
      const [origine, alias] = segments.at(-1).split(/\bas\b/);
      imports.set(alias ?? origine, [...segments.slice(0, -1), origine]);
    });
  }
  return { nom, chemin, source, os, fonctions, constantes, imports };
}

export function deplier(texte) {
  const accolade = texte.indexOf("{");
  if (accolade === -1) return [texte];
  const prefixe = texte.slice(0, accolade);
  const interieur = texte.slice(accolade + 1, texte.lastIndexOf("}"));
  const morceaux = [];
  let profondeur = 0;
  let courant = "";
  for (const c of `${interieur},`) {
    if (c === "," && profondeur === 0) {
      if (courant) morceaux.push(courant);
      courant = "";
      continue;
    }
    if (c === "{") profondeur += 1;
    if (c === "}") profondeur -= 1;
    courant += c;
  }
  return morceaux.flatMap((morceau) => deplier(prefixe + morceau));
}

/** Un crate : ses modules et ses routes. */
export function lireCrate(nom) {
  const base = join(CRATES, nom, "src");
  const modules = new Map(
    fichiersRust(base).map((chemin) => [
      relative(base, chemin).replaceAll("\\", "/").replace(/(\/mod)?\.rs$/, "").replaceAll("/", "::"),
      lireModule(chemin, base),
    ]),
  );
  const lib = readFileSync(join(base, "lib.rs"), "utf8");
  const os = squelette(lib);
  const routes = [];
  for (const appel of os.matchAll(/\.route\s*\(/g)) {
    const ouverture = appel.index + appel[0].length - 1;
    const fin = finDuBloc(os, ouverture, "(", ")");
    const texte = lib.slice(ouverture + 1, fin);
    const chemin = /^\s*"([^"]+)"/.exec(texte)?.[1];
    if (!chemin) continue;
    const verbes = [...texte.matchAll(/\b(get|post|put|delete|patch)\s*\(\s*([\w:]+)\s*\)/g)];
    if (verbes.length === 0) arreter(`${nom} : route ${chemin} illisible.`);
    for (const [, verbe, gestionnaire] of verbes) {
      routes.push({ methode: verbe.toUpperCase(), chemin, gestionnaire, crate: nom });
    }
  }
  return { nom, modules, routes };
}

/** Appels qui ouvrent l'accès : le premier rencontré dit ce que la route exige. */
const OUVERTURES =
  /\b(ouvrir_etablissement|ouvrir_avec_une|ouvrir_pour|ouvrir|exiger_permission_globale|exiger_permission_partout|exiger_permission|acteur_detient_partout|acteur_detient)\s*\(/g;
/** Contrôles ajoutés ensuite, souvent sous condition. */
const AJOUTS = /\b(exiger_partout|exiger)\s*\(/g;

export function trouver(crates, crate, module, reference) {
  const segments = reference.split("::").filter((s) => !["self", "Self"].includes(s));
  const chercher = (proprietaire, morceaux) => {
    const fonction = morceaux.at(-1);
    const prefixe = morceaux.slice(0, -1).filter((s) => s !== "crate");
    for (let coupe = prefixe.length; coupe >= 0; coupe -= 1) {
      const nom = prefixe.slice(0, coupe).join("::");
      const candidat = proprietaire.modules.get(nom || module.nom);
      if (candidat?.fonctions.has(fonction)) return [proprietaire, candidat, fonction];
    }
    return null;
  };
  if (segments.length === 1) {
    if (module.fonctions.has(segments[0])) return [crate, module, segments[0]];
    const importe = module.imports.get(segments[0]);
    if (!importe) return null;
    if (importe[0] === "socle") return chercher(crates.get("socle"), importe.slice(1));
    if (importe[0] === "super") {
      const parent = module.nom.split("::").slice(0, -1);
      return chercher(crate, [...parent, ...importe.slice(1)]);
    }
    return chercher(crate, importe);
  }
  if (segments[0] === "socle") return chercher(crates.get("socle"), segments.slice(1));
  const importe = module.imports.get(segments[0]);
  if (importe?.[0] === "socle") {
    return chercher(crates.get("socle"), [...importe.slice(1), ...segments.slice(1)]);
  }
  return chercher(crate, segments);
}

/** Permissions citées dans des arguments : textes et constantes. */
function citees(crates, crate, module, source, permissions, vues = new Set()) {
  const trouvees = new Set(
    [...source.matchAll(/"([a-z_]+(?:\.[a-z_]+)+)"/g)].map(([, code]) => code).filter((code) => permissions.has(code)),
  );
  for (const [, constante] of source.matchAll(/\b([A-Z][A-Z0-9_]{2,})\b/g)) {
    if (vues.has(constante)) continue;
    vues.add(constante);
    const importe = module.imports.get(constante);
    const lieu = importe && importe[0] !== "socle"
      ? crate.modules.get(importe.slice(0, -1).filter((s) => s !== "crate" && s !== "super").join("::"))
      : importe
        ? crates.get("socle").modules.get(importe.slice(1, -1).join("::"))
        : module;
    const valeur = lieu?.constantes.get(constante) ?? module.constantes.get(constante);
    if (valeur) {
      citees(crates, crate, lieu ?? module, valeur, permissions, vues).forEach((p) => trouvees.add(p));
    }
  }
  return trouvees;
}

/**
 * `transition.permission()` : seules comptent les branches de la variante que
 * le gestionnaire passe (`Sortie::Transfert`), sinon toutes.
 */
function branches(source, variantes) {
  const retenues = [...source.matchAll(/([^{},]*?)=>\s*([^,}]*)/g)]
    .filter(([, motif]) => variantes.some((v) => new RegExp(`::${v}\\b`).test(motif)))
    .map(([, , valeur]) => valeur);
  return retenues.length > 0 ? retenues.join(" ") : source;
}

/**
 * Suit les appels du gestionnaire dans son crate et dans le socle. L'ouverture
 * retenue est la plus proche du gestionnaire ; plus bas, un appel sert à
 * présenter la réponse et non à décider de l'accès.
 */
function analyser(crates, crate, module, reference, permissions) {
  const constat = {
    exigees: new Set(),
    ajoutees: new Set(),
    partout: false,
    membre: false,
    session: false,
    confirmation: false,
    perimetre: false,
  };
  const premiere = trouver(crates, crate, module, reference);
  if (!premiere) arreter(`gestionnaire ${reference} introuvable dans ${crate.nom}.`);
  const variantes = [
    ...premiere[1].fonctions.get(premiere[2]).os.matchAll(/\b[A-Z]\w+::([A-Z]\w+)/g),
  ].map(([, variante]) => variante);
  const lues = new Set();
  const visitees = new Set();
  const file = [[crate, module, reference, 0]];
  let rang = Number.POSITIVE_INFINITY;
  let rangMembre = Number.POSITIVE_INFINITY;
  while (file.length > 0) {
    const [ici, depuis, nom, profondeur] = file.shift();
    const cible = trouver(crates, ici, depuis, nom);
    if (!cible) continue;
    const [proprietaire, lieu, fonction] = cible;
    const cle = `${proprietaire.nom}/${lieu.nom}/${fonction}`;
    if (visitees.has(cle)) continue;
    visitees.add(cle);
    const corps = lieu.fonctions.get(fonction);
    const codes = (appel) => {
      const ouverture = corps.os.indexOf("(", appel.index);
      const parametres = corps.source.slice(ouverture + 1, finDuBloc(corps.os, ouverture, "(", ")"));
      const methodes = [...parametres.matchAll(/\.(\w+)\(\)/g)]
        .map(([, methode]) => branches(lieu.fonctions.get(methode)?.source ?? "", variantes))
        .join(" ");
      return citees(crates, proprietaire, lieu, `${parametres} ${methodes}`, permissions);
    };
    if (profondeur <= rang) {
      const retenir = (trouvees) => {
        if (trouvees.size > 0) rang = profondeur;
        trouvees.forEach((code) => constat.exigees.add(code));
        return trouvees.size > 0;
      };
      for (const appel of corps.os.matchAll(OUVERTURES)) {
        if (retenir(codes(appel)) && /etablissement|partout/.test(appel[1])) constat.partout = true;
      }
      // Comparaison directe avec les permissions chargées de l'acteur.
      for (const [, constante] of corps.os.matchAll(/==\s*(PERMISSION_\w+)/g)) {
        retenir(citees(crates, proprietaire, lieu, constante, permissions));
      }
    }
    if (profondeur <= 1) {
      for (const appel of corps.os.matchAll(AJOUTS)) {
        codes(appel).forEach((code) => constat.ajoutees.add(code));
      }
      if (/\bouvrir_membre\s*\(/.test(corps.os)) rangMembre = Math.min(rangMembre, profondeur);
      // Les extracteurs `Acteur` et `Sortant` refusent toute requête anonyme, avant le gestionnaire.
      if (/\bvalider_bearer\s*\(/.test(corps.os) || (profondeur === 0 && corps.acteur)) constat.session = true;
    }
    // Une invitation la demande trois appels plus bas, une fois ses rôles lus.
    if (profondeur <= 3 && /\b(exiger_confirmation|valider_jeton_step_up)\s*\(/.test(corps.os)) {
      constat.confirmation = true;
    }
    if (
      /\b(perimetre|couvre_eleve|couvre_classe|couvre_cours|Acces::charger|Droits::charger|acces::exiger|acces::dossiers)\s*\(/.test(
        corps.os,
      )
    ) {
      constat.perimetre = true;
    }
    citees(crates, proprietaire, lieu, corps.source, permissions).forEach((code) => lues.add(code));
    if (profondeur >= 4) continue;
    for (const [, suivante] of corps.os.matchAll(/\b((?:\w+::)*[a-z_]\w*)\s*(?:::<[^>]*>)?\s*\(/g)) {
      file.push([proprietaire, lieu, suivante, profondeur + 1]);
    }
    for (const [, methode] of corps.os.matchAll(/\.\s*(\w+)\s*\(/g)) {
      if (lieu.fonctions.has(methode)) file.push([proprietaire, lieu, methode, profondeur + 1]);
    }
  }
  constat.membre = rangMembre <= rang && rangMembre !== Number.POSITIVE_INFINITY;
  constat.exigees.forEach((code) => constat.ajoutees.delete(code));
  const [, lieu, fonction] = premiere;
  constat.sortant = lieu.fonctions.get(fonction).sortant === true;
  constat.consultees = lues;
  constat.fichier = relative(RACINE, lieu.chemin).replaceAll("\\", "/");
  constat.ligne = lieu.fonctions.get(fonction).ligne;
  return constat;
}

export function lireCrates() {
  const noms = readdirSync(CRATES).filter((nom) => nom === "socle" || nom.startsWith("module-"));
  return new Map(noms.map((nom) => [nom, lireCrate(nom)]));
}

export function lireRoutes(crates, permissions) {
  const routes = [];
  for (const crate of crates.values()) {
    for (const route of crate.routes) {
      const racine = { nom: "", fonctions: new Map(), imports: new Map(), constantes: new Map() };
      const segments = route.gestionnaire.split("::");
      const module = crate.modules.get(segments.slice(0, -1).join("::")) ?? crate.modules.get("lib") ?? racine;
      routes.push({ ...route, ...analyser(crates, crate, module, segments.at(-1), permissions) });
    }
  }
  return routes.sort((a, b) => a.chemin.localeCompare(b.chemin) || a.methode.localeCompare(b.methode));
}
