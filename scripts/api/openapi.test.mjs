/**
 * Preuves de l'outil de documentation : sur une copie du dépôt, un changement
 * du code absent du fichier publié fait échouer `--verifier`, et le message le
 * nomme.
 *
 *   node --test scripts/api/openapi.test.mjs
 */

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

import { composantsConnus, depuisReleve, depuisSchema, regrouper, vue } from "./formes.mjs";

const RACINE = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const CAISSE = "backend/crates/module-cash/src";
let copie;

before(() => {
  copie = mkdtempSync(join(tmpdir(), "openapi-"));
  const sources = readdirSync(join(RACINE, "backend", "crates")).map((crate) => `backend/crates/${crate}/src`);
  for (const chemin of ["scripts/api", "docs/api", "docs/architecture/contrats-modules.md", "backend/migrations", ...sources]) {
    cpSync(join(RACINE, chemin), join(copie, chemin), { recursive: true });
  }
});

after(() => rmSync(copie, { recursive: true, force: true }));

function lancer(...options) {
  const { status, stdout, stderr } = spawnSync(process.execPath, [join(copie, "scripts/api/openapi.mjs"), ...options], {
    encoding: "utf8",
  });
  return { code: status, texte: stdout + stderr };
}

/** Change la copie le temps d'une vérification : `[fichier, texte cherché, remplacement]`. */
function verifierApres(...changements) {
  const avant = changements.map(([fichier]) => [fichier, readFileSync(join(copie, fichier), "utf8")]);
  try {
    for (const [fichier, cherche, remplacement] of changements) {
      const source = readFileSync(join(copie, fichier), "utf8");
      assert.ok(source.includes(cherche), `${fichier} ne contient plus « ${cherche} » : adaptez ce test.`);
      writeFileSync(join(copie, fichier), source.replaceAll(cherche, remplacement));
    }
    return lancer("--verifier");
  } finally {
    for (const [fichier, source] of avant) writeFileSync(join(copie, fichier), source);
  }
}

function refuse(resultat, ...attendus) {
  assert.equal(resultat.code, 1, resultat.texte);
  for (const attendu of attendus) assert.match(resultat.texte, attendu);
}

test("le fichier publié suit le code", () => {
  const { code, texte } = lancer("--verifier");
  assert.equal(code, 0, texte);
  assert.match(texte, /à jour, \d+ routes/);
});

test("une route ajoutée ou retirée est nommée", () => {
  refuse(
    verifierApres(
      [`${CAISSE}/lib.rs`, "Router::new()", 'Router::new()\n        .route("/api/v1/finance/essai", get(modes::essai))'],
      [`${CAISSE}/lib.rs`, '.route("/api/v1/finance/payments/credits", get(credits::lister))', ""],
      [
        `${CAISSE}/modes.rs`,
        "pub async fn lister(",
        'pub async fn essai(acteur: Acteur, State(etat): State<AppState>) -> Resultat {\n    acteur.ouvrir(&etat, "payment.read").await?;\n}\n\npub async fn lister(',
      ],
    ),
    /GET \/api\/v1\/finance\/essai : dans le code, absent de docs\/api\/openapi\.json/,
    /GET \/api\/v1\/finance\/payments\/credits : dans docs\/api\/openapi\.json, absent du code/,
  );
});

test("un droit changé est nommé, avec l'ancien et le nouveau", () => {
  refuse(
    verifierApres([`${CAISSE}/paiements.rs`, 'acteur.ouvrir(&etat, "payment.read")', 'acteur.ouvrir(&etat, "invoice.read")']),
    /GET \/api\/v1\/finance\/payments : droit exigé : le code dit « invoice\.read.* », le fichier « payment\.read.* »/,
  );
});

test("un champ de corps ajouté, retiré ou changé est nommé", () => {
  refuse(
    verifierApres([`${CAISSE}/encaissement.rs`, "    payer_name: String,", "    essai: Option<bool>,\n    payer_name: Option<i32>,"]),
    /corps cash\.encaissement\.SaisiePaiement : champ essai : dans le code, absent/,
    /champ payer_name : le code dit « .*integer.* », le fichier « .*string.*obligatoire »/,
  );
  refuse(
    verifierApres([`${CAISSE}/encaissement.rs`, "    payer_name: String,", ""]),
    /champ payer_name : dans docs\/api\/openapi\.json, absent du code/,
  );
});

test("un paramètre d'adresse ajouté est nommé", () => {
  refuse(
    verifierApres([`${CAISSE}/paiements.rs`, "pub struct Filtres {", "pub struct Filtres {\n    essai: Option<Uuid>,"]),
    /GET \/api\/v1\/finance\/payments : paramètre essai \(query\) : dans le code, absent/,
  );
});

test("un type que l'outil ne sait pas lire l'arrête", () => {
  refuse(
    verifierApres([`${CAISSE}/encaissement.rs`, "    payer_name: String,", "    payer_name: Mystere,"]),
    /type Mystere inconnu/,
  );
});

test("une clé lue à la main et non déclarée l'arrête aussi", () => {
  refuse(
    verifierApres([
      "backend/crates/socle/src/auth.rs",
      'texte_obligatoire(&payload, "password")',
      'texte_obligatoire(&payload, "password").or(texte_obligatoire(&payload, "essai"))',
    ]),
    /auth::connecter lit les clés « email, essai, password »/,
  );
});

/** Réponses `200` de plusieurs routes, telles que le banc les relève. */
function observer(routes) {
  return new Map(
    Object.entries(routes).map(([route, forme]) => [
      route,
      new Map([[200, { ...vue(), types: new Map([["application/json", depuisReleve(forme)]]) }]]),
    ]),
  );
}

test("les réponses d'une route se fusionnent en un seul schéma", () => {
  const route = "GET /api/v1/essais";
  const observees = observer({
    [route]: [
      { id: "uuid", name: "string", score: "decimal", class: { id: "uuid", display_name: "string" }, by_day: { "*": ["integer"] }, tags: [] },
      { id: "uuid", name: "digits", score: "digits", class: "null", note: "string", by_day: {}, tags: [] },
    ],
  });
  const { schemaDe } = regrouper(observees, new Map());
  assert.deepEqual(schemaDe(observees.get(route).get(200).types.get("application/json")), {
    type: "array",
    items: {
      type: "object",
      properties: {
        by_day: { type: "object", additionalProperties: { type: "integer" } },
        class: { anyOf: [{ $ref: "#/components/schemas/ClassRef" }, { type: "null" }] },
        id: { type: "string", format: "uuid" },
        name: { type: "string" },
        note: { type: "string" },
        score: { type: "string", format: "decimal" },
        tags: { type: "array", items: { "x-non-observe": true } },
      },
      // `note` manquait à une réponse : elle n'est pas promise.
      required: ["by_day", "class", "id", "name", "score", "tags"],
    },
  });
});

test("une structure rendue par plusieurs routes devient un composant, complété par chacune, et se relit", () => {
  const facture = { id: "uuid", number: "string", total_minor: "integer", version: "integer", lines: [] };
  const observees = observer({
    "GET /api/v1/invoices/{id}": { ...facture, voided_at: "null" },
    "POST /api/v1/invoices/{id}/void": { ...facture, voided_at: "date-time", lines: [{ label: "string" }] },
  });
  const { schemaDe, composants } = regrouper(observees, new Map());
  const reference = { $ref: "#/components/schemas/invoices.id" };
  const attendu = {
    "invoices.id": {
      type: "object",
      properties: {
        id: { type: "string", format: "uuid" },
        lines: { type: "array", items: { type: "object", properties: { label: { type: "string" } }, required: ["label"] } },
        number: { type: "string" },
        total_minor: { type: "integer" },
        version: { type: "integer" },
        voided_at: { type: ["string", "null"], format: "date-time" },
      },
      required: ["id", "lines", "number", "total_minor", "version", "voided_at"],
    },
  };
  assert.deepEqual(composants, attendu);
  for (const statuts of observees.values()) {
    assert.deepEqual(schemaDe(statuts.get(200).types.get("application/json")), reference);
  }

  // Relu dans le fichier publié, le tout se réécrit à l'identique.
  const relues = new Map(
    [...observees.keys()].map((route) => [
      route,
      new Map([[200, { ...vue(), types: new Map([["application/json", depuisSchema(reference, attendu)]]) }]]),
    ]),
  );
  assert.deepEqual(regrouper(relues, composantsConnus(attendu, () => false)).composants, attendu);
});
