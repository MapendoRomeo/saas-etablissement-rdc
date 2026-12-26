import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
  ACTIONS_AUDIT,
  DOMAINES_AUDIT,
  TYPES_RESSOURCE_AUDIT,
  domaineActionAudit,
  libelleActionAudit,
  libelleRessourceAudit,
} from "@/features/audit/actions-audit";

/** Les registres de l'API font foi : ils sont lus à la source, pas recopiés. */
const SOCLE = path.resolve(
  import.meta.dirname,
  "../../../backend/crates/socle/src",
);

function lire(fichier: string): string {
  return readFileSync(path.join(SOCLE, fichier), "utf8");
}

/** Actions des modules métier : `("student.created", "Élève créé")`. */
function actionsDesModules(): string[] {
  const registre = lire("audit_modules.rs").split("ACTIONS_MODULES:")[1] ?? "";
  return Array.from(
    registre.matchAll(/\(\s*"([a-z0-9_]+(?:\.[a-z0-9_]+)+)",\s*"[^"]+",?\s*\)/g),
    (lu) => lu[1]!,
  );
}

/** Actions du socle : `const ACTION_LOGIN_FAILED: &str = "iam.login_failed"`. */
function actionsDuSocle(): string[] {
  return Array.from(
    lire("audit_matrice.rs").matchAll(
      /const ACTION_[A-Z_]+: &str\s*=\s*"([a-z0-9_.]+)"/g,
    ),
    (lu) => lu[1]!,
  );
}

const registre = [...actionsDuSocle(), ...actionsDesModules()];
const libellees = ACTIONS_AUDIT.map((action) => action.code);

describe("libellés du journal d'audit", () => {
  it("lit bien les deux registres de l'API", () => {
    // Une lecture qui ne trouverait rien rendrait les tests suivants vides.
    expect(actionsDuSocle()).toContain("iam.login_succeeded");
    expect(actionsDuSocle().length).toBeGreaterThan(30);
    expect(actionsDesModules()).toContain("payment.recorded");
    expect(actionsDesModules()).toContain("academic.structure_initialized");
    expect(actionsDesModules().length).toBeGreaterThan(130);
  });

  it("donne un libellé français à chaque action du registre", () => {
    expect(registre.filter((code) => !libellees.includes(code))).toEqual([]);
  });

  it("ne propose aucune action disparue du registre", () => {
    expect(libellees.filter((code) => !registre.includes(code))).toEqual([]);
  });

  it("range chaque action dans un seul domaine, sous un libellé unique", () => {
    expect(new Set(libellees).size).toBe(libellees.length);
    const libelles = ACTIONS_AUDIT.map((action) => action.libelle);
    expect(new Set(libelles).size).toBe(libelles.length);
    expect(new Set(DOMAINES_AUDIT.map((domaine) => domaine.cle)).size).toBe(
      DOMAINES_AUDIT.length,
    );
    expect(domaineActionAudit("payroll.run_paid")?.libelle).toBe("Paie");
    expect(domaineActionAudit("inconnu.action")).toBeUndefined();
  });

  it("nomme les ressources, et montre le code quand il est inconnu", () => {
    const codes = TYPES_RESSOURCE_AUDIT.map((type) => type.code);
    expect(new Set(codes).size).toBe(codes.length);
    expect(libelleRessourceAudit("report_card")).toBe("Bulletin");
    expect(libelleRessourceAudit("nouvel_objet")).toBe("nouvel_objet");
    expect(libelleActionAudit("nouvel_objet.cree")).toBe("nouvel_objet.cree");
  });
});
