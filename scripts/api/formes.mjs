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

/** Champs dont le contenu dépend de chaque événement : aucun schéma ne tiendrait. */
const LIBRES = new Set([]);

/** Formes partagées (contrats-modules.md § 2) : mêmes champs, types compris dans ceux-ci. */
const MODELES = {
  PersonRef: {
    description: "Personne.",
    champs: { id: "uuid", last_name: "string", middle_name: "string null", first_name: "string", display_name: "string" },
  },
  StudentRef: { description: "Élève.", champs: { id: "uuid", matricule: "string", display_name: "string" } },
  ClassRef: { description: "Classe.", champs: { id: "uuid", display_name: "string" }, sous: /^class$/ },
  Actor: { description: "Auteur d'une écriture.", champs: { user_id: "uuid", label: "string" } },
};

export const vide = () => ({ simples: new Set(), objet: null, dictionnaire: null, liste: null, libre: false });

export function fusionner(a, b) {
  const deux = (x, y, joindre) => (x && y ? joindre(x, y) : (x ?? y));
  return {
    simples: new Set([...a.simples, ...b.simples]),
    objet: deux(a.objet, b.objet, (x, y) => ({
      champs: new Map(
        [...new Set([...x.champs.keys(), ...y.champs.keys()])].map((nom) => [
          nom,
          deux(x.champs.get(nom), y.champs.get(nom), fusionner),
        ]),
      ),
      // Requis : présent dans toutes les réponses.
      requis: new Set([...x.requis].filter((nom) => y.requis.has(nom))),
    })),
    dictionnaire: deux(a.dictionnaire, b.dictionnaire, fusionner),
    liste: deux(a.liste, b.liste, fusionner),
    libre: a.libre || b.libre,
  };
}

/** Forme écrite par le banc : `{"id": "uuid", "items": ["string"], "*": […]}`. */
export function depuisReleve(valeur) {
  const toutes = (liste) => liste.map(depuisReleve).reduce(fusionner, vide());
  if (typeof valeur === "string") return { ...vide(), simples: new Set([valeur]) };
  if (Array.isArray(valeur)) return { ...vide(), liste: toutes(valeur) };
  if ("*" in valeur) return { ...vide(), dictionnaire: toutes(valeur["*"]) };
  return {
    ...vide(),
    objet: {
      champs: new Map(
        Object.entries(valeur).map(([nom, v]) => [nom, LIBRES.has(nom) ? { ...vide(), libre: true } : depuisReleve(v)]),
      ),
      requis: new Set(Object.keys(valeur)),
    },
  };
}

/** Tous les relevés d'un dossier : `Map("GET /x" → Map(statut → { type, forme, codes }))`. */
export function lireReleves(dossier) {
  const routes = new Map();
  for (const nom of readdirSync(dossier).filter((n) => n.endsWith(".jsonl"))) {
    for (const ligne of readFileSync(join(dossier, nom), "utf8").split("\n").filter(Boolean)) {
      const { route, statut, type, forme, code } = JSON.parse(ligne);
      if (!routes.has(route)) routes.set(route, new Map());
      const statuts = routes.get(route);
      if (!statuts.has(statut)) statuts.set(statut, { types: new Map(), codes: new Set() });
      const vue = statuts.get(statut);
      if (type) {
        const connue = vue.types.get(type);
        const lue = forme === null ? null : depuisReleve(forme);
        vue.types.set(type, connue && lue ? fusionner(connue, lue) : lue);
      }
      if (code) vue.codes.add(code);
    }
  }
  return routes;
}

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
            const simple = texteDe(new Set(liste));
            return [champ, { type: liste.includes("null") ? ["string", "null"] : "string", ...simple }];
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

export function versSchema(forme, champ = "") {
  if (forme.libre) return {};
  const nul = forme.simples.has("null");
  const { objet } = forme;
  if (objet && !forme.liste && !forme.dictionnaire && [...forme.simples].every((type) => type === "null")) {
    const partage = Object.entries(MODELES).find(([, m]) => suit(objet, m) && (!m.sous || m.sous.test(champ)));
    if (partage) return nul ? { anyOf: [reference(partage[0]), { type: "null" }] } : reference(partage[0]);
    if (!nul && PAGE.every((nom) => objet.requis.has(nom)) && objet.requis.has("items")) {
      const propre = (nom) => !PAGE.includes(nom);
      return {
        allOf: [
          reference("Page"),
          schemaObjet({
            champs: new Map([...objet.champs].filter(([nom]) => propre(nom))),
            requis: new Set([...objet.requis].filter(propre)),
          }),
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
    schema.additionalProperties = versSchema(valeurs);
  } else if (objet) {
    types.push("object");
    const { type: _, ...reste } = schemaObjet(objet);
    Object.assign(schema, reste);
  }
  if (forme.liste) {
    types.push("array");
    schema.items = versSchema(forme.liste, champ.replace(/es$|s$/, ""));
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
  // Une liste restée vide, par exemple : le banc refuse qu'elle se remplisse sans relevé.
  if (types.length === 0) return { "x-non-observe": true };
  return { type: types.length === 1 ? types[0] : types, ...schema };
}

function schemaObjet({ champs, requis }) {
  const noms = [...champs.keys()].sort();
  return {
    type: "object",
    ...(noms.length > 0
      ? { properties: Object.fromEntries(noms.map((nom) => [nom, versSchema(champs.get(nom), nom)])) }
      : {}),
    ...(requis.size > 0 ? { required: noms.filter((nom) => requis.has(nom)) } : {}),
  };
}

/** Chemin inverse de `versSchema`. */
export function depuisSchema(schema, composants) {
  if (schema.$ref) return depuisSchema(composants[schema.$ref.split("/").at(-1)], composants);
  if (schema.anyOf) return schema.anyOf.map((s) => depuisSchema(s, composants)).reduce(fusionner);
  if (schema.allOf) {
    const objets = schema.allOf.map((s) => depuisSchema(s, composants).objet);
    return {
      ...vide(),
      objet: {
        champs: new Map(objets.flatMap(({ champs }) => [...champs])),
        requis: new Set(objets.flatMap(({ requis }) => [...requis])),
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
      forme.objet = {
        champs: new Map(Object.entries(schema.properties ?? {}).map(([nom, s]) => [nom, depuisSchema(s, composants)])),
        requis: new Set(schema.required ?? []),
      };
    } else if (type === "array") {
      forme.liste = depuisSchema(schema.items, composants);
    } else if (type === "string") {
      forme.simples.add(schema.pattern ? "time" : (schema.format ?? "string"));
    } else forme.simples.add(type);
  }
  return forme;
}
