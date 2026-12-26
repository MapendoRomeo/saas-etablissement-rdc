/**
 * Documentation OpenAPI 3.1 du serveur : routes, droits, paramètres et corps lus
 * dans le code, réponses observées pendant les tests.
 *
 *   node scripts/api/openapi.mjs --tests              rejoue tous les tests et réécrit docs/api
 *   node scripts/api/openapi.mjs --tests -- <commande>   … avec une autre commande de test
 *   node scripts/api/openapi.mjs                      réécrit docs/api sans test : les réponses connues restent
 *   node scripts/api/openapi.mjs --verifier           échoue si docs/api ne suit plus le code
 *
 * Avec `--ajouter`, les réponses des tests complètent celles du fichier au lieu
 * de les remplacer : pour les tests d'un seul module. `--releve=<dossier>` part
 * d'un relevé déjà fait (tests lancés avec OPENAPI_RELEVE=<dossier>).
 */

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import {
  COMPOSANTS_PARTAGES, composantsConnus, depuisSchema, fusionner, lireReleves, regrouper, sansIdentite, vue,
} from "./formes.mjs";
import { ETIQUETTES, description, lireContrats, resume } from "./intitules.mjs";
import { RACINE, arreter, lireCrates, lireMigrations, lireRoutes, trouver } from "./lecture-code.mjs";
import { lecteurDeSaisies, objet, parametres } from "./saisies.mjs";

const FICHIER = join(RACINE, "docs", "api", "openapi.json");
const LISEZ_MOI = join(RACINE, "docs", "api", "README.md");
const DEBUT = "<!-- GENERE : debut (scripts/api/openapi.mjs) -->";
const FIN = "<!-- GENERE : fin -->";
const METHODES = ["get", "post", "put", "patch", "delete"];

const lire = (chemin) => readFileSync(chemin, "utf8").replaceAll("\r\n", "\n");

// ------------------------------------------------------------------ erreurs

const ERREUR = { $ref: "#/components/schemas/Erreur" };
const JSON_ERREUR = { "application/json": { schema: ERREUR } };

const ERREURS = {
  400: ["RequeteIllisible", "Paramètre, en-tête ou JSON illisible"],
  401: ["NonAuthentifie", "Session absente ou expirée, ou identité à confirmer"],
  403: ["Interdit", "Droit manquant, ou module hors de l'abonnement"],
  404: ["Introuvable", "Élément absent, ou hors du périmètre de l'acteur"],
  409: ["Conflit", "Conflit : version périmée, doublon ou état incompatible"],
  410: ["LienExpire", "Lien expiré, déjà utilisé ou remplacé"],
  413: ["TropVolumineux", "Corps trop volumineux"],
  415: ["TypeRefuse", "Le corps doit être en JSON"],
  422: ["SaisieRefusee", "Saisie invalide ou règle métier non respectée"],
  429: ["TropDeDemandes", "Trop de demandes : attendre `Retry-After`"],
  500: ["ErreurInterne", "Erreur interne"],
  503: ["Indisponible", "Service momentanément indisponible"],
  504: ["DelaiDepasse", "Délai dépassé"],
};

const ATTENTE = { headers: { "Retry-After": { description: "Secondes à attendre.", schema: { type: "integer" } } } };

const REUSSITES = {
  200: "Réussite",
  201: "Créé",
  202: "Accepté : la suite se fait en arrière-plan",
  204: "Fait, sans contenu",
  304: "Inchangé : l'`ETag` reçu dans `If-None-Match` est encore le bon",
};

const PARAMETRES = {
  CleIdempotence: {
    name: "Idempotency-Key",
    in: "header",
    required: true,
    description:
      "Clé choisie par le client, une par opération voulue. Même clé et même corps : la réponse enregistrée est rejouée. Même clé et autre corps : `409 IDEMPOTENCY_KEY_REUSED`.",
    schema: { type: "string", minLength: 8, maxLength: 128 },
  },
  CleIdempotenceFacultative: {
    name: "Idempotency-Key",
    in: "header",
    description: "Facultative : protège d'un envoi répété, comme sur les routes qui l'exigent.",
    schema: { type: "string", minLength: 8, maxLength: 128 },
  },
  IdentiteConfirmee: {
    name: "X-Step-Up-Token",
    in: "header",
    description:
      "Jeton de cinq minutes remis par `POST /api/v1/auth/step-up`. Exigé quand l'action est sensible, sinon `401 STEP_UP_REQUIRED`.",
    schema: { type: "string" },
  },
  EtagConnu: {
    name: "If-None-Match",
    in: "header",
    description: "`ETag` de la dernière réponse reçue : `304` si rien n'a changé.",
    schema: { type: "string" },
  },
};

const SCHEMA_ERREUR = {
  description: "Enveloppe de toutes les erreurs. `code` est stable ; `message` s'affiche tel quel.",
  type: "object",
  properties: {
    code: { type: "string" },
    message: { type: "string" },
    details: { type: "array", items: { type: "string" }, description: "« champ : message », à rattacher au formulaire." },
    request_id: { type: "string" },
    trace_id: { type: "string" },
    data: { description: "Précisions propres au code : valeur du serveur, plafond, conflits…" },
  },
  required: ["code", "message", "details", "request_id", "trace_id"],
};

// ------------------------------------------------------------------- routes

/** Ce que la route attend, d'après la signature de la fonction qui répond. */
function lireSignature(crates, saisies, route) {
  const crate = crates.get(route.crate);
  const segments = route.gestionnaire.split("::");
  const depart = crate.modules.get(segments.slice(0, -1).join("::")) ?? crate.modules.get("lib");
  const [proprietaire, module, nom] = trouver(crates, crate, depart, segments.at(-1));
  const signature = parametres(module, nom);
  const lu = { doc: signature.doc, acteur: false, chemin: [], adresse: [], entetes: [], corps: null };
  const cles = [...route.chemin.matchAll(/\{(\w+)\}/g)].map(([, cle]) => cle);
  const variable = (motif) => /(\w+)\)*$/.exec(motif)[1];
  for (const [motif, type] of signature.arguments) {
    const [dedans] = type.args;
    switch (type.nom.split("::").at(-1)) {
      case "State":
      case "Extension":
      case "HeaderMap":
        break;
      case "Acteur":
      case "Sortant":
        lu.acteur = true;
        break;
      case "Identifiant":
      case "Identifiants":
        lu.chemin = cles.map((cle) => [cle, { nom: "Uuid", args: [] }]);
        break;
      case "Path": {
        const types = dedans.nom === "(…)" ? dedans.args : [dedans];
        if (types.length !== cles.length) arreter(`${route.chemin} : ${types.length} type(s) pour ${cles.length} morceau(x) de chemin.`);
        lu.chemin = cles.map((cle, rang) => [cle, types[rang]]);
        break;
      }
      case "Query":
      case "Filtres":
        lu.adresse.push(
          ...(dedans.nom.endsWith("HashMap")
            ? saisies.parCles(proprietaire, module, nom, variable(motif))
            : saisies.champsDe(proprietaire, module, dedans)),
        );
        break;
      case "Corps":
        lu.corps = {
          schema: dedans.nom === "Value"
            ? objet(saisies.parCles(proprietaire, module, nom, variable(motif)))
            : saisies.schemaDe(proprietaire, module, dedans),
          required: true,
        };
        break;
      case "CorpsFacultatif":
        lu.corps = { schema: saisies.schemaDe(proprietaire, module, dedans), required: false };
        break;
      case "Json":
        lu.corps = { schema: objet(saisies.parCles(proprietaire, module, nom, variable(motif))), required: true };
        break;
      case "Bytes":
        lu.corps = { schema: saisies.corpsBrut(proprietaire, module, nom), required: false };
        break;
      case "CleIdempotence":
        lu.entetes.push("CleIdempotence");
        break;
      // Lue après le contrôle du débit ou du corps : `Result<CleIdempotence, _>`.
      case "Result":
        if (dedans.nom !== "CleIdempotence") arreter(`${route.methode} ${route.chemin} : argument ${type.nom} de ${dedans.nom} inconnu.`);
        lu.entetes.push("CleIdempotenceFacultative");
        break;
      default:
        arreter(`${route.methode} ${route.chemin} : argument ${type.nom} inconnu dans ${route.fichier}.`);
    }
  }
  if (lu.chemin.length !== cles.length) arreter(`${route.methode} ${route.chemin} : morceaux de chemin non lus.`);
  lu.chemin = lu.chemin.map(([cle, type]) => [cle, saisies.morceauDeChemin(crate, cle, type)]);
  if (route.confirmation) lu.entetes.push("IdentiteConfirmee");
  return lu;
}

const code = (valeur) => `\`${valeur}\``;

/** Droit et contrôles, en une phrase. */
function droits(route, session) {
  const cas = [...route.ajoutees];
  const exigees = [...route.exigees];
  let acces = "Accès : sans session.";
  if (route.membre) acces = "Accès : tout membre actif de l'établissement";
  else if (exigees.length > 0) acces = `Droit exigé : ${exigees.map(code).join(" ou ")}`;
  else if (route.sortant) {
    acces = "Accès : propriétaire d'une école fermée, avec le ticket de sortie rendu par la connexion refusée (`TENANT_INACTIVE`) ou une session ouverte dans une autre école";
  } else if (session) acces = "Accès : toute session ouverte";
  if (session) {
    const conditionnels = route.membre ? [...exigees, ...cas] : cas;
    acces += conditionnels.length > 0 ? ` ; selon le cas ${conditionnels.map(code).join(", ")}.` : ".";
  }
  const controles = [
    route.partout && "un rôle limité à certaines classes est refusé",
    route.perimetre && "limité aux classes, cours, élèves ou éléments de l'acteur",
    route.confirmation && "identité à confirmer si l'action est sensible",
  ].filter(Boolean);
  return controles.length > 0 ? `${acces} Contrôles : ${controles.join(" ; ")}.` : acces;
}

/** Erreurs que toute route de ce genre peut rendre. */
function erreursCommunes(lu, session, restreinte) {
  return [
    (lu.corps || lu.adresse.length > 0 || lu.entetes.includes("CleIdempotence")) && 400,
    session && 401,
    restreinte && 403,
    lu.chemin.length > 0 && 404,
    lu.entetes.includes("CleIdempotence") && 409,
    lu.corps && 415,
    (lu.corps || lu.adresse.length > 0) && 422,
    429,
  ].filter(Boolean);
}

function reponses(route, vues, communes, schemaDe) {
  const resultat = {};
  for (const statut of [...new Set([...communes, ...(vues?.keys() ?? [])])].sort((a, b) => a - b)) {
    const observee = vues?.get(statut);
    if (statut < 400) {
      const contenu = [...observee.types].sort(([a], [b]) => a.localeCompare(b));
      resultat[statut] = {
        description: REUSSITES[statut] ?? arreter(`statut ${statut} sans libellé dans scripts/api/openapi.mjs.`),
        ...(contenu.length > 0
          ? { content: Object.fromEntries(contenu.map(([type, forme]) => [type, forme ? { schema: schemaDe(forme) } : {}])) }
          : {}),
      };
      continue;
    }
    const [composant, titre] = ERREURS[statut] ?? arreter(`statut ${statut} sans libellé dans scripts/api/openapi.mjs.`);
    if (!observee) {
      resultat[statut] = { $ref: `#/components/responses/${composant}` };
      continue;
    }
    if (observee.ecarts.size > 0) {
      arreter(`${route} : une erreur ${statut} sort de l'enveloppe commune (${[...observee.ecarts].join(", ")}).`);
    }
    const { codes, donnees } = observee;
    resultat[statut] = {
      description: codes.size > 0 ? `${titre}. Vu : ${[...codes].sort().map(code).join(", ")}` : titre,
      ...(statut === 429 ? ATTENTE : {}),
      content: donnees
        ? {
            "application/json": {
              schema: { allOf: [ERREUR, { type: "object", properties: { data: schemaDe(donnees, "data") } }] },
            },
          }
        : JSON_ERREUR,
    };
  }
  resultat.default = { $ref: "#/components/responses/AutreErreur" };
  return resultat;
}

function construire({ observees, connus }) {
  const crates = lireCrates();
  const routes = lireRoutes(crates, lireMigrations().permissions).filter((r) => r.chemin.startsWith("/api/v1/"));
  const saisies = lecteurDeSaisies(crates);
  const { conventions, lignes } = lireContrats();
  const { schemaDe, composants } = regrouper(
    new Map(routes.map((r) => `${r.methode} ${r.chemin}`).filter((r) => observees.has(r)).map((r) => [r, observees.get(r)])),
    connus,
  );
  const paths = {};
  const etiquettes = new Set();
  const identifiants = new Set();
  const muettes = [];
  for (const route of routes) {
    const lu = lireSignature(crates, saisies, route);
    const methode = route.methode.toLowerCase();
    const vues = observees.get(`${route.methode} ${route.chemin}`);
    if (![...(vues?.keys() ?? [])].some((statut) => statut < 400)) muettes.push(`${route.methode} ${route.chemin}`);
    if (vues?.has(304)) lu.entetes.push("EtagConnu");
    if (!ETIQUETTES[route.crate]) arreter(`${route.crate} n'a pas d'étiquette dans scripts/api/intitules.mjs.`);
    etiquettes.add(route.crate);
    const session = lu.acteur || route.session || route.exigees.size > 0;
    const restreinte = route.membre || route.exigees.size > 0;
    // Le ticket remis par la connexion tient lieu de session.
    const ticket = "enrollment_ticket" in (lu.corps?.schema.properties ?? {});
    const operationId = `${route.crate.replace(/^module-/, "")}_${route.gestionnaire.replaceAll("::", "_")}`;
    if (identifiants.has(operationId)) arreter(`deux routes partagent ${route.gestionnaire} (${route.crate}).`);
    identifiants.add(operationId);
    const selonLeCas = [...(route.membre ? route.exigees : []), ...route.ajoutees];
    const operation = {
      tags: [ETIQUETTES[route.crate][0]],
      summary: resume(route, lu.doc),
      description: [description(route, lu.doc, lignes), droits(route, session)].filter(Boolean).join("\n\n"),
      operationId,
      "x-permission": route.membre ? [] : [...route.exigees],
      ...(selonLeCas.length > 0 ? { "x-permission-selon-le-cas": selonLeCas } : {}),
      "x-controles": [
        route.membre ? "membre" : session && !restreinte && "session",
        route.partout && "partout",
        route.perimetre && "perimetre",
        route.confirmation && "confirmation",
      ].filter(Boolean),
      security: session ? [{ session: [] }, ...(ticket ? [{}] : [])] : [],
      parameters: [
        ...lu.chemin.map(([nom, schema]) => ({ name: nom, in: "path", required: true, schema })),
        ...lu.adresse.map(({ nom, schema, requis, doc }) => ({
          name: nom,
          in: "query",
          ...(requis ? { required: true } : {}),
          ...(doc ? { description: doc } : {}),
          schema,
        })),
        ...lu.entetes.map((nom) => ({ $ref: `#/components/parameters/${nom}` })),
      ],
      ...(lu.corps
        ? { requestBody: { required: lu.corps.required, content: { "application/json": { schema: lu.corps.schema } } } }
        : {}),
      responses: reponses(`${route.methode} ${route.chemin}`, vues, erreursCommunes(lu, session, restreinte), schemaDe),
    };
    if (operation.parameters.length === 0) delete operation.parameters;
    (paths[route.chemin] ??= {})[methode] = operation;
  }
  for (const [chemin, operations] of Object.entries(paths)) {
    paths[chemin] = Object.fromEntries(METHODES.filter((m) => operations[m]).map((m) => [m, operations[m]]));
  }
  const document = {
    openapi: "3.1.1",
    info: {
      title: "API de gestion d'établissements scolaires",
      version: "1",
      description:
        "Écrit par `scripts/api/openapi.mjs` : ne pas modifier à la main. Conventions communes à toutes les routes :\n\n" + conventions,
    },
    servers: [{ url: "/", description: "Le serveur de l'API" }],
    tags: Object.entries(ETIQUETTES)
      .filter(([crate]) => etiquettes.has(crate))
      .map(([, [name, texte]]) => ({ name, description: texte })),
    paths,
    components: {
      securitySchemes: {
        session: {
          type: "http",
          scheme: "bearer",
          description: "Jeton d'accès remis par `POST /api/v1/auth/login`, renouvelé par `POST /api/v1/auth/refresh`.",
        },
      },
      parameters: PARAMETRES,
      responses: {
        ...Object.fromEntries(
          Object.entries(ERREURS).map(([statut, [nom, titre]]) => [
            nom,
            {
              description: titre,
              ...(statut === "429" ? ATTENTE : {}),
              content: JSON_ERREUR,
            },
          ]),
        ),
        AutreErreur: { description: "Toute autre erreur, dans la même enveloppe", content: JSON_ERREUR },
      },
      schemas: {
        Erreur: SCHEMA_ERREUR,
        ...COMPOSANTS_PARTAGES,
        ...Object.fromEntries([...saisies.composants, ...Object.entries(composants)].sort(([a], [b]) => (a < b ? -1 : 1))),
      },
    },
  };
  return { document: sansInutiles(document), muettes, total: routes.length };
}

/** Un composant que rien ne cite n'est pas publié. */
function sansInutiles(document) {
  const citees = new Set();
  const suivre = (valeur) => {
    if (typeof valeur !== "object" || valeur === null) return;
    if (typeof valeur.$ref === "string" && !citees.has(valeur.$ref)) {
      citees.add(valeur.$ref);
      const [, , genre, nom] = valeur.$ref.split("/");
      suivre(document.components[genre][nom]);
    }
    Object.values(valeur).forEach(suivre);
  };
  suivre(document.paths);
  for (const genre of ["parameters", "responses", "schemas"]) {
    document.components[genre] = Object.fromEntries(
      Object.entries(document.components[genre]).filter(([nom]) => citees.has(`#/components/${genre}/${nom}`)),
    );
  }
  return document;
}

/** Réponses observées et structures communes, relues dans le fichier publié. */
function duFichier(document) {
  const observees = new Map();
  const { schemas } = document.components;
  for (const [chemin, operations] of Object.entries(document.paths)) {
    for (const [methode, { responses }] of Object.entries(operations)) {
      const statuts = new Map();
      for (const [statut, reponse] of Object.entries(responses)) {
        if (reponse.$ref) continue;
        const lue = vue();
        if (statut < 400) {
          for (const [type, { schema }] of Object.entries(reponse.content ?? {})) {
            lue.types.set(type, schema ? depuisSchema(schema, schemas) : null);
          }
        } else {
          lue.codes = new Set([...reponse.description.matchAll(/`([A-Z][A-Z0-9_]+)`/g)].map(([, c]) => c));
          const donnees = reponse.content["application/json"].schema.allOf?.[1].properties.data;
          if (donnees) lue.donnees = sansIdentite(depuisSchema(donnees, schemas));
        }
        statuts.set(Number(statut), lue);
      }
      observees.set(`${methode.toUpperCase()} ${chemin}`, statuts);
    }
  }
  return { observees, connus: composantsConnus(schemas, (nom) => DU_CODE.test(nom)) };
}

/** Un composant tiré du code finit par le nom d'une structure Rust. */
const DU_CODE = /(^|\.)[A-Z]\w*$/;

function reunir(a, b) {
  const routes = new Map(a);
  for (const [route, statuts] of b) {
    const connus = new Map(routes.get(route));
    for (const [statut, { types, codes, donnees, ecarts }] of statuts) {
      const avant = connus.get(statut) ?? vue();
      const deux = (x, y) => (x && y ? fusionner(x, y) : (x ?? y));
      connus.set(statut, {
        types: new Map([...new Set([...avant.types.keys(), ...types.keys()])].map((t) => [t, deux(avant.types.get(t), types.get(t)) ?? null])),
        codes: new Set([...avant.codes, ...codes]),
        donnees: deux(avant.donnees, donnees),
        ecarts: new Set([...avant.ecarts, ...ecarts]),
      });
    }
    routes.set(route, connus);
  }
  return routes;
}

// ------------------------------------------------------------------ fichiers

/** JSON lisible : ce qui tient sur une ligne y reste. */
function ecrire(valeur, marge = "") {
  const ligne = JSON.stringify(valeur, null, 1).replace(/\n\s*/g, " ");
  if (typeof valeur !== "object" || valeur === null || ligne.length + marge.length <= 116) return ligne;
  const dedans = `${marge}  `;
  return Array.isArray(valeur)
    ? `[\n${valeur.map((v) => dedans + ecrire(v, dedans)).join(",\n")}\n${marge}]`
    : `{\n${Object.entries(valeur).map(([cle, v]) => `${dedans}${JSON.stringify(cle)}: ${ecrire(v, dedans)}`).join(",\n")}\n${marge}}`;
}

/** Partie générée du LISEZ-MOI : ce que les tests n'ont pas montré. */
function rendreListe(muettes, total, texte) {
  const inconnus = texte.split('"x-non-observe": true').length - 1;
  return [
    DEBUT,
    "",
    `${total} routes ; ${total - muettes.length} ont au moins une réponse de succès observée. ${inconnus} champs ou listes n'ont montré aucun contenu (\`x-non-observe\`).`,
    "",
    muettes.length === 0
      ? "Aucune route sans réponse observée."
      : `Routes sans réponse de succès observée (${muettes.length}) :\n\n${muettes.map((route) => `- ${code(route)}`).join("\n")}`,
    "",
    FIN,
  ].join("\n");
}

/** Ce que promet un document, une ligne par fait : de quoi dire un écart en clair. */
function faits(document) {
  const liste = new Map();
  for (const [chemin, operations] of Object.entries(document.paths)) {
    for (const [methode, op] of Object.entries(operations)) {
      const route = `${methode.toUpperCase()} ${chemin}`;
      liste.set(route, { route, valeur: "" });
      const noter = (sujet, valeur) => liste.set(`${route} : ${sujet}`, { route, valeur });
      noter("droit exigé", [...op["x-permission"], ...(op["x-permission-selon-le-cas"] ?? []).map((p) => `${p} selon le cas`)].join(", "));
      noter("contrôles", op["x-controles"].join(", "));
      for (const parametre of op.parameters ?? []) {
        const { name, in: lieu, ...reste } = parametre.$ref
          ? document.components.parameters[parametre.$ref.split("/").at(-1)]
          : parametre;
        noter(`paramètre ${name} (${lieu})`, JSON.stringify({ schema: reste.schema, required: reste.required }));
      }
      if (!op.requestBody) continue;
      const { schema } = op.requestBody.content["application/json"];
      noter("corps", `${schema.$ref?.split("/").at(-1) ?? "sans nom"}${op.requestBody.required ? "" : ", facultatif"}`);
      for (const [champ, valeur] of Object.entries(schema.properties ?? {})) {
        noter(`champ de corps ${champ}`, JSON.stringify({ valeur, requis: schema.required?.includes(champ) }));
      }
    }
  }
  for (const [nom, schema] of Object.entries(document.components.schemas)) {
    if (!nom.includes(".") || !DU_CODE.test(nom)) continue;
    liste.set(`corps ${nom}`, { route: `corps ${nom}`, valeur: JSON.stringify(schema.enum) ?? "" });
    for (const [champ, valeur] of Object.entries(schema.properties ?? {})) {
      const { description: _, ...type } = valeur;
      liste.set(`corps ${nom} : champ ${champ}`, {
        route: `corps ${nom}`,
        valeur: `${JSON.stringify(type)}${schema.required?.includes(champ) ? ", obligatoire" : ""}`,
      });
    }
  }
  return liste;
}

function ecarts(publie, attendu) {
  const [avant, apres] = [faits(publie), faits(attendu)];
  const messages = [];
  for (const [sujet, { route, valeur }] of apres) {
    // Une route ou une structure nouvelle s'annonce une fois, pas champ par champ.
    if (!avant.has(sujet)) {
      if (sujet === route || avant.has(route)) messages.push(`${sujet} : dans le code, absent de docs/api/openapi.json.`);
    } else if (avant.get(sujet).valeur !== valeur) {
      messages.push(`${sujet} : le code dit « ${valeur} », le fichier « ${avant.get(sujet).valeur} ».`);
    }
  }
  for (const [sujet, { route }] of avant) {
    if (!apres.has(sujet) && (sujet === route || apres.has(route))) {
      messages.push(`${sujet} : dans docs/api/openapi.json, absent du code.`);
    }
  }
  return messages;
}

/** Le fichier publié connaissait-il une réponse de succès de cette route ? */
function connue(route) {
  const [methode, chemin] = route.split(" ");
  return Object.keys(publie?.paths[chemin]?.[methode.toLowerCase()]?.responses ?? {}).some((statut) => statut < 400);
}

/** Lance les tests du serveur, qui déposent la forme de leurs réponses dans un dossier. */
function rejouer(commande) {
  const dossier = mkdtempSync(join(tmpdir(), "openapi-releve-"));
  console.log(`openapi : ${commande.join(" ")}\n  relevé dans ${dossier}`);
  const { status, error } = spawnSync(commande[0], commande.slice(1), {
    cwd: join(RACINE, "backend"),
    env: { ...process.env, OPENAPI_RELEVE: dossier },
    stdio: "inherit",
  });
  if (error) arreter(`${commande[0]} ne se lance pas (${error.message}).`);
  return { dossier, echec: status !== 0 };
}

const TESTS = ["cargo", "test", "--workspace", "--no-fail-fast", "--", "--include-ignored"];

const separateur = process.argv.indexOf("--");
const options = process.argv.slice(2, separateur === -1 ? undefined : separateur);
const autres = separateur === -1 ? [] : process.argv.slice(separateur + 1);
const inconnue = options.find((o) => !/^--(verifier|ajouter|tests|releve=.+)$/.test(o));
if (inconnue) arreter(`option inconnue : ${inconnue}.`);

const lisezMoi = lire(LISEZ_MOI);
const [debut, fin] = [lisezMoi.indexOf(DEBUT), lisezMoi.indexOf(FIN)];
if (debut === -1 || fin === -1) arreter("les repères de la partie générée ont disparu de docs/api/README.md.");

// Un type ou une route illisibles s'annoncent avant les tests, pas dix minutes après.
if (options.includes("--tests")) construire({ observees: new Map(), connus: new Map() });
const essais = options.includes("--tests") ? rejouer(autres.length > 0 ? autres : TESTS) : null;
const releve = essais?.dossier ?? options.find((o) => o.startsWith("--releve="))?.slice("--releve=".length);

let texte = "";
try {
  texte = lire(FICHIER);
} catch {
  if (!releve) arreter("docs/api/openapi.json n'existe pas encore : lancez node scripts/api/openapi.mjs --tests.");
}
const publie = texte ? JSON.parse(texte) : null;
const complet = releve && !options.includes("--ajouter");
const { observees, connus } = complet || !publie ? { observees: new Map(), connus: new Map() } : duFichier(publie);
const relevees = releve ? lireReleves(releve) : new Map();
if (releve && relevees.size === 0) arreter(`aucune réponse relevée dans ${releve}.`);
const { document, muettes, total } = construire({ observees: reunir(observees, relevees), connus });
const nouveau = `${ecrire(document)}\n`;
const nouveauLisezMoi = lisezMoi.slice(0, debut) + rendreListe(muettes, total, nouveau) + lisezMoi.slice(fin + FIN.length);

// Un relevé partiel effacerait ce que les autres tests avaient montré.
const perdues = muettes.filter(connue);
if (perdues.length > 0) {
  console.error(`openapi : ces réponses étaient connues et n'ont pas été observées :\n  ${perdues.join("\n  ")}`);
}
if (essais?.echec && perdues.length > 0) {
  arreter(
    `des tests ont échoué, rien n'est écrit. Corrigez-les, ou acceptez ce relevé : node scripts/api/openapi.mjs --releve="${releve}"`,
  );
}

if (nouveau === texte && nouveauLisezMoi === lisezMoi) {
  console.log(`openapi : à jour, ${total} routes.`);
} else if (options.includes("--verifier")) {
  const differences = publie ? ecarts(publie, document) : [];
  if (differences.length === 0) {
    const [a, b] = [texte.split("\n"), nouveau.split("\n")];
    const rang = b.findIndex((ligne, i) => ligne !== a[i]);
    differences.push(
      rang === -1
        ? "la liste de docs/api/README.md n'est plus la bonne."
        : `un texte a changé, ligne ${rang + 1} : ${(b[rang] ?? "").trim().slice(0, 200)}`,
    );
  }
  for (const difference of differences) console.error(`  ${difference}`);
  arreter("docs/api ne suit plus le code. Lancez node scripts/api/openapi.mjs et relisez l'écart.");
} else {
  writeFileSync(FICHIER, nouveau);
  writeFileSync(LISEZ_MOI, nouveauLisezMoi);
  console.log(`openapi : docs/api réécrit, ${total} routes, ${muettes.length} sans réponse de succès observée.`);
}

if (essais?.echec) {
  console.error(`openapi : des tests ont échoué ; leurs réponses manquent peut-être. Relevé gardé dans ${releve}.`);
  process.exitCode = 1;
} else if (essais) {
  rmSync(essais.dossier, { recursive: true, force: true });
}
