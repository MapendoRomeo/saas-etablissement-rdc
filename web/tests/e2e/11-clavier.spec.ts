import type { Page } from "@playwright/test";
import { expect, focusVisible, motDePasse, seConnecter, tabulerJusqua, test } from "./outils";

/* Sans souris, du premier au dernier geste : rien ici ne clique. `tabulerJusqua`
 * et `focusVisible` mesurent à chaque arrêt le repère que l'écran peint. */

/** Par le lien d'évitement, premier arrêt de chaque écran. */
async function allerAuContenu(page: Page): Promise<void> {
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("main")).toBeFocused();
}

test.beforeEach(async ({ page }) => {
  // Une couleur se mesure posée, pas en cours de transition.
  await page.emulateMedia({ reducedMotion: "reduce" });
});

test("se connecter au clavier : une saisie oubliée se retrouve, puis l'espace s'ouvre", async ({ page }) => {
  await page.goto("/connexion");
  const adresse = page.getByLabel("Adresse e-mail");
  const secret = page.getByLabel("Mot de passe", { exact: true });

  // Envoyée vide, la page mène à ce qui manque.
  await tabulerJusqua(page, page.getByRole("button", { name: "Se connecter" }));
  await page.keyboard.press("Enter");
  const oublis = page.getByRole("alert").getByRole("link");
  await expect(oublis).toHaveCount(2);
  await focusVisible(page);
  await tabulerJusqua(page, oublis.first());
  await page.keyboard.press("Enter");
  await expect(adresse).toBeFocused();
  await focusVisible(page);

  await page.keyboard.type("directeur@demo.rdc");
  await tabulerJusqua(page, secret);
  await page.keyboard.type(motDePasse());
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/espace$/);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
});

test("la navigation principale se parcourt et ouvre un écran au clavier", async ({ page }) => {
  await seConnecter(page, "directeur");
  await page.goto("/espace");
  const navigation = page.getByRole("navigation", { name: "Navigation principale" });
  await expect(navigation).toBeVisible();

  // Premier arrêt : sauter la navigation, sur chaque écran.
  await page.keyboard.press("Tab");
  expect(await focusVisible(page)).toBe("Aller au contenu");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("main")).toBeFocused();

  await page.reload();
  const section = navigation.getByRole("button", { name: "Scolarité" });
  const arrets = await tabulerJusqua(page, section);
  expect(arrets[1], "l'école et l'année, juste après").toMatch(/^Contexte de travail : École de démonstration/);
  await expect(section).toHaveAttribute("aria-expanded", "false");
  await page.keyboard.press("Enter");
  await expect(section).toHaveAttribute("aria-expanded", "true");
  const classes = navigation.getByRole("link", { name: "Classes" });
  await tabulerJusqua(page, classes);
  await page.keyboard.press("Enter");

  await expect(page).toHaveURL(/\/scolarite\/classes$/);
  await expect(page.getByRole("heading", { level: 1, name: "Classes" })).toBeVisible();
  await expect(classes).toHaveAttribute("aria-current", "page");
});

test("le menu du compte s'ouvre, se parcourt, se ferme par Échap et obéit au clavier", async ({ page }) => {
  await seConnecter(page, "directeur");
  await page.goto("/espace");
  const compte = page.getByRole("button", { name: /^Compte de/ });
  await tabulerJusqua(page, compte);
  await page.keyboard.press("Enter");

  const menu = page.getByRole("menu");
  const entrees = menu.locator("[role=menuitem], [role=menuitemradio]");
  await expect(entrees.first()).toBeFocused();
  const noms: string[] = [];
  for (const entree of await entrees.all()) {
    await expect(entree).toBeFocused();
    noms.push(await focusVisible(page));
    await page.keyboard.press("ArrowDown");
  }
  expect(noms.at(-1)).toBe("Se déconnecter");

  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await expect(compte).toBeFocused();
  await focusVisible(page);

  // La première lettre d'une entrée y mène.
  await page.keyboard.press("Enter");
  const appareils = menu.getByRole("menuitem", { name: /appareils/i });
  await expect(entrees.first()).toBeFocused();
  await page.keyboard.press((await appareils.innerText()).trim().charAt(0));
  await expect(appareils).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/compte\/sessions$/);
});

test("un réglage se remplit et s'envoie au clavier, puis le focus revient au bouton", async ({ page }) => {
  await seConnecter(page, "directeur");
  await page.goto("/configuration/salles");
  const horaires = page.getByRole("tab", { name: "Horaires" });
  await expect(horaires).toBeVisible();
  await allerAuContenu(page);
  // Un seul arrêt pour les onglets ; les flèches passent de l'un à l'autre.
  await tabulerJusqua(page, horaires);
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("tab", { name: "Salles" })).toBeFocused();
  await focusVisible(page);
  const ajouter = page.getByRole("button", { name: "Ajouter une salle" });
  await tabulerJusqua(page, ajouter);
  await page.keyboard.press("Enter");

  const feuille = page.getByRole("dialog", { name: "Ajouter une salle" });
  await expect(feuille.getByLabel("Nom", { exact: true })).toBeFocused();
  await focusVisible(page);
  await page.keyboard.type("Laboratoire du clavier");
  await tabulerJusqua(page, feuille.getByLabel("Code"));
  await page.keyboard.type("CLAV");

  // Un choix : ouvrir la liste, descendre, retenir, revenir au champ.
  const type = feuille.getByRole("combobox", { name: "Type" });
  await tabulerJusqua(page, type);
  const avant = await type.innerText();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("option", { selected: true })).toBeFocused();
  await focusVisible(page);
  await page.keyboard.press("ArrowDown");
  const choisi = await focusVisible(page);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("listbox")).toHaveCount(0);
  await expect(type).toBeFocused();
  await expect(type).toHaveText(choisi);
  expect(choisi).not.toBe(avant);

  await tabulerJusqua(page, feuille.getByLabel("Nombre de places"));
  await page.keyboard.type("24");
  await tabulerJusqua(page, feuille.getByRole("button", { name: "Enregistrer la salle" }));
  await page.keyboard.press("Enter");

  await expect(feuille).toHaveCount(0);
  await expect(page.getByRole("row", { name: /Laboratoire du clavier/ })).toContainText("24");
  await expect(ajouter).toBeFocused();
  await focusVisible(page);
});

// 640 px : le même écran agrandi à 200 %, où chaque rangée devient une ligne de liste.
for (const largeur of [1366, 640]) {
  test(`à ${largeur} px, une liste se parcourt au clavier et chaque ligne ouvre sa fiche`, async ({ page }) => {
    await seConnecter(page, "directeur");
    await page.setViewportSize({ width: largeur, height: 768 });
    await page.goto("/administration/utilisateurs");
    const membres = page
      .getByRole(largeur < 768 ? "list" : "table", { name: "Utilisateurs de l'établissement" })
      .getByRole("link");
    await expect(membres.first()).toBeVisible();
    await allerAuContenu(page);
    await tabulerJusqua(page, membres.nth(2));
    const fiche = (await membres.nth(2).getAttribute("href"))!;
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(fiche);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  });
}

test("un parent ouvre le dossier de son enfant au clavier", async ({ page }) => {
  await seConnecter(page, "parent");
  await page.goto("/famille");
  const enfant = page.getByRole("heading", { level: 2 }).getByRole("link").first();
  await expect(enfant).toBeVisible();
  await allerAuContenu(page);
  await tabulerJusqua(page, enfant);
  const dossier = (await enfant.getAttribute("href"))!;
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(dossier);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
});
