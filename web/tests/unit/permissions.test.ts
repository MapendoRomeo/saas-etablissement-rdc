import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
  PERMISSIONS_COMMUNES,
  permissionsDe,
} from "@/lib/session/permissions";
import { sessionDeTest } from "../aide/ecran";

const CRATES = path.resolve(process.cwd(), "../backend/crates");

function sources(crate: string): string[] {
  const dossier = path.join(CRATES, crate, "src");
  return readdirSync(dossier, { recursive: true, encoding: "utf8" })
    .filter((nom) => nom.endsWith(".rs") && !nom.includes("test"))
    .map((nom) => readFileSync(path.join(dossier, nom), "utf8"));
}

const constantes = (code: string) =>
  [...code.matchAll(/const ([A-Z_]+): &str\s*=\s*"([^"]+)"/g)].map(
    ([, nom, valeur]) => [nom!, valeur!] as const,
  );

/** Permissions que le serveur exige sans limite de portée. */
function exigeesPartout(): string[] {
  const codes = new Set<string>();
  const crates = readdirSync(CRATES).filter(
    (nom) => nom.startsWith("module-") || nom === "socle",
  );
  for (const crate of crates) {
    const fichiers = sources(crate);
    const duCrate = constantes(fichiers.join("\n"));
    for (const code of fichiers) {
      // Une constante du fichier l'emporte sur celle d'un autre.
      const valeurs = new Map([...duCrate, ...constantes(code)]);
      const appels = [
        ...code.matchAll(/ouvrir_etablissement\(\s*&etat,\s*("[^"]+"|[A-Z_]+)/g),
        ...code.matchAll(
          /(?:acteur_detient_partout|exiger_permission_partout)\([^;{]*?(PERMISSION_[A-Z_]+)/g,
        ),
      ];
      for (const [, nom] of appels) {
        const valeur = nom!.startsWith('"')
          ? nom!.slice(1, -1)
          : valeurs.get(nom!);
        expect(valeur, `${crate} : ${nom}`).toBeDefined();
        codes.add(valeur!);
      }
    }
  }
  return [...codes].sort();
}

describe("permissions d'affichage", () => {
  it("suit les permissions que le serveur refuse à un rôle limité", () => {
    expect([...PERMISSIONS_COMMUNES].sort()).toEqual(exigeesPartout());
  });

  it("retire à un rôle limité ce qui est commun à toute l'école", () => {
    const permissions = ["student.read", "expense.read", "fee.manage"];
    const limite = permissionsDe(
      sessionDeTest({ permissions, limited_permissions: permissions }),
    );
    expect(limite.peut("student.read")).toBe(true);
    expect(limite.peut("expense.read")).toBe(false);
    expect(limite.peut("fee.manage")).toBe(false);

    // Tenue aussi d'un rôle sans limite, la permission reste entière.
    const cumul = permissionsDe(
      sessionDeTest({ permissions, limited_permissions: ["student.read"] }),
    );
    expect(cumul.peutTout(permissions)).toBe(true);
  });

  it("ne retire rien au propriétaire", () => {
    const proprietaire = permissionsDe(
      sessionDeTest({ is_owner: true, limited_permissions: ["expense.read"] }),
    );
    expect(proprietaire.peut("expense.read")).toBe(true);
    expect(proprietaire.peut("saas.tenant.read")).toBe(false);
  });
});
