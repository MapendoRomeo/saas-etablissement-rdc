import { expect, seConnecter, test } from "./outils";

type Liste = { items: { id: string; display_name: string }[]; total: number };

test("un parent ne voit que ses enfants, à l'écran comme par l'API", async ({ browser, page }) => {
  // La direction connaît toute l'école…
  const contexteDirection = await browser.newContext();
  const direction = await contexteDirection.newPage();
  await seConnecter(direction, "directeur");
  const reponse = await direction.request.get("/api/v1/students?page_size=100");
  expect(reponse.status()).toBe(200);
  const tous = ((await reponse.json()) as Liste).items;
  expect(tous.length).toBeGreaterThan(20);
  await contexteDirection.close();

  // … le parent, trois enfants, dont le lien a été vérifié.
  await seConnecter(page, "parent");
  await expect(page.getByRole("heading", { level: 1, name: "Mes enfants" })).toBeVisible();
  const enfants = await page.request.get("/api/v1/family/children");
  expect(enfants.status()).toBe(200);
  const siens = new Set(((await enfants.json()) as Liste).items.map((e) => JSON.stringify(e)));
  expect(siens.size).toBeGreaterThan(0);
  expect(siens.size).toBeLessThan(5);

  const texte = [...siens].join(" ");
  const autre = tous.find((eleve) => !texte.includes(eleve.id));
  expect(autre).toBeDefined();
  for (const chemin of [
    `/api/v1/students/${autre!.id}`,
    `/api/v1/family/children/${autre!.id}/marks`,
    `/api/v1/family/children/${autre!.id}/finance`,
  ]) {
    const refus = await page.request.get(chemin);
    expect(refus.status(), chemin).toBe(404);
  }

  // Les écrans de gestion lui sont fermés, même par leur adresse.
  for (const chemin of ["/eleves", "/finances", "/personnel/paie", "/administration/utilisateurs"]) {
    await page.goto(chemin);
    await expect(page.getByText("Vous n'avez pas accès à cette page"), chemin).toBeVisible();
  }
});

test("un enseignant consulte les élèves sans pouvoir en inscrire", async ({ page }) => {
  await seConnecter(page, "enseignant");
  await page.goto("/eleves/nouveau");
  await expect(page.getByText("Vous n'avez pas accès à cette page")).toBeVisible();
  const refus = await page.request.get("/api/v1/payroll/runs");
  expect(refus.status()).toBe(403);
});
