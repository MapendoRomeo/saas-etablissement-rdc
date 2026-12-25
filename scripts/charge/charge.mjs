#!/usr/bin/env node
// Essai de charge (US-25-01) : plusieurs écoles à la fois sur une API en service.
//
//   CHARGE_MOT_DE_PASSE=… node scripts/charge/charge.mjs --api http://127.0.0.1:8083 \
//     --ecoles 4 --identifiants identifiants.txt --sortie resultats
//
// Les écoles sont celles de scripts/db/base-demo.sh ; scripts/charge/pile.sh monte
// tout et lance cet outil. Aucune dépendance : Node 22 ou plus.
//
// À chaque battement, toutes les écoles font la même action au même instant : c'est
// là qu'un mélange entre écoles se verrait. L'envoi n'attend pas les réponses : un
// serveur qui ralentit ne ralentit pas la mesure.
//
// La limitation de débit reste celle de l'API. Chaque personne a son adresse
// (127.0.x.y), comme un téléphone a la sienne, et reste sous ses 300 requêtes par
// minute. Pour charger davantage : plus d'écoles, pas plus de débit.
//
// Code de sortie 1 : erreur, fuite entre écoles, limite de débit franchie, ou cible
// manquée par l'exécutable de production.

import { randomUUID } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import http from "node:http";
import { cpus } from "node:os";
import { join } from "node:path";
import { setTimeout as attendre } from "node:timers/promises";
import { parseArgs } from "node:util";
import { codeTotp } from "../dev/code-mfa.mjs";

const { values: options } = parseArgs({
  options: {
    api: { type: "string", default: "http://127.0.0.1:8083" },
    ecoles: { type: "string", default: "4" },
    duree: { type: "string", default: "40" }, // secondes
    debit: { type: "string", default: "9" }, // requêtes par seconde et par école
    executable: { type: "string", default: "inconnu" }, // « production » ou « développement »
    identifiants: { type: "string" }, // lignes « école identifiant table »
    sortie: { type: "string", default: "." },
  },
});
const api = new URL(options.api);
const [nombreEcoles, duree, debit] = [options.ecoles, options.duree, options.debit].map(Number);
const motDePasse = process.env.CHARGE_MOT_DE_PASSE;
const DEBIT_MAX = 10;
/** Au-delà, ce sont l'outil ou la machine qui attendent, pas l'API. */
const RETARD_MAX = 100;
if (!motDePasse) throw new Error("CHARGE_MOT_DE_PASSE est requis.");
if (!(nombreEcoles >= 2 && nombreEcoles <= 100)) throw new Error("--ecoles : de 2 à 100.");
if (!(duree >= 1 && duree <= 50)) throw new Error("--duree : de 1 à 50 secondes.");
if (!(debit > 0 && debit <= DEBIT_MAX)) {
  throw new Error(`--debit : ${DEBIT_MAX} au plus, sinon une personne dépasse sa limite. Ajoutez des écoles.`);
}

const CIBLES = { lecture: 300, écriture: 800 }; // p95 en millisecondes (NFR-001)
const ENSEIGNANTS = ["enseignant", ...[2, 3, 4, 5, 6, 7, 8].map((n) => `enseignant${n}`)];
const COMPTES = ["directeur", "prefet", "comptable", ...ENSEIGNANTS, "parent", "parent2", "eleve"];

/** Toutes les réponses reçues, contrôlées après la mesure pour ne pas la fausser. */
const reponses = [];

// Personnes et requêtes ------------------------------------------------------

function personne(ecole, nom, rang) {
  return {
    ecole,
    email: `${nom}@${ecole.domaine}`,
    adresse: `127.0.${ecole.rang}.${rang + 10}`,
    agent: new http.Agent({ keepAlive: true }),
  };
}

function envoyer(qui, methode, chemin, corps, { adresse = qui.adresse, agent = qui.agent, entetes = {} } = {}) {
  const contenu = corps === undefined ? undefined : JSON.stringify(corps);
  return new Promise((resoudre) => {
    const debut = performance.now();
    const conclure = (statut, texte, recus = {}) => {
      const reponse = { ecole: qui.ecole, chemin, statut, texte, entetes: recus, duree: performance.now() - debut };
      reponses.push(reponse);
      resoudre(reponse);
    };
    const requete = http.request(
      {
        host: api.hostname,
        port: api.port,
        method: methode,
        path: `/api/v1${chemin}`,
        agent,
        localAddress: adresse,
        headers: {
          "user-agent": "SaasEtablissement/charge",
          ...(contenu && { "content-type": "application/json", "content-length": Buffer.byteLength(contenu) }),
          ...(qui.jeton && { authorization: `Bearer ${qui.jeton}` }),
          ...entetes,
        },
      },
      (reponse) => {
        const morceaux = [];
        reponse.on("data", (morceau) => morceaux.push(morceau));
        reponse.on("end", () =>
          conclure(reponse.statusCode, Buffer.concat(morceaux).toString("utf8"), reponse.headers),
        );
        reponse.on("error", (erreur) => conclure(0, erreur.message));
      },
    );
    requete.on("error", (erreur) => conclure(0, erreur.code ?? erreur.message));
    requete.setTimeout(35_000, () => requete.destroy(new Error("sans réponse après 35 s")));
    requete.end(contenu);
  });
}

async function lire(qui, chemin) {
  const reponse = await envoyer(qui, "GET", chemin);
  if (reponse.statut !== 200) throw new Error(`${qui.email} ${chemin} : ${reponse.statut} ${reponse.texte}`);
  return JSON.parse(reponse.texte);
}

const connecter = (qui) => envoyer({ ...qui, jeton: undefined }, "POST", "/auth/login", { email: qui.email, password: motDePasse });

/** Première connexion d'une personne ; le comptable y active son second facteur. */
async function ouvrirSession(qui) {
  const recue = await connecter(qui);
  if (recue.statut !== 200) throw new Error(`Connexion de ${qui.email} : ${recue.statut} ${recue.texte}`);
  const connexion = JSON.parse(recue.texte);
  if (!connexion.mfa_enrollment_required) return connexion;
  const poster = async (chemin, corps) => {
    const reponse = await envoyer(qui, "POST", `/auth/mfa/${chemin}`, corps);
    if (reponse.statut !== 200) throw new Error(`${chemin} de ${qui.email} : ${reponse.statut} ${reponse.texte}`);
    return JSON.parse(reponse.texte);
  };
  const enrollment_ticket = connexion.mfa_enrollment_ticket;
  const { manual_key } = await poster("enroll", { enrollment_ticket });
  return poster("confirm", { enrollment_ticket, code: codeTotp(manual_key) });
}

// Préparation ----------------------------------------------------------------

async function ouvrirEcole(rang) {
  const code = rang === 1 ? "demo" : `demo${rang}`;
  const ecole = { rang, code, domaine: `${code}.rdc`, comptes: {} };
  for (const [n, nom] of COMPTES.entries()) {
    const qui = personne(ecole, nom, n);
    const session = await ouvrirSession(qui);
    qui.jeton = session.access_token;
    ecole.id = session.tenant.tenant_id;
    ecole.comptes[nom] = qui;
  }
  const { prefet, comptable } = ecole.comptes;

  ecole.evaluations = [];
  for (const nom of ENSEIGNANTS) {
    const { items } = await lire(ecole.comptes[nom], "/assessment/evaluations?status=open&page_size=100");
    for (const evaluation of items.filter((e) => e.editable)) {
      ecole.evaluations.push({ qui: ecole.comptes[nom], id: evaluation.id, maximum: Number(evaluation.max_score) });
    }
  }

  const classes = (await lire(prefet, "/academics/classes")).items;
  const annee = (await lire(prefet, "/academics/years")).items.find((a) => a.status === "active");
  const periodes = annee.periods.filter((p) => p.period_type === "term" && p.status !== "planned");
  ecole.lots = periodes.flatMap((p) => classes.map((c) => ({ class_id: c.id, period_id: p.id })));

  const mode = (await lire(comptable, "/finance/payment-methods")).items.find((m) => m.kind === "cash");
  const caisse = (await lire(comptable, "/finance/cash-registers")).items.find((c) => c.currency === "USD");
  const ouverture = { cash_register_id: caisse.id, opening_balance_minor: 0 };
  const ouverte = await envoyer(comptable, "POST", "/finance/cash-sessions/open", ouverture);
  // 409 : la caisse est restée ouverte après une passe précédente sur la même base.
  if (![201, 409].includes(ouverte.statut)) throw new Error(`Caisse : ${ouverte.statut} ${ouverte.texte}`);
  const factures = (await lire(comptable, "/finance/invoices?currency=USD&page_size=100")).items;
  ecole.encaissements = factures
    .filter((f) => ["issued", "partially_paid"].includes(f.status) && f.balance_minor >= 1_000)
    .map((f) => ({
      student_id: f.student.id,
      amount_minor: 100,
      currency: "USD",
      payment_method_id: mode.id,
      cash_register_id: caisse.id,
      payer_name: "Essai de charge",
      allocations: [{ invoice_id: f.id, amount_invoice_minor: 100 }],
    }));
  for (const liste of ["evaluations", "lots", "encaissements"]) {
    if (ecole[liste].length === 0) throw new Error(`${code} : rien à jouer pour « ${liste} ».`);
  }
  return ecole;
}

// Scénarios ------------------------------------------------------------------

const mesures = [];
async function mesurer(scenario, genre, attendu, demande) {
  const reponse = await demande;
  // Une note en conflit n'empêche pas les autres : le statut ne la montre pas.
  const juste = reponse.statut === attendu && !/"conflict_count":[1-9]/.test(reponse.texte);
  mesures.push({ scenario, genre, juste, reponse });
  return reponse;
}
const parmi = (liste, n) => liste[n % liste.length];
const consulter = (scenario, qui, chemin) => mesurer(scenario, "lecture", 200, envoyer(qui, "GET", chemin));

/** `part` : poids dans une journée ordinaire, où l'on lit bien plus qu'on n'écrit. */
const SCENARIOS = [
  {
    part: 8,
    jouer: ({ comptes }, n) => consulter("Liste des élèves", comptes.directeur, `/students?page=${1 + (n % 6)}&page_size=25`),
  },
  {
    part: 6,
    jouer: ({ comptes }, n) =>
      consulter("Liste des factures", comptes.comptable, `/finance/invoices?page=${1 + (n % 5)}&page_size=25`),
  },
  {
    part: 5,
    jouer: ({ comptes }, n) =>
      consulter("Liste des évaluations", comptes[parmi(ENSEIGNANTS, n)], "/assessment/evaluations?page_size=25"),
  },
  {
    part: 4,
    jouer: ({ comptes }, n) =>
      consulter("Notifications", comptes[parmi(["parent", "parent2", "eleve"], n)], "/notifications?page_size=25"),
  },
  {
    part: 2,
    jouer: ({ comptes }, n) => mesurer("Connexion", "écriture", 200, connecter(comptes[parmi(COMPTES, n)])),
  },
  {
    // Ouvrir la feuille, puis enregistrer toute la classe : deux requêtes.
    part: 2,
    async jouer({ evaluations }, n) {
      const { qui, id, maximum } = parmi(evaluations, n);
      const chemin = `/assessment/evaluations/${id}/marks`;
      const feuille = await consulter("Feuille de notes", qui, chemin);
      if (feuille.statut !== 200) return;
      const marks = JSON.parse(feuille.texte)
        .marks.filter((note) => note.enrolled)
        .map((note, rang) => ({
          enrollment_id: note.enrollment_id,
          score: String((n + rang) % (maximum + 1)),
          is_absent: false,
          version: note.version,
        }));
      await mesurer("Saisie des notes", "écriture", 200, envoyer(qui, "PUT", chemin, { marks }));
    },
  },
  {
    // Une classe et une période à la fois : ses résultats, puis tous ses bulletins.
    part: 1,
    async jouer({ comptes: { prefet }, lots }, n) {
      const lot = parmi(lots, n);
      const calcul = envoyer(prefet, "POST", "/assessment/results/compute", lot);
      await mesurer("Résultats d'une classe", "écriture", 200, calcul);
      const generation = envoyer(prefet, "POST", "/report-cards/generate", { ...lot, allow_open_period: true });
      await mesurer("Bulletins d'une classe", "écriture", 200, generation);
    },
  },
  {
    part: 2,
    jouer: ({ comptes, encaissements }, n) =>
      mesurer(
        "Encaissement",
        "écriture",
        201,
        envoyer(comptes.comptable, "POST", "/finance/payments", parmi(encaissements, n), {
          entetes: { "idempotency-key": randomUUID() },
        }),
      ),
  },
];

/** Un scénario de poids 4 revient quatre fois par cycle, à intervalles réguliers. */
const CYCLE = SCENARIOS.flatMap((scenario) =>
  Array.from({ length: scenario.part }, (_, n) => ({ scenario, rang: (n + 0.5) / scenario.part })),
)
  .sort((a, b) => a.rang - b.rang)
  .map(({ scenario }) => scenario);

async function charger(ecoles) {
  const fois = new Map(SCENARIOS.map((scenario) => [scenario, 0]));
  const enCours = [];
  const depart = performance.now();
  let retard = 0;
  for (let n = 0; n < Math.round(duree * debit); n += 1) {
    const prevu = depart + (n * 1000) / debit;
    await attendre(Math.max(0, prevu - performance.now()));
    retard = Math.max(retard, performance.now() - prevu);
    const scenario = parmi(CYCLE, n);
    const rang = fois.get(scenario);
    fois.set(scenario, rang + 1);
    for (const ecole of ecoles) enCours.push(scenario.jouer(ecole, rang));
  }
  await Promise.all(enCours);
  return { secondes: (performance.now() - depart) / 1000, retard };
}

// Contrôles ------------------------------------------------------------------

/** Une donnée d'une autre école : son identifiant, son adresse, ou un total qui compte les siennes. */
function chercherFuites(ecoles) {
  const proprietaire = new Map();
  const effectifs = new Map();
  if (options.identifiants) {
    for (const ligne of readFileSync(options.identifiants, "utf8").split(/\r?\n/).filter(Boolean)) {
      const [ecole, identifiant, table] = ligne.split(" ");
      proprietaire.set(identifiant, ecole);
      effectifs.set(`${ecole} ${table}`, (effectifs.get(`${ecole} ${table}`) ?? 0) + 1);
    }
  }
  const connus = proprietaire.size;
  const fuites = [];
  let controles = 0;
  for (const { ecole, chemin, texte } of reponses) {
    const signaler = (quoi) => fuites.push({ ecole: ecole.code, chemin, quoi });
    for (const identifiant of texte.match(/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}/g) ?? []) {
      controles += 1;
      const a = proprietaire.get(identifiant);
      // Créé pendant l'essai : il appartient à la première école qui le reçoit.
      if (a === undefined) proprietaire.set(identifiant, ecole.id);
      else if (a !== ecole.id) signaler(`identifiant ${identifiant}`);
    }
    for (const [adresse, domaine] of texte.matchAll(/[\w.]+@(demo\d*\.rdc)/g)) {
      if (domaine !== ecole.domaine) signaler(`adresse ${adresse}`);
    }
    const table = { "/students?": "students", "/finance/invoices?page=": "invoices" };
    for (const [debut, nom] of Object.entries(table)) {
      const attendu = effectifs.get(`${ecole.id} ${nom}`);
      if (attendu === undefined || !chemin.startsWith(debut) || !texte.startsWith("{")) continue;
      const { total } = JSON.parse(texte);
      if (total !== undefined && total !== attendu) signaler(`total ${total} au lieu de ${attendu}`);
    }
  }
  return { reponses: reponses.length, identifiants_connus: connus, identifiants_controles: controles, ecoles: ecoles.length, fuites };
}

/** Une personne qui change d'adresse à chaque requête, puis une adresse qui essaie de faux mots de passe. */
async function eprouverLimites(ecoles) {
  const rafale = async (nombre, demande) => {
    const recues = [];
    let suivante = 0;
    const file = async () => {
      while (suivante < nombre) recues.push(await demande((suivante += 1)));
    };
    await Promise.all(Array.from({ length: 8 }, file));
    const refus = recues.filter((r) => r.statut === 429);
    const delais = refus.map((r) => Number(r.entetes["retry-after"]));
    return {
      envoyees: nombre,
      acceptees: recues.length - refus.length,
      refusees: refus.length,
      delai_annonce: delais.length > 0 && delais.every((s) => s >= 1 && s <= 60),
    };
  };
  const [visee, voisine] = ecoles;
  const curieux = visee.comptes.prefet;
  const personneMobile = await rafale(330, (n) =>
    envoyer(curieux, "GET", "/notifications/count", undefined, { adresse: `127.0.200.${1 + (n % 250)}`, agent: false }),
  );
  const pendantCeTemps = await envoyer(voisine.comptes.directeur, "GET", "/notifications/count");
  // Un compte différent à chaque essai : le frein par compte n'y est pour rien.
  const adresseSeule = await rafale(45, (n) =>
    envoyer({ ecole: visee }, "POST", "/auth/login", { email: `inconnu${n}@${visee.domaine}`, password: "au-hasard-2026" }, { adresse: "127.0.201.1", agent: false }),
  );
  const refusPendantLaCharge = mesures.filter((mesure) => mesure.reponse.statut === 429).length;
  return {
    refus_pendant_la_charge: refusPendantLaCharge,
    personne_qui_change_d_adresse: { limite: 300, ...personneMobile },
    faux_mots_de_passe_d_une_adresse: { limite: 30, ...adresseSeule },
    autre_ecole_servie: pendantCeTemps.statut === 200,
    tenue:
      refusPendantLaCharge === 0 &&
      pendantCeTemps.statut === 200 &&
      personneMobile.refusees > 0 && personneMobile.acceptees <= 300 && personneMobile.delai_annonce &&
      adresseSeule.refusees > 0 && adresseSeule.acceptees <= 30 && adresseSeule.delai_annonce,
  };
}

function resumer(secondes) {
  const noms = [...new Set(mesures.map((mesure) => mesure.scenario))];
  return noms
    .map((nom) => {
      const siennes = mesures.filter((mesure) => mesure.scenario === nom);
      const durees = siennes.map((mesure) => mesure.reponse.duree).sort((a, b) => a - b);
      const rang = (part) => Math.round(durees[Math.ceil(part * durees.length) - 1]);
      const erreurs = siennes.filter((mesure) => !mesure.juste);
      const { genre } = siennes[0];
      return {
        scenario: nom,
        genre,
        requetes: siennes.length,
        erreurs: erreurs.length,
        exemple_erreur: erreurs[0] && `${erreurs[0].reponse.statut} ${erreurs[0].reponse.texte.slice(0, 200)}`,
        debit_par_seconde: Number((siennes.length / secondes).toFixed(1)),
        p50_ms: rang(0.5),
        p95_ms: rang(0.95),
        p99_ms: rang(0.99),
        cible_p95_ms: CIBLES[genre],
        cible_tenue: rang(0.95) < CIBLES[genre],
      };
    })
    .sort((a, b) => b.genre.localeCompare(a.genre));
}

function enMarkdown(r) {
  const oui = (juste) => (juste ? "oui" : "**non**");
  const production = r.executable === "production";
  return `# Essai de charge du ${r.date.slice(0, 10)} à ${r.date.slice(11, 16)} UTC

- Exécutable : **${r.executable}**${production ? "" : " — ces temps ne valent pas mesure, seulement preuve que l'outil marche"}.
- ${r.ecoles} écoles en même temps, ${r.debit_par_ecole} actions par seconde et par école pendant ${r.duree_s} s ; ${r.coeurs} cœurs, partagés avec PostgreSQL et l'outil.
- Retard d'envoi de l'outil : ${r.retard_outil_ms} ms au plus${r.retard_outil_ms > RETARD_MAX ? " — **machine trop occupée pour mesurer, à refaire au calme**" : ""}.

| Scénario | Genre | Requêtes | Erreurs | Débit | p50 | p95 | p99 | Cible p95 | Tenue |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|
${r.scenarios
  .map(
    (s) =>
      `| ${s.scenario} | ${s.genre} | ${s.requetes} | ${s.erreurs} | ${s.debit_par_seconde}/s | ${s.p50_ms} ms | ${s.p95_ms} ms | ${s.p99_ms} ms | ${s.cible_p95_ms} ms | ${oui(s.cible_tenue)} |`,
  )
  .join("\n")}

- **Données d'une autre école** : ${r.cloisonnement.fuites.length} dans ${r.cloisonnement.reponses} réponses (${r.cloisonnement.identifiants_controles} identifiants relus, ${r.cloisonnement.identifiants_connus} connus d'avance).
- **Limite de débit** : ${r.limitation.refus_pendant_la_charge} refus pendant la charge. Une personne qui change d'adresse à chaque requête : ${r.limitation.personne_qui_change_d_adresse.acceptees} acceptées sur ${r.limitation.personne_qui_change_d_adresse.envoyees} (300 au plus). Une adresse qui essaie de faux mots de passe : ${r.limitation.faux_mots_de_passe_d_une_adresse.acceptees} sur ${r.limitation.faux_mots_de_passe_d_une_adresse.envoyees} (30 au plus). Autre école servie pendant ce temps : ${oui(r.limitation.autre_ecole_servie)}.
- **Verdict** : ${r.verdict}.
${r.cloisonnement.fuites.slice(0, 5).map((f) => `- Fuite : ${f.ecole} a reçu ${f.quoi} par \`${f.chemin}\`\n`).join("")}${r.scenarios
  .filter((s) => s.exemple_erreur)
  .map((s) => `- Erreur, ${s.scenario} : \`${s.exemple_erreur}\`\n`)
  .join("")}`;
}

// Passe ----------------------------------------------------------------------

const debutPasse = performance.now();
const ecoles = await Promise.all(Array.from({ length: nombreEcoles }, (_, n) => ouvrirEcole(n + 1)));
const { secondes, retard } = await charger(ecoles);
const limitation = await eprouverLimites(ecoles);
const scenarios = resumer(secondes);
const cloisonnement = chercherFuites(ecoles);

const justes = scenarios.every((s) => s.erreurs === 0) && cloisonnement.fuites.length === 0 && limitation.tenue;
const cibles = scenarios.every((s) => s.cible_tenue);
const resultat = {
  date: new Date().toISOString(),
  api: options.api,
  executable: options.executable,
  coeurs: cpus().length,
  ecoles: nombreEcoles,
  duree_s: duree,
  debit_par_ecole: debit,
  passe_s: Math.round((performance.now() - debutPasse) / 1000),
  retard_outil_ms: Math.round(retard),
  scenarios,
  cloisonnement: { ...cloisonnement, fuites: cloisonnement.fuites.slice(0, 50) },
  limitation,
  verdict: !justes ? "à corriger" : cibles ? "cibles tenues" : "cibles manquées",
};
mkdirSync(options.sortie, { recursive: true });
writeFileSync(join(options.sortie, "charge.json"), `${JSON.stringify(resultat, null, 2)}\n`);
const markdown = enMarkdown(resultat);
writeFileSync(join(options.sortie, "charge.md"), markdown);
console.log(markdown);
process.exit(justes && (cibles || options.executable !== "production") ? 0 : 1);
