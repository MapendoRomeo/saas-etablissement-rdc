import { describe, expect, it } from "vitest";
import {
  convertir,
  montantPourSolder,
  proposerAffectations,
  repartir,
  type PartDemandee,
} from "@/features/cash/repartition";
import type { Currency } from "@/lib/format";

const taux = (rate: string) => ({
  from_currency: "USD" as const,
  to_currency: "CDF" as const,
  rate,
});
const part = (
  facture: string,
  devise: Currency,
  montant: number,
): PartDemandee => ({ facture, devise, montant });
const due = (id: string, currency: Currency, balance_minor: number) => ({
  id,
  currency,
  balance_minor,
});

describe("conversion USD et CDF (mêmes cas que l'API)", () => {
  it("respecte les exposants des deux devises", () => {
    expect(convertir(10_000, "USD", taux("2500"))).toBe(250_000);
    expect(convertir(250_000, "CDF", taux("2500.00000000"))).toBe(10_000);
  });

  it("arrondit une seule fois, au plus proche", () => {
    expect(convertir(1_234, "USD", taux("2847.55"))).toBe(35_139);
    expect(convertir(1_000, "CDF", taux("2847.55"))).toBe(35);
    expect(convertir(100, "USD", taux("0.5"))).toBe(1);
  });

  it("reste exacte au-delà de la précision des nombres à virgule", () => {
    expect(convertir(900_000_000_000, "USD", taux("2847.55512345"))).toBe(
      25_627_996_111_050,
    );
  });
});

describe("répartition d'un paiement", () => {
  it("consomme tout le paiement quand l'équivalent est entièrement affecté", () => {
    const resultat = repartir({
      montant: 100_000,
      devise: "CDF",
      reference: "USD",
      taux: taux("2847.55"),
      parts: [part("a", "USD", 1_756), part("b", "USD", 1_756)],
    });
    expect(resultat).toEqual({
      ok: true,
      repartition: {
        credit: 0,
        equivalent: 3_512,
        parts: new Map([
          ["a", 50_000],
          ["b", 50_000],
        ]),
      },
    });
  });

  it("annonce l'excédent en crédit et refuse un centime de trop", () => {
    const base = {
      montant: 300_000,
      devise: "CDF" as const,
      reference: "USD" as const,
      taux: taux("2500"),
    };
    const accepte = repartir({ ...base, parts: [part("a", "USD", 10_000)] });
    expect(accepte.ok && accepte.repartition.credit).toBe(50_000);
    expect(repartir({ ...base, parts: [part("a", "USD", 12_001)] })).toEqual({
      ok: false,
      refus: { motif: "depassement", disponible: 12_000, devise: "USD" },
    });
  });

  it("exige un taux pour convertir ou pour l'équivalent de référence", () => {
    const sansTaux = { montant: 1_000, taux: null, parts: [] };
    expect(
      repartir({ ...sansTaux, devise: "CDF", reference: "USD" }).ok,
    ).toBe(false);
    expect(repartir({ ...sansTaux, devise: "CDF", reference: "CDF" }).ok).toBe(
      true,
    );
  });
});

describe("proposition du plus ancien au plus récent", () => {
  it("remplit les factures dans l'ordre et s'arrête au montant payé", () => {
    const proposition = proposerAffectations(
      [due("a", "USD", 4_000), due("b", "USD", 5_000), due("c", "USD", 1_000)],
      6_000,
      "USD",
      null,
    );
    expect([...proposition]).toEqual([
      ["a", 4_000],
      ["b", 2_000],
    ]);
  });

  it("ignore les factures à convertir sans taux en vigueur", () => {
    const proposition = proposerAffectations(
      [due("a", "USD", 4_000), due("b", "CDF", 50_000)],
      30_000,
      "CDF",
      null,
    );
    expect([...proposition]).toEqual([["b", 30_000]]);
  });

  it("reste toujours acceptable par l'API, y compris en mélangeant les devises", () => {
    let graine = 20_261_224;
    const tirer = (max: number) => {
      graine = (graine * 1_103_515_245 + 12_345) % 2_147_483_648;
      return graine % max;
    };
    for (let essai = 0; essai < 3_000; essai += 1) {
      const t = taux(`${900 + tirer(3_000)}.${tirer(100)}`);
      const devise: Currency = tirer(2) === 0 ? "USD" : "CDF";
      const montant = 1 + tirer(devise === "USD" ? 200_000 : 5_000_000);
      const factures = Array.from({ length: 1 + tirer(5) }, (_, rang) => {
        const d: Currency = tirer(2) === 0 ? "USD" : "CDF";
        return due(`f${rang}`, d, 1 + tirer(d === "USD" ? 80_000 : 2_000_000));
      });
      const proposition = proposerAffectations(factures, montant, devise, t);
      const parts = factures
        .filter((f) => proposition.has(f.id))
        .map((f) => part(f.id, f.currency, proposition.get(f.id)!));
      const resultat = repartir({
        montant,
        devise,
        reference: "USD",
        taux: t,
        parts,
      });
      expect(resultat.ok).toBe(true);
      for (const f of factures) {
        expect(proposition.get(f.id) ?? 0).toBeLessThanOrEqual(f.balance_minor);
      }
    }
  });
});

describe("montant qui solde tout", () => {
  it("convertit au plus juste, sans laisser de reste dû", () => {
    const t = taux("2847.55");
    const factures = [due("a", "CDF", 99_990), due("b", "USD", 1_000)];
    const montant = montantPourSolder(factures, "USD", t)!;
    expect(montant).toBe(1_000 + 3_512);
    const proposition = proposerAffectations(factures, montant, "USD", t);
    expect([...proposition.values()]).toEqual([99_990, 1_000]);
    expect(montantPourSolder(factures, "USD", null)).toBeNull();
    expect(montantPourSolder([due("a", "CDF", 500)], "CDF", null)).toBe(500);
  });
});
