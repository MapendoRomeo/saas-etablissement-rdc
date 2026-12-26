import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
  ENTREES_COMPTE,
  PAGES_ECRITURE,
  PLAN_NAVIGATION,
  entreesCompte,
  estFamilleSeule,
  navigationVisible,
  pageAccueil,
  refusAcces,
  trouverPosition,
} from "@/lib/navigation/plan";
import { PAGES_EXISTANTES } from "@/lib/navigation/pages.gen";
import type { Session } from "@/lib/session/types";
import { contenuGenere, recenserPages } from "../../scripts/routes.mjs";
import { sessionDeTest } from "../aide/ecran";

const TOUTES = PLAN_NAVIGATION.flatMap((section) => section.entrees);
const HREFS = [...TOUTES, ...ENTREES_COMPTE].map((entree) => entree.href);
const DOSSIER_APP = path.resolve(process.cwd(), "src", "app", "(app)");

const role = (code: string): Session["roles"][number] => ({
  kind: "system",
  code,
  name: code,
});
const hrefs = (session: Session, pages: readonly string[] = HREFS) =>
  navigationVisible(session, pages).flatMap((section) =>
    section.entrees.map((entree) => entree.href),
  );

describe("plan de navigation", () => {
  it("mène chaque entrée affichée à une page qui existe", () => {
    const proprietaire = sessionDeTest({
      is_owner: true,
      platform_permissions: TOUTES.flatMap((e) => e.permissions).filter((p) =>
        p.startsWith("saas."),
      ),
      profiles: {
        teacher_id: "t",
        student_id: null,
        guardian_id: "g",
        employee_id: "e",
      },
    });
    const affichees = [
      ...hrefs(proprietaire, PAGES_EXISTANTES),
      ...entreesCompte(proprietaire).map((entree) => entree.href),
    ];
    expect(affichees.length).toBeGreaterThan(0);
    for (const href of affichees) {
      expect(
        existsSync(path.join(DOSSIER_APP, href, "page.tsx")),
        `${href} n'a pas de page`,
      ).toBe(true);
    }
  });

  it("garde le recensement des pages à jour (npm run routes)", () => {
    const actuel = readFileSync(
      path.resolve(process.cwd(), "src/lib/navigation/pages.gen.ts"),
      "utf8",
    ).replaceAll("\r\n", "\n");
    expect(actuel).toBe(contenuGenere(recenserPages()));
  });

  it("n'affiche pas une entrée dont la page n'existe pas", () => {
    const session = sessionDeTest({ is_owner: true });
    expect(hrefs(session, ["/espace", "/eleves"])).toEqual([
      "/espace",
      "/eleves",
    ]);
  });

  it("n'a ni adresse en double ni permission inconnue du catalogue", () => {
    expect(new Set(HREFS).size).toBe(HREFS.length);
    const catalogue = readFileSync(
      path.resolve(process.cwd(), "../docs/security/roles-permissions.md"),
      "utf8",
    );
    const pages = [
      ...TOUTES.map(({ href, permissions }) => ({ page: href, permissions })),
      ...PAGES_ECRITURE,
    ];
    for (const { page, permissions } of pages) {
      for (const permission of permissions) {
        expect(catalogue, `${page} : ${permission}`).toContain(
          `| \`${permission}\` |`,
        );
      }
    }
  });
});

describe("navigation selon le rôle", () => {
  it("limite chaque rôle à ses permissions", () => {
    const comptable = sessionDeTest({
      roles: [role("COMPTABLE")],
      permissions: ["invoice.read", "payment.read", "payment.create"],
    });
    const visibles = hrefs(comptable);
    expect(visibles).toContain("/finances/factures");
    expect(visibles).toContain("/finances/caisse");
    expect(visibles).not.toContain("/finances/taux");
    expect(visibles).not.toContain("/eleves");
    expect(visibles).not.toContain("/famille");
  });

  it("ne propose les rapports qu'à qui peut en lire un", () => {
    // Le bibliothécaire garde `report.read`, sans aucune des données d'un rapport.
    const bibliothecaire = sessionDeTest({
      roles: [role("BIBLIOTHECAIRE")],
      permissions: ["report.read", "student.read", "teacher.read"],
    });
    expect(hrefs(bibliothecaire)).not.toContain("/rapports");
    expect(refusAcces("/rapports", bibliothecaire)).toBe("role");
    const surveillante = sessionDeTest({
      roles: [role("DIRECTEUR_DISCIPLINES")],
      permissions: ["report.read", "attendance.read"],
    });
    expect(hrefs(surveillante)).toContain("/rapports");
    const enseignant = sessionDeTest({
      roles: [role("ENSEIGNANT")],
      permissions: ["attendance.read", "grade.read"],
    });
    expect(hrefs(enseignant)).not.toContain("/rapports");
  });

  it("montre tout l'établissement au propriétaire, jamais la plateforme", () => {
    const visibles = hrefs(sessionDeTest({ is_owner: true }));
    expect(visibles).toContain("/personnel/paie");
    expect(visibles.some((href) => href.startsWith("/plateforme"))).toBe(false);
  });

  it("retire les modules que l'abonnement ne comprend pas", () => {
    const modules = ["school", "finance", "attendance"];
    const session = sessionDeTest({ is_owner: true, modules });
    const visibles = hrefs(session);
    expect(visibles).toContain("/finances/factures");
    expect(visibles).toContain("/scolarite/presences");
    expect(visibles).toContain("/eleves");
    expect(visibles).not.toContain("/scolarite/emploi-du-temps");
    expect(visibles).not.toContain("/enseignement/bulletins");
    expect(visibles).not.toContain("/personnel/paie");
    expect(refusAcces("/personnel/paie/1", session)).toBe("module");
    // Leurs réglages aussi : le serveur les refuse avec le reste du module.
    expect(visibles).toContain("/configuration/finances");
    expect(visibles).toContain("/configuration/salles");
    expect(visibles).not.toContain("/configuration/notation");
    expect(visibles).not.toContain("/configuration/bulletins");
  });

  it("ne demande que des modules connus du serveur", () => {
    // Un code mal écrit ferait disparaître une rubrique sans aucune erreur.
    const source = readFileSync(
      path.resolve(
        process.cwd(),
        "../backend/crates/module-platform/src/modules.rs",
      ),
      "utf8",
    );
    const liste = source.split("CODES: &[&str] = &[")[1]?.split("];")[0] ?? "";
    const connus = Array.from(liste.matchAll(/"([a-z_]+)"/g), (lu) => lu[1]);
    expect(connus).toContain("school");
    const demandes = [
      ...PLAN_NAVIGATION,
      ...TOUTES,
      ...ENTREES_COMPTE,
    ].flatMap((element) => element.module ?? []);
    expect(demandes).not.toEqual([]);
    expect(demandes.filter((module) => !connus.includes(module))).toEqual([]);
  });

  it("réserve la plateforme aux permissions globales", () => {
    const visibles = hrefs(
      sessionDeTest({ platform_permissions: ["saas.tenant.read"] }),
    );
    expect(visibles).toContain("/plateforme/etablissements");
    expect(visibles).not.toContain("/plateforme/factures");
    // Les dépenses de l'éditeur ne regardent que son comptable ; les comptes, que
    // ses administrateurs.
    const comptable = hrefs(
      sessionDeTest({ platform_permissions: ["saas.expense.manage"] }),
    );
    expect(comptable).toContain("/plateforme/resultat");
    for (const page of ["comptes", "journal", "messages", "parametres"]) {
      expect(comptable).not.toContain(`/plateforme/${page}`);
    }
  });

  it("mène un compte de la plateforme à la plateforme, pas à l'accueil d'une école", () => {
    const superAdministrateur = sessionDeTest({
      roles: [],
      permissions: [],
      platform_permissions: ["saas.tenant.read", "saas.subscription.read"],
    });
    const plateforme = navigationVisible(superAdministrateur);
    expect(plateforme.map(({ cle }) => cle)).toEqual(["plateforme"]);
    expect(pageAccueil(superAdministrateur)).toBe(
      plateforme[0]!.entrees[0]!.href,
    );
    // Le super-comptable ne lit pas les établissements : sa première page à lui.
    const superComptable = sessionDeTest({
      roles: [],
      permissions: [],
      platform_permissions: ["saas.billing.read"],
    });
    expect(pageAccueil(superComptable)).toBe("/plateforme/factures");
    // Tous deux ouvrent sur le tableau de bord, qui résume ce qu'ils gèrent.
    for (const session of [superAdministrateur, superComptable]) {
      expect(
        pageAccueil({
          ...session,
          platform_permissions: [...session.platform_permissions, "saas.stats.read"],
        }),
      ).toBe("/plateforme");
    }
    // Un directeur qui a aussi un rôle de plateforme garde l'accueil de son école.
    const deux = sessionDeTest({
      roles: [role("DIRECTEUR")],
      permissions: ["student.read"],
      platform_permissions: ["saas.tenant.read"],
    });
    expect(pageAccueil(deux)).toBe("/espace");
    expect(hrefs(deux)).toContain("/espace");
    // Un compte sans rôle du tout n'a rien à faire sur la plateforme.
    expect(
      pageAccueil(sessionDeTest({ roles: [], permissions: [] })),
    ).toBe("/espace");
  });

  it("n'ouvre à un parent que l'espace famille, malgré student.read", () => {
    const parent = sessionDeTest({
      roles: [role("PARENT")],
      permissions: ["student.read", "grade.read", "invoice.read"],
      profiles: {
        teacher_id: null,
        student_id: null,
        guardian_id: "g-1",
        employee_id: null,
      },
    });
    expect(estFamilleSeule(parent)).toBe(true);
    expect(hrefs(parent)).toEqual(["/famille"]);
    expect(refusAcces("/eleves", parent)).toBe("role");
    expect(refusAcces("/famille", parent)).toBeNull();
    expect(refusAcces("/compte/sessions", parent)).toBeNull();
  });

  it("montre les deux espaces à un enseignant qui est aussi parent", () => {
    const session = sessionDeTest({
      roles: [role("ENSEIGNANT"), role("PARENT")],
      permissions: ["attendance.read"],
    });
    expect(hrefs(session)).toEqual([
      "/espace",
      "/famille",
      "/scolarite/presences",
    ]);
    expect(pageAccueil(session)).toBe("/espace");
  });

  it("ne propose les fiches de paie qu'à un employé", () => {
    const libelles = (employee_id: string | null) =>
      entreesCompte(
        sessionDeTest({
          profiles: {
            teacher_id: null,
            student_id: null,
            guardian_id: null,
            employee_id,
          },
        }),
        HREFS,
      ).map((entree) => entree.href);
    expect(libelles(null)).not.toContain("/compte/fiches-de-paie");
    expect(libelles("e-1")).toContain("/compte/fiches-de-paie");
  });
});

describe("position dans le plan", () => {
  it("retient l'entrée la plus précise", () => {
    expect(trouverPosition("/eleves/inscriptions")?.entree.href).toBe(
      "/eleves/inscriptions",
    );
    expect(trouverPosition("/eleves/0192")?.entree.href).toBe("/eleves");
    expect(trouverPosition("/roles/personnalises/1")?.section?.cle).toBe(
      "administration",
    );
  });

  it("range un reçu sous Paiements, avec sa permission", () => {
    expect(trouverPosition("/finances/recus/0192")?.entree.href).toBe(
      "/finances/paiements",
    );
    const depenses = sessionDeTest({ permissions: ["expense.read"] });
    expect(refusAcces("/finances", depenses)).toBeNull();
    expect(refusAcces("/finances/recus/0192", depenses)).toBe("role");
  });

  it("ignore un préfixe qui n'est pas un segment", () => {
    expect(trouverPosition("/eleves-anciens")).toBeNull();
    expect(trouverPosition("/inconnu")).toBeNull();
  });
});

describe("contrôle d'accès aux pages", () => {
  it("applique la permission de l'entrée à ses pages de détail", () => {
    const session = sessionDeTest({ permissions: ["student.read"] });
    expect(refusAcces("/eleves/1", session)).toBeNull();
    expect(refusAcces("/finances/factures/1", session)).toBe("role");
    expect(refusAcces("/espace", session)).toBeNull();
  });

  it("déclare le droit d'écrire de chaque page de formulaire", () => {
    const formulaires = PAGES_EXISTANTES.filter((page) =>
      /\/(nouveau|nouvelle|modifier|lot|facturer|identite|inviter|doublons|import(\/\[id\])?)$/.test(page),
    );
    expect(formulaires.length).toBeGreaterThan(8);
    expect(PAGES_ECRITURE.map(({ page }) => page).sort()).toEqual(
      [...formulaires].sort(),
    );
  });

  it("n'ouvre pas un formulaire à qui ne peut que consulter", () => {
    const lecteur = sessionDeTest({
      permissions: ["student.read", "payment.read", "role.read"],
    });
    expect(refusAcces("/finances/paiements", lecteur)).toBeNull();
    expect(refusAcces("/finances/paiements/nouveau", lecteur)).toBe("role");
    expect(refusAcces("/roles/personnalises/nouveau", lecteur)).toBe("role");
    expect(refusAcces("/eleves/42/modifier", lecteur)).toBe("role");
    const caissier = sessionDeTest({
      permissions: ["payment.read", "payment.create"],
    });
    expect(refusAcces("/finances/paiements/nouveau", caissier)).toBeNull();
  });

  it("ferme les données de toute l'école à un rôle limité à des classes", () => {
    const permissions = ["student.read", "expense.read", "payment.read"];
    const limite = sessionDeTest({
      permissions,
      limited_permissions: permissions,
    });
    expect(refusAcces("/finances/depenses", limite)).toBe("role");
    expect(refusAcces("/eleves", limite)).toBeNull();
    expect(refusAcces("/finances/paiements", limite)).toBeNull();
    expect(refusAcces("/finances/depenses", sessionDeTest({ permissions }))).toBeNull();
  });
});
