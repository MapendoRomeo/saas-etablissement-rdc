/**
 * Formes des réponses observées pendant les tests. Le banc d'essai écrit des
 * types, jamais de valeurs ; ici elles se fusionnent et deviennent des schémas
 * JSON. Le chemin inverse relit celles du fichier publié : il se régénère ainsi
 * sans rejouer les tests.
 */

import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

export const HEURE = "^\\d{2}:\\d{2}(:\\d{2})?$";
const FORMATS = new Set(["uuid", "date", "date-time", "decimal"]);
const TEXTES = ["string", "uuid", "date", "date-time", "time", "decimal", "digits"];

/** Champs dont le contenu dépend de chaque événement du journal : aucun schéma ne tiendrait. */
const LIBRES = new Set(["before_data", "after_data", "metadata"]);

/** Objets dont les clés sont des données : les colonnes d'un rapport. */
const DICTIONNAIRES = new Set(["values"]);

/** Formes partagées (contrats-modules.md § 2) : mêmes champs, types compris dans ceux-ci. */
const MODELES = {
  PersonRef: {
    description: "Personne.",
    champs: { id: "uuid", last_name: "string", middle_name: "string null", first_name: "string", display_name: "string" },
  },
  StudentRef: { description: "Élève.", champs: { id: "uuid", matricule: "string", display_name: "string" } },
  ClassRef: { description: "Classe.", champs: { id: "uuid", display_name: "string" }, sous: /^class$/ },
  TeacherRef: { description: "Enseignant.", champs: { id: "uuid", display_name: "string" }, sous: /teacher$/ },
  Actor: { description: "Auteur d'une écriture.", champs: { user_id: "uuid", label: "string" } },
  NamedRef: { description: "Élément désigné par son nom.", champs: { id: "uuid", name: "string" } },
  PeriodRef: { description: "Année ou période, et son statut.", champs: { id: "uuid", name: "string", status: "string" } },
  Money: { description: "Montant en unité mineure, et sa devise.", champs: { amount_minor: "integer", currency: "string" } },
};

/** Champs de l'enveloppe commune des erreurs. */
export const ENVELOPPE = ["code", "message", "details", "request_id", "trace_id", "data"];

/** Une structure d'au moins autant de champs se reconnaît à leurs noms. */
const CHAMPS_MINIMUM = 5;

export const vide = () => ({ simples: new Set(), objet: null, dictionnaire: null, liste: null, libre: false });

const deux = (x, y, joindre) => (x && y ? joindre(x, y) : (x ?? y));

const fusionnerObjets = (a, b) => ({
  champs: new Map(
    [...new Set([...a.champs.keys(), ...b.champs.keys()])].map((nom) => [
      nom,
      deux(a.champs.get(nom), b.champs.get(nom), fusionner),
    ]),
  ),
  // Requis : présent dans toutes les réponses. `null` : un renvoi, qui n'en dit rien.
  requis: deux(a.requis, b.requis, (x, y) => new Set([...x].filter((nom) => y.has(nom)))),
  cles: new Set([...a.cles, ...b.cles]),
});

export function fusionner(a, b) {
  return {
    simples: new Set([...a.simples, ...b.simples]),
    objet: deux(a.objet, b.objet, fusionnerObjets),
    dictionnaire: deux(a.dictionnaire, b.dictionnaire, fusionner),
    liste: deux(a.liste, b.liste, fusionner),
    libre: a.libre || b.libre,
  };
}

/** Une enveloppe de liste n'a pas d'identité : des listes sans rapport ont la même. */
function identite(noms) {
  return noms.length < CHAMPS_MINIMUM || noms.includes("items") ? [] : [[...noms].sort().join()];
}

/**
 * Des objets vus au même endroit sont-ils une même structure, avec ou sans ses
 * champs facultatifs ? Non si la moitié de leurs champs diffère : le résultat
 * d'une saisie porte tantôt une présence, tantôt une note.
 */
function memeStructure(cles) {
  const listes = [...cles].filter((cle) => !cle.startsWith("@")).map((cle) => cle.split(","));
  const large = listes.reduce((a, b) => (b.length > a.length ? b : a), []);
  return listes.every((noms) => {
    const communs = noms.filter((nom) => large.includes(nom)).length;
    return communs * 2 >= noms.length + large.length - communs;
  });
}

/** Forme écrite par le banc : `{"id": "uuid", "items": ["string"], "*": […]}`. */
export function depuisReleve(valeur, champ = "") {
  const toutes = (liste) => liste.map((v) => depuisReleve(v)).reduce(fusionner, vide());
  if (LIBRES.has(champ)) return { ...vide(), libre: true };
  if (typeof valeur === "string") return { ...vide(), simples: new Set([valeur]) };
  if (Array.isArray(valeur)) return { ...vide(), liste: toutes(valeur) };
  if ("*" in valeur) return { ...vide(), dictionnaire: toutes(valeur["*"]) };
  if (DICTIONNAIRES.has(champ)) return { ...vide(), dictionnaire: toutes(Object.values(valeur)) };
  return {
    ...vide(),
    objet: {
      champs: new Map(Object.entries(valeur).map(([nom, v]) => [nom, depuisReleve(v, nom)])),
      requis: new Set(Object.keys(valeur)),
      cles: new Set(identite(Object.keys(valeur))),
    },
  };
}

/** Précisions d'une erreur : chaque code a les siennes, elles ne sont pas une même structure. */
export function sansIdentite(donnees) {
  donnees.objet?.cles.clear();
  return donnees;
}

/** Une réponse d'un statut : formes par type de contenu ; pour une erreur, ses codes et `data`. */
export const vue = () => ({ types: new Map(), codes: new Set(), donnees: null, ecarts: new Set() });

/** Tous les relevés d'un dossier : `Map("GET /x" → Map(statut → vue))`. */
export function lireReleves(dossier) {
  const routes = new Map();
  for (const nom of readdirSync(dossier).filter((n) => n.endsWith(".jsonl"))) {
    for (const ligne of readFileSync(join(dossier, nom), "utf8").split("\n").filter(Boolean)) {
      const { route, statut, type, forme, code } = JSON.parse(ligne);
      if (!routes.has(route)) routes.set(route, new Map());
      const statuts = routes.get(route);
      if (!statuts.has(statut)) statuts.set(statut, vue());
      const ici = statuts.get(statut);
      if (statut >= 400) {
        const { data, ...enveloppe } = forme ?? {};
        if (type !== "application/json" || Array.isArray(forme)) ici.ecarts.add(type ?? "sans corps");
        Object.keys(enveloppe).filter((nom) => !ENVELOPPE.includes(nom)).forEach((nom) => ici.ecarts.add(nom));
        if (code) ici.codes.add(code);
        if (data !== undefined) {
          ici.donnees = deux(ici.donnees, sansIdentite(depuisReleve(data)), fusionner);
        }
      } else if (type) {
        ici.types.set(type, deux(ici.types.get(type), forme && depuisReleve(forme), fusionner) ?? null);
      }
    }
  }
  return routes;
}

/**
 * Une même structure revient par plusieurs routes : une facture créée, lue,
 * annulée. Réunir ce que chacune a montré donne un seul schéma, plus complet, et
 * un seul composant. `connus` : ceux du fichier publié, qui gardent leur nom.
 */
export function regrouper(observees, connus) {
  const racines = [];
  for (const [route, statuts] of observees) {
    const [methode, chemin] = route.split(" ");
    const lieu = [
      ...(methode === "GET" ? [] : [methode.toLowerCase()]),
      ...chemin.split("/").slice(3).map((segment) => segment.replace(/[{}]/g, "")),
    ];
    // Lire un élément donne son nom à la structure, avant les listes et les actions.
    const rang = `${methode === "GET" ? 0 : 1}${chemin.endsWith("}") ? 0 : 1}${chemin}${methode}`;
    for (const { types, donnees } of statuts.values()) {
      for (const forme of [...types.values(), donnees]) if (forme) racines.push({ forme, lieu, rang });
    }
  }
  racines.sort((a, b) => (a.rang < b.rang ? -1 : 1));

  // Les identités d'une même structure se rejoignent.
  const parent = new Map();
  const tete = (cle) => (parent.get(cle) === cle ? cle : tete(parent.get(cle)));
  let jointures = 0;
  const parcourir = (forme, champ, voir) => {
    if (forme.objet && !memeStructure(forme.objet.cles)) forme.objet.cles.clear();
    if (forme.objet?.cles.size > 0 && !modeleDe(forme.objet, champ)) {
      const [premiere, ...autres] = forme.objet.cles;
      for (const cle of forme.objet.cles) if (!parent.has(cle)) parent.set(cle, cle);
      for (const cle of autres) {
        if (tete(cle) === tete(premiere)) continue;
        parent.set(tete(cle), tete(premiere));
        jointures += 1;
      }
      voir?.(forme.objet);
    }
    forme.objet?.champs.forEach((f, nom) => parcourir(f, nom, voir));
    if (forme.liste) parcourir(forme.liste, singulier(champ), voir);
    if (forme.dictionnaire) parcourir(forme.dictionnaire, "", voir);
  };
  const objets = [];
  for (const forme of [...racines.map((r) => r.forme), ...connus.values()]) parcourir(forme, "", (o) => objets.push(o));

  // Réunir deux structures peut en rapprocher d'autres, plus bas : jusqu'à ce que rien ne bouge.
  let groupes;
  do {
    jointures = 0;
    groupes = new Map();
    for (const objet of objets) {
      const cle = tete([...objet.cles][0]);
      const groupe = groupes.get(cle);
      if (groupe) groupe.objet = fusionnerObjets(groupe.objet, objet);
      else groupes.set(cle, { objet, citations: 0, nom: "" });
    }
    for (const { objet } of groupes.values()) objet.champs.forEach((forme, nom) => parcourir(forme, nom));
  } while (jointures > 0);
  const groupeDe = (objet) => groupes.get(parent.has([...objet.cles][0]) ? tete([...objet.cles][0]) : "");

  // Un composant n'est publié que s'il est cité au moins deux fois.
  const pris = new Set(connus.keys());
  const compter = (forme, champ, lieu) => {
    const suite = (objet) => objet.champs.forEach((f, nom) => compter(f, nom, [...lieu, nom]));
    if (forme.objet && !modeleDe(forme.objet, champ)) {
      const groupe = groupeDe(forme.objet);
      if (!groupe) suite(forme.objet);
      else {
        groupe.citations += 1;
        if (groupe.citations === 1) {
          groupe.nom = [...groupe.objet.cles].filter((cle) => cle.startsWith("@")).sort()[0]?.slice(1) ?? "";
          if (!groupe.nom) {
            for (groupe.nom = lieu.join("."); pris.has(groupe.nom); ) groupe.nom += "_";
            pris.add(groupe.nom);
          }
          suite(groupe.objet);
        }
      }
    }
    if (forme.liste) compter(forme.liste, singulier(champ), lieu);
    if (forme.dictionnaire) compter(forme.dictionnaire, "", lieu);
  };
  racines.forEach(({ forme, lieu }) => compter(forme, "", lieu));

  const schemaDe = (forme, champ = "") => versSchema(forme, champ, groupeDe);
  const composants = [...groupes.values()]
    .filter(({ citations }) => citations > 1)
    .map(({ nom, objet }) => [nom, schemaObjet(objet, groupeDe)]);
  return { schemaDe, composants: Object.fromEntries(composants.sort(([a], [b]) => (a < b ? -1 : 1))) };
}

const singulier = (champ) => champ.replace(/es$|s$/, "");

// ------------------------------------------------------------------ schémas

/** Type d'un texte : un format n'est annoncé que si toutes les valeurs l'ont. */
function texteDe(simples) {
  const vus = TEXTES.filter((nom) => simples.has(nom));
  if (vus.length === 0) return null;
  if (vus.every((nom) => nom === "decimal" || nom === "digits") && simples.has("decimal")) return { format: "decimal" };
  if (vus.length > 1) return {};
  if (FORMATS.has(vus[0])) return { format: vus[0] };
  return vus[0] === "time" ? { pattern: HEURE } : {};
}

/** La forme observée tient-elle dans le modèle : mêmes champs, types prévus ? */
function suit(objet, modele) {
  const noms = Object.keys(modele.champs);
  return (
    objet.champs.size === noms.length &&
    noms.every((nom) => {
      const vu = objet.champs.get(nom);
      const prevus = modele.champs[nom].split(" ");
      return (
        vu && !vu.objet && !vu.dictionnaire && !vu.liste && !vu.libre &&
        [...vu.simples].every((type) => prevus.includes(type) || (prevus.includes("string") && TEXTES.includes(type)))
      );
    })
  );
}

export const COMPOSANTS_PARTAGES = {
  ...Object.fromEntries(
    Object.entries(MODELES).map(([nom, { description, champs }]) => [
      nom,
      {
        description,
        type: "object",
        properties: Object.fromEntries(
          Object.entries(champs).map(([champ, types]) => {
            const liste = types.split(" ");
            if (types === "integer") return [champ, { type: "integer" }];
            return [champ, { type: liste.includes("null") ? ["string", "null"] : "string", ...texteDe(new Set(liste)) }];
          }),
        ),
        required: Object.keys(champs),
      },
    ]),
  ),
  Page: {
    description: "Une page d'une liste ; `items` porte les éléments.",
    type: "object",
    properties: {
      page: { type: "integer", description: "Page rendue, à partir de 1." },
      page_size: { type: "integer", description: "Éléments par page, cent au plus." },
      total: { type: "integer", description: "Éléments de toute la liste." },
    },
    required: ["page", "page_size", "total"],
  },
};

const PAGE = ["page", "page_size", "total"];
const reference = (nom) => ({ $ref: `#/components/schemas/${nom}` });
const modeleDe = (objet, champ) =>
  Object.entries(MODELES).find(([, m]) => (!m.sous || m.sous.test(champ)) && suit(objet, m))?.[0];

/** `groupeDe` rend la structure commune à laquelle appartient un objet, s'il en a une. */
function versSchema(forme, champ, groupeDe) {
  if (forme.libre) return {};
  const nul = forme.simples.has("null");
  const modele = forme.objet && modeleDe(forme.objet, champ);
  const groupe = forme.objet && !modele ? groupeDe(forme.objet) : undefined;
  const objet = groupe?.objet ?? forme.objet;
  if (objet && !forme.liste && !forme.dictionnaire && [...forme.simples].every((type) => type === "null")) {
    const partage = modele ?? (groupe?.citations > 1 ? groupe.nom : undefined);
    if (partage) return nul ? { anyOf: [reference(partage), { type: "null" }] } : reference(partage);
    if (!nul && PAGE.every((nom) => objet.requis.has(nom)) && objet.requis.has("items")) {
      const propre = (nom) => !PAGE.includes(nom);
      return {
        allOf: [
          reference("Page"),
          schemaObjet(
            {
              champs: new Map([...objet.champs].filter(([nom]) => propre(nom))),
              requis: new Set([...objet.requis].filter(propre)),
            },
            groupeDe,
          ),
        ],
      };
    }
  }
  const types = [];
  const schema = {};
  if (forme.dictionnaire) {
    // Un objet vide ou à clés ordinaires vu au même endroit suit la même règle.
    const valeurs = [...(objet?.champs.values() ?? [])].reduce(fusionner, forme.dictionnaire);
    types.push("object");
    schema.additionalProperties = versSchema(valeurs, "", groupeDe);
  } else if (objet) {
    types.push("object");
    const { type: _, ...reste } = schemaObjet(objet, groupeDe);
    Object.assign(schema, reste);
  }
  if (forme.liste) {
    types.push("array");
    schema.items = versSchema(forme.liste, singulier(champ), groupeDe);
  }
  const texte = texteDe(forme.simples);
  if (texte) {
    types.push("string");
    Object.assign(schema, texte);
  }
  if (forme.simples.has("number")) types.push("number");
  else if (forme.simples.has("integer")) types.push("integer");
  if (forme.simples.has("boolean")) types.push("boolean");
  if (nul) types.push("null");
  // Une liste restée vide, un champ toujours nul : leur contenu reste à découvrir.
  if (types.every((type) => type === "null")) return { "x-non-observe": true };
  return { type: types.length === 1 ? types[0] : types, ...schema };
}

function schemaObjet({ champs, requis }, groupeDe) {
  const noms = [...champs.keys()].sort();
  return {
    type: "object",
    ...(noms.length > 0
      ? { properties: Object.fromEntries(noms.map((nom) => [nom, versSchema(champs.get(nom), nom, groupeDe)])) }
      : {}),
    ...(requis.size > 0 ? { required: noms.filter((nom) => requis.has(nom)) } : {}),
  };
}

/**
 * Chemin inverse de `versSchema`. Un composant du fichier devient un renvoi à
 * son nom (`@nom`) : `composantsConnus` en donne le contenu, une seule fois.
 */
export function depuisSchema(schema, composants) {
  if (schema.$ref) {
    const nom = schema.$ref.split("/").at(-1);
    if (nom in COMPOSANTS_PARTAGES) return depuisSchema(composants[nom], composants);
    return { ...vide(), objet: { champs: new Map(), requis: null, cles: new Set([`@${nom}`]) } };
  }
  if (schema.anyOf) return schema.anyOf.map((s) => depuisSchema(s, composants)).reduce(fusionner);
  if (schema.allOf) {
    const objets = schema.allOf.map((s) => depuisSchema(s, composants).objet);
    return {
      ...vide(),
      objet: {
        champs: new Map(objets.flatMap(({ champs }) => [...champs])),
        requis: new Set(objets.flatMap(({ requis }) => [...requis])),
        cles: new Set(),
      },
    };
  }
  if (schema["x-non-observe"]) return vide();
  const types = [schema.type ?? []].flat();
  if (types.length === 0) return { ...vide(), libre: true };
  const forme = vide();
  for (const type of types) {
    if (type === "object" && schema.additionalProperties) {
      forme.dictionnaire = depuisSchema(schema.additionalProperties, composants);
    } else if (type === "object") {
      const champs = Object.entries(schema.properties ?? {});
      forme.objet = {
        champs: new Map(
          champs.map(([nom, s]) => [
            nom,
            s["x-non-observe"] ? { ...vide(), simples: new Set(["null"]) } : depuisSchema(s, composants),
          ]),
        ),
        requis: new Set(schema.required ?? []),
        // Écrite en place : elle n'appartient à aucune structure commune.
        cles: new Set(),
      };
    } else if (type === "array") {
      forme.liste = depuisSchema(schema.items, composants);
    } else if (type === "string") {
      forme.simples.add(schema.pattern ? "time" : (schema.format ?? "string"));
    } else forme.simples.add(type);
  }
  return forme;
}

/** Structures communes du fichier publié : `Map(nom → forme)`. Celles du code ne sont pas ici. */
export function composantsConnus(composants, duCode) {
  return new Map(
    Object.entries(composants)
      .filter(([nom]) => !(nom in COMPOSANTS_PARTAGES) && !duCode(nom))
      .map(([nom, schema]) => {
        const forme = depuisSchema(schema, composants);
        const { champs, requis } = forme.objet;
        forme.objet.cles = new Set([`@${nom}`, ...identite([...champs.keys()]), ...identite([...requis])]);
        return [nom, forme];
      }),
  );
}
