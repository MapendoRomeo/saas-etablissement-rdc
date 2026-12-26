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

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { RACINE, arreter, lireCrates, lireMigrations, lireRoutes } from "../api/lecture-code.mjs";

const DOCUMENT = join(RACINE, "docs", "security", "matrice-permissions.md");
const DEBUT = "<!-- GENERE : debut (scripts/securite/matrice-permissions.mjs) -->";
const FIN = "<!-- GENERE : fin -->";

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
  if (route.sortant) return "propriétaire d'une école fermée : ticket de sortie ou session";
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
const routes = lireRoutes(lireCrates(), donnees.permissions);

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
