import type { Locator, Page } from "@playwright/test";
import { expect, seConnecter, test, type Compte } from "./outils";

/** 640 px : un écran de 1 280 px agrandi à 200 %. */
const LARGEURS = [360, 412, 640] as const;

const ECRANS: Record<string, readonly string[]> = {
  directeur: [
    "/espace",
    "/eleves",
    "/scolarite/classes",
    "/scolarite/emploi-du-temps",
    "/scolarite/presences",
    "/finances",
    "/rapports",
    "/configuration/salles",
  ],
  enseignant: ["/espace", "/enseignement/evaluations", "/scolarite/presences"],
  parent: ["/famille", "/notifications", "/compte/sessions"],
};

async function lire<T>(page: Page, chemin: string): Promise<T> {
  const reponse = await page.request.get(`/api/v1${chemin}`);
  expect(reponse.status(), chemin).toBe(200);
  return (await reponse.json()) as T;
}

/** Un réseau calme ne suffit pas : une lecture peut en attendre une autre. */
async function charge(page: Page): Promise<void> {
  await page.waitForLoadState("networkidle");
  await expect(page.locator('main [aria-busy="true"]')).toHaveCount(0);
}

async function sansDebordement(page: Page, ou: string): Promise<void> {
  const debord = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(debord, `${ou} : largeur qui déborde`).toBeLessThanOrEqual(0);
}

/** Une personne de deux écoles sait dans laquelle elle écrit, en haut comme en bas de la page. */
async function ecoleNommee(page: Page, ou: string): Promise<void> {
  const ecole = page.locator('[data-coque="outils"] [data-slot="ecole"]');
  for (const bas of [true, false]) {
    await page.evaluate(
      (bas) => window.scrollTo({ top: bas ? document.documentElement.scrollHeight : 0, behavior: "instant" }),
      bas,
    );
    await expect(ecole, `${ou}, ${bas ? "en bas" : "en haut"}`).toHaveText("École de démonstration");
    await expect(ecole, `${ou}, ${bas ? "en bas" : "en haut"}`).toBeInViewport({ ratio: 1 });
    // Il tient en entier : réduit à son dernier mot, il ne dirait plus l'école.
    await expect
      .poll(
        () => ecole.evaluate(({ children }) => [...children].every((part) => part.scrollWidth <= part.clientWidth)),
        { message: `${ou}, ${bas ? "en bas" : "en haut"} : le nom de l'école n'est pas coupé` },
      )
      .toBe(true);
  }
}

for (const [compte, chemins] of Object.entries(ECRANS)) {
  test(`au téléphone et au zoom de 200 %, les écrans du compte ${compte} tiennent et nomment l'école`, async ({
    page,
  }) => {
    test.setTimeout(300_000);
    await seConnecter(page, compte as Compte);
    for (const largeur of LARGEURS) {
      await page.setViewportSize({ width: largeur, height: 780 });
      for (const chemin of chemins) {
        await page.goto(chemin);
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await sansDebordement(page, `${chemin} à ${largeur} px, en chargement`);
        await charge(page);
        await sansDebordement(page, `${chemin} à ${largeur} px`);
        await ecoleNommee(page, `${chemin} à ${largeur} px`);
      }
    }
  });
}

test("sur une tablette, l'école se lit en entier à côté du titre rappelé", async ({ page }) => {
  await seConnecter(page, "directeur");
  const { items } = await lire<{ items: { id: string }[] }>(page, "/students?page_size=1");
  await page.setViewportSize({ width: 768, height: 780 });
  await page.goto(`/eleves/${items[0]!.id}`);
  await charge(page);
  await ecoleNommee(page, "la fiche d'un élève à 768 px");
});

const LISTES_LARGES: readonly [Compte, readonly string[]][] = [
  ["directeur", ["/eleves", "/eleves/inscriptions", "/personnel", "/finances/factures"]],
  ["enseignant", ["/enseignement/evaluations"]],
];

for (const [compte, chemins] of LISTES_LARGES) {
  test(`sur une tablette, les listes larges du compte ${compte} tiennent`, async ({ page }) => {
    await seConnecter(page, compte);
    for (const chemin of chemins) {
      await page.goto(chemin);
      await charge(page);
      // À 1 024 px, la barre latérale ne laisse aux listes que la largeur d'une tablette.
      for (const largeur of [768, 1024]) {
        await page.setViewportSize({ width: largeur, height: 780 });
        await expect(page.getByRole("table").getByRole("row").nth(1)).toBeVisible();
        await sansDebordement(page, `${chemin} à ${largeur} px`);
      }
    }
  });
}

test("au téléphone et au zoom de 200 %, la connexion tient et montre son bouton", async ({ page }) => {
  for (const largeur of LARGEURS) {
    await page.setViewportSize({ width: largeur, height: 780 });
    await page.goto("/connexion");
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeInViewport({ ratio: 1 });
    await sansDebordement(page, `/connexion à ${largeur} px`);
  }
});

test("au téléphone, une feuille ouverte laisse voir dans quelle école on écrit", async ({ page }) => {
  // Un petit téléphone : le formulaire y remplit toute la feuille.
  await page.setViewportSize({ width: 360, height: 640 });
  await seConnecter(page, "enseignant");
  await page.goto("/enseignement/evaluations");
  await page.getByRole("button", { name: "Créer une évaluation" }).first().click();
  const feuille = page.getByRole("dialog", { name: "Créer une évaluation" });
  await feuille.getByRole("combobox", { name: "Cours" }).click();
  await page.getByRole("option").first().click();
  await expect(feuille.getByRole("button", { name: "Créer l'évaluation" })).toBeAttached();
  // À sa hauteur maximale, elle s'arrête à 40 px du haut : sous le nom de l'école.
  await expect.poll(async () => Math.round((await feuille.boundingBox())!.y)).toBe(40);
  const nom = await page.locator('[data-coque="outils"] [data-slot="ecole"]').boundingBox();
  expect(nom!.y + nom!.height).toBeLessThanOrEqual(40);
});

test("au téléphone, une facture en brouillon montre toutes ses actions", async ({ page }) => {
  await seConnecter(page, "comptable");
  const { items } = await lire<{ items: { id: string }[] }>(page, "/finance/invoices?status=draft&page_size=1");
  for (const largeur of LARGEURS) {
    await page.setViewportSize({ width: largeur, height: 780 });
    await page.goto(`/finances/factures/${items[0]!.id}`);
    await charge(page);
    await sansDebordement(page, `la facture à ${largeur} px`);
    for (const nom of ["Émettre la facture", "Autres actions sur la facture"]) {
      await expect(page.getByRole("button", { name: nom }), `${nom} à ${largeur} px`).toBeInViewport({ ratio: 1 });
    }
  }
});

test("au téléphone et au zoom de 200 %, une liste se trie sans ses en-têtes", async ({ page }) => {
  await seConnecter(page, "directeur");
  for (const largeur of LARGEURS) {
    await page.setViewportSize({ width: largeur, height: 780 });
    await page.goto("/eleves");
    await charge(page);
    const lignes = page.getByRole("list", { name: "Élèves de l'établissement" }).getByRole("listitem");
    await expect(lignes.first()).toBeVisible();
    await page.getByRole("button", { name: "Trier", exact: true }).click();
    await page.getByRole("menuitem", { name: "Nom", exact: true }).click();
    await expect(page).toHaveURL(/[?&]sort=/);
    const trie = page.getByRole("button", { name: "Trié par : Nom, croissant" });
    await expect(trie).toBeVisible();
    const premier = await lignes.first().innerText();
    // Choisir la même colonne retourne la liste.
    await trie.click();
    await page.getByRole("menuitem", { name: /^Nom/ }).click();
    await expect(page.getByRole("button", { name: "Trié par : Nom, décroissant" })).toBeVisible();
    await expect(lignes.first()).not.toHaveText(premier, { useInnerText: true });
  }
});

test("au téléphone, la fenêtre d'une photo montre ses boutons en entier", async ({ page }) => {
  await page.setViewportSize({ width: LARGEURS[0], height: 780 });
  await seConnecter(page, "directeur");
  const { items } = await lire<{ items: { id: string }[] }>(page, "/students?page_size=1");
  await page.goto(`/eleves/${items[0]!.id}`);
  await page.getByRole("button", { name: /^Autres actions pour/ }).click();
  await page.getByRole("menuitem", { name: /photo$/ }).click();
  const fenetre = page.getByRole("dialog", { name: /^Photo de/ });
  for (const bouton of [/^(Prendre ou choisir une|Choisir une autre) photo$/, "Enregistrer la photo", "Fermer"]) {
    // Ce que la fenêtre coupe ne compte pas comme vu.
    await expect(fenetre.getByRole("button", { name: bouton })).toBeInViewport({ ratio: 1 });
  }
});

type Critique = {
  nom: string;
  /** Ouvre l'écran à 360 px, comme on y arrive en vrai. */
  ouvrir: (page: Page) => Promise<void>;
  action: (page: Page) => Locator;
  /** Le geste pour lequel on ouvre cet écran, fait à 360 px. */
  geste: (page: Page) => Promise<void>;
};

const APPEL: Critique = {
  nom: "la feuille d'appel",
  ouvrir: async (page) => {
    await page.goto("/scolarite/presences?onglet=appels");
    await page.getByRole("button", { name: /^Faire l'appel de/ }).first().click();
    await expect(page).toHaveURL(/\/scolarite\/presences\/[0-9a-f-]{36}/);
  },
  action: (page) => page.getByRole("button", { name: "Valider l'appel" }),
  geste: async (page) => {
    const eleve = page.getByRole("radiogroup", { name: /^Présence de/ }).first();
    await eleve.getByText("A", { exact: true }).click();
    await expect(eleve.getByRole("radio", { name: "Absent" })).toBeChecked();
    await page.getByRole("button", { name: "Enregistrer", exact: true }).click();
    await expect(page.getByText(/Enregistré à \d/)).toBeVisible();
  },
};

const NOTES: Critique = {
  nom: "la saisie des notes",
  ouvrir: async (page) => {
    const { items } = await lire<{ items: { id: string }[] }>(
      page,
      "/assessment/evaluations?status=open&page_size=100",
    );
    // L'enseignant consulte aussi les cours de la classe dont il est titulaire.
    for (const { id } of items) {
      const { editable } = await lire<{ editable: boolean }>(page, `/assessment/evaluations/${id}/marks`);
      if (!editable) continue;
      await page.goto(`/enseignement/evaluations/${id}`);
      return;
    }
    throw new Error("Aucune évaluation à noter dans l'école de démonstration.");
  },
  action: (page) => page.getByRole("button", { name: "Enregistrer maintenant" }),
  geste: async (page) => {
    const note = page.getByRole("textbox", { name: /^Note de .+ sur \d+/ }).first();
    const valeur = (await note.inputValue()) === "6" ? "5" : "6";
    await note.fill(valeur);
    await note.press("Enter");
    await expect(page.getByText("Enregistrée").filter({ visible: true }).first()).toBeVisible();
    await page.reload();
    await expect(note).toHaveValue(valeur);
  },
};

const BULLETIN: Critique = {
  nom: "le bulletin",
  ouvrir: async (page) => {
    const { items: classes } = await lire<{ items: { id: string; student_count: number }[] }>(
      page,
      "/academics/classes",
    );
    const { periods } = await lire<{ periods: { id: string; status: string }[] }>(page, "/me");
    const classe = classes.find(({ student_count }) => student_count > 0);
    const periode = periods.find(({ status }) => status === "closed");
    expect(classe && periode, "une classe et une période close dans l'école de démonstration").toBeTruthy();
    const cible = `class_id=${classe!.id}&period_id=${periode!.id}`;

    await page.goto(`/enseignement/resultats?${cible}`);
    await page.getByRole("button", { name: /^(Calculer les résultats|Recalculer)$/ }).click();
    await expect(page.getByRole("button", { name: "Recalculer" })).toBeEnabled();
    await page.goto(`/enseignement/bulletins?${cible}`);
    await page.getByRole("button", { name: "Générer les bulletins" }).click();
    await page
      .locator('main a[href^="/enseignement/bulletins/"]')
      .filter({ visible: true })
      .first()
      .click();
    await expect(page).toHaveURL(/\/enseignement\/bulletins\/[0-9a-f-]{36}/);
  },
  action: (page) => page.getByRole("button", { name: /^(Relu, passer au suivant|Marquer comme relu|Publier)$/ }),
  geste: async (page) => {
    const eleve = (await page.getByRole("heading", { level: 1 }).innerText()).trim();
    const feuille = page.getByRole("article", { name: `Bulletin de ${eleve}` });
    await expect(feuille.getByText("Pourcentage", { exact: true })).toBeVisible();
    await BULLETIN.action(page).click();
    await expect(page.getByText("Bulletin relu.")).toBeVisible();
  },
};

const ENCAISSEMENT: Critique = {
  nom: "l'encaissement",
  ouvrir: async (page) => {
    const { items } = await lire<{ items: { student: { id: string }; currency: string }[] }>(
      page,
      "/finance/invoices?overdue=true&page_size=50",
    );
    const due = items.find(({ currency }) => currency === "USD");
    expect(due, "une facture en dollars en retard dans l'école de démonstration").toBeDefined();
    await page.goto(`/finances/paiements/nouveau?eleve=${due!.student.id}`);
  },
  action: (page) =>
    page.getByRole("complementary", { name: "Récapitulatif" }).getByRole("button", { name: /^Encaisser/ }),
  geste: async (page) => {
    await page.getByRole("radio", { name: "USD" }).check({ force: true });
    await page.getByLabel("Montant reçu").fill("10");
    await expect(page.getByRole("complementary", { name: "Récapitulatif" })).toContainText("10,00");
    await expect(ENCAISSEMENT.action(page)).toHaveText(/10,00/);
  },
};

const PAIE: Critique = {
  nom: "la paie",
  ouvrir: async (page) => {
    await page.goto("/personnel/paie");
    await page.getByRole("button", { name: "Préparer un cycle" }).first().click();
    const preparation = page.getByRole("dialog", { name: "Préparer un cycle de paie" });
    await preparation.getByRole("combobox", { name: "Mois à payer" }).click();
    // Le mois passé : `05-paie` a déjà pris le mois en cours. La liste commence au
    // mois prochain.
    await page.getByRole("option").nth(2).click();
    await preparation.getByRole("button", { name: "Préparer le cycle" }).click();
    await expect(page).toHaveURL(/\/personnel\/paie\/[0-9a-f-]{36}/);
  },
  action: (page) => page.getByRole("button", { name: /^(Calculer la paie|Recalculer)$/ }),
  geste: async (page) => {
    await PAIE.action(page).click();
    await expect(page.getByRole("button", { name: "Recalculer" })).toBeVisible();
    const paies = page.getByRole("list", { name: /^Paies en / }).filter({ visible: true }).first();
    // Le pied du grand tableau, rubrique par rubrique.
    await expect(paies.getByRole("listitem").last()).toContainText(/^Total général[^]*Brut[^]*Net à payer/);
    await paies.getByRole("button").first().click();
    await expect(page.getByRole("dialog")).toContainText("Net à payer");
  },
};

const CRITIQUES: readonly [Compte, readonly Critique[]][] = [
  ["surveillant", [APPEL]],
  ["enseignant", [NOTES]],
  ["directeur", [BULLETIN]],
  ["comptable", [ENCAISSEMENT, PAIE]],
];

for (const [compte, ecrans] of CRITIQUES) {
  test(`au téléphone et au zoom de 200 %, ${ecrans.map(({ nom }) => nom).join(" et ")} : tout se voit et marche`, async ({
    page,
  }) => {
    test.setTimeout(180_000);
    await page.setViewportSize({ width: LARGEURS[0], height: 780 });
    await seConnecter(page, compte);
    for (const { nom, ouvrir, action, geste } of ecrans) {
      await page.setViewportSize({ width: LARGEURS[0], height: 780 });
      await ouvrir(page);
      const adresse = page.url();
      for (const largeur of LARGEURS) {
        await page.setViewportSize({ width: largeur, height: 780 });
        await page.goto(adresse);
        await charge(page);
        await sansDebordement(page, `${nom} à ${largeur} px`);
        await ecoleNommee(page, `${nom} à ${largeur} px`);
        const bouton = action(page);
        await bouton.scrollIntoViewIfNeeded();
        await expect(bouton, `${nom} à ${largeur} px`).toBeInViewport({ ratio: 1 });
      }
      await page.setViewportSize({ width: LARGEURS[0], height: 780 });
      await geste(page);
    }
  });
}

async function feuilleValidee(page: Page): Promise<string> {
  const { items } = await lire<{ items: { id: string }[] }>(
    page,
    "/attendance/sessions?status=submitted&page_size=1",
  );
  return `/scolarite/presences/${items[0]!.id}`;
}

type Tableau = readonly [
  chemin: string | ((page: Page) => Promise<string>),
  legende: string | RegExp,
];

/** Aucune fiche ne redit les données de ces tableaux : ce qui s'y cacherait serait perdu. */
const SANS_FICHE: readonly [Compte, readonly Tableau[]][] = [
  [
    "directeur",
    [
      [feuilleValidee, /^Présences de /],
      ["/configuration/salles?onglet=salles", "Salles de l'établissement"],
      ["/configuration/matieres", "Matières de l'établissement"],
      ["/eleves/familles", "Tuteurs et leurs enfants"],
      ["/compte/sessions", "Sessions et appareils"],
    ],
  ],
  ["comptable", [["/finances/caisse", "Clôtures de caisse"]]],
];

const enMots = (texte: string) => texte.replace(/[\s·]+/g, " ").trim();

for (const [compte, tableaux] of SANS_FICHE) {
  test(`agrandi à 200 %, un tableau du compte ${compte} garde toutes ses données`, async ({ page }) => {
    test.setTimeout(120_000);
    await seConnecter(page, compte);
    for (const [chemin, legende] of tableaux) {
      await page.setViewportSize({ width: 1280, height: 780 });
      await page.goto(typeof chemin === "string" ? chemin : await chemin(page));
      const rangee = page.getByRole("table", { name: legende }).getByRole("row").nth(1);
      await expect(rangee).toBeVisible();
      const valeurs = (await rangee.getByRole("cell").allInnerTexts())
        .flatMap((cellule) => cellule.split("\n"))
        .map(enMots)
        .filter((valeur) => valeur !== "" && valeur !== "—");
      expect(valeurs.length, String(legende)).toBeGreaterThan(3);
      // 900 px : un écran de 1 800 px agrandi à 200 %.
      for (const largeur of [900, ...LARGEURS]) {
        await page.setViewportSize({ width: largeur, height: 780 });
        const ligne =
          largeur < 768
            ? page.getByRole("list", { name: legende }).getByRole("listitem").first()
            : rangee;
        await expect(ligne).toBeVisible();
        await sansDebordement(page, `${legende} à ${largeur} px`);
        const lu = enMots(await ligne.innerText());
        for (const valeur of valeurs) expect(lu, `${legende} à ${largeur} px`).toContain(valeur);
      }
    }
  });
}
