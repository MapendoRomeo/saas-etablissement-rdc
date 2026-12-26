/**
 * Ce qu'une route attend, lu dans la signature de la fonction qui répond : les
 * structures `serde` deviennent des schémas JSON ou des paramètres d'adresse.
 * Un type ou un attribut que cette lecture ne connaît pas l'arrête.
 */

import { arreter, deplier, finDuBloc, lireCrate, trouver } from "./lecture-code.mjs";

// ---------------------------------------------------------------- découpage

/** Morceaux séparés par des virgules hors parenthèses : `[début, fin]` dans `os`. */
function decouper(os, debut, fin) {
  const morceaux = [];
  let profondeur = 0;
  let depart = debut;
  for (let i = debut; i <= fin; i += 1) {
    if (i === fin || (os[i] === "," && profondeur === 0)) {
      if (os.slice(depart, i).trim()) morceaux.push([depart, i]);
      depart = i + 1;
    } else if ("([{<".includes(os[i])) profondeur += 1;
    else if (")]}".includes(os[i]) || (os[i] === ">" && !"-=".includes(os[i - 1]))) profondeur -= 1;
  }
  return morceaux;
}

const morceaux = (texte) => decouper(texte, 0, texte.length).map(([a, b]) => texte.slice(a, b).trim());

/** `Option<Vec<Uuid>>` → `{ nom: "Option", args: [{ nom: "Vec", … }] }`. */
function analyserType(texte) {
  const propre = texte.replace(/&(?:'\w+\s*)?(?:mut\s+)?/g, "").replace(/\s+/g, "");
  if (propre.startsWith("(")) return { nom: "(…)", args: morceaux(propre.slice(1, -1)).map(analyserType) };
  if (propre.startsWith("[")) return { nom: "Vec", args: [analyserType(propre.slice(1, -1).split(";")[0])] };
  const ouverture = propre.indexOf("<");
  if (ouverture === -1) return { nom: propre, args: [] };
  return {
    nom: propre.slice(0, ouverture),
    args: morceaux(propre.slice(ouverture + 1, -1)).filter((a) => !a.startsWith("'")).map(analyserType),
  };
}

/** Commentaires `///` et attributs `serde` écrits juste avant un élément. */
function entete(module, fin) {
  const avant = module.os.slice(0, fin);
  const debut = Math.max(avant.lastIndexOf("}"), avant.lastIndexOf(";"), avant.lastIndexOf("{")) + 1;
  return lireEntete(module.source.slice(debut, fin), module.os.slice(debut, fin));
}

function lireEntete(source, os) {
  const doc = [...source.matchAll(/^\s*\/\/\/ ?(.*)$/gm)].map(([, ligne]) => ligne.trimEnd());
  const serde = {};
  for (const attribut of os.matchAll(/#\[\s*serde\s*\(/g)) {
    const ouverture = attribut.index + attribut[0].length - 1;
    const fermeture = finDuBloc(os, ouverture, "(", ")");
    for (const [a, b] of decouper(os, ouverture + 1, fermeture)) {
      const [, cle, valeur] = /^\s*(\w+)\s*(?:=\s*"([^"]*)")?\s*$/.exec(source.slice(a, b)) ?? [];
      if (!cle) arreter(`attribut serde illisible : ${source.slice(a, b).trim()}`);
      serde[cle] = valeur ?? true;
    }
  }
  const derives = [...source.matchAll(/#\[\s*derive\s*\(([\s\S]*?)\)\s*\]/g)].map(([, liste]) => liste).join(",");
  return { doc: doc.join("\n").trim(), serde, derives };
}

// ------------------------------------------------------------------- types

const entier = (format, mini) => ({ type: "integer", format, ...(mini === undefined ? {} : { minimum: mini }) });

const SIMPLES = {
  String: { type: "string" },
  str: { type: "string" },
  Uuid: { type: "string", format: "uuid" },
  NaiveDate: { type: "string", format: "date" },
  NaiveTime: { type: "string", pattern: "^\\d{2}:\\d{2}(:\\d{2})?$" },
  DateTime: { type: "string", format: "date-time" },
  // Un décimal se lit en chaîne ou en nombre (contrats-modules.md § 2).
  Decimal: { type: ["string", "number"], format: "decimal" },
  bool: { type: "boolean" },
  i16: entier("int32"),
  i32: entier("int32"),
  i64: entier("int64"),
  u8: entier("int32", 0),
  u16: entier("int32", 0),
  u32: entier("int64", 0),
  u64: entier("int64", 0),
  usize: entier("int64", 0),
  f64: { type: "number" },
};

/**
 * Champs reçus en JSON libre (`Value`), que le code relit ensuite lui-même : le
 * type qu'il en attend. Un champ libre qui manque ici arrête l'outil.
 */
const RELUS = {
  "academic.cours.SaisieAjout.coefficient": ["Decimal"],
  "academic.cours.SaisieAjout.weekly_hours": ["Decimal"],
  "academic.cours.SaisieCours.coefficient_override": ["Decimal"],
  "academic.cours.SaisieCours.weekly_hours_override": ["Decimal"],
  "academic.matieres.SaisieMatiere.default_coefficient": ["Decimal"],
  "academic.matieres.SaisieMatiere.weekly_hours": ["Decimal"],
  "academic.offres.LigneOffre.coefficient": ["Decimal"],
  "academic.offres.LigneOffre.weekly_hours": ["Decimal"],
  "sync.push.Lot.mutations": ["socle::synchro::Mutation"],
  "socle.synchro.Mutation.payload": ["module_attendance::synchro::Charge", "module_assessment::mutation::NoteHorsLigne"],
};

/**
 * Corps et filtres lus clé par clé (`payload.get("email")`), sans structure :
 * `!` marque une clé obligatoire. Le code dit quelles clés il lit ; la moindre
 * différence avec cette liste arrête l'outil.
 */
const LUS_PAR_CLE = {
  "auth::connecter": "email! password!",
  "session::selectionner_etablissement": "selection_ticket! tenant_id!",
  "session::basculer_etablissement": "tenant_id!",
  "session::rafraichir_session": "refresh_token!",
  "email_verification::verifier": "token!",
  "email_verification::renvoyer": "email!",
  "password_reset::demander_reinitialisation": "email!",
  "password_reset::reinitialiser": "token! password!",
  "mfa::demarrer_enrolement": "enrollment_ticket replace",
  "mfa::confirmer_enrolement": "enrollment_ticket code! replace",
  "mfa::verifier_mfa": "mfa_ticket! code recovery_code",
  "mfa::step_up": "password code recovery_code action",
  "iam::creer_invitation": "email! person_name roles expires_in_hours",
  "iam::renvoyer_invitation": "email expires_in_hours",
  "iam::accepter_invitation": "token! password!",
  "plateforme::creer_tenant": "name! establishment_type! country! domain! initial_admin_email! expires_in_hours",
  "plateforme::activer_tenant": "reason!",
  "plateforme::suspendre_tenant": "reason!",
  "plateforme::reactiver_tenant": "reason!",
  "plateforme::archiver_tenant": "reason!",
  "etablissement::mettre_a_jour_niveaux_enseignement": "levels! version",
  "roles_personnalises::creer_role_personnalise": "code! name! description! permissions! scopes",
  "roles_personnalises::modifier_role_personnalise": "code name! description! permissions! scopes version",
  "attributions_roles::attribuer_role_membre": "role_code custom_role_id scopes",
  "roles_personnalises::lister_roles_personnalises": "scope_type scope_id",
  "roles_personnalises::supprimer_role_personnalise": "confirmer",
  "audit::lister_evenements": "action actor_user_id resource_type resource_id target_user_id from to result page page_size",
  "audit::exporter_evenements":
    "format action actor_user_id resource_type resource_id target_user_id from to result page page_size",
  "attributions_roles::changer_portee_role_membre": "scopes version",
  "notes::lire": "period_id",
  "presences::lire": "from to",
  "accueil::lire": "year_id class_id period_id from to currency payment_method_id run_id employee_id function status",
  "export::lire": "year_id class_id period_id from to currency payment_method_id run_id employee_id expiring_page function status",
  "export::exporter": "format table year_id class_id period_id from to currency payment_method_id run_id employee_id function status",
};

/** Où vaut un rôle. */
const PORTEES = {
  type: "array",
  items: {
    type: "object",
    properties: { type: { type: "string", parmi: ["iam", "education_level"] }, id: { type: ["string", "null"], format: "uuid" } },
    required: ["type"],
  },
  description: "Absente ou vide : tout l'établissement.",
};

/** Type d'une clé lue à la main ; un texte sinon. `parmi` : une valeur connue du groupe, lu dans le code. */
const TYPES_DES_CLES = {
  email: { type: "string", format: "email" },
  initial_admin_email: { type: "string", format: "email" },
  password: { type: "string", format: "password" },
  enrollment_ticket: { type: "string", description: "Remis par la connexion ; inutile avec une session ouverte." },
  replace: { type: "boolean", description: "Vrai pour remplacer le second facteur en place." },
  recovery_code: { type: "string", description: "Code de secours, à la place de `code`." },
  expires_in_hours: { type: "integer" },
  page: { type: "integer", minimum: 1, default: 1 },
  page_size: { type: "integer", minimum: 1 },
  from: { type: "string", format: "date" },
  to: { type: "string", format: "date" },
  permissions: { type: "array", items: { type: "string" }, minItems: 1 },
  levels: { type: "array", items: { type: "string", parmi: ["socle", "maternelle"] }, minItems: 1 },
  scopes: PORTEES,
  roles: {
    type: "array",
    items: { type: "object", properties: { role_code: { type: "string" }, scopes: PORTEES }, required: ["role_code"] },
    minItems: 1,
    description: "Rôles promis, chacun avec sa portée. Sans elle, `role_code` et `scopes` se lisent à la racine.",
  },
  scope_type: { type: "string", parmi: ["iam", "education_level"] },
  establishment_type: { type: "string", parmi: ["socle", "mixte"] },
  result: { type: "string", parmi: ["socle", "refused"] },
  format: { type: "string", parmi: ["module-reporting", "csv"], default: "csv" },
  "audit::exporter_evenements.format": { type: "string", enum: ["csv", "xlsx"], default: "csv" },
  "module-reporting.status": {
    type: "string",
    enum: ["calculated", "approved", "partially_paid", "paid", "closed", "cancelled", "applied"],
    description: "État d'un cycle, pour le rapport de paie.",
  },
  "module-reporting.function": { type: "string", description: "Fonction de l'employé, pour les rapports de paie et du personnel." },
  "module-reporting.expiring_page": { type: "integer", minimum: 1, default: 1, description: "Page des contrats qui se terminent." },
  version: { type: "integer", description: "Version lue. `409 VERSION_CONFLICT` si une autre personne a enregistré entre-temps." },
  currency: { type: "string", parmi: ["kernel", "CDF"] },
  confirmer: { type: "string", description: "Code du rôle, pour supprimer un rôle encore utilisé." },
};
const PERIODE_OU_ANNEE = { type: "string", description: "Identifiant d'une période, ou `annual`." };

/** Morceau de chemin qui n'est pas un identifiant : une valeur connue de son groupe. */
const CHOIX_DU_CHEMIN = { report: "enrollments", genre: "logo", transition: "reactivate", decision: "approve", token: null, code: null };

const CASSES = {
  lowercase: (nom) => nom.toLowerCase(),
  UPPERCASE: (nom) => nom.toUpperCase(),
  snake_case: (nom) => nom.replace(/(?<=.)([A-Z])/g, "_$1").toLowerCase(),
  "kebab-case": (nom) => nom.replace(/(?<=.)([A-Z])/g, "-$1").toLowerCase(),
  SCREAMING_SNAKE_CASE: (nom) => nom.replace(/(?<=.)([A-Z])/g, "_$1").toUpperCase(),
};

const SERDE_CONNU = new Set([
  "default", "deserialize_with", "flatten", "rename", "rename_all", "skip", "skip_serializing_if", "deny_unknown_fields",
]);

/** `null` accepté en plus. */
function nullable(schema) {
  if (schema.$ref) return { anyOf: [schema, { type: "null" }] };
  return { ...schema, type: [schema.type, "null"].flat() };
}

export function lecteurDeSaisies(crates) {
  const composants = new Map();
  const enCours = new Set();

  const crateNomme = (nom) => {
    const voulu = nom.replaceAll("_", "-");
    if (!crates.has(voulu)) crates.set(voulu, lireCrate(voulu));
    return crates.get(voulu);
  };

  const importsDe = (module) =>
    (module.usages ??= new Map(
      [...module.os.matchAll(/\buse\s+([^;]+);/g)].flatMap(([, chemins]) =>
        deplier(chemins.replace(/\s+as\s+/g, "@").replace(/\s+/g, "")).map((complet) => {
          const segments = complet.split("::");
          const [origine, alias] = segments.at(-1).split("@");
          return [alias ?? origine, [...segments.slice(0, -1), origine]];
        }),
      ),
    ));

  /** Où un type est défini : `[crate, module, nom, position]`. */
  function definition(crate, module, segments, vus = 0) {
    const nom = segments.at(-1);
    const chemin = segments.slice(0, -1);
    if (vus > 6) return null;
    if (chemin.length === 0) {
      const position = module.os.search(new RegExp(`\\b(?:struct|enum|type)\\s+${nom}\\b`));
      if (position !== -1) return [crate, module, nom, position];
      const importe = importsDe(module).get(nom);
      return importe && importe.length > 1 ? definition(crate, module, importe, vus + 1) : null;
    }
    const [tete, ...reste] = chemin;
    const ici = module.nom === "lib" ? [] : module.nom.split("::");
    let cible = crate;
    let base;
    if (tete === "crate") base = reste;
    else if (tete === "self") base = [...ici, ...reste];
    else if (tete === "super") base = [...ici.slice(0, -1), ...reste];
    else if (crate.modules.has([...ici, tete].join("::"))) base = [...ici, ...chemin];
    else if (crate.modules.has(tete)) base = chemin;
    else if (importsDe(module).has(tete)) {
      return definition(crate, module, [...importsDe(module).get(tete), ...reste, nom], vus + 1);
    } else if (/^(socle|kernel|iam|edition|tenant_db|module_\w+)$/.test(tete)) {
      cible = crateNomme(tete);
      base = reste;
    } else return null;
    const suivant = cible.modules.get(base.join("::") || "lib");
    return suivant ? definition(cible, suivant, [nom], vus + 1) : null;
  }

  /** Valeur d'une fonction `default = "…"` qui rend une constante. */
  function valeurParDefaut(module, nom) {
    const corps = module.fonctions.get(nom)?.source.slice(1).trim();
    const texte = /^[A-Z][A-Z0-9_]*$/.test(corps ?? "") ? module.constantes.get(corps)?.trim() : corps;
    if (/^(true|false|-?\d[\d_]*)$/.test(texte ?? "")) return JSON.parse(texte.replaceAll("_", ""));
    return /^"([^"\\]*)"(?:\.(?:to_string|into|to_owned)\(\))?$/.exec(texte ?? "")?.[1];
  }

  const cleDe = (crate, module, nom) =>
    [crate.nom.replace(/^module-/, ""), ...(module.nom === "lib" ? [] : module.nom.split("::")), nom].join(".");

  /** Champs d'une structure, dans l'ordre du code. */
  function champs(crate, module, nom, position) {
    const { serde } = entete(module, position);
    for (const cle of Object.keys(serde)) {
      if (!SERDE_CONNU.has(cle)) arreter(`attribut serde inconnu sur ${nom} (${module.chemin}) : ${cle}`);
    }
    const ouverture = module.os.indexOf("{", position);
    const fermeture = finDuBloc(module.os, ouverture, "{", "}");
    const liste = [];
    for (const [a, b] of decouper(module.os, ouverture + 1, fermeture)) {
      const declare = /(?:^|\s)(?:pub(?:\([^)]*\))?\s+)?(?:r#)?(\w+)\s*:\s*([^:][\s\S]*)$/.exec(
        module.os.slice(a, b).replace(/#\[[\s\S]*?\]/g, (attribut) => " ".repeat(attribut.length)),
      );
      if (!declare) arreter(`champ illisible dans ${nom} (${module.chemin}) : ${module.source.slice(a, b).trim()}`);
      const propre = lireEntete(module.source.slice(a, b), module.os.slice(a, b));
      for (const cle of Object.keys(propre.serde)) {
        if (!SERDE_CONNU.has(cle)) arreter(`attribut serde inconnu sur ${nom}.${declare[1]} (${module.chemin}) : ${cle}`);
      }
      if (propre.serde.skip) continue;
      const type = analyserType(declare[2]);
      if (propre.serde.flatten) {
        const lieu = definition(crate, module, type.nom.split("::"));
        if (!lieu) arreter(`type aplati introuvable : ${type.nom} (${module.chemin})`);
        liste.push(...champs(...lieu));
        continue;
      }
      let interne = type;
      let facultatif = Boolean(serde.default ?? propre.serde.default);
      let nul = false;
      let doc = propre.doc;
      while (interne.nom === "Option") {
        if (interne.args[0].nom === "Option" && !doc) doc = "Absent : inchangé ; nul : effacé.";
        interne = interne.args[0];
        facultatif = true;
        nul = true;
      }
      let schema = schemaDe(crate, module, interne, RELUS[`${cleDe(crate, module, nom)}.${declare[1]}`]);
      // `facultatif` lit la valeur dans une chaîne, où le vide vaut « absent ».
      if (propre.serde.deserialize_with === "facultatif" && Array.isArray(schema.type)) schema = { ...schema, type: "string" };
      const defaut = typeof propre.serde.default === "string"
        ? valeurParDefaut(module, propre.serde.default)
        : propre.serde.default && interne.nom === "bool" && !nul ? false : undefined;
      if (defaut !== undefined) schema = schema.$ref ? { allOf: [schema], default: defaut } : { ...schema, default: defaut };
      const casse = CASSES[serde.rename_all] ?? ((texte) => texte);
      liste.push({
        nom: propre.serde.rename ?? casse(declare[1]),
        schema,
        nul,
        requis: !facultatif,
        doc: doc.replaceAll("\n", " ") || (/_minor$/.test(declare[1]) ? "Montant en unité mineure de sa devise." : ""),
      });
    }
    return liste;
  }

  function schemaDe(crate, module, type, relu) {
    const court = type.nom.split("::").at(-1);
    if (court === "Value") {
      if (!relu) arreter(`un champ JSON libre ne dit pas ce qu'il accepte (${module.chemin}) : complétez RELUS dans scripts/api/saisies.mjs.`);
      const choix = relu.map((nom) => schemaDe(crate, module, { nom, args: [] }));
      return choix.length === 1 ? choix[0] : { oneOf: choix };
    }
    if (court === "Option") return nullable(schemaDe(crate, module, type.args[0], relu));
    if (/^(Vec|HashSet|BTreeSet)$/.test(court)) return { type: "array", items: schemaDe(crate, module, type.args[0], relu) };
    if (/^(HashMap|BTreeMap)$/.test(court)) {
      return { type: "object", additionalProperties: schemaDe(crate, module, type.args[1]) };
    }
    if (court === "Map") return { type: "object" };
    if (/^(Box|Cow|Arc)$/.test(court)) return schemaDe(crate, module, type.args[0]);
    const lieu = definition(crate, module, type.nom.split("::"));
    if (!lieu) {
      if (court in SIMPLES) return { ...SIMPLES[court] };
      arreter(`type ${type.nom} inconnu (${module.chemin}). Ajoutez-le à scripts/api/saisies.mjs.`);
    }
    return composant(...lieu);
  }

  /** Une structure ou une énumération devient un composant nommé d'après son fichier. */
  function composant(crate, module, nom, position) {
    const genre = /\b(struct|enum|type)\s+$/.exec(module.os.slice(0, module.os.indexOf(nom, position)))?.[1];
    if (genre === "type") {
      const [, cible] = /=\s*([^;]+);/.exec(module.os.slice(position)) ?? [];
      return schemaDe(crate, module, analyserType(cible));
    }
    const cle = cleDe(crate, module, nom);
    const reference = { $ref: `#/components/schemas/${cle}` };
    if (composants.has(cle) || enCours.has(cle)) return reference;
    const { doc, serde, derives } = entete(module, position);
    if (!/\bDeserialize\b/.test(derives)) {
      arreter(`${nom} (${module.chemin}) n'est pas lu par serde : son format est inconnu.`);
    }
    // `struct Jeton(String)` : serde n'y voit que la valeur.
    const [, seul] = /^\s*\(\s*(?:pub\s+)?([^,()]+)\)/.exec(module.os.slice(module.os.indexOf(nom, position) + nom.length)) ?? [];
    if (seul) return schemaDe(crate, module, analyserType(seul));
    enCours.add(cle);
    composants.set(cle, genre === "enum" ? enumeration(module, nom, position, serde, doc) : objet(champs(crate, module, nom, position), doc));
    return reference;
  }

  function enumeration(module, nom, position, serde, doc) {
    const ouverture = module.os.indexOf("{", position);
    const casse = serde.rename_all === undefined ? (texte) => texte : CASSES[serde.rename_all];
    const valeurs = decouper(module.os, ouverture + 1, finDuBloc(module.os, ouverture, "{", "}")).map(([a, b]) => {
      const { serde: propre } = lireEntete(module.source.slice(a, b), module.os.slice(a, b));
      const variante = /^\s*(\w+)\s*(?:=\s*\S+)?\s*$/.exec(module.os.slice(a, b).replace(/#\[[\s\S]*?\]/g, " "))?.[1];
      if (!variante || !casse) arreter(`énumération ${nom} illisible (${module.chemin}).`);
      return propre.rename ?? casse(variante);
    });
    return { ...(doc ? { description: doc.replaceAll("\n", " ") } : {}), type: "string", enum: valeurs };
  }

  // ------------------------------------------------- saisies lues clé par clé

  /** Fonction appelée, avec le nom de ses paramètres : `Type::nom` ou `nom`. */
  function fonction(crate, module, reference) {
    const segments = reference.split("::");
    const nom = segments.at(-1);
    let lieu;
    let zone = [0, undefined];
    if (/^[A-Z]/.test(segments.at(-2) ?? "")) {
      const type = definition(crate, module, segments.slice(0, -1));
      if (!type) return null;
      lieu = type;
      const bloc = [...type[1].os.matchAll(new RegExp(`^impl(?:<[^>]*>)?\\s+${type[2]}\\s*\\{`, "gm"))]
        .map((m) => [m.index, finDuBloc(type[1].os, m.index + m[0].length - 1, "{", "}")])
        .find(([a, b]) => new RegExp(`\\bfn\\s+${nom}\\b`).test(type[1].os.slice(a, b)));
      if (!bloc) return null;
      zone = bloc;
    } else {
      lieu = trouver(crates, crate, module, reference);
      if (!lieu) return null;
    }
    const { os, source } = lieu[1];
    const texte = os.slice(...zone);
    // La fonction du module d'abord, puis une méthode du même nom.
    const trouvee =
      new RegExp(`^(?:pub(?:\\([^)]*\\))?\\s+)?(?:async\\s+)?fn\\s+${nom}\\b[^(]*\\(`, "m").exec(texte) ??
      new RegExp(`\\bfn\\s+${nom}\\b[^(]*\\(`).exec(texte);
    if (!trouvee) return null;
    const ouverture = zone[0] + trouvee.index + trouvee[0].length - 1;
    const fermeture = finDuBloc(os, ouverture, "(", ")");
    const accolade = os.indexOf("{", fermeture);
    const fin = finDuBloc(os, accolade, "{", "}");
    return {
      crate: lieu[0],
      module: lieu[1],
      noms: decouper(os, ouverture + 1, fermeture)
        .map(([a, b]) => os.slice(a, b).trim())
        .filter((p) => !/^&?(?:mut\s+)?self$/.test(p))
        .map((p) => /^(?:mut\s+)?(\w+)\s*:/.exec(p)?.[1]),
      os: os.slice(accolade, fin),
      source: source.slice(accolade, fin),
    };
  }

  /** Clés lues dans un `Value` ou une table de textes, en suivant les appels. */
  function clesLues(lieu, variable, vues = new Set()) {
    const cles = new Set();
    const { os, source } = lieu;
    const lire = (motif) => {
      for (const trouvee of source.matchAll(motif)) if (os[trouvee.index] !== " ") cles.add(trouvee[1]);
    };
    lire(new RegExp(`\\b${variable}\\s*\\.get\\(\\s*"(\\w+)"`, "g"));
    lire(new RegExp(`\\b\\w+\\(\\s*&?${variable}\\s*,\\s*"(\\w+)"`, "g"));
    // `let lire = |champ: &str| …` puis `lire("from")`.
    for (const [, nom] of os.matchAll(/\blet\s+(?:mut\s+)?(\w+)\s*=\s*\|\s*\w+\s*:\s*&str\s*\|/g)) {
      lire(new RegExp(`\\b${nom}\\(\\s*"(\\w+)"\\s*\\)`, "g"));
    }
    for (const appel of os.matchAll(/\b((?:\w+::)*\w+)\s*\(/g)) {
      const ouverture = appel.index + appel[0].length - 1;
      const arguments_ = decouper(os, ouverture + 1, finDuBloc(os, ouverture, "(", ")"));
      const rang = arguments_.findIndex(([a, b]) => new RegExp(`^&?${variable}$`).test(os.slice(a, b).trim()));
      if (rang === -1 || vues.has(appel[1])) continue;
      vues.add(appel[1]);
      const suite = fonction(lieu.crate, lieu.module, appel[1]);
      if (suite?.noms[rang]) clesLues(suite, suite.noms[rang], vues).forEach((cle) => cles.add(cle));
    }
    return cles;
  }

  /** Textes du groupe qui contient `temoin` : constante, ou branches d'un `match`. */
  function valeursAvec(crate, temoin) {
    const textes = (texte) => [...texte.matchAll(/"([^"]*)"/g)].map(([, valeur]) => valeur);
    for (const module of crate.modules.values()) {
      for (const valeur of module.constantes.values()) {
        if (/^&?\s*\[/.test(valeur) && textes(valeur).includes(temoin)) return textes(valeur);
      }
      for (const branche of module.source.matchAll(new RegExp(`(=>\\s*)?"${temoin}"(\\s*(?:=>|\\|))?`, "g"))) {
        if (!branche[1] && !branche[2]) continue;
        let debut = branche.index;
        for (let profondeur = 0; profondeur < 1; debut -= 1) {
          if (module.os[debut] === "}") profondeur -= 1;
          if (module.os[debut] === "{") profondeur += 1;
        }
        const bloc = module.source.slice(debut + 2, finDuBloc(module.os, debut + 1, "{", "}"));
        return [...bloc.matchAll(branche[2] ? /"([^"]*)"\s*(?==>|\|)/g : /=>\s*"([^"]*)"/g)].map(([, valeur]) => valeur);
      }
    }
    return arreter(`valeurs possibles introuvables autour de « ${temoin} » dans ${crate.nom}.`);
  }

  function avecValeurs(schema) {
    if (Array.isArray(schema) || typeof schema !== "object" || schema === null) return schema;
    const { parmi, ...reste } = schema;
    const suite = Object.fromEntries(Object.entries(reste).map(([nom, valeur]) => [nom, avecValeurs(valeur)]));
    return parmi ? { ...suite, enum: valeursAvec(crateNomme(parmi[0]), parmi[1]) } : suite;
  }

  /** Champs d'une saisie lue clé par clé. */
  function parCles(crate, module, nom, variable) {
    const cle = `${module.nom.split("::").at(-1)}::${nom}`;
    const prevues = LUS_PAR_CLE[cle]?.split(" ") ?? [];
    const lues = [...clesLues(fonction(crate, module, nom), variable)].sort();
    if (lues.length === 0 || lues.join() !== prevues.map((p) => p.replace("!", "")).sort().join()) {
      arreter(`${cle} lit les clés « ${lues.join(", ")} » : mettez LUS_PAR_CLE à jour dans scripts/api/saisies.mjs.`);
    }
    return prevues.map((prevue) => {
      const champ = prevue.replace("!", "");
      const { description: doc = "", ...schema } = avecValeurs(
        TYPES_DES_CLES[`${cle}.${champ}`] ??
          TYPES_DES_CLES[`${crate.nom}.${champ}`] ??
          TYPES_DES_CLES[champ] ??
          (champ === "period_id" && crate.nom === "module-reporting" ? PERIODE_OU_ANNEE : null) ??
          (champ.endsWith("_id") ? SIMPLES.Uuid : SIMPLES.String),
      );
      return { nom: champ, schema, nul: !prevue.endsWith("!"), requis: prevue.endsWith("!"), doc };
    });
  }

  /** Schéma d'un morceau de chemin. */
  function morceauDeChemin(crate, nom, type) {
    if (type.nom.split("::").at(-1) === "Uuid" || nom === "id" || nom.endsWith("_id")) return SIMPLES.Uuid;
    if (SIMPLES[type.nom]?.type === "integer") return SIMPLES[type.nom];
    if (!(nom in CHOIX_DU_CHEMIN)) {
      arreter(`{${nom}} : dites ses valeurs dans CHOIX_DU_CHEMIN (scripts/api/saisies.mjs).`);
    }
    const temoin = CHOIX_DU_CHEMIN[nom];
    return temoin ? { type: "string", enum: valeursAvec(crate, temoin) } : SIMPLES.String;
  }

  /** Structure lue dans un corps brut : `let demande: Publication = … from_slice(&corps)`. */
  function corpsBrut(crate, module, nom) {
    const { os } = fonction(crate, module, nom);
    const type = /:\s*(\w+)\s*=[^;]*?\bfrom_slice\b/.exec(os)?.[1];
    if (!type) arreter(`corps brut illisible dans ${nom} (${module.chemin}).`);
    return schemaDe(crate, module, analyserType(type));
  }

  /** Champs d'une structure nommée, pour une adresse. */
  function champsDe(crate, module, type) {
    const lieu = definition(crate, module, type.nom.split("::"));
    if (!lieu) arreter(`filtres ${type.nom} introuvables (${module.chemin}).`);
    return champs(...lieu);
  }

  return { composants, schemaDe, champsDe, parCles, corpsBrut, morceauDeChemin };
}

/** Schéma d'un objet à partir de ses champs. */
export function objet(champs, doc = "") {
  const requis = champs.filter((champ) => champ.requis).map((champ) => champ.nom);
  return {
    ...(doc ? { description: doc.replaceAll("\n", " ") } : {}),
    type: "object",
    properties: Object.fromEntries(champs.map((champ) => [champ.nom, proprieteDe(champ)])),
    ...(requis.length > 0 ? { required: requis } : {}),
  };
}

function proprieteDe({ schema, nul, doc }) {
  const complet = nul ? nullable(schema) : schema;
  return doc ? { ...complet, description: doc } : complet;
}

/** Paramètres d'une signature : `[nom, type]`, dans l'ordre. */
export function parametres(module, nom) {
  const debut = new RegExp(`^(?:pub(?:\\([^)]*\\))?\\s+)?async\\s+fn\\s+${nom}\\b`, "m").exec(module.os);
  if (!debut) arreter(`signature de ${nom} introuvable (${module.chemin}).`);
  const ouverture = module.os.indexOf("(", debut.index);
  return {
    doc: entete(module, debut.index).doc,
    arguments: decouper(module.os, ouverture + 1, finDuBloc(module.os, ouverture, "(", ")")).map(([a, b]) => {
      const texte = module.os.slice(a, b);
      const separateur = /(?<!:):(?!:)/.exec(texte).index;
      return [texte.slice(0, separateur).trim(), analyserType(texte.slice(separateur + 1))];
    }),
  };
}
