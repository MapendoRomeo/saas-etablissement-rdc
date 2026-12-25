/**
 * Matrice des droits, lue dans le code : rôles et permissions semés par les
 * migrations, puis droit exigé par chaque route du serveur.
 *
 *   node scripts/securite/matrice-permissions.mjs              réécrit la partie générée
 *   node scripts/securite/matrice-permissions.mjs --verifier   échoue si elle est périmée
 *   node scripts/securite/matrice-permissions.mjs --json       écrit les données brutes
 *
 * Une instruction SQL ou une route que ce script ne sait pas lire l'arrête :
 * une matrice incomplète sans le dire serait pire que pas de matrice.
 */

import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const RACINE = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const MIGRATIONS = join(RACINE, "backend", "migrations");
const CRATES = join(RACINE, "backend", "crates");
const DOCUMENT = join(RACINE, "docs", "security", "matrice-permissions.md");
const DEBUT = "<!-- GENERE : debut (scripts/securite/matrice-permissions.mjs) -->";
const FIN = "<!-- GENERE : fin -->";

function arreter(message) {
  console.error(`matrice-permissions : ${message}`);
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

function lireMigrations() {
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
function squelette(source) {
  return source.replace(
    /\/\/[^\n]*|\/\*[\s\S]*?\*\/|"(?:\\[\s\S]|[^"\\])*"|'(?:\\.|[^'\\\n])'/g,
    (texte) => texte.replace(/[^\n]/g, " "),
  );
}

function finDuBloc(os, ouverture, ouvrant, fermant) {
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
  return { nom, chemin, fonctions, constantes, imports };
}

function deplier(texte) {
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
function lireCrate(nom) {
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

function trouver(crates, crate, module, reference) {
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
      if (/\bvalider_bearer\s*\(/.test(corps.os)) constat.session = true;
      if (/\b(exiger_confirmation|valider_jeton_step_up)\s*\(/.test(corps.os)) {
        constat.confirmation = true;
      }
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
  constat.consultees = lues;
  constat.fichier = relative(RACINE, lieu.chemin).replaceAll("\\", "/");
  constat.ligne = lieu.fonctions.get(fonction).ligne;
  return constat;
}

function lireCode(permissions) {
  const noms = readdirSync(CRATES).filter((nom) => nom === "socle" || nom.startsWith("module-"));
  const crates = new Map(noms.map((nom) => [nom, lireCrate(nom)]));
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

// ------------------------------------------------------------------- rendu

const LECTURES = /\.(read|export)$/;

const DOMAINES = [
  ["Établissement", /^tenant\./],
  ["Structure scolaire", /^academic\./],
  ["Comptes et rôles", /^(user|role)\./],
  ["Élèves et familles", /^(student|enrollment|parent)\./],
  ["Personnel", /^(employee|contract|teacher|assignment)\./],
  ["Présences", /^attendance\./],
  ["Évaluations et bulletins", /^(exam|grade|reportcard)\./],
  ["Emploi du temps", /^timetable\./],
  ["Finances", /^(fee|invoice|payment|expense|exchange_rate)\./],
  ["Paie", /^(payroll|salary)\./],
  ["Bibliothèque", /^(library|loan)\./],
  ["Documents, notifications, rapports, journal", /^(document|notification|report|audit)\./],
];

const ABREGES = {
  PROMOTEUR: "PRO",
  DIRECTEUR: "DIR",
  PREFET_ETUDES: "PRE",
  DIRECTEUR_ETUDES: "DE",
  DIRECTEUR_DISCIPLINES: "DD",
  SURVEILLANT: "SUR",
  COMPTABLE: "COM",
  BIBLIOTHECAIRE: "BIB",
  ENSEIGNANT: "ENS",
  PARENT: "PAR",
  ELEVE: "ELE",
  PERSONNEL: "PER",
};

const code = (valeur) => `\`${valeur}\``;
const tableau = (entete, corps) =>
  [
    `| ${entete.join(" | ")} |`,
    `|${entete.map((_, i) => (i === 0 ? "---" : ":--")).join("|")}|`,
    ...corps.map((ligne) => `| ${ligne.join(" | ")} |`),
  ].join("\n");

/** Ce qu'une route demande, en une ligne. */
function exigence(route) {
  const codes = (liste) => [...liste].map(code);
  if (route.membre) {
    const cas = codes([...route.exigees, ...route.ajoutees]);
    return cas.length > 0 ? `membre actif ; selon le cas ${cas.join(", ")}` : "membre actif";
  }
  if (route.exigees.size === 0) return route.session ? "session" : "aucune session";
  const cas = codes(route.ajoutees);
  return codes(route.exigees).join(" ou ") + (cas.length > 0 ? ` ; selon le cas ${cas.join(", ")}` : "");
}

/** Rôles d'établissement qui passent le contrôle de permission d'une route. */
function rolesAdmis(route, roles) {
  if (route.membre) return "tout membre";
  if (route.exigees.size === 0) return "";
  const admis = [...roles.values()]
    .filter((role) => [...route.exigees].some((permission) => role.permissions.has(permission)))
    .map((role) => ABREGES[role.code]);
  return admis.join(" ") || "plateforme";
}

function rendre({ permissions, roles, rolesPlateforme }, routes) {
  const locales = [...permissions.values()].filter((p) => !p.globale);
  const codes = [...roles.keys()];
  if (codes.some((role) => !ABREGES[role])) arreter("un rôle système n'a pas d'abréviation.");
  const parDomaine = DOMAINES.map(([titre, motif]) => [titre, locales.filter((p) => motif.test(p.code))]);
  const classees = parDomaine.flatMap(([, liste]) => liste);
  if (classees.length !== locales.length) arreter("une permission n'appartient à aucun domaine.");

  const parties = [DEBUT, ""];
  parties.push(
    `${permissions.size} permissions (${locales.length} d'établissement, ${permissions.size - locales.length} de plateforme), ` +
      `${roles.size} rôles d'établissement, ${rolesPlateforme.size} rôles de plateforme, ${routes.length} routes.`,
    "",
    "### Rôles système",
    "",
    tableau(
      ["Abrégé", "Rôle", "Lit", "Écrit", "Secondaire seulement"],
      [...roles.values()].map((role) => {
        const lues = [...role.permissions].filter((p) => LECTURES.test(p)).length;
        return [
          ABREGES[role.code],
          `${role.libelle} (${code(role.code)})`,
          String(lues),
          String(role.permissions.size - lues),
          role.secondaire ? "oui" : "",
        ];
      }),
    ),
    "",
    "« Lit » et « Écrit » comptent les permissions. Le périmètre (ses classes, ses enfants) réduit encore ce que chacun voit : § 3.",
    "",
    "### Permission par permission",
    "",
  );
  for (const [titre, liste] of parDomaine) {
    parties.push(
      `**${titre}**`,
      "",
      tableau(
        ["Permission", ...codes.map((role) => ABREGES[role])],
        liste.map((permission) => [
          code(permission.code),
          ...codes.map((role) => (roles.get(role).permissions.has(permission.code) ? "x" : "")),
        ]),
      ),
      "",
    );
  }
  parties.push(
    "### Plateforme",
    "",
    tableau(
      ["Permission", ...rolesPlateforme.keys()],
      [...permissions.values()]
        .filter((p) => p.globale)
        .map((p) => [code(p.code), ...[...rolesPlateforme.values()].map((r) => (r.permissions.has(p.code) ? "x" : ""))]),
    ),
    "",
    "### Ce que chaque route exige",
    "",
    "« Partout » : un rôle limité à certaines classes est refusé. « Périmètre » : la route filtre aussi par classe, cours, élève ou propriétaire. « Confirmation » : mot de passe ou second facteur saisi depuis moins de cinq minutes.",
    "",
  );
  const groupes = new Map();
  for (const route of routes) {
    const cle = route.crate;
    if (!groupes.has(cle)) groupes.set(cle, []);
    groupes.get(cle).push(route);
  }
  for (const [crate, liste] of groupes) {
    parties.push(
      `**${crate}**`,
      "",
      tableau(
        ["Route", "Exigé", "Contrôles", "Rôles système admis"],
        liste.map((route) => [
          `${route.methode} ${code(route.chemin)}`,
          exigence(route),
          [
            route.partout && "partout",
            route.perimetre && "périmètre",
            route.confirmation && "confirmation",
          ]
            .filter(Boolean)
            .join(", "),
          rolesAdmis(route, roles),
        ]),
      ),
      "",
    );
  }
  const exigees = new Set(routes.flatMap((route) => [...route.exigees, ...route.consultees]));
  const muettes = [...permissions.values()].filter((p) => !exigees.has(p.code)).map((p) => code(p.code));
  parties.push(
    "### Permissions qu'aucune route ne lit",
    "",
    muettes.length > 0 ? muettes.join(", ") : "Aucune.",
    "",
    FIN,
  );
  return parties.join("\n");
}

const donnees = lireMigrations();
const routes = lireCode(donnees.permissions);

if (process.argv.includes("--json")) {
  const plat = (role) => ({ ...role, permissions: [...role.permissions] });
  process.stdout.write(
    `${JSON.stringify(
      {
        roles: [...donnees.roles.values()].map(plat),
        plateforme: [...donnees.rolesPlateforme.values()].map(plat),
        routes: routes.map((r) => ({ ...r, exigees: [...r.exigees], ajoutees: [...r.ajoutees], consultees: [...r.consultees] })),
      },
      null,
      1,
    )}\n`,
  );
} else {
  const genere = rendre(donnees, routes);
  let actuel;
  try {
    actuel = readFileSync(DOCUMENT, "utf8").replaceAll("\r\n", "\n");
  } catch {
    actuel = `# Matrice des permissions\n\n${DEBUT}\n${FIN}\n`;
  }
  const [debut, fin] = [actuel.indexOf(DEBUT), actuel.indexOf(FIN)];
  if (debut === -1 || fin === -1) arreter("les repères de la partie générée ont disparu du document.");
  const nouveau = actuel.slice(0, debut) + genere + actuel.slice(fin + FIN.length);
  if (nouveau === actuel) {
    console.log("matrice-permissions : à jour.");
  } else if (process.argv.includes("--verifier")) {
    arreter("la matrice est périmée. Relancez le script sans --verifier et relisez l'écart.");
  } else {
    writeFileSync(DOCUMENT, nouveau);
    console.log("matrice-permissions : document réécrit.");
  }
}
